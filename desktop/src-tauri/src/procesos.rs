//! The process table, which app each process belongs to, and who uses the disk.
//!
//! The table comes straight from the kernel (`proc_listallpids`,
//! `proc_pidinfo(PROC_PIDTBSDINFO)`, `proc_pidpath`) instead of running `ps`.
//!
//! The attribution walks the process tree. `top` truncates names to 16
//! characters ("Code Helper (Plu") and a language server shows up as a bare
//! `java`, so neither name tells the user anything. Climbing parent processes
//! until one lives inside a `.app` bundle turns both into the app's name.
//!
//! Who reads and writes (D4) is the difference between two snapshots of each
//! process's lifetime I/O counters (`proc_pid_rusage`), summed per app.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::estado_panel::Tasa;
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};

/// pid -> (ppid, executable path).
pub type Tabla = HashMap<i32, (i32, String)>;

/// An app as the lists group it: its name, and the bundle it lives in when
/// there is one. The bundle path stays in Rust: the panel only ever gets the
/// opaque id `id_app` makes from it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppDe {
    pub nombre: String,
    pub bundle: Option<String>,
}

/// `ps -axo pid=,ppid=,comm=` into pid -> (ppid, executable path).
/// The path may contain spaces, so it is everything after the second field.
pub fn parsear_ps(salida: &str) -> Tabla {
    salida
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, resto) = l.split_once(char::is_whitespace)?;
            let resto = resto.trim_start();
            let (ppid, ruta) = resto.split_once(char::is_whitespace)?;
            Some((
                pid.parse().ok()?,
                (ppid.parse().ok()?, ruta.trim().to_string()),
            ))
        })
        .collect()
}

/// The outermost `.app` bundle in a path, up to and including it.
fn bundle_en_ruta(ruta: &str) -> Option<&str> {
    let mut fin = 0;
    for c in ruta.split('/') {
        fin += c.len();
        if c.ends_with(".app") {
            return Some(&ruta[..fin]);
        }
        fin += 1;
    }
    None
}

fn nombre_de_bundle(bundle: &str) -> String {
    bundle
        .rsplit('/')
        .next()
        .unwrap_or(bundle)
        .trim_end_matches(".app")
        .to_string()
}

/// The outermost `.app` bundle in a path, without the extension.
/// `/Applications/Visual Studio Code.app/.../Code Helper (Plugin).app/...`
/// gives "Visual Studio Code", not the helper.
pub fn app_en_ruta(ruta: &str) -> Option<String> {
    bundle_en_ruta(ruta).map(nombre_de_bundle)
}

/// The app a process belongs to, with its bundle: its own, or the first
/// ancestor's. Falls back to the executable's name, with no bundle, when no
/// ancestor is inside one.
pub fn app_y_bundle(pid: i32, tabla: &Tabla) -> Option<AppDe> {
    let mut actual = pid;
    // Bounded: a malformed table must not loop forever.
    for _ in 0..32 {
        let (ppid, ruta) = tabla.get(&actual)?;
        if let Some(b) = bundle_en_ruta(ruta) {
            return Some(AppDe {
                nombre: nombre_de_bundle(b),
                bundle: Some(b.to_string()),
            });
        }
        if *ppid <= 1 || *ppid == actual {
            break;
        }
        actual = *ppid;
    }
    let (_, ruta) = tabla.get(&pid)?;
    ruta.rsplit('/').next().map(|n| AppDe {
        nombre: n.to_string(),
        bundle: None,
    })
}

/// The app a process belongs to: its own bundle, or the first ancestor's.
/// Falls back to the executable's name when no ancestor is inside a bundle.
pub fn app_de(pid: i32, tabla: &Tabla) -> Option<String> {
    app_y_bundle(pid, tabla).map(|a| a.nombre)
}

/// Sums a per-process figure per app. Apps are keyed by name, as the swap
/// culprit always was; the bundle is the first one seen for that name.
pub fn agrupar<T>(valores: &[(i32, T)], tabla: &Tabla) -> Vec<(AppDe, T)>
where
    T: Copy + Default + std::ops::AddAssign,
{
    let mut por_app: HashMap<String, (AppDe, T)> = HashMap::new();
    for (pid, v) in valores {
        let Some(app) = app_y_bundle(*pid, tabla) else {
            continue;
        };
        let e = por_app
            .entry(app.nombre.clone())
            .or_insert_with(|| (app.clone(), T::default()));
        if e.0.bundle.is_none() {
            e.0.bundle = app.bundle;
        }
        e.1 += *v;
    }
    por_app.into_values().collect()
}

/// Largest first, ties by name so the order is stable; at most `n`.
pub fn ordenar<T>(
    mut lista: Vec<(AppDe, T)>,
    clave: impl Fn(&T) -> f64,
    n: usize,
) -> Vec<(AppDe, T)> {
    lista.sort_by(|a, b| {
        clave(&b.1)
            .total_cmp(&clave(&a.1))
            .then_with(|| a.0.nombre.cmp(&b.0.nombre))
    });
    lista.truncate(n);
    lista
}

/// The panel's id for an app: the icon id of its bundle (`Iconos::registrar`),
/// or a token of its name for a bare process, which has no icon. Never a path.
pub fn id_app(app: &AppDe, icono: &dyn Fn(&Path) -> String) -> String {
    match &app.bundle {
        Some(b) => icono(Path::new(b)),
        None => format!("proc:{}", crate::vista::opaco(&app.nombre)),
    }
}

// ---------------------------------------------------------------------------
// Who uses the disk (D4).

/// Each process's lifetime I/O at one moment.
#[derive(Debug, Clone)]
pub struct Instantanea {
    pub en: Instant,
    /// pid -> (start time, bytes read, bytes written). The start time tells a
    /// reused pid from the process that had it before.
    pub por_pid: HashMap<i32, (u64, u64, u64)>,
}

/// Per-app (read, written) between `a` and `b`, the most active first (by the
/// larger of the two). A pid whose start time changed is a new process, and so
/// is one that was not in `a`: all its I/O happened in between. A process that
/// disappeared is left out, and a counter that went back counts as zero.
pub fn diferencia(
    a: &Instantanea,
    b: &Instantanea,
    app_de: impl Fn(i32) -> Option<String>,
) -> Vec<(String, u64, u64)> {
    let mut por_app: HashMap<String, (u64, u64)> = HashMap::new();
    for (pid, &(inicio, l, e)) in &b.por_pid {
        let (dl, de) = match a.por_pid.get(pid) {
            Some(&(i0, l0, e0)) if i0 == inicio => (l.saturating_sub(l0), e.saturating_sub(e0)),
            _ => (l, e),
        };
        if dl == 0 && de == 0 {
            continue;
        }
        let Some(app) = app_de(*pid) else {
            continue;
        };
        let s = por_app.entry(app).or_default();
        s.0 += dl;
        s.1 += de;
    }
    let mut v: Vec<(String, u64, u64)> = por_app.into_iter().map(|(n, (l, e))| (n, l, e)).collect();
    v.sort_by(|x, y| y.1.max(y.2).cmp(&x.1.max(x.2)).then_with(|| x.0.cmp(&y.0)));
    v
}

/// What the I/O reader produces: rates per app, most active first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsoApps {
    pub apps: Vec<(AppDe, Tasa)>,
    /// Some processes could not be measured (other users', the system's).
    pub incompletas: bool,
    /// Seconds between the two snapshots, so a rate gives back bytes (D9).
    pub segundos: f64,
}

/// One measurement: the snapshot, the table to name its pids, and whether
/// some processes were left out for lack of permission.
pub type MedidaIo = (Instantanea, Tabla, bool);

/// How many apps a sample carries. The panel shows five.
const APPS_EN_MUESTRA: usize = 20;

/// Panel open on Actividad: a list that follows a copy as it happens.
pub const INTERVALO_IO_PANEL: Duration = Duration::from_secs(2);
/// The D9 growth rule only needs "who wrote the most this minute".
pub const INTERVALO_IO_CRECIMIENTO: Duration = Duration::from_secs(60);
/// Nobody looks: `leer` does nothing, so this is only how soon a flag that
/// turns on is noticed. Opening the panel wakes the scheduler anyway.
const INTERVALO_IO_INACTIVO: Duration = Duration::from_secs(60);

/// Who reads and writes, per app.
///
/// Cost: one `proc_pid_rusage` per process plus the table (two calls per
/// process), a few milliseconds for a few hundred processes. That is why it
/// only runs with the panel open on Actividad (every 2 s), or once a minute
/// while the growth rule (D9) is on, and does nothing otherwise.
pub struct LectorUsoDisco {
    /// The D9 growth rule is on: measure once a minute even with no panel.
    pub crecimiento: Arc<AtomicBool>,
    medir: Box<dyn FnMut() -> Option<MedidaIo> + Send>,
    vista: Cell<Demanda>,
    previa: Option<Instantanea>,
}

impl LectorUsoDisco {
    pub fn nuevo(crecimiento: Arc<AtomicBool>) -> Self {
        Self::con_medida(crecimiento, Box::new(medir_io))
    }

    pub fn con_medida(
        crecimiento: Arc<AtomicBool>,
        medir: Box<dyn FnMut() -> Option<MedidaIo> + Send>,
    ) -> Self {
        LectorUsoDisco {
            crecimiento,
            medir,
            vista: Cell::new(Demanda::default()),
            previa: None,
        }
    }

    fn activo(&self, d: &Demanda) -> bool {
        d.mira(Pestana::Actividad) || self.crecimiento.load(Ordering::Relaxed)
    }
}

impl Lector for LectorUsoDisco {
    fn nombre(&self) -> &'static str {
        "quién usa el disco"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if d.mira(Pestana::Actividad) {
            INTERVALO_IO_PANEL
        } else if self.crecimiento.load(Ordering::Relaxed) {
            INTERVALO_IO_CRECIMIENTO
        } else {
            INTERVALO_IO_INACTIVO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        let d = self.vista.get();
        if !self.activo(&d) {
            self.previa = None;
            return None;
        }
        let (ahora, tabla, incompletas) = (self.medir)()?;
        let previa = self.previa.replace(ahora.clone())?;
        let dt = ahora.en.checked_duration_since(previa.en)?;
        // A baseline from long ago (the panel was closed) says nothing about now.
        if dt.is_zero() || dt > 3 * self.intervalo(&d) {
            return None;
        }
        Some(Muestra::UsoDisco(uso_apps(
            &previa,
            &ahora,
            &tabla,
            incompletas,
        )))
    }
}

/// Rates per app between two snapshots.
pub fn uso_apps(a: &Instantanea, b: &Instantanea, tabla: &Tabla, incompletas: bool) -> UsoApps {
    let segundos = b.en.saturating_duration_since(a.en).as_secs_f64();
    if segundos <= 0.0 {
        return UsoApps {
            apps: Vec::new(),
            incompletas,
            segundos: 0.0,
        };
    }
    let mut apps: HashMap<i32, AppDe> = HashMap::new();
    let mut por_nombre: HashMap<String, AppDe> = HashMap::new();
    for pid in b.por_pid.keys() {
        if let Some(app) = app_y_bundle(*pid, tabla) {
            let e = por_nombre
                .entry(app.nombre.clone())
                .or_insert_with(|| app.clone());
            if e.bundle.is_none() {
                e.bundle = app.bundle.clone();
            }
            apps.insert(*pid, app);
        }
    }
    let mut lista: Vec<(AppDe, Tasa)> =
        diferencia(a, b, |pid| apps.get(&pid).map(|a| a.nombre.clone()))
            .into_iter()
            .filter_map(|(n, l, e)| {
                Some((
                    por_nombre.get(&n)?.clone(),
                    Tasa {
                        lectura: l as f64 / segundos,
                        escritura: e as f64 / segundos,
                    },
                ))
            })
            .collect();
    lista.truncate(APPS_EN_MUESTRA);
    UsoApps {
        apps: lista,
        incompletas,
        segundos,
    }
}

// ---------------------------------------------------------------------------
// FFI. Nothing here may panic: a failed call drops that process, never the
// reader.

#[cfg(target_os = "macos")]
mod ffi {
    use super::Tabla;
    use std::ffi::{c_int, c_void, CStr};

    /// Every pid in the system.
    pub fn pids() -> Vec<i32> {
        // Asked once for the count, then with room for some that start meanwhile.
        let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if n <= 0 {
            return Vec::new();
        }
        let cap = n as usize + 64;
        let mut buf = vec![0i32; cap];
        let bytes = (cap * std::mem::size_of::<i32>()) as c_int;
        let n = unsafe { libc::proc_listallpids(buf.as_mut_ptr().cast::<c_void>(), bytes) };
        if n <= 0 {
            return Vec::new();
        }
        buf.truncate((n as usize).min(cap));
        buf.retain(|&p| p > 0);
        buf
    }

    fn bsdinfo(pid: i32) -> Option<libc::proc_bsdinfo> {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let tam = std::mem::size_of::<libc::proc_bsdinfo>() as c_int;
        let r = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast::<c_void>(),
                tam,
            )
        };
        (r == tam).then_some(info)
    }

    fn ruta(pid: i32) -> Option<String> {
        let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let r =
            unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast::<c_void>(), buf.len() as u32) };
        if r <= 0 {
            return None;
        }
        buf.truncate((r as usize).min(buf.len()));
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    /// pid -> (ppid, executable path), like `ps -axo pid=,ppid=,comm=`.
    pub fn tabla() -> Tabla {
        let mut t = Tabla::new();
        for pid in pids() {
            let Some(info) = bsdinfo(pid) else {
                continue;
            };
            let ruta = ruta(pid).unwrap_or_else(|| {
                // No path (a zombie, a process gone meanwhile): its short name.
                let comm = unsafe { CStr::from_ptr(info.pbi_comm.as_ptr()) };
                comm.to_string_lossy().into_owned()
            });
            t.insert(pid, (info.pbi_ppid as i32, ruta));
        }
        t
    }

    /// The process's resource usage, or the errno: `EPERM` for processes of
    /// other users, `ESRCH` for one that is gone.
    pub fn rusage(pid: i32) -> Result<libc::rusage_info_v4, i32> {
        let mut ri: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        let r = unsafe {
            libc::proc_pid_rusage(
                pid,
                libc::RUSAGE_INFO_V4,
                (&mut ri as *mut libc::rusage_info_v4).cast::<libc::rusage_info_t>(),
            )
        };
        if r == 0 {
            Ok(ri)
        } else {
            Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
        }
    }
}

/// The process table. Empty where it cannot be read.
pub fn tabla() -> Tabla {
    #[cfg(target_os = "macos")]
    {
        ffi::tabla()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Tabla::new()
    }
}

/// A per-process figure from `proc_pid_rusage`, for every process it can be
/// read for. True when some could not, for lack of permission.
#[allow(unused_variables)]
pub fn por_proceso<T>(tabla: &Tabla, sacar: impl Fn(&RusageV4) -> T) -> (Vec<(i32, T)>, bool) {
    #[cfg(target_os = "macos")]
    {
        let mut out = Vec::with_capacity(tabla.len());
        let mut incompletas = false;
        for pid in tabla.keys() {
            match ffi::rusage(*pid) {
                Ok(ri) => out.push((*pid, sacar(&ri))),
                Err(e) if e == libc::EPERM => incompletas = true,
                Err(_) => {}
            }
        }
        (out, incompletas)
    }
    #[cfg(not(target_os = "macos"))]
    {
        (Vec::new(), false)
    }
}

/// `rusage_info_v4` where it exists; a stand-in elsewhere so the pure code
/// compiles on any runner.
#[cfg(target_os = "macos")]
pub type RusageV4 = libc::rusage_info_v4;
#[cfg(not(target_os = "macos"))]
pub struct RusageV4;

/// One I/O snapshot of every process this user may read.
pub fn medir_io() -> Option<MedidaIo> {
    #[cfg(target_os = "macos")]
    {
        let tabla = tabla();
        if tabla.is_empty() {
            return None;
        }
        let (valores, incompletas) = por_proceso(&tabla, |ri| {
            (
                ri.ri_proc_start_abstime,
                ri.ri_diskio_bytesread,
                ri.ri_diskio_byteswritten,
            )
        });
        Some((
            Instantanea {
                en: Instant::now(),
                por_pid: valores.into_iter().collect(),
            },
            tabla,
            incompletas,
        ))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foto(en: Instant, filas: &[(i32, u64, u64, u64)]) -> Instantanea {
        Instantanea {
            en,
            por_pid: filas.iter().map(|&(p, s, l, e)| (p, (s, l, e))).collect(),
        }
    }

    /// pid 10 and 11 are the same app (a helper), 20 another, 30 a bare tool.
    fn tabla_sintetica() -> Tabla {
        parsear_ps(
            "  10     1 /Applications/Editor.app/Contents/MacOS/Editor
   11    10 /Applications/Editor.app/Contents/Frameworks/Ayudante.app/Contents/MacOS/Ayudante
   20     1 /Applications/Navegador.app/Contents/MacOS/Navegador
   30     1 /usr/bin/herramienta
",
        )
    }

    fn nombre(t: &Tabla) -> impl Fn(i32) -> Option<String> + '_ {
        move |pid| app_de(pid, t)
    }

    #[test]
    fn el_bundle_es_el_de_fuera_y_su_nombre_el_de_la_app() {
        let t = tabla_sintetica();
        let a = app_y_bundle(11, &t).unwrap();
        assert_eq!(a.nombre, "Editor");
        assert_eq!(a.bundle.as_deref(), Some("/Applications/Editor.app"));
        let h = app_y_bundle(30, &t).unwrap();
        assert_eq!(h.nombre, "herramienta");
        assert_eq!(h.bundle, None);
        assert_eq!(app_en_ruta("/usr/bin/x"), None);
    }

    #[test]
    fn diferencia_resta_y_suma_los_ayudantes_en_su_app() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[(10, 1, 100, 100), (11, 1, 0, 0), (20, 1, 0, 0)]);
        let b = foto(t0, &[(10, 1, 150, 300), (11, 1, 50, 0), (20, 1, 10, 0)]);
        assert_eq!(
            diferencia(&a, &b, nombre(&t)),
            vec![("Editor".into(), 100, 200), ("Navegador".into(), 10, 0)]
        );
    }

    #[test]
    fn un_pid_reutilizado_es_un_proceso_nuevo() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[(20, 1, 5_000, 5_000)]);
        // Same pid, another start: its counters start from zero, not from 5 000.
        let b = foto(t0, &[(20, 2, 300, 0)]);
        assert_eq!(
            diferencia(&a, &b, nombre(&t)),
            vec![("Navegador".into(), 300, 0)]
        );
    }

    #[test]
    fn un_proceso_desaparecido_no_cuenta_y_uno_nuevo_cuenta_entero() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[(10, 1, 100, 100)]);
        let b = foto(t0, &[(30, 1, 0, 70)]);
        assert_eq!(
            diferencia(&a, &b, nombre(&t)),
            vec![("herramienta".into(), 0, 70)]
        );
    }

    #[test]
    fn un_contador_que_baja_cuenta_como_cero() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[(10, 1, 100, 100), (20, 1, 10, 10)]);
        let b = foto(t0, &[(10, 1, 50, 40), (20, 1, 20, 10)]);
        assert_eq!(
            diferencia(&a, &b, nombre(&t)),
            vec![("Navegador".into(), 10, 0)]
        );
    }

    #[test]
    fn el_orden_va_por_el_mayor_de_lectura_y_escritura() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[]);
        // Navegador reads 90; Editor writes 100; herramienta reads and writes 60.
        let b = foto(t0, &[(10, 1, 0, 100), (20, 1, 90, 0), (30, 1, 60, 60)]);
        let orden: Vec<String> = diferencia(&a, &b, nombre(&t))
            .into_iter()
            .map(|x| x.0)
            .collect();
        assert_eq!(orden, vec!["Editor", "Navegador", "herramienta"]);
    }

    #[test]
    fn se_corta_a_n_apps() {
        let lista: Vec<(AppDe, u64)> = (0..8)
            .map(|i| {
                (
                    AppDe {
                        nombre: format!("App {i}"),
                        bundle: None,
                    },
                    i,
                )
            })
            .collect();
        let top = ordenar(lista, |v| *v as f64, 5);
        assert_eq!(top.len(), 5);
        assert_eq!(top[0].0.nombre, "App 7");
    }

    #[test]
    fn agrupar_suma_por_app_y_guarda_el_bundle() {
        let t = tabla_sintetica();
        let g = ordenar(
            agrupar(&[(10, 3u64), (11, 4), (30, 1), (99, 50)], &t),
            |v| *v as f64,
            10,
        );
        assert_eq!(g.len(), 2, "un pid fuera de la tabla no se atribuye");
        assert_eq!(g[0].0.nombre, "Editor");
        assert_eq!(g[0].1, 7);
        assert_eq!(g[0].0.bundle.as_deref(), Some("/Applications/Editor.app"));
    }

    #[test]
    fn el_id_de_una_app_nunca_es_una_ruta() {
        let editor = AppDe {
            nombre: "Editor".into(),
            bundle: Some("/Applications/Editor.app".into()),
        };
        let suelto = AppDe {
            nombre: "herramienta".into(),
            bundle: None,
        };
        let icono = |r: &Path| crate::iconos::id_de(r);
        assert!(id_app(&editor, &icono).starts_with("app:Editor:"));
        let id = id_app(&suelto, &icono);
        assert!(id.starts_with("proc:") && !id.contains('/'));
    }

    #[test]
    fn uso_apps_da_tasas_por_segundo() {
        let t = tabla_sintetica();
        let t0 = Instant::now();
        let a = foto(t0, &[(10, 1, 0, 0)]);
        let b = foto(t0 + Duration::from_secs(2), &[(10, 1, 200, 4_000)]);
        let u = uso_apps(&a, &b, &t, true);
        assert!(u.incompletas);
        assert_eq!(u.apps.len(), 1);
        assert_eq!(
            u.apps[0].0.bundle.as_deref(),
            Some("/Applications/Editor.app")
        );
        assert_eq!(
            u.apps[0].1,
            Tasa {
                lectura: 100.0,
                escritura: 2_000.0
            }
        );
    }

    #[test]
    fn el_lector_no_mide_si_nadie_mira_y_necesita_dos_fotos() {
        use std::sync::Mutex;
        let llamadas = Arc::new(Mutex::new(0u32));
        let cuenta = Arc::clone(&llamadas);
        let t0 = Instant::now();
        let mut l = LectorUsoDisco::con_medida(
            Arc::new(AtomicBool::new(false)),
            Box::new(move || {
                let mut n = cuenta.lock().unwrap();
                *n += 1;
                let en = t0 + Duration::from_secs(2 * *n as u64);
                Some((
                    foto(en, &[(10, 1, 0, 100 * *n as u64)]),
                    tabla_sintetica(),
                    false,
                ))
            }),
        );
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_IO_INACTIVO);
        assert!(l.leer().is_none());
        assert_eq!(
            *llamadas.lock().unwrap(),
            0,
            "con el panel cerrado no se mide"
        );

        let abierto = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Actividad),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&abierto), INTERVALO_IO_PANEL);
        assert!(l.leer().is_none(), "la primera foto solo es la base");
        match l.leer() {
            Some(Muestra::UsoDisco(u)) => {
                assert_eq!(u.apps[0].0.nombre, "Editor");
                assert_eq!(u.apps[0].1.escritura, 50.0);
            }
            otra => panic!("esperaba UsoDisco, llegó {otra:?}"),
        }

        l.crecimiento.store(true, Ordering::Relaxed);
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_IO_CRECIMIENTO);
    }
}
