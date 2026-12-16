//! The two network figures that are off unless the user turns them on (S3,
//! E8.c), in Ajustes › Red:
//!
//! - **The public IP.** One HTTPS request to a single fixed service
//!   (`SERVICIO_IP`), at most once every 30 minutes, only while the Red tab is
//!   open. Off: nothing is ever contacted.
//! - **The Wi-Fi network's name.** Since macOS 14 CoreWLAN only gives the SSID
//!   to apps with Location permission, so turning it on asks for it
//!   (CoreLocation). Without the permission the panel says so; it never shows a
//!   made-up name.
//!
//! The public IP goes through `/usr/bin/curl` rather than `reqwest`, which is
//! in the dependency tree only for the updater: curl adds no dependency, uses
//! the system's certificates, runs in its own process with its own deadline
//! (`--max-time 5`), and is killed if it outlives ours.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::estado_panel::SsidPanel;
use crate::red::Fondo;

/// The only service the public IP is asked of. Answers the address as plain
/// text, nothing else.
pub const SERVICIO_IP: &str = "https://api.ipify.org";
/// At most one request this often, whether it worked or not.
pub const CADA_IP_PUBLICA: Duration = Duration::from_secs(30 * 60);

/// Menu ids of Ajustes › Red.
pub const ID_IP_PUBLICA: &str = "red:ip_publica";
pub const ID_SSID: &str = "red:ssid";

/// The two switches, shared by the menu (which writes them) and the reader.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    pub ip_publica: Arc<AtomicBool>,
    pub ssid: Arc<AtomicBool>,
}

impl Opciones {
    pub fn con(ip_publica: bool, ssid: bool) -> Self {
        Opciones {
            ip_publica: Arc::new(AtomicBool::new(ip_publica)),
            ssid: Arc::new(AtomicBool::new(ssid)),
        }
    }
}

/// The service's answer, if it is an address and nothing else.
pub fn ip_de_respuesta(texto: &str) -> Option<IpAddr> {
    let t = texto.trim();
    if t.is_empty() || t.len() > 45 {
        return None;
    }
    t.parse().ok()
}

/// An SSID is whatever the access point's owner typed. The panel refuses text
/// that looks like a path or a command (`validar.ts`, and
/// `estado_panel::rutas_o_comandos` in the tests), so the few characters
/// those checks look for are swapped for look-alikes: the name reads the
/// same, and a network called "Farm Wi-Fi" does not blank the panel.
pub fn ssid_para_panel(ssid: &str) -> String {
    ssid.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '/' => '∕',
            '~' => '∼',
            '$' => '＄',
            '&' => '＆',
            ' ' => '\u{a0}',
            otro => otro,
        })
        .collect()
}

/// CoreLocation's authorization, as far as the SSID cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permiso {
    Concedido,
    /// Not asked yet, denied, or restricted by a profile.
    No,
}

/// `CLAuthorizationStatus` values: 3 is "always" (on macOS also the old
/// "authorized"), 4 "when in use".
pub fn permiso_de(estado: i32) -> Permiso {
    match estado {
        3 | 4 => Permiso::Concedido,
        _ => Permiso::No,
    }
}

/// What the opt-in part adds to a reading.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lectura {
    pub ip_publica: Option<String>,
    pub ip_publica_activa: bool,
    pub ssid: Option<SsidPanel>,
}

/// What the system calls are, so a test can stand in for them.
pub struct Fuentes {
    pub ip_publica: fn() -> Option<IpAddr>,
    pub permiso: fn() -> Permiso,
    pub ssid: fn() -> Option<String>,
}

impl Default for Fuentes {
    fn default() -> Self {
        Fuentes {
            ip_publica: consultar_ip_publica,
            permiso: macos::permiso,
            ssid: macos::ssid,
        }
    }
}

/// The public IP's and the SSID's state between readings.
pub struct Externo {
    fuentes: Fuentes,
    ip: Fondo<IpAddr>,
    ultima_ip: Option<IpAddr>,
    /// When the last request started, whatever came of it.
    pedida_en: Option<Instant>,
    ssid: Fondo<Option<String>>,
    ultimo_ssid: Option<Option<String>>,
}

impl Default for Externo {
    fn default() -> Self {
        Self::con_fuentes(Fuentes::default())
    }
}

impl Externo {
    pub fn con_fuentes(fuentes: Fuentes) -> Self {
        Externo {
            fuentes,
            ip: Fondo::default(),
            ultima_ip: None,
            pedida_en: None,
            ssid: Fondo::default(),
            ultimo_ssid: None,
        }
    }

    /// Called by the info reader, only with the Red tab open. `es_wifi`:
    /// whether the primary interface is Wi-Fi (None: not known).
    pub fn leer(&mut self, o: &Opciones, es_wifi: Option<bool>, ahora: Instant) -> Lectura {
        let mut l = Lectura::default();
        if o.ip_publica.load(Ordering::Relaxed) {
            l.ip_publica_activa = true;
            if let Some(ip) = self.ip.tomar() {
                self.ultima_ip = Some(ip);
            }
            let toca = self
                .pedida_en
                .is_none_or(|p| ahora.saturating_duration_since(p) >= CADA_IP_PUBLICA);
            if toca && self.ip.lanzar("red: ip pública", self.fuentes.ip_publica) {
                self.pedida_en = Some(ahora);
            }
            l.ip_publica = self.ultima_ip.map(|ip| ip.to_string());
        }
        if o.ssid.load(Ordering::Relaxed) && es_wifi != Some(false) {
            l.ssid = Some(if (self.fuentes.permiso)() == Permiso::Concedido {
                if let Some(s) = self.ssid.tomar() {
                    self.ultimo_ssid = Some(s);
                }
                self.ssid.lanzar("red: ssid", {
                    let f = self.fuentes.ssid;
                    move || Some(f())
                });
                SsidPanel {
                    nombre: self
                        .ultimo_ssid
                        .clone()
                        .flatten()
                        .map(|s| ssid_para_panel(&s)),
                    sin_permiso: false,
                }
            } else {
                self.ultimo_ssid = None;
                SsidPanel {
                    nombre: None,
                    sin_permiso: true,
                }
            });
        } else {
            self.ultimo_ssid = None;
        }
        l
    }
}

/// One request to `SERVICIO_IP`. Blocks for up to about 7 s: only from a
/// thread of its own.
pub fn consultar_ip_publica() -> Option<IpAddr> {
    let salida = crate::red::ejecutar_con_tope(
        std::process::Command::new("/usr/bin/curl").args([
            "--max-time",
            "5",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            SERVICIO_IP,
        ]),
        Duration::from_secs(7),
    )?;
    ip_de_respuesta(&String::from_utf8_lossy(&salida))
}

/// Asks for Location permission, for the SSID. Call it on the main thread,
/// when the user turns the setting on; macOS shows its prompt only while
/// not asked yet, and only once.
pub fn pedir_permiso() {
    macos::pedir_permiso();
}

// ---------------------------------------------------------------------------
// CoreLocation and CoreWLAN, declared by hand through the Objective-C runtime:
// three messages, no new crate. A class or method that is missing gives "no
// permission" or "no name", never a crash.

#[cfg(target_os = "macos")]
mod macos {
    use super::{permiso_de, Permiso};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel};
    use objc2_foundation::NSString;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[link(name = "CoreLocation", kind = "framework")]
    extern "C" {}
    #[link(name = "CoreWLAN", kind = "framework")]
    extern "C" {}

    fn clase(nombre: &std::ffi::CStr) -> Option<&'static AnyClass> {
        AnyClass::get(nombre)
    }

    pub fn permiso() -> Permiso {
        let Some(c) = clase(c"CLLocationManager") else {
            return Permiso::No;
        };
        if !c.metaclass().responds_to(sel!(authorizationStatus)) {
            return Permiso::No;
        }
        let estado: i32 = unsafe { msg_send![c, authorizationStatus] };
        permiso_de(estado)
    }

    pub fn ssid() -> Option<String> {
        objc2::rc::autoreleasepool(|_| {
            let c = clase(c"CWWiFiClient")?;
            let cliente: Option<Retained<AnyObject>> = unsafe { msg_send![c, sharedWiFiClient] };
            let interfaz: Option<Retained<AnyObject>> = unsafe { msg_send![&*cliente?, interface] };
            let ssid: Option<Retained<NSString>> = unsafe { msg_send![&*interfaz?, ssid] };
            let s = ssid?.to_string();
            (!s.is_empty()).then_some(s)
        })
    }

    /// The manager must outlive the prompt, or macOS takes it away: the one
    /// asked for is kept for the life of the app.
    pub fn pedir_permiso() {
        static PEDIDO: AtomicBool = AtomicBool::new(false);
        if objc2::MainThreadMarker::new().is_none() || PEDIDO.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(c) = clase(c"CLLocationManager") else {
            return;
        };
        let gestor: Option<Retained<AnyObject>> = unsafe { msg_send![c, new] };
        let Some(gestor) = gestor else {
            return;
        };
        if c.responds_to(sel!(requestWhenInUseAuthorization)) {
            let _: () = unsafe { msg_send![&*gestor, requestWhenInUseAuthorization] };
        }
        let _ = Retained::into_raw(gestor);
    }
}

#[cfg(not(target_os = "macos"))]
mod macos {
    use super::Permiso;
    pub fn permiso() -> Permiso {
        Permiso::No
    }
    pub fn ssid() -> Option<String> {
        None
    }
    pub fn pedir_permiso() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_respuesta_del_servicio_solo_vale_si_es_una_direccion() {
        assert_eq!(
            ip_de_respuesta("198.51.100.7\n"),
            Some("198.51.100.7".parse().unwrap())
        );
        assert_eq!(
            ip_de_respuesta("2001:db8::1"),
            Some("2001:db8::1".parse().unwrap())
        );
        assert_eq!(ip_de_respuesta(""), None);
        assert_eq!(ip_de_respuesta("<html>error</html>"), None);
        assert_eq!(ip_de_respuesta("198.51.100.7 extra"), None);
    }

    #[test]
    fn un_ssid_cualquiera_pasa_los_filtros_del_panel_y_se_lee_igual() {
        for s in [
            "Farm Wi-Fi",
            "a/b",
            "~casa",
            "x && y",
            "$(rm -rf ~)",
            "a; b",
        ] {
            let p = ssid_para_panel(s);
            let json = serde_json::json!({ "ssid": p });
            assert!(
                crate::estado_panel::rutas_o_comandos(&json).is_empty(),
                "{s} → {p}"
            );
            for prohibido in ["/", "~", "rm ", "find ", "docker "] {
                assert!(!p.contains(prohibido), "{s} → {p}");
            }
            assert_eq!(p.chars().count(), s.chars().count());
        }
        assert_eq!(
            ssid_para_panel("Casa\u{7}"),
            "Casa",
            "control characters dropped"
        );
    }

    #[test]
    fn solo_cuenta_el_permiso_concedido() {
        assert_eq!(permiso_de(0), Permiso::No, "not asked");
        assert_eq!(permiso_de(1), Permiso::No, "restricted");
        assert_eq!(permiso_de(2), Permiso::No, "denied");
        assert_eq!(permiso_de(3), Permiso::Concedido);
        assert_eq!(permiso_de(4), Permiso::Concedido);
    }

    fn ip() -> Option<IpAddr> {
        Some("198.51.100.7".parse().unwrap())
    }
    fn nunca_ip() -> Option<IpAddr> {
        panic!("con el ajuste apagado no se consulta nada")
    }
    fn concedido() -> Permiso {
        Permiso::Concedido
    }
    fn denegado() -> Permiso {
        Permiso::No
    }
    fn casa() -> Option<String> {
        Some("Casa/2".into())
    }
    fn nunca_ssid() -> Option<String> {
        panic!("sin permiso no se pregunta el nombre")
    }

    fn esperar<T: Send + 'static>(f: &Fondo<T>) {
        let limite = Instant::now() + Duration::from_secs(5);
        while f.ocupado() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn apagado_no_contacta_nada_ni_pide_el_nombre() {
        let mut e = Externo::con_fuentes(Fuentes {
            ip_publica: nunca_ip,
            permiso: concedido,
            ssid: nunca_ssid,
        });
        let l = e.leer(&Opciones::default(), Some(true), Instant::now());
        assert_eq!(l, Lectura::default());
        assert!(!e.ip.ocupado() && !e.ssid.ocupado());
    }

    #[test]
    fn la_ip_publica_como_mucho_cada_media_hora() {
        let mut e = Externo::con_fuentes(Fuentes {
            ip_publica: ip,
            permiso: denegado,
            ssid: nunca_ssid,
        });
        let o = Opciones::con(true, false);
        let t0 = Instant::now();
        let l = e.leer(&o, Some(true), t0);
        assert!(l.ip_publica_activa);
        assert_eq!(l.ip_publica, None, "asked, not answered yet");
        esperar(&e.ip);
        let l = e.leer(&o, Some(true), t0 + Duration::from_secs(5));
        assert_eq!(l.ip_publica.as_deref(), Some("198.51.100.7"));
        assert!(!e.ip.ocupado(), "no second request within 30 min");
        e.leer(&o, Some(true), t0 + Duration::from_secs(29 * 60));
        assert!(!e.ip.ocupado());
        assert_eq!(e.pedida_en, Some(t0));
        e.leer(&o, Some(true), t0 + CADA_IP_PUBLICA);
        assert_eq!(
            e.pedida_en,
            Some(t0 + CADA_IP_PUBLICA),
            "30 min later: again"
        );
        esperar(&e.ip);
        // Turned off: no figure, even the one it had.
        o.ip_publica.store(false, Ordering::Relaxed);
        let l = e.leer(&o, Some(true), t0 + CADA_IP_PUBLICA * 2);
        assert_eq!((l.ip_publica, l.ip_publica_activa), (None, false));
    }

    #[test]
    fn sin_permiso_de_ubicacion_lo_dice_y_no_inventa_un_nombre() {
        let mut e = Externo::con_fuentes(Fuentes {
            ip_publica: nunca_ip,
            permiso: denegado,
            ssid: nunca_ssid,
        });
        let o = Opciones::con(false, true);
        let l = e.leer(&o, Some(true), Instant::now());
        assert_eq!(
            l.ssid,
            Some(SsidPanel {
                nombre: None,
                sin_permiso: true
            })
        );
        assert_eq!(
            e.leer(&o, Some(false), Instant::now()).ssid,
            None,
            "Ethernet: no Wi-Fi name"
        );
    }

    #[test]
    fn con_permiso_el_nombre_llega_en_la_lectura_siguiente() {
        let mut e = Externo::con_fuentes(Fuentes {
            ip_publica: nunca_ip,
            permiso: concedido,
            ssid: casa,
        });
        let o = Opciones::con(false, true);
        let l = e.leer(&o, None, Instant::now());
        assert_eq!(l.ssid.as_ref().unwrap().nombre, None);
        assert!(!l.ssid.as_ref().unwrap().sin_permiso);
        esperar(&e.ssid);
        let l = e.leer(&o, None, Instant::now());
        assert_eq!(l.ssid.unwrap().nombre.as_deref(), Some("Casa∕2"));
    }
}
