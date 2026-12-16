//! Who uses the network (S3): per-app download and upload rates.
//!
//! macOS keeps per-process network counters only in the kernel's private
//! `ntstat` interface; the supported way to read them is `/usr/bin/nettop`.
//! One sample (`-L 1`) per process (`-P`), raw numbers (`-x`), only the two
//! byte columns (`-J bytes_in,bytes_out`), as CSV. Its byte counts are
//! cumulative, so a rate is the difference between two runs over the time
//! between them, per pid; the pids are then grouped by app like every other
//! list (`procesos::agrupar`).
//!
//! nettop runs on a thread of its own and is killed if it takes longer than
//! `TOPE`: the readers' thread never waits on it.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::estado_panel::TasaRed;
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};
use crate::procesos::{self, AppDe, Tabla};
use crate::red::Fondo;

/// One process as nettop lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct FilaNettop {
    pub pid: i32,
    pub nombre: String,
    pub bajados: u64,
    pub subidos: u64,
}

/// "Safari.412" → ("Safari", 412). The name may itself contain dots
/// ("com.apple.WebKit.Networking.873").
fn proceso(celda: &str) -> Option<(String, i32)> {
    let (nombre, pid) = celda.trim().rsplit_once('.')?;
    let pid: i32 = pid.parse().ok()?;
    (pid > 0 && !nombre.is_empty()).then(|| (nombre.to_string(), pid))
}

/// nettop's CSV: a header line, then one line per process. The columns are
/// found by the header: `bytes_in` and `bytes_out` by name, the process as
/// the column whose header is empty (where nettop puts it). A `time` column,
/// which some versions add, is skipped; a line that does not parse (a
/// second header, units instead of raw numbers) is left out.
pub fn parsear_nettop(salida: &str) -> Vec<FilaNettop> {
    let mut lineas = salida.lines().filter(|l| !l.trim().is_empty());
    let Some(cabecera) = lineas.next() else {
        return Vec::new();
    };
    let columnas: Vec<&str> = cabecera.split(',').map(str::trim).collect();
    let indice = |nombre: &str| columnas.iter().position(|c| *c == nombre);
    let (Some(entra), Some(sale)) = (indice("bytes_in"), indice("bytes_out")) else {
        return Vec::new();
    };
    let Some(col_proceso) = columnas
        .iter()
        .enumerate()
        .position(|(i, c)| c.is_empty() && i != entra && i != sale && i + 1 < columnas.len())
        .or_else(|| {
            (0..columnas.len()).find(|&i| i != entra && i != sale && columnas[i] != "time")
        })
    else {
        return Vec::new();
    };
    lineas
        .filter_map(|l| {
            let celdas: Vec<&str> = l.split(',').collect();
            let (nombre, pid) = proceso(celdas.get(col_proceso)?)?;
            Some(FilaNettop {
                pid,
                nombre,
                bajados: celdas.get(entra)?.trim().parse().ok()?,
                subidos: celdas.get(sale)?.trim().parse().ok()?,
            })
        })
        .collect()
}

/// One nettop run: when it ended, and each pid's name and counters.
#[derive(Debug, Clone)]
pub struct Instantanea {
    pub en: Instant,
    pub por_pid: HashMap<i32, (String, u64, u64)>,
}

impl Instantanea {
    pub fn de(filas: Vec<FilaNettop>, en: Instant) -> Self {
        Instantanea {
            en,
            por_pid: filas
                .into_iter()
                .map(|f| (f.pid, (f.nombre, f.bajados, f.subidos)))
                .collect(),
        }
    }
}

/// Per-pid rates between two runs. A pid missing from the first, or listed
/// under another name (a reused pid), has no known starting point and is
/// left out; so is one whose counters went back, and one that moved nothing.
pub fn tasas(a: &Instantanea, b: &Instantanea) -> Vec<(i32, TasaRed)> {
    let dt = b.en.saturating_duration_since(a.en).as_secs_f64();
    if dt <= 0.0 {
        return Vec::new();
    }
    let mut v: Vec<(i32, TasaRed)> = b
        .por_pid
        .iter()
        .filter_map(|(pid, (nombre, bajados, subidos))| {
            let (n0, b0, s0) = a.por_pid.get(pid)?;
            if n0 != nombre || bajados < b0 || subidos < s0 {
                return None;
            }
            let t = TasaRed {
                bajada: (bajados - b0) as f64 / dt,
                subida: (subidos - s0) as f64 / dt,
            };
            (t.bajada > 0.0 || t.subida > 0.0).then_some((*pid, t))
        })
        .collect();
    v.sort_by_key(|(pid, _)| *pid);
    v
}

/// How many apps a sample carries. The panel shows five.
const APPS_EN_MUESTRA: usize = 20;

/// Per-app rates, most traffic first.
pub fn agrupar_red(valores: &[(i32, TasaRed)], tabla: &Tabla) -> Vec<(AppDe, TasaRed)> {
    procesos::ordenar(
        procesos::agrupar(valores, tabla),
        |t| t.bajada + t.subida,
        APPS_EN_MUESTRA,
    )
}

/// nettop with its arguments.
pub const NETTOP: &str = "/usr/bin/nettop";
pub const ARGUMENTOS: [&str; 6] = ["-P", "-L", "1", "-x", "-J", "bytes_in,bytes_out"];
/// A run that takes longer is killed and gives nothing.
pub const TOPE: Duration = Duration::from_secs(5);

/// One nettop run, with the process table to name its pids.
pub type Medida = (Instantanea, Tabla);

fn medir() -> Option<Medida> {
    let salida =
        crate::red::ejecutar_con_tope(std::process::Command::new(NETTOP).args(ARGUMENTOS), TOPE)?;
    let filas = parsear_nettop(&String::from_utf8_lossy(&salida));
    if filas.is_empty() {
        return None;
    }
    let en = Instant::now();
    Some((Instantanea::de(filas, en), procesos::tabla()))
}

/// With the Red tab open: a new run every 3 s.
pub const INTERVALO: Duration = Duration::from_secs(3);
/// Until the first two runs are in, look every second, so the list shows
/// up about two seconds after the tab opens instead of six.
const INTERVALO_ARRANQUE: Duration = Duration::from_secs(1);
const INTERVALO_INACTIVO: Duration = Duration::from_secs(60);

/// Who uses the network.
///
/// Cost: starting `/usr/bin/nettop` once every 3 s (a process that asks the
/// kernel for every open flow and prints a few kilobytes), plus the process
/// table (`proc_listallpids` and two calls per process, a few milliseconds).
/// Only with the Red tab open; nothing otherwise. The process runs on its own
/// thread and is killed after 5 s.
pub struct LectorRedApps {
    medir: fn() -> Option<Medida>,
    fondo: Fondo<Medida>,
    previa: Option<Instantanea>,
    vista: Cell<Demanda>,
}

impl LectorRedApps {
    pub fn nuevo() -> Self {
        Self::con_medida(medir)
    }

    pub fn con_medida(medir: fn() -> Option<Medida>) -> Self {
        LectorRedApps {
            medir,
            fondo: Fondo::default(),
            previa: None,
            vista: Cell::new(Demanda::default()),
        }
    }
}

impl Lector for LectorRedApps {
    fn nombre(&self) -> &'static str {
        "quién usa la red"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if !d.mira(Pestana::Red) {
            INTERVALO_INACTIVO
        } else if self.previa.is_none() {
            INTERVALO_ARRANQUE
        } else {
            INTERVALO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.vista.get().mira(Pestana::Red) {
            self.previa = None;
            // A run still going is left to end; its result is dropped.
            let _ = self.fondo.tomar();
            return None;
        }
        let mut muestra = None;
        if let Some((ahora, tabla)) = self.fondo.tomar() {
            if let Some(previa) = self.previa.as_ref() {
                let dt = ahora.en.saturating_duration_since(previa.en);
                // A baseline from long ago says nothing about now.
                if !dt.is_zero() && dt <= 3 * INTERVALO {
                    muestra = Some(Muestra::RedApps(agrupar_red(
                        &tasas(previa, &ahora),
                        &tabla,
                    )));
                }
            }
            self.previa = Some(ahora);
        }
        let medir = self.medir;
        self.fondo.lanzar("red: nettop", medir);
        muestra
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIN_HORA: &str = ",bytes_in,bytes_out,
launchd.1,0,0,
Navegador.412,1500000,32000,
com.apple.WebKit.Networking.873,900000,12000,
mDNSResponder.215,2048,1024,
";

    const CON_HORA: &str = "time,,bytes_in,bytes_out,
10:31:07.394021,Navegador.412,1500000,32000,
10:31:07.394112,herramienta.900,10,20,
";

    #[test]
    fn nettop_sin_columna_de_hora() {
        let f = parsear_nettop(SIN_HORA);
        assert_eq!(f.len(), 4);
        assert_eq!(
            f[2],
            FilaNettop {
                pid: 873,
                nombre: "com.apple.WebKit.Networking".into(),
                bajados: 900_000,
                subidos: 12_000,
            }
        );
    }

    #[test]
    fn nettop_con_columna_de_hora_no_toma_la_hora_por_un_proceso() {
        let f = parsear_nettop(CON_HORA);
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].pid, f[0].nombre.as_str()), (412, "Navegador"));
        assert_eq!((f[1].bajados, f[1].subidos), (10, 20));
    }

    #[test]
    fn lineas_que_no_se_entienden_se_dejan_fuera() {
        let raro = ",bytes_in,bytes_out,
Navegador.412,1.4 MiB,31 KiB,
sin-pid,5,5,
.77,5,5,
otro.0,5,5,
,bytes_in,bytes_out,
bueno.7,5,6,
corta.8,5
";
        let f = parsear_nettop(raro);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].nombre, "bueno");
        assert!(parsear_nettop("").is_empty());
        assert!(
            parsear_nettop("time,bytes_in\nx.1,2\n").is_empty(),
            "no bytes_out"
        );
        assert!(parsear_nettop("nada que ver\n").is_empty());
    }

    fn inst(en: Instant, filas: &[(i32, &str, u64, u64)]) -> Instantanea {
        Instantanea {
            en,
            por_pid: filas
                .iter()
                .map(|(p, n, b, s)| (*p, (n.to_string(), *b, *s)))
                .collect(),
        }
    }

    #[test]
    fn tasas_por_pid_sin_negativos_ni_pids_reusados() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(2);
        let a = inst(
            t0,
            &[
                (1, "a", 100, 100),
                (2, "b", 500, 50),
                (3, "c", 10, 10),
                (4, "d", 0, 0),
            ],
        );
        let b = inst(
            t1,
            &[
                (1, "a", 2100, 300),  // moved
                (2, "b", 10, 60),     // counters went back
                (3, "otro", 90, 90),  // pid reused
                (4, "d", 0, 0),       // nothing moved
                (5, "nuevo", 999, 9), // no starting point
            ],
        );
        assert_eq!(
            tasas(&a, &b),
            vec![(
                1,
                TasaRed {
                    bajada: 1000.0,
                    subida: 100.0
                }
            )]
        );
        assert!(tasas(&b, &a).is_empty(), "time going back gives nothing");
    }

    #[test]
    fn se_agrupan_por_app_y_se_ordenan_por_trafico() {
        let tabla = procesos::parsear_ps(
            "  10     1 /Applications/Navegador.app/Contents/MacOS/Navegador
   11    10 /Applications/Navegador.app/Contents/Frameworks/Red.app/Contents/MacOS/Red
   30     1 /usr/sbin/demonio
",
        );
        let t = |b, s| TasaRed {
            bajada: b,
            subida: s,
        };
        let g = agrupar_red(
            &[
                (10, t(1.0, 1.0)),
                (11, t(100.0, 5.0)),
                (30, t(50.0, 0.0)),
                (99, t(1e9, 0.0)),
            ],
            &tabla,
        );
        let nombres: Vec<&str> = g.iter().map(|(a, _)| a.nombre.as_str()).collect();
        assert_eq!(
            nombres,
            vec!["Navegador", "demonio"],
            "pid 99 is not in the table"
        );
        assert_eq!(g[0].1, t(101.0, 6.0));
    }

    fn falsa() -> Option<Medida> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let tabla = procesos::parsear_ps(
            "  412     1 /Applications/Navegador.app/Contents/MacOS/Navegador\n",
        );
        // Each run a little later and with more bytes.
        let en = Instant::now() + Duration::from_millis(n * 10);
        Some((
            inst(en, &[(412, "Navegador", 1000 * (n + 1), 10 * (n + 1))]),
            tabla,
        ))
    }

    fn esperar(l: &LectorRedApps) {
        let limite = Instant::now() + Duration::from_secs(5);
        while l.fondo.ocupado() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn solo_con_la_pestana_abierta_y_sin_bloquear() {
        let mut l = LectorRedApps::con_medida(falsa);
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_INACTIVO);
        assert!(l.leer().is_none());
        assert!(!l.fondo.ocupado(), "closed: nettop never starts");
        let abierta = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Red),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&abierta), INTERVALO_ARRANQUE);
        assert!(l.leer().is_none(), "the first run only starts");
        esperar(&l);
        assert!(l.leer().is_none(), "the first run is the baseline");
        assert_eq!(l.intervalo(&abierta), INTERVALO);
        esperar(&l);
        match l.leer() {
            Some(Muestra::RedApps(apps)) => {
                assert_eq!(apps.len(), 1);
                assert_eq!(apps[0].0.nombre, "Navegador");
                assert!(apps[0].1.bajada > 0.0);
            }
            otra => panic!("esperaba RedApps, llegó {otra:?}"),
        }
        l.intervalo(&Demanda::default());
        assert!(l.leer().is_none());
        assert!(l.previa.is_none(), "closing drops the baseline");
    }
}
