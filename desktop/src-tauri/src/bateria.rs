//! The battery (S4): charge, what powers the Mac, time left, and the health
//! figures, for the Sistema tab and the bar's `$bateria%`.
//!
//! Two sources, both public and without any permission prompt:
//! - IOKit power sources (`IOPSCopyPowerSourcesInfo`, `IOPSCopyPowerSourcesList`,
//!   `IOPSGetPowerSourceDescription`): charge, charging or not, on adapter or
//!   on battery, minutes to empty or to full, and macOS's own health verdict.
//! - The `AppleSmartBattery` registry entry: cycle count, design and maximum
//!   capacity, temperature and the adapter's watts.
//!
//! Every key is optional: a key macOS does not give leaves that figure `None`,
//! never 0. A Mac without a battery (a desktop) reads as "no battery", and the
//! panel then shows no battery section at all.
//!
//! "Capacidad máxima" is `NominalChargeCapacity`: the figure System Settings ›
//! Battery › Battery Health shows as "Maximum Capacity" is that one over
//! `DesignCapacity` (capped at 100 %). `AppleRawMaxCapacity` is the gauge's
//! raw full-charge estimate, a few percent lower and jumpier, which tools such
//! as coconutBattery show instead; it is the fallback, and so is `MaxCapacity`
//! on Intel Macs, where it is in mAh (on Apple silicon it is a percentage, 100,
//! and is ignored). Checked against published `ioreg` output, not on a Mac:
//! see the plan's section 10.
//!
//! Cost: one power-source snapshot and one registry entry, well under a
//! millisecond. Read every 30 s while the Sistema tab is on screen or the
//! bar's label shows `$bateria%`; every minute with the panel closed while a
//! low-battery rule is on or the history is recording (like the CPU's
//! history, `cpu::INTERVALO_LENTO`); otherwise not at all. Once a read finds
//! no battery, neither the rules nor the history read it again.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::reglas::BateriaEntrada;

use serde::Serialize;

use crate::estado_panel::BateriaPanel;
use crate::ioreg::{self, Mapa};
use crate::muestreo::{Demanda, Lector, Muestra, Pestana};

/// What powers the Mac right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Alimentacion {
    /// On the adapter, charging.
    Cargando,
    /// On the adapter, not charging: full, or holding the charge (optimized
    /// charging, a charge limit).
    Adaptador,
    /// On battery.
    Bateria,
}

/// macOS's verdict on the battery, when it gives one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Condicion {
    Normal,
    /// "Service Recommended" and its older names.
    Revisar,
    /// "Permanent Battery Failure".
    Fallo,
}

/// One reading of the internal battery.
#[derive(Debug, Clone, PartialEq)]
pub struct Bateria {
    /// Charge, 0–100.
    pub porcentaje: Option<f64>,
    pub alimentacion: Option<Alimentacion>,
    /// Minutes to empty (on battery) or to full (charging). `None` while
    /// macOS is still estimating, and on the adapter when not charging.
    pub minutos: Option<u32>,
    pub ciclos: Option<u32>,
    /// mAh.
    pub capacidad_diseno: Option<u32>,
    /// mAh: what a full charge holds now (see the module's note).
    pub capacidad_maxima: Option<u32>,
    pub temperatura_c: Option<f64>,
    /// The adapter's rating, only while one is connected.
    pub adaptador_w: Option<u32>,
    pub condicion: Option<Condicion>,
}

impl Bateria {
    /// Maximum capacity over design capacity, in percent, capped at 100 as
    /// System Settings shows it (a new battery can hold a little more than
    /// its design).
    pub fn salud(&self) -> Option<f64> {
        let (max, diseno) = (self.capacidad_maxima?, self.capacidad_diseno?);
        if diseno == 0 {
            return None;
        }
        Some((max as f64 / diseno as f64 * 100.0).min(100.0))
    }
}

// ---------------------------------------------------------------------------
// Parsing: pure, on the dictionaries IOKit gives, as `ioreg::Mapa`.

/// `kIOPSInternalBatteryType`. UPSes and other sources are not this Mac's
/// battery.
const TIPO_INTERNA: &str = "InternalBattery";

/// More than this many minutes is not an estimate but a placeholder (macOS
/// has used 65535 for "unknown").
const MINUTOS_MAXIMOS: i64 = 48 * 60;

fn positivo(v: Option<i64>) -> Option<u32> {
    v.filter(|n| *n > 0).and_then(|n| u32::try_from(n).ok())
}

/// The internal battery's description among the power sources. `None`: this
/// Mac has none (a desktop, or a UPS only).
pub fn interna(fuentes: &[Mapa]) -> Option<&Mapa> {
    fuentes.iter().find(|f| {
        ioreg::texto(f, "Type") == Some(TIPO_INTERNA)
            && ioreg::booleano(f, "Is Present") != Some(false)
    })
}

fn condicion(ps: &Mapa) -> Option<Condicion> {
    if let Some(c) = ioreg::texto(ps, "BatteryHealthCondition").filter(|c| !c.is_empty()) {
        return Some(if c == "Permanent Battery Failure" {
            Condicion::Fallo
        } else {
            Condicion::Revisar
        });
    }
    match ioreg::texto(ps, "BatteryHealth")? {
        "Good" => Some(Condicion::Normal),
        "Fair" | "Poor" | "Check Battery" => Some(Condicion::Revisar),
        _ => None,
    }
}

/// A key of the registry entry, or of its `BatteryData` dictionary, where
/// some models keep it.
fn del_registro(r: &Mapa, clave: &str) -> Option<i64> {
    ioreg::entero(r, clave)
        .or_else(|| ioreg::dicc(r, "BatteryData").and_then(|d| ioreg::entero(d, clave)))
}

/// The battery from the power sources (`fuentes`) and the `AppleSmartBattery`
/// entry (`registro`). `None`: no internal battery.
pub fn interpretar(fuentes: &[Mapa], registro: Option<&Mapa>) -> Option<Bateria> {
    let ps = interna(fuentes)?;
    let vacio = Mapa::new();
    let r = registro.unwrap_or(&vacio);

    let actual = ioreg::real(ps, "Current Capacity").filter(|c| *c >= 0.0);
    let maxima = ioreg::real(ps, "Max Capacity")
        .filter(|m| *m > 0.0)
        .unwrap_or(100.0);
    let porcentaje = actual.map(|c| (c / maxima * 100.0).clamp(0.0, 100.0));

    let cargando = ioreg::booleano(ps, "Is Charging").or_else(|| ioreg::booleano(r, "IsCharging"));
    let en_bateria = match ioreg::texto(ps, "Power Source State") {
        Some("Battery Power") => Some(true),
        Some("AC Power") => Some(false),
        _ => ioreg::booleano(r, "ExternalConnected").map(|c| !c),
    };
    let alimentacion = match (en_bateria, cargando) {
        (Some(true), _) => Some(Alimentacion::Bateria),
        (Some(false), Some(true)) | (None, Some(true)) => Some(Alimentacion::Cargando),
        (Some(false), _) => Some(Alimentacion::Adaptador),
        (None, _) => None,
    };
    let minutos = match alimentacion {
        Some(Alimentacion::Bateria) => ioreg::entero(ps, "Time to Empty"),
        Some(Alimentacion::Cargando) => ioreg::entero(ps, "Time to Full Charge"),
        _ => None,
    }
    .filter(|m| *m <= MINUTOS_MAXIMOS)
    .and_then(|m| positivo(Some(m)));

    let ciclos = del_registro(r, "CycleCount")
        .filter(|c| *c >= 0)
        .and_then(|c| u32::try_from(c).ok());
    let capacidad_diseno = positivo(del_registro(r, "DesignCapacity"));
    // On Apple silicon `MaxCapacity` is a percentage (100): only a figure in
    // mAh is a capacity.
    let capacidad_maxima = positivo(del_registro(r, "NominalChargeCapacity"))
        .or_else(|| positivo(del_registro(r, "AppleRawMaxCapacity")))
        .or_else(|| positivo(ioreg::entero(r, "MaxCapacity").filter(|m| *m > 100)));
    // Hundredths of a degree Celsius. Outside 0–80 °C it is not a reading.
    let temperatura_c = ioreg::real(r, "Temperature")
        .map(|t| t / 100.0)
        .filter(|t| *t > 0.0 && *t < 80.0);
    let adaptador_w = match alimentacion {
        Some(Alimentacion::Bateria) | None => None,
        Some(_) => {
            positivo(ioreg::dicc(r, "AdapterDetails").and_then(|a| ioreg::entero(a, "Watts")))
        }
    };

    Some(Bateria {
        porcentaje,
        alimentacion,
        minutos,
        ciclos,
        capacidad_diseno,
        capacidad_maxima,
        temperatura_c,
        adaptador_w,
        condicion: condicion(ps),
    })
}

/// The battery now. `None`: IOKit did not answer (no reading). `Some(None)`:
/// it answered, and this Mac has no battery.
pub fn leer() -> Option<Option<Bateria>> {
    #[cfg(target_os = "macos")]
    {
        let fuentes = fuentes::listar()?;
        if interna(&fuentes).is_none() {
            return Some(None);
        }
        let registro = ioreg::servicio(c"AppleSmartBattery");
        Some(interpretar(&fuentes, registro.as_ref()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// IOKit's power-source API, declared by hand (it is public, in
/// `IOKit/ps/IOPowerSources.h`) so the crate needs no new features.
#[cfg(target_os = "macos")]
mod fuentes {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFType};

    use crate::ioreg::{self, Mapa, Valor};

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        /// Create rule: a blob the caller releases.
        fn IOPSCopyPowerSourcesInfo() -> *mut c_void;
        /// Create rule: an array of opaque source handles.
        fn IOPSCopyPowerSourcesList(blob: *const c_void) -> *mut c_void;
        /// Get rule: a dictionary owned by the blob.
        fn IOPSGetPowerSourceDescription(blob: *const c_void, ps: *const c_void) -> *const c_void;
    }

    /// Each power source's description. `None`: IOKit gave nothing.
    pub fn listar() -> Option<Vec<Mapa>> {
        let blob = NonNull::new(unsafe { IOPSCopyPowerSourcesInfo() })?;
        let blob: CFRetained<CFType> = unsafe { CFRetained::from_raw(blob.cast()) };
        let blob_ptr: *const c_void = (&*blob as *const CFType).cast();
        let lista = NonNull::new(unsafe { IOPSCopyPowerSourcesList(blob_ptr) })?;
        let lista: CFRetained<CFArray> = unsafe { CFRetained::from_raw(lista.cast()) };
        let lista: &CFArray<CFType> = unsafe { lista.cast_unchecked() };
        let mut out = Vec::new();
        for fuente in lista.iter() {
            let fuente_ptr: *const c_void = (&*fuente as *const CFType).cast();
            let Some(d) = NonNull::new(
                unsafe { IOPSGetPowerSourceDescription(blob_ptr, fuente_ptr) }.cast_mut(),
            ) else {
                continue;
            };
            // Get rule: retained here, so it outlives nothing it should not.
            let d: CFRetained<CFDictionary> = unsafe { CFRetained::retain(d.cast()) };
            if let Valor::Dicc(m) = ioreg::de_cf(&d) {
                out.push(m);
            }
        }
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// The reader.

/// While the Sistema tab is on screen, or the bar shows `$bateria%`.
pub const INTERVALO: Duration = Duration::from_secs(30);
/// Otherwise: a read for the rules or the history, or, when neither wants
/// one, only a look at whether the reader is wanted again.
pub const INTERVALO_LENTO: Duration = Duration::from_secs(60);

pub struct LectorBateria {
    pub leer: fn() -> Option<Option<Bateria>>,
    /// The bar's label shows `$bateria%` (`plantilla::usa_bateria`).
    pub en_barra: Arc<AtomicBool>,
    /// An active low-battery rule (`reglas::vigila_bateria`).
    pub por_reglas: Arc<AtomicBool>,
    /// The history is recording (`Historial::activo`).
    pub por_historial: Arc<AtomicBool>,
    /// The last read found no battery: the rules and the history stop
    /// asking. The tab and the label still read, as they always did.
    sin_bateria: bool,
    vista: Cell<Demanda>,
}

impl LectorBateria {
    pub fn nuevo(
        en_barra: Arc<AtomicBool>,
        por_reglas: Arc<AtomicBool>,
        por_historial: Arc<AtomicBool>,
    ) -> Self {
        LectorBateria {
            leer,
            en_barra,
            por_reglas,
            por_historial,
            sin_bateria: false,
            vista: Cell::new(Demanda::default()),
        }
    }

    /// Someone looks at the battery right now.
    fn a_la_vista(&self, d: &Demanda) -> bool {
        d.mira(Pestana::Sistema) || self.en_barra.load(Ordering::Relaxed)
    }

    /// The rules or the history want it in the background.
    fn de_fondo(&self) -> bool {
        !self.sin_bateria
            && (self.por_reglas.load(Ordering::Relaxed)
                || self.por_historial.load(Ordering::Relaxed))
    }
}

impl Lector for LectorBateria {
    fn nombre(&self) -> &'static str {
        "batería"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        self.vista.set(*d);
        if self.a_la_vista(d) {
            INTERVALO
        } else {
            INTERVALO_LENTO
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        if !self.a_la_vista(&self.vista.get()) && !self.de_fondo() {
            return None;
        }
        let leida = (self.leer)()?;
        self.sin_bateria = leida.is_none();
        Some(Muestra::Bateria(leida))
    }
}

/// A battery reading older than this is not "now" for the rules: a rule
/// turned on after hours with the panel closed must not judge a charge read
/// back then. Three background intervals.
pub const VIGENCIA_REGLAS: Duration = Duration::from_secs(180);

/// The battery as the alert rules see it. `None` with no battery, without a
/// charge or a power source, or when the reading is older than
/// `VIGENCIA_REGLAS` (`edad`: since it was read).
pub fn para_reglas(b: Option<&Bateria>, edad: Option<Duration>) -> Option<BateriaEntrada> {
    if edad? > VIGENCIA_REGLAS {
        return None;
    }
    let b = b?;
    Some(BateriaEntrada {
        pct: b.porcentaje?,
        descargando: b.alimentacion? == Alimentacion::Bateria,
    })
}

// ---------------------------------------------------------------------------
// The panel.

pub fn bateria_panel(b: &Bateria) -> BateriaPanel {
    BateriaPanel {
        porcentaje: b.porcentaje,
        alimentacion: b.alimentacion,
        minutos: b.minutos,
        ciclos: b.ciclos,
        capacidad_diseno: b.capacidad_diseno,
        capacidad_maxima: b.capacidad_maxima,
        salud: b.salud(),
        temperatura_c: b.temperatura_c,
        adaptador_w: b.adaptador_w,
        condicion: b.condicion,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ioreg::Valor;

    fn mapa(pares: &[(&str, Valor)]) -> Mapa {
        pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }
    fn n(v: i64) -> Valor {
        Valor::Entero(v)
    }
    fn s(v: &str) -> Valor {
        Valor::Texto(v.into())
    }
    fn b(v: bool) -> Valor {
        Valor::Booleano(v)
    }

    /// A power source as a MacBook on battery describes itself (synthetic).
    fn fuente_en_bateria() -> Mapa {
        mapa(&[
            ("Type", s("InternalBattery")),
            ("Name", s("InternalBattery-0")),
            ("Is Present", b(true)),
            ("Current Capacity", n(76)),
            ("Max Capacity", n(100)),
            ("Is Charging", b(false)),
            ("Power Source State", s("Battery Power")),
            ("Time to Empty", n(312)),
            ("Time to Full Charge", n(0)),
            ("BatteryHealth", s("Good")),
        ])
    }

    /// The registry entry of an Apple silicon battery (synthetic figures).
    fn registro() -> Mapa {
        mapa(&[
            ("CycleCount", n(123)),
            ("DesignCapacity", n(5000)),
            ("NominalChargeCapacity", n(4600)),
            ("AppleRawMaxCapacity", n(4450)),
            ("MaxCapacity", n(100)),
            ("Temperature", n(3050)),
            ("ExternalConnected", b(false)),
            ("AdapterDetails", Valor::Dicc(mapa(&[("Watts", n(96))]))),
        ])
    }

    #[test]
    fn en_bateria_da_la_carga_el_tiempo_hasta_vaciarse_y_la_salud() {
        let r = registro();
        let x = interpretar(&[fuente_en_bateria()], Some(&r)).unwrap();
        assert_eq!(x.porcentaje, Some(76.0));
        assert_eq!(x.alimentacion, Some(Alimentacion::Bateria));
        assert_eq!(x.minutos, Some(312));
        assert_eq!(x.ciclos, Some(123));
        assert_eq!(x.capacidad_diseno, Some(5000));
        assert_eq!(
            x.capacidad_maxima,
            Some(4600),
            "la que enseña Ajustes del Sistema: NominalChargeCapacity"
        );
        assert_eq!(x.salud(), Some(92.0));
        assert_eq!(x.temperatura_c, Some(30.5));
        assert_eq!(x.adaptador_w, None, "sin adaptador no hay vatios");
        assert_eq!(x.condicion, Some(Condicion::Normal));
    }

    #[test]
    fn cargando_da_el_tiempo_hasta_llenarse_y_los_vatios() {
        let mut f = fuente_en_bateria();
        f.insert("Power Source State".into(), s("AC Power"));
        f.insert("Is Charging".into(), b(true));
        f.insert("Time to Full Charge".into(), n(45));
        let x = interpretar(&[f], Some(&registro())).unwrap();
        assert_eq!(x.alimentacion, Some(Alimentacion::Cargando));
        assert_eq!(x.minutos, Some(45));
        assert_eq!(x.adaptador_w, Some(96));
    }

    #[test]
    fn con_adaptador_sin_cargar_no_hay_tiempo() {
        let mut f = fuente_en_bateria();
        f.insert("Power Source State".into(), s("AC Power"));
        f.insert("Current Capacity".into(), n(80));
        let x = interpretar(&[f], Some(&registro())).unwrap();
        assert_eq!(x.alimentacion, Some(Alimentacion::Adaptador));
        assert_eq!(x.minutos, None);
    }

    #[test]
    fn mientras_macos_calcula_el_tiempo_es_null() {
        for estimando in [-1, 0, 65535] {
            let mut f = fuente_en_bateria();
            f.insert("Time to Empty".into(), n(estimando));
            let x = interpretar(&[f], None).unwrap();
            assert_eq!(x.minutos, None, "Time to Empty = {estimando}");
        }
    }

    #[test]
    fn un_mac_sin_bateria_no_tiene_bateria() {
        assert_eq!(interpretar(&[], None), None);
        let sai = mapa(&[("Type", s("UPS")), ("Current Capacity", n(100))]);
        assert_eq!(interpretar(&[sai], Some(&registro())), None);
        let ausente = mapa(&[("Type", s("InternalBattery")), ("Is Present", b(false))]);
        assert_eq!(interpretar(&[ausente], None), None);
    }

    #[test]
    fn cada_clave_es_opcional_y_lo_que_falta_es_none_nunca_cero() {
        let solo_tipo = mapa(&[("Type", s("InternalBattery"))]);
        let x = interpretar(&[solo_tipo], None).unwrap();
        assert_eq!(
            x,
            Bateria {
                porcentaje: None,
                alimentacion: None,
                minutos: None,
                ciclos: None,
                capacidad_diseno: None,
                capacidad_maxima: None,
                temperatura_c: None,
                adaptador_w: None,
                condicion: None,
            }
        );
        assert_eq!(x.salud(), None);
        let p = bateria_panel(&x);
        let json = serde_json::to_value(&p).unwrap();
        for (k, v) in json.as_object().unwrap() {
            assert!(v.is_null(), "{k} sin medir debe ser null, es {v}");
        }
    }

    #[test]
    fn la_capacidad_maxima_cae_a_la_cruda_y_en_intel_a_maxcapacity_en_mah() {
        let f = fuente_en_bateria();
        let mut r = registro();
        r.remove("NominalChargeCapacity");
        assert_eq!(
            interpretar(std::slice::from_ref(&f), Some(&r))
                .unwrap()
                .capacidad_maxima,
            Some(4450)
        );
        r.remove("AppleRawMaxCapacity");
        assert_eq!(
            interpretar(std::slice::from_ref(&f), Some(&r))
                .unwrap()
                .capacidad_maxima,
            None,
            "MaxCapacity = 100 es un porcentaje, no una capacidad"
        );
        r.insert("MaxCapacity".into(), n(4100));
        assert_eq!(
            interpretar(&[f], Some(&r)).unwrap().capacidad_maxima,
            Some(4100)
        );
    }

    #[test]
    fn algunos_modelos_guardan_las_cifras_en_batterydata() {
        let r = mapa(&[(
            "BatteryData",
            Valor::Dicc(mapa(&[
                ("CycleCount", n(7)),
                ("DesignCapacity", n(4000)),
                ("NominalChargeCapacity", n(4200)),
            ])),
        )]);
        let x = interpretar(&[fuente_en_bateria()], Some(&r)).unwrap();
        assert_eq!(x.ciclos, Some(7));
        assert_eq!(x.salud(), Some(100.0), "como Ajustes: nunca más de 100 %");
    }

    #[test]
    fn la_carga_es_relativa_a_max_capacity_y_la_temperatura_absurda_no_vale() {
        let mut f = fuente_en_bateria();
        f.insert("Current Capacity".into(), n(2000));
        f.insert("Max Capacity".into(), n(4000));
        let mut r = registro();
        r.insert("Temperature".into(), n(-5));
        let x = interpretar(&[f], Some(&r)).unwrap();
        assert_eq!(x.porcentaje, Some(50.0));
        assert_eq!(x.temperatura_c, None);
    }

    #[test]
    fn la_condicion_de_macos() {
        let con = |pares: &[(&str, Valor)]| {
            let mut f = mapa(&[("Type", s("InternalBattery"))]);
            f.extend(mapa(pares));
            interpretar(&[f], None).unwrap().condicion
        };
        assert_eq!(
            con(&[("BatteryHealth", s("Good"))]),
            Some(Condicion::Normal)
        );
        assert_eq!(
            con(&[("BatteryHealth", s("Poor"))]),
            Some(Condicion::Revisar)
        );
        assert_eq!(
            con(&[
                ("BatteryHealth", s("Good")),
                ("BatteryHealthCondition", s("Service Recommended"))
            ]),
            Some(Condicion::Revisar)
        );
        assert_eq!(
            con(&[("BatteryHealthCondition", s("Permanent Battery Failure"))]),
            Some(Condicion::Fallo)
        );
        assert_eq!(con(&[("BatteryHealth", s("¿?"))]), None);
    }

    #[test]
    fn sin_el_estado_de_ps_usa_el_del_registro() {
        let f = mapa(&[("Type", s("InternalBattery")), ("Current Capacity", n(50))]);
        let mut r = registro();
        r.insert("ExternalConnected".into(), b(true));
        r.insert("IsCharging".into(), b(true));
        assert_eq!(
            interpretar(&[f], Some(&r)).unwrap().alimentacion,
            Some(Alimentacion::Cargando)
        );
    }

    fn panel_en(p: Pestana) -> Demanda {
        Demanda {
            panel_abierto: true,
            pestana: Some(p),
            etiqueta_actividad: false,
        }
    }

    #[test]
    fn solo_se_lee_con_la_pestana_sistema_o_con_la_etiqueta() {
        fn lectura() -> Option<Option<Bateria>> {
            Some(None)
        }
        let en_barra = Arc::new(AtomicBool::new(false));
        let mut l = LectorBateria {
            leer: lectura,
            en_barra: Arc::clone(&en_barra),
            por_reglas: Arc::new(AtomicBool::new(false)),
            por_historial: Arc::new(AtomicBool::new(false)),
            sin_bateria: false,
            vista: Cell::new(Demanda::default()),
        };
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_LENTO);
        assert!(l.leer().is_none(), "panel cerrado: no se lee");
        assert_eq!(l.intervalo(&panel_en(Pestana::Cpu)), INTERVALO_LENTO);
        assert!(l.leer().is_none(), "otra pestaña: no se lee");
        assert_eq!(l.intervalo(&panel_en(Pestana::Sistema)), INTERVALO);
        assert!(matches!(l.leer(), Some(Muestra::Bateria(None))));
        en_barra.store(true, Ordering::Relaxed);
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO);
        assert!(
            matches!(l.leer(), Some(Muestra::Bateria(None))),
            "la etiqueta la mantiene viva con el panel cerrado"
        );
    }

    #[test]
    fn una_regla_o_el_historial_la_leen_con_el_panel_cerrado_cada_minuto() {
        fn con_bateria() -> Option<Option<Bateria>> {
            Some(interpretar(&[fuente_en_bateria()], Some(&registro())))
        }
        let (reglas, historial) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let mut l = LectorBateria::nuevo(
            Arc::new(AtomicBool::new(false)),
            Arc::clone(&reglas),
            Arc::clone(&historial),
        );
        l.leer = con_bateria;
        let cerrado = Demanda::default();
        assert_eq!(l.intervalo(&cerrado), INTERVALO_LENTO);
        assert!(l.leer().is_none(), "ni regla ni historial: nada nuevo");
        reglas.store(true, Ordering::Relaxed);
        assert_eq!(l.intervalo(&cerrado), INTERVALO_LENTO, "cada minuto");
        assert!(matches!(l.leer(), Some(Muestra::Bateria(Some(_)))));
        reglas.store(false, Ordering::Relaxed);
        historial.store(true, Ordering::Relaxed);
        assert!(matches!(l.leer(), Some(Muestra::Bateria(Some(_)))));
        historial.store(false, Ordering::Relaxed);
        assert!(l.leer().is_none());
    }

    #[test]
    fn sin_bateria_ni_la_regla_ni_el_historial_vuelven_a_leer() {
        fn sobremesa() -> Option<Option<Bateria>> {
            Some(None)
        }
        let si = || Arc::new(AtomicBool::new(true));
        let mut l = LectorBateria::nuevo(Arc::new(AtomicBool::new(false)), si(), si());
        l.leer = sobremesa;
        l.intervalo(&Demanda::default());
        assert!(
            matches!(l.leer(), Some(Muestra::Bateria(None))),
            "una lectura para saberlo"
        );
        for _ in 0..3 {
            l.intervalo(&Demanda::default());
            assert!(l.leer().is_none(), "y ninguna más");
        }
        // The Sistema tab still reads, as before.
        l.intervalo(&panel_en(Pestana::Sistema));
        assert!(matches!(l.leer(), Some(Muestra::Bateria(None))));
    }

    #[test]
    fn para_las_reglas_cuenta_si_descarga_y_si_la_lectura_es_reciente() {
        let en_bateria = interpretar(&[fuente_en_bateria()], Some(&registro())).unwrap();
        let reciente = Some(Duration::from_secs(10));
        let e = para_reglas(Some(&en_bateria), reciente).unwrap();
        assert!(e.descargando);
        assert_eq!(Some(e.pct), en_bateria.porcentaje);
        let mut cargando = en_bateria.clone();
        cargando.alimentacion = Some(Alimentacion::Cargando);
        assert!(!para_reglas(Some(&cargando), reciente).unwrap().descargando);
        cargando.alimentacion = Some(Alimentacion::Adaptador);
        assert!(!para_reglas(Some(&cargando), reciente).unwrap().descargando);
        assert_eq!(para_reglas(None, reciente), None, "sin batería");
        assert_eq!(para_reglas(Some(&en_bateria), None), None, "nunca leída");
        assert_eq!(
            para_reglas(
                Some(&en_bateria),
                Some(VIGENCIA_REGLAS + Duration::from_secs(1))
            ),
            None,
            "vieja"
        );
        let mut sin_dato = en_bateria.clone();
        sin_dato.porcentaje = None;
        assert_eq!(para_reglas(Some(&sin_dato), reciente), None);
        let mut sin_fuente = en_bateria;
        sin_fuente.alimentacion = None;
        assert_eq!(
            para_reglas(Some(&sin_fuente), reciente),
            None,
            "sin saber si descarga, no se juzga"
        );
    }

    #[test]
    fn leer_en_cualquier_mac_no_falla() {
        // A Mac mini or a CI machine has no battery: `Some(None)` or `None`.
        if let Some(Some(b)) = leer() {
            if let Some(p) = b.porcentaje {
                assert!((0.0..=100.0).contains(&p));
            }
        }
    }

    #[test]
    fn el_panel_no_lleva_rutas() {
        let x = interpretar(&[fuente_en_bateria()], Some(&registro())).unwrap();
        let p = bateria_panel(&x);
        assert_eq!(p.salud, Some(92.0));
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["alimentacion"], "bateria");
        assert_eq!(json["condicion"], "normal");
        assert!(crate::estado_panel::rutas_o_comandos(&json).is_empty());
    }
}
