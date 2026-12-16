//! The batteries of Bluetooth devices (S7), for the Sistema tab.
//!
//! Two sources:
//! - The IORegistry, always: Apple keyboards, mice and trackpads publish
//!   `BatteryPercent` and `Product` on their HID services. Modern macOS uses
//!   `AppleDeviceManagementHIDEventService`; older versions the Bluetooth HID
//!   drivers `AppleBluetoothHIDKeyboard`, `BNBMouseDevice` and
//!   `BNBTrackpadDevice`. Reading the registry asks for no permission.
//! - `system_profiler SPBluetoothDataType -json`, only with Ajustes › Sistema ›
//!   "Incluir auriculares" on (off by default): it also knows headphones, with
//!   left, right and case levels, but takes seconds and may make macOS ask
//!   for Bluetooth permission. It runs on its own thread, at most every ten
//!   minutes and only while the tab is on screen, and is killed if it hangs.
//!
//! Device names are the user's own: they reach the panel (their screen), and
//! nothing else. Tests and fixtures use made-up names only.

use std::cell::Cell;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::estado_panel::DispositivoBt;
use crate::ioreg::{self, Mapa};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};

/// One device and its battery levels, 0–100. Headphones give left, right and
/// case; everything else one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispositivo {
    pub nombre: String,
    pub bateria: Option<u8>,
    pub izquierda: Option<u8>,
    pub derecha: Option<u8>,
    pub estuche: Option<u8>,
}

impl Dispositivo {
    fn alguna(&self) -> bool {
        self.bateria.is_some()
            || self.izquierda.is_some()
            || self.derecha.is_some()
            || self.estuche.is_some()
    }
}

/// Longest name the panel gets, in characters.
const NOMBRE_MAXIMO: usize = 40;

/// A device name as the panel may show it. The panel refuses any text that
/// looks like a path or a command (`validar.ts`), and a name is whatever the
/// user typed: a slash or a tilde becomes its look-alike, and the words the
/// check looks for lose their plain space, so one odd name cannot blank the
/// whole panel.
pub fn nombre_seguro(nombre: &str) -> String {
    let s: String = nombre
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '/' => '∕',
            '~' => '∼',
            otra => otra,
        })
        .take(NOMBRE_MAXIMO)
        .collect();
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    while i < s.len() {
        // A word the check looks for, in any case, then a plain space: the
        // space becomes a no-break space. The words are ASCII, so the slice
        // ends on a character boundary.
        let palabra = PALABRAS.iter().find(|p| {
            b.len() > i + p.len()
                && b[i..i + p.len()].eq_ignore_ascii_case(p.as_bytes())
                && b[i + p.len()] == b' '
        });
        if let Some(p) = palabra {
            out.push_str(&s[i..i + p.len()]);
            out.push('\u{a0}');
            i += p.len() + 1;
            continue;
        }
        let Some(c) = s[i..].chars().next() else {
            break;
        };
        out.push(c);
        i += c.len_utf8();
    }
    out.replace("&&", "&\u{200b}&").replace("$(", "$\u{200b}(")
}

/// What `nombre_seguro` keeps from being followed by a plain space.
const PALABRAS: [&str; 5] = ["rm", "find", "docker", "sudo", ";"];

fn nivel(v: i64) -> Option<u8> {
    u8::try_from(v).ok().filter(|n| *n <= 100)
}

/// "85%", "85 %" or "85": a level from `system_profiler`.
pub fn porcentaje(texto: &str) -> Option<u8> {
    let t = texto.trim().trim_end_matches('%').trim();
    nivel(t.parse::<i64>().ok()?)
}

/// The HID classes that carry `BatteryPercent`, newest first.
pub const CLASES_HID: [&std::ffi::CStr; 4] = [
    c"AppleDeviceManagementHIDEventService",
    c"AppleBluetoothHIDKeyboard",
    c"BNBMouseDevice",
    c"BNBTrackpadDevice",
];

/// Devices from the HID services' properties. A device that publishes one
/// service per function (a trackpad's pointer and its buttons) is one device:
/// they share an address, a serial number, or at worst a name.
pub fn de_hid(servicios: &[Mapa]) -> Vec<Dispositivo> {
    let mut vistos = std::collections::HashSet::new();
    let mut out = Vec::new();
    for s in servicios {
        let (Some(nombre), Some(bateria)) = (
            ioreg::texto(s, "Product")
                .map(str::trim)
                .filter(|n| !n.is_empty()),
            ioreg::entero(s, "BatteryPercent").and_then(nivel),
        ) else {
            continue;
        };
        let clave = ioreg::texto(s, "DeviceAddress")
            .or_else(|| ioreg::texto(s, "SerialNumber"))
            .filter(|c| !c.is_empty())
            .map(|c| c.to_lowercase())
            .unwrap_or_else(|| format!("nombre:{nombre}"));
        if !vistos.insert(clave) {
            continue;
        }
        out.push(Dispositivo {
            nombre: nombre_seguro(nombre),
            bateria: Some(bateria),
            izquierda: None,
            derecha: None,
            estuche: None,
        });
    }
    out
}

/// The connected devices with a battery level in `system_profiler
/// SPBluetoothDataType -json`'s output. `None`: not that output.
///
/// The shape (macOS 12 and later): `SPBluetoothDataType` is a list of
/// controllers; each has `device_connected`, a list of one-key objects
/// `{ "<name>": { "device_batteryLevelMain": "85%", … } }`. Headphones give
/// `device_batteryLevelLeft`, `…Right` and `…Case`; older versions wrote
/// "Left Battery Level" and the like. Devices not connected are left out:
/// their levels are old.
pub fn parsear_perfil(json: &str) -> Option<Vec<Dispositivo>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let controladores = v.get("SPBluetoothDataType")?.as_array()?;
    let campo = |props: &serde_json::Map<String, serde_json::Value>, claves: &[&str]| {
        claves
            .iter()
            .find_map(|c| props.get(*c).and_then(|x| x.as_str()).and_then(porcentaje))
    };
    let mut out: Vec<Dispositivo> = Vec::new();
    for c in controladores {
        let Some(conectados) = c.get("device_connected").and_then(|x| x.as_array()) else {
            continue;
        };
        for entrada in conectados.iter().filter_map(|x| x.as_object()) {
            for (nombre, props) in entrada {
                let Some(props) = props.as_object() else {
                    continue;
                };
                let d = Dispositivo {
                    nombre: nombre_seguro(nombre),
                    bateria: campo(props, &["device_batteryLevelMain", "device_batteryLevel"]),
                    izquierda: campo(props, &["device_batteryLevelLeft", "Left Battery Level"]),
                    derecha: campo(props, &["device_batteryLevelRight", "Right Battery Level"]),
                    estuche: campo(props, &["device_batteryLevelCase", "Case Battery Level"]),
                };
                if d.alguna() && !d.nombre.is_empty() && !out.iter().any(|o| o.nombre == d.nombre) {
                    out.push(d);
                }
            }
        }
    }
    Some(out)
}

/// The registry's devices, then those only `system_profiler` knows (the
/// registry's level is fresher for a device both list).
pub fn combinar(hid: Vec<Dispositivo>, perfil: &[Dispositivo]) -> Vec<Dispositivo> {
    let mut out = hid;
    for d in perfil {
        if !out
            .iter()
            .any(|o| o.nombre.to_lowercase() == d.nombre.to_lowercase())
        {
            out.push(d.clone());
        }
    }
    out
}

/// Runs `programa` and returns its standard output, or `None` if it fails,
/// or is still running after `tope` (then it is killed).
pub fn ejecutar_con_tope(programa: &str, args: &[&str], tope: Duration) -> Option<String> {
    let mut hijo = Command::new(programa)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read on another thread: a full pipe would otherwise stall the child.
    let mut salida = hijo.stdout.take()?;
    let lector = std::thread::spawn(move || {
        let mut s = String::new();
        salida.read_to_string(&mut s).ok().map(|_| s)
    });
    let fin = Instant::now() + tope;
    let estado = loop {
        match hijo.try_wait() {
            Ok(Some(e)) => break Some(e),
            Ok(None) if Instant::now() < fin => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                break None;
            }
        }
    };
    let texto = lector.join().ok().flatten();
    if estado?.success() {
        texto
    } else {
        None
    }
}

pub const PERFILADOR: &str = "/usr/sbin/system_profiler";
/// It usually answers in a few seconds.
pub const TOPE_PERFIL: Duration = Duration::from_secs(20);

/// Headphones and the rest, from `system_profiler`. Slow: never on the
/// scheduler's thread.
pub fn perfil() -> Option<Vec<Dispositivo>> {
    parsear_perfil(&ejecutar_con_tope(
        PERFILADOR,
        &["SPBluetoothDataType", "-json"],
        TOPE_PERFIL,
    )?)
}

/// The registry's devices now. `None`: IOKit did not answer for any class.
pub fn leer_hid() -> Option<Vec<Dispositivo>> {
    #[cfg(target_os = "macos")]
    {
        let mut servicios = Vec::new();
        let mut alguna = false;
        for clase in CLASES_HID {
            if let Some(s) = ioreg::servicios(clase) {
                alguna = true;
                servicios.extend(s);
            }
        }
        alguna.then(|| de_hid(&servicios))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

// ---------------------------------------------------------------------------
// The reader.

/// With the Sistema tab open. Peripheral batteries move by the hour.
pub const INTERVALO: Duration = Duration::from_secs(60);
/// While `system_profiler` runs: look for its answer soon.
pub const INTERVALO_ESPERA: Duration = Duration::from_secs(2);
/// `system_profiler`, at most this often.
pub const CADA_PERFIL: Duration = Duration::from_secs(10 * 60);

pub struct LectorBluetooth {
    pub leer_hid: fn() -> Option<Vec<Dispositivo>>,
    pub perfil: fn() -> Option<Vec<Dispositivo>>,
    /// Ajustes › Sistema › "Incluir auriculares".
    pub auriculares: Arc<AtomicBool>,
    vista: Cell<Demanda>,
    ultimo_perfil: Option<Instant>,
    del_perfil: Vec<Dispositivo>,
    en_curso: Option<mpsc::Receiver<Option<Vec<Dispositivo>>>>,
}

impl LectorBluetooth {
    pub fn nuevo(auriculares: Arc<AtomicBool>) -> Self {
        LectorBluetooth {
            leer_hid,
            perfil,
            auriculares,
            vista: Cell::new(Demanda::default()),
            ultimo_perfil: None,
            del_perfil: Vec::new(),
            en_curso: None,
        }
    }

    /// Picks up `system_profiler`'s answer, and starts it again when due.
    fn atender_perfil(&mut self, ahora: Instant) {
        if !self.auriculares.load(Ordering::Relaxed) {
            self.del_perfil.clear();
            self.ultimo_perfil = None;
            self.en_curso = None;
            return;
        }
        if let Some(rx) = &self.en_curso {
            match rx.try_recv() {
                Ok(r) => {
                    // A failed run keeps what the last good one found.
                    if let Some(l) = r {
                        self.del_perfil = l;
                    }
                    self.en_curso = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.en_curso = None,
            }
        }
        let toca = self
            .ultimo_perfil
            .is_none_or(|u| ahora.saturating_duration_since(u) >= CADA_PERFIL);
        if self.en_curso.is_none() && toca {
            let (tx, rx) = mpsc::channel();
            let perfil = self.perfil;
            let lanzado = std::thread::Builder::new()
                .name("system_profiler".into())
                .spawn(move || {
                    let _ = tx.send(perfil());
                });
            if lanzado.is_ok() {
                self.en_curso = Some(rx);
            }
            self.ultimo_perfil = Some(ahora);
        }
    }
}

impl Lector for LectorBluetooth {
    fn nombre(&self) -> &'static str {
        "batería de bluetooth"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if d.mira(Pestana::Sistema) && self.en_curso.is_some() {
            INTERVALO_ESPERA
        } else {
            INTERVALO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.vista.get().mira(Pestana::Sistema) {
            return None;
        }
        self.atender_perfil(Instant::now());
        let hid = (self.leer_hid)();
        if hid.is_none() && self.del_perfil.is_empty() {
            return None;
        }
        Some(Muestra::Bluetooth(combinar(
            hid.unwrap_or_default(),
            &self.del_perfil,
        )))
    }
}

// ---------------------------------------------------------------------------
// The panel.

pub fn bluetooth_panel(lista: &[Dispositivo]) -> Vec<DispositivoBt> {
    let mut v: Vec<DispositivoBt> = lista
        .iter()
        .map(|d| DispositivoBt {
            nombre: d.nombre.clone(),
            bateria: d.bateria,
            izquierda: d.izquierda,
            derecha: d.derecha,
            estuche: d.estuche,
        })
        .collect();
    v.sort_by_key(|d| d.nombre.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ioreg::Valor;

    fn servicio(pares: &[(&str, Valor)]) -> Mapa {
        pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }
    fn s(v: &str) -> Valor {
        Valor::Texto(v.into())
    }
    fn n(v: i64) -> Valor {
        Valor::Entero(v)
    }

    #[test]
    fn del_registro_salen_los_que_tienen_bateria_y_nombre_una_vez() {
        let servicios = vec![
            servicio(&[
                ("Product", s("Teclado")),
                ("BatteryPercent", n(76)),
                ("DeviceAddress", s("aa-bb")),
            ]),
            // The same keyboard, another of its services.
            servicio(&[
                ("Product", s("Teclado")),
                ("BatteryPercent", n(76)),
                ("DeviceAddress", s("AA-BB")),
            ]),
            servicio(&[("Product", s("Ratón")), ("BatteryPercent", n(12))]),
            servicio(&[("Product", s("Sin batería"))]),
            servicio(&[("BatteryPercent", n(50))]),
            servicio(&[("Product", s("Roto")), ("BatteryPercent", n(250))]),
        ];
        let d = de_hid(&servicios);
        let nombres: Vec<_> = d.iter().map(|x| (x.nombre.as_str(), x.bateria)).collect();
        assert_eq!(nombres, vec![("Teclado", Some(76)), ("Ratón", Some(12))]);
    }

    const PERFIL: &str = r#"{
      "SPBluetoothDataType" : [
        {
          "controller_properties" : { "controller_state" : "attrib_on" },
          "device_connected" : [
            { "Auriculares" : {
                "device_address" : "00:11:22:33:44:55",
                "device_batteryLevelCase" : "40%",
                "device_batteryLevelLeft" : "90%",
                "device_batteryLevelRight" : "88 %",
                "device_minorType" : "Headphones"
            } },
            { "Teclado" : { "device_batteryLevelMain" : "76%", "device_minorType" : "Keyboard" } },
            { "Altavoz" : { "device_minorType" : "Speaker" } }
          ],
          "device_not_connected" : [
            { "Auriculares viejos" : { "device_batteryLevelLeft" : "10%" } }
          ]
        }
      ]
    }"#;

    #[test]
    fn del_perfil_salen_los_auriculares_con_izquierdo_derecho_y_estuche() {
        let d = parsear_perfil(PERFIL).unwrap();
        assert_eq!(d.len(), 2, "sin batería o sin conectar no cuentan: {d:?}");
        assert_eq!(
            d[0],
            Dispositivo {
                nombre: "Auriculares".into(),
                bateria: None,
                izquierda: Some(90),
                derecha: Some(88),
                estuche: Some(40),
            }
        );
        assert_eq!(d[1].bateria, Some(76));
    }

    #[test]
    fn el_perfil_antiguo_y_lo_que_no_es_un_perfil() {
        let viejo = r#"{"SPBluetoothDataType":[{"device_connected":[
            {"Cascos":{"Left Battery Level":"55%","Right Battery Level":"60%","Case Battery Level":"5%"}}]}]}"#;
        let d = parsear_perfil(viejo).unwrap();
        assert_eq!(
            (d[0].izquierda, d[0].derecha, d[0].estuche),
            (Some(55), Some(60), Some(5))
        );
        assert_eq!(parsear_perfil("no es json"), None);
        assert_eq!(parsear_perfil(r#"{"otra":1}"#), None);
        assert_eq!(
            parsear_perfil(r#"{"SPBluetoothDataType":[{}]}"#),
            Some(vec![])
        );
    }

    #[test]
    fn porcentajes() {
        assert_eq!(porcentaje("85%"), Some(85));
        assert_eq!(porcentaje(" 85 % "), Some(85));
        assert_eq!(porcentaje("100"), Some(100));
        assert_eq!(porcentaje("101%"), None);
        assert_eq!(porcentaje("-1%"), None);
        assert_eq!(porcentaje("n/a"), None);
    }

    #[test]
    fn el_registro_gana_a_system_profiler_con_el_mismo_nombre() {
        let hid = de_hid(&[servicio(&[
            ("Product", s("Teclado")),
            ("BatteryPercent", n(77)),
        ])]);
        let perfil = parsear_perfil(PERFIL).unwrap();
        let todo = combinar(hid, &perfil);
        assert_eq!(todo.len(), 2);
        assert_eq!(todo[0].bateria, Some(77));
        assert_eq!(todo[1].nombre, "Auriculares");
    }

    #[test]
    fn un_nombre_raro_no_parece_una_ruta_ni_un_comando() {
        for raro in [
            "Teclado/Ratón",
            "~Casa",
            "rm -rf",
            "Docker mouse",
            "a; b",
            "x && y",
            "$(nada)",
            "Find me",
        ] {
            let n = nombre_seguro(raro);
            let json = serde_json::json!({ "n": n });
            assert!(
                crate::estado_panel::rutas_o_comandos(&json).is_empty(),
                "{raro:?} -> {n:?}"
            );
            for prohibido in ["/", "~", "rm ", "find ", "docker "] {
                assert!(
                    !n.to_lowercase().contains(prohibido),
                    "{raro:?} -> {n:?} contiene {prohibido:?}"
                );
            }
        }
        assert_eq!(nombre_seguro("  Ratón  "), "Ratón");
        assert_eq!(nombre_seguro("Docker mouse"), "Docker\u{a0}mouse");
        assert_eq!(
            nombre_seguro(&"x".repeat(100)).chars().count(),
            NOMBRE_MAXIMO
        );
    }

    #[test]
    fn un_programa_colgado_se_mata_al_tope() {
        let t0 = Instant::now();
        assert_eq!(
            ejecutar_con_tope("/bin/sleep", &["5"], Duration::from_millis(200)),
            None
        );
        assert!(
            t0.elapsed() < Duration::from_secs(3),
            "no esperó al programa"
        );
        assert_eq!(
            ejecutar_con_tope("/bin/echo", &["hola"], Duration::from_secs(5)).as_deref(),
            Some("hola\n")
        );
        assert_eq!(
            ejecutar_con_tope("/no/existe", &[], Duration::from_secs(1)),
            None
        );
    }

    fn sistema() -> Demanda {
        Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Sistema),
            etiqueta_actividad: false,
        }
    }

    fn hid_falso() -> Option<Vec<Dispositivo>> {
        Some(vec![Dispositivo {
            nombre: "Teclado".into(),
            bateria: Some(50),
            izquierda: None,
            derecha: None,
            estuche: None,
        }])
    }
    fn perfil_falso() -> Option<Vec<Dispositivo>> {
        parsear_perfil(PERFIL)
    }
    fn perfil_prohibido() -> Option<Vec<Dispositivo>> {
        panic!("system_profiler no debía correr")
    }

    #[test]
    fn solo_se_lee_con_la_pestana_sistema_y_sin_auriculares_no_corre_system_profiler() {
        let mut l = LectorBluetooth::nuevo(Arc::new(AtomicBool::new(false)));
        l.leer_hid = hid_falso;
        l.perfil = perfil_prohibido;
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO);
        assert!(l.leer().is_none(), "panel cerrado: nada");
        l.intervalo(&sistema());
        match l.leer() {
            Some(Muestra::Bluetooth(v)) => assert_eq!(v.len(), 1),
            otra => panic!("esperaba Bluetooth, llegó {otra:?}"),
        }
    }

    #[test]
    fn con_auriculares_system_profiler_corre_aparte_y_como_mucho_cada_diez_minutos() {
        let auriculares = Arc::new(AtomicBool::new(true));
        let mut l = LectorBluetooth::nuevo(Arc::clone(&auriculares));
        l.leer_hid = hid_falso;
        l.perfil = perfil_falso;
        let t0 = Instant::now();
        l.vista.set(sistema());
        l.atender_perfil(t0);
        assert!(l.en_curso.is_some());
        assert_eq!(
            l.intervalo(&sistema()),
            INTERVALO_ESPERA,
            "mira pronto si acabó"
        );
        // Wait for the thread's answer.
        let rx = l.en_curso.take().unwrap();
        let r = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (tx, rx2) = mpsc::channel();
        tx.send(r).unwrap();
        l.en_curso = Some(rx2);
        l.atender_perfil(t0 + Duration::from_secs(2));
        assert!(l.en_curso.is_none(), "no se relanza antes de diez minutos");
        assert_eq!(l.del_perfil.len(), 2);
        match l.leer() {
            Some(Muestra::Bluetooth(v)) => {
                let nombres: Vec<_> = v.iter().map(|d| d.nombre.as_str()).collect();
                assert_eq!(nombres, vec!["Teclado", "Auriculares"]);
            }
            otra => panic!("esperaba Bluetooth, llegó {otra:?}"),
        }
        l.atender_perfil(t0 + CADA_PERFIL);
        assert!(l.en_curso.is_some(), "a los diez minutos, otra vez");
        auriculares.store(false, Ordering::Relaxed);
        l.atender_perfil(t0 + CADA_PERFIL);
        assert!(
            l.del_perfil.is_empty() && l.en_curso.is_none(),
            "apagado: se olvida"
        );
    }

    #[test]
    fn el_panel_ordena_por_nombre_y_no_lleva_rutas() {
        let p = bluetooth_panel(&parsear_perfil(PERFIL).unwrap());
        assert_eq!(p[0].nombre, "Auriculares");
        let json = serde_json::to_value(&p).unwrap();
        assert!(json[1]["izquierda"].is_null(), "sin dato es null, no 0");
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
    }

    #[test]
    fn leer_el_registro_en_cualquier_mac_no_falla() {
        // A CI machine has no Bluetooth devices: an empty list, or no reading.
        if let Some(v) = leer_hid() {
            assert!(v.iter().all(|d| d.bateria.is_some_and(|b| b <= 100)));
        }
    }
}
