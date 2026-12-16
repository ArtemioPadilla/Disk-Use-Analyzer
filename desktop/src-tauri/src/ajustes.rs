//! User preferences for the tray: what the text beside the ring shows, and
//! which colour palette the ring uses. Persisted as JSON in the app's config
//! directory.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::textos::t;

/// What the menu bar shows to the right of the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Etiqueta {
    /// Free space, "13 GB". The default: it is the figure that drives the
    /// low-disk warnings, and it says how much room is left, which a
    /// percentage does not.
    Gb,
    Porcentaje,
    Ambos,
    /// The user's own template (`Ajustes::plantilla`).
    Personalizada,
}

/// The palettes offered in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaletaId {
    Sistema,
    Pastel,
    /// Okabe-Ito: categories stay distinguishable with colour blindness.
    Accesible,
    Monocromo,
    /// The user's own colours (`Ajustes::personalizados`).
    Personalizada,
}

pub type Rgb = [u8; 3];

/// Colours for one palette, one per category. Free space is always white
/// (`anillo::BLANCO`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Colores {
    pub docker: Rgb,
    pub caches: Rgb,
    pub tuyo: Rgb,
    pub resto: Rgb,
}

impl Etiqueta {
    pub const TODAS: [Etiqueta; 3] = [Etiqueta::Gb, Etiqueta::Porcentaje, Etiqueta::Ambos];

    pub fn nombre(self) -> &'static str {
        match self {
            Etiqueta::Gb => t("GB libres"),
            Etiqueta::Porcentaje => t("Porcentaje usado"),
            Etiqueta::Ambos => t("Ambos"),
            Etiqueta::Personalizada => t("Personalizada…"),
        }
    }
}

impl PaletaId {
    pub const TODAS: [PaletaId; 4] = [
        PaletaId::Sistema,
        PaletaId::Pastel,
        PaletaId::Accesible,
        PaletaId::Monocromo,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            PaletaId::Sistema => t("Sistema"),
            PaletaId::Pastel => t("Pastel"),
            PaletaId::Accesible => t("Accesible (daltonismo)"),
            PaletaId::Monocromo => t("Monocromo"),
            PaletaId::Personalizada => t("Personalizados"),
        }
    }

    pub fn colores(self) -> Colores {
        match self {
            PaletaId::Sistema => Colores {
                docker: [0x0a, 0x84, 0xff],
                caches: [0xff, 0x9f, 0x0a],
                tuyo: [0xbf, 0x5a, 0xf2],
                resto: [0x8e, 0x8e, 0x93],
            },
            PaletaId::Pastel => Colores {
                docker: [0x8a, 0xb4, 0xf8],
                caches: [0xfb, 0xc6, 0x87],
                tuyo: [0xd7, 0xae, 0xfb],
                resto: [0xb4, 0xb7, 0xc0],
            },
            PaletaId::Accesible => Colores {
                docker: [0x00, 0x72, 0xb2],
                caches: [0xe6, 0x9f, 0x00],
                tuyo: [0xcc, 0x79, 0xa7],
                resto: [0x99, 0x99, 0x99],
            },
            // Without its colours (`Ajustes::colores` has them), the default.
            PaletaId::Personalizada => PaletaId::Sistema.colores(),
            PaletaId::Monocromo => Colores {
                docker: [0x5e, 0x65, 0x72],
                caches: [0x7c, 0x83, 0x91],
                tuyo: [0x9a, 0xa1, 0xae],
                resto: [0xb8, 0xbe, 0xcb],
            },
        }
    }
}

/// Which disk-health conditions have already been notified (D6), so the same
/// one is not announced again on every login.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaludAvisada {
    /// NVMe `critical_warning` bits already notified and still raised.
    pub avisos: u8,
    /// The lowest remaining-life step (10, 5 or 1 %) already notified.
    pub escalon_vida: Option<u8>,
}

/// Missing fields take their default, so a settings file written by an
/// older version still loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub etiqueta: Etiqueta,
    pub paleta: PaletaId,
    /// Record free space, swap… in `historial.sqlite`.
    pub historial: bool,
    /// How many days of history to keep: one of `historial::DIAS_POSIBLES`.
    pub dias_historial: u32,
    /// Seconds between disk and swap readings: one of `INTERVALOS`.
    pub intervalo_s: u64,
    /// Global shortcut that opens the panel.
    pub atajo: Atajo,
    /// What `avisos::VigiaSalud` already notified.
    pub salud_avisada: SaludAvisada,
    /// The colours of `PaletaId::Personalizada`.
    pub personalizados: Option<Colores>,
    /// Tint the free gap by state: white, amber when low, red when critical.
    pub tono_estado: bool,
    /// The template of `Etiqueta::Personalizada` (see `plantilla`). None:
    /// never written, which shows as `$libre`.
    pub plantilla: Option<String>,
    /// A second menu-bar item with the disk's read and write rates (B3).
    pub actividad_en_barra: bool,
    /// What the panel and the menu show (B9).
    pub secciones: Secciones,
    /// The welcome was finished. A settings file from before B9 means the
    /// app is already in use: no welcome then.
    #[serde(default = "verdadero")]
    pub primera_vez_hecha: bool,
    /// Check GitHub for a new version once a day (R2). Only checks: an update
    /// is never installed without a yes in a dialog.
    pub actualizar_auto: bool,
    /// S7: the Sistema tab also asks `system_profiler` for headphones' levels.
    /// Off by default: slow, and macOS may ask for Bluetooth permission.
    pub auriculares_bt: bool,
    /// Show the public IP in the Red tab: asks an outside service (S3). Off
    /// unless turned on.
    pub ip_publica: bool,
    /// Show the Wi-Fi network's name: needs Location permission (S3). Off
    /// unless turned on.
    pub ssid_wifi: bool,
    /// E4.6: the rule ids the user unchecked in "Liberar lo seguro"'s dialog,
    /// which start unchecked next time. Only ever narrows what runs: an id the
    /// engine does not offer is ignored (`seguro::casillas`).
    pub seguro_excluidas: Vec<String>,
}

fn verdadero() -> bool {
    true
}

/// The optional tabs and menu sections (B9). All on by default: that is
/// what the app showed before they could be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Secciones {
    pub actividad: bool,
    pub memoria: bool,
    pub cpu: bool,
    pub red: bool,
    pub sistema: bool,
    /// Proyectos, Worktrees and Ambientes, in the menu and the panel.
    pub desarrollo: bool,
}

impl Default for Secciones {
    fn default() -> Self {
        Secciones {
            actividad: true,
            memoria: true,
            cpu: true,
            red: true,
            sistema: true,
            desarrollo: true,
        }
    }
}

/// `#RGB`, `#RRGGBB`, with or without `#`.
pub fn hex_a_rgb(texto: &str) -> Option<Rgb> {
    let h = texto.trim().trim_start_matches('#');
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let canal = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        3 => {
            let d: Vec<String> = h.chars().map(|c| format!("{c}{c}")).collect();
            Some([canal(&d[0])?, canal(&d[1])?, canal(&d[2])?])
        }
        6 => Some([canal(&h[0..2])?, canal(&h[2..4])?, canal(&h[4..6])?]),
        _ => None,
    }
}

pub fn rgb_a_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

impl Colores {
    /// "#docker #caches #tuyo #resto", as the dialog shows them.
    pub fn a_texto(&self) -> String {
        [self.docker, self.caches, self.tuyo, self.resto]
            .map(rgb_a_hex)
            .join(" ")
    }

    /// Four colours separated by spaces or commas, in that order.
    pub fn de_texto(texto: &str) -> Option<Colores> {
        let v: Vec<Rgb> = texto
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .map(hex_a_rgb)
            .collect::<Option<_>>()?;
        match v[..] {
            [docker, caches, tuyo, resto] => Some(Colores {
                docker,
                caches,
                tuyo,
                resto,
            }),
            _ => None,
        }
    }
}

/// The shortcuts offered for the panel. All end in D (for Disco); an unknown
/// value in the file reads as none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Atajo {
    OpcionCmdD,
    CtrlOpcionD,
    CtrlOpcionCmdD,
    /// Last, as serde requires of the catch-all.
    #[default]
    #[serde(other)]
    Ninguno,
}

/// Modifier keys of a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modificadores {
    pub ctrl: bool,
    pub opcion: bool,
    pub cmd: bool,
}

impl Atajo {
    pub const TODOS: [Atajo; 4] = [
        Atajo::Ninguno,
        Atajo::OpcionCmdD,
        Atajo::CtrlOpcionD,
        Atajo::CtrlOpcionCmdD,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Atajo::Ninguno => t("Ninguno"),
            Atajo::OpcionCmdD => "⌥⌘D",
            Atajo::CtrlOpcionD => "⌃⌥D",
            Atajo::CtrlOpcionCmdD => "⌃⌥⌘D",
        }
    }

    /// The modifiers held with D, or None for no shortcut.
    pub fn modificadores(self) -> Option<Modificadores> {
        let m = |ctrl, opcion, cmd| Some(Modificadores { ctrl, opcion, cmd });
        match self {
            Atajo::Ninguno => None,
            Atajo::OpcionCmdD => m(false, true, true),
            Atajo::CtrlOpcionD => m(true, true, false),
            Atajo::CtrlOpcionCmdD => m(true, true, true),
        }
    }
}

/// The intervals offered in Ajustes › Actualizar cada.
pub const INTERVALOS: [u64; 4] = [2, 5, 10, 30];

impl Ajustes {
    /// The colours in use: the palette's, or the user's own.
    pub fn colores(&self) -> Colores {
        match (self.paleta, self.personalizados) {
            (PaletaId::Personalizada, Some(c)) => c,
            (p, _) => p.colores(),
        }
    }

    /// The reading interval, falling back to 5 s for a value not offered (a
    /// hand-edited file must not make the app poll every millisecond).
    pub fn intervalo(&self) -> std::time::Duration {
        let s = if INTERVALOS.contains(&self.intervalo_s) {
            self.intervalo_s
        } else {
            5
        };
        std::time::Duration::from_secs(s)
    }
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            etiqueta: Etiqueta::Gb,
            paleta: PaletaId::Sistema,
            historial: true,
            dias_historial: 30,
            intervalo_s: 5,
            atajo: Atajo::Ninguno,
            salud_avisada: SaludAvisada::default(),
            personalizados: None,
            tono_estado: false,
            plantilla: None,
            actividad_en_barra: false,
            secciones: Secciones::default(),
            primera_vez_hecha: false,
            actualizar_auto: true,
            auriculares_bt: false,
            ip_publica: false,
            ssid_wifi: false,
            seguro_excluidas: Vec::new(),
        }
    }
}

const FICHERO: &str = "ajustes.json";

impl Ajustes {
    /// Loads the preferences, falling back to the defaults if the file is
    /// missing or unreadable. A corrupt settings file must never stop the
    /// tray from starting: the indicator is the one thing that has to work.
    pub fn cargar(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FICHERO))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Saves atomically: written to a temp file, then renamed over the old
    /// one, so a crash mid-write leaves the previous settings intact instead
    /// of a truncated file.
    pub fn guardar(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FICHERO}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, dir.join(FICHERO))
    }

    /// The template of the text beside the ring. The three labels the menu
    /// has always had are templates too, so an old settings file keeps
    /// showing exactly what it showed.
    pub fn plantilla(&self) -> &str {
        use crate::plantilla::{AMBOS, GB_LIBRES, PORCENTAJE};
        match self.etiqueta {
            Etiqueta::Gb => GB_LIBRES,
            Etiqueta::Porcentaje => PORCENTAJE,
            Etiqueta::Ambos => AMBOS,
            Etiqueta::Personalizada => self.plantilla.as_deref().unwrap_or(GB_LIBRES),
        }
    }
}

/// Version of the exported settings file.
pub const VERSION_EXPORTADA: u64 = 1;

/// The files that make up the settings, besides `ajustes.json`. Exported and
/// imported as they are; each is validated by its own loader when read.
pub const OTROS_FICHEROS: [(&str, &str); 2] =
    [("reglas", "reglas.json"), ("volumenes", "volumenes.json")];

/// What an imported file brings.
#[derive(Debug, Clone, PartialEq)]
pub struct Importado {
    pub ajustes: Ajustes,
    /// Other sections, by key of `OTROS_FICHEROS`.
    pub otros: Vec<(String, serde_json::Value)>,
    /// Keys that this version does not know, ignored and named to the user.
    pub desconocidas: Vec<String>,
}

/// `{"version": 1, "ajustes": {…}, "reglas": …, "volumenes": …}`.
pub fn exportar(a: &Ajustes, otros: &[(String, serde_json::Value)]) -> String {
    let mut m = serde_json::Map::new();
    m.insert("version".into(), VERSION_EXPORTADA.into());
    m.insert(
        "ajustes".into(),
        serde_json::to_value(a).unwrap_or_default(),
    );
    for (k, v) in otros {
        m.insert(k.clone(), v.clone());
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default()
}

pub fn importar(texto: &str) -> Result<Importado, String> {
    let v: serde_json::Value = serde_json::from_str(texto)
        .map_err(|_| t("El archivo no es un archivo de ajustes válido.").to_string())?;
    let obj = v
        .as_object()
        .ok_or_else(|| t("El archivo no es un archivo de ajustes válido.").to_string())?;
    match obj.get("version").and_then(|v| v.as_u64()) {
        Some(VERSION_EXPORTADA) => {}
        Some(n) if n > VERSION_EXPORTADA => {
            return Err(t("Estos ajustes son de una versión más nueva de la app. Actualízala antes de importarlos.").into())
        }
        _ => return Err(t("El archivo no es un archivo de ajustes válido.").into()),
    }
    let mut desconocidas = Vec::new();
    let conocidas: Vec<String> = serde_json::to_value(Ajustes::default())
        .ok()
        .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
        .unwrap_or_default();
    let ajustes = match obj.get("ajustes") {
        Some(serde_json::Value::Object(o)) => {
            for k in o.keys().filter(|k| !conocidas.contains(k)) {
                desconocidas.push(format!("ajustes.{k}"));
            }
            serde_json::from_value(serde_json::Value::Object(o.clone())).map_err(|_| {
                t("Hay un valor de los ajustes que esta versión no entiende.").to_string()
            })?
        }
        None => Ajustes::default(),
        Some(_) => return Err(t("El archivo no es un archivo de ajustes válido.").into()),
    };
    let mut otros = Vec::new();
    for (k, v) in obj {
        if k == "version" || k == "ajustes" {
            continue;
        }
        if OTROS_FICHEROS.iter().any(|(clave, _)| clave == k) {
            otros.push((k.clone(), v.clone()));
        } else {
            desconocidas.push(k.clone());
        }
    }
    desconocidas.sort();
    Ok(Importado {
        ajustes,
        otros,
        desconocidas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_temporal(nombre: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ajustes-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn por_defecto_gb_y_paleta_sistema() {
        let a = Ajustes::default();
        assert_eq!(a.etiqueta, Etiqueta::Gb);
        assert_eq!(a.paleta, PaletaId::Sistema);
    }

    #[test]
    fn se_guarda_y_se_recupera() {
        let d = dir_temporal("ida-vuelta");
        let a = Ajustes {
            etiqueta: Etiqueta::Ambos,
            paleta: PaletaId::Accesible,
            historial: false,
            dias_historial: 90,
            intervalo_s: 30,
            atajo: Atajo::OpcionCmdD,
            salud_avisada: SaludAvisada {
                avisos: 0b101,
                escalon_vida: Some(5),
            },
            personalizados: Some(PaletaId::Pastel.colores()),
            tono_estado: true,
            plantilla: Some("$libre\\n↓$lectura ↑$escritura".into()),
            actividad_en_barra: true,
            secciones: Secciones {
                cpu: false,
                ..Secciones::default()
            },
            primera_vez_hecha: true,
            actualizar_auto: false,
            auriculares_bt: true,
            ip_publica: true,
            ssid_wifi: true,
            seguro_excluidas: vec!["npm".into(), "logs".into()],
        };
        a.guardar(&d).unwrap();
        assert_eq!(Ajustes::cargar(&d), a);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_fichero_corrupto_o_ausente_da_los_valores_por_defecto() {
        let d = dir_temporal("corrupto");
        assert_eq!(Ajustes::cargar(&d), Ajustes::default(), "sin fichero");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(FICHERO), "{esto no es json").unwrap();
        assert_eq!(Ajustes::cargar(&d), Ajustes::default(), "fichero roto");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_fichero_antiguo_sin_campos_nuevos_conserva_lo_que_tenia() {
        let d = dir_temporal("antiguo");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(FICHERO), r#"{"etiqueta":"Ambos","paleta":"Pastel"}"#).unwrap();
        let a = Ajustes::cargar(&d);
        assert_eq!(a.etiqueta, Etiqueta::Ambos);
        assert_eq!(a.paleta, PaletaId::Pastel);
        assert!(a.historial);
        assert_eq!(a.dias_historial, 30);
        assert_eq!(a.salud_avisada, SaludAvisada::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn la_busqueda_de_actualizaciones_viene_activada_y_se_puede_apagar() {
        let viejo: Ajustes = serde_json::from_str(r#"{"etiqueta":"Gb"}"#).unwrap();
        assert!(viejo.actualizar_auto, "un fichero de antes de R2");
        let apagado: Ajustes = serde_json::from_str(r#"{"actualizar_auto":false}"#).unwrap();
        assert!(!apagado.actualizar_auto);
        assert_eq!(apagado.etiqueta, Etiqueta::Gb, "lo demás, por defecto");
    }

    #[test]
    fn las_pestanas_red_y_sistema_salen_y_los_auriculares_no() {
        // A file from before S3–S7: its sections, plus the new tabs on, and
        // system_profiler off.
        let viejo: Ajustes =
            serde_json::from_str(r#"{"secciones":{"cpu":false,"desarrollo":false}}"#).unwrap();
        assert!(!viejo.secciones.cpu && !viejo.secciones.desarrollo);
        assert!(viejo.secciones.red && viejo.secciones.sistema);
        assert!(!viejo.auriculares_bt);
        assert!(!Ajustes::default().auriculares_bt);
    }

    #[test]
    fn lo_que_sale_de_la_red_o_pide_permiso_viene_apagado() {
        let a = Ajustes::default();
        assert!(!a.ip_publica && !a.ssid_wifi);
        let viejo: Ajustes = serde_json::from_str(r#"{"etiqueta":"Gb"}"#).unwrap();
        assert!(
            !viejo.ip_publica && !viejo.ssid_wifi,
            "un fichero de antes de S3"
        );
    }

    #[test]
    fn un_fichero_sin_salud_avisada_no_ha_avisado_de_nada() {
        let d = dir_temporal("sin-salud");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join(FICHERO),
            r#"{"etiqueta":"Gb","paleta":"Sistema","historial":false,"dias_historial":7}"#,
        )
        .unwrap();
        let a = Ajustes::cargar(&d);
        assert!(!a.historial, "lo que había se conserva");
        assert_eq!(a.salud_avisada.avisos, 0);
        assert_eq!(a.salud_avisada.escalon_vida, None);
        // A half-written record keeps what it has.
        std::fs::write(d.join(FICHERO), r#"{"salud_avisada":{"avisos":1}}"#).unwrap();
        let a = Ajustes::cargar(&d);
        assert_eq!(a.salud_avisada.avisos, 1);
        assert_eq!(a.salud_avisada.escalon_vida, None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_intervalo_no_ofrecido_vuelve_a_cinco_segundos() {
        let mut a = Ajustes::default();
        assert_eq!(a.intervalo().as_secs(), 5);
        a.intervalo_s = 30;
        assert_eq!(a.intervalo().as_secs(), 30);
        a.intervalo_s = 0;
        assert_eq!(a.intervalo().as_secs(), 5);
    }

    #[test]
    fn un_atajo_desconocido_vuelve_a_ninguno() {
        let a: Ajustes = serde_json::from_str(r#"{"atajo":"HiperD"}"#).unwrap();
        assert_eq!(a.atajo, Atajo::Ninguno);
        let a: Ajustes = serde_json::from_str(r#"{"atajo":"CtrlOpcionD"}"#).unwrap();
        assert_eq!(a.atajo, Atajo::CtrlOpcionD);
        assert_eq!(Atajo::Ninguno.modificadores(), None);
        assert!(Atajo::TODOS[1..]
            .iter()
            .all(|a| a.modificadores().is_some()));
    }

    #[test]
    fn el_texto_sigue_la_eleccion() {
        use crate::plantilla::{render, Valores};
        const GB: u64 = 1 << 30;
        let v = Valores {
            libre: Some(13 * GB + GB / 5),
            usado: Some(87 * GB - GB / 5),
            total: Some(100 * GB),
            ..Valores::default()
        };
        let texto = |a: &Ajustes| render(a.plantilla(), &v).join("\n");
        let mut a = Ajustes::default();
        assert_eq!(texto(&a), "13 GB");
        a.etiqueta = Etiqueta::Porcentaje;
        assert_eq!(texto(&a), "87 %");
        a.etiqueta = Etiqueta::Ambos;
        assert_eq!(texto(&a), "13 GB · 87 %");
        a.etiqueta = Etiqueta::Personalizada;
        assert_eq!(texto(&a), "13 GB", "no template yet: free space");
        a.plantilla = Some("$usado% usado".into());
        assert_eq!(texto(&a), "87 % usado");
    }

    #[test]
    fn un_fichero_antiguo_mantiene_su_etiqueta() {
        let a: Ajustes = serde_json::from_str(r#"{"etiqueta":"Ambos"}"#).unwrap();
        assert_eq!(a.plantilla(), crate::plantilla::AMBOS);
        assert_eq!(a.plantilla, None);
    }

    #[test]
    fn exportar_e_importar_ida_y_vuelta() {
        let a = Ajustes {
            etiqueta: Etiqueta::Porcentaje,
            paleta: PaletaId::Monocromo,
            historial: false,
            dias_historial: 7,
            intervalo_s: 10,
            atajo: Atajo::CtrlOpcionD,
            ..Ajustes::default()
        };
        let otros = vec![(
            "reglas".to_string(),
            serde_json::json!({"version": 1, "reglas": []}),
        )];
        let i = importar(&exportar(&a, &otros)).unwrap();
        assert_eq!(i.ajustes, a);
        assert_eq!(i.otros, otros);
        assert!(i.desconocidas.is_empty());
    }

    #[test]
    fn lo_excluido_de_liberar_lo_seguro_se_exporta_y_un_fichero_viejo_no_excluye_nada() {
        let viejo: Ajustes = serde_json::from_str(r#"{"etiqueta":"Gb"}"#).unwrap();
        assert!(
            viejo.seguro_excluidas.is_empty(),
            "un fichero de antes de E4.6"
        );
        let a = Ajustes {
            seguro_excluidas: vec!["cache_uv".into()],
            ..Ajustes::default()
        };
        let i = importar(&exportar(&a, &[])).unwrap();
        assert_eq!(i.ajustes.seguro_excluidas, vec!["cache_uv".to_string()]);
        assert!(i.desconocidas.is_empty());
    }

    #[test]
    fn las_claves_desconocidas_se_ignoran_y_se_nombran() {
        let i = importar(r#"{"version":1,"ajustes":{"paleta":"Pastel","brillo":3},"tema":"x"}"#)
            .unwrap();
        assert_eq!(i.ajustes.paleta, PaletaId::Pastel);
        assert_eq!(i.desconocidas, vec!["ajustes.brillo", "tema"]);
    }

    #[test]
    fn las_ausentes_toman_su_valor_por_defecto() {
        let i = importar(r#"{"version":1,"ajustes":{"intervalo_s":30}}"#).unwrap();
        assert_eq!(i.ajustes.intervalo_s, 30);
        assert_eq!(i.ajustes.paleta, Ajustes::default().paleta);
        assert_eq!(
            importar(r#"{"version":1}"#).unwrap().ajustes,
            Ajustes::default()
        );
    }

    #[test]
    fn una_version_futura_o_un_fichero_roto_se_rechazan() {
        assert!(importar(r#"{"version":2,"ajustes":{}}"#)
            .unwrap_err()
            .contains("más nueva"));
        assert!(importar("{no es json").is_err());
        assert!(importar(r#"{"ajustes":{}}"#).is_err());
        assert!(importar(r#"[1,2]"#).is_err());
        assert!(importar(r#"{"version":1,"ajustes":{"paleta":"Fucsia"}}"#).is_err());
    }

    #[test]
    fn hex_en_todas_sus_formas() {
        assert_eq!(hex_a_rgb("#0a84ff"), Some([0x0a, 0x84, 0xff]));
        assert_eq!(hex_a_rgb("0A84FF"), Some([0x0a, 0x84, 0xff]));
        assert_eq!(hex_a_rgb("#f80"), Some([0xff, 0x88, 0x00]));
        assert_eq!(hex_a_rgb(" abc "), Some([0xaa, 0xbb, 0xcc]));
        for malo in ["", "#", "#12", "#12345", "#gggggg", "#+1+2+3", "#1234567"] {
            assert_eq!(hex_a_rgb(malo), None, "{malo}");
        }
        assert_eq!(rgb_a_hex([0x0a, 0x84, 0xff]), "#0a84ff");
    }

    #[test]
    fn los_colores_personalizados_van_y_vuelven_como_texto() {
        let c = PaletaId::Accesible.colores();
        assert_eq!(Colores::de_texto(&c.a_texto()), Some(c));
        assert_eq!(
            Colores::de_texto("#fff, #000, #f00, #0f0").map(|c| c.caches),
            Some([0, 0, 0])
        );
        assert_eq!(Colores::de_texto("#fff #000 #f00"), None, "four, not three");
        assert_eq!(Colores::de_texto("#fff #000 #f00 rojo"), None);
    }

    #[test]
    fn la_paleta_personalizada_usa_los_colores_guardados() {
        let mut a = Ajustes::default();
        let propios = Colores::de_texto("#111 #222 #333 #444").unwrap();
        a.personalizados = Some(propios);
        assert_eq!(
            a.colores(),
            PaletaId::Sistema.colores(),
            "chosen palette wins"
        );
        a.paleta = PaletaId::Personalizada;
        assert_eq!(a.colores(), propios);
        a.personalizados = None;
        assert_eq!(a.colores(), PaletaId::Sistema.colores());
    }
}
