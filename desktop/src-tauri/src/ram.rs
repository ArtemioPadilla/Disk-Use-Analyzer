//! Memory: the totals as Activity Monitor shows them, the pressure, and the
//! apps that use the most (S1). Swap and its culprit stay in `memoria.rs`.
//!
//! Activity Monitor's definitions, on `host_statistics64(HOST_VM_INFO64)`
//! pages of `hw.pagesize` bytes, out of `hw.memsize`:
//! - App = internal − purgeable
//! - Wired = wire
//! - Compressed = compressor
//! - Cached = external + purgeable
//! - Used = App + Wired + Compressed

use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

use crate::estado_panel::{AppMemoria, HistorialMemoria, MemoriaPanel, Presion};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};
use crate::procesos::{self, AppDe};

/// The page counts the breakdown needs, from `vm_statistics64`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaginasVm {
    pub internas: u64,
    pub purgables: u64,
    pub fijas: u64,
    pub comprimidas: u64,
    pub externas: u64,
}

#[cfg(target_os = "macos")]
impl From<&libc::vm_statistics64> for PaginasVm {
    fn from(v: &libc::vm_statistics64) -> Self {
        PaginasVm {
            internas: v.internal_page_count as u64,
            purgables: v.purgeable_count as u64,
            fijas: v.wire_count as u64,
            comprimidas: v.compressor_page_count as u64,
            externas: v.external_page_count as u64,
        }
    }
}

/// Memory in bytes, as Activity Monitor splits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Desglose {
    pub total: u64,
    pub app: u64,
    pub wired: u64,
    pub comprimida: u64,
    pub cache: u64,
    /// Total − used: what the ring shows as free. Cached files are in it,
    /// because macOS gives them up as soon as an app needs the room.
    pub libre: u64,
    pub usada: u64,
}

pub fn desglose(p: &PaginasVm, pagina: u64, total: u64) -> Desglose {
    let app = p.internas.saturating_sub(p.purgables) * pagina;
    let wired = p.fijas * pagina;
    let comprimida = p.comprimidas * pagina;
    let usada = app + wired + comprimida;
    Desglose {
        total,
        app,
        wired,
        comprimida,
        cache: (p.externas + p.purgables) * pagina,
        libre: total.saturating_sub(usada),
        usada,
    }
}

/// `kern.memorystatus_vm_pressure_level`: 1 normal, 2 warning, 4 critical.
/// Anything else is not a level we know, and says nothing.
pub fn presion(nivel: i64) -> Option<Presion> {
    match nivel {
        1 => Some(Presion::Normal),
        2 => Some(Presion::Aviso),
        4 => Some(Presion::Critica),
        _ => None,
    }
}

/// What `Muestra::Memoria` carries.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoriaTotales {
    pub desglose: Desglose,
    pub presion: Option<Presion>,
}

// ---------------------------------------------------------------------------
// FFI.

#[cfg(target_os = "macos")]
fn sysctl_u64(nombre: &std::ffi::CStr) -> Option<u64> {
    // Some of these are 32-bit and some 64-bit; a zeroed u64 reads either on
    // a little-endian Mac.
    let mut v: u64 = 0;
    let mut tam = std::mem::size_of::<u64>();
    let r = unsafe {
        libc::sysctlbyname(
            nombre.as_ptr(),
            (&mut v as *mut u64).cast(),
            &mut tam,
            std::ptr::null_mut(),
            0,
        )
    };
    (r == 0 && (tam == 4 || tam == 8)).then_some(v)
}

/// The host port, asked for once: every `mach_host_self` adds a reference.
#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc points to the mach2 crate; this is the one call we need.
fn puerto_host() -> libc::mach_port_t {
    static PUERTO: std::sync::OnceLock<libc::mach_port_t> = std::sync::OnceLock::new();
    *PUERTO.get_or_init(|| unsafe { libc::mach_host_self() })
}

/// The totals now. `None` if the kernel did not answer.
pub fn medir_totales() -> Option<MemoriaTotales> {
    #[cfg(target_os = "macos")]
    {
        let pagina = sysctl_u64(c"hw.pagesize")?;
        let total = sysctl_u64(c"hw.memsize")?;
        let mut v: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut cuenta = libc::HOST_VM_INFO64_COUNT;
        let r = unsafe {
            libc::host_statistics64(
                puerto_host(),
                libc::HOST_VM_INFO64,
                (&mut v as *mut libc::vm_statistics64).cast(),
                &mut cuenta,
            )
        };
        if r != libc::KERN_SUCCESS {
            return None;
        }
        let nivel = sysctl_u64(c"kern.memorystatus_vm_pressure_level");
        Some(MemoriaTotales {
            desglose: desglose(&PaginasVm::from(&v), pagina, total),
            presion: nivel.and_then(|n| presion(n as u32 as i32 as i64)),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Physical footprint (what Activity Monitor's Memory column shows) per app,
/// most first, of the processes this user may read.
pub fn medir_apps() -> Option<Vec<(AppDe, u64)>> {
    let tabla = procesos::tabla();
    if tabla.is_empty() {
        return None;
    }
    #[cfg(target_os = "macos")]
    let (valores, _) = procesos::por_proceso(&tabla, |ri| ri.ri_phys_footprint);
    #[cfg(not(target_os = "macos"))]
    let valores: Vec<(i32, u64)> = Vec::new();
    Some(procesos::ordenar(
        procesos::agrupar(&valores, &tabla),
        |b| *b as f64,
        APPS_EN_MUESTRA,
    ))
}

const APPS_EN_MUESTRA: usize = 20;

// ---------------------------------------------------------------------------
// Readers.

/// Totals: one `host_statistics64` and three sysctls, microseconds. 5 s, like
/// the disk and the swap.
pub const INTERVALO_TOTALES: Duration = Duration::from_secs(5);
/// Apps, with the Memoria tab open.
pub const INTERVALO_APPS: Duration = Duration::from_secs(2);
/// Nobody looks: `leer` does nothing.
const INTERVALO_APPS_INACTIVO: Duration = Duration::from_secs(60);

pub struct LectorMemoria {
    pub leer: fn() -> Option<MemoriaTotales>,
}

impl LectorMemoria {
    pub fn nuevo() -> Self {
        LectorMemoria {
            leer: medir_totales,
        }
    }
}

impl Lector for LectorMemoria {
    fn nombre(&self) -> &'static str {
        "memoria"
    }
    fn intervalo(&self, _: &Demanda) -> Duration {
        INTERVALO_TOTALES
    }
    fn leer(&mut self) -> Option<Muestra> {
        (self.leer)().map(Muestra::Memoria)
    }
}

/// The apps that use the most memory.
///
/// Cost: the process table plus one `proc_pid_rusage` per process, a few
/// milliseconds; only with the Memoria tab open, every 2 s.
pub struct LectorMemoriaApps {
    pub medir: fn() -> Option<Vec<(AppDe, u64)>>,
    vista: Cell<Demanda>,
}

impl LectorMemoriaApps {
    pub fn nuevo() -> Self {
        Self::con_medida(medir_apps)
    }
    pub fn con_medida(medir: fn() -> Option<Vec<(AppDe, u64)>>) -> Self {
        LectorMemoriaApps {
            medir,
            vista: Cell::new(Demanda::default()),
        }
    }
}

impl Lector for LectorMemoriaApps {
    fn nombre(&self) -> &'static str {
        "apps que más memoria usan"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if d.mira(Pestana::Memoria) {
            INTERVALO_APPS
        } else {
            INTERVALO_APPS_INACTIVO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.vista.get().mira(Pestana::Memoria) {
            return None;
        }
        (self.medir)().map(Muestra::MemoriaApps)
    }
}

// ---------------------------------------------------------------------------
// The panel.

pub const APPS_EN_PANEL: usize = 5;

/// The Memoria tab. Only names, figures and opaque ids: `icono` gives an
/// app's icon id (`Iconos::registrar`); "Cerrar…" carries the menu's
/// `cerrar:<app>` id as a panel token, only for apps the menu may close.
pub fn memoria_panel(
    totales: &MemoriaTotales,
    swap: Option<u64>,
    apps: Option<&[(AppDe, u64)]>,
    historial: Option<HistorialMemoria>,
    icono: &dyn Fn(&Path) -> String,
) -> MemoriaPanel {
    let id_panel = crate::estado_panel::id_panel;
    let d = &totales.desglose;
    MemoriaPanel {
        total: d.total,
        app: d.app,
        wired: d.wired,
        comprimida: d.comprimida,
        cache: d.cache,
        libre: d.libre,
        usada: d.usada,
        presion: totales.presion.clone(),
        swap,
        apps: apps.map(|lista| {
            lista
                .iter()
                .take(APPS_EN_PANEL)
                .map(|(app, bytes)| AppMemoria {
                    id: procesos::id_app(app, icono),
                    nombre: app.nombre.clone(),
                    bytes: *bytes,
                    cerrar: crate::memoria::cerrable(app).then(|| {
                        id_panel(&format!("{}{}", crate::liberar::PREFIJO_CERRAR, app.nombre))
                    }),
                })
                .collect()
        }),
        historial,
        monitor: Some(id_panel(&crate::monitor::id("memoria"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;
    const PAGINA: u64 = 16 * 1024;

    fn paginas(bytes: u64) -> u64 {
        bytes / PAGINA
    }

    #[test]
    fn el_desglose_sigue_a_monitor_de_actividad() {
        let p = PaginasVm {
            internas: paginas(6 * GB),
            purgables: paginas(GB),
            fijas: paginas(2 * GB),
            comprimidas: paginas(GB),
            externas: paginas(3 * GB),
        };
        let d = desglose(&p, PAGINA, 16 * GB);
        assert_eq!(d.app, 5 * GB, "internas − purgables");
        assert_eq!(d.wired, 2 * GB);
        assert_eq!(d.comprimida, GB);
        assert_eq!(d.cache, 4 * GB, "externas + purgables");
        assert_eq!(d.usada, 8 * GB, "app + wired + comprimida");
        assert_eq!(d.libre, 8 * GB);
    }

    #[test]
    fn el_desglose_no_desborda_con_datos_raros() {
        let p = PaginasVm {
            internas: 1,
            purgables: 5,
            fijas: paginas(20 * GB),
            ..PaginasVm::default()
        };
        let d = desglose(&p, PAGINA, 16 * GB);
        assert_eq!(d.app, 0);
        assert_eq!(d.libre, 0);
    }

    #[test]
    fn presion_conocida_y_desconocida() {
        assert_eq!(presion(1), Some(Presion::Normal));
        assert_eq!(presion(2), Some(Presion::Aviso));
        assert_eq!(presion(4), Some(Presion::Critica));
        assert_eq!(presion(0), None);
        assert_eq!(presion(3), None);
        assert_eq!(presion(-1), None);
    }

    #[test]
    fn las_apps_se_agrupan_con_sus_ayudantes() {
        let tabla = procesos::parsear_ps(
            "  10     1 /Applications/Editor.app/Contents/MacOS/Editor
   11    10 /Applications/Editor.app/Contents/Frameworks/Ayudante.app/Contents/MacOS/Ayudante
   20     1 /Applications/Navegador.app/Contents/MacOS/Navegador
",
        );
        let g = procesos::ordenar(
            procesos::agrupar(&[(10, 2 * GB), (11, 3 * GB), (20, 4 * GB)], &tabla),
            |b| *b as f64,
            5,
        );
        assert_eq!(g[0].0.nombre, "Editor");
        assert_eq!(g[0].1, 5 * GB);
        assert_eq!(g[1].0.nombre, "Navegador");
    }

    #[test]
    fn las_apps_solo_se_miden_con_la_pestana_abierta() {
        fn nunca() -> Option<Vec<(AppDe, u64)>> {
            panic!("no debía medir")
        }
        fn vacio() -> Option<Vec<(AppDe, u64)>> {
            Some(Vec::new())
        }
        let mut l = LectorMemoriaApps::con_medida(nunca);
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_APPS_INACTIVO);
        assert!(l.leer().is_none());
        let abierta = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Memoria),
            etiqueta_actividad: false,
        };
        l.medir = vacio;
        assert_eq!(l.intervalo(&abierta), INTERVALO_APPS);
        assert!(matches!(l.leer(), Some(Muestra::MemoriaApps(v)) if v.is_empty()));
    }

    #[test]
    fn el_panel_no_lleva_rutas_y_solo_ofrece_cerrar_apps_del_usuario() {
        let totales = MemoriaTotales {
            desglose: desglose(
                &PaginasVm {
                    internas: paginas(4 * GB),
                    ..PaginasVm::default()
                },
                PAGINA,
                16 * GB,
            ),
            presion: Some(Presion::Aviso),
        };
        let apps = vec![
            (
                AppDe {
                    nombre: "Editor".into(),
                    bundle: Some("/Applications/Editor.app".into()),
                },
                3 * GB,
            ),
            (
                AppDe {
                    nombre: "loginwindow".into(),
                    bundle: Some("/System/Library/CoreServices/loginwindow.app".into()),
                },
                2 * GB,
            ),
            (
                AppDe {
                    nombre: "herramienta".into(),
                    bundle: None,
                },
                GB,
            ),
        ];
        let icono = |r: &Path| crate::iconos::id_de(r);
        let p = memoria_panel(&totales, Some(GB), Some(&apps), None, &icono);
        assert_eq!(p.usada, 4 * GB);
        assert_eq!(p.presion, Some(Presion::Aviso));
        let lista = p.apps.as_ref().unwrap();
        assert_eq!(
            lista[0].cerrar,
            Some(crate::estado_panel::id_panel("cerrar:Editor"))
        );
        assert_eq!(lista[1].cerrar, None, "parte de macOS");
        assert_eq!(lista[2].cerrar, None, "no es una app");
        assert_eq!(
            p.monitor,
            Some(crate::estado_panel::id_panel("externo:monitor:memoria"))
        );
        let json = serde_json::to_value(&p).unwrap();
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
    }
}
