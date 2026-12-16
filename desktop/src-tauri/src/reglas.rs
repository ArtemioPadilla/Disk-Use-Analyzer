//! Alert rules for the tray app (B4): what to watch, from which threshold, and
//! how to say it. Pure: no macOS, no clock of its own, no menu.
//!
//! The rules live in `reglas.json` in the app's config directory, which the
//! web server started by the app edits (`PUT /api/bandeja/reglas`, see
//! `disk_analyzer_web.py`). The app rereads the file when its mtime changes
//! (`Recarga`), so a rule created in the browser applies without a restart.
//!
//! Rules only warn. There is no field for an action, a command, a path or a
//! cleanup rule, and `deny_unknown_fields` makes a file that carries one (an
//! `"accion"`, say) fail to load as a whole instead of being half-applied: a
//! rules file is not a way to get something deleted.
//!
//! The default rules reproduce what `avisos::Vigia` did before this module
//! existed: below 20 GB free a notification, below 5 GB a critical one, 2 GB
//! of hysteresis, silent at start unless critical. The tests at the bottom
//! are `avisos.rs`'s, ported with the same expectations, plus a randomized
//! comparison against a copy of that state machine.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::textos::{t, tf};

/// Format version this build reads and writes.
pub const VERSION: u32 = 1;
/// The file name, fixed: the web server writes exactly this name and nothing else.
pub const FICHERO: &str = "reglas.json";
/// Limits mirrored by the Python validator (`disk_analyzer_web.py`).
pub const MAX_REGLAS: usize = 50;
pub const MAX_ID: usize = 64;
pub const MAX_VOLUMEN: usize = 256;
/// A condition that must hold for more than a day is not an alert any more.
pub const MAX_DURANTE_S: u64 = 86_400;
/// The growth window: the history keeps minutes, and a day is plenty.
pub const MAX_MINUTOS: u32 = 1_440;
/// Memory pressure levels, in the order of `estado_panel::Presion`.
pub const PRESION_AVISO: u8 = 1;
pub const PRESION_CRITICA: u8 = 2;

/// What a rule watches. Each one compares one figure of `Entrada` with the
/// rule's `umbral`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Metrica {
    /// Free space in GB below `umbral`. Main disk, or `volumen`.
    LibreGbMenorQue,
    /// Used space in percent above `umbral`. Main disk, or `volumen`.
    UsadoPctMayorQue,
    /// Swap in GB above `umbral`.
    SwapGbMayorQue,
    /// Memory pressure at least `umbral` (1 warning, 2 critical).
    PresionAlMenos,
    /// The disk's SMART status asks for a check. `umbral` is not used.
    SaludDisco,
    /// Free space fell more than `umbral` GB within the last `minutos`.
    Crecimiento { minutos: u32 },
    /// At the current rate the disk fills in fewer than `umbral` days.
    LlenoEnDiasMenorQue,
    /// The battery's charge in percent below `umbral`, while it discharges.
    /// On the adapter the condition never holds, but the charge still counts
    /// for re-arming, so a rule that warned at 19 % speaks again only after
    /// charging past `umbral + histeresis`. A Mac without a battery never
    /// has this figure, so the rule never speaks there.
    BateriaPctMenorQue,
}

/// How the alert is shown. A dialog interrupts, so only a critical rule may
/// ask for one (`validar` rejects the rest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoAviso {
    Notificacion,
    Dialogo,
}

/// One alert rule. Every field is data to compare against; none names
/// something to run. `volumen` is a volume id (`volumenes::Volumen::id`)
/// used only to pick which reading to compare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regla {
    pub id: String,
    pub metrica: Metrica,
    /// `None`: the main disk. Only for the free and used space metrics.
    #[serde(default)]
    pub volumen: Option<String>,
    pub umbral: f64,
    /// How far back past the threshold the figure must go before the rule
    /// can warn again. Same unit as `umbral`.
    pub histeresis: f64,
    /// How long the condition must hold, uninterrupted, before warning.
    pub durante_s: u64,
    pub tipo: TipoAviso,
    /// Critical rules speak at start-up and may use a dialog; the others
    /// stay quiet if the condition already held when the app started.
    pub critica: bool,
    pub activa: bool,
}

/// The rules the app uses when there is no file, or the file cannot be used.
/// They are exactly the thresholds `avisos.rs` had hard-coded, and
/// `reglas-por-defecto.json` is the same list for the Python and web tests.
pub fn por_defecto() -> Vec<Regla> {
    vec![
        Regla {
            id: "libre-bajo".into(),
            metrica: Metrica::LibreGbMenorQue,
            volumen: None,
            umbral: 20.0,
            histeresis: 2.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: false,
            activa: true,
        },
        Regla {
            id: "libre-critico".into(),
            metrica: Metrica::LibreGbMenorQue,
            volumen: None,
            umbral: 5.0,
            histeresis: 2.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: true,
            activa: true,
        },
        // D9: a sudden fall, with who was writing. Re-arms once the fall over
        // the window is back under 1 GB.
        Regla {
            id: "crecimiento-brusco".into(),
            metrica: Metrica::Crecimiento { minutos: 10 },
            volumen: None,
            umbral: 5.0,
            histeresis: 4.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: false,
            activa: true,
        },
        // Low battery, at macOS's own thresholds. Off until the user turns
        // them on in /settings#avisos: macOS already warns about a low battery
        // by itself, and a rule that is off reads nothing new (see
        // `vigila_bateria`). Re-armed by charging 5 points past the threshold.
        Regla {
            id: "bateria-baja".into(),
            metrica: Metrica::BateriaPctMenorQue,
            volumen: None,
            umbral: 20.0,
            histeresis: 5.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: false,
            activa: false,
        },
        Regla {
            id: "bateria-critica".into(),
            metrica: Metrica::BateriaPctMenorQue,
            volumen: None,
            umbral: 10.0,
            histeresis: 5.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: true,
            activa: false,
        },
    ]
}

/// The file as stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FicheroReglas {
    pub version: u32,
    pub reglas: Vec<Regla>,
}

/// Why a rules text was not accepted.
#[derive(Debug, Clone, PartialEq)]
pub enum ErrorReglas {
    /// Not JSON, or not this schema (an unknown field such as `"accion"`
    /// lands here).
    Formato(String),
    /// Written by a newer app. Not read, and never overwritten by this one.
    VersionFutura(u32),
    /// The schema is right but a value is not (duplicate id, a dialog on a
    /// non-critical rule…).
    Invalida(String),
}

fn es_id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Checks the values the schema cannot. The Python validator applies the
/// same checks, so the web refuses what the app would refuse.
pub fn validar(reglas: &[Regla]) -> Result<(), String> {
    if reglas.len() > MAX_REGLAS {
        return Err(format!("Como mucho {MAX_REGLAS} reglas."));
    }
    let mut vistos = std::collections::HashSet::new();
    for r in reglas {
        if !es_id_valido(&r.id) {
            return Err(format!(
                "Id no válido: «{}». Usa letras, números, «-» o «_».",
                r.id
            ));
        }
        if !vistos.insert(r.id.as_str()) {
            return Err(format!("Id repetido: «{}».", r.id));
        }
        if !r.umbral.is_finite() || !r.histeresis.is_finite() || r.histeresis < 0.0 {
            return Err(format!("«{}»: umbral o histéresis no válidos.", r.id));
        }
        if r.durante_s > MAX_DURANTE_S {
            return Err(format!(
                "«{}»: la duración no puede pasar de {MAX_DURANTE_S} s.",
                r.id
            ));
        }
        if r.tipo == TipoAviso::Dialogo && !r.critica {
            return Err(format!(
                "«{}»: solo una regla crítica puede abrir un diálogo.",
                r.id
            ));
        }
        if let Some(v) = &r.volumen {
            let admite = matches!(
                r.metrica,
                Metrica::LibreGbMenorQue | Metrica::UsadoPctMayorQue
            );
            if !admite {
                return Err(format!("«{}»: esta métrica no va por volumen.", r.id));
            }
            if v.is_empty() || v.len() > MAX_VOLUMEN {
                return Err(format!("«{}»: volumen no válido.", r.id));
            }
        }
        let rango_ok = match r.metrica {
            Metrica::LibreGbMenorQue | Metrica::SwapGbMayorQue => r.umbral >= 0.0,
            Metrica::UsadoPctMayorQue | Metrica::BateriaPctMenorQue => {
                (0.0..=100.0).contains(&r.umbral)
            }
            Metrica::PresionAlMenos => {
                r.umbral == f64::from(PRESION_AVISO) || r.umbral == f64::from(PRESION_CRITICA)
            }
            Metrica::SaludDisco => true,
            Metrica::Crecimiento { minutos } => {
                r.umbral > 0.0 && (1..=MAX_MINUTOS).contains(&minutos)
            }
            Metrica::LlenoEnDiasMenorQue => r.umbral > 0.0,
        };
        if !rango_ok {
            return Err(format!(
                "«{}»: umbral fuera de rango para esta métrica.",
                r.id
            ));
        }
    }
    Ok(())
}

/// Parses and validates a rules file. Strict: anything off rejects the whole
/// file, never a part of it.
pub fn desde_json(texto: &str) -> Result<Vec<Regla>, ErrorReglas> {
    // The version first, from a loose read: a newer file may have a schema
    // this build does not know, and that must read as "newer", not "corrupt".
    let valor: serde_json::Value =
        serde_json::from_str(texto).map_err(|e| ErrorReglas::Formato(e.to_string()))?;
    let version = valor
        .get("version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| ErrorReglas::Formato("falta «version»".into()))?;
    if version > u64::from(VERSION) {
        return Err(ErrorReglas::VersionFutura(
            u32::try_from(version).unwrap_or(u32::MAX),
        ));
    }
    if version != u64::from(VERSION) {
        return Err(ErrorReglas::Formato(format!(
            "versión {version} desconocida"
        )));
    }
    let fichero: FicheroReglas =
        serde_json::from_value(valor).map_err(|e| ErrorReglas::Formato(e.to_string()))?;
    validar(&fichero.reglas).map_err(ErrorReglas::Invalida)?;
    Ok(fichero.reglas)
}

/// The file as JSON, as `guardar` writes it.
pub fn a_json(reglas: &[Regla]) -> String {
    let fichero = FicheroReglas {
        version: VERSION,
        reglas: reglas.to_vec(),
    };
    serde_json::to_string_pretty(&fichero).expect("rules always serialize")
}

/// What `cargar` found on disk.
#[derive(Debug, Clone, PartialEq)]
pub enum EstadoFichero {
    /// No file: the defaults, and nothing to say about it.
    Ausente,
    Valido,
    /// Unreadable or invalid: the defaults are in use, and the app says so.
    Corrupto(String),
    /// Written by a newer app: the defaults are in use until it is updated.
    VersionFutura(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cargadas {
    pub reglas: Vec<Regla>,
    pub estado: EstadoFichero,
}

impl Cargadas {
    /// The rules in use are the defaults because the file could not be used.
    pub fn por_defecto_por_error(&self) -> bool {
        matches!(
            self.estado,
            EstadoFichero::Corrupto(_) | EstadoFichero::VersionFutura(_)
        )
    }

    /// One line for the menu or a log when the file was not used.
    pub fn problema(&self) -> Option<String> {
        match &self.estado {
            EstadoFichero::Corrupto(_) => Some(
                "Las reglas de aviso no se pudieron leer: se usan las de siempre.".to_string(),
            ),
            EstadoFichero::VersionFutura(_) => Some(
                "Las reglas de aviso son de una versión más nueva de la app: se usan las de siempre."
                    .to_string(),
            ),
            _ => None,
        }
    }
}

/// Loads the rules. Never fails: a broken file must not stop the tray from
/// starting, so it falls back to the defaults and says why in `estado`.
pub fn cargar(dir: &Path) -> Cargadas {
    let texto = match std::fs::read_to_string(dir.join(FICHERO)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Cargadas {
                reglas: por_defecto(),
                estado: EstadoFichero::Ausente,
            }
        }
        Err(e) => {
            return Cargadas {
                reglas: por_defecto(),
                estado: EstadoFichero::Corrupto(e.to_string()),
            }
        }
    };
    match desde_json(&texto) {
        Ok(reglas) => Cargadas {
            reglas,
            estado: EstadoFichero::Valido,
        },
        Err(ErrorReglas::VersionFutura(v)) => Cargadas {
            reglas: por_defecto(),
            estado: EstadoFichero::VersionFutura(v),
        },
        Err(ErrorReglas::Formato(e)) | Err(ErrorReglas::Invalida(e)) => Cargadas {
            reglas: por_defecto(),
            estado: EstadoFichero::Corrupto(e),
        },
    }
}

/// Saves atomically: a temp file in the same directory, synced, then renamed
/// over the old one, so a crash mid-write leaves the previous rules intact.
/// Invalid rules are refused before anything is written.
pub fn guardar(dir: &Path, reglas: &[Regla]) -> std::io::Result<()> {
    validar(reglas).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FICHERO}.tmp"));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(a_json(reglas).as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, dir.join(FICHERO))
}

/// Notices when `reglas.json` changes, by modification time and size, so
/// the poller can reload it without a file watcher.
#[derive(Debug)]
pub struct Recarga {
    ruta: PathBuf,
    firma: Option<(SystemTime, u64)>,
}

fn firma(ruta: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(ruta).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Loads the rules and starts watching the file. The signature is taken
/// before reading, so a write that lands in between is seen on the next
/// `si_cambio` instead of being missed.
pub fn cargar_y_vigilar(dir: &Path) -> (Cargadas, Recarga) {
    let ruta = dir.join(FICHERO);
    let antes = firma(&ruta);
    let cargadas = cargar(dir);
    (cargadas, Recarga { ruta, firma: antes })
}

impl Recarga {
    /// The rules again if the file was created, modified or deleted since the
    /// last look; `None` if it is as it was. Cheap: one `stat`.
    pub fn si_cambio(&mut self) -> Option<Cargadas> {
        let ahora = firma(&self.ruta);
        if ahora == self.firma {
            return None;
        }
        self.firma = ahora;
        let dir = self.ruta.parent().unwrap_or(Path::new("."));
        Some(cargar(dir))
    }
}

/// The growth windows the rules need, in minutes, so the app computes
/// `Entrada::caidas_gb` only for those.
pub fn ventanas(reglas: &[Regla]) -> Vec<u32> {
    let mut v: Vec<u32> = reglas
        .iter()
        .filter(|r| r.activa)
        .filter_map(|r| match r.metrica {
            Metrica::Crecimiento { minutos } => Some(minutos),
            _ => None,
        })
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Whether an active rule watches the battery: the battery reader then keeps
/// reading with the panel closed (`bateria::LectorBateria`).
pub fn vigila_bateria(reglas: &[Regla]) -> bool {
    reglas
        .iter()
        .any(|r| r.activa && r.metrica == Metrica::BateriaPctMenorQue)
}

/// How far free space fell within each window, from the readings kept:
/// `(seconds, GB free)`, oldest first. The fall is the reading at the start
/// of the window minus the latest one. A window older than every reading is
/// left out: unknown, so its rule neither warns nor re-arms.
pub fn caidas(lecturas: &[(u64, f64)], ventanas: &[u32]) -> Vec<(u32, f64)> {
    let Some(&(ahora, ultimo)) = lecturas.last() else {
        return Vec::new();
    };
    ventanas
        .iter()
        .filter_map(|&min| {
            let desde = ahora.checked_sub(u64::from(min) * 60)?;
            // The last reading at or before the window's start: the one the
            // window begins with.
            let inicio = lecturas.iter().rev().find(|(t, _)| *t <= desde)?;
            Some((min, inicio.1 - ultimo))
        })
        .collect()
}

/// One volume, as the rules see it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VolumenEntrada {
    /// `volumenes::Volumen::id`.
    pub id: String,
    /// Shown in the alert's text.
    pub nombre: String,
    pub libre_gb: f64,
    pub usado_pct: f64,
}

/// The battery, as the rules see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BateriaEntrada {
    /// Charge, 0–100.
    pub pct: f64,
    /// On battery power. False on the adapter, charging or not.
    pub descargando: bool,
}

/// The latest readings the rules compare against. `None` means "not known
/// right now": a rule whose figure is unknown neither warns nor re-arms.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entrada {
    /// Main disk.
    pub libre_gb: Option<f64>,
    pub usado_pct: Option<f64>,
    pub swap_gb: Option<f64>,
    /// 0 normal, 1 warning, 2 critical (`estado_panel::Presion`'s order).
    pub presion: Option<u8>,
    /// The disk's health asks for a check (D5/D6).
    pub salud_revisar: Option<bool>,
    /// `(minutes, GB)`: how much free space fell in the last `minutes`
    /// (positive when it fell), for each window in `ventanas()`.
    pub caidas_gb: Vec<(u32, f64)>,
    /// Days until full at the current rate. `f64::INFINITY` when the disk is
    /// not filling up (so the rule can re-arm); `None` when unknown.
    pub dias_hasta_lleno: Option<f64>,
    pub volumenes: Vec<VolumenEntrada>,
    /// `None`: no battery, or no recent reading of it.
    pub bateria: Option<BateriaEntrada>,
}

/// An alert to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Aviso {
    /// The rule's id.
    pub regla: String,
    pub metrica: Metrica,
    pub critica: bool,
    pub tipo: TipoAviso,
    /// The figure that crossed the threshold.
    pub valor: f64,
    pub umbral: f64,
    /// The volume's display name, for a per-volume rule.
    pub volumen: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Sentido {
    Menor,
    Mayor,
    AlMenos,
    Verdadero,
}

fn sentido(m: &Metrica) -> Sentido {
    match m {
        Metrica::LibreGbMenorQue | Metrica::LlenoEnDiasMenorQue | Metrica::BateriaPctMenorQue => {
            Sentido::Menor
        }
        Metrica::UsadoPctMayorQue | Metrica::SwapGbMayorQue | Metrica::Crecimiento { .. } => {
            Sentido::Mayor
        }
        Metrica::PresionAlMenos => Sentido::AlMenos,
        Metrica::SaludDisco => Sentido::Verdadero,
    }
}

/// The rule's figure now, and the volume name when it is per volume.
fn valor(r: &Regla, e: &Entrada) -> Option<(f64, Option<String>)> {
    if let Some(id) = &r.volumen {
        let v = e.volumenes.iter().find(|v| &v.id == id)?;
        let x = match r.metrica {
            Metrica::LibreGbMenorQue => v.libre_gb,
            Metrica::UsadoPctMayorQue => v.usado_pct,
            _ => return None,
        };
        return Some((x, Some(v.nombre.clone())));
    }
    let x = match r.metrica {
        Metrica::LibreGbMenorQue => e.libre_gb?,
        Metrica::UsadoPctMayorQue => e.usado_pct?,
        Metrica::SwapGbMayorQue => e.swap_gb?,
        Metrica::PresionAlMenos => f64::from(e.presion?),
        Metrica::SaludDisco => {
            if e.salud_revisar? {
                1.0
            } else {
                0.0
            }
        }
        Metrica::Crecimiento { minutos } => e.caidas_gb.iter().find(|(m, _)| *m == minutos)?.1,
        Metrica::LlenoEnDiasMenorQue => e.dias_hasta_lleno?,
        Metrica::BateriaPctMenorQue => e.bateria?.pct,
    };
    Some((x, None))
}

/// Whether the condition holds now. A low battery only counts while it
/// discharges: on the adapter it is being dealt with already.
fn se_cumple(r: &Regla, x: f64, e: &Entrada) -> bool {
    if r.metrica == Metrica::BateriaPctMenorQue && !e.bateria.is_some_and(|b| b.descargando) {
        return false;
    }
    match sentido(&r.metrica) {
        Sentido::Menor => x < r.umbral,
        Sentido::Mayor => x > r.umbral,
        Sentido::AlMenos => x >= r.umbral,
        Sentido::Verdadero => x >= 1.0,
    }
}

/// Whether the figure has gone back far enough to warn again: past the
/// threshold by the hysteresis margin. With `avisos.rs`'s numbers, a disk
/// that warned at 19 GB re-arms at 22 GB, not at 20.1.
fn se_rearma(r: &Regla, x: f64) -> bool {
    match sentido(&r.metrica) {
        Sentido::Menor => x >= r.umbral + r.histeresis,
        Sentido::Mayor => x <= r.umbral - r.histeresis,
        Sentido::AlMenos => x < r.umbral - r.histeresis,
        Sentido::Verdadero => x < 1.0,
    }
}

/// How far into the alarm a threshold is: of two rules on the same figure,
/// the one with the larger value is the worse news.
fn extremo(r: &Regla) -> f64 {
    match sentido(&r.metrica) {
        Sentido::Menor => -r.umbral,
        _ => r.umbral,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct EstadoRegla {
    /// May warn. Off from the moment it warns until the figure re-arms it.
    armada: bool,
    /// Since when the condition holds, while armed.
    desde: Option<Instant>,
}

const ARMADA: EstadoRegla = EstadoRegla {
    armada: true,
    desde: None,
};

/// Turns readings into alerts: one per crossing, never one per poll.
#[derive(Debug, Clone)]
pub struct Evaluador {
    reglas: Vec<Regla>,
    estados: Vec<EstadoRegla>,
}

impl Evaluador {
    /// Starts from the current readings.
    ///
    /// Silent unless a critical rule already holds. The app starts at every
    /// login, and a user who routinely sits at 15 GB free would otherwise get
    /// a "running low" notification every single morning — which is how
    /// notifications get turned off for good. A non-critical rule that
    /// already holds starts as if it had warned; a critical one with a
    /// duration starts counting at the first `observar`.
    pub fn al_arrancar(reglas: &[Regla], e: &Entrada) -> (Self, Vec<Aviso>) {
        let mut ev = Self {
            reglas: reglas.to_vec(),
            estados: vec![ARMADA; reglas.len()],
        };
        let mut disparadas = Vec::new();
        for (i, r) in ev.reglas.iter().enumerate() {
            if !r.activa {
                continue;
            }
            let Some((x, _)) = valor(r, e) else { continue };
            if !se_cumple(r, x, e) {
                continue;
            }
            if !r.critica {
                ev.estados[i].armada = false;
            } else if r.durante_s == 0 {
                disparadas.push(i);
            }
        }
        let avisos = ev.disparar(&disparadas, e);
        (ev, avisos)
    }

    /// Feeds new readings. Returns the alerts for the rules that have just
    /// held for their duration; getting better is silent.
    pub fn observar(&mut self, e: &Entrada, ahora: Instant) -> Vec<Aviso> {
        let mut disparadas = Vec::new();
        for (i, r) in self.reglas.iter().enumerate() {
            if !r.activa {
                continue;
            }
            let st = &mut self.estados[i];
            let Some((x, _)) = valor(r, e) else {
                // Unknown is not "still true": the duration starts again.
                st.desde = None;
                continue;
            };
            if st.armada {
                if se_cumple(r, x, e) {
                    let desde = *st.desde.get_or_insert(ahora);
                    if ahora.saturating_duration_since(desde) >= Duration::from_secs(r.durante_s) {
                        disparadas.push(i);
                    }
                } else {
                    st.desde = None;
                }
            } else if se_rearma(r, x) {
                *st = ARMADA;
            }
        }
        self.disparar(&disparadas, e)
    }

    /// Replaces the rules after `Recarga::si_cambio`. A rule that did not
    /// change keeps its state, so editing one rule does not repeat the
    /// others' alerts. A new or changed rule starts armed and is judged at
    /// the next `observar`: a rule set above the current figure warns then,
    /// which is how the user sees it works.
    pub fn recargar(&mut self, reglas: &[Regla]) {
        let estados = reglas
            .iter()
            .map(|r| {
                self.reglas
                    .iter()
                    .position(|v| v == r)
                    .map_or(ARMADA, |i| self.estados[i])
            })
            .collect();
        self.reglas = reglas.to_vec();
        self.estados = estados;
    }

    pub fn reglas(&self) -> &[Regla] {
        &self.reglas
    }

    /// Disarms every rule that fired and returns one alert per figure: when
    /// two rules on the same figure fire together (20 GB and 5 GB at once
    /// after a sudden drop), only the worse one speaks, as `Vigia` did.
    fn disparar(&mut self, disparadas: &[usize], e: &Entrada) -> Vec<Aviso> {
        for &i in disparadas {
            self.estados[i] = EstadoRegla {
                armada: false,
                desde: None,
            };
        }
        let mut avisos: Vec<Aviso> = Vec::new();
        let mut elegidas: Vec<usize> = Vec::new();
        for &i in disparadas {
            let r = &self.reglas[i];
            let mismo = elegidas.iter().position(|&j| {
                let o = &self.reglas[j];
                o.metrica == r.metrica && o.volumen == r.volumen
            });
            match mismo {
                None => elegidas.push(i),
                Some(k) => {
                    let o = &self.reglas[elegidas[k]];
                    if (r.critica, extremo(r)) > (o.critica, extremo(o)) {
                        elegidas[k] = i;
                    }
                }
            }
        }
        for i in elegidas {
            let r = &self.reglas[i];
            if let Some((x, volumen)) = valor(r, e) {
                avisos.push(Aviso {
                    regla: r.id.clone(),
                    metrica: r.metrica.clone(),
                    critica: r.critica,
                    tipo: r.tipo,
                    valor: x,
                    umbral: r.umbral,
                    volumen,
                });
            }
        }
        avisos
    }
}

/// A figure with one decimal, and with none.
fn uno(v: f64) -> String {
    format!("{v:.1}")
}

fn cero(v: f64) -> String {
    format!("{v:.0}")
}

fn minutos_texto(minutos: u32) -> String {
    if minutos.is_multiple_of(60) {
        format!("{} h", minutos / 60)
    } else {
        format!("{minutos} min")
    }
}

fn dias_texto(dias: f64) -> String {
    if dias < 1.0 {
        t("menos de un día").to_string()
    } else {
        let n = dias.round() as u64;
        if n == 1 {
            tf("~{} día", &[&n])
        } else {
            tf("~{} días", &[&n])
        }
    }
}

/// Title and body of the alert, in the app's language. Figures keep the point
/// they have always had here, also in Spanish.
///
/// `swap` is the swap size in GB and the app holding most of it, when that is
/// large enough to matter. It is the one cause of a full disk that deleting
/// files cannot fix, so it is exactly the one worth naming. For the main
/// disk's free space the text is word for word what `avisos::texto` said.
pub fn texto(a: &Aviso, swap: Option<(f64, &str)>) -> (String, String) {
    let nombre = a.volumen.as_deref();
    let (titulo, mut cuerpo, nombra_swap) = match (&a.metrica, nombre) {
        (Metrica::LibreGbMenorQue, None) if a.critica => (
            tf("Disco casi lleno: quedan {} GB", &[&uno(a.valor)]),
            t("macOS empezará a fallar al guardar archivos y al actualizarse.").to_string(),
            true,
        ),
        (Metrica::LibreGbMenorQue, None) => (
            tf("Queda poco espacio: {} GB libres", &[&uno(a.valor)]),
            t("Conviene liberar espacio antes de que se llene.").to_string(),
            true,
        ),
        (Metrica::LibreGbMenorQue, Some(n)) => (
            if a.critica {
                tf("«{}» casi lleno: quedan {} GB", &[&n, &uno(a.valor)])
            } else {
                tf(
                    "Queda poco espacio en «{}»: {} GB libres",
                    &[&n, &uno(a.valor)],
                )
            },
            t("Conviene liberar espacio antes de que se llene.").to_string(),
            false,
        ),
        (Metrica::UsadoPctMayorQue, n) => (
            match n {
                Some(n) => tf("«{}» está al {} %", &[&n, &cero(a.valor)]),
                None => tf("El disco está al {} %", &[&cero(a.valor)]),
            },
            tf(
                "Has pasado el {} % que pusiste en tus avisos.",
                &[&cero(a.umbral)],
            ),
            n.is_none(),
        ),
        (Metrica::SwapGbMayorQue, _) => {
            let mut c = tf("Supera los {} GB de tu aviso.", &[&uno(a.umbral)]);
            if let Some((_, app)) = swap {
                c.push_str(&tf(
                    " Lo retiene {}: cerrar o reiniciar esa app lo libera.",
                    &[&app],
                ));
            }
            (tf("El swap ocupa {} GB", &[&uno(a.valor)]), c, false)
        }
        (Metrica::PresionAlMenos, _) => (
            if a.valor >= f64::from(PRESION_CRITICA) {
                t("Presión de memoria crítica").to_string()
            } else {
                t("Presión de memoria alta").to_string()
            },
            t("macOS está comprimiendo memoria y usando swap: cerrar apps que no uses lo alivia.")
                .to_string(),
            false,
        ),
        (Metrica::SaludDisco, _) => (
            t("El disco informa de un problema").to_string(),
            t("Haz una copia de seguridad.").to_string(),
            false,
        ),
        (Metrica::Crecimiento { minutos }, _) => (
            tf(
                "El disco perdió {} GB en {}",
                &[&uno(a.valor), &minutos_texto(*minutos)],
            ),
            t("Algo está escribiendo mucho: el panel muestra qué app usa el disco.").to_string(),
            false,
        ),
        (Metrica::LlenoEnDiasMenorQue, _) => (
            tf(
                "Al ritmo actual, el disco se llena en {}",
                &[&dias_texto(a.valor)],
            ),
            t("Conviene liberar espacio antes de que se llene.").to_string(),
            false,
        ),
        (Metrica::BateriaPctMenorQue, _) if a.critica => (
            tf("Batería muy baja: {} %", &[&cero(a.valor.floor())]),
            t("Conecta el Mac a la corriente: entrará en reposo cuando se agote.").to_string(),
            false,
        ),
        (Metrica::BateriaPctMenorQue, _) => (
            tf("Batería baja: {} %", &[&cero(a.valor.floor())]),
            t("Conecta el Mac a la corriente pronto.").to_string(),
            false,
        ),
    };
    if nombra_swap {
        if let Some((gb, app)) = swap {
            cuerpo.push_str(&tf(
                " El swap ocupa {} GB y lo retiene {}: cerrar o reiniciar esa app lo libera.",
                &[&uno(gb), &app],
            ));
        }
    }
    (titulo, cuerpo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libre(gb: f64) -> Entrada {
        Entrada {
            libre_gb: Some(gb),
            ..Default::default()
        }
    }

    fn arrancar(gb: f64) -> (Evaluador, Vec<Aviso>) {
        Evaluador::al_arrancar(&por_defecto(), &libre(gb))
    }

    /// One reading a poll later; the default rules have no duration, so the
    /// clock does not matter for them.
    fn ver(ev: &mut Evaluador, gb: f64) -> Option<Aviso> {
        let mut v = ev.observar(&libre(gb), Instant::now());
        assert!(v.len() <= 1, "una lectura da como mucho un aviso: {v:?}");
        v.pop()
    }

    fn critico(a: &Option<Aviso>) -> Option<bool> {
        a.as_ref().map(|a| a.critica)
    }

    fn regla(id: &str, metrica: Metrica, umbral: f64) -> Regla {
        Regla {
            id: id.into(),
            metrica,
            volumen: None,
            umbral,
            histeresis: 0.0,
            durante_s: 0,
            tipo: TipoAviso::Notificacion,
            critica: false,
            activa: true,
        }
    }

    // --- Ported from avisos.rs, same expectations -----------------------

    #[test]
    fn arrancar_con_poco_espacio_no_avisa_pero_critico_si() {
        assert!(arrancar(15.0).1.is_empty());
        assert!(arrancar(80.0).1.is_empty());
        let (_, avisos) = arrancar(3.0);
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].critica);
    }

    #[test]
    fn cada_cruce_hacia_abajo_avisa_una_vez() {
        let (mut v, _) = arrancar(40.0);
        assert_eq!(ver(&mut v, 30.0), None);
        assert_eq!(critico(&ver(&mut v, 19.0)), Some(false));
        assert_eq!(ver(&mut v, 18.0), None, "seguir bajo no vuelve a avisar");
        assert_eq!(critico(&ver(&mut v, 4.0)), Some(true));
        assert_eq!(ver(&mut v, 3.0), None);
    }

    #[test]
    fn oscilar_en_el_umbral_no_dispara_una_tormenta_de_avisos() {
        let (mut v, _) = arrancar(25.0);
        let mut avisos = 0;
        for i in 0..50 {
            let libre = if i % 2 == 0 { 19.9 } else { 20.1 };
            if ver(&mut v, libre).is_some() {
                avisos += 1;
            }
        }
        assert_eq!(
            avisos, 1,
            "una oscilación de 0,2 GB solo puede avisar una vez"
        );
    }

    #[test]
    fn tras_recuperarse_de_verdad_vuelve_a_avisar() {
        let (mut v, _) = arrancar(25.0);
        assert!(ver(&mut v, 19.0).is_some());
        assert_eq!(
            ver(&mut v, 21.0),
            None,
            "21 GB no supera el margen: no se rearma"
        );
        assert!(ver(&mut v, 19.0).is_none());
        assert_eq!(ver(&mut v, 23.0), None, "23 GB sí: se rearma en silencio");
        assert!(
            ver(&mut v, 19.0).is_some(),
            "y el siguiente cruce vuelve a avisar"
        );
    }

    #[test]
    fn desde_critico_recuperarse_a_bajo_rearma_solo_el_critico() {
        let (mut v, _) = arrancar(3.0);
        assert_eq!(ver(&mut v, 8.0), None);
        assert_eq!(critico(&ver(&mut v, 4.0)), Some(true));
        assert_eq!(ver(&mut v, 8.0), None);
        assert_eq!(
            ver(&mut v, 15.0),
            None,
            "sigue por debajo de 20: no avisa de 'bajo'"
        );
    }

    #[test]
    fn el_texto_nombra_el_swap_y_su_culpable_cuando_lo_hay() {
        let (_, avisos) = arrancar(3.2);
        let aviso = &avisos[0];
        let (titulo, cuerpo) = texto(aviso, Some((12.1, "Visual Studio Code")));
        assert!(titulo.contains("3.2 GB"));
        assert!(cuerpo.contains("12.1 GB") && cuerpo.contains("Visual Studio Code"));
        let (_, sin_swap) = texto(aviso, None);
        assert!(!sin_swap.contains("swap"));
    }

    // --- Same behaviour as before, beyond the ported cases ---------------

    /// `avisos::Vigia` as it was when this module replaced it, kept here as
    /// the reference the default rules must match.
    #[derive(Clone, Copy, PartialEq, PartialOrd)]
    enum NivelAntes {
        Normal,
        Bajo,
        Critico,
    }
    fn nivel_antes(gb: f64) -> NivelAntes {
        if gb < 5.0 {
            NivelAntes::Critico
        } else if gb < 20.0 {
            NivelAntes::Bajo
        } else {
            NivelAntes::Normal
        }
    }
    fn vigia_antes(nivel: &mut NivelAntes, gb: f64) -> Option<NivelAntes> {
        let bruto = nivel_antes(gb);
        if bruto > *nivel {
            *nivel = bruto;
            return Some(bruto);
        }
        if bruto < *nivel {
            let umbral = match *nivel {
                NivelAntes::Critico => 5.0,
                NivelAntes::Bajo => 20.0,
                NivelAntes::Normal => return None,
            };
            if gb >= umbral + 2.0 {
                let r = nivel_antes(gb - 2.0);
                *nivel = if r > bruto { r } else { bruto };
            }
        }
        None
    }

    #[test]
    fn las_reglas_por_defecto_avisan_igual_que_el_vigia_de_antes() {
        // A deterministic pseudo-random walk over 0–40 GB with jumps, many
        // times over: every alert, and every silence, must coincide.
        let mut semilla: u64 = 0x2545_f491_4f6c_dd1d;
        let mut azar = move || {
            semilla ^= semilla << 13;
            semilla ^= semilla >> 7;
            semilla ^= semilla << 17;
            semilla
        };
        for _ in 0..200 {
            let inicio = (azar() % 4000) as f64 / 100.0;
            let mut antes = nivel_antes(inicio);
            let esperado_inicio = (antes == NivelAntes::Critico).then_some(true);
            let (mut ev, avisos) = arrancar(inicio);
            assert_eq!(
                avisos.first().map(|a| a.critica),
                esperado_inicio,
                "inicio {inicio}"
            );
            assert!(avisos.len() <= 1);
            let mut gb = inicio;
            for _ in 0..300 {
                gb = if azar() % 10 == 0 {
                    (azar() % 4000) as f64 / 100.0
                } else {
                    (gb + ((azar() % 600) as f64 / 100.0 - 3.0)).clamp(0.0, 40.0)
                };
                let esperado = vigia_antes(&mut antes, gb).map(|n| n == NivelAntes::Critico);
                assert_eq!(critico(&ver(&mut ev, gb)), esperado, "a {gb} GB");
            }
        }
    }

    #[test]
    fn caer_de_golpe_a_critico_da_un_solo_aviso_el_critico() {
        let (mut v, _) = arrancar(40.0);
        let a = ver(&mut v, 4.0).expect("avisa");
        assert!(a.critica);
        assert_eq!(a.regla, "libre-critico");
        assert_eq!(
            ver(&mut v, 12.0),
            None,
            "el bajo quedó avisado con el crítico"
        );
    }

    #[test]
    fn el_texto_del_disco_principal_es_el_de_siempre() {
        let a = Aviso {
            regla: "libre-bajo".into(),
            metrica: Metrica::LibreGbMenorQue,
            critica: false,
            tipo: TipoAviso::Notificacion,
            valor: 17.25,
            umbral: 20.0,
            volumen: None,
        };
        assert_eq!(
            texto(&a, None),
            (
                "Queda poco espacio: 17.2 GB libres".to_string(),
                "Conviene liberar espacio antes de que se llene.".to_string()
            )
        );
        let c = Aviso {
            critica: true,
            valor: 3.2,
            ..a
        };
        assert_eq!(
            texto(&c, Some((12.1, "Docker"))),
            (
                "Disco casi lleno: quedan 3.2 GB".to_string(),
                "macOS empezará a fallar al guardar archivos y al actualizarse. \
                 El swap ocupa 12.1 GB y lo retiene Docker: cerrar o reiniciar esa app lo libera."
                    .to_string()
            )
        );
    }

    #[test]
    fn sin_lectura_no_avisa_ni_al_arrancar() {
        let (mut ev, avisos) = Evaluador::al_arrancar(&por_defecto(), &Entrada::default());
        assert!(avisos.is_empty());
        assert!(ev.observar(&Entrada::default(), Instant::now()).is_empty());
    }

    // --- New: duration, hysteresis, per volume, inactive ------------------

    #[test]
    fn con_duracion_solo_avisa_si_se_mantiene_sin_interrupcion() {
        let mut r = regla("swap", Metrica::SwapGbMayorQue, 10.0);
        r.durante_s = 60;
        let swap = |gb: f64| Entrada {
            swap_gb: Some(gb),
            ..Default::default()
        };
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let (mut ev, _) = Evaluador::al_arrancar(&[r], &swap(1.0));
        assert!(ev.observar(&swap(12.0), t0).is_empty());
        assert!(ev.observar(&swap(12.0), t0 + s(30)).is_empty());
        assert!(
            ev.observar(&swap(8.0), t0 + s(40)).is_empty(),
            "se interrumpe"
        );
        assert!(
            ev.observar(&swap(12.0), t0 + s(50)).is_empty(),
            "vuelve a contar"
        );
        assert!(ev.observar(&swap(12.0), t0 + s(100)).is_empty());
        let a = ev.observar(&swap(12.5), t0 + s(110));
        assert_eq!(a.len(), 1, "60 s seguidos: avisa");
        assert_eq!(a[0].valor, 12.5);
        assert!(
            ev.observar(&swap(13.0), t0 + s(500)).is_empty(),
            "una sola vez"
        );
    }

    #[test]
    fn una_lectura_desconocida_reinicia_la_duracion() {
        let mut r = regla("swap", Metrica::SwapGbMayorQue, 10.0);
        r.durante_s = 60;
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let con = Entrada {
            swap_gb: Some(12.0),
            ..Default::default()
        };
        let (mut ev, _) = Evaluador::al_arrancar(&[r], &Entrada::default());
        assert!(ev.observar(&con, t0).is_empty());
        assert!(ev.observar(&Entrada::default(), t0 + s(30)).is_empty());
        assert!(ev.observar(&con, t0 + s(70)).is_empty());
        assert_eq!(ev.observar(&con, t0 + s(130)).len(), 1);
    }

    #[test]
    fn una_regla_critica_con_duracion_cuenta_desde_la_primera_lectura() {
        let mut r = regla("lleno", Metrica::LibreGbMenorQue, 5.0);
        r.critica = true;
        r.durante_s = 30;
        let (mut ev, avisos) = Evaluador::al_arrancar(&[r], &libre(3.0));
        assert!(avisos.is_empty(), "todavía no ha durado");
        let t0 = Instant::now();
        assert!(ev.observar(&libre(3.0), t0).is_empty());
        assert_eq!(
            ev.observar(&libre(3.0), t0 + Duration::from_secs(30)).len(),
            1
        );
    }

    #[test]
    fn la_histeresis_vale_hacia_arriba_tambien() {
        let mut r = regla("swap", Metrica::SwapGbMayorQue, 10.0);
        r.histeresis = 3.0;
        let swap = |gb: f64| Entrada {
            swap_gb: Some(gb),
            ..Default::default()
        };
        let t = Instant::now();
        let (mut ev, _) = Evaluador::al_arrancar(&[r], &swap(2.0));
        assert_eq!(ev.observar(&swap(11.0), t).len(), 1);
        assert!(
            ev.observar(&swap(9.0), t).is_empty(),
            "9 no baja de 7: no se rearma"
        );
        assert!(ev.observar(&swap(11.0), t).is_empty());
        assert!(ev.observar(&swap(7.0), t).is_empty(), "7 sí");
        assert_eq!(ev.observar(&swap(11.0), t).len(), 1);
    }

    #[test]
    fn una_regla_por_volumen_mira_solo_ese_volumen() {
        let mut r = regla("externo", Metrica::LibreGbMenorQue, 50.0);
        r.volumen = Some("UUID-EXTERNO".into());
        let vols = |externo: f64, otro: f64| Entrada {
            libre_gb: Some(1.0),
            volumenes: vec![
                VolumenEntrada {
                    id: "UUID-EXTERNO".into(),
                    nombre: "Copias".into(),
                    libre_gb: externo,
                    usado_pct: 50.0,
                },
                VolumenEntrada {
                    id: "UUID-OTRO".into(),
                    nombre: "Otro".into(),
                    libre_gb: otro,
                    usado_pct: 50.0,
                },
            ],
            ..Default::default()
        };
        let t = Instant::now();
        let (mut ev, avisos) = Evaluador::al_arrancar(&[r], &vols(100.0, 100.0));
        assert!(avisos.is_empty(), "el disco principal casi lleno no cuenta");
        assert!(
            ev.observar(&vols(100.0, 10.0), t).is_empty(),
            "otro volumen no cuenta"
        );
        let a = ev.observar(&vols(40.0, 100.0), t);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].volumen.as_deref(), Some("Copias"));
        assert!(texto(&a[0], Some((9.0, "X"))).0.contains("«Copias»"));
        assert!(!texto(&a[0], Some((9.0, "X"))).1.contains("swap"));
        // Unmounted: no reading, no alert, no re-arming.
        let sin = Entrada {
            libre_gb: Some(1.0),
            ..Default::default()
        };
        assert!(ev.observar(&sin, t).is_empty());
    }

    #[test]
    fn una_regla_desactivada_nunca_avisa() {
        let mut reglas = por_defecto();
        for r in &mut reglas {
            r.activa = false;
        }
        let (mut ev, avisos) = Evaluador::al_arrancar(&reglas, &libre(1.0));
        assert!(avisos.is_empty());
        assert!(ev.observar(&libre(30.0), Instant::now()).is_empty());
        assert!(ev.observar(&libre(1.0), Instant::now()).is_empty());
    }

    #[test]
    fn las_demas_metricas_avisan_cuando_toca() {
        let t = Instant::now();
        let casos: Vec<(Regla, Entrada, Entrada)> = vec![
            (
                regla("pct", Metrica::UsadoPctMayorQue, 90.0),
                Entrada {
                    usado_pct: Some(80.0),
                    ..Default::default()
                },
                Entrada {
                    usado_pct: Some(95.0),
                    ..Default::default()
                },
            ),
            (
                regla("presion", Metrica::PresionAlMenos, 2.0),
                Entrada {
                    presion: Some(1),
                    ..Default::default()
                },
                Entrada {
                    presion: Some(2),
                    ..Default::default()
                },
            ),
            (
                regla("salud", Metrica::SaludDisco, 0.0),
                Entrada {
                    salud_revisar: Some(false),
                    ..Default::default()
                },
                Entrada {
                    salud_revisar: Some(true),
                    ..Default::default()
                },
            ),
            (
                regla("crece", Metrica::Crecimiento { minutos: 10 }, 5.0),
                Entrada {
                    caidas_gb: vec![(10, 1.0)],
                    ..Default::default()
                },
                Entrada {
                    caidas_gb: vec![(10, 6.0), (30, 0.0)],
                    ..Default::default()
                },
            ),
            (
                regla("lleno", Metrica::LlenoEnDiasMenorQue, 7.0),
                Entrada {
                    dias_hasta_lleno: Some(f64::INFINITY),
                    ..Default::default()
                },
                Entrada {
                    dias_hasta_lleno: Some(3.0),
                    ..Default::default()
                },
            ),
        ];
        for (r, bien, mal) in casos {
            let id = r.id.clone();
            let (mut ev, avisos) = Evaluador::al_arrancar(std::slice::from_ref(&r), &bien);
            assert!(avisos.is_empty(), "{id}");
            assert!(ev.observar(&bien, t).is_empty(), "{id}");
            let a = ev.observar(&mal, t);
            assert_eq!(a.len(), 1, "{id}");
            let (titulo, cuerpo) = texto(&a[0], None);
            assert!(!titulo.is_empty() && !cuerpo.is_empty(), "{id}");
            assert!(ev.observar(&mal, t).is_empty(), "{id}: una vez");
            assert!(ev.observar(&bien, t).is_empty(), "{id}");
            assert_eq!(ev.observar(&mal, t).len(), 1, "{id}: se rearmó");
        }
    }

    #[test]
    fn ventanas_lista_los_minutos_de_las_reglas_de_crecimiento_activas() {
        let mut apagada = regla("c", Metrica::Crecimiento { minutos: 5 }, 1.0);
        apagada.activa = false;
        let reglas = vec![
            regla("a", Metrica::Crecimiento { minutos: 30 }, 1.0),
            regla("b", Metrica::Crecimiento { minutos: 10 }, 1.0),
            regla("d", Metrica::Crecimiento { minutos: 10 }, 2.0),
            apagada,
            regla("e", Metrica::SwapGbMayorQue, 1.0),
        ];
        assert_eq!(ventanas(&reglas), vec![10, 30]);
    }

    // --- Reload -----------------------------------------------------------

    #[test]
    fn recargar_conserva_lo_que_no_cambio_y_estrena_lo_nuevo() {
        let (mut ev, _) = arrancar(15.0);
        let t = Instant::now();
        assert!(
            ev.observar(&libre(15.0), t).is_empty(),
            "bajo ya contado al arrancar"
        );
        let mut nuevas = por_defecto();
        nuevas.push(regla("por-encima", Metrica::LibreGbMenorQue, 100.0));
        ev.recargar(&nuevas);
        let a = ev.observar(&libre(15.0), t);
        assert_eq!(
            a.len(),
            1,
            "solo la regla nueva, no repite la de 20 GB: {a:?}"
        );
        assert_eq!(a[0].regla, "por-encima");
        assert_eq!(ev.reglas().len(), por_defecto().len() + 1);
    }

    // --- File -------------------------------------------------------------

    fn dir_temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "reglas-test-{nombre}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn las_reglas_por_defecto_son_las_del_fixture_compartido() {
        let fixture = include_str!("reglas-por-defecto.json");
        let leido: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let nuestro: serde_json::Value = serde_json::from_str(&a_json(&por_defecto())).unwrap();
        assert_eq!(leido, nuestro);
        assert_eq!(desde_json(fixture), Ok(por_defecto()));
    }

    #[test]
    fn un_campo_accion_rechaza_el_fichero_entero() {
        let mut v: serde_json::Value = serde_json::from_str(&a_json(&por_defecto())).unwrap();
        v["reglas"][0]["accion"] = serde_json::json!("rm -rf ~/Library/Caches");
        let texto = v.to_string();
        assert!(matches!(desde_json(&texto), Err(ErrorReglas::Formato(_))));

        let mut arriba: serde_json::Value = serde_json::from_str(&a_json(&por_defecto())).unwrap();
        arriba["accion"] = serde_json::json!("limpiar");
        assert!(matches!(
            desde_json(&arriba.to_string()),
            Err(ErrorReglas::Formato(_))
        ));

        let mut dentro: serde_json::Value = serde_json::from_str(&a_json(&por_defecto())).unwrap();
        dentro["reglas"][0]["metrica"] =
            serde_json::json!({"crecimiento": {"minutos": 10, "accion": "x"}});
        assert!(matches!(
            desde_json(&dentro.to_string()),
            Err(ErrorReglas::Formato(_))
        ));
        dentro["reglas"][0]["metrica"] = serde_json::json!({"crecimiento": {"minutos": 10}});
        assert!(
            desde_json(&dentro.to_string()).is_ok(),
            "la forma buena sí entra"
        );

        let d = dir_temporal("accion");
        std::fs::write(d.join(FICHERO), texto).unwrap();
        let c = cargar(&d);
        assert_eq!(c.reglas, por_defecto(), "ni la mitad buena se usa");
        assert!(c.por_defecto_por_error());
        assert!(c.problema().is_some());
    }

    #[test]
    fn una_version_futura_se_rechaza_y_no_se_lee() {
        let texto = r#"{"version": 2, "reglas": [{"lo_que_sea": 1}]}"#;
        assert_eq!(desde_json(texto), Err(ErrorReglas::VersionFutura(2)));
        let d = dir_temporal("futura");
        std::fs::write(d.join(FICHERO), texto).unwrap();
        let c = cargar(&d);
        assert_eq!(c.reglas, por_defecto());
        assert_eq!(c.estado, EstadoFichero::VersionFutura(2));
        assert!(c.problema().unwrap().contains("más nueva"));
        assert_eq!(
            std::fs::read_to_string(d.join(FICHERO)).unwrap(),
            texto,
            "cargar nunca reescribe el fichero"
        );
    }

    #[test]
    fn un_fichero_corrupto_da_las_reglas_por_defecto_y_lo_dice() {
        for malo in [
            "{",
            "",
            "[]",
            r#"{"reglas": []}"#,
            r#"{"version": 0, "reglas": []}"#,
            r#"{"version": 1}"#,
            r#"{"version": 1, "reglas": [{"id": "x"}]}"#,
        ] {
            let d = dir_temporal("corrupto");
            std::fs::write(d.join(FICHERO), malo).unwrap();
            let c = cargar(&d);
            assert_eq!(c.reglas, por_defecto(), "{malo}");
            assert!(matches!(c.estado, EstadoFichero::Corrupto(_)), "{malo}");
            assert!(c.problema().is_some());
        }
    }

    #[test]
    fn sin_fichero_son_las_de_siempre_y_no_hay_nada_que_decir() {
        let d = dir_temporal("ausente");
        let c = cargar(&d);
        assert_eq!(c.reglas, por_defecto());
        assert_eq!(c.estado, EstadoFichero::Ausente);
        assert!(!c.por_defecto_por_error());
        assert_eq!(c.problema(), None);
    }

    #[test]
    fn guardar_es_atomico_y_se_lee_igual() {
        let d = dir_temporal("guardar");
        let mut reglas = por_defecto();
        let mut r = regla("vol", Metrica::LibreGbMenorQue, 30.0);
        r.volumen = Some("UUID-1".into());
        reglas.push(r);
        reglas.push(regla("crece", Metrica::Crecimiento { minutos: 10 }, 5.0));
        guardar(&d, &reglas).unwrap();
        assert!(!d.join(format!("{FICHERO}.tmp")).exists());
        let c = cargar(&d);
        assert_eq!(c.estado, EstadoFichero::Valido);
        assert_eq!(c.reglas, reglas);
    }

    #[test]
    fn guardar_rechaza_reglas_invalidas_sin_tocar_el_fichero() {
        let d = dir_temporal("invalidas");
        guardar(&d, &por_defecto()).unwrap();
        let antes = std::fs::read_to_string(d.join(FICHERO)).unwrap();
        let mut mala = por_defecto();
        mala[0].tipo = TipoAviso::Dialogo;
        assert!(guardar(&d, &mala).is_err());
        assert_eq!(std::fs::read_to_string(d.join(FICHERO)).unwrap(), antes);
    }

    #[test]
    fn validar_rechaza_lo_que_el_esquema_no_puede() {
        let base = regla("a", Metrica::LibreGbMenorQue, 10.0);
        type Cambio = fn(&mut Regla);
        let casos: Vec<(&str, Cambio)> = vec![
            ("id vacío", |r| r.id = String::new()),
            ("id raro", |r| r.id = "../x".into()),
            ("diálogo no crítico", |r| r.tipo = TipoAviso::Dialogo),
            ("histéresis negativa", |r| r.histeresis = -1.0),
            ("umbral infinito", |r| r.umbral = f64::INFINITY),
            ("duración enorme", |r| r.durante_s = MAX_DURANTE_S + 1),
            ("volumen en swap", |r| {
                r.metrica = Metrica::SwapGbMayorQue;
                r.volumen = Some("x".into());
            }),
            ("volumen vacío", |r| r.volumen = Some(String::new())),
            ("porcentaje > 100", |r| {
                r.metrica = Metrica::UsadoPctMayorQue;
                r.umbral = 150.0;
            }),
            ("presión 3", |r| {
                r.metrica = Metrica::PresionAlMenos;
                r.umbral = 3.0;
            }),
            ("ventana 0", |r| {
                r.metrica = Metrica::Crecimiento { minutos: 0 }
            }),
        ];
        assert_eq!(validar(std::slice::from_ref(&base)), Ok(()));
        for (nombre, cambiar) in casos {
            let mut r = base.clone();
            cambiar(&mut r);
            assert!(validar(&[r]).is_err(), "{nombre}");
        }
        assert!(
            validar(&[base.clone(), base.clone()]).is_err(),
            "id repetido"
        );
        let mut dialogo = base.clone();
        dialogo.critica = true;
        dialogo.tipo = TipoAviso::Dialogo;
        assert_eq!(validar(&[dialogo]), Ok(()));
        let muchas: Vec<Regla> = (0..=MAX_REGLAS)
            .map(|i| regla(&format!("r{i}"), Metrica::SwapGbMayorQue, 1.0))
            .collect();
        assert!(validar(&muchas).is_err());
    }

    #[test]
    fn recarga_nota_crear_cambiar_y_borrar_el_fichero() {
        let d = dir_temporal("recarga");
        let (c, mut r) = cargar_y_vigilar(&d);
        assert_eq!(c.estado, EstadoFichero::Ausente);
        assert_eq!(r.si_cambio(), None);

        let mut reglas = por_defecto();
        reglas[0].umbral = 30.0;
        guardar(&d, &reglas).unwrap();
        let nueva = r.si_cambio().expect("creado");
        assert_eq!(nueva.reglas[0].umbral, 30.0);
        assert_eq!(r.si_cambio(), None, "sin cambios, nada");

        reglas.push(regla("otra", Metrica::SwapGbMayorQue, 8.0));
        guardar(&d, &reglas).unwrap();
        assert_eq!(
            r.si_cambio().expect("cambiado").reglas.len(),
            por_defecto().len() + 1
        );

        std::fs::remove_file(d.join(FICHERO)).unwrap();
        let borrado = r.si_cambio().expect("borrado");
        assert_eq!(borrado.reglas, por_defecto());
    }

    // --- Security ---------------------------------------------------------

    #[test]
    fn una_regla_no_tiene_campo_de_comando_ruta_ni_limpieza() {
        // The full key set of a rule, fixed: adding a field means revisiting
        // this test, and the test says what may never be added.
        let mut todas = por_defecto();
        let mut vol = regla("v", Metrica::Crecimiento { minutos: 5 }, 1.0);
        vol.volumen = Some("UUID".into());
        todas.push(vol);
        let v: serde_json::Value = serde_json::from_str(&a_json(&todas)).unwrap();
        let raiz: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        assert_eq!(raiz, ["reglas", "version"]);
        let mut claves = std::collections::BTreeSet::new();
        for r in v["reglas"].as_array().unwrap() {
            let mut pila = vec![r];
            while let Some(x) = pila.pop() {
                if let Some(o) = x.as_object() {
                    for (k, hijo) in o {
                        claves.insert(k.clone());
                        pila.push(hijo);
                    }
                }
            }
        }
        let esperadas: std::collections::BTreeSet<String> = [
            "activa",
            "critica",
            "crecimiento",
            "durante_s",
            "histeresis",
            "id",
            "metrica",
            "minutos",
            "tipo",
            "umbral",
            "volumen",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(claves, esperadas);
        for k in &claves {
            for prohibida in [
                "accion", "comando", "command", "cmd", "ruta", "path", "limpi", "regla_", "script",
                "borrar", "delete",
            ] {
                assert!(!k.contains(prohibida), "«{k}» nombra algo ejecutable");
            }
        }
    }

    // --- Low battery ---------------------------------------------------

    fn bateria(pct: f64, descargando: bool) -> Entrada {
        Entrada {
            bateria: Some(BateriaEntrada { pct, descargando }),
            ..Default::default()
        }
    }

    fn reglas_bateria() -> Vec<Regla> {
        por_defecto()
            .into_iter()
            .filter(|r| r.metrica == Metrica::BateriaPctMenorQue)
            .map(|mut r| {
                r.activa = true;
                r
            })
            .collect()
    }

    #[test]
    fn la_bateria_baja_solo_avisa_descargando() {
        let t = Instant::now();
        let (mut ev, avisos) = Evaluador::al_arrancar(&reglas_bateria(), &bateria(80.0, true));
        assert!(avisos.is_empty());
        assert!(
            ev.observar(&bateria(15.0, false), t).is_empty(),
            "cargando: no avisa"
        );
        let a = ev.observar(&bateria(15.0, true), t);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].regla, "bateria-baja");
        assert!(!a[0].critica);
        assert!(ev.observar(&bateria(14.0, true), t).is_empty(), "una vez");
        let a = ev.observar(&bateria(9.0, true), t);
        assert_eq!(a.len(), 1);
        assert!(a[0].critica, "al 10 % habla la crítica");
    }

    #[test]
    fn sin_bateria_la_regla_nunca_avisa() {
        let t = Instant::now();
        let sobremesa = Entrada {
            libre_gb: Some(100.0),
            ..Default::default()
        };
        let (mut ev, avisos) = Evaluador::al_arrancar(&reglas_bateria(), &sobremesa);
        assert!(avisos.is_empty());
        for _ in 0..5 {
            assert!(ev.observar(&sobremesa, t).is_empty());
        }
    }

    #[test]
    fn la_bateria_se_rearma_al_cargar_pasado_el_margen() {
        let t = Instant::now();
        let solo_baja = vec![reglas_bateria().remove(0)];
        let (mut ev, _) = Evaluador::al_arrancar(&solo_baja, &bateria(50.0, true));
        assert_eq!(ev.observar(&bateria(19.0, true), t).len(), 1);
        // A loose cable: on and off the adapter without charging much.
        for _ in 0..10 {
            assert!(ev.observar(&bateria(19.0, false), t).is_empty());
            assert!(ev.observar(&bateria(19.0, true), t).is_empty());
        }
        assert!(ev.observar(&bateria(24.0, false), t).is_empty(), "24 < 25");
        assert!(ev.observar(&bateria(18.0, true), t).is_empty());
        assert!(ev.observar(&bateria(25.0, false), t).is_empty(), "rearmada");
        assert_eq!(ev.observar(&bateria(19.0, true), t).len(), 1);
    }

    #[test]
    fn al_arrancar_con_poca_bateria_solo_habla_la_critica_y_si_descarga() {
        let (_, avisos) = Evaluador::al_arrancar(&reglas_bateria(), &bateria(15.0, true));
        assert!(avisos.is_empty(), "la normal calla al arrancar");
        let (_, avisos) = Evaluador::al_arrancar(&reglas_bateria(), &bateria(8.0, true));
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].critica);
        let (mut ev, avisos) = Evaluador::al_arrancar(&reglas_bateria(), &bateria(8.0, false));
        assert!(avisos.is_empty(), "enchufado: nada");
        let a = ev.observar(&bateria(8.0, true), Instant::now());
        assert_eq!(a.len(), 1, "al desenchufar al 8 %, sí");
        assert!(a[0].critica);
    }

    #[test]
    fn la_duracion_de_la_bateria_se_corta_al_enchufar() {
        let mut r = reglas_bateria().remove(0);
        r.durante_s = 120;
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let (mut ev, _) = Evaluador::al_arrancar(&[r], &bateria(50.0, true));
        assert!(ev.observar(&bateria(19.0, true), s(0)).is_empty());
        assert!(ev.observar(&bateria(19.0, false), s(60)).is_empty());
        assert!(ev.observar(&bateria(19.0, true), s(100)).is_empty());
        assert!(
            ev.observar(&bateria(18.0, true), s(200)).is_empty(),
            "cuenta desde que volvió a descargar"
        );
        assert_eq!(ev.observar(&bateria(18.0, true), s(220)).len(), 1);
    }

    #[test]
    fn las_reglas_de_bateria_vienen_apagadas_y_solo_encendidas_piden_lecturas() {
        let defecto = por_defecto();
        let suyas: Vec<_> = defecto
            .iter()
            .filter(|r| r.metrica == Metrica::BateriaPctMenorQue)
            .collect();
        assert_eq!(suyas.len(), 2);
        assert_eq!(
            suyas
                .iter()
                .map(|r| (r.umbral, r.critica))
                .collect::<Vec<_>>(),
            vec![(20.0, false), (10.0, true)]
        );
        assert!(suyas.iter().all(|r| !r.activa));
        assert!(!vigila_bateria(&defecto));
        assert!(vigila_bateria(&reglas_bateria()));
        // The defaults stay silent with any battery: nothing changes until
        // the user turns them on.
        let (mut ev, avisos) = Evaluador::al_arrancar(&defecto, &bateria(3.0, true));
        assert!(avisos.is_empty());
        assert!(ev.observar(&bateria(2.0, true), Instant::now()).is_empty());
    }

    #[test]
    fn validar_la_bateria() {
        let mut r = regla("b", Metrica::BateriaPctMenorQue, 20.0);
        assert!(validar(std::slice::from_ref(&r)).is_ok());
        r.umbral = 120.0;
        assert!(validar(std::slice::from_ref(&r)).is_err());
        r.umbral = 20.0;
        r.volumen = Some("UUID".into());
        assert!(
            validar(std::slice::from_ref(&r)).is_err(),
            "no va por volumen"
        );
        let json = a_json(&por_defecto());
        assert!(json.contains("\"bateria_pct_menor_que\""));
        assert_eq!(desde_json(&json).unwrap(), por_defecto());
    }

    #[test]
    fn el_texto_de_la_bateria() {
        let (_, mut a) = Evaluador::al_arrancar(&reglas_bateria(), &bateria(7.0, true));
        let critico = a.pop().unwrap();
        let (titulo, cuerpo) = texto(&critico, Some((12.0, "Xcode")));
        assert_eq!(titulo, "Batería muy baja: 7 %");
        assert!(cuerpo.contains("corriente") && !cuerpo.contains("swap"));
        let mut normal = critico.clone();
        normal.critica = false;
        normal.valor = 19.6;
        assert_eq!(
            texto(&normal, None).0,
            "Batería baja: 19 %",
            "nunca redondea al umbral"
        );
        for es in [
            "Batería muy baja: {} %",
            "Batería baja: {} %",
            "Conecta el Mac a la corriente: entrará en reposo cuando se agote.",
            "Conecta el Mac a la corriente pronto.",
        ] {
            assert_ne!(
                crate::textos::traducir(es, crate::textos::Idioma::En),
                es,
                "falta el inglés de «{es}»"
            );
        }
    }

    #[test]
    fn la_caida_se_mide_desde_el_inicio_de_la_ventana() {
        let l = [(0, 50.0), (300, 48.0), (600, 45.0), (900, 40.0)];
        assert_eq!(caidas(&l, &[10]), vec![(10, 8.0)], "from t=300");
        assert_eq!(caidas(&l, &[15]), vec![(15, 10.0)], "from t=0");
        assert_eq!(caidas(&l, &[20]), vec![], "older than every reading");
        assert_eq!(caidas(&[], &[10]), vec![]);
        assert_eq!(
            caidas(&[(1000, 30.0), (1600, 35.0)], &[10]),
            vec![(10, -5.0)]
        );
    }
}
