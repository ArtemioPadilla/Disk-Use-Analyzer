//! Disk read and write activity, per physical disk (D3).
//!
//! Each mounted volume leads to its physical disk through IOKit: from the
//! `IOMedia` of its BSD name, breadth-first over its parents in the service
//! plane, to the first `IOBlockStorageDriver`. That driver keeps the lifetime
//! counters ("Statistics" → "Bytes (Read)" / "Bytes (Write)"). Volumes are
//! grouped by the driver's registry id, so the volumes of one APFS container
//! do not show the same activity twice.
//!
//! The rate is the difference of two readings over the time between them; the
//! last 120 one-second samples of each disk stay in memory for the panel's
//! chart, and never go to the history.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use crate::estado_panel::{ActividadPanel, AppUso, DiscoFisicoPanel, Tasa};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};
use crate::procesos::{self, AppDe, UsoApps};
use crate::textos::{self, Idioma};

/// Lifetime counters of one physical disk at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contadores {
    pub leidos: u64,
    pub escritos: u64,
    pub en: Instant,
}

/// Bytes per second read and written between two readings. `None` when the
/// counters went back (the disk was reconnected) or no time passed.
pub fn tasa(antes: &Contadores, ahora: &Contadores) -> Option<(f64, f64)> {
    let dt = ahora.en.checked_duration_since(antes.en)?.as_secs_f64();
    if dt <= 0.0 || ahora.leidos < antes.leidos || ahora.escritos < antes.escritos {
        return None;
    }
    Some((
        (ahora.leidos - antes.leidos) as f64 / dt,
        (ahora.escritos - antes.escritos) as f64 / dt,
    ))
}

/// A rate as the menu writes it, the Rust twin of `formatoTasa` in
/// `web/src/lib/format.ts` (both are tested against
/// `web/src/lib/fixtures/formato-tasa.json`): whole KB/s below 1000 KB/s, one
/// decimal below 100 MB/s, whole MB/s below 1000 MB/s, then GB/s with one
/// decimal. Binary units, as every size in the app. The decimal separator is
/// the app's language's.
pub fn formato_tasa(bytes_por_s: f64) -> String {
    formato_tasa_en(bytes_por_s, textos::actual())
}

/// What `formato_tasa` writes in a given language.
pub fn formato_tasa_en(bytes_por_s: f64, idioma: Idioma) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = if bytes_por_s.is_finite() && bytes_por_s > 0.0 {
        bytes_por_s
    } else {
        0.0
    };
    let coma = |x: f64| textos::decimal_en(format!("{x:.1}"), idioma);
    let kb = (b / KIB).round();
    if kb < 1000.0 {
        return format!("{kb:.0} KB/s");
    }
    let mb = b / MIB;
    if mb < 100.0 {
        let una = (mb * 10.0).round() / 10.0;
        return if una < 100.0 {
            format!("{} MB/s", coma(una))
        } else {
            format!("{una:.0} MB/s")
        };
    }
    if mb.round() < 1000.0 {
        return format!("{:.0} MB/s", mb.round());
    }
    // Rounded by hand: `{:.1}` rounds exact ties to even, `toFixed` up.
    format!("{} GB/s", coma(((b / GIB) * 10.0).round() / 10.0))
}

/// The last `capacidad` samples of something read every `paso`, oldest
/// first. A reading after a longer gap first pushes one `None` per missing
/// sample, so the chart's time axis stays true when the reader slowed down.
#[derive(Debug, Clone)]
pub struct Anillo<T> {
    muestras: VecDeque<Option<T>>,
    capacidad: usize,
    paso: Duration,
}

impl<T: Copy> Anillo<T> {
    pub fn nuevo(capacidad: usize, paso: Duration) -> Self {
        Anillo {
            muestras: VecDeque::with_capacity(capacidad),
            capacidad,
            paso,
        }
    }

    /// `desde_la_anterior`: time since the previous sample, `None` for the first.
    pub fn empujar(&mut self, desde_la_anterior: Option<Duration>, valor: Option<T>) {
        if let Some(dt) = desde_la_anterior {
            let pasos = (dt.as_secs_f64() / self.paso.as_secs_f64()).round() as usize;
            for _ in 0..pasos.saturating_sub(1).min(self.capacidad) {
                self.muestras.push_back(None);
            }
        }
        self.muestras.push_back(valor);
        while self.muestras.len() > self.capacidad {
            self.muestras.pop_front();
        }
    }

    pub fn serie(&self) -> Vec<Option<T>> {
        self.muestras.iter().copied().collect()
    }
}

/// Samples kept per disk: two minutes at one per second.
pub const MUESTRAS: usize = 120;

/// One physical disk as read now: raw counters, before any rate.
#[derive(Debug, Clone, PartialEq)]
pub struct LecturaDisco {
    /// Registry id of its `IOBlockStorageDriver`.
    pub id: u64,
    pub nombre: String,
    /// Names of the volumes on it that Finder shows.
    pub volumenes: Vec<String>,
    pub leidos: u64,
    pub escritos: u64,
}

/// One physical disk with its rates, what `Muestra::Actividad` carries.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoActividad {
    pub id: u64,
    pub nombre: String,
    pub volumenes: Vec<String>,
    pub actual: Option<Tasa>,
    pub serie: Vec<Option<Tasa>>,
    pub leidos: u64,
    pub escritos: u64,
}

/// The panel's id of a physical disk: its driver's registry id, which is no
/// path and stays the same while the disk is connected.
pub fn id_disco(registro: u64) -> String {
    format!("disco:{registro:x}")
}

/// Turns readings into rates, keeping the previous counters and the rings.
#[derive(Debug, Default)]
pub struct Seguimiento {
    previos: HashMap<u64, Contadores>,
    anillos: HashMap<u64, Anillo<Tasa>>,
}

impl Seguimiento {
    pub fn registrar(&mut self, lecturas: Vec<LecturaDisco>, en: Instant) -> Vec<DiscoActividad> {
        let vigentes: HashSet<u64> = lecturas.iter().map(|l| l.id).collect();
        self.previos.retain(|id, _| vigentes.contains(id));
        self.anillos.retain(|id, _| vigentes.contains(id));
        lecturas
            .into_iter()
            .map(|l| {
                let ahora = Contadores {
                    leidos: l.leidos,
                    escritos: l.escritos,
                    en,
                };
                let previo = self.previos.insert(l.id, ahora);
                let actual = previo
                    .as_ref()
                    .and_then(|p| tasa(p, &ahora))
                    .map(|(lectura, escritura)| Tasa { lectura, escritura });
                let anillo = self
                    .anillos
                    .entry(l.id)
                    .or_insert_with(|| Anillo::nuevo(MUESTRAS, INTERVALO_RAPIDO));
                anillo.empujar(previo.and_then(|p| en.checked_duration_since(p.en)), actual);
                DiscoActividad {
                    id: l.id,
                    nombre: l.nombre,
                    volumenes: l.volumenes,
                    actual,
                    serie: anillo.serie(),
                    leidos: l.leidos,
                    escritos: l.escritos,
                }
            })
            .collect()
    }
}

/// Volumes on the same driver make one disk, in the order first seen. Only
/// the volumes Finder shows are named; a disk with none of those is left out
/// (a disk image's helper, a recovery partition).
pub fn agrupar_volumenes(volumenes: &[(u64, String, bool)]) -> Vec<(u64, Vec<String>)> {
    let mut out: Vec<(u64, Vec<String>)> = Vec::new();
    for (id, nombre, se_ve) in volumenes {
        let i = match out.iter().position(|(d, _)| d == id) {
            Some(i) => i,
            None => {
                out.push((*id, Vec::new()));
                out.len() - 1
            }
        };
        if *se_ve && !out[i].1.contains(nombre) {
            out[i].1.push(nombre.clone());
        }
    }
    out.retain(|(_, v)| !v.is_empty());
    out
}

// ---------------------------------------------------------------------------
// From a volume to its driver, over any registry. Pure, so a synthetic graph
// tests it; IOKit is one implementation.

pub trait Registro {
    type Nodo;
    /// Registry id; `None` if it cannot be read (the node is then skipped).
    fn id(&self, n: &Self::Nodo) -> Option<u64>;
    fn padres(&self, n: &Self::Nodo) -> Vec<Self::Nodo>;
    fn es_driver(&self, n: &Self::Nodo) -> bool;
}

/// At most this many nodes are looked at: a registry is a DAG, and a broken
/// one must not keep the reader busy.
pub const TOPE_NODOS: usize = 256;

/// The `IOBlockStorageDriver` above `inicio`, breadth-first over its parents.
/// Two drivers at the same depth (a volume spread over two disks, as a Fusion
/// drive) give none: its activity is not one disk's.
pub fn buscar_driver<R: Registro>(r: &R, inicio: R::Nodo) -> Option<R::Nodo> {
    let mut vistos: HashSet<u64> = HashSet::new();
    let mut nivel = vec![inicio];
    let mut mirados = 0usize;
    while !nivel.is_empty() {
        let mut drivers: Vec<(u64, R::Nodo)> = Vec::new();
        let mut siguiente = Vec::new();
        for n in nivel {
            let Some(id) = r.id(&n) else {
                continue;
            };
            if !vistos.insert(id) {
                continue;
            }
            mirados += 1;
            if mirados > TOPE_NODOS {
                return None;
            }
            if r.es_driver(&n) {
                drivers.push((id, n));
            } else {
                siguiente.extend(r.padres(&n));
            }
        }
        match drivers.len() {
            0 => nivel = siguiente,
            1 => return drivers.pop().map(|(_, n)| n),
            _ => return None,
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The reader.

/// With the panel on Actividad, or the label showing activity: a live rate.
pub const INTERVALO_RAPIDO: Duration = Duration::from_secs(1);
/// Otherwise once a minute, enough for the history: the minute's average is
/// the difference of the lifetime counters.
pub const INTERVALO_LENTO: Duration = Duration::from_secs(60);

/// Disk activity.
///
/// Cost: one `getfsstat` and one IOKit property read per physical disk, tens
/// of microseconds; resolving a new volume's driver walks a few registry
/// nodes once and is cached. Cheap enough for 1 s, but 1 s is only useful
/// when someone looks: the Actividad tab, or the label or second item showing
/// rates (`Demanda::etiqueta_actividad`, B2/B3). Otherwise 60 s.
pub struct LectorActividad {
    fuente: Box<dyn FnMut() -> Option<Vec<LecturaDisco>> + Send>,
    seguimiento: Seguimiento,
}

impl LectorActividad {
    pub fn nuevo() -> Self {
        #[cfg(target_os = "macos")]
        {
            let mut discos = iokit::Discos::default();
            Self::con_fuente(Box::new(move || discos.leer()))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::con_fuente(Box::new(|| None))
        }
    }

    pub fn con_fuente(fuente: Box<dyn FnMut() -> Option<Vec<LecturaDisco>> + Send>) -> Self {
        LectorActividad {
            fuente,
            seguimiento: Seguimiento::default(),
        }
    }
}

impl Lector for LectorActividad {
    fn nombre(&self) -> &'static str {
        "actividad del disco"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        if d.mira(Pestana::Actividad) || d.etiqueta_actividad {
            INTERVALO_RAPIDO
        } else {
            INTERVALO_LENTO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        let lecturas = (self.fuente)()?;
        Some(Muestra::Actividad(
            self.seguimiento.registrar(lecturas, Instant::now()),
        ))
    }
}

// ---------------------------------------------------------------------------
// The panel.

/// Apps the panel lists.
pub const APPS_EN_PANEL: usize = 5;

fn sumar(a: Option<Tasa>, b: Option<Tasa>) -> Option<Tasa> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(a), Some(b)) => Some(Tasa {
            lectura: a.lectura + b.lectura,
            escritura: a.escritura + b.escritura,
        }),
    }
}

/// The whole machine's series: each disk's, aligned by their newest sample.
fn serie_total(discos: &[DiscoActividad]) -> Vec<Option<Tasa>> {
    let largo = discos.iter().map(|d| d.serie.len()).max().unwrap_or(0);
    (0..largo)
        .map(|i| {
            discos.iter().fold(None, |acc, d| {
                let desde_el_final = largo - i;
                let v = d
                    .serie
                    .len()
                    .checked_sub(desde_el_final)
                    .and_then(|j| d.serie[j]);
                sumar(acc, v)
            })
        })
        .collect()
}

/// The Actividad tab. Only names, figures and opaque ids: `icono` gives an
/// app's icon id (`Iconos::registrar`), `ver` the menu id of "Mostrar en
/// Finder" for an app bundle; menu ids are turned into panel tokens here.
pub fn actividad_panel(
    discos: &[DiscoActividad],
    apps: Option<&UsoApps>,
    icono: &dyn Fn(&std::path::Path) -> String,
    ver: &dyn Fn(&AppDe) -> Option<String>,
) -> ActividadPanel {
    let id_panel = crate::estado_panel::id_panel;
    ActividadPanel {
        actual: discos.iter().fold(None, |acc, d| sumar(acc, d.actual)),
        serie: serie_total(discos),
        discos: discos
            .iter()
            .map(|d| DiscoFisicoPanel {
                id: id_disco(d.id),
                nombre: d.nombre.clone(),
                volumenes: d.volumenes.clone(),
                actual: d.actual,
                serie: d.serie.clone(),
                leidos_total: d.leidos,
                escritos_total: d.escritos,
            })
            .collect(),
        apps: apps.map(|u| {
            u.apps
                .iter()
                .take(APPS_EN_PANEL)
                .map(|(app, t)| AppUso {
                    id: procesos::id_app(app, icono),
                    nombre: app.nombre.clone(),
                    lectura: t.lectura,
                    escritura: t.escritura,
                    ver: app
                        .bundle
                        .as_ref()
                        .and_then(|_| ver(app))
                        .map(|id| id_panel(&id)),
                })
                .collect()
        }),
        apps_incompletas: apps.is_some_and(|u| u.incompletas),
        monitor: Some(id_panel(&crate::monitor::id("disco"))),
    }
}

/// The panel id of the physical disk a volume lives on (`VolumenPanel.disco`),
/// from its BSD name ("disk3s1"). Walks the registry once: cache it.
pub fn disco_de_volumen(bsd: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        iokit::driver_id(bsd).map(id_disco)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bsd;
        None
    }
}

// ---------------------------------------------------------------------------
// IOKit. Nothing here may panic or block: a call that fails leaves that disk
// out of this reading.

#[cfg(target_os = "macos")]
mod iokit {
    use super::{agrupar_volumenes, buscar_driver, LecturaDisco, Registro};
    use std::collections::{HashMap, HashSet};
    use std::ffi::{c_char, CStr, CString};

    use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_io_kit::{
        io_object_t, kIOMainPortDefault, kIOServicePlane, IOBSDNameMatching, IOIteratorNext,
        IOObjectConformsTo, IOObjectRelease, IORegistryEntryCreateCFProperty,
        IORegistryEntryGetParentIterator, IORegistryEntryGetRegistryEntryID,
        IOServiceGetMatchingService,
    };

    /// An IOKit object we hold a reference to, released when dropped.
    pub struct Objeto(io_object_t);

    impl Drop for Objeto {
        fn drop(&mut self) {
            if self.0 != 0 {
                IOObjectRelease(self.0);
            }
        }
    }

    /// IOKit takes class and plane names as fixed 128-byte buffers.
    fn nombre_io(s: &CStr) -> [c_char; 128] {
        let mut buf = [0 as c_char; 128];
        for (d, b) in buf.iter_mut().zip(s.to_bytes().iter().take(127)) {
            *d = *b as c_char;
        }
        buf
    }

    pub struct IoKit;

    impl Registro for IoKit {
        type Nodo = Objeto;
        fn id(&self, n: &Objeto) -> Option<u64> {
            let mut id = 0u64;
            let r = unsafe { IORegistryEntryGetRegistryEntryID(n.0, &mut id) };
            (r == libc::KERN_SUCCESS).then_some(id)
        }
        fn padres(&self, n: &Objeto) -> Vec<Objeto> {
            let mut plano = nombre_io(kIOServicePlane);
            let mut it: io_object_t = 0;
            let r = unsafe { IORegistryEntryGetParentIterator(n.0, &mut plano, &mut it) };
            if r != libc::KERN_SUCCESS || it == 0 {
                return Vec::new();
            }
            let it = Objeto(it);
            let mut out = Vec::new();
            // Bounded like the search: an iterator never yields this many parents.
            for _ in 0..super::TOPE_NODOS {
                let p = IOIteratorNext(it.0);
                if p == 0 {
                    break;
                }
                out.push(Objeto(p));
            }
            out
        }
        fn es_driver(&self, n: &Objeto) -> bool {
            let mut clase = nombre_io(c"IOBlockStorageDriver");
            unsafe { IOObjectConformsTo(n.0, &mut clase) }
        }
    }

    fn driver_de(bsd: &str) -> Option<(u64, Objeto)> {
        let nombre = CString::new(bsd).ok()?;
        let puerto = unsafe { kIOMainPortDefault };
        let dicc = unsafe { IOBSDNameMatching(puerto, 0, nombre.as_ptr()) }?;
        // The matching dictionary is consumed by the call.
        let dicc: CFRetained<CFDictionary> = unsafe { CFRetained::cast_unchecked(dicc) };
        let media = unsafe { IOServiceGetMatchingService(puerto, Some(dicc)) };
        if media == 0 {
            return None;
        }
        let driver = buscar_driver(&IoKit, Objeto(media))?;
        Some((IoKit.id(&driver)?, driver))
    }

    pub fn driver_id(bsd: &str) -> Option<u64> {
        driver_de(bsd).map(|(id, _)| id)
    }

    fn propiedad(o: &Objeto, clave: &'static str) -> Option<CFRetained<CFType>> {
        let clave = CFString::from_static_str(clave);
        unsafe { IORegistryEntryCreateCFProperty(o.0, Some(&clave), None, 0) }
    }

    fn en_diccionario(d: &CFDictionary, clave: &'static str) -> Option<CFRetained<CFType>> {
        let d: &CFDictionary<CFString, CFType> = unsafe { d.cast_unchecked() };
        d.get(&CFString::from_static_str(clave))
    }

    fn numero(v: CFRetained<CFType>) -> Option<u64> {
        let n = v.downcast::<CFNumber>().ok()?.as_i64()?;
        u64::try_from(n).ok()
    }

    /// "Bytes (Read)" and "Bytes (Write)" of a driver, since boot.
    fn contadores(driver: &Objeto) -> Option<(u64, u64)> {
        let stats = propiedad(driver, "Statistics")?
            .downcast::<CFDictionary>()
            .ok()?;
        Some((
            numero(en_diccionario(&stats, "Bytes (Read)")?)?,
            numero(en_diccionario(&stats, "Bytes (Write)")?)?,
        ))
    }

    /// The disk's model, from the device above the driver.
    fn producto(driver: &Objeto) -> Option<String> {
        let dispositivo = IoKit.padres(driver).into_iter().next()?;
        let c = propiedad(&dispositivo, "Device Characteristics")?
            .downcast::<CFDictionary>()
            .ok()?;
        let nombre = en_diccionario(&c, "Product Name")?
            .downcast::<CFString>()
            .ok()?;
        let nombre = nombre.to_string().trim().to_string();
        (!nombre.is_empty()).then_some(nombre)
    }

    /// Local volumes backed by a disk: (BSD name, mount point, Finder shows it).
    /// `getfsstat` into our own buffer: `getmntinfo` shares a static one.
    fn montajes() -> Vec<(String, String, bool)> {
        let n = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        if n <= 0 {
            return Vec::new();
        }
        let cap = n as usize + 8;
        let mut buf: Vec<libc::statfs> = Vec::with_capacity(cap);
        let bytes = (cap * std::mem::size_of::<libc::statfs>()) as libc::c_int;
        let n = unsafe { libc::getfsstat(buf.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
        if n <= 0 {
            return Vec::new();
        }
        unsafe { buf.set_len((n as usize).min(cap)) };
        buf.iter()
            .filter(|f| f.f_flags & libc::MNT_LOCAL as u32 != 0)
            .filter_map(|f| {
                let desde = unsafe { CStr::from_ptr(f.f_mntfromname.as_ptr()) }.to_string_lossy();
                let bsd = desde.strip_prefix("/dev/")?.to_string();
                if !bsd.starts_with("disk") {
                    return None;
                }
                let punto = unsafe { CStr::from_ptr(f.f_mntonname.as_ptr()) }
                    .to_string_lossy()
                    .into_owned();
                Some((bsd, punto, f.f_flags & libc::MNT_DONTBROWSE as u32 == 0))
            })
            .collect()
    }

    /// The name Finder gives a mounted volume.
    fn nombre_volumen(punto: &str) -> String {
        use objc2_foundation::{NSFileManager, NSString};
        NSFileManager::defaultManager()
            .displayNameAtPath(&NSString::from_str(punto))
            .to_string()
    }

    /// What stays between readings: each volume's driver, each driver held
    /// open, and the names already asked for.
    #[derive(Default)]
    pub struct Discos {
        drivers: HashMap<String, Option<u64>>,
        objetos: HashMap<u64, Objeto>,
        nombres: HashMap<String, String>,
        productos: HashMap<u64, Option<String>>,
    }

    impl Discos {
        pub fn leer(&mut self) -> Option<Vec<LecturaDisco>> {
            let montajes = montajes();
            if montajes.is_empty() {
                return None;
            }
            let vigentes: HashSet<&str> = montajes.iter().map(|m| m.0.as_str()).collect();
            self.drivers
                .retain(|bsd, _| vigentes.contains(bsd.as_str()));
            self.nombres
                .retain(|punto, _| montajes.iter().any(|m| &m.1 == punto));
            let mut volumenes = Vec::new();
            for (bsd, punto, se_ve) in &montajes {
                let objetos = &mut self.objetos;
                let id = *self.drivers.entry(bsd.clone()).or_insert_with(|| {
                    let (id, o) = driver_de(bsd)?;
                    objetos.entry(id).or_insert(o);
                    Some(id)
                });
                let Some(id) = id else {
                    continue;
                };
                let nombre = if *se_ve {
                    self.nombres
                        .entry(punto.clone())
                        .or_insert_with(|| nombre_volumen(punto))
                        .clone()
                } else {
                    String::new()
                };
                volumenes.push((id, nombre, *se_ve));
            }
            let usados: HashSet<u64> = self.drivers.values().flatten().copied().collect();
            self.objetos.retain(|id, _| usados.contains(id));
            self.productos.retain(|id, _| usados.contains(id));
            let mut out = Vec::new();
            for (id, nombres) in agrupar_volumenes(&volumenes) {
                let Some(driver) = self.objetos.get(&id) else {
                    continue;
                };
                let Some((leidos, escritos)) = contadores(driver) else {
                    continue;
                };
                let producto = self
                    .productos
                    .entry(id)
                    .or_insert_with(|| producto(driver))
                    .clone();
                out.push(LecturaDisco {
                    id,
                    nombre: producto.unwrap_or_else(|| nombres[0].clone()),
                    volumenes: nombres,
                    leidos,
                    escritos,
                });
            }
            Some(out)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Shape only, never values: the boot disk gives counters, and what
        /// was written does not go down between two readings.
        #[test]
        fn el_disco_de_arranque_da_contadores_que_no_bajan() {
            let mut d = Discos::default();
            let a = d.leer().expect("hay volúmenes locales");
            assert!(!a.is_empty(), "al menos el disco de arranque");
            let b = d.leer().unwrap();
            let (x, y) = (&a[0], b.iter().find(|l| l.id == a[0].id).unwrap());
            assert!(y.escritos >= x.escritos && y.leidos >= x.leidos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(leidos: u64, escritos: u64, en: Instant) -> Contadores {
        Contadores {
            leidos,
            escritos,
            en,
        }
    }

    #[test]
    fn tasa_normal() {
        let t0 = Instant::now();
        let r = tasa(
            &c(1_000, 0, t0),
            &c(3_000, 500, t0 + Duration::from_secs(2)),
        );
        assert_eq!(r, Some((1_000.0, 250.0)));
    }

    #[test]
    fn tasa_con_contadores_que_retroceden_es_none() {
        let t0 = Instant::now();
        let s = t0 + Duration::from_secs(1);
        assert_eq!(tasa(&c(1_000, 10, t0), &c(10, 20, s)), None);
        assert_eq!(tasa(&c(10, 1_000, t0), &c(20, 10, s)), None);
    }

    #[test]
    fn tasa_sin_tiempo_es_none() {
        let t0 = Instant::now();
        assert_eq!(tasa(&c(0, 0, t0), &c(10, 10, t0)), None);
        assert_eq!(
            tasa(&c(0, 0, t0 + Duration::from_secs(1)), &c(10, 10, t0)),
            None
        );
    }

    #[derive(serde::Deserialize)]
    struct CasoTasa {
        bytes_por_segundo: f64,
        texto: String,
    }

    #[test]
    fn formato_tasa_como_el_frontend() {
        let casos: Vec<CasoTasa> = serde_json::from_str(include_str!(
            "../../../web/src/lib/fixtures/formato-tasa.json"
        ))
        .unwrap();
        assert!(casos.len() >= 10);
        for caso in casos {
            assert_eq!(
                formato_tasa(caso.bytes_por_segundo),
                caso.texto,
                "{} B/s",
                caso.bytes_por_segundo
            );
        }
        assert_eq!(formato_tasa(f64::NAN), "0 KB/s");
        assert_eq!(formato_tasa(-5.0), "0 KB/s");
    }

    #[test]
    fn en_ingles_la_tasa_lleva_punto_decimal() {
        let mb = 1024.0 * 1024.0;
        assert_eq!(formato_tasa_en(12.5 * mb, Idioma::En), "12.5 MB/s");
        assert_eq!(formato_tasa_en(12.5 * mb, Idioma::Es), "12,5 MB/s");
        assert_eq!(formato_tasa_en(1.5 * 1024.0 * mb, Idioma::En), "1.5 GB/s");
    }

    // A synthetic registry: node id -> (parents, is a driver).
    struct Grafo(HashMap<u64, (Vec<u64>, bool)>);

    impl Registro for Grafo {
        type Nodo = u64;
        fn id(&self, n: &u64) -> Option<u64> {
            self.0.contains_key(n).then_some(*n)
        }
        fn padres(&self, n: &u64) -> Vec<u64> {
            self.0.get(n).map(|x| x.0.clone()).unwrap_or_default()
        }
        fn es_driver(&self, n: &u64) -> bool {
            self.0.get(n).is_some_and(|x| x.1)
        }
    }

    fn grafo(nodos: &[(u64, &[u64], bool)]) -> Grafo {
        Grafo(
            nodos
                .iter()
                .map(|(n, p, d)| (*n, (p.to_vec(), *d)))
                .collect(),
        )
    }

    #[test]
    fn el_driver_directo() {
        let g = grafo(&[(1, &[2], false), (2, &[], true)]);
        assert_eq!(buscar_driver(&g, 1), Some(2));
    }

    #[test]
    fn el_driver_varios_niveles_arriba() {
        // volume -> container -> scheme -> partition media -> whole media -> driver
        let g = grafo(&[
            (1, &[2], false),
            (2, &[3], false),
            (3, &[4, 9], false),
            (9, &[], false),
            (4, &[5], false),
            (5, &[6], false),
            (6, &[7], true),
            (7, &[], false),
        ]);
        assert_eq!(buscar_driver(&g, 1), Some(6));
    }

    #[test]
    fn un_ciclo_no_cuelga_la_busqueda() {
        let g = grafo(&[(1, &[2], false), (2, &[3], false), (3, &[1], false)]);
        assert_eq!(buscar_driver(&g, 1), None);
        let g = grafo(&[(1, &[2], false), (2, &[1, 3], false), (3, &[], true)]);
        assert_eq!(buscar_driver(&g, 1), Some(3));
    }

    #[test]
    fn dos_drivers_no_dan_ninguno() {
        let g = grafo(&[(1, &[2, 3], false), (2, &[], true), (3, &[], true)]);
        assert_eq!(buscar_driver(&g, 1), None);
    }

    #[test]
    fn el_tope_de_nodos_corta_un_grafo_enorme() {
        // A long chain with the driver past the cap.
        let mut nodos: Vec<(u64, Vec<u64>, bool)> =
            (0..400u64).map(|i| (i, vec![i + 1], false)).collect();
        nodos.push((400, vec![], true));
        let g = Grafo(nodos.into_iter().map(|(n, p, d)| (n, (p, d))).collect());
        assert_eq!(buscar_driver(&g, 0), None);
        assert_eq!(buscar_driver(&g, 300), Some(400));
    }

    #[test]
    fn dos_volumenes_del_mismo_disco_son_una_fila() {
        let v = vec![
            (7, "Interno".to_string(), true),
            (7, String::new(), false),
            (9, "Externo".to_string(), true),
            (7, "Datos".to_string(), true),
            (8, String::new(), false),
        ];
        assert_eq!(
            agrupar_volumenes(&v),
            vec![
                (7, vec!["Interno".to_string(), "Datos".to_string()]),
                (9, vec!["Externo".to_string()]),
            ]
        );
    }

    #[test]
    fn el_anillo_guarda_120_y_marca_huecos() {
        let mut a: Anillo<u32> = Anillo::nuevo(MUESTRAS, INTERVALO_RAPIDO);
        a.empujar(None, None);
        for i in 0..200 {
            a.empujar(Some(Duration::from_secs(1)), Some(i));
        }
        let s = a.serie();
        assert_eq!(s.len(), MUESTRAS);
        assert_eq!(s.last(), Some(&Some(199)));
        // Back from 60 s readings: 59 gaps, then the sample.
        a.empujar(Some(Duration::from_secs(60)), Some(7));
        let s = a.serie();
        assert_eq!(s.len(), MUESTRAS);
        assert_eq!(
            s[MUESTRAS - 60..MUESTRAS - 1]
                .iter()
                .filter(|x| x.is_none())
                .count(),
            59
        );
        assert_eq!(s.last(), Some(&Some(7)));
    }

    fn lectura(id: u64, leidos: u64, escritos: u64) -> LecturaDisco {
        LecturaDisco {
            id,
            nombre: format!("Disco {id}"),
            volumenes: vec![format!("Volumen {id}")],
            leidos,
            escritos,
        }
    }

    #[test]
    fn el_seguimiento_da_tasas_y_olvida_los_discos_que_se_van() {
        let mut s = Seguimiento::default();
        let t0 = Instant::now();
        let a = s.registrar(vec![lectura(1, 0, 0), lectura(2, 0, 0)], t0);
        assert_eq!(a[0].actual, None, "la primera lectura no tiene tasa");
        let b = s.registrar(vec![lectura(1, 2_048, 1_024)], t0 + Duration::from_secs(1));
        assert_eq!(b.len(), 1);
        assert_eq!(
            b[0].actual,
            Some(Tasa {
                lectura: 2_048.0,
                escritura: 1_024.0
            })
        );
        assert_eq!(b[0].serie.len(), 2);
        // Disk 2 comes back: no rate against its old counters.
        let c = s.registrar(vec![lectura(2, 50, 50)], t0 + Duration::from_secs(2));
        assert_eq!(c[0].actual, None);
    }

    #[test]
    fn el_intervalo_es_de_un_segundo_solo_si_alguien_mira() {
        let l = LectorActividad::con_fuente(Box::new(|| None));
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_LENTO);
        let otra_pestana = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Disco),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&otra_pestana), INTERVALO_LENTO);
        let actividad = Demanda {
            pestana: Some(Pestana::Actividad),
            ..otra_pestana
        };
        assert_eq!(l.intervalo(&actividad), INTERVALO_RAPIDO);
        let etiqueta = Demanda {
            etiqueta_actividad: true,
            ..Demanda::default()
        };
        assert_eq!(l.intervalo(&etiqueta), INTERVALO_RAPIDO);
    }

    #[test]
    fn el_panel_suma_los_discos_y_no_lleva_rutas() {
        let t = |l, e| {
            Some(Tasa {
                lectura: l,
                escritura: e,
            })
        };
        let discos = vec![
            DiscoActividad {
                id: 0xabc,
                nombre: "Disco interno".into(),
                volumenes: vec!["Interno".into()],
                actual: t(1.0, 2.0),
                serie: vec![None, t(1.0, 1.0), t(1.0, 2.0)],
                leidos: 10,
                escritos: 20,
            },
            DiscoActividad {
                id: 0xdef,
                nombre: "Disco externo".into(),
                volumenes: vec!["Externo".into()],
                actual: t(3.0, 0.0),
                serie: vec![t(3.0, 0.0)],
                leidos: 1,
                escritos: 2,
            },
        ];
        let uso = UsoApps {
            apps: (0..7)
                .map(|i| {
                    (
                        AppDe {
                            nombre: format!("App {i}"),
                            bundle: (i % 2 == 0).then(|| format!("/Applications/App {i}.app")),
                        },
                        Tasa {
                            lectura: 100.0 - i as f64,
                            escritura: 0.0,
                        },
                    )
                })
                .collect(),
            incompletas: true,
            segundos: 2.0,
        };
        let icono = |r: &std::path::Path| crate::iconos::id_de(r);
        let ver = |a: &AppDe| {
            Some(format!(
                "ver_app:app:{}",
                a.bundle.clone().unwrap_or_default()
            ))
        };
        let p = actividad_panel(&discos, Some(&uso), &icono, &ver);
        assert_eq!(p.actual, t(4.0, 2.0));
        assert_eq!(p.serie, vec![None, t(1.0, 1.0), t(4.0, 2.0)]);
        assert_eq!(p.discos[0].id, id_disco(0xabc));
        let apps = p.apps.as_ref().unwrap();
        assert_eq!(apps.len(), APPS_EN_PANEL);
        assert!(
            apps[0].ver.is_some() && apps[1].ver.is_none(),
            "solo las .app"
        );
        assert!(p.apps_incompletas);
        assert_eq!(
            p.monitor,
            Some(crate::estado_panel::id_panel("externo:monitor:disco"))
        );
        let json = serde_json::to_value(&p).unwrap();
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());

        let sin_medir = actividad_panel(&[], None, &icono, &ver);
        assert_eq!(sin_medir.apps, None);
        assert_eq!(sin_medir.actual, None);
    }
}
