//! The network (S3): throughput per interface and in total, the interface the
//! Mac reaches the internet through with its addresses and router, and the
//! latency to that router.
//!
//! Throughput comes from `sysctl` `NET_RT_IFLIST2`, whose `if_data64` has
//! 64-bit counters (`getifaddrs`' `if_data` is 32-bit and wraps every 4 GB).
//! Rates are differences of those counters over the time between two
//! readings; a counter that goes back (the interface was reset) gives no rate
//! for that step, never a negative one.
//!
//! The total counts only interfaces whose traffic is not already counted by
//! another one: a VPN tunnel (`utun`, `ipsec`, `ppp`, `wg`…) carries packets
//! that also cross the Wi-Fi or Ethernet below it, and a bridge carries its
//! members' (`cuenta_en_total`).
//!
//! The primary interface and the router come from SystemConfiguration's
//! dynamic store (`State:/Network/Global/IPv4`), the addresses from
//! `getifaddrs`, the kind of each interface from `SCNetworkInterfaceCopyAll`.
//! The latency is one ICMP echo to the router (`latencia.rs`), never to
//! anything outside the local network.
//!
//! Nothing here runs with the panel closed, unless the bar's label shows
//! `$bajada` or `$subida`, and then only the throughput.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::actividad::Anillo;
use crate::estado_panel::{
    id_panel, AppRed, ConexionPanel, InterfazPanel, RedPanel, SsidPanel, TasaRed, TipoInterfaz,
};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};
use crate::procesos::{self, AppDe};

// ---------------------------------------------------------------------------
// The kernel's interface list, as bytes. Pure, so a synthetic buffer tests it.

/// `ifm_type` of the messages `NET_RT_IFLIST2` returns per interface.
pub const RTM_IFINFO2: u8 = 0x12;
const IFF_UP: i32 = 0x1;
const IFF_LOOPBACK: i32 = 0x8;

/// Offsets in `struct if_msghdr2` (`#pragma pack(4)`), which the macOS part
/// checks against libc's own definition at compile time.
pub mod desplazamiento {
    pub const TIPO: usize = 3;
    pub const FLAGS: usize = 8;
    pub const INDICE: usize = 12;
    /// Where `ifm_data` (`struct if_data64`) starts.
    pub const DATOS: usize = 32;
    /// `ifi_ibytes` and `ifi_obytes`, from the start of `if_data64`.
    pub const IBYTES: usize = 64;
    pub const OBYTES: usize = 72;
    /// `if_msghdr2` up to the end of `ifi_obytes`: anything shorter is not
    /// one we can read.
    pub const MINIMO: usize = DATOS + OBYTES + 8;
}

/// One interface as the kernel reports it, before any rate.
#[derive(Debug, Clone, PartialEq)]
pub struct LecturaInterfaz {
    pub indice: u16,
    pub flags: i32,
    /// Bytes received and sent since it came up.
    pub bajados: u64,
    pub subidos: u64,
}

fn u16_en(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn i32_en(b: &[u8], i: usize) -> Option<i32> {
    Some(i32::from_ne_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn u64_en(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// The `RTM_IFINFO2` messages of a `NET_RT_IFLIST2` buffer. The address
/// messages between them are skipped; a truncated or zero-length message ends
/// the walk instead of looping or reading past the buffer.
pub fn parsear_iflist2(buf: &[u8]) -> Vec<LecturaInterfaz> {
    use desplazamiento as d;
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(largo) = u16_en(buf, pos) {
        let largo = largo as usize;
        if largo < 4 || pos + largo > buf.len() {
            break;
        }
        let m = &buf[pos..pos + largo];
        if m[d::TIPO] == RTM_IFINFO2 && largo >= d::MINIMO {
            if let (Some(flags), Some(indice), Some(bajados), Some(subidos)) = (
                i32_en(m, d::FLAGS),
                u16_en(m, d::INDICE),
                u64_en(m, d::DATOS + d::IBYTES),
                u64_en(m, d::DATOS + d::OBYTES),
            ) {
                out.push(LecturaInterfaz {
                    indice,
                    flags,
                    bajados,
                    subidos,
                });
            }
        }
        pos += largo;
    }
    out
}

/// Up and not the loopback.
pub fn se_cuenta(flags: i32) -> bool {
    flags & IFF_UP != 0 && flags & IFF_LOOPBACK == 0
}

/// Interfaces whose traffic already crosses another one: tunnels (a VPN's
/// packets go out through the Wi-Fi too) and bridges (their members carry it).
const VIRTUALES: [&str; 9] = [
    "lo", "utun", "ipsec", "ppp", "tun", "tap", "gif", "stf", "wg",
];

/// Whether an interface's traffic goes into the total. Bridges are left out
/// as well: the Thunderbolt bridge's traffic is its members'.
pub fn cuenta_en_total(nombre: &str) -> bool {
    !VIRTUALES.iter().any(|p| nombre.starts_with(p)) && !nombre.starts_with("bridge")
}

// ---------------------------------------------------------------------------
// From counters to rates.

/// Bytes per second between two readings of one interface. `None` when a
/// counter went back (the interface was reset) or no time passed.
pub fn tasa(antes: (u64, u64, Instant), ahora: (u64, u64, Instant)) -> Option<TasaRed> {
    let dt = ahora.2.checked_duration_since(antes.2)?.as_secs_f64();
    if dt <= 0.0 || ahora.0 < antes.0 || ahora.1 < antes.1 {
        return None;
    }
    Some(TasaRed {
        bajada: (ahora.0 - antes.0) as f64 / dt,
        subida: (ahora.1 - antes.1) as f64 / dt,
    })
}

/// One interface by name: (name, flags, received, sent).
pub type Contadores = (String, i32, u64, u64);

/// Where the throughput reader gets its counters (the kernel, or a test).
pub type FuenteRed = Box<dyn FnMut() -> Option<Vec<Contadores>> + Send>;

/// One interface with its rate, what `Muestra::Red` carries.
#[derive(Debug, Clone, PartialEq)]
pub struct InterfazRed {
    pub nombre: String,
    pub actual: Option<TasaRed>,
    pub bajados: u64,
    pub subidos: u64,
}

/// Every interface that is up, the total and its last two minutes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RedTotales {
    pub interfaces: Vec<InterfazRed>,
    /// None when some interface of the total has no rate this step (just
    /// appeared, or was reset): a sum without it would be too low.
    pub actual: Option<TasaRed>,
    pub serie: Vec<Option<TasaRed>>,
}

/// Samples of the total kept in memory: two minutes at one per second.
pub const MUESTRAS: usize = 120;

/// Turns readings into rates, keeping the previous counters and the ring.
#[derive(Debug)]
pub struct Seguimiento {
    previos: HashMap<String, (u64, u64, Instant)>,
    anillo: Anillo<TasaRed>,
    anterior: Option<Instant>,
}

impl Default for Seguimiento {
    fn default() -> Self {
        Seguimiento {
            previos: HashMap::new(),
            anillo: Anillo::nuevo(MUESTRAS, INTERVALO_RAPIDO),
            anterior: None,
        }
    }
}

impl Seguimiento {
    /// `lecturas`: (name, flags, received, sent). Interfaces that are down or
    /// the loopback are left out.
    pub fn registrar(&mut self, lecturas: Vec<Contadores>, en: Instant) -> RedTotales {
        let lecturas: Vec<_> = lecturas
            .into_iter()
            .filter(|(_, flags, _, _)| se_cuenta(*flags))
            .collect();
        let vigentes: HashSet<&str> = lecturas.iter().map(|l| l.0.as_str()).collect();
        self.previos.retain(|n, _| vigentes.contains(n.as_str()));
        let mut total = Some(TasaRed::default());
        let mut interfaces = Vec::with_capacity(lecturas.len());
        for (nombre, _, bajados, subidos) in lecturas {
            let ahora = (bajados, subidos, en);
            let actual = self
                .previos
                .insert(nombre.clone(), ahora)
                .and_then(|antes| tasa(antes, ahora));
            if cuenta_en_total(&nombre) {
                total = match (total, actual) {
                    (Some(mut t), Some(a)) => {
                        t += a;
                        Some(t)
                    }
                    _ => None,
                };
            }
            interfaces.push(InterfazRed {
                nombre,
                actual,
                bajados,
                subidos,
            });
        }
        let dt = self.anterior.and_then(|a| en.checked_duration_since(a));
        self.anterior = Some(en);
        self.anillo.empujar(dt, total);
        RedTotales {
            interfaces,
            actual: total,
            serie: self.anillo.serie(),
        }
    }
}

// ---------------------------------------------------------------------------
// The primary interface. Pure parts.

/// The address to show among an interface's IPv6 ones: a global one, else a
/// unique local one, else the link-local one.
pub fn elegir_ipv6(direcciones: &[Ipv6Addr]) -> Option<Ipv6Addr> {
    let rango = |a: &Ipv6Addr| {
        let s = a.segments()[0];
        if s & 0xe000 == 0x2000 {
            0
        } else if s & 0xfe00 == 0xfc00 {
            1
        } else if s & 0xffc0 == 0xfe80 {
            2
        } else {
            3
        }
    };
    direcciones
        .iter()
        .filter(|a| rango(a) < 3)
        .min_by_key(|a| rango(a))
        .copied()
}

/// The first IPv4 address that is not link-local (169.254/16, no DHCP answer),
/// else that one.
pub fn elegir_ipv4(direcciones: &[Ipv4Addr]) -> Option<Ipv4Addr> {
    direcciones
        .iter()
        .find(|a| !a.is_link_local())
        .or_else(|| direcciones.first())
        .copied()
}

/// What the dynamic store says about IPv4 routing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Global {
    pub interfaz: Option<String>,
    pub router: Option<Ipv4Addr>,
}

/// A router as the store writes it. Anything that is not an IPv4 address (an
/// IPv6 one, garbage) is no router to ping.
pub fn router_de(texto: &str) -> Option<Ipv4Addr> {
    texto.trim().parse().ok()
}

/// SystemConfiguration's interface type to ours: `IEEE80211` is Wi-Fi,
/// `Ethernet` Ethernet (also a Thunderbolt or USB adapter), anything else
/// (Bluetooth PAN, a modem, a phone's tethering) other.
pub fn tipo_de(tipo_sc: &str) -> TipoInterfaz {
    match tipo_sc {
        "IEEE80211" => TipoInterfaz::Wifi,
        "Ethernet" => TipoInterfaz::Ethernet,
        _ => TipoInterfaz::Otra,
    }
}

/// An interface's kind and the name System Settings gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Clase {
    pub tipo: TipoInterfaz,
    pub nombre: Option<String>,
}

/// The primary interface, as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Principal {
    pub interfaz: String,
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
    pub router: Option<Ipv4Addr>,
}

/// What `Muestra::RedInfo` carries.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InfoRed {
    /// None: no network (or the store could not be read).
    pub principal: Option<Principal>,
    /// By BSD name.
    pub clases: HashMap<String, Clase>,
    pub latencia_ms: Option<f64>,
    pub ip_publica: Option<String>,
    pub ip_publica_activa: bool,
    pub ssid: Option<SsidPanel>,
}

// ---------------------------------------------------------------------------
// Work that may take a while (a ping, a process, an HTTPS request) runs on a
// thread of its own, so the readers' thread never waits on it.

/// One background job at a time, and its latest result.
pub struct Fondo<T> {
    resultado: Arc<Mutex<Option<T>>>,
    en_curso: Arc<AtomicBool>,
}

impl<T> Default for Fondo<T> {
    fn default() -> Self {
        Fondo {
            resultado: Arc::new(Mutex::new(None)),
            en_curso: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl<T: Send + 'static> Fondo<T> {
    /// Starts `trabajo` unless one is still running. False when it did not.
    pub fn lanzar(
        &self,
        nombre: &str,
        trabajo: impl FnOnce() -> Option<T> + Send + 'static,
    ) -> bool {
        if self.en_curso.swap(true, Ordering::SeqCst) {
            return false;
        }
        let (resultado, en_curso) = (Arc::clone(&self.resultado), Arc::clone(&self.en_curso));
        let hilo = std::thread::Builder::new()
            .name(nombre.to_string())
            .spawn(move || {
                // A job that panics must still free the slot.
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(trabajo));
                if let Ok(Some(v)) = r {
                    *resultado.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
                }
                en_curso.store(false, Ordering::SeqCst);
            });
        if hilo.is_err() {
            self.en_curso.store(false, Ordering::SeqCst);
            return false;
        }
        true
    }

    /// The latest result, taken: the next call gives None until a job ends.
    pub fn tomar(&self) -> Option<T> {
        self.resultado
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn ocupado(&self) -> bool {
        self.en_curso.load(Ordering::SeqCst)
    }
}

/// Runs a program, giving up after `tope`: the child is killed and nothing is
/// returned. Only stdout is kept; stdin and stderr are closed.
pub fn ejecutar_con_tope(cmd: &mut std::process::Command, tope: Duration) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::process::Stdio;
    let mut hijo = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read on another thread, so a full pipe never stalls the child.
    let mut salida = hijo.stdout.take()?;
    let lector = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = salida.read_to_end(&mut v);
        v
    });
    let limite = Instant::now() + tope;
    let estado = loop {
        match hijo.try_wait() {
            Ok(Some(e)) => break Some(e),
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                break None;
            }
        }
    };
    let v = lector.join().ok()?;
    estado.filter(|e| e.success()).map(|_| v)
}

// ---------------------------------------------------------------------------
// The readers.

/// With the Red tab open, or the label showing `$bajada`/`$subida`.
pub const INTERVALO_RAPIDO: Duration = Duration::from_secs(1);
/// Otherwise once a minute while the history records, as the CPU and the
/// disk activity do (the rate is then the minute's average: the difference
/// of the lifetime counters); with the history off the reader does nothing,
/// and this is only how soon it notices. Opening the panel wakes the
/// scheduler anyway.
pub const INTERVALO_INACTIVO: Duration = Duration::from_secs(60);

/// Throughput per interface and in total.
///
/// Cost: one `sysctl` that copies a few hundred bytes per interface and one
/// `if_indextoname` per interface, microseconds. Every second while the Red
/// tab is open or the label shows a network rate; once a minute for the
/// history while it records; otherwise nothing at all.
pub struct LectorRed {
    fuente: FuenteRed,
    seguimiento: Seguimiento,
    /// The bar's label shows `$bajada` or `$subida` (set by lib.rs).
    pub etiqueta: Arc<AtomicBool>,
    /// The history is recording (`Historial::activo`, set by lib.rs).
    pub por_historial: Arc<AtomicBool>,
    vista: std::cell::Cell<Demanda>,
}

impl LectorRed {
    pub fn nuevo(etiqueta: Arc<AtomicBool>) -> Self {
        #[cfg(target_os = "macos")]
        let fuente = Box::new(macos::interfaces);
        #[cfg(not(target_os = "macos"))]
        let fuente = Box::new(|| None);
        Self::con_fuente(etiqueta, fuente)
    }

    pub fn con_fuente(etiqueta: Arc<AtomicBool>, fuente: FuenteRed) -> Self {
        LectorRed {
            fuente,
            seguimiento: Seguimiento::default(),
            etiqueta,
            por_historial: Arc::new(AtomicBool::new(false)),
            vista: std::cell::Cell::new(Demanda::default()),
        }
    }

    /// Reads once a minute while `por_historial` is set.
    pub fn con_historial(mut self, por_historial: Arc<AtomicBool>) -> Self {
        self.por_historial = por_historial;
        self
    }

    fn activo(&self, d: &Demanda) -> bool {
        d.mira(Pestana::Red) || self.etiqueta.load(Ordering::Relaxed)
    }

    fn de_fondo(&self) -> bool {
        self.por_historial.load(Ordering::Relaxed)
    }
}

impl Lector for LectorRed {
    fn nombre(&self) -> &'static str {
        "red"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if self.activo(d) {
            INTERVALO_RAPIDO
        } else {
            INTERVALO_INACTIVO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.activo(&self.vista.get()) && !self.de_fondo() {
            self.seguimiento = Seguimiento::default();
            return None;
        }
        let lecturas = (self.fuente)()?;
        Some(Muestra::Red(
            self.seguimiento.registrar(lecturas, Instant::now()),
        ))
    }
}

/// The primary interface, the router and the latency, every few seconds.
pub const INTERVALO_INFO: Duration = Duration::from_secs(5);
/// A latency older than this is no longer "now".
const LATENCIA_VIGENTE: Duration = Duration::from_secs(15);
/// Interface kinds are read again at most this often, and only when an
/// interface appears whose kind is not known.
const CADA_CLASES: Duration = Duration::from_secs(60);

/// What the info reader needs from the system, so a test can stand in.
pub struct FuentesInfo {
    pub global: fn() -> Option<Global>,
    pub direcciones: fn(&str) -> (Vec<Ipv4Addr>, Vec<Ipv6Addr>),
    pub clases: fn() -> Option<HashMap<String, Clase>>,
    pub nombres: fn() -> Vec<String>,
    pub latencia: fn(Ipv4Addr) -> Option<Duration>,
}

impl Default for FuentesInfo {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        {
            FuentesInfo {
                global: macos::global,
                direcciones: macos::direcciones,
                clases: macos::clases,
                nombres: macos::nombres,
                latencia: |r| crate::latencia::medir(r, crate::latencia::TOPE),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            FuentesInfo {
                global: || None,
                direcciones: |_| (Vec::new(), Vec::new()),
                clases: || None,
                nombres: Vec::new,
                latencia: |_| None,
            }
        }
    }
}

/// The primary interface with its addresses and router, the latency to the
/// router, and the two opt-in figures (public IP, Wi-Fi name).
///
/// Cost: one dynamic-store lookup and one `getifaddrs`, well under a
/// millisecond, every 5 s with the Red tab open; the interface kinds
/// (`SCNetworkInterfaceCopyAll`, a few milliseconds) only when an unknown
/// interface shows up, at most once a minute. The ping runs on its own
/// thread, one packet of 64 bytes to the router, and waits at most 1 s.
/// With the tab closed, nothing.
pub struct LectorRedInfo {
    fuentes: FuentesInfo,
    pub opciones: crate::red_opciones::Opciones,
    externo: crate::red_opciones::Externo,
    clases: HashMap<String, Clase>,
    clases_en: Option<Instant>,
    ping: Fondo<(Instant, Option<Duration>)>,
    latencia: Option<(Instant, Option<Duration>)>,
    vista: std::cell::Cell<Demanda>,
}

impl LectorRedInfo {
    pub fn nuevo(opciones: crate::red_opciones::Opciones) -> Self {
        Self::con_fuentes(opciones, FuentesInfo::default())
    }

    pub fn con_fuentes(opciones: crate::red_opciones::Opciones, fuentes: FuentesInfo) -> Self {
        LectorRedInfo {
            fuentes,
            opciones,
            externo: crate::red_opciones::Externo::default(),
            clases: HashMap::new(),
            clases_en: None,
            ping: Fondo::default(),
            latencia: None,
            vista: std::cell::Cell::new(Demanda::default()),
        }
    }

    fn clases_al_dia(&mut self, ahora: Instant) {
        let faltan = (self.fuentes.nombres)()
            .iter()
            .any(|n| cuenta_en_total(n) && !self.clases.contains_key(n));
        let toca = self
            .clases_en
            .is_none_or(|e| ahora.saturating_duration_since(e) >= CADA_CLASES);
        if (faltan || self.clases.is_empty()) && toca {
            self.clases_en = Some(ahora);
            if let Some(c) = (self.fuentes.clases)() {
                self.clases = c;
            }
        }
    }
}

impl Lector for LectorRedInfo {
    fn nombre(&self) -> &'static str {
        "conexión de red"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if d.mira(Pestana::Red) {
            INTERVALO_INFO
        } else {
            INTERVALO_INACTIVO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.vista.get().mira(Pestana::Red) {
            self.latencia = None;
            return None;
        }
        let ahora = Instant::now();
        self.clases_al_dia(ahora);
        let global = (self.fuentes.global)();
        let principal = global.as_ref().and_then(|g| {
            let interfaz = g.interfaz.clone()?;
            let (v4, v6) = (self.fuentes.direcciones)(&interfaz);
            Some(Principal {
                ipv4: elegir_ipv4(&v4),
                ipv6: elegir_ipv6(&v6),
                router: g.router,
                interfaz,
            })
        });
        // The previous ping's result, then the next ping.
        if let Some(r) = self.ping.tomar() {
            self.latencia = Some(r);
        }
        let router = principal.as_ref().and_then(|p| p.router);
        if let Some(router) = router {
            let medir = self.fuentes.latencia;
            self.ping.lanzar("red: latencia", move || {
                Some((Instant::now(), medir(router)))
            });
        }
        let latencia_ms = self
            .latencia
            .filter(|(en, _)| {
                router.is_some() && ahora.saturating_duration_since(*en) <= LATENCIA_VIGENTE
            })
            .and_then(|(_, d)| d)
            .map(|d| d.as_secs_f64() * 1000.0);
        let es_wifi = principal
            .as_ref()
            .and_then(|p| self.clases.get(&p.interfaz))
            .map(|c| c.tipo == TipoInterfaz::Wifi);
        let externo = self.externo.leer(&self.opciones, es_wifi, ahora);
        Some(Muestra::RedInfo(InfoRed {
            principal,
            clases: self.clases.clone(),
            latencia_ms,
            ip_publica: externo.ip_publica,
            ip_publica_activa: externo.ip_publica_activa,
            ssid: externo.ssid,
        }))
    }
}

// ---------------------------------------------------------------------------
// The panel.

/// Interfaces the panel lists, besides the primary one.
pub const INTERFACES_EN_PANEL: usize = 6;
pub const APPS_EN_PANEL: usize = 5;

/// The Red tab. Only names, figures and opaque ids: `icono` gives an app's
/// icon id (`Iconos::registrar`). None until something was read.
pub fn red_panel(
    totales: Option<&RedTotales>,
    info: Option<&InfoRed>,
    apps: Option<&[(AppDe, TasaRed)]>,
    icono: &dyn Fn(&Path) -> String,
) -> Option<RedPanel> {
    if totales.is_none() && info.is_none() {
        return None;
    }
    let principal = info.and_then(|i| i.principal.as_ref());
    let clase = |n: &str| info.and_then(|i| i.clases.get(n));
    let tipo = |n: &str| clase(n).map_or(TipoInterfaz::Otra, |c| c.tipo);
    let nombre = |n: &str| {
        clase(n)
            .and_then(|c| c.nombre.clone())
            .unwrap_or_else(|| n.to_string())
    };
    let es_principal = |n: &str| principal.is_some_and(|p| p.interfaz == n);
    let mut interfaces: Vec<InterfazPanel> = totales
        .map(|t| {
            t.interfaces
                .iter()
                // Only those that moved something, or the primary (a VPN's
                // tunnel can be it).
                .filter(|i| {
                    es_principal(&i.nombre)
                        || (cuenta_en_total(&i.nombre) && i.bajados + i.subidos > 0)
                })
                .map(|i| InterfazPanel {
                    id: i.nombre.clone(),
                    nombre: nombre(&i.nombre),
                    tipo: tipo(&i.nombre),
                    principal: es_principal(&i.nombre),
                    actual: i.actual,
                    bajados_total: i.bajados,
                    subidos_total: i.subidos,
                })
                .collect()
        })
        .unwrap_or_default();
    interfaces.sort_by(|a, b| b.principal.cmp(&a.principal).then_with(|| a.id.cmp(&b.id)));
    interfaces.truncate(INTERFACES_EN_PANEL + 1);
    Some(RedPanel {
        actual: totales.and_then(|t| t.actual),
        serie: totales.map(|t| t.serie.clone()).unwrap_or_default(),
        interfaces,
        conexion: principal.map(|p| ConexionPanel {
            nombre: nombre(&p.interfaz),
            tipo: tipo(&p.interfaz),
            ipv4: p.ipv4.map(|a| a.to_string()),
            ipv6: p.ipv6.map(|a| a.to_string()),
            router: p.router.map(|a| a.to_string()),
            interfaz: p.interfaz.clone(),
        }),
        latencia_ms: info.and_then(|i| i.latencia_ms),
        ip_publica: info.and_then(|i| i.ip_publica.clone()),
        ip_publica_activa: info.is_some_and(|i| i.ip_publica_activa),
        ssid: info.and_then(|i| i.ssid.clone()),
        apps: apps.map(|lista| {
            lista
                .iter()
                .take(APPS_EN_PANEL)
                .map(|(app, t)| AppRed {
                    id: procesos::id_app(app, icono),
                    nombre: app.nombre.clone(),
                    bajada: t.bajada,
                    subida: t.subida,
                })
                .collect()
        }),
        monitor: Some(id_panel(&crate::monitor::id("red"))),
    })
}

/// The total rates for the bar's label (`$bajada`, `$subida`).
pub fn tasas_etiqueta(t: Option<&RedTotales>) -> Option<TasaRed> {
    t.and_then(|t| t.actual)
}

// ---------------------------------------------------------------------------
// macOS. Nothing here may panic or block: a call that fails gives no reading.

#[cfg(target_os = "macos")]
mod macos {
    use super::{desplazamiento as d, parsear_iflist2, tipo_de, Clase, Global};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr};
    use std::net::{Ipv4Addr, Ipv6Addr};

    use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};

    // The offsets the pure parser uses are libc's.
    const _: () = {
        assert!(std::mem::offset_of!(libc::if_msghdr2, ifm_type) == d::TIPO);
        assert!(std::mem::offset_of!(libc::if_msghdr2, ifm_flags) == d::FLAGS);
        assert!(std::mem::offset_of!(libc::if_msghdr2, ifm_index) == d::INDICE);
        assert!(std::mem::offset_of!(libc::if_msghdr2, ifm_data) == d::DATOS);
        assert!(std::mem::offset_of!(libc::if_data64, ifi_ibytes) == d::IBYTES);
        assert!(std::mem::offset_of!(libc::if_data64, ifi_obytes) == d::OBYTES);
        assert!(super::RTM_IFINFO2 as libc::c_int == libc::RTM_IFINFO2);
    };

    /// The `NET_RT_IFLIST2` buffer. Interfaces can appear between the size
    /// query and the copy: a few tries with the size asked again.
    fn iflist2() -> Option<Vec<u8>> {
        let mut mib = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
        for _ in 0..3 {
            let mut largo: libc::size_t = 0;
            let r = unsafe {
                libc::sysctl(
                    mib.as_mut_ptr(),
                    mib.len() as u32,
                    std::ptr::null_mut(),
                    &mut largo,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if r != 0 || largo == 0 {
                return None;
            }
            // Room for an interface that appears meanwhile.
            largo += 4096;
            let mut buf = vec![0u8; largo];
            let r = unsafe {
                libc::sysctl(
                    mib.as_mut_ptr(),
                    mib.len() as u32,
                    buf.as_mut_ptr().cast(),
                    &mut largo,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if r == 0 {
                buf.truncate(largo);
                return Some(buf);
            }
            if std::io::Error::last_os_error().raw_os_error() != Some(libc::ENOMEM) {
                return None;
            }
        }
        None
    }

    fn nombre_de(indice: u16) -> Option<String> {
        let mut buf = [0 as c_char; libc::IF_NAMESIZE];
        let r = unsafe { libc::if_indextoname(indice as u32, buf.as_mut_ptr()) };
        if r.is_null() {
            return None;
        }
        let n = unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        (!n.is_empty()).then_some(n)
    }

    /// (name, flags, received, sent) of every interface.
    pub fn interfaces() -> Option<Vec<super::Contadores>> {
        let buf = iflist2()?;
        Some(
            parsear_iflist2(&buf)
                .into_iter()
                .filter_map(|l| Some((nombre_de(l.indice)?, l.flags, l.bajados, l.subidos)))
                .collect(),
        )
    }

    /// The names of the interfaces that are up, for the kinds' cache.
    pub fn nombres() -> Vec<String> {
        interfaces()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, f, _, _)| super::se_cuenta(*f))
            .map(|(n, ..)| n)
            .collect()
    }

    /// IPv4 and IPv6 addresses of one interface.
    pub fn direcciones(interfaz: &str) -> (Vec<Ipv4Addr>, Vec<Ipv6Addr>) {
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        let mut lista: *mut libc::ifaddrs = std::ptr::null_mut();
        if unsafe { libc::getifaddrs(&mut lista) } != 0 || lista.is_null() {
            return (v4, v6);
        }
        let mut p = lista;
        // Bounded: a corrupt list must not keep the reader busy.
        for _ in 0..4096 {
            if p.is_null() {
                break;
            }
            let ifa = unsafe { &*p };
            p = ifa.ifa_next;
            if ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
                continue;
            }
            let nombre = unsafe { CStr::from_ptr(ifa.ifa_name) };
            if nombre.to_bytes() != interfaz.as_bytes() {
                continue;
            }
            match unsafe { (*ifa.ifa_addr).sa_family } as i32 {
                libc::AF_INET => {
                    let s = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                    v4.push(Ipv4Addr::from(u32::from_be(s.sin_addr.s_addr)));
                }
                libc::AF_INET6 => {
                    let s = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
                    v6.push(Ipv6Addr::from(s.sin6_addr.s6_addr));
                }
                _ => {}
            }
        }
        unsafe { libc::freeifaddrs(lista) };
        (v4, v6)
    }

    // SystemConfiguration, declared by hand: only these few calls.
    type Ref = *const c_void;
    #[link(name = "SystemConfiguration", kind = "framework")]
    extern "C" {
        fn SCDynamicStoreCreate(alloc: Ref, nombre: Ref, callout: Ref, contexto: Ref) -> Ref;
        fn SCDynamicStoreCopyValue(store: Ref, clave: Ref) -> Ref;
        fn SCNetworkInterfaceCopyAll() -> Ref;
        fn SCNetworkInterfaceGetBSDName(i: Ref) -> Ref;
        fn SCNetworkInterfaceGetInterfaceType(i: Ref) -> Ref;
        fn SCNetworkInterfaceGetLocalizedDisplayName(i: Ref) -> Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(a: Ref) -> isize;
        fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
        fn CFGetTypeID(r: Ref) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFArrayGetTypeID() -> usize;
    }

    /// A CF object returned by a Copy/Create call: owned, released on drop.
    fn propio<T: objc2_core_foundation::Type>(r: Ref) -> Option<CFRetained<T>> {
        let p = std::ptr::NonNull::new(r as *mut T)?;
        Some(unsafe { CFRetained::from_raw(p) })
    }

    /// A string returned by a Get call (not owned), copied out.
    fn texto(r: Ref) -> Option<String> {
        if r.is_null() || unsafe { CFGetTypeID(r) != CFStringGetTypeID() } {
            return None;
        }
        Some(unsafe { &*(r as *const CFString) }.to_string())
    }

    pub fn global() -> Option<Global> {
        let nombre = CFString::from_static_str("Disk Use Analyzer");
        let store: CFRetained<CFType> = propio(unsafe {
            SCDynamicStoreCreate(
                std::ptr::null(),
                (&*nombre as *const CFString).cast(),
                std::ptr::null(),
                std::ptr::null(),
            )
        })?;
        let clave = CFString::from_static_str("State:/Network/Global/IPv4");
        let valor = unsafe {
            SCDynamicStoreCopyValue(
                (&*store as *const CFType).cast(),
                (&*clave as *const CFString).cast(),
            )
        };
        // No value: no IPv4 route, which is an answer, not a failure.
        let Some(valor) = propio::<CFType>(valor) else {
            return Some(Global::default());
        };
        let crudo: Ref = (&*valor as *const CFType).cast();
        if unsafe { CFGetTypeID(crudo) != CFDictionaryGetTypeID() } {
            return None;
        }
        let dicc: &CFDictionary<CFString, CFType> =
            unsafe { (*(crudo as *const CFDictionary)).cast_unchecked() };
        let campo = |k: &'static str| {
            dicc.get(&CFString::from_static_str(k))
                .and_then(|v| texto((&*v as *const CFType).cast()))
        };
        Some(Global {
            interfaz: campo("PrimaryInterface").filter(|n| !n.is_empty()),
            router: campo("Router").as_deref().and_then(super::router_de),
        })
    }

    pub fn clases() -> Option<HashMap<String, Clase>> {
        let todas: CFRetained<CFType> = propio(unsafe { SCNetworkInterfaceCopyAll() })?;
        let a: Ref = (&*todas as *const CFType).cast();
        if unsafe { CFGetTypeID(a) != CFArrayGetTypeID() } {
            return None;
        }
        let n = unsafe { CFArrayGetCount(a) }.clamp(0, 256);
        let mut out = HashMap::new();
        for i in 0..n {
            let interfaz = unsafe { CFArrayGetValueAtIndex(a, i) };
            if interfaz.is_null() {
                continue;
            }
            let Some(bsd) = texto(unsafe { SCNetworkInterfaceGetBSDName(interfaz) }) else {
                continue;
            };
            let tipo = texto(unsafe { SCNetworkInterfaceGetInterfaceType(interfaz) })
                .map_or(crate::estado_panel::TipoInterfaz::Otra, |t| tipo_de(&t));
            let nombre = texto(unsafe { SCNetworkInterfaceGetLocalizedDisplayName(interfaz) })
                .filter(|n| !n.trim().is_empty());
            out.insert(bsd, Clase { tipo, nombre });
        }
        Some(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Shape only, never values: every Mac has at least the loopback, and
        /// what it received does not go down between two readings.
        #[test]
        fn la_lista_de_interfaces_se_lee_y_no_baja() {
            let a = interfaces().expect("NET_RT_IFLIST2 responde");
            assert!(a.iter().any(|(n, ..)| n.starts_with("lo")), "{a:?}");
            let b = interfaces().unwrap();
            for (n, _, bajados, _) in &a {
                if let Some((_, _, b2, _)) = b.iter().find(|x| &x.0 == n) {
                    assert!(b2 >= bajados, "{n}");
                }
            }
        }

        #[test]
        fn el_almacen_responde_aunque_no_haya_red() {
            // A CI machine may have no route: an empty answer is fine, a
            // crash is not.
            let _ = global();
            let _ = clases();
            let _ = direcciones("lo0");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic `RTM_IFINFO2` message, laid out like `if_msghdr2`.
    fn mensaje(indice: u16, flags: i32, bajados: u64, subidos: u64) -> Vec<u8> {
        use desplazamiento as d;
        let largo = d::DATOS + 128;
        let mut m = vec![0u8; largo];
        m[0..2].copy_from_slice(&(largo as u16).to_ne_bytes());
        m[2] = 7;
        m[d::TIPO] = RTM_IFINFO2;
        m[d::FLAGS..d::FLAGS + 4].copy_from_slice(&flags.to_ne_bytes());
        m[d::INDICE..d::INDICE + 2].copy_from_slice(&indice.to_ne_bytes());
        m[d::DATOS + d::IBYTES..d::DATOS + d::IBYTES + 8].copy_from_slice(&bajados.to_ne_bytes());
        m[d::DATOS + d::OBYTES..d::DATOS + d::OBYTES + 8].copy_from_slice(&subidos.to_ne_bytes());
        m
    }

    /// An address message (`RTM_NEWMADDR2`), which the parser must skip.
    fn otro_mensaje() -> Vec<u8> {
        let mut m = vec![0u8; 20];
        m[0..2].copy_from_slice(&20u16.to_ne_bytes());
        m[3] = 0x13;
        m
    }

    #[test]
    fn el_buffer_del_kernel_da_cada_interfaz_con_contadores_de_64_bits() {
        let grande = 5u64 << 32; // past what a 32-bit counter can hold
        let mut buf = mensaje(1, 0x8049, 100, 100);
        buf.extend(otro_mensaje());
        buf.extend(mensaje(4, 0x8863, grande, 7));
        let l = parsear_iflist2(&buf);
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].indice, 4);
        assert_eq!((l[1].bajados, l[1].subidos), (grande, 7));
        assert!(!se_cuenta(l[0].flags), "loopback");
        assert!(se_cuenta(l[1].flags));
    }

    #[test]
    fn un_buffer_roto_no_se_lee_de_mas_ni_da_vueltas() {
        let mut buf = mensaje(4, 1, 1, 1);
        assert_eq!(parsear_iflist2(&buf[..50]).len(), 0, "truncated");
        buf.extend([0u8; 8]); // a zero-length message after it
        assert_eq!(parsear_iflist2(&buf).len(), 1);
        let mut corto = mensaje(4, 1, 1, 1);
        corto.truncate(40);
        corto[0..2].copy_from_slice(&40u16.to_ne_bytes());
        assert!(
            parsear_iflist2(&corto).is_empty(),
            "too short to hold counters"
        );
        assert!(parsear_iflist2(&[]).is_empty());
    }

    #[test]
    fn una_interfaz_caida_no_se_cuenta() {
        assert!(!se_cuenta(0x8862), "sin IFF_UP");
        assert!(se_cuenta(0x8863));
    }

    #[test]
    fn los_tuneles_y_los_puentes_no_entran_en_el_total() {
        for n in [
            "utun3", "ipsec0", "ppp0", "wg0", "gif0", "stf0", "bridge0", "lo0",
        ] {
            assert!(!cuenta_en_total(n), "{n}");
        }
        for n in ["en0", "en7", "awdl0", "llw0", "ap1"] {
            assert!(cuenta_en_total(n), "{n}");
        }
    }

    #[test]
    fn tasa_normal_y_contador_que_retrocede() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(
            tasa((1000, 0, t0), (3000, 500, t1)),
            Some(TasaRed {
                bajada: 1000.0,
                subida: 250.0
            })
        );
        assert_eq!(tasa((1000, 10, t0), (10, 20, t1)), None, "reset: no rate");
        assert_eq!(tasa((10, 1000, t0), (20, 10, t1)), None);
        assert_eq!(tasa((0, 0, t0), (10, 10, t0)), None, "no time passed");
    }

    fn l(n: &str, flags: i32, b: u64, s: u64) -> Contadores {
        (n.to_string(), flags, b, s)
    }

    #[test]
    fn el_total_suma_las_fisicas_y_un_reinicio_no_da_negativo() {
        let mut s = Seguimiento::default();
        let t0 = Instant::now();
        let r = s.registrar(
            vec![
                l("en0", 1, 1000, 100),
                l("utun0", 1, 500, 50),
                l("lo0", 9, 9, 9),
            ],
            t0,
        );
        assert_eq!(r.interfaces.len(), 2, "sin loopback");
        assert_eq!(r.actual, None, "first reading: no rate yet");
        assert_eq!(r.serie, vec![None]);
        let t1 = t0 + Duration::from_secs(1);
        let r = s.registrar(
            vec![
                l("en0", 1, 3000, 300),
                l("utun0", 1, 1500, 150),
                l("en5", 1, 0, 0),
            ],
            t1,
        );
        assert_eq!(
            r.actual, None,
            "en5 just appeared: the sum would be too low"
        );
        let t2 = t1 + Duration::from_secs(1);
        let r = s.registrar(
            vec![
                l("en0", 1, 5000, 500),
                l("utun0", 1, 2500, 250),
                l("en5", 1, 100, 0),
            ],
            t2,
        );
        assert_eq!(
            r.actual,
            Some(TasaRed {
                bajada: 2100.0,
                subida: 200.0
            }),
            "the tunnel is not added twice"
        );
        let t3 = t2 + Duration::from_secs(1);
        let r = s.registrar(
            vec![
                l("en0", 1, 10, 10),
                l("utun0", 1, 3500, 350),
                l("en5", 1, 200, 0),
            ],
            t3,
        );
        let en0 = r.interfaces.iter().find(|i| i.nombre == "en0").unwrap();
        assert_eq!(en0.actual, None, "en0 was reset");
        assert_eq!(r.actual, None);
        assert!(r
            .serie
            .iter()
            .flatten()
            .all(|t| t.bajada >= 0.0 && t.subida >= 0.0));
        assert_eq!(r.serie.len(), 4);
    }

    #[test]
    fn un_hueco_en_las_lecturas_queda_como_hueco_en_la_serie() {
        let mut s = Seguimiento::default();
        let t0 = Instant::now();
        s.registrar(vec![l("en0", 1, 0, 0)], t0);
        s.registrar(vec![l("en0", 1, 10, 10)], t0 + Duration::from_secs(1));
        let r = s.registrar(vec![l("en0", 1, 50, 50)], t0 + Duration::from_secs(4));
        assert_eq!(r.serie.len(), 5);
        assert_eq!(&r.serie[2..4], &[None, None], "two missed seconds");
        assert!(r.serie[4].is_some());
    }

    #[test]
    fn ipv6_global_antes_que_local_y_ipv4_sin_autoasignada() {
        let g: Ipv6Addr = "2001:db8::5".parse().unwrap();
        let ula: Ipv6Addr = "fd00::5".parse().unwrap();
        let ll: Ipv6Addr = "fe80::1".parse().unwrap();
        assert_eq!(elegir_ipv6(&[ll, ula, g]), Some(g));
        assert_eq!(elegir_ipv6(&[ll, ula]), Some(ula));
        assert_eq!(elegir_ipv6(&[ll]), Some(ll));
        assert_eq!(elegir_ipv6(&["::1".parse().unwrap()]), None);
        assert_eq!(elegir_ipv6(&[]), None);
        let auto: Ipv4Addr = "169.254.3.4".parse().unwrap();
        let buena: Ipv4Addr = "192.0.2.10".parse().unwrap();
        assert_eq!(elegir_ipv4(&[auto, buena]), Some(buena));
        assert_eq!(elegir_ipv4(&[auto]), Some(auto));
        assert_eq!(elegir_ipv4(&[]), None);
    }

    #[test]
    fn el_router_solo_si_es_ipv4_y_el_tipo_de_interfaz() {
        assert_eq!(router_de(" 192.0.2.1 "), Some(Ipv4Addr::new(192, 0, 2, 1)));
        assert_eq!(router_de("fe80::1"), None);
        assert_eq!(router_de(""), None);
        assert_eq!(tipo_de("IEEE80211"), TipoInterfaz::Wifi);
        assert_eq!(tipo_de("Ethernet"), TipoInterfaz::Ethernet);
        assert_eq!(tipo_de("Bluetooth"), TipoInterfaz::Otra);
    }

    #[test]
    fn el_fondo_ejecuta_uno_a_la_vez_y_entrega_el_resultado() {
        let f: Fondo<u32> = Fondo::default();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        assert!(f.lanzar("prueba", move || {
            let _ = rx.recv_timeout(Duration::from_secs(5));
            Some(7)
        }));
        assert!(!f.lanzar("prueba", || Some(8)), "one at a time");
        assert!(f.ocupado());
        tx.send(()).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        while f.ocupado() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(f.tomar(), Some(7));
        assert_eq!(f.tomar(), None, "taken");
        // A job that panics frees the slot too.
        let anterior = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        assert!(f.lanzar("prueba", || panic!("roto")));
        let limite = Instant::now() + Duration::from_secs(5);
        while f.ocupado() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::panic::set_hook(anterior);
        assert!(!f.ocupado());
    }

    #[cfg(unix)]
    #[test]
    fn un_proceso_que_no_acaba_se_mata_al_tope() {
        let t0 = Instant::now();
        let r = ejecutar_con_tope(
            std::process::Command::new("/bin/sleep").arg("10"),
            Duration::from_millis(200),
        );
        assert_eq!(r, None);
        assert!(t0.elapsed() < Duration::from_secs(5));
        let r = ejecutar_con_tope(
            std::process::Command::new("/bin/echo").arg("hola"),
            Duration::from_secs(5),
        );
        assert_eq!(r.as_deref(), Some(&b"hola\n"[..]));
        assert_eq!(
            ejecutar_con_tope(
                &mut std::process::Command::new("/nonexistent/programa"),
                Duration::from_secs(1)
            ),
            None
        );
    }

    fn abierta() -> Demanda {
        Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Red),
            etiqueta_actividad: false,
        }
    }

    #[test]
    fn con_la_pestana_cerrada_no_se_lee_nada_salvo_si_la_etiqueta_lo_muestra() {
        let leidas = Arc::new(Mutex::new(0u32));
        let n = Arc::clone(&leidas);
        let etiqueta = Arc::new(AtomicBool::new(false));
        let mut r = LectorRed::con_fuente(
            Arc::clone(&etiqueta),
            Box::new(move || {
                *n.lock().unwrap() += 1;
                Some(vec![("en0".into(), 1, 0, 0)])
            }),
        );
        assert_eq!(r.intervalo(&Demanda::default()), INTERVALO_INACTIVO);
        assert!(r.leer().is_none());
        assert_eq!(*leidas.lock().unwrap(), 0, "closed: not even one sysctl");
        assert_eq!(r.intervalo(&abierta()), INTERVALO_RAPIDO);
        assert!(matches!(r.leer(), Some(Muestra::Red(_))));
        etiqueta.store(true, Ordering::Relaxed);
        assert_eq!(
            r.intervalo(&Demanda::default()),
            INTERVALO_RAPIDO,
            "the label shows it"
        );
        assert!(r.leer().is_some());
        assert_eq!(*leidas.lock().unwrap(), 2);
    }

    #[test]
    fn con_el_historial_grabando_lee_cada_minuto_y_da_la_media_del_minuto() {
        let leidas = Arc::new(Mutex::new(0u64));
        let n = Arc::clone(&leidas);
        let historial = Arc::new(AtomicBool::new(false));
        let mut r = LectorRed::con_fuente(
            Arc::new(AtomicBool::new(false)),
            Box::new(move || {
                let mut k = n.lock().unwrap();
                *k += 1;
                // 6 MB down and 60 kB up per reading.
                Some(vec![("en0".into(), 1, *k * 6_000_000, *k * 60_000)])
            }),
        )
        .con_historial(Arc::clone(&historial));
        let cerrado = Demanda::default();
        assert_eq!(r.intervalo(&cerrado), INTERVALO_INACTIVO);
        assert!(r.leer().is_none(), "sin historial no se lee");
        historial.store(true, Ordering::Relaxed);
        assert_eq!(r.intervalo(&cerrado), INTERVALO_INACTIVO, "cada minuto");
        let t0 = Instant::now();
        let primera = r.seguimiento.registrar(vec![("en0".into(), 1, 0, 0)], t0);
        assert_eq!(primera.actual, None, "la primera lectura es la base");
        let lectura = (r.fuente)().unwrap();
        let t = r
            .seguimiento
            .registrar(lectura, t0 + Duration::from_secs(60));
        let tasa = t.actual.expect("media del minuto");
        assert!((tasa.bajada - 100_000.0).abs() < 1e-6);
        assert!((tasa.subida - 1_000.0).abs() < 1e-6);
        assert!(matches!(r.leer(), Some(Muestra::Red(_))));
        historial.store(false, Ordering::Relaxed);
        assert!(r.leer().is_none(), "apagado, nada");
    }

    fn sin_global() -> Option<Global> {
        None
    }
    fn con_global() -> Option<Global> {
        Some(Global {
            interfaz: Some("en0".into()),
            router: Some(Ipv4Addr::new(192, 0, 2, 1)),
        })
    }
    fn dirs(_: &str) -> (Vec<Ipv4Addr>, Vec<Ipv6Addr>) {
        (
            vec![Ipv4Addr::new(192, 0, 2, 10)],
            vec!["fe80::1".parse().unwrap()],
        )
    }
    fn clases_wifi() -> Option<HashMap<String, Clase>> {
        Some(HashMap::from([(
            "en0".to_string(),
            Clase {
                tipo: TipoInterfaz::Wifi,
                nombre: Some("Wi-Fi".into()),
            },
        )]))
    }
    fn nombres() -> Vec<String> {
        vec!["en0".into()]
    }
    fn ping_rapido(_: Ipv4Addr) -> Option<Duration> {
        Some(Duration::from_micros(3500))
    }

    fn fuentes(global: fn() -> Option<Global>) -> FuentesInfo {
        FuentesInfo {
            global,
            direcciones: dirs,
            clases: clases_wifi,
            nombres,
            latencia: ping_rapido,
        }
    }

    #[test]
    fn la_informacion_solo_con_la_pestana_abierta_y_la_latencia_llega_despues() {
        let opciones = crate::red_opciones::Opciones::default();
        let mut r = LectorRedInfo::con_fuentes(opciones, fuentes(con_global));
        assert_eq!(r.intervalo(&Demanda::default()), INTERVALO_INACTIVO);
        assert!(r.leer().is_none());
        r.intervalo(&abierta());
        let Some(Muestra::RedInfo(i)) = r.leer() else {
            panic!("esperaba RedInfo");
        };
        let p = i.principal.unwrap();
        assert_eq!(p.interfaz, "en0");
        assert_eq!(p.ipv4, Some(Ipv4Addr::new(192, 0, 2, 10)));
        assert_eq!(p.router, Some(Ipv4Addr::new(192, 0, 2, 1)));
        assert_eq!(i.clases["en0"].tipo, TipoInterfaz::Wifi);
        assert!(
            !i.ip_publica_activa && i.ip_publica.is_none(),
            "off by default"
        );
        assert_eq!(i.ssid, None, "off by default");
        // The ping ran on its own thread; the next reading has it.
        let limite = Instant::now() + Duration::from_secs(5);
        while r.ping.ocupado() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
        let Some(Muestra::RedInfo(i)) = r.leer() else {
            panic!();
        };
        assert_eq!(i.latencia_ms, Some(3.5));
    }

    #[test]
    fn sin_red_no_hay_principal_ni_latencia() {
        let mut r = LectorRedInfo::con_fuentes(
            crate::red_opciones::Opciones::default(),
            fuentes(sin_global),
        );
        r.intervalo(&abierta());
        let Some(Muestra::RedInfo(i)) = r.leer() else {
            panic!();
        };
        assert_eq!(i.principal, None);
        assert_eq!(i.latencia_ms, None);
        assert!(!r.ping.ocupado(), "no router: no ping");
    }

    #[test]
    fn el_panel_no_lleva_rutas_y_lo_no_medido_es_null() {
        let t0 = Instant::now();
        let mut s = Seguimiento::default();
        s.registrar(
            vec![l("en0", 1, 0, 0), l("utun0", 1, 0, 0), l("en9", 1, 0, 0)],
            t0,
        );
        let tot = s.registrar(
            vec![l("en0", 1, 10, 10), l("utun0", 1, 5, 5), l("en9", 1, 0, 0)],
            t0 + Duration::from_secs(1),
        );
        let info = InfoRed {
            principal: Some(Principal {
                interfaz: "en0".into(),
                ipv4: Some(Ipv4Addr::new(192, 0, 2, 10)),
                ipv6: None,
                router: None,
            }),
            clases: clases_wifi().unwrap(),
            ..InfoRed::default()
        };
        let apps = vec![(
            AppDe {
                nombre: "Navegador".into(),
                bundle: Some("/Applications/Navegador.app".into()),
            },
            TasaRed {
                bajada: 10.0,
                subida: 1.0,
            },
        )];
        let icono = |r: &Path| crate::iconos::id_de(r);
        let p = red_panel(Some(&tot), Some(&info), Some(&apps), &icono).unwrap();
        let ids: Vec<&str> = p.interfaces.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["en0"],
            "no tunnel, nothing that never moved a byte"
        );
        assert!(p.interfaces[0].principal);
        assert_eq!(p.interfaces[0].nombre, "Wi-Fi");
        let c = p.conexion.as_ref().unwrap();
        assert_eq!(
            (c.tipo, c.ipv6.as_deref(), c.router.as_deref()),
            (TipoInterfaz::Wifi, None, None)
        );
        assert_eq!(p.latencia_ms, None);
        assert_eq!(p.ip_publica, None);
        assert_eq!(p.monitor, Some(id_panel("externo:monitor:red")));
        let json = serde_json::to_value(&p).unwrap();
        assert!(json["latencia_ms"].is_null() && json["ssid"].is_null());
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
        assert!(red_panel(None, None, None, &icono).is_none());
        assert_eq!(
            red_panel(Some(&tot), None, None, &icono).unwrap().apps,
            None
        );
    }
}
