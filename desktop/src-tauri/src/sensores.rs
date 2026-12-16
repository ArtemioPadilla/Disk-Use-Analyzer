//! Temperatures and fans (S5).
//!
//! - **Apple Silicon temperatures**: the HID temperature sensors, read through
//!   `IOHIDEventSystemClient` (private API; see `hid` below).
//! - **Intel temperatures, and fans everywhere**: the SMC, through the
//!   `AppleSMC` user client. Read-only: the only orders this module can send
//!   are "key at index", "key info" and "read key" (`Orden`); there is no way
//!   to build a write.
//! - **Apple Silicon fallback**: on chips whose HID sensors lack a group (CPU,
//!   GPU…), the SMC's own temperature keys of that group fill it.
//!
//! Raw sensor names mean little to a person, so they are grouped (`grupo_hid`,
//! `grupo_smc`): CPU (with its performance and efficiency cores when the chip
//! says which is which), GPU, chip, SSD, battery, other. A group shows the
//! average of its sensors and the hottest one. Readings outside 0–150 °C are
//! sensor glitches and are dropped.
//!
//! Naming patterns come from reading exelban/stats (MIT),
//! `Modules/Sensors/values.swift` (`HIDSensorsList` and the SMC `SensorsList`)
//! and `Modules/Sensors/reader.m`; the code here is our own.
//!
//! Like every reader, this one only works while something shows what it
//! reads: the Sistema tab, or a bar label using `$temp`.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use crate::estado_panel::{SensoresPanel, TemperaturaPanel, VentiladorPanel};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};

// ---------------------------------------------------------------------------
// Groups.

/// What a person understands a sensor to measure. The order is the panel's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Grupo {
    /// The whole CPU: every CPU sensor, whichever cores.
    Cpu,
    CpuRendimiento,
    CpuEficiencia,
    Gpu,
    /// The SoC die as a whole (power manager, SoC sensors).
    Chip,
    Ssd,
    Bateria,
    Otros,
}

impl Grupo {
    /// The family a group belongs to: performance and efficiency cores are CPU.
    pub fn familia(self) -> Grupo {
        match self {
            Grupo::CpuRendimiento | Grupo::CpuEficiencia => Grupo::Cpu,
            g => g,
        }
    }
}

/// One sensor read now. `prioridad`: lower is better; a group only keeps the
/// readings of its best priority present (an Intel CPU's core sensors win over
/// its proximity sensor).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sensor {
    pub grupo: Grupo,
    pub prioridad: u8,
    pub celsius: f64,
}

/// A fan. Figures in rpm; `None` where the SMC did not say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ventilador {
    /// 1-based, as a person counts.
    pub numero: u8,
    pub rpm: Option<f64>,
    pub minimo: Option<f64>,
    pub maximo: Option<f64>,
}

/// What `Muestra::Sensores` carries. Both lists empty: read, and this Mac
/// reports neither (a virtual machine, a fanless Mac without HID sensors).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LecturaSensores {
    pub sensores: Vec<Sensor>,
    pub ventiladores: Vec<Ventilador>,
}

/// A group as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Temperatura {
    pub grupo: Grupo,
    /// Average of the group's sensors.
    pub celsius: f64,
    /// The hottest of them.
    pub maxima: f64,
    pub sensores: u32,
}

/// Below 0 or from 150 °C up is a glitch, not a temperature.
pub fn valida(celsius: f64) -> bool {
    celsius.is_finite() && celsius > 0.0 && celsius < 150.0
}

/// A fan's figure, or `None` when it cannot be a fan speed.
pub fn rpm_valida(rpm: f64) -> Option<f64> {
    (rpm.is_finite() && (0.0..20_000.0).contains(&rpm)).then_some(rpm)
}

/// The group of an Apple Silicon HID sensor, from its `Product` name:
/// `pACC MTR Temp Sensor0` (performance cores), `eACC MTR Temp Sensor0`
/// (efficiency cores), `GPU MTR Temp Sensor1`, `SOC MTR Temp Sensor0`,
/// `PMGR SOC Die Temp Sensor0`, `PMU tdie1` (the die), `NAND CH0 temp` (SSD),
/// `gas gauge battery`; `ANE MTR…`, `ISP MTR…`, `PMU tdev1` are other parts.
/// `PMU tcal` is a calibration constant, not a temperature: `None`.
pub fn grupo_hid(nombre: &str) -> Option<Grupo> {
    let n = nombre.trim();
    let minus = n.to_ascii_lowercase();
    if n.is_empty() || minus.contains("tcal") {
        return None;
    }
    let g = if n.starts_with("pACC") {
        Grupo::CpuRendimiento
    } else if n.starts_with("eACC") {
        Grupo::CpuEficiencia
    } else if minus.starts_with("gpu") {
        Grupo::Gpu
    } else if minus.starts_with("nand") {
        Grupo::Ssd
    } else if minus.contains("battery") {
        Grupo::Bateria
    } else if minus.starts_with("soc mtr")
        || minus.starts_with("pmgr soc die")
        || (minus.starts_with("pmu") && minus.contains("tdie"))
    {
        Grupo::Chip
    } else {
        Grupo::Otros
    };
    Some(g)
}

/// The group and priority of an SMC temperature key, or `None` for keys this
/// app does not show.
///
/// Intel (`apple_silicon == false`): `TC0C`…`TC9C` and `TCAC`/`TCBC` (core
/// dies) win over `TC0D`/`TC0E`/`TC0F`/`TCAD` (CPU die and package), which win
/// over `TC0P`/`TC0H` (proximity, heatsink). GPU: `TCGC`/`TG0D`/`TGDD` over
/// `TG0P`/`TG0H`. SSD `TH0A`/`TH0a`/`TH0x`…, battery `TB0T`…, other
/// `TPCD` (platform controller), `TM0P`/`TM0S` (memory).
///
/// Apple Silicon (only used where HID lacks the group): `Tp…`, `Te…`, `Tf…`
/// are CPU cores (which are performance and which efficiency changes from
/// one chip generation to the next, so they are plain CPU), `Tg…` GPU,
/// `TB0T`… battery, `TH0x` SSD.
pub fn grupo_smc(clave: &str, apple_silicon: bool) -> Option<(Grupo, u8)> {
    let b = clave.as_bytes();
    if b.len() != 4 || b[0] != b'T' {
        return None;
    }
    let digito = |c: u8| c.is_ascii_digit();
    if b[1] == b'B' && digito(b[2]) && b[3] == b'T' {
        return Some((Grupo::Bateria, 0));
    }
    if b[1] == b'H' && digito(b[2]) && b"ABCabx".contains(&b[3]) {
        return Some((Grupo::Ssd, 0));
    }
    if apple_silicon {
        return match b[1] {
            b'p' | b'e' | b'f' => Some((Grupo::Cpu, 0)),
            b'g' => Some((Grupo::Gpu, 0)),
            _ => None,
        };
    }
    match clave {
        "TCAC" | "TCBC" => Some((Grupo::Cpu, 0)),
        _ if b[1] == b'C' && digito(b[2]) && (b[3] == b'C' || b[3] == b'c') => {
            Some((Grupo::Cpu, 0))
        }
        "TC0D" | "TC0E" | "TC0F" | "TCAD" => Some((Grupo::Cpu, 1)),
        "TC0P" | "TC0H" => Some((Grupo::Cpu, 2)),
        "TCGC" | "TG0D" | "TGDD" => Some((Grupo::Gpu, 0)),
        "TG0P" | "TG0H" => Some((Grupo::Gpu, 1)),
        "TPCD" | "TM0P" | "TM0S" => Some((Grupo::Otros, 0)),
        _ => None,
    }
}

/// HID readings first; SMC readings only for the families HID did not give.
pub fn combinar(hid: Vec<Sensor>, smc: Vec<Sensor>) -> Vec<Sensor> {
    let familias: Vec<Grupo> = hid.iter().map(|s| s.grupo.familia()).collect();
    let mut todo = hid;
    todo.extend(
        smc.into_iter()
            .filter(|s| !familias.contains(&s.grupo.familia())),
    );
    todo
}

fn resumir(grupo: Grupo, valores: &[f64]) -> Option<Temperatura> {
    if valores.is_empty() {
        return None;
    }
    let suma: f64 = valores.iter().sum();
    let maxima = valores.iter().copied().fold(f64::MIN, f64::max);
    Some(Temperatura {
        grupo,
        celsius: suma / valores.len() as f64,
        maxima,
        sensores: valores.len() as u32,
    })
}

/// The groups, in the panel's order. `ssd_smart`: the NVMe SMART temperature
/// (D5), used for the SSD only when no live sensor reports it, since SMART is
/// read every 30 minutes.
pub fn temperaturas(sensores: &[Sensor], ssd_smart: Option<f64>) -> Vec<Temperatura> {
    let mut validos: Vec<Sensor> = sensores
        .iter()
        .copied()
        .filter(|s| valida(s.celsius))
        .collect();
    if !validos.iter().any(|s| s.grupo == Grupo::Ssd) {
        if let Some(c) = ssd_smart.filter(|c| valida(*c)) {
            validos.push(Sensor {
                grupo: Grupo::Ssd,
                prioridad: 0,
                celsius: c,
            });
        }
    }
    // Each family keeps only its best priority present.
    let mejor = |f: Grupo| {
        validos
            .iter()
            .filter(|s| s.grupo.familia() == f)
            .map(|s| s.prioridad)
            .min()
    };
    let validos: Vec<Sensor> = validos
        .iter()
        .copied()
        .filter(|s| Some(s.prioridad) == mejor(s.grupo.familia()))
        .collect();
    let de = |pred: &dyn Fn(Grupo) -> bool| -> Vec<f64> {
        validos
            .iter()
            .filter(|s| pred(s.grupo))
            .map(|s| s.celsius)
            .collect()
    };
    let mut out = Vec::new();
    out.extend(resumir(Grupo::Cpu, &de(&|g| g.familia() == Grupo::Cpu)));
    for g in [
        Grupo::CpuRendimiento,
        Grupo::CpuEficiencia,
        Grupo::Gpu,
        Grupo::Chip,
        Grupo::Ssd,
        Grupo::Bateria,
        Grupo::Otros,
    ] {
        out.extend(resumir(g, &de(&|x| x == g)));
    }
    out
}

/// What `$temp` shows: the CPU's average, or the chip's when the CPU's own
/// sensors are not there.
pub fn temperatura_cpu(l: &LecturaSensores) -> Option<f64> {
    let t = temperaturas(&l.sensores, None);
    let de = |g: Grupo| t.iter().find(|x| x.grupo == g).map(|x| x.celsius);
    de(Grupo::Cpu).or_else(|| de(Grupo::Chip))
}

/// The Sistema tab's temperatures and fans.
pub fn sensores_panel(l: &LecturaSensores, ssd_smart: Option<f64>) -> SensoresPanel {
    SensoresPanel {
        temperaturas: temperaturas(&l.sensores, ssd_smart)
            .into_iter()
            .map(|t| TemperaturaPanel {
                grupo: t.grupo,
                celsius: t.celsius,
                maxima: t.maxima,
                sensores: t.sensores,
            })
            .collect(),
        ventiladores: l
            .ventiladores
            .iter()
            .map(|v| VentiladorPanel {
                numero: u32::from(v.numero),
                rpm: v.rpm,
                minimo: v.minimo,
                maximo: v.maximo,
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// The SMC protocol, pure: key codes, the request struct and value decoding.

/// A four-character code as the SMC takes it (big-endian), or `None` if `s`
/// is not four ASCII bytes.
pub fn codigo(s: &str) -> Option<u32> {
    let b = s.as_bytes();
    (b.len() == 4 && b.is_ascii()).then(|| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The four characters of a code, `None` if they are not printable ASCII.
pub fn texto_codigo(c: u32) -> Option<String> {
    let b = c.to_be_bytes();
    b.iter()
        .all(|x| (0x20..0x7f).contains(x))
        .then(|| b.iter().map(|x| *x as char).collect())
}

/// A fan's key: `F0Ac`, `F1Mn`… `None` past the ninth fan.
pub fn clave_ventilador(indice: u8, sufijo: &str) -> Option<String> {
    (indice < 10 && sufijo.len() == 2).then(|| format!("F{indice}{sufijo}"))
}

/// A value from the SMC's bytes, by its data type. Covers the types its
/// temperature and fan keys use: `fpe2` (unsigned, 2 fraction bits, big
/// endian), `flt ` (f32, little endian: Apple Silicon), `sp78` (signed, 8
/// fraction bits, big endian), `ui8 `, `ui16`, `ui32` (big endian).
pub fn decodificar(tipo: &[u8; 4], datos: &[u8]) -> Option<f64> {
    let dos = || -> Option<[u8; 2]> { datos.get(..2)?.try_into().ok() };
    let cuatro = || -> Option<[u8; 4]> { datos.get(..4)?.try_into().ok() };
    let v = match tipo {
        b"fpe2" => f64::from(u16::from_be_bytes(dos()?)) / 4.0,
        b"flt " => f64::from(f32::from_le_bytes(cuatro()?)),
        b"sp78" => f64::from(i16::from_be_bytes(dos()?)) / 256.0,
        b"ui8 " => f64::from(*datos.first()?),
        b"ui16" => f64::from(u16::from_be_bytes(dos()?)),
        b"ui32" => f64::from(u32::from_be_bytes(cuatro()?)),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

/// The data types `decodificar` knows.
pub fn tipo_conocido(tipo: &[u8; 4]) -> bool {
    decodificar(tipo, &[0; 4]).is_some()
}

/// What this module asks the SMC. Reading only: the SMC's write order (6) has
/// no variant, so no code path can send it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orden {
    /// The key at an index (`data32`), to list them.
    ClaveEn,
    /// A key's size and data type.
    Info,
    /// A key's bytes.
    Leer,
}

impl Orden {
    pub fn byte(self) -> u8 {
        match self {
            Orden::Leer => 5,
            Orden::ClaveEn => 8,
            Orden::Info => 9,
        }
    }
}

/// `IOConnectCallStructMethod` selector of the SMC user client.
pub const SELECTOR_SMC: u32 = 2;

/// `SMCKeyData_t`, the request and answer of the SMC user client: 80 bytes,
/// laid out as the C struct (checked in the tests).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DatosSmc {
    pub clave: u32,
    pub version: [u8; 4],
    pub version_release: u16,
    pub limite: LimiteSmc,
    pub info: InfoSmc,
    pub resultado: u8,
    pub estado: u8,
    pub orden: u8,
    pub dato32: u32,
    pub bytes: [u8; 32],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct LimiteSmc {
    pub version: u16,
    pub longitud: u16,
    pub cpu: u32,
    pub gpu: u32,
    pub memoria: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InfoSmc {
    pub tamano: u32,
    pub tipo: u32,
    pub atributos: u8,
}

impl DatosSmc {
    pub fn pedido(orden: Orden, clave: u32) -> Self {
        DatosSmc {
            clave,
            orden: orden.byte(),
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------------------
// The reader.

/// Where readings come from: the hardware, or a fake in tests.
pub trait Fuente: Send {
    /// `None`: could not read this time.
    fn leer(&mut self) -> Option<LecturaSensores>;
    /// Nobody looks any more: close what is open (what was learned may stay).
    fn soltar(&mut self);
}

/// With the Sistema tab open, or a label showing `$temp`.
pub const INTERVALO_RAPIDO: Duration = Duration::from_secs(2);
/// Otherwise once a minute while the history records (as the CPU's history
/// is fed, `cpu::INTERVALO_LENTO`); with the history off the reader only
/// checks whether someone looks again (it reads nothing). Opening the panel
/// wakes every reader at once anyway.
pub const INTERVALO_LENTO: Duration = Duration::from_secs(60);

/// Temperatures and fans.
///
/// Cost: one IPC to the HID system per sensor (a few dozen on Apple Silicon)
/// and one SMC call per key read, a few milliseconds in all. Every 2 s while
/// the Sistema tab or a `$temp` label shows it; once a minute while the
/// history records (only for the CPU's temperature, `temperatura_cpu`);
/// nothing otherwise.
pub struct LectorSensores {
    fuente: Box<dyn Fuente>,
    /// The bar label uses `$temp` (set by `lib.rs` when the template changes).
    etiqueta: Arc<AtomicBool>,
    /// The history is recording (`Historial::activo`, set by `lib.rs`).
    por_historial: Arc<AtomicBool>,
    vista: Cell<Demanda>,
    abierta: bool,
}

impl LectorSensores {
    pub fn nuevo(etiqueta: Arc<AtomicBool>) -> Self {
        Self::con_fuente(fuente_del_sistema(), etiqueta)
    }

    pub fn con_fuente(fuente: Box<dyn Fuente>, etiqueta: Arc<AtomicBool>) -> Self {
        LectorSensores {
            fuente,
            etiqueta,
            por_historial: Arc::new(AtomicBool::new(false)),
            vista: Cell::new(Demanda::default()),
            abierta: false,
        }
    }

    /// Reads once a minute while `por_historial` is set.
    pub fn con_historial(mut self, por_historial: Arc<AtomicBool>) -> Self {
        self.por_historial = por_historial;
        self
    }

    fn quiere(&self, d: &Demanda) -> bool {
        d.mira(Pestana::Sistema) || self.etiqueta.load(Ordering::Relaxed)
    }
}

impl Lector for LectorSensores {
    fn nombre(&self) -> &'static str {
        "temperaturas y ventiladores"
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
        if !self.quiere(&self.vista.get()) && !self.por_historial.load(Ordering::Relaxed) {
            if self.abierta {
                self.fuente.soltar();
                self.abierta = false;
            }
            return None;
        }
        self.abierta = true;
        self.fuente.leer().map(Muestra::Sensores)
    }
}

/// Off macOS there is nothing to read.
#[cfg(not(target_os = "macos"))]
struct SinSensores;

#[cfg(not(target_os = "macos"))]
impl Fuente for SinSensores {
    fn leer(&mut self) -> Option<LecturaSensores> {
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
        Box::new(SinSensores)
    }
}

// ---------------------------------------------------------------------------
// Private symbols, looked up at run time.

/// A library opened with `dlopen`, never closed. `None` if it is not there.
///
/// Private functions are looked up with `dlsym` instead of being linked: a
/// symbol a future macOS removes then means "no reading", not an app that
/// fails to launch. Only Apple Silicon reads private APIs (HID, IOReport).
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) fn biblioteca(ruta: &std::ffi::CStr) -> Option<usize> {
    // SAFETY: a NUL-terminated path; the handle is kept for the app's life.
    let h = unsafe { libc::dlopen(ruta.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    (!h.is_null()).then_some(h as usize)
}

/// A symbol of a library `biblioteca` opened, or `None` if it does not exist.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) fn simbolo(biblioteca: usize, nombre: &std::ffi::CStr) -> Option<*mut std::ffi::c_void> {
    // SAFETY: a live handle and a NUL-terminated name.
    let p = unsafe { libc::dlsym(biblioteca as *mut std::ffi::c_void, nombre.as_ptr()) };
    (!p.is_null()).then_some(p)
}

#[cfg(target_os = "macos")]
mod macos {
    //! The hardware side. Nothing here may panic: a call that fails leaves
    //! that sensor out of this reading.

    use super::{Fuente, LecturaSensores};

    /// HID first (Apple Silicon), then the SMC for the groups HID lacked and
    /// for the fans.
    #[derive(Default)]
    pub struct Hardware {
        #[cfg(target_arch = "aarch64")]
        hid: Option<hid::Hid>,
        smc: Option<smc::Smc>,
        /// The SMC keys worth reading, found once: listing them takes a
        /// call per key the SMC has, and they do not change while running.
        catalogo: Option<smc::Catalogo>,
    }

    impl Fuente for Hardware {
        fn leer(&mut self) -> Option<LecturaSensores> {
            #[cfg(target_arch = "aarch64")]
            let hid = {
                if self.hid.is_none() {
                    self.hid = hid::Hid::abrir();
                }
                self.hid.as_mut().map(|h| h.leer()).unwrap_or_default()
            };
            #[cfg(not(target_arch = "aarch64"))]
            let hid: Vec<super::Sensor> = Vec::new();

            if self.smc.is_none() {
                self.smc = smc::Smc::abrir();
            }
            let (temperaturas_smc, ventiladores) = match self.smc.as_ref() {
                Some(s) => {
                    if self.catalogo.is_none() {
                        self.catalogo = s.catalogo(cfg!(target_arch = "aarch64"));
                    }
                    match self.catalogo.as_ref() {
                        Some(c) => {
                            let familias: Vec<_> = hid.iter().map(|x| x.grupo.familia()).collect();
                            (s.temperaturas(c, &familias), s.ventiladores(c))
                        }
                        None => (Vec::new(), Vec::new()),
                    }
                }
                None => (Vec::new(), Vec::new()),
            };
            Some(LecturaSensores {
                sensores: super::combinar(hid, temperaturas_smc),
                ventiladores,
            })
        }

        fn soltar(&mut self) {
            #[cfg(target_arch = "aarch64")]
            {
                self.hid = None;
            }
            self.smc = None;
        }
    }

    /// The HID temperature sensors of Apple Silicon.
    ///
    /// Private API, looked up at run time in IOKit (`super::simbolo`), with
    /// these signatures (as exelban/stats and others declare them):
    /// - `IOHIDEventSystemClientRef IOHIDEventSystemClientCreate(CFAllocatorRef)`
    ///   (falls back to the public `IOHIDEventSystemClientCreateSimpleClient`,
    ///   same signature, macOS 10.15+)
    /// - `int IOHIDEventSystemClientSetMatching(IOHIDEventSystemClientRef, CFDictionaryRef)`
    /// - `CFArrayRef IOHIDEventSystemClientCopyServices(IOHIDEventSystemClientRef)`
    /// - `CFTypeRef IOHIDServiceClientCopyProperty(IOHIDServiceClientRef, CFStringRef)`
    /// - `IOHIDEventRef IOHIDServiceClientCopyEvent(IOHIDServiceClientRef, int64_t type, int32_t options, int64_t timestamp)`
    /// - `double IOHIDEventGetFloatValue(IOHIDEventRef, int32_t field)` (64-bit)
    ///
    /// Matching `PrimaryUsagePage = 0xff00` (Apple vendor) and `PrimaryUsage = 5`
    /// (temperature sensor); event type 15 (`kIOHIDEventTypeTemperature`),
    /// field `15 << 16`. Every object returned by a Create/Copy is owned and
    /// released (`CFRetained`); every pointer is null-checked.
    #[cfg(target_arch = "aarch64")]
    mod hid {
        use std::ffi::c_void;
        use std::ptr::{self, NonNull};
        use std::sync::OnceLock;
        use std::time::{Duration, Instant};

        use objc2_core_foundation::{
            CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType,
        };

        use super::super::{biblioteca, grupo_hid, simbolo, Sensor};

        type FnCrear = unsafe extern "C" fn(*const c_void) -> *mut c_void;
        type FnBusqueda = unsafe extern "C" fn(*mut c_void, *const c_void) -> i32;
        type FnServicios = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        type FnPropiedad = unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void;
        type FnEvento = unsafe extern "C" fn(*mut c_void, i64, i32, i64) -> *mut c_void;
        type FnValor = unsafe extern "C" fn(*mut c_void, i32) -> f64;

        struct Funciones {
            crear: FnCrear,
            busqueda: FnBusqueda,
            servicios: FnServicios,
            propiedad: FnPropiedad,
            evento: FnEvento,
            valor: FnValor,
        }

        fn funciones() -> Option<&'static Funciones> {
            static F: OnceLock<Option<Funciones>> = OnceLock::new();
            F.get_or_init(|| {
                let iokit = biblioteca(c"/System/Library/Frameworks/IOKit.framework/IOKit")?;
                let crear = simbolo(iokit, c"IOHIDEventSystemClientCreate")
                    .or_else(|| simbolo(iokit, c"IOHIDEventSystemClientCreateSimpleClient"))?;
                // SAFETY: each symbol has the signature documented above.
                unsafe {
                    Some(Funciones {
                        crear: std::mem::transmute::<*mut c_void, FnCrear>(crear),
                        busqueda: std::mem::transmute::<*mut c_void, FnBusqueda>(simbolo(
                            iokit,
                            c"IOHIDEventSystemClientSetMatching",
                        )?),
                        servicios: std::mem::transmute::<*mut c_void, FnServicios>(simbolo(
                            iokit,
                            c"IOHIDEventSystemClientCopyServices",
                        )?),
                        propiedad: std::mem::transmute::<*mut c_void, FnPropiedad>(simbolo(
                            iokit,
                            c"IOHIDServiceClientCopyProperty",
                        )?),
                        evento: std::mem::transmute::<*mut c_void, FnEvento>(simbolo(
                            iokit,
                            c"IOHIDServiceClientCopyEvent",
                        )?),
                        valor: std::mem::transmute::<*mut c_void, FnValor>(simbolo(
                            iokit,
                            c"IOHIDEventGetFloatValue",
                        )?),
                    })
                }
            })
            .as_ref()
        }

        const PAGINA_APPLE: i32 = 0xff00;
        const USO_TEMPERATURA: i32 = 5;
        const EVENTO_TEMPERATURA: i64 = 15;
        const CAMPO_TEMPERATURA: i32 = 15 << 16;
        /// The list of sensors is asked for again now and then: a Mac can
        /// add some after waking.
        const REDESCUBRIR: Duration = Duration::from_secs(60);
        /// More sensors than any Mac has: a bound, not a limit.
        const TOPE: usize = 256;

        fn puntero<T: ?Sized + objc2_core_foundation::Type>(o: &CFRetained<T>) -> *mut c_void {
            CFRetained::as_ptr(o).as_ptr().cast()
        }

        /// Takes ownership of what a Create/Copy function returned.
        fn propio(p: *mut c_void) -> Option<CFRetained<CFType>> {
            // SAFETY: a +1 CF object from a Create/Copy function, or null.
            NonNull::new(p.cast::<CFType>()).map(|p| unsafe { CFRetained::from_raw(p) })
        }

        pub struct Hid {
            cliente: CFRetained<CFType>,
            servicios: Option<(CFRetained<CFArray<CFType>>, Instant)>,
        }

        // SAFETY: CF objects may be retained, released and used from any
        // thread; this one is only ever used from the scheduler's thread.
        unsafe impl Send for Hid {}

        impl Hid {
            pub fn abrir() -> Option<Hid> {
                let f = funciones()?;
                // SAFETY: NULL is kCFAllocatorDefault.
                let cliente = propio(unsafe { (f.crear)(ptr::null()) })?;
                let claves = [
                    CFString::from_static_str("PrimaryUsagePage"),
                    CFString::from_static_str("PrimaryUsage"),
                ];
                let valores = [
                    CFNumber::new_i32(PAGINA_APPLE),
                    CFNumber::new_i32(USO_TEMPERATURA),
                ];
                let busqueda = CFDictionary::<CFString, CFNumber>::from_slices(
                    &[&*claves[0], &*claves[1]],
                    &[&*valores[0], &*valores[1]],
                );
                // SAFETY: a live client and a dictionary; the call copies it.
                unsafe { (f.busqueda)(puntero(&cliente), puntero(&busqueda)) };
                Some(Hid {
                    cliente,
                    servicios: None,
                })
            }

            fn servicios(&mut self, f: &Funciones) -> Option<&CFArray<CFType>> {
                let viejo = self
                    .servicios
                    .as_ref()
                    .is_none_or(|(_, cuando)| cuando.elapsed() >= REDESCUBRIR);
                if viejo {
                    // SAFETY: a live client; the array returned is owned (+1).
                    let lista = propio(unsafe { (f.servicios)(puntero(&self.cliente)) })
                        .and_then(|l| l.downcast::<objc2_core_foundation::CFArray>().ok())
                        // SAFETY: the array holds IOHIDServiceClient objects, CF types.
                        .map(|l| unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(l) });
                    self.servicios = lista.map(|l| (l, Instant::now()));
                }
                self.servicios.as_ref().map(|(l, _)| &**l)
            }

            pub fn leer(&mut self) -> Vec<Sensor> {
                let Some(f) = funciones() else {
                    return Vec::new();
                };
                let Some(lista) = self.servicios(f) else {
                    return Vec::new();
                };
                let producto = CFString::from_static_str("Product");
                let mut out = Vec::new();
                for i in 0..lista.len().min(TOPE) {
                    let Some(servicio) = lista.get(i) else {
                        continue;
                    };
                    // SAFETY: a live service client and a key; the result is owned.
                    let nombre =
                        propio(unsafe { (f.propiedad)(puntero(&servicio), puntero(&producto)) })
                            .and_then(|n| n.downcast::<CFString>().ok())
                            .map(|n| n.to_string());
                    let Some(grupo) = nombre.as_deref().and_then(grupo_hid) else {
                        continue;
                    };
                    // SAFETY: a live service client; the event is owned, or null.
                    let Some(evento) =
                        propio(unsafe { (f.evento)(puntero(&servicio), EVENTO_TEMPERATURA, 0, 0) })
                    else {
                        continue;
                    };
                    // SAFETY: a live temperature event and its temperature field.
                    let celsius = unsafe { (f.valor)(puntero(&evento), CAMPO_TEMPERATURA) };
                    out.push(Sensor {
                        grupo,
                        prioridad: 0,
                        celsius,
                    });
                }
                out
            }
        }
    }

    /// The SMC, read-only.
    mod smc {
        use objc2_core_foundation::{CFDictionary, CFRetained};
        use objc2_io_kit::{
            io_connect_t, IOConnectCallStructMethod, IOObjectRelease, IOServiceClose,
            IOServiceGetMatchingService, IOServiceMatching, IOServiceOpen,
        };

        use super::super::{
            clave_ventilador, codigo, decodificar, grupo_smc, rpm_valida, texto_codigo,
            tipo_conocido, DatosSmc, Grupo, Orden, Sensor, Ventilador, SELECTOR_SMC,
        };

        /// `MACH_PORT_NULL`: IOKit's default main port on every macOS.
        const PUERTO: libc::mach_port_t = 0;
        /// More keys than any SMC has: a bound for the listing.
        const TOPE_CLAVES: u32 = 4096;

        /// A key worth reading, with what its info said.
        #[derive(Debug, Clone)]
        pub struct Clave {
            codigo: u32,
            tamano: u32,
            tipo: [u8; 4],
        }

        #[derive(Debug, Clone)]
        pub struct ClavesVentilador {
            numero: u8,
            actual: Clave,
            minimo: Option<f64>,
            maximo: Option<f64>,
        }

        #[derive(Debug, Clone, Default)]
        pub struct Catalogo {
            temperaturas: Vec<(Clave, Grupo, u8)>,
            ventiladores: Vec<ClavesVentilador>,
        }

        pub struct Smc {
            conexion: io_connect_t,
        }

        impl Drop for Smc {
            fn drop(&mut self) {
                IOServiceClose(self.conexion);
            }
        }

        impl Smc {
            pub fn abrir() -> Option<Smc> {
                // SAFETY: a NUL-terminated class name; the dictionary is owned.
                let busqueda = unsafe { IOServiceMatching(c"AppleSMC".as_ptr()) }?;
                // SAFETY: a CFMutableDictionary is a CFDictionary.
                let busqueda: CFRetained<CFDictionary> =
                    unsafe { CFRetained::cast_unchecked(busqueda) };
                // SAFETY: the call consumes the dictionary; the service is owned.
                let servicio = unsafe { IOServiceGetMatchingService(PUERTO, Some(busqueda)) };
                if servicio == 0 {
                    return None;
                }
                let mut conexion: io_connect_t = 0;
                #[allow(deprecated)] // libc points to the mach2 crate for this one call.
                // SAFETY: a live service, our own task and an out pointer.
                let kr =
                    unsafe { IOServiceOpen(servicio, libc::mach_task_self(), 0, &mut conexion) };
                IOObjectRelease(servicio);
                (kr == libc::KERN_SUCCESS && conexion != 0).then_some(Smc { conexion })
            }

            fn llamar(
                &self,
                orden: Orden,
                clave: u32,
                ajustar: impl FnOnce(&mut DatosSmc),
            ) -> Option<DatosSmc> {
                let mut entrada = DatosSmc::pedido(orden, clave);
                ajustar(&mut entrada);
                let mut salida = DatosSmc::default();
                let mut tam = std::mem::size_of::<DatosSmc>();
                // SAFETY: two structs of the size given, and an out size.
                let kr = unsafe {
                    IOConnectCallStructMethod(
                        self.conexion,
                        SELECTOR_SMC,
                        (&entrada as *const DatosSmc).cast(),
                        std::mem::size_of::<DatosSmc>(),
                        (&mut salida as *mut DatosSmc).cast(),
                        &mut tam,
                    )
                };
                (kr == libc::KERN_SUCCESS && salida.resultado == 0).then_some(salida)
            }

            fn info(&self, clave: u32) -> Option<Clave> {
                let s = self.llamar(Orden::Info, clave, |_| {})?;
                let tipo = s.info.tipo.to_be_bytes();
                (s.info.tamano > 0 && s.info.tamano <= 32 && tipo_conocido(&tipo)).then_some(
                    Clave {
                        codigo: clave,
                        tamano: s.info.tamano,
                        tipo,
                    },
                )
            }

            fn valor(&self, c: &Clave) -> Option<f64> {
                let s = self.llamar(Orden::Leer, c.codigo, |e| e.info.tamano = c.tamano)?;
                decodificar(&c.tipo, &s.bytes[..c.tamano as usize])
            }

            fn valor_de(&self, clave: &str) -> Option<f64> {
                let c = self.info(codigo(clave)?)?;
                self.valor(&c)
            }

            /// Lists the SMC's keys once and keeps the ones this app shows.
            pub fn catalogo(&self, apple_silicon: bool) -> Option<Catalogo> {
                let total = self.valor_de("#KEY")? as u32;
                let mut cat = Catalogo::default();
                for i in 0..total.min(TOPE_CLAVES) {
                    let Some(s) = self.llamar(Orden::ClaveEn, 0, |e| e.dato32 = i) else {
                        continue;
                    };
                    let Some(nombre) = texto_codigo(s.clave) else {
                        continue;
                    };
                    let Some((grupo, prioridad)) = grupo_smc(&nombre, apple_silicon) else {
                        continue;
                    };
                    if let Some(c) = self.info(s.clave) {
                        cat.temperaturas.push((c, grupo, prioridad));
                    }
                }
                let ventiladores = self.valor_de("FNum").unwrap_or(0.0).clamp(0.0, 10.0) as u8;
                for i in 0..ventiladores {
                    let clave = |sufijo| clave_ventilador(i, sufijo).and_then(|k| codigo(&k));
                    let Some(actual) = clave("Ac").and_then(|k| self.info(k)) else {
                        continue;
                    };
                    let fijo = |sufijo| {
                        clave(sufijo)
                            .and_then(|k| self.info(k))
                            .and_then(|k| self.valor(&k))
                            .and_then(rpm_valida)
                    };
                    cat.ventiladores.push(ClavesVentilador {
                        numero: i + 1,
                        actual,
                        minimo: fijo("Mn"),
                        maximo: fijo("Mx"),
                    });
                }
                Some(cat)
            }

            /// The temperature keys of the families HID did not cover.
            pub fn temperaturas(&self, cat: &Catalogo, cubiertas: &[Grupo]) -> Vec<Sensor> {
                cat.temperaturas
                    .iter()
                    .filter(|(_, g, _)| !cubiertas.contains(&g.familia()))
                    .filter_map(|(c, grupo, prioridad)| {
                        Some(Sensor {
                            grupo: *grupo,
                            prioridad: *prioridad,
                            celsius: self.valor(c)?,
                        })
                    })
                    .collect()
            }

            pub fn ventiladores(&self, cat: &Catalogo) -> Vec<Ventilador> {
                cat.ventiladores
                    .iter()
                    .map(|v| Ventilador {
                        numero: v.numero,
                        rpm: self.valor(&v.actual).and_then(rpm_valida),
                        minimo: v.minimo,
                        maximo: v.maximo,
                    })
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(grupo: Grupo, celsius: f64) -> Sensor {
        Sensor {
            grupo,
            prioridad: 0,
            celsius,
        }
    }

    #[test]
    fn los_nombres_hid_se_agrupan_como_los_entiende_una_persona() {
        let casos = [
            ("pACC MTR Temp Sensor0", Some(Grupo::CpuRendimiento)),
            ("eACC MTR Temp Sensor3", Some(Grupo::CpuEficiencia)),
            ("GPU MTR Temp Sensor1", Some(Grupo::Gpu)),
            ("NAND CH0 temp", Some(Grupo::Ssd)),
            ("gas gauge battery", Some(Grupo::Bateria)),
            ("PMU tdie1", Some(Grupo::Chip)),
            ("PMU2 tdie3", Some(Grupo::Chip)),
            ("SOC MTR Temp Sensor2", Some(Grupo::Chip)),
            ("PMGR SOC Die Temp Sensor0", Some(Grupo::Chip)),
            ("ANE MTR Temp Sensor1", Some(Grupo::Otros)),
            ("ISP MTR Temp Sensor5", Some(Grupo::Otros)),
            ("PMU tdev4", Some(Grupo::Otros)),
            ("PMU tcal", None),
            ("", None),
        ];
        for (nombre, esperado) in casos {
            assert_eq!(grupo_hid(nombre), esperado, "{nombre:?}");
        }
    }

    #[test]
    fn las_claves_smc_de_intel_tienen_grupo_y_prioridad() {
        let i = |k| grupo_smc(k, false);
        assert_eq!(i("TC0C"), Some((Grupo::Cpu, 0)));
        assert_eq!(i("TC3c"), Some((Grupo::Cpu, 0)));
        assert_eq!(i("TCAC"), Some((Grupo::Cpu, 0)));
        assert_eq!(i("TC0D"), Some((Grupo::Cpu, 1)));
        assert_eq!(i("TC0P"), Some((Grupo::Cpu, 2)));
        assert_eq!(i("TG0D"), Some((Grupo::Gpu, 0)));
        assert_eq!(i("TG0P"), Some((Grupo::Gpu, 1)));
        assert_eq!(i("TH0a"), Some((Grupo::Ssd, 0)));
        assert_eq!(i("TB1T"), Some((Grupo::Bateria, 0)));
        assert_eq!(i("TPCD"), Some((Grupo::Otros, 0)));
        assert_eq!(i("TA0P"), None, "el ambiente no es calor del Mac");
        assert_eq!(i("Tp01"), None, "claves de Apple Silicon, no de Intel");
        assert_eq!(i("F0Ac"), None);
        assert_eq!(i("TC0"), None);
    }

    #[test]
    fn las_claves_smc_de_apple_silicon_solo_cubren_lo_que_falte() {
        let a = |k| grupo_smc(k, true);
        assert_eq!(a("Tp01"), Some((Grupo::Cpu, 0)));
        assert_eq!(a("Te05"), Some((Grupo::Cpu, 0)));
        assert_eq!(a("Tf04"), Some((Grupo::Cpu, 0)));
        assert_eq!(a("Tg05"), Some((Grupo::Gpu, 0)));
        assert_eq!(a("TB0T"), Some((Grupo::Bateria, 0)));
        assert_eq!(a("TH0x"), Some((Grupo::Ssd, 0)));
        assert_eq!(a("TC0P"), None);
        // HID gave CPU cores: the SMC's CPU keys stay out, its GPU comes in.
        let hid = vec![s(Grupo::CpuRendimiento, 50.0)];
        let smc = vec![s(Grupo::Cpu, 70.0), s(Grupo::Gpu, 40.0)];
        let todo = combinar(hid, smc);
        assert_eq!(
            todo,
            vec![s(Grupo::CpuRendimiento, 50.0), s(Grupo::Gpu, 40.0)]
        );
    }

    #[test]
    fn cada_grupo_da_su_media_y_su_maxima_y_la_cpu_junta_sus_nucleos() {
        let t = temperaturas(
            &[
                s(Grupo::CpuRendimiento, 60.0),
                s(Grupo::CpuRendimiento, 70.0),
                s(Grupo::CpuEficiencia, 40.0),
                s(Grupo::Gpu, 45.0),
                s(Grupo::Bateria, 30.0),
            ],
            None,
        );
        let grupos: Vec<Grupo> = t.iter().map(|x| x.grupo).collect();
        assert_eq!(
            grupos,
            vec![
                Grupo::Cpu,
                Grupo::CpuRendimiento,
                Grupo::CpuEficiencia,
                Grupo::Gpu,
                Grupo::Bateria
            ]
        );
        let cpu = t[0];
        assert!((cpu.celsius - 170.0 / 3.0).abs() < 1e-9);
        assert_eq!(cpu.maxima, 70.0);
        assert_eq!(cpu.sensores, 3);
        assert_eq!(t[1].celsius, 65.0);
    }

    #[test]
    fn las_lecturas_imposibles_se_descartan() {
        let t = temperaturas(
            &[
                s(Grupo::Gpu, 0.0),
                s(Grupo::Gpu, -3.0),
                s(Grupo::Gpu, 150.0),
                s(Grupo::Gpu, f64::NAN),
                s(Grupo::Gpu, 41.0),
                s(Grupo::Chip, 200.0),
            ],
            None,
        );
        assert_eq!(t.len(), 1, "un grupo sin lecturas válidas no sale");
        assert_eq!((t[0].celsius, t[0].sensores), (41.0, 1));
        assert!(temperaturas(&[], None).is_empty());
    }

    #[test]
    fn en_intel_la_cpu_usa_sus_mejores_sensores() {
        let p = |grupo, prioridad, celsius| Sensor {
            grupo,
            prioridad,
            celsius,
        };
        let t = temperaturas(
            &[
                p(Grupo::Cpu, 2, 40.0),
                p(Grupo::Cpu, 0, 60.0),
                p(Grupo::Cpu, 0, 64.0),
                p(Grupo::Cpu, 1, 58.0),
                p(Grupo::Gpu, 1, 45.0),
            ],
            None,
        );
        assert_eq!((t[0].grupo, t[0].celsius), (Grupo::Cpu, 62.0));
        assert_eq!(
            (t[1].grupo, t[1].celsius),
            (Grupo::Gpu, 45.0),
            "solo había proximidad"
        );
    }

    #[test]
    fn la_temperatura_smart_solo_cubre_el_ssd_si_no_hay_sensor_vivo() {
        let sin = temperaturas(&[s(Grupo::Gpu, 40.0)], Some(38.0));
        assert_eq!(
            sin.last().map(|t| (t.grupo, t.celsius)),
            Some((Grupo::Ssd, 38.0))
        );
        let con = temperaturas(&[s(Grupo::Ssd, 33.0)], Some(38.0));
        assert_eq!(con.len(), 1);
        assert_eq!(con[0].celsius, 33.0);
        assert_eq!(
            temperaturas(&[], Some(0.0)),
            vec![],
            "un SMART sin sensor (0) no cuenta"
        );
    }

    #[test]
    fn temp_es_la_cpu_o_si_no_hay_el_chip() {
        let l = |sensores| LecturaSensores {
            sensores,
            ventiladores: vec![],
        };
        assert_eq!(
            temperatura_cpu(&l(vec![
                s(Grupo::CpuEficiencia, 40.0),
                s(Grupo::Chip, 50.0)
            ])),
            Some(40.0)
        );
        assert_eq!(temperatura_cpu(&l(vec![s(Grupo::Chip, 50.0)])), Some(50.0));
        assert_eq!(temperatura_cpu(&l(vec![s(Grupo::Gpu, 50.0)])), None);
    }

    #[test]
    fn decodificar_los_tipos_del_smc() {
        assert_eq!(
            decodificar(b"fpe2", &[0x1f, 0x40]),
            Some(2000.0),
            "8000 / 4"
        );
        assert_eq!(decodificar(b"fpe2", &[0x00, 0x03]), Some(0.75));
        assert_eq!(decodificar(b"flt ", &1234.5f32.to_le_bytes()), Some(1234.5));
        assert_eq!(decodificar(b"sp78", &[0x2d, 0x80]), Some(45.5));
        assert_eq!(decodificar(b"sp78", &[0xff, 0x00]), Some(-1.0), "con signo");
        assert_eq!(decodificar(b"ui8 ", &[2]), Some(2.0));
        assert_eq!(decodificar(b"ui16", &[0x12, 0x34]), Some(4660.0));
        assert_eq!(decodificar(b"ui32", &[0, 0, 0x08, 0x00]), Some(2048.0));
        assert_eq!(decodificar(b"ui32", &[1, 2]), None, "faltan bytes");
        assert_eq!(decodificar(b"flt ", &f32::NAN.to_le_bytes()), None);
        assert_eq!(decodificar(b"{fds", &[0; 16]), None);
        assert!(tipo_conocido(b"fpe2") && !tipo_conocido(b"ch8*"));
    }

    #[test]
    fn claves_de_cuatro_letras() {
        assert_eq!(codigo("#KEY"), Some(0x234b_4559));
        assert_eq!(codigo("TC0"), None);
        assert_eq!(codigo("TCñ"), None);
        assert_eq!(texto_codigo(0x234b_4559).as_deref(), Some("#KEY"));
        assert_eq!(texto_codigo(0x0000_0001), None);
        assert_eq!(clave_ventilador(0, "Ac").as_deref(), Some("F0Ac"));
        assert_eq!(clave_ventilador(9, "Mx").as_deref(), Some("F9Mx"));
        assert_eq!(clave_ventilador(10, "Ac"), None);
        assert_eq!(rpm_valida(1200.0), Some(1200.0));
        assert_eq!(rpm_valida(0.0), Some(0.0), "un ventilador parado gira a 0");
        assert_eq!(rpm_valida(-1.0), None);
        assert_eq!(rpm_valida(65535.0), None);
    }

    #[test]
    fn el_pedido_al_smc_tiene_la_forma_del_struct_de_c() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<DatosSmc>(), 80);
        assert_eq!(offset_of!(DatosSmc, version), 4);
        assert_eq!(offset_of!(DatosSmc, limite), 12);
        assert_eq!(offset_of!(DatosSmc, info), 28);
        assert_eq!(offset_of!(DatosSmc, resultado), 40);
        assert_eq!(offset_of!(DatosSmc, orden), 42);
        assert_eq!(offset_of!(DatosSmc, dato32), 44);
        assert_eq!(offset_of!(DatosSmc, bytes), 48);
    }

    #[test]
    fn al_smc_solo_se_le_pide_leer() {
        let ordenes = [Orden::ClaveEn, Orden::Info, Orden::Leer];
        let bytes: Vec<u8> = ordenes.iter().map(|o| o.byte()).collect();
        assert_eq!(bytes, vec![8, 9, 5]);
        assert!(!bytes.contains(&6), "6 es escribir");
        let p = DatosSmc::pedido(Orden::Info, 1);
        assert_eq!((p.clave, p.orden, p.resultado), (1, 9, 0));
    }

    struct Falsa {
        lecturas: Arc<std::sync::Mutex<u32>>,
        soltada: Arc<AtomicBool>,
    }

    impl Fuente for Falsa {
        fn leer(&mut self) -> Option<LecturaSensores> {
            *self.lecturas.lock().unwrap() += 1;
            Some(LecturaSensores {
                sensores: vec![s(Grupo::Cpu, 50.0)],
                ventiladores: vec![],
            })
        }
        fn soltar(&mut self) {
            self.soltada.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn solo_se_lee_con_la_pestana_sistema_o_con_temp_en_la_barra() {
        let lecturas = Arc::new(std::sync::Mutex::new(0));
        let soltada = Arc::new(AtomicBool::new(false));
        let etiqueta = Arc::new(AtomicBool::new(false));
        let mut l = LectorSensores::con_fuente(
            Box::new(Falsa {
                lecturas: Arc::clone(&lecturas),
                soltada: Arc::clone(&soltada),
            }),
            Arc::clone(&etiqueta),
        );
        let cerrado = Demanda::default();
        let sistema = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Sistema),
            etiqueta_actividad: false,
        };
        let cpu = Demanda {
            pestana: Some(Pestana::Cpu),
            ..sistema
        };
        assert_eq!(l.intervalo(&cerrado), INTERVALO_LENTO);
        assert!(l.leer().is_none());
        assert_eq!(
            *lecturas.lock().unwrap(),
            0,
            "con el panel cerrado no se toca nada"
        );
        assert_eq!(l.intervalo(&sistema), INTERVALO_RAPIDO);
        assert!(matches!(l.leer(), Some(Muestra::Sensores(_))));
        assert_eq!(l.intervalo(&cpu), INTERVALO_LENTO);
        assert!(l.leer().is_none());
        assert!(
            soltada.load(Ordering::SeqCst),
            "al dejar de mirar se cierra"
        );
        etiqueta.store(true, Ordering::SeqCst);
        assert_eq!(l.intervalo(&cerrado), INTERVALO_RAPIDO, "$temp en la barra");
        assert!(l.leer().is_some());
    }

    #[test]
    fn con_el_historial_grabando_lee_cada_minuto_con_el_panel_cerrado() {
        let lecturas = Arc::new(std::sync::Mutex::new(0));
        let soltada = Arc::new(AtomicBool::new(false));
        let historial = Arc::new(AtomicBool::new(false));
        let mut l = LectorSensores::con_fuente(
            Box::new(Falsa {
                lecturas: Arc::clone(&lecturas),
                soltada: Arc::clone(&soltada),
            }),
            Arc::new(AtomicBool::new(false)),
        )
        .con_historial(Arc::clone(&historial));
        let cerrado = Demanda::default();
        assert_eq!(l.intervalo(&cerrado), INTERVALO_LENTO);
        assert!(l.leer().is_none());
        assert_eq!(*lecturas.lock().unwrap(), 0, "sin historial, nada");
        historial.store(true, Ordering::SeqCst);
        assert_eq!(l.intervalo(&cerrado), INTERVALO_LENTO, "cada minuto");
        let m = l.leer();
        assert!(matches!(&m, Some(Muestra::Sensores(x)) if temperatura_cpu(x) == Some(50.0)));
        historial.store(false, Ordering::SeqCst);
        assert!(l.leer().is_none());
        assert!(soltada.load(Ordering::SeqCst), "y al apagarlo se cierra");
    }

    #[test]
    fn el_lector_real_acepta_un_mac_sin_sensores() {
        // CI runs on a virtual Mac that may have no sensors and no fans:
        // whatever it finds must be sane, and nothing may panic.
        let mut l = LectorSensores::nuevo(Arc::new(AtomicBool::new(true)));
        l.intervalo(&Demanda::default());
        if let Some(Muestra::Sensores(lectura)) = l.leer() {
            for t in temperaturas(&lectura.sensores, None) {
                assert!(valida(t.celsius) && t.maxima >= t.celsius);
            }
            for v in &lectura.ventiladores {
                assert!(v.numero >= 1);
                assert!(v.rpm.is_none_or(|r| r >= 0.0));
            }
        }
    }

    #[test]
    fn el_panel_lleva_grupos_y_ventiladores_sin_rutas() {
        let l = LecturaSensores {
            sensores: vec![s(Grupo::CpuRendimiento, 55.0), s(Grupo::Gpu, 44.0)],
            ventiladores: vec![Ventilador {
                numero: 1,
                rpm: Some(1800.0),
                minimo: Some(1200.0),
                maximo: None,
            }],
        };
        let p = sensores_panel(&l, Some(36.0));
        let grupos: Vec<Grupo> = p.temperaturas.iter().map(|t| t.grupo).collect();
        assert_eq!(
            grupos,
            vec![Grupo::Cpu, Grupo::CpuRendimiento, Grupo::Gpu, Grupo::Ssd]
        );
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["temperaturas"][1]["grupo"], "cpu_rendimiento");
        assert!(
            json["ventiladores"][0]["maximo"].is_null(),
            "sin medir es null, no 0"
        );
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
    }
}
