//! User preferences for the tray: what the text beside the ring shows, and
//! which colour palette the ring uses. Persisted as JSON in the app's config
//! directory.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// What the menu bar shows to the right of the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Etiqueta {
    /// Free space, "13 GB". The default: it is the figure that drives the
    /// low-disk warnings, and it says how much room is left, which a
    /// percentage does not.
    Gb,
    Porcentaje,
    Ambos,
}

/// The palettes offered in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaletaId {
    Sistema,
    Pastel,
    /// Okabe-Ito: categories stay distinguishable with colour blindness.
    Accesible,
    Monocromo,
}

pub type Rgb = [u8; 3];

/// Colours for one palette, one per category. Free space is always white
/// (`anillo::BLANCO`).
#[derive(Debug, Clone, Copy, PartialEq)]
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
            Etiqueta::Gb => "GB libres",
            Etiqueta::Porcentaje => "Porcentaje usado",
            Etiqueta::Ambos => "Ambos",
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
            PaletaId::Sistema => "Sistema",
            PaletaId::Pastel => "Pastel",
            PaletaId::Accesible => "Accesible (daltonismo)",
            PaletaId::Monocromo => "Monocromo",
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
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub etiqueta: Etiqueta,
    pub paleta: PaletaId,
    /// Record free space, swap… in `historial.sqlite`.
    pub historial: bool,
    /// How many days of history to keep: one of `historial::DIAS_POSIBLES`.
    pub dias_historial: u32,
    /// What `avisos::VigiaSalud` already notified.
    pub salud_avisada: SaludAvisada,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            etiqueta: Etiqueta::Gb,
            paleta: PaletaId::Sistema,
            historial: true,
            dias_historial: 30,
            salud_avisada: SaludAvisada::default(),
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

    /// The text beside the ring.
    pub fn texto(&self, libre_gb: f64, porcentaje: f64) -> String {
        match self.etiqueta {
            Etiqueta::Gb => format!("{libre_gb:.0} GB"),
            Etiqueta::Porcentaje => format!("{porcentaje:.0} %"),
            Etiqueta::Ambos => format!("{libre_gb:.0} GB · {porcentaje:.0} %"),
        }
    }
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
            salud_avisada: SaludAvisada {
                avisos: 0b101,
                escalon_vida: Some(5),
            },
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
    fn el_texto_sigue_la_eleccion() {
        let mut a = Ajustes::default();
        assert_eq!(a.texto(13.2, 97.1), "13 GB");
        a.etiqueta = Etiqueta::Porcentaje;
        assert_eq!(a.texto(13.2, 97.1), "97 %");
        a.etiqueta = Etiqueta::Ambos;
        assert_eq!(a.texto(13.2, 97.1), "13 GB · 97 %");
    }
}
