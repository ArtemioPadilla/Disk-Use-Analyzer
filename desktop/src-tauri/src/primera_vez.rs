//! B9: the first run. The panel opens by itself with a five-step welcome in
//! place of the tabs (`PrimeraVez.tsx`), and "Ajustes › Secciones" chooses
//! what the panel and the menu show. Everything here is pure: lib.rs applies
//! it.

use crate::ajustes::Secciones;
use crate::estado_panel::{id_panel, Actualizaciones, Preset, PrimeraVezPanel};
use crate::muestreo::Pestana;
use crate::textos::t;

/// Opens System Settings › Privacy › Full Disk Access (`liberar::externo_de`).
pub const ID_ACCESO_TOTAL: &str = "externo:acceso_total";
pub const ID_NOTIFICACIONES: &str = "permiso:notificaciones";
pub const ID_ACTUALIZAR_SI: &str = "actualizaciones:si";
pub const ID_ACTUALIZAR_NO: &str = "actualizaciones:no";
pub const ID_TERMINAR: &str = "primera_vez:terminar";
/// Prefix of the presets' ids: `preset:<id>`.
pub const PREFIJO_PRESET: &str = "preset:";
/// Prefix of the Ajustes › Secciones check items: `secciones:<clave>`.
pub const PREFIJO_SECCION: &str = "secciones:";

/// The presets of the last step, in order: (id, title, description). The
/// texts are translation keys: `panel` and `ids` translate them.
pub const PRESETS: [(&str, &str, &str); 4] = [
    (
        "disco",
        "Solo disco",
        "El anillo, la limpieza y los volúmenes.",
    ),
    (
        "disco_memoria",
        "Disco y memoria",
        "Añade la actividad y la pestaña Memoria.",
    ),
    (
        "desarrollador",
        "Desarrollador",
        "Actividad, memoria, CPU, proyectos, worktrees y ambientes.",
    ),
    (
        "completo",
        "Completo",
        "Todo: también las pestañas Red y Sistema.",
    ),
];

/// What a preset turns on. None: not a preset.
pub fn preset(id: &str) -> Option<Secciones> {
    let (actividad, memoria, cpu, red, sistema, desarrollo) = match id {
        "disco" => (false, false, false, false, false, false),
        "disco_memoria" => (true, true, false, false, false, false),
        "desarrollador" => (true, true, true, false, false, true),
        "completo" => (true, true, true, true, true, true),
        _ => return None,
    };
    Some(Secciones {
        actividad,
        memoria,
        cpu,
        red,
        sistema,
        desarrollo,
    })
}

/// The panel's tabs: Disco always first.
pub fn pestanas(s: &Secciones) -> Vec<Pestana> {
    let mut v = vec![Pestana::Disco];
    v.extend(
        [
            (s.actividad, Pestana::Actividad),
            (s.memoria, Pestana::Memoria),
            (s.cpu, Pestana::Cpu),
            (s.red, Pestana::Red),
            (s.sistema, Pestana::Sistema),
        ]
        .into_iter()
        .filter_map(|(si, p)| si.then_some(p)),
    );
    v
}

/// The check items of Ajustes › Secciones: (key, text). The text is a
/// translation key.
pub const SECCIONES: [(&str, &str); 6] = [
    ("actividad", "Pestaña Actividad"),
    ("memoria", "Pestaña Memoria"),
    ("cpu", "Pestaña CPU"),
    ("red", "Pestaña Red"),
    ("sistema", "Pestaña Sistema"),
    ("desarrollo", "Desarrollo (proyectos, worktrees, ambientes)"),
];

pub fn seccion(s: &Secciones, clave: &str) -> Option<bool> {
    Some(match clave {
        "actividad" => s.actividad,
        "memoria" => s.memoria,
        "cpu" => s.cpu,
        "red" => s.red,
        "sistema" => s.sistema,
        "desarrollo" => s.desarrollo,
        _ => return None,
    })
}

pub fn poner_seccion(s: &mut Secciones, clave: &str, si: bool) -> bool {
    let campo = match clave {
        "actividad" => &mut s.actividad,
        "memoria" => &mut s.memoria,
        "cpu" => &mut s.cpu,
        "red" => &mut s.red,
        "sistema" => &mut s.sistema,
        "desarrollo" => &mut s.desarrollo,
        _ => return false,
    };
    *campo = si;
    true
}

/// Every menu id the welcome may send, with a label: lib.rs offers them as a
/// menu group so the panel's tokens resolve to them and to nothing else.
pub fn ids() -> Vec<(String, &'static str)> {
    let mut v = vec![
        (
            ID_ACCESO_TOTAL.to_string(),
            t("Abrir Acceso total al disco"),
        ),
        (ID_NOTIFICACIONES.to_string(), t("Permitir avisos")),
        (ID_ACTUALIZAR_SI.to_string(), t("Buscar actualizaciones")),
        (ID_ACTUALIZAR_NO.to_string(), t("No buscar actualizaciones")),
        (ID_TERMINAR.to_string(), t("Terminar")),
    ];
    v.extend(
        PRESETS
            .iter()
            .map(|&(id, titulo, _)| (format!("{PREFIJO_PRESET}{id}"), t(titulo))),
    );
    v
}

/// The welcome as the panel gets it: tokens, never menu ids.
pub fn panel(acceso_total: bool, actualizaciones_activas: bool) -> PrimeraVezPanel {
    PrimeraVezPanel {
        acceso_total,
        abrir_acceso_total: id_panel(ID_ACCESO_TOTAL),
        notificaciones: id_panel(ID_NOTIFICACIONES),
        actualizaciones: Actualizaciones {
            activar: id_panel(ID_ACTUALIZAR_SI),
            desactivar: id_panel(ID_ACTUALIZAR_NO),
            activas: actualizaciones_activas,
        },
        presets: PRESETS
            .iter()
            .map(|&(id, titulo, descripcion)| Preset {
                id: id_panel(&format!("{PREFIJO_PRESET}{id}")),
                titulo: t(titulo).to_string(),
                descripcion: t(descripcion).to_string(),
            })
            .collect(),
        terminar: id_panel(ID_TERMINAR),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ajustes::Ajustes;

    #[test]
    fn los_textos_de_las_tablas_tienen_su_ingles() {
        for (id, titulo, descripcion) in PRESETS {
            assert!(crate::textos::tiene_ingles(titulo), "{id}");
            assert!(crate::textos::tiene_ingles(descripcion), "{id}");
        }
        for (clave, texto) in SECCIONES {
            assert!(crate::textos::tiene_ingles(texto), "{clave}");
        }
    }

    #[test]
    fn cada_preset_da_sus_secciones() {
        let d = preset("disco").unwrap();
        assert_eq!(pestanas(&d), vec![Pestana::Disco]);
        assert!(!d.desarrollo);
        let m = preset("disco_memoria").unwrap();
        assert_eq!(
            pestanas(&m),
            vec![Pestana::Disco, Pestana::Actividad, Pestana::Memoria]
        );
        assert!(!m.desarrollo);
        let t = preset("desarrollador").unwrap();
        assert_eq!(
            pestanas(&t),
            vec![
                Pestana::Disco,
                Pestana::Actividad,
                Pestana::Memoria,
                Pestana::Cpu
            ],
            "como antes de Red y Sistema"
        );
        assert!(t.desarrollo);
        let c = preset("completo").unwrap();
        assert_eq!(
            pestanas(&c),
            vec![
                Pestana::Disco,
                Pestana::Actividad,
                Pestana::Memoria,
                Pestana::Cpu,
                Pestana::Red,
                Pestana::Sistema
            ]
        );
        assert_eq!(c, Secciones::default(), "completo es todo encendido");
        assert_eq!(preset("otro"), None);
    }

    #[test]
    fn el_marcador_evita_repetir_y_un_fichero_viejo_no_la_ve() {
        // No file at all: a new user.
        assert!(!Ajustes::default().primera_vez_hecha);
        // A file from before B9: someone who already uses the app.
        let viejo: Ajustes = serde_json::from_str(r#"{"etiqueta":"Gb"}"#).unwrap();
        assert!(viejo.primera_vez_hecha);
        // Finished once: saved, and not shown again.
        let a = Ajustes {
            primera_vez_hecha: true,
            ..Ajustes::default()
        };
        let leido: Ajustes = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert!(leido.primera_vez_hecha);
    }

    #[test]
    fn cerrar_a_mitad_deja_todo_a_la_vista() {
        // Nothing chosen: what the app showed before B9.
        let s = Ajustes::default().secciones;
        assert_eq!(pestanas(&s).len(), 6);
        assert!(pestanas(&s).contains(&Pestana::Red));
        assert!(pestanas(&s).contains(&Pestana::Sistema));
        assert!(s.desarrollo);
    }

    #[test]
    fn las_casillas_leen_y_escriben_cada_seccion() {
        let mut s = Secciones::default();
        for (clave, _) in SECCIONES {
            assert!(poner_seccion(&mut s, clave, false));
            assert_eq!(seccion(&s, clave), Some(false));
        }
        assert!(!poner_seccion(&mut s, "otra", true));
        assert_eq!(pestanas(&s), vec![Pestana::Disco]);
    }

    #[test]
    fn el_panel_solo_recibe_fichas() {
        let p = panel(false, true);
        let json = serde_json::to_string(&p).unwrap();
        for (id, _) in ids() {
            assert!(!json.contains(&id), "{id} reached the panel");
        }
        assert_eq!(p.presets.len(), PRESETS.len());
        assert_eq!(p.terminar, id_panel(ID_TERMINAR));
    }
}
