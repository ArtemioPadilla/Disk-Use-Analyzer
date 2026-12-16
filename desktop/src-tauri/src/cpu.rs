//! CPU: total load, load average, and the apps that use the most (S2).
//!
//! The total comes from `sysinfo` (the busy share of every core since the
//! previous reading), the load average from `getloadavg`, and the apps from
//! `sysinfo`'s process list, grouped by app like every other list.

use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::actividad::Anillo;
use crate::estado_panel::{AppCpu, CpuPanel, Punto};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};
use crate::procesos::{self, AppDe, Tabla};

/// What `Muestra::Cpu` carries.
#[derive(Debug, Clone, PartialEq)]
pub struct CpuTotales {
    /// Whole machine, 0–100.
    pub total: f64,
    /// Load average over 1, 5 and 15 minutes.
    pub carga: [f64; 3],
    pub nucleos: u32,
    /// The last two minutes, one point per reading at the fast interval.
    pub serie: Vec<Option<f64>>,
}

/// Load average, or zeros if the kernel did not answer.
pub fn carga_media() -> [f64; 3] {
    let mut c = [0.0f64; 3];
    let n = unsafe { libc::getloadavg(c.as_mut_ptr(), 3) };
    if n == 3 {
        c
    } else {
        [0.0; 3]
    }
}

/// "12 %": a share of the machine or of one core, as Activity Monitor
/// writes it (it can pass 100 for one app).
pub fn formato_porcentaje(p: f64) -> String {
    let p = if p.is_finite() && p > 0.0 { p } else { 0.0 };
    format!("{p:.0} %")
}

/// "1,52": a load average with a decimal comma.
pub fn formato_carga(c: f64) -> String {
    let c = if c.is_finite() && c > 0.0 { c } else { 0.0 };
    format!("{c:.2}").replace('.', ",")
}

/// pid -> (ppid, executable) from `sysinfo`'s process list, so the apps are
/// grouped like the other lists without listing the processes twice.
pub fn tabla_de(sistema: &System) -> Tabla {
    sistema
        .processes()
        .iter()
        .map(|(pid, p)| {
            let ruta = p
                .exe()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.name().to_string_lossy().into_owned());
            let ppid = p.parent().map(|x| x.as_u32() as i32).unwrap_or(0);
            (pid.as_u32() as i32, (ppid, ruta))
        })
        .collect()
}

/// Per-app CPU (percent of one core, summed over its processes), most first.
pub fn agrupar_cpu(valores: &[(i32, f64)], tabla: &Tabla, n: usize) -> Vec<(AppDe, f64)> {
    let valores: Vec<(i32, f64)> = valores
        .iter()
        .filter(|(_, v)| v.is_finite() && *v > 0.0)
        .copied()
        .collect();
    procesos::ordenar(procesos::agrupar(&valores, tabla), |v| *v, n)
}

// ---------------------------------------------------------------------------
// Readers.

/// With the CPU tab open: a ring that moves.
pub const INTERVALO_RAPIDO: Duration = Duration::from_secs(2);
/// Otherwise once a minute, for the history: `sysinfo` gives the average
/// since the previous reading, so a 60 s reading is the minute's average.
pub const INTERVALO_LENTO: Duration = Duration::from_secs(60);
/// Two minutes of points at the fast interval.
const PUNTOS: usize = 60;

/// Total load.
///
/// Cost: `host_processor_info` and `getloadavg`, microseconds. 2 s with the
/// CPU tab open, 60 s for the history otherwise.
pub struct LectorCpu {
    sistema: System,
    anillo: Anillo<f64>,
    anterior: Option<Instant>,
    nucleos: u32,
}

impl LectorCpu {
    pub fn nuevo() -> Self {
        let mut sistema = System::new();
        // A first reading, so the first sample is a difference, not zero.
        sistema.refresh_cpu_usage();
        let nucleos = sistema.cpus().len() as u32;
        LectorCpu {
            sistema,
            anillo: Anillo::nuevo(PUNTOS, INTERVALO_RAPIDO),
            anterior: None,
            nucleos,
        }
    }
}

impl Lector for LectorCpu {
    fn nombre(&self) -> &'static str {
        "cpu"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        if d.mira(Pestana::Cpu) {
            INTERVALO_RAPIDO
        } else {
            INTERVALO_LENTO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        self.sistema.refresh_cpu_usage();
        let total = self.sistema.global_cpu_usage() as f64;
        if !total.is_finite() {
            return None;
        }
        let total = total.clamp(0.0, 100.0);
        let ahora = Instant::now();
        let dt = self.anterior.map(|a| ahora.saturating_duration_since(a));
        self.anterior = Some(ahora);
        self.anillo.empujar(dt, Some(total));
        Some(Muestra::Cpu(CpuTotales {
            total,
            carga: carga_media(),
            nucleos: self.nucleos,
            serie: self.anillo.serie(),
        }))
    }
}

/// Apps a sample carries. The panel shows five.
const APPS_EN_MUESTRA: usize = 20;

/// The apps that use the most CPU.
///
/// Cost: `sysinfo` reads every process (a few milliseconds and a process
/// list held in memory), so it only runs with the CPU tab open, every 2 s.
/// When the tab closes the list is dropped; the first reading after it opens
/// again is only the baseline.
pub struct LectorCpuApps {
    sistema: Option<System>,
    vista: Cell<Demanda>,
}

impl LectorCpuApps {
    pub fn nuevo() -> Self {
        LectorCpuApps {
            sistema: None,
            vista: Cell::new(Demanda::default()),
        }
    }
}

impl Default for LectorCpuApps {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl Lector for LectorCpuApps {
    fn nombre(&self) -> &'static str {
        "apps que más cpu usan"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if d.mira(Pestana::Cpu) {
            INTERVALO_RAPIDO
        } else {
            INTERVALO_LENTO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.vista.get().mira(Pestana::Cpu) {
            self.sistema = None;
            return None;
        }
        let refrescar = |s: &mut System| {
            s.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::new()
                    .with_cpu()
                    .with_exe(UpdateKind::OnlyIfNotSet),
            );
        };
        let Some(sistema) = self.sistema.as_mut() else {
            let mut s = System::new();
            refrescar(&mut s);
            self.sistema = Some(s);
            return None;
        };
        refrescar(sistema);
        let valores: Vec<(i32, f64)> = sistema
            .processes()
            .iter()
            .map(|(pid, p)| (pid.as_u32() as i32, p.cpu_usage() as f64))
            .collect();
        let tabla = tabla_de(sistema);
        Some(Muestra::CpuApps(agrupar_cpu(
            &valores,
            &tabla,
            APPS_EN_MUESTRA,
        )))
    }
}

// ---------------------------------------------------------------------------
// The panel.

pub const APPS_EN_PANEL: usize = 5;

/// The CPU tab. Only names, figures and opaque ids: `icono` gives an app's
/// icon id (`Iconos::registrar`).
pub fn cpu_panel(
    totales: &CpuTotales,
    apps: Option<&[(AppDe, f64)]>,
    historial: Option<Vec<Punto>>,
    icono: &dyn Fn(&Path) -> String,
) -> CpuPanel {
    CpuPanel {
        total: totales.total,
        carga: totales.carga,
        nucleos: totales.nucleos,
        serie: totales.serie.clone(),
        apps: apps.map(|lista| {
            lista
                .iter()
                .take(APPS_EN_PANEL)
                .map(|(app, p)| AppCpu {
                    id: procesos::id_app(app, icono),
                    nombre: app.nombre.clone(),
                    porcentaje: *p,
                })
                .collect()
        }),
        historial,
        monitor: Some(crate::estado_panel::id_panel(&crate::monitor::id("cpu"))),
        // Filled by the caller from the GPU reader (S6, `gpu::gpu_panel`).
        gpu: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabla() -> Tabla {
        procesos::parsear_ps(
            "  10     1 /Applications/Editor.app/Contents/MacOS/Editor
   11    10 /Applications/Editor.app/Contents/Frameworks/Ayudante.app/Contents/MacOS/Ayudante
   12    10 /usr/bin/compilador
   20     1 /Applications/Navegador.app/Contents/MacOS/Navegador
   30     1 /usr/bin/herramienta
",
        )
    }

    #[test]
    fn la_cpu_se_suma_por_app_con_sus_ayudantes_y_sus_hijos() {
        let g = agrupar_cpu(
            &[
                (10, 5.0),
                (11, 20.0),
                (12, 90.0),
                (20, 60.0),
                (30, 0.0),
                (99, 50.0),
            ],
            &tabla(),
            5,
        );
        let nombres: Vec<&str> = g.iter().map(|(a, _)| a.nombre.as_str()).collect();
        assert_eq!(
            nombres,
            vec!["Editor", "Navegador"],
            "sin los de 0 % ni los ajenos a la tabla"
        );
        assert_eq!(g[0].1, 115.0, "puede pasar de 100: es de un núcleo");
    }

    #[test]
    fn se_corta_a_n() {
        let g = agrupar_cpu(&[(10, 1.0), (20, 2.0), (30, 3.0)], &tabla(), 2);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0.nombre, "herramienta");
    }

    #[test]
    fn formato() {
        assert_eq!(formato_porcentaje(12.4), "12 %");
        assert_eq!(formato_porcentaje(250.0), "250 %");
        assert_eq!(formato_porcentaje(f64::NAN), "0 %");
        assert_eq!(formato_carga(1.523), "1,52");
        assert_eq!(formato_carga(-1.0), "0,00");
    }

    #[test]
    fn la_carga_media_responde() {
        let c = carga_media();
        assert!(c.iter().all(|x| x.is_finite() && *x >= 0.0));
    }

    #[test]
    fn el_lector_da_un_total_entre_0_y_100_con_su_serie() {
        let mut l = LectorCpu::nuevo();
        match l.leer() {
            Some(Muestra::Cpu(c)) => {
                assert!((0.0..=100.0).contains(&c.total));
                assert_eq!(c.serie.len(), 1);
            }
            otra => panic!("esperaba Cpu, llegó {otra:?}"),
        }
    }

    #[test]
    fn las_apps_solo_se_miden_con_la_pestana_abierta() {
        let mut l = LectorCpuApps::nuevo();
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_LENTO);
        assert!(l.leer().is_none());
        assert!(
            l.sistema.is_none(),
            "con la pestaña cerrada no se guarda la lista"
        );
        let abierta = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Cpu),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&abierta), INTERVALO_RAPIDO);
        assert!(l.leer().is_none(), "la primera lectura es la base");
        assert!(matches!(l.leer(), Some(Muestra::CpuApps(_))));
    }

    #[test]
    fn el_panel_no_lleva_rutas() {
        let totales = CpuTotales {
            total: 37.5,
            carga: [1.0, 2.0, 3.0],
            nucleos: 8,
            serie: vec![None, Some(37.5)],
        };
        let apps = vec![
            (
                AppDe {
                    nombre: "Editor".into(),
                    bundle: Some("/Applications/Editor.app".into()),
                },
                120.0,
            ),
            (
                AppDe {
                    nombre: "herramienta".into(),
                    bundle: None,
                },
                3.0,
            ),
        ];
        let icono = |r: &Path| crate::iconos::id_de(r);
        let p = cpu_panel(&totales, Some(&apps), None, &icono);
        assert_eq!(p.apps.as_ref().unwrap().len(), 2);
        assert_eq!(p.nucleos, 8);
        assert_eq!(
            p.monitor,
            Some(crate::estado_panel::id_panel("externo:monitor:cpu"))
        );
        let json = serde_json::to_value(&p).unwrap();
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
        assert_eq!(cpu_panel(&totales, None, None, &icono).apps, None);
    }
}
