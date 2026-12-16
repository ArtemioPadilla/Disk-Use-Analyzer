//! GPU use, and on Apple Silicon the GPU's and the Neural Engine's power (S6).
//!
//! - **Use**: every `IOAccelerator` service of the IORegistry carries a
//!   `PerformanceStatistics` dictionary with `Device Utilization %` (and on
//!   Apple Silicon `Renderer Utilization %` and `Tiler Utilization %`; older
//!   drivers say `GPU Activity(%)`). Public IORegistry, no private API. An
//!   Intel Mac with a discrete GPU has two accelerators: one row each.
//! - **Power** (Apple Silicon only): the "Energy Model" channels of IOReport
//!   (private, `libIOReport.dylib`, see `ioreport` below): the energy counters
//!   "GPU Energy" and "ANE…", whose growth over the time between two readings
//!   gives watts.
//! - **FPS**: left out. There is no stable API for an app's frame rate; what
//!   some tools show is the display's swap count, which is not the same thing.
//!
//! Only read while something shows it: the CPU tab, or a bar label with `$gpu%`.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::actividad::Anillo;
use crate::estado_panel::{GpuFilaPanel, GpuPanel};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};

/// One GPU as read now.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuCruda {
    /// Registry entry id of its accelerator: stable while the Mac runs.
    pub id: u64,
    /// The model, from the registry or the chip; `None` if neither said.
    pub nombre: Option<String>,
    /// 0–100.
    pub uso: Option<f64>,
    pub renderizado: Option<f64>,
    pub teselado: Option<f64>,
}

/// What a source reads at once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LecturaGpu {
    pub gpus: Vec<GpuCruda>,
    /// Watts. `None`: not an Apple Silicon Mac, IOReport did not answer, or
    /// this is the first reading (power needs two).
    pub vatios_gpu: Option<f64>,
    pub vatios_ane: Option<f64>,
}

/// A GPU with its last two minutes of use.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuEstado {
    pub id: u64,
    pub nombre: Option<String>,
    pub uso: Option<f64>,
    pub renderizado: Option<f64>,
    pub teselado: Option<f64>,
    pub serie: Vec<Option<f64>>,
}

/// What `Muestra::Gpu` carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuTotales {
    pub gpus: Vec<GpuEstado>,
    pub vatios_gpu: Option<f64>,
    pub vatios_ane: Option<f64>,
}

/// A percentage the registry gave, or `None` if it cannot be one. Drivers
/// sometimes pass 100 for a moment: it is kept at 100.
pub fn porcentaje(v: f64) -> Option<f64> {
    (v.is_finite() && v >= 0.0).then(|| v.min(100.0))
}

/// `MacBookPro18,3`, `iMac20,1`: a Mac's model identifier, which the
/// registry's parents carry under the same "model" key as a GPU's name.
pub fn parece_modelo_de_mac(s: &str) -> bool {
    let Some((izq, der)) = s.split_once(',') else {
        return false;
    };
    let letras = izq.trim_end_matches(|c: char| c.is_ascii_digit());
    !letras.is_empty()
        && letras.len() < izq.len()
        && letras.chars().all(|c| c.is_ascii_alphabetic())
        && !der.is_empty()
        && der.chars().all(|c| c.is_ascii_digit())
}

/// The name to show for an accelerator: the registry's model, the chip's name
/// for Apple's own GPU, the maker for the rest; `None` when nothing says. No
/// `/` or `~` reaches the panel (its contract forbids anything path-like).
pub fn nombre_gpu(modelo: Option<&str>, clase: &str, chip: Option<&str>) -> Option<String> {
    let limpio = |s: &str| {
        let s = s.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        (!s.is_empty()).then(|| s.replace(['/', '~'], "-"))
    };
    let clase = clase.to_ascii_lowercase();
    if clase.contains("agx") {
        return chip.and_then(limpio);
    }
    if let Some(m) = modelo
        .filter(|m| !parece_modelo_de_mac(m.trim()))
        .and_then(limpio)
    {
        return Some(m);
    }
    if clase.contains("intel") {
        Some("Intel Graphics".into())
    } else if clase.contains("amd") {
        Some("AMD Radeon".into())
    } else if clase.contains("nvidia") || clase.contains("nvaccelerator") {
        Some("NVIDIA".into())
    } else {
        None
    }
}

/// An IOReport energy value in joules, from its unit label ("mJ", "uJ"/"µJ",
/// "nJ", "pJ"). An unknown unit gives `None`, never a guess.
pub fn julios(valor: i64, unidad: &str) -> Option<f64> {
    let divisor = match unidad.trim() {
        "mJ" => 1e3,
        "uJ" | "µJ" | "μJ" => 1e6,
        "nJ" => 1e9,
        "pJ" => 1e12,
        _ => return None,
    };
    (valor >= 0).then(|| valor as f64 / divisor)
}

/// The GPU's energy channel.
pub fn es_canal_gpu(nombre: &str) -> bool {
    nombre == "GPU Energy"
}

/// The Neural Engine's channels (`ANE`, `ANE0`…), summed.
pub fn es_canal_ane(nombre: &str) -> bool {
    nombre.starts_with("ANE")
}

/// Watts from two readings of an energy counter `segundos` apart. `None` if
/// either is missing, the counter went back (it was reset) or the figure
/// cannot be a Mac's.
pub fn vatios(antes: Option<f64>, ahora: Option<f64>, segundos: f64) -> Option<f64> {
    let (a, b) = (antes?, ahora?);
    if !segundos.is_finite() || segundos <= 0.0 || b < a {
        return None;
    }
    let w = (b - a) / segundos;
    (w.is_finite() && w < 1000.0).then_some(w)
}

/// What `$gpu%` shows: the busiest GPU.
pub fn uso_maximo(t: &GpuTotales) -> Option<f64> {
    t.gpus
        .iter()
        .filter_map(|g| g.uso)
        .fold(None, |m: Option<f64>, u| Some(m.map_or(u, |m| m.max(u))))
}

/// The GPU section of the CPU tab, or `None` when there is nothing to show
/// (a virtual machine without an accelerator).
pub fn gpu_panel(t: &GpuTotales) -> Option<GpuPanel> {
    if t.gpus.is_empty() && t.vatios_gpu.is_none() && t.vatios_ane.is_none() {
        return None;
    }
    Some(GpuPanel {
        gpus: t
            .gpus
            .iter()
            .map(|g| GpuFilaPanel {
                id: g.id.to_string(),
                nombre: g.nombre.clone(),
                uso: g.uso,
                renderizado: g.renderizado,
                teselado: g.teselado,
                serie: g.serie.clone(),
            })
            .collect(),
        vatios_gpu: t.vatios_gpu,
        vatios_ane: t.vatios_ane,
    })
}

// ---------------------------------------------------------------------------
// The reader.

/// Where readings come from: the hardware, or a fake in tests.
pub trait Fuente: Send {
    fn leer(&mut self) -> Option<LecturaGpu>;
    /// Nobody looks any more: forget the energy baseline.
    fn soltar(&mut self);
}

/// With the CPU tab open, or a label showing `$gpu%`.
pub const INTERVALO_RAPIDO: Duration = Duration::from_secs(2);
/// Otherwise the reader reads nothing; it only checks whether someone looks.
pub const INTERVALO_LENTO: Duration = Duration::from_secs(60);
/// Two minutes of points at the fast interval, like the CPU's.
const PUNTOS: usize = 60;
/// More accelerators than a Mac has: a bound.
pub const TOPE_GPUS: usize = 8;

/// GPU use and power.
///
/// Cost: one registry lookup per accelerator (microseconds) and, on Apple
/// Silicon, one IOReport sample of the energy channels (around a
/// millisecond). Every 2 s while the CPU tab or a `$gpu%` label shows it;
/// nothing otherwise.
pub struct LectorGpu {
    fuente: Box<dyn Fuente>,
    etiqueta: Arc<AtomicBool>,
    vista: Cell<Demanda>,
    abierta: bool,
    anillos: HashMap<u64, Anillo<f64>>,
    anterior: Option<Instant>,
}

impl LectorGpu {
    pub fn nuevo(etiqueta: Arc<AtomicBool>) -> Self {
        Self::con_fuente(fuente_del_sistema(), etiqueta)
    }

    pub fn con_fuente(fuente: Box<dyn Fuente>, etiqueta: Arc<AtomicBool>) -> Self {
        LectorGpu {
            fuente,
            etiqueta,
            vista: Cell::new(Demanda::default()),
            abierta: false,
            anillos: HashMap::new(),
            anterior: None,
        }
    }

    fn quiere(&self, d: &Demanda) -> bool {
        d.mira(Pestana::Cpu) || self.etiqueta.load(Ordering::Relaxed)
    }

    /// Adds this reading to each GPU's two minutes.
    fn registrar(&mut self, l: LecturaGpu, ahora: Instant) -> GpuTotales {
        let dt = self.anterior.map(|a| ahora.saturating_duration_since(a));
        self.anterior = Some(ahora);
        self.anillos
            .retain(|id, _| l.gpus.iter().any(|g| g.id == *id));
        let gpus = l
            .gpus
            .into_iter()
            .take(TOPE_GPUS)
            .map(|g| {
                let anillo = self
                    .anillos
                    .entry(g.id)
                    .or_insert_with(|| Anillo::nuevo(PUNTOS, INTERVALO_RAPIDO));
                // A GPU seen for the first time starts its own series.
                anillo.empujar(if anillo.serie().is_empty() { None } else { dt }, g.uso);
                GpuEstado {
                    id: g.id,
                    nombre: g.nombre,
                    uso: g.uso,
                    renderizado: g.renderizado,
                    teselado: g.teselado,
                    serie: anillo.serie(),
                }
            })
            .collect();
        GpuTotales {
            gpus,
            vatios_gpu: l.vatios_gpu,
            vatios_ane: l.vatios_ane,
        }
    }
}

impl Lector for LectorGpu {
    fn nombre(&self) -> &'static str {
        "gpu"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if self.quiere(d) {
            INTERVALO_RAPIDO
        } else {
            INTERVALO_LENTO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.quiere(&self.vista.get()) {
            if self.abierta {
                self.fuente.soltar();
                self.abierta = false;
            }
            return None;
        }
        self.abierta = true;
        let l = self.fuente.leer()?;
        Some(Muestra::Gpu(self.registrar(l, Instant::now())))
    }
}

#[cfg(not(target_os = "macos"))]
struct SinGpu;

#[cfg(not(target_os = "macos"))]
impl Fuente for SinGpu {
    fn leer(&mut self) -> Option<LecturaGpu> {
        None
    }
    fn soltar(&mut self) {}
}

fn fuente_del_sistema() -> Box<dyn Fuente> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::Hardware::default())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(SinGpu)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    //! The hardware side. Nothing here may panic: a call that fails leaves
    //! that GPU, or that figure, out of this reading.

    use std::ffi::CStr;

    use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_io_kit::{
        io_object_t, kIORegistryIterateParents, kIORegistryIterateRecursively, kIOServicePlane,
        IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
        IORegistryEntryGetRegistryEntryID, IORegistryEntrySearchCFProperty,
        IOServiceGetMatchingServices, IOServiceMatching,
    };

    use super::{nombre_gpu, porcentaje, Fuente, GpuCruda, LecturaGpu, TOPE_GPUS};

    /// `MACH_PORT_NULL`: IOKit's default main port on every macOS.
    const PUERTO: libc::mach_port_t = 0;

    #[derive(Default)]
    pub struct Hardware {
        /// `machdep.cpu.brand_string`, the name Apple's own GPU goes by.
        chip: Option<Option<String>>,
        /// Opened once; `Some(None)` when IOReport is not there.
        #[cfg(target_arch = "aarch64")]
        energia: Option<Option<ioreport::Energia>>,
    }

    impl Fuente for Hardware {
        fn leer(&mut self) -> Option<LecturaGpu> {
            let chip = self.chip.get_or_insert_with(marca_del_chip).clone();
            let gpus = aceleradores(chip.as_deref());
            #[cfg(target_arch = "aarch64")]
            let (vatios_gpu, vatios_ane) = self
                .energia
                .get_or_insert_with(ioreport::Energia::abrir)
                .as_mut()
                .map(|e| e.leer())
                .unwrap_or((None, None));
            #[cfg(not(target_arch = "aarch64"))]
            let (vatios_gpu, vatios_ane) = (None, None);
            Some(LecturaGpu {
                gpus,
                vatios_gpu,
                vatios_ane,
            })
        }

        fn soltar(&mut self) {
            #[cfg(target_arch = "aarch64")]
            if let Some(Some(e)) = self.energia.as_mut() {
                e.olvidar();
            }
        }
    }

    fn marca_del_chip() -> Option<String> {
        let nombre = c"machdep.cpu.brand_string";
        let mut tam: libc::size_t = 0;
        // SAFETY: asks for the size only.
        let r = unsafe {
            libc::sysctlbyname(
                nombre.as_ptr(),
                std::ptr::null_mut(),
                &mut tam,
                std::ptr::null_mut(),
                0,
            )
        };
        if r != 0 || tam == 0 || tam > 256 {
            return None;
        }
        let mut buf = vec![0u8; tam];
        // SAFETY: a buffer of the size the kernel gave.
        let r = unsafe {
            libc::sysctlbyname(
                nombre.as_ptr(),
                buf.as_mut_ptr().cast(),
                &mut tam,
                std::ptr::null_mut(),
                0,
            )
        };
        if r != 0 {
            return None;
        }
        let s = CStr::from_bytes_until_nul(&buf).ok()?.to_string_lossy();
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_string())
    }

    struct Objeto(io_object_t);

    impl Drop for Objeto {
        fn drop(&mut self) {
            if self.0 != 0 {
                IOObjectRelease(self.0);
            }
        }
    }

    fn propiedad(o: &Objeto, clave: &'static str) -> Option<CFRetained<CFType>> {
        let clave = CFString::from_static_str(clave);
        // SAFETY: a live entry and a key; the result is owned.
        unsafe { IORegistryEntryCreateCFProperty(o.0, Some(&clave), None, 0) }
    }

    fn numero(d: &CFDictionary, clave: &'static str) -> Option<f64> {
        // SAFETY: registry dictionaries have string keys.
        let d: &CFDictionary<CFString, CFType> = unsafe { d.cast_unchecked() };
        let n = d
            .get(&CFString::from_static_str(clave))?
            .downcast::<CFNumber>()
            .ok()?;
        n.as_i64().map(|i| i as f64).or_else(|| n.as_f64())
    }

    /// A string property as text, whether the registry stores it as a
    /// string or as bytes (PCI devices keep "model" as data).
    fn texto(v: CFRetained<CFType>) -> Option<String> {
        match v.downcast::<CFString>() {
            Ok(s) => Some(s.to_string()),
            Err(v) => {
                let d = v.downcast::<CFData>().ok()?;
                Some(String::from_utf8_lossy(&d.to_vec()).into_owned())
            }
        }
    }

    /// The "model" of the accelerator or of the nearest parent that has one.
    fn modelo(o: &Objeto) -> Option<String> {
        let clave = CFString::from_static_str("model");
        // SAFETY: a live entry, a NUL-terminated plane name and a key; the
        // result is owned.
        let v = unsafe {
            IORegistryEntrySearchCFProperty(
                o.0,
                kIOServicePlane.as_ptr() as *mut _,
                Some(&clave),
                None,
                kIORegistryIterateRecursively | kIORegistryIterateParents,
            )
        }?;
        texto(v)
    }

    fn aceleradores(chip: Option<&str>) -> Vec<GpuCruda> {
        // SAFETY: a NUL-terminated class name; the dictionary is owned.
        let Some(busqueda) = (unsafe { IOServiceMatching(c"IOAccelerator".as_ptr()) }) else {
            return Vec::new();
        };
        // SAFETY: a CFMutableDictionary is a CFDictionary.
        let busqueda: CFRetained<CFDictionary> = unsafe { CFRetained::cast_unchecked(busqueda) };
        let mut it: io_object_t = 0;
        // SAFETY: the call consumes the dictionary; the iterator is owned.
        let kr = unsafe { IOServiceGetMatchingServices(PUERTO, Some(busqueda), &mut it) };
        if kr != libc::KERN_SUCCESS || it == 0 {
            return Vec::new();
        }
        let it = Objeto(it);
        let mut out = Vec::new();
        for _ in 0..TOPE_GPUS {
            let o = IOIteratorNext(it.0);
            if o == 0 {
                break;
            }
            let o = Objeto(o);
            let Some(stats) = propiedad(&o, "PerformanceStatistics")
                .and_then(|v| v.downcast::<CFDictionary>().ok())
            else {
                continue;
            };
            let mut id = 0u64;
            // SAFETY: a live entry and an out pointer.
            if unsafe { IORegistryEntryGetRegistryEntryID(o.0, &mut id) } != libc::KERN_SUCCESS {
                continue;
            }
            let clase = propiedad(&o, "IOClass").and_then(texto).unwrap_or_default();
            let apple = clase.to_ascii_lowercase().contains("agx");
            let modelo = if apple { None } else { modelo(&o) };
            out.push(GpuCruda {
                id,
                nombre: nombre_gpu(modelo.as_deref(), &clase, chip),
                uso: numero(&stats, "Device Utilization %")
                    .or_else(|| numero(&stats, "GPU Activity(%)"))
                    .and_then(porcentaje),
                renderizado: numero(&stats, "Renderer Utilization %").and_then(porcentaje),
                teselado: numero(&stats, "Tiler Utilization %").and_then(porcentaje),
            });
        }
        out
    }

    /// GPU and Neural Engine power from IOReport, Apple Silicon only.
    ///
    /// Private API, looked up at run time in `/usr/lib/libIOReport.dylib`
    /// (`crate::sensores::simbolo`), with these signatures (as exelban/stats
    /// declares them in `Modules/GPU/bridge.h`):
    /// - `CFDictionaryRef IOReportCopyChannelsInGroup(CFStringRef group, CFStringRef subgroup, uint64_t, uint64_t, uint64_t)`
    /// - `IOReportSubscriptionRef IOReportCreateSubscription(void*, CFMutableDictionaryRef channels, CFMutableDictionaryRef* subscribed, uint64_t, CFTypeRef)`
    /// - `CFDictionaryRef IOReportCreateSamples(IOReportSubscriptionRef, CFMutableDictionaryRef channels, CFTypeRef)`
    /// - `CFStringRef IOReportChannelGetGroup(CFDictionaryRef)`, `…GetChannelName`, `…GetUnitLabel` (not owned)
    /// - `int64_t IOReportSimpleGetIntegerValue(CFDictionaryRef, int32_t)`
    ///
    /// A sample is a dictionary whose "IOReportChannels" array holds one
    /// dictionary per channel; an "Energy Model" channel's value is a
    /// cumulative energy counter in the unit its label says.
    #[cfg(target_arch = "aarch64")]
    mod ioreport {
        use std::ffi::c_void;
        use std::ptr::{self, NonNull};
        use std::sync::OnceLock;
        use std::time::Instant;

        use objc2_core_foundation::{
            CFArray, CFDictionary, CFMutableDictionary, CFRetained, CFString, CFType,
        };

        use super::super::{es_canal_ane, es_canal_gpu, julios, vatios};
        use crate::sensores::{biblioteca, simbolo};

        type FnCanales =
            unsafe extern "C" fn(*const c_void, *const c_void, u64, u64, u64) -> *mut c_void;
        type FnSuscribir = unsafe extern "C" fn(
            *const c_void,
            *mut c_void,
            *mut *mut c_void,
            u64,
            *const c_void,
        ) -> *mut c_void;
        type FnMuestras =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void) -> *mut c_void;
        type FnTexto = unsafe extern "C" fn(*const c_void) -> *const c_void;
        type FnEntero = unsafe extern "C" fn(*const c_void, i32) -> i64;

        struct Funciones {
            canales: FnCanales,
            suscribir: FnSuscribir,
            muestras: FnMuestras,
            grupo: FnTexto,
            nombre: FnTexto,
            unidad: FnTexto,
            entero: FnEntero,
        }

        fn funciones() -> Option<&'static Funciones> {
            static F: OnceLock<Option<Funciones>> = OnceLock::new();
            F.get_or_init(|| {
                let b = biblioteca(c"/usr/lib/libIOReport.dylib")?;
                // SAFETY: each symbol has the signature documented above.
                unsafe {
                    Some(Funciones {
                        canales: std::mem::transmute::<*mut c_void, FnCanales>(simbolo(
                            b,
                            c"IOReportCopyChannelsInGroup",
                        )?),
                        suscribir: std::mem::transmute::<*mut c_void, FnSuscribir>(simbolo(
                            b,
                            c"IOReportCreateSubscription",
                        )?),
                        muestras: std::mem::transmute::<*mut c_void, FnMuestras>(simbolo(
                            b,
                            c"IOReportCreateSamples",
                        )?),
                        grupo: std::mem::transmute::<*mut c_void, FnTexto>(simbolo(
                            b,
                            c"IOReportChannelGetGroup",
                        )?),
                        nombre: std::mem::transmute::<*mut c_void, FnTexto>(simbolo(
                            b,
                            c"IOReportChannelGetChannelName",
                        )?),
                        unidad: std::mem::transmute::<*mut c_void, FnTexto>(simbolo(
                            b,
                            c"IOReportChannelGetUnitLabel",
                        )?),
                        entero: std::mem::transmute::<*mut c_void, FnEntero>(simbolo(
                            b,
                            c"IOReportSimpleGetIntegerValue",
                        )?),
                    })
                }
            })
            .as_ref()
        }

        const GRUPO: &str = "Energy Model";
        /// More channels than the group has: a bound.
        const TOPE_CANALES: usize = 1024;

        fn puntero<T: ?Sized + objc2_core_foundation::Type>(o: &CFRetained<T>) -> *mut c_void {
            CFRetained::as_ptr(o).as_ptr().cast()
        }

        fn propio(p: *mut c_void) -> Option<CFRetained<CFType>> {
            // SAFETY: a +1 CF object from a Create/Copy function, or null.
            NonNull::new(p.cast::<CFType>()).map(|p| unsafe { CFRetained::from_raw(p) })
        }

        /// A string IOReport lends (Get rule), copied out.
        fn texto(p: *const c_void) -> Option<String> {
            let p = NonNull::new(p.cast_mut().cast::<CFString>())?;
            // SAFETY: a live CFString owned by the channel we hold.
            Some(unsafe { p.as_ref() }.to_string())
        }

        pub struct Energia {
            /// Never released: IOReport does not document what kind of
            /// object it is. One per app run, opened at most once.
            suscripcion: NonNull<c_void>,
            canales: CFRetained<CFMutableDictionary>,
            /// When, and the GPU's and ANE's counters in joules.
            anterior: Option<(Instant, Option<f64>, Option<f64>)>,
        }

        // SAFETY: only ever used from the scheduler's thread.
        unsafe impl Send for Energia {}

        impl Energia {
            pub fn abrir() -> Option<Energia> {
                let f = funciones()?;
                let grupo = CFString::from_static_str(GRUPO);
                // SAFETY: a group name and no subgroup; the result is owned.
                let canales =
                    propio(unsafe { (f.canales)(puntero(&grupo), ptr::null(), 0, 0, 0) })?
                        .downcast::<CFDictionary>()
                        .ok()?;
                // SAFETY: a live dictionary to copy.
                let canales = unsafe { CFMutableDictionary::new_copy(None, 0, Some(&canales)) }?;
                let mut suscritos: *mut c_void = ptr::null_mut();
                // SAFETY: the channels dictionary and an out pointer; both
                // results are owned.
                let s = unsafe {
                    (f.suscribir)(
                        ptr::null(),
                        puntero(&canales),
                        &mut suscritos,
                        0,
                        ptr::null(),
                    )
                };
                drop(propio(suscritos));
                Some(Energia {
                    suscripcion: NonNull::new(s)?,
                    canales,
                    anterior: None,
                })
            }

            /// The next reading starts a new baseline.
            pub fn olvidar(&mut self) {
                self.anterior = None;
            }

            /// The counters now, in joules: (GPU, ANE).
            fn contadores(&self) -> Option<(Option<f64>, Option<f64>)> {
                let f = funciones()?;
                // SAFETY: our subscription and its channels; the sample is owned.
                let m = propio(unsafe {
                    (f.muestras)(
                        self.suscripcion.as_ptr(),
                        puntero(&self.canales),
                        ptr::null(),
                    )
                })?
                .downcast::<CFDictionary>()
                .ok()?;
                // SAFETY: a sample has string keys.
                let d: &CFDictionary<CFString, CFType> = unsafe { m.cast_unchecked() };
                let lista = d
                    .get(&CFString::from_static_str("IOReportChannels"))?
                    .downcast::<CFArray>()
                    .ok()?;
                // SAFETY: the channel list holds dictionaries.
                let lista: CFRetained<CFArray<CFDictionary>> =
                    unsafe { CFRetained::cast_unchecked(lista) };
                let (mut gpu, mut ane) = (None::<f64>, None::<f64>);
                for i in 0..lista.len().min(TOPE_CANALES) {
                    let Some(canal) = lista.get(i) else {
                        continue;
                    };
                    let p = puntero(&canal).cast_const();
                    // SAFETY: a live channel dictionary.
                    if texto(unsafe { (f.grupo)(p) }).as_deref() != Some(GRUPO) {
                        continue;
                    }
                    // SAFETY: as above.
                    let Some(nombre) = texto(unsafe { (f.nombre)(p) }) else {
                        continue;
                    };
                    let destino = if es_canal_gpu(&nombre) {
                        &mut gpu
                    } else if es_canal_ane(&nombre) {
                        &mut ane
                    } else {
                        continue;
                    };
                    // SAFETY: as above.
                    let unidad = texto(unsafe { (f.unidad)(p) }).unwrap_or_default();
                    // SAFETY: as above; index 0 is a simple channel's value.
                    let valor = unsafe { (f.entero)(p, 0) };
                    if let Some(j) = julios(valor, &unidad) {
                        *destino.get_or_insert(0.0) += j;
                    }
                }
                Some((gpu, ane))
            }

            /// Watts since the previous reading: (GPU, ANE).
            pub fn leer(&mut self) -> (Option<f64>, Option<f64>) {
                let Some((gpu, ane)) = self.contadores() else {
                    self.anterior = None;
                    return (None, None);
                };
                let ahora = Instant::now();
                let r = match self.anterior {
                    Some((t, g, a)) => {
                        let s = ahora.saturating_duration_since(t).as_secs_f64();
                        (vatios(g, gpu, s), vatios(a, ane, s))
                    }
                    None => (None, None),
                };
                self.anterior = Some((ahora, gpu, ane));
                r
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcentajes_del_registro() {
        assert_eq!(porcentaje(37.0), Some(37.0));
        assert_eq!(porcentaje(0.0), Some(0.0));
        assert_eq!(porcentaje(104.0), Some(100.0));
        assert_eq!(porcentaje(-1.0), None);
        assert_eq!(porcentaje(f64::NAN), None);
    }

    #[test]
    fn el_nombre_de_cada_gpu() {
        assert_eq!(
            nombre_gpu(None, "AGXAcceleratorG13X", Some("Apple M1 Pro")).as_deref(),
            Some("Apple M1 Pro"),
            "la GPU de Apple se llama como el chip"
        );
        assert_eq!(nombre_gpu(None, "AGXAcceleratorG14G", None), None);
        assert_eq!(
            nombre_gpu(Some("Intel UHD Graphics 630\0"), "IntelAccelerator", None).as_deref(),
            Some("Intel UHD Graphics 630")
        );
        assert_eq!(
            nombre_gpu(
                Some("AMD Radeon Pro 5500M"),
                "AMDRadeonX6000_AMDNavi14GraphicsAccelerator",
                None
            )
            .as_deref(),
            Some("AMD Radeon Pro 5500M")
        );
        assert_eq!(
            nombre_gpu(Some("MacBookPro16,1"), "IntelAccelerator", None).as_deref(),
            Some("Intel Graphics"),
            "el modelo del Mac no es el nombre de la GPU"
        );
        assert_eq!(
            nombre_gpu(Some("  "), "NVAccelerator", None).as_deref(),
            Some("NVIDIA")
        );
        assert_eq!(nombre_gpu(None, "VMAccelerator", None), None);
        assert_eq!(
            nombre_gpu(Some("Radeon 560X/570X"), "AMDAccelerator", None).as_deref(),
            Some("Radeon 560X-570X"),
            "nada que parezca una ruta"
        );
    }

    #[test]
    fn identificadores_de_modelo_de_mac() {
        for s in ["MacBookPro18,3", "iMac20,1", "Mac14,2", "Macmini9,1"] {
            assert!(parece_modelo_de_mac(s), "{s}");
        }
        for s in [
            "Apple M1",
            "Radeon Pro 5500M",
            "MacBookPro",
            ",1",
            "Mac,1",
            "Mac1,a",
        ] {
            assert!(!parece_modelo_de_mac(s), "{s}");
        }
    }

    #[test]
    fn energia_en_julios_segun_su_unidad() {
        assert_eq!(julios(1500, "mJ"), Some(1.5));
        assert_eq!(julios(2_000_000, "uJ"), Some(2.0));
        assert_eq!(julios(2_000_000, "µJ"), Some(2.0));
        assert_eq!(julios(3_000_000_000, "nJ"), Some(3.0));
        assert_eq!(julios(1, " mJ "), Some(0.001));
        assert_eq!(
            julios(1, "J?"),
            None,
            "una unidad desconocida no se adivina"
        );
        assert_eq!(julios(-5, "mJ"), None);
    }

    #[test]
    fn vatios_entre_dos_lecturas() {
        assert_eq!(vatios(Some(10.0), Some(14.0), 2.0), Some(2.0));
        assert_eq!(
            vatios(None, Some(14.0), 2.0),
            None,
            "la primera lectura es la base"
        );
        assert_eq!(vatios(Some(10.0), None, 2.0), None);
        assert_eq!(
            vatios(Some(14.0), Some(10.0), 2.0),
            None,
            "el contador se reinició"
        );
        assert_eq!(vatios(Some(1.0), Some(2.0), 0.0), None);
        assert_eq!(
            vatios(Some(0.0), Some(1e9), 1.0),
            None,
            "ningún Mac gasta eso"
        );
    }

    #[test]
    fn canales_de_energia() {
        assert!(es_canal_gpu("GPU Energy"));
        assert!(!es_canal_gpu("GPU SRAM"));
        assert!(es_canal_ane("ANE"));
        assert!(es_canal_ane("ANE0"));
        assert!(!es_canal_ane("DRAM"));
    }

    fn cruda(id: u64, uso: Option<f64>) -> GpuCruda {
        GpuCruda {
            id,
            nombre: Some(format!("GPU {id}")),
            uso,
            renderizado: None,
            teselado: None,
        }
    }

    struct Falsa(Vec<LecturaGpu>);

    impl Fuente for Falsa {
        fn leer(&mut self) -> Option<LecturaGpu> {
            (!self.0.is_empty()).then(|| self.0.remove(0))
        }
        fn soltar(&mut self) {}
    }

    #[test]
    fn cada_gpu_lleva_su_serie_y_la_que_desaparece_se_olvida() {
        let mut l =
            LectorGpu::con_fuente(Box::new(Falsa(vec![])), Arc::new(AtomicBool::new(false)));
        let t0 = Instant::now();
        let dos = |a, b| LecturaGpu {
            gpus: vec![cruda(1, a), cruda(2, b)],
            ..Default::default()
        };
        l.registrar(dos(Some(10.0), Some(50.0)), t0);
        let t = l.registrar(dos(Some(20.0), None), t0 + INTERVALO_RAPIDO);
        assert_eq!(t.gpus[0].serie, vec![Some(10.0), Some(20.0)]);
        assert_eq!(
            t.gpus[1].serie,
            vec![Some(50.0), None],
            "sin dato es un hueco"
        );
        assert_eq!(uso_maximo(&t), Some(20.0));
        let t = l.registrar(
            LecturaGpu {
                gpus: vec![cruda(2, Some(5.0))],
                ..Default::default()
            },
            t0 + INTERVALO_RAPIDO * 3,
        );
        assert_eq!(t.gpus.len(), 1);
        assert_eq!(t.gpus[0].serie, vec![Some(50.0), None, None, Some(5.0)]);
        assert!(!l.anillos.contains_key(&1));
        assert_eq!(uso_maximo(&GpuTotales::default()), None);
    }

    #[test]
    fn solo_se_lee_con_la_pestana_cpu_o_con_gpu_en_la_barra() {
        let etiqueta = Arc::new(AtomicBool::new(false));
        let mut l = LectorGpu::con_fuente(
            Box::new(Falsa(vec![LecturaGpu::default(), LecturaGpu::default()])),
            Arc::clone(&etiqueta),
        );
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_LENTO);
        assert!(l.leer().is_none());
        let cpu = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Cpu),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&cpu), INTERVALO_RAPIDO);
        assert!(matches!(l.leer(), Some(Muestra::Gpu(_))));
        etiqueta.store(true, Ordering::SeqCst);
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_RAPIDO);
    }

    #[test]
    fn el_lector_real_acepta_un_mac_sin_gpu_ni_ioreport() {
        let mut l = LectorGpu::nuevo(Arc::new(AtomicBool::new(true)));
        l.intervalo(&Demanda::default());
        for _ in 0..2 {
            if let Some(Muestra::Gpu(t)) = l.leer() {
                for g in &t.gpus {
                    assert!(g.uso.is_none_or(|u| (0.0..=100.0).contains(&u)));
                }
                assert!(t.vatios_gpu.is_none_or(|w| w >= 0.0));
                assert!(t.vatios_ane.is_none_or(|w| w >= 0.0));
            }
        }
    }

    #[test]
    fn el_panel_de_gpu_no_lleva_rutas_y_sin_nada_no_hay_seccion() {
        assert_eq!(gpu_panel(&GpuTotales::default()), None);
        let t = GpuTotales {
            gpus: vec![GpuEstado {
                id: 7,
                nombre: None,
                uso: Some(12.0),
                renderizado: Some(10.0),
                teselado: None,
                serie: vec![None, Some(12.0)],
            }],
            vatios_gpu: Some(1.5),
            vatios_ane: None,
        };
        let p = gpu_panel(&t).unwrap();
        assert_eq!(p.gpus[0].id, "7");
        let json = serde_json::to_value(&p).unwrap();
        assert!(json["gpus"][0]["nombre"].is_null() && json["vatios_ane"].is_null());
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
    }
}
