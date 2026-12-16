//! What the updater decides, without Tauri: which version counts as newer,
//! when the automatic check is due, and what the menu and the panel say in
//! each state. `actualizar.rs` does the I/O around it.

use std::time::Duration;

use crate::estado_panel::AccionPanel;
use crate::textos::{t, tf};
use crate::vista::{self, FilaVista};

/// The first automatic check waits this long after launch, so it never
/// competes with the first disk reading and the category scan.
pub const RETRASO_INICIAL: Duration = Duration::from_secs(60);
/// Time between automatic checks.
pub const CADA: Duration = Duration::from_secs(24 * 60 * 60);
/// After a failed check (offline, GitHub down), try again sooner than a day.
pub const REINTENTO: Duration = Duration::from_secs(60 * 60);

/// Menu ids. `ID_INSTALAR` is also the panel footer's button.
pub const ID_BUSCAR: &str = "actualizar:buscar";
pub const ID_NOVEDADES: &str = "actualizar:novedades";
pub const ID_INSTALAR: &str = "actualizar:instalar";
/// The check box "Buscar actualizaciones automáticamente".
pub const ID_AUTO: &str = "actualizar:auto";
/// The aviso row the main menu gains while an update is available; it does
/// what `ID_INSTALAR` does. (The first-run step's answers are
/// `primera_vez::ID_ACTUALIZAR_SI`/`_NO`.)
pub const ID_AVISO: &str = "actualizar:aviso";

/// The `vista` group that holds the rows of `filas_vista`, so the panel can
/// resolve `ID_INSTALAR`. Not in `estado_panel::ORDEN_GRUPOS`: it is never
/// drawn as a section of its own.
pub const GRUPO: &str = "actualizar";

/// Where each release's notes live.
pub const URL_RELEASES: &str = "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases";

/// A release number: major, minor, patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

/// Reads `1.2.3`, with or without a leading `v` and ignoring `+build`
/// metadata. Returns the number and whether it is a prerelease
/// (`1.2.3-beta.1`).
fn leer(texto: &str) -> Option<(Version, bool)> {
    let t = texto.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let t = t.split_once('+').map_or(t, |(v, _)| v);
    let (nucleo, pre) = match t.split_once('-') {
        Some((n, p)) if !p.is_empty() => (n, true),
        Some(_) => return None,
        None => (t, false),
    };
    let mut partes = nucleo.split('.').map(|p| {
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<u64>().ok())
            .flatten()
    });
    let v = Version(partes.next()??, partes.next()??, partes.next()??);
    partes.next().is_none().then_some((v, pre))
}

/// A version that may be offered: a plain release, never a prerelease.
pub fn version_ofrecible(texto: &str) -> Option<Version> {
    leer(texto).and_then(|(v, pre)| (!pre).then_some(v))
}

/// Whether `ofrecida` is an update for an app running `actual`. Numbers
/// compare as numbers (`0.4.1` < `0.10.0`). A prerelease is never offered,
/// whatever the endpoint says. A prerelease build is older than its own
/// release (`0.5.0-beta` → `0.5.0` is an update). Anything unreadable on
/// either side is not an update.
pub fn es_mas_nueva(actual: &str, ofrecida: &str) -> bool {
    let (Some((a, a_pre)), Some(o)) = (leer(actual), version_ofrecible(ofrecida)) else {
        return false;
    };
    o > a || (o == a && a_pre)
}

/// When the last check ended, and whether it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ultima {
    pub hace: Duration,
    pub fallo: bool,
}

/// Whether the automatic check is due: only with the setting on, never in
/// the first minute after launch, then once a day (an hour after a failure).
pub fn toca_comprobar(activada: bool, desde_arranque: Duration, ultima: Option<Ultima>) -> bool {
    if !activada || desde_arranque < RETRASO_INICIAL {
        return false;
    }
    match ultima {
        None => true,
        Some(u) => u.hace >= if u.fallo { REINTENTO } else { CADA },
    }
}

/// Whether the build carries what an update needs to be trusted: a public
/// key and at least one endpoint in `plugins.updater`. With an empty key the
/// updater stays off: it never checks, never downloads and never installs.
/// (The plugin itself would also refuse an empty key when verifying; this
/// keeps it from even asking.)
pub fn clave_configurada(updater: Option<&serde_json::Value>) -> bool {
    let Some(u) = updater else {
        return false;
    };
    let clave = u
        .get("pubkey")
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .trim();
    let es_base64 = clave
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    let hay_endpoint = u
        .get("endpoints")
        .and_then(|e| e.as_array())
        .is_some_and(|e| e.iter().any(|x| x.as_str().is_some_and(|s| !s.is_empty())));
    !clave.is_empty() && es_base64 && hay_endpoint
}

/// Where the updater is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Estado {
    /// No public key in this build, or not running from a `.app`: nothing is
    /// ever checked.
    Apagado,
    /// Nothing known yet, or the last check found nothing new.
    Inactivo,
    Buscando,
    /// The last check failed. The text is for the user.
    Fallo(String),
    Disponible {
        version: String,
    },
    /// Downloading (with a percentage when the size is known), then
    /// installing.
    Instalando {
        version: String,
        porcentaje: Option<u8>,
    },
}

/// One row of the menu's update section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilaMenu {
    pub id: &'static str,
    pub texto: String,
    pub activa: bool,
}

fn fila(id: &'static str, texto: impl Into<String>, activa: bool) -> FilaMenu {
    FilaMenu {
        id,
        texto: texto.into(),
        activa,
    }
}

/// The rows the menu shows for each state, in order.
pub fn filas_menu(e: &Estado) -> Vec<FilaMenu> {
    match e {
        Estado::Apagado => vec![fila(
            ID_BUSCAR,
            t("Actualizaciones: no disponibles en esta compilación"),
            false,
        )],
        Estado::Inactivo | Estado::Fallo(_) => {
            vec![fila(ID_BUSCAR, t("Buscar actualizaciones ahora"), true)]
        }
        Estado::Buscando => vec![fila(ID_BUSCAR, t("Buscando actualizaciones…"), false)],
        Estado::Disponible { version } => vec![
            fila(
                ID_NOVEDADES,
                tf("Actualización disponible: v{}", &[version]),
                true,
            ),
            fila(ID_INSTALAR, t("Instalar y reiniciar…"), true),
        ],
        Estado::Instalando {
            version,
            porcentaje,
        } => vec![fila(
            ID_INSTALAR,
            texto_instalando(version, *porcentaje),
            false,
        )],
    }
}

fn texto_instalando(version: &str, porcentaje: Option<u8>) -> String {
    match porcentaje {
        Some(p) if p < 100 => tf("Descargando v{}… {} %", &[&version, &p]),
        Some(_) => tf("Instalando v{}…", &[&version]),
        None => tf("Descargando v{}…", &[&version]),
    }
}

/// The same rows as `vista` rows, for `Vista::poner_grupo(GRUPO, …)`: what
/// lets the panel's footer button resolve to `ID_INSTALAR`.
pub fn filas_vista(e: &Estado) -> Vec<FilaVista> {
    filas_menu(e)
        .into_iter()
        .map(|f| vista::accion(f.id, &f.texto, f.activa))
        .collect()
}

/// The panel footer's button (`Extras::actualizacion`): only while an update
/// is available or being installed.
pub fn accion_panel(e: &Estado) -> Option<AccionPanel> {
    let (titulo, habilitada) = match e {
        Estado::Disponible { version } => (tf("Instalar v{}", &[version]), true),
        Estado::Instalando {
            version,
            porcentaje,
        } => (texto_instalando(version, *porcentaje), false),
        _ => return None,
    };
    Some(AccionPanel {
        id: vista::opaco(ID_INSTALAR),
        titulo,
        detalle: None,
        bytes: None,
        consecuencia: None,
        admin: false,
        habilitada,
    })
}

/// The main menu's row while an update is available (`ID_AVISO`): the
/// update rows live in Ajustes › Actualizaciones, where nobody would see them.
pub fn texto_aviso(e: &Estado) -> Option<String> {
    match e {
        Estado::Disponible { version } => {
            Some(tf("Actualización disponible: v{} — Instalar…", &[version]))
        }
        _ => None,
    }
}

/// The release page of a version, for «Ver novedades».
pub fn url_novedades(version: &str) -> String {
    format!("{URL_RELEASES}/tag/v{}", version.trim_start_matches('v'))
}

/// The confirmation shown before installing. Nothing is installed without it.
pub fn texto_confirmacion(version: &str) -> String {
    tf(
        "Se descarga la versión {}, se comprueba su firma y se reinicia la app. \
         Si la firma no coincide, no se instala nada.\n\n\
         Si hay un análisis o una limpieza en curso, se cancela.",
        &[&version],
    )
}

/// Percentage of a download, when its size is known.
pub fn porcentaje(descargado: u64, total: Option<u64>) -> Option<u8> {
    let t = total.filter(|t| *t > 0)?;
    Some((descargado.min(t) * 100 / t) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_del_menu_solo_sale_con_una_version_disponible() {
        let v = || "0.2.0".to_string();
        assert!(
            texto_aviso(&Estado::Disponible { version: v() }).is_some_and(|t| t.contains("v0.2.0"))
        );
        for e in [
            Estado::Apagado,
            Estado::Inactivo,
            Estado::Buscando,
            Estado::Fallo("x".into()),
            Estado::Instalando {
                version: v(),
                porcentaje: Some(10),
            },
        ] {
            assert_eq!(texto_aviso(&e), None, "{e:?}");
        }
    }

    #[test]
    fn compara_numeros_no_texto() {
        assert!(es_mas_nueva("0.4.0", "0.4.1"));
        assert!(es_mas_nueva("0.4.1", "0.10.0"));
        assert!(es_mas_nueva("0.4.0", "0.10.0"));
        assert!(es_mas_nueva("0.9.9", "1.0.0"));
        assert!(!es_mas_nueva("0.10.0", "0.4.1"));
        assert!(!es_mas_nueva("0.4.1", "0.4.1"), "la misma no es nueva");
        assert!(!es_mas_nueva("0.4.1", "0.4.0"), "nunca hacia atrás");
    }

    #[test]
    fn una_prerelease_nunca_se_ofrece() {
        assert!(!es_mas_nueva("0.4.0", "0.5.0-beta.1"));
        assert!(!es_mas_nueva("0.4.0", "1.0.0-rc.1"));
        assert_eq!(version_ofrecible("0.5.0-beta"), None);
        assert_eq!(version_ofrecible("0.5.0-"), None);
    }

    #[test]
    fn desde_una_prerelease_su_version_final_es_nueva() {
        assert!(es_mas_nueva("0.5.0-beta.1", "0.5.0"));
        assert!(!es_mas_nueva("0.5.0-beta.1", "0.4.9"));
    }

    #[test]
    fn acepta_v_y_metadatos_de_build() {
        assert!(es_mas_nueva("v0.4.0", "v0.4.1"));
        assert!(es_mas_nueva("0.4.0", " V0.4.1 "));
        assert_eq!(version_ofrecible("0.4.1+abc"), Some(Version(0, 4, 1)));
    }

    #[test]
    fn lo_ilegible_no_es_nuevo() {
        for malo in [
            "", "v", "1", "1.2", "1.2.3.4", "1..3", "a.b.c", "1.2.x", "-1.2.3",
        ] {
            assert!(!es_mas_nueva("0.1.0", malo), "{malo:?}");
            assert!(!es_mas_nueva(malo, "9.9.9"), "actual {malo:?}");
        }
    }

    #[test]
    fn la_primera_comprobacion_espera_un_minuto() {
        assert!(!toca_comprobar(true, Duration::from_secs(59), None));
        assert!(toca_comprobar(true, RETRASO_INICIAL, None));
    }

    #[test]
    fn sin_el_ajuste_nunca_se_comprueba_sola() {
        assert!(!toca_comprobar(false, Duration::from_secs(3600), None));
        let vieja = Ultima {
            hace: CADA * 3,
            fallo: false,
        };
        assert!(!toca_comprobar(false, CADA * 3, Some(vieja)));
    }

    #[test]
    fn despues_una_vez_al_dia() {
        let arrancada = CADA * 2;
        let u = |horas: u64, fallo| {
            Some(Ultima {
                hace: Duration::from_secs(horas * 3600),
                fallo,
            })
        };
        assert!(!toca_comprobar(true, arrancada, u(23, false)));
        assert!(toca_comprobar(true, arrancada, u(24, false)));
        assert!(!toca_comprobar(true, arrancada, u(0, true)));
        assert!(
            toca_comprobar(true, arrancada, u(1, true)),
            "tras un fallo, una hora"
        );
    }

    #[test]
    fn sin_clave_publica_el_actualizador_esta_apagado() {
        use serde_json::json;
        let endpoint = "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/latest/download/latest.json";
        assert!(!clave_configurada(None));
        assert!(!clave_configurada(Some(&json!({"endpoints": [endpoint]}))));
        assert!(!clave_configurada(Some(
            &json!({"pubkey": "", "endpoints": [endpoint]})
        )));
        assert!(!clave_configurada(Some(
            &json!({"pubkey": "   ", "endpoints": [endpoint]})
        )));
        assert!(!clave_configurada(Some(
            &json!({"pubkey": "no es base64!", "endpoints": [endpoint]})
        )));
        assert!(!clave_configurada(Some(
            &json!({"pubkey": "QUJD", "endpoints": []})
        )));
        assert!(clave_configurada(Some(
            &json!({"pubkey": "QUJD", "endpoints": [endpoint]})
        )));
    }

    #[test]
    fn la_configuracion_del_repo_deja_el_actualizador_apagado_hasta_poner_la_clave() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        let updater = conf.pointer("/plugins/updater");
        assert!(
            updater.is_some(),
            "el plugin necesita su sección para arrancar"
        );
        let clave = updater
            .and_then(|u| u.get("pubkey"))
            .and_then(|c| c.as_str())
            .unwrap_or_default();
        // Once the real public key is filled in, this flips: the test then
        // checks that the key is well formed.
        assert_eq!(clave_configurada(updater), !clave.trim().is_empty());
        assert_eq!(
            updater
                .and_then(|u| u.pointer("/endpoints/0"))
                .and_then(|e| e.as_str()),
            Some(
                "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/latest/download/latest.json"
            )
        );
    }

    #[test]
    fn el_menu_en_cada_estado() {
        let ids = |e: &Estado| filas_menu(e).iter().map(|f| f.id).collect::<Vec<_>>();
        assert_eq!(ids(&Estado::Apagado), [ID_BUSCAR]);
        assert!(!filas_menu(&Estado::Apagado)[0].activa);
        assert_eq!(
            filas_menu(&Estado::Inactivo)[0].texto,
            "Buscar actualizaciones ahora"
        );
        assert!(filas_menu(&Estado::Fallo("x".into()))[0].activa);
        assert!(!filas_menu(&Estado::Buscando)[0].activa);
        let d = filas_menu(&Estado::Disponible {
            version: "0.4.1".into(),
        });
        assert_eq!(d[0].texto, "Actualización disponible: v0.4.1");
        assert_eq!(
            (d[1].id, d[1].texto.as_str()),
            (ID_INSTALAR, "Instalar y reiniciar…")
        );
        let i = filas_menu(&Estado::Instalando {
            version: "0.4.1".into(),
            porcentaje: Some(40),
        });
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].texto, "Descargando v0.4.1… 40 %");
        assert!(!i[0].activa, "no se instala dos veces");
    }

    #[test]
    fn el_panel_solo_ofrece_instalar_lo_disponible() {
        assert_eq!(accion_panel(&Estado::Inactivo), None);
        assert_eq!(accion_panel(&Estado::Apagado), None);
        assert_eq!(accion_panel(&Estado::Buscando), None);
        let a = accion_panel(&Estado::Disponible {
            version: "0.4.1".into(),
        })
        .unwrap();
        assert_eq!(a.id, vista::opaco(ID_INSTALAR));
        assert_eq!(a.titulo, "Instalar v0.4.1");
        assert!(a.habilitada);
        let b = accion_panel(&Estado::Instalando {
            version: "0.4.1".into(),
            porcentaje: Some(100),
        })
        .unwrap();
        assert_eq!(b.titulo, "Instalando v0.4.1…");
        assert!(!b.habilitada);
    }

    #[test]
    fn el_boton_del_panel_se_resuelve_solo_mientras_hay_version() {
        let foto = |e: &Estado| {
            let mut f = vista::Foto::default();
            f.grupos.insert(
                GRUPO.into(),
                vista::GrupoVista {
                    filas: filas_vista(e),
                    ..vista::GrupoVista::default()
                },
            );
            f
        };
        let token = vista::opaco(ID_INSTALAR);
        let disponible = Estado::Disponible {
            version: "0.4.1".into(),
        };
        assert_eq!(
            vista::resolver(&foto(&disponible), &token).as_deref(),
            Some(ID_INSTALAR)
        );
        let instalando = Estado::Instalando {
            version: "0.4.1".into(),
            porcentaje: None,
        };
        assert_eq!(vista::resolver(&foto(&instalando), &token), None);
        assert_eq!(vista::resolver(&foto(&Estado::Inactivo), &token), None);
    }

    #[test]
    fn novedades_y_porcentaje() {
        assert_eq!(
            url_novedades("0.4.1"),
            "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/tag/v0.4.1"
        );
        assert_eq!(url_novedades("v0.4.1"), url_novedades("0.4.1"));
        assert_eq!(porcentaje(50, Some(200)), Some(25));
        assert_eq!(porcentaje(300, Some(200)), Some(100));
        assert_eq!(porcentaje(5, None), None);
        assert_eq!(porcentaje(5, Some(0)), None);
    }
}
