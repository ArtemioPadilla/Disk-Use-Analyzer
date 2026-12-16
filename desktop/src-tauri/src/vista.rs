//! What the menu offers right now, kept apart from the menu itself.
//!
//! Every part of the app that fills a submenu (the cleanups, the swap, the
//! scan) also writes its rows here. Two things read it: the panel, which shows
//! the same rows as buttons, and `ids_vigentes`, the closed set of ids the
//! panel may send back. A button in the panel can only do what the menu could
//! do at that moment, because both come from the same rows.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

use crate::textos::t;

/// A clickable row: a menu id and how to show it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AccionVista {
    pub id: String,
    pub titulo: String,
    /// What the menu shows on the right, usually a size.
    pub detalle: Option<String>,
    pub bytes: Option<u64>,
    /// `regenera`, `redescarga` or `permanente`, for cleanups.
    pub consecuencia: Option<String>,
    pub admin: bool,
    pub habilitada: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilaVista {
    Texto(String),
    Accion(AccionVista),
    Separador,
}

/// One submenu as the menu shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrupoVista {
    pub titulo: String,
    pub resumen: Option<String>,
    pub filas: Vec<FilaVista>,
}

/// The scan or cleanup in progress, as the status rows say it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnalisisVista {
    pub analizando: bool,
    pub titulo: String,
    pub detalle: Option<String>,
}

/// A cleanup running: its line and how far it got.
#[derive(Debug, Clone, PartialEq)]
pub struct LimpiezaEnCurso {
    pub texto: String,
    pub fraccion: Option<f64>,
}

/// A copy of everything, taken at once.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Foto {
    pub grupos: BTreeMap<String, GrupoVista>,
    pub analisis: AnalisisVista,
    pub limpieza: Option<LimpiezaEnCurso>,
    pub desglose: Vec<String>,
}

#[derive(Default)]
pub struct Vista {
    foto: Mutex<Foto>,
}

/// The ids of the groups the app writes.
pub mod grupo {
    pub const SEGURO: &str = "seguro";
    pub const SWAP: &str = "swap";
    pub const ANALISIS: &str = "analisis";
    pub const PIE: &str = "pie";
    pub const PROYECTOS: &str = "proyectos";
    pub const WORKTREES: &str = "worktrees";
    pub const AMBIENTES: &str = "ambientes";
    pub const VOLUMENES: &str = "volumenes";
    /// What the Actividad, Memoria and CPU tabs offer: show an app in
    /// Finder, close an app, open Activity Monitor on its tab.
    pub const PROCESOS: &str = "procesos";
    /// The welcome's actions, while it is shown (B9).
    pub const PRIMERA_VEZ: &str = "primera_vez";
}

impl Vista {
    pub fn poner_grupo(&self, id: &str, g: GrupoVista) {
        self.foto.lock().unwrap().grupos.insert(id.to_string(), g);
    }

    pub fn poner_analisis(&self, a: AnalisisVista) {
        self.foto.lock().unwrap().analisis = a;
    }

    /// Changes only the status line of the scan.
    pub fn poner_estado_analisis(&self, titulo: &str, detalle: Option<&str>) {
        let mut f = self.foto.lock().unwrap();
        f.analisis.titulo = titulo.to_string();
        f.analisis.detalle = detalle.map(str::to_string);
    }

    pub fn poner_limpieza(&self, l: Option<LimpiezaEnCurso>) {
        self.foto.lock().unwrap().limpieza = l;
    }

    pub fn poner_desglose(&self, filas: Vec<String>) {
        self.foto.lock().unwrap().desglose = filas;
    }

    pub fn foto(&self) -> Foto {
        self.foto.lock().unwrap().clone()
    }

    pub fn ids_vigentes(&self) -> HashSet<String> {
        ids_vigentes(&self.foto.lock().unwrap())
    }
}

/// Every id the menu offers now and can be clicked. Disabled rows and text
/// rows are left out: what the menu would not do, the panel may not ask.
pub fn ids_vigentes(f: &Foto) -> HashSet<String> {
    f.grupos
        .values()
        .flat_map(|g| g.filas.iter())
        .filter_map(|fila| match fila {
            FilaVista::Accion(a) if a.habilitada => Some(a.id.clone()),
            _ => None,
        })
        .collect()
}

/// The id the panel sees for a menu id: a hash, so a menu id that carries a
/// path (an app's location, a project) never reaches the webview. FNV-1a, 64
/// bits: stable across runs, and collisions among a few hundred ids are not a
/// practical concern; `resolver` would refuse an ambiguous token anyway.
pub fn opaco(id: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("m{h:016x}")
}

/// The menu id behind a panel token, only if it is offered right now.
pub fn resolver(f: &Foto, token: &str) -> Option<String> {
    let mut encontrados = ids_vigentes(f).into_iter().filter(|id| opaco(id) == token);
    let id = encontrados.next()?;
    encontrados.next().is_none().then_some(id)
}

/// Splits a menu text "Título…\t12 GB" into title and detail. The trailing
/// ellipsis says "this opens a dialog" in a menu; a button says it by itself.
pub fn partir_texto(texto: &str) -> (String, Option<String>) {
    let (titulo, detalle) = match texto.split_once('\t') {
        Some((t, d)) => (t, Some(d.trim().to_string()).filter(|d| !d.is_empty())),
        None => (texto, None),
    };
    let titulo = titulo
        .trim()
        .trim_end_matches('…')
        .trim_end_matches(t(" (pide contraseña)"))
        .trim_end_matches('…')
        .trim()
        .to_string();
    (titulo, detalle)
}

/// A plain action row from a menu text.
pub fn accion(id: &str, texto: &str, habilitada: bool) -> FilaVista {
    let (titulo, detalle) = partir_texto(texto);
    FilaVista::Accion(AccionVista {
        id: id.to_string(),
        titulo,
        detalle,
        habilitada,
        ..AccionVista::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grupo(filas: Vec<FilaVista>) -> GrupoVista {
        GrupoVista {
            filas,
            ..GrupoVista::default()
        }
    }

    #[test]
    fn solo_se_aceptan_las_acciones_habilitadas_que_el_menu_tiene_ahora() {
        let v = Vista::default();
        v.poner_grupo(
            "caches",
            grupo(vec![
                FilaVista::Texto("Vuelve sola".into()),
                accion("liberar:npm", "npm…\t1,2 GB", true),
                accion("liberar:pip", "pip…\t1 GB", false),
                FilaVista::Separador,
            ]),
        );
        v.poner_grupo(
            grupo::SWAP,
            grupo(vec![accion("cerrar:Editor", "Cerrar Editor…", true)]),
        );
        let ids = v.ids_vigentes();
        assert!(ids.contains("liberar:npm"));
        assert!(ids.contains("cerrar:Editor"));
        assert!(!ids.contains("liberar:pip"), "deshabilitada");
        assert!(!ids.contains("Vuelve sola"));
        // A group rewritten without a row takes the id away.
        v.poner_grupo("caches", grupo(vec![]));
        assert!(!v.ids_vigentes().contains("liberar:npm"));
    }

    #[test]
    fn el_panel_ve_tokens_y_solo_se_resuelven_los_vigentes() {
        let v = Vista::default();
        let con_ruta = "ver_app:app:/Applications/Editor.app";
        v.poner_grupo(
            "tuyo",
            grupo(vec![
                accion(con_ruta, "Mostrar en Finder", true),
                accion("liberar:pip", "pip", false),
            ]),
        );
        let t = opaco(con_ruta);
        assert!(!t.contains('/'));
        assert_eq!(opaco(con_ruta), t, "estable");
        assert_eq!(resolver(&v.foto(), &t).as_deref(), Some(con_ruta));
        assert_eq!(
            resolver(&v.foto(), &opaco("liberar:pip")),
            None,
            "deshabilitada"
        );
        assert_eq!(
            resolver(&v.foto(), con_ruta),
            None,
            "el id real no vale como token"
        );
        assert_eq!(resolver(&v.foto(), &opaco("liberar:inventada")), None);
    }

    #[test]
    fn el_texto_del_menu_se_parte_en_titulo_y_cifra() {
        assert_eq!(
            partir_texto("Liberar lo seguro…\t12 GB"),
            ("Liberar lo seguro".into(), Some("12 GB".into()))
        );
        assert_eq!(
            partir_texto("Simuladores (pide contraseña)…\t3 GB"),
            ("Simuladores".into(), Some("3 GB".into()))
        );
        assert_eq!(
            partir_texto("Abrir en Finder"),
            ("Abrir en Finder".into(), None)
        );
        assert_eq!(partir_texto("Docker\t"), ("Docker".into(), None));
    }
}
