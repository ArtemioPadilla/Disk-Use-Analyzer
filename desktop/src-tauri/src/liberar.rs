//! The cleanups in the menu: each category's submenu and "Liberar lo seguro".
//!
//! The list comes from the engine (`disk_analyzer.py --limpieza-rapida`), so
//! every command was built by `analyzer/comandos.py` and passed the deletion
//! gate. Nothing here builds a deletion command: this module only shows what
//! the engine offers, asks, runs it, and measures what it actually freed.
//!
//! Three consequences reach the menu: what comes back by itself (caches, logs,
//! build products), Docker images, which have to be downloaded again, and the
//! Trash. The last two go under their own heading and are never part of "free
//! everything".

use std::os::unix::fs::MetadataExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::menu::{IsMenuItem, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::ajustes::Ajustes;
use crate::analisis::Motor;
use crate::categorias::{tamano, Categoria};
use crate::disk;
use crate::menu_nativo;
use crate::seguro::{self, Casilla};
use crate::textos::{t, tf};
use crate::vista::{self, AccionVista, FilaVista, GrupoVista, LimpiezaEnCurso, Vista};

/// Prefix of the menu ids that run a cleanup.
pub const PREFIJO: &str = "liberar:";
/// Prefix of the menu ids that open a page of the full analyzer.
pub const PREFIJO_ANALIZADOR: &str = "ir:";
/// Prefix of the menu ids that open something outside the app.
pub const PREFIJO_EXTERNO: &str = "externo:";
/// Menu id suffix of "everything safe", from any category.
pub const TODO: &str = "todo";
/// Menu id suffix of "the projects nobody has touched for a while".
const PROYECTOS_OLVIDADOS: &str = "proyectos_olvidados";
const CATEGORIA_PROYECTOS: &str = "proyectos";
/// Menu id suffix of "the worktrees that lose nothing".
const WORKTREES_LIMPIOS: &str = "worktrees_limpios";
const CATEGORIA_WORKTREES: &str = "worktrees";
const CATEGORIA_AMBIENTES: &str = "ambientes";
const CATEGORIA_DOCKER_DETALLE: &str = "docker_detalle";
const CATEGORIA_APPS: &str = "apps";
const CATEGORIA_ARCHIVOS: &str = "archivos";
/// How many apps the submenu names.
const APPS_EN_MENU: usize = 8;
/// How many images and volumes the submenu names; the rest are small.
const DOCKER_EN_MENU: usize = 8;
/// Menu id suffix of "all the caches".
const TODAS_CACHES: &str = "caches";

const EXTERNO_CACHES: &str = "caches";
const EXTERNO_DESCARGAS: &str = "descargas";
const EXTERNO_ALMACENAMIENTO: &str = "almacenamiento";
const EXTERNO_MONITOR: &str = "monitor";
const EXTERNO_DOCKER: &str = "docker";
/// System Settings › Privacy › Full Disk Access (the welcome, B9).
const EXTERNO_ACCESO_TOTAL: &str = "acceso_total";

/// Prefix of the menu ids that show an app in Finder.
pub const PREFIJO_VER_APP: &str = "ver_app:";
/// Prefix of the menu ids that ask an app to quit.
pub const PREFIJO_CERRAR: &str = "cerrar:";

// Section titles: `menu_nativo::TITULOS` draws them in bold.
fn titulo_descarga() -> String {
    t("Hay que volver a descargar").into()
}

fn titulo_desglose() -> String {
    t("De qué está hecho").into()
}

fn titulo_apps() -> String {
    t("Apps con sus datos").into()
}

const REGENERA: &str = "regenera";
const REDESCARGA: &str = "redescarga";
const PERMANENTE: &str = "permanente";

/// One cleanup the engine offers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Limpieza {
    pub id: String,
    pub titulo: String,
    pub descripcion: String,
    pub space: u64,
    pub consecuencia: String,
    pub categoria: String,
    pub command: String,
    /// Days since the project was touched, for what comes from a project.
    #[serde(default)]
    pub dias: Option<u64>,
    /// Why it is not offered, when it has no command.
    #[serde(default)]
    pub motivo: String,
    /// The analyzer's page for it, when it has one.
    #[serde(default)]
    pub destino: String,
    /// It needs macOS's administrator dialog.
    #[serde(default)]
    pub requiere_admin: bool,
}

impl Limpieza {
    fn es_permanente(&self) -> bool {
        self.consecuencia == PERMANENTE
    }

    fn esta_en(&self, c: Categoria) -> bool {
        self.categoria == clave(c)
    }

    fn esta_en_proyectos(&self) -> bool {
        self.categoria == CATEGORIA_PROYECTOS
    }

    fn esta_en_worktrees(&self) -> bool {
        self.categoria == CATEGORIA_WORKTREES
    }
}

/// Parses the engine's output. Anything the menu may not offer is dropped here
/// too: the engine already filters, but this is the last place a list of files
/// or a command touching Docker's volumes could slip into the menu, so it
/// checks again rather than trust the other side.
pub fn leer(json: &str) -> Result<Vec<Limpieza>, String> {
    let todas: Vec<Limpieza> =
        serde_json::from_str(json).map_err(|e| format!("respuesta del motor ilegible: {e}"))?;
    Ok(todas
        .into_iter()
        .filter(|l| {
            [REGENERA, REDESCARGA, PERMANENTE].contains(&l.consecuencia.as_str())
                && !l.command.trim().is_empty()
                && !(l.categoria == "docker" && l.command.contains("volume"))
        })
        .collect())
}

/// Asks the engine about projects or worktrees (`--proyectos`, `--worktrees`).
/// It walks the usual project folders and measures what it finds, so it takes a
/// while: call it off the main thread. Rows without a command stay in the list,
/// to say they exist.
pub fn medir_desarrollo(motor: &Motor, modo: &str) -> Result<Vec<Limpieza>, String> {
    let salida = Command::new(motor.python())
        .current_dir(motor.cwd())
        .arg(motor.script())
        .arg(modo)
        .args(["--idioma", crate::textos::actual().codigo()])
        .env("PATH", path_con_herramientas())
        .env(
            "DISK_ANALYZER_ACCESO_TOTAL",
            if crate::analisis::hay_acceso_total_al_disco() {
                "1"
            } else {
                "0"
            },
        )
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("no se pudo lanzar el motor: {e}"))?;
    if !salida.status.success() {
        return Err(ultima_linea(&salida.stderr).unwrap_or_else(|| "el motor falló".into()));
    }
    serde_json::from_slice(&salida.stdout).map_err(|e| format!("respuesta ilegible: {e}"))
}

/// Asks the engine what can be freed. Takes about ten seconds: it measures
/// the known cache folders, not the whole disk.
pub fn medir(motor: &Motor) -> Result<Vec<Limpieza>, String> {
    let salida = Command::new(motor.python())
        .current_dir(motor.cwd())
        .arg(motor.script())
        .arg("--limpieza-rapida")
        .args(["--idioma", crate::textos::actual().codigo()])
        .env("PATH", path_con_herramientas())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("no se pudo lanzar el motor: {e}"))?;
    if !salida.status.success() {
        return Err(ultima_linea(&salida.stderr).unwrap_or_else(|| "el motor falló".into()));
    }
    leer(&String::from_utf8_lossy(&salida.stdout))
}

/// How the engine names a category.
fn clave(c: Categoria) -> &'static str {
    match c {
        Categoria::Docker => "docker",
        Categoria::Caches => "caches",
        Categoria::Tuyo => "tuyo",
        Categoria::Resto => "resto",
    }
}

/// One row of a submenu.
#[derive(Debug, Clone, PartialEq)]
pub enum Fila {
    /// Not clickable: a section title or a note.
    Texto(String),
    /// A clickable line; `id` is the whole menu id.
    Accion {
        id: String,
        texto: String,
    },
    Separador,
}

fn accion(id: String, texto: impl Into<String>) -> Fila {
    Fila::Accion {
        id,
        texto: texto.into(),
    }
}

fn limpieza(l: &Limpieza) -> Fila {
    let aviso = if l.requiere_admin {
        t(" (pide contraseña)")
    } else {
        ""
    };
    accion(
        format!("{PREFIJO}{}", l.id),
        format!("{}{aviso}…\t{}", l.titulo, tamano(l.space)),
    )
}

fn analizador(destino: &str, texto: &str) -> Fila {
    accion(format!("{PREFIJO_ANALIZADOR}{destino}"), texto)
}

fn externo(destino: &str, texto: &str) -> Fila {
    accion(format!("{PREFIJO_EXTERNO}{destino}"), texto)
}

/// A category's submenu. `aviso`, when there is one, takes the place of the
/// cleanups (still measuring, or the measure failed); the ways out stay.
pub fn filas(c: Categoria, lista: &[Limpieza], aviso: Option<&str>) -> Vec<Fila> {
    let propias: Vec<&Limpieza> = lista.iter().filter(|l| l.esta_en(c)).collect();
    let aviso = aviso.map(|a| Fila::Texto(a.to_string()));
    let mut out = Vec::new();
    match c {
        Categoria::Docker => {
            let (vuelve, descarga): (Vec<&&Limpieza>, Vec<&&Limpieza>) =
                propias.iter().partition(|l| l.consecuencia == REGENERA);
            if let Some(a) = aviso {
                out.push(a);
            } else if propias.is_empty() {
                out.push(Fila::Texto(
                    t("Nada que limpiar, o Docker está apagado").into(),
                ));
            }
            let detalle: Vec<&Limpieza> = lista
                .iter()
                .filter(|l| l.categoria == CATEGORIA_DOCKER_DETALLE)
                .collect();
            if detalle.is_empty() {
                out.push(externo(EXTERNO_DOCKER, t("Encender Docker")));
            }
            if !vuelve.is_empty() {
                out.push(Fila::Texto(t("Vuelve solo").into()));
                out.extend(vuelve.iter().map(|l| limpieza(l)));
            }
            if !descarga.is_empty() {
                if !vuelve.is_empty() {
                    out.push(Fila::Separador);
                }
                out.push(Fila::Texto(titulo_descarga()));
                out.extend(descarga.iter().map(|l| limpieza(l)));
                out.push(Fila::Texto(t("También borra contenedores parados").into()));
                out.push(Fila::Texto(t("Los volúmenes no se tocan").into()));
            }
            let (imagenes, volumenes): (Vec<&&Limpieza>, Vec<&&Limpieza>) =
                detalle.iter().partition(|l| l.consecuencia == REDESCARGA);
            if !imagenes.is_empty() {
                out.push(Fila::Separador);
                out.push(Fila::Texto(t("Imágenes").into()));
                for l in imagenes.iter().take(DOCKER_EN_MENU) {
                    if l.command.is_empty() {
                        out.push(Fila::Texto(format!("{}\t{}", l.titulo, tamano(l.space))));
                    } else {
                        out.push(limpieza(l));
                    }
                }
            }
            if !volumenes.is_empty() {
                out.push(Fila::Separador);
                out.push(Fila::Texto(
                    t("Volúmenes: guardan datos, no se tocan").into(),
                ));
                out.extend(
                    volumenes
                        .iter()
                        .take(DOCKER_EN_MENU)
                        .map(|l| Fila::Texto(format!("{}\t{}", l.titulo, tamano(l.space)))),
                );
            }
            out.push(Fila::Separador);
            out.push(analizador("/", t("Abrir analizador completo")));
        }
        Categoria::Caches => {
            let (vuelven, descarga): (Vec<&&Limpieza>, Vec<&&Limpieza>) =
                propias.iter().partition(|l| l.consecuencia == REGENERA);
            if let Some(a) = aviso {
                out.push(a);
            } else if propias.is_empty() {
                out.push(Fila::Texto(t("Nada que limpiar ahora mismo").into()));
            }
            if vuelven.len() > 1 {
                let total: u64 = vuelven.iter().map(|l| l.space).sum();
                out.push(accion(
                    format!("{PREFIJO}{TODAS_CACHES}"),
                    format!("{}\t{}", t("Limpiar todas…"), tamano(total)),
                ));
                out.push(Fila::Separador);
            }
            out.extend(vuelven.iter().map(|l| limpieza(l)));
            if !descarga.is_empty() {
                if !vuelven.is_empty() {
                    out.push(Fila::Separador);
                }
                out.push(Fila::Texto(titulo_descarga()));
                out.extend(descarga.iter().map(|l| limpieza(l)));
            }
            out.push(Fila::Separador);
            out.push(Fila::Texto(t("Lo demás no se limpia desde aquí").into()));
            out.push(externo(EXTERNO_CACHES, t("Abrir en Finder")));
        }
        Categoria::Tuyo => {
            out.push(Fila::Texto(t("No vuelve").into()));
            if let Some(a) = aviso {
                out.push(a);
            } else if propias.is_empty() {
                out.push(Fila::Texto(t("La papelera está casi vacía").into()));
            } else {
                out.extend(propias.iter().map(|l| limpieza(l)));
            }
            out.push(Fila::Separador);
            out.push(Fila::Texto(t("Revisar antes de borrar").into()));
            out.push(analizador("/files", t("Archivos más grandes")));
            out.push(analizador(
                "/files?path=/Downloads/&orden=antiguedad",
                t("Descargas más antiguas"),
            ));
            let mut grupos: Vec<&Limpieza> = lista
                .iter()
                .filter(|l| l.categoria == CATEGORIA_ARCHIVOS)
                .collect();
            grupos.sort_by_key(|l| std::cmp::Reverse(l.space));
            for g in grupos {
                out.push(accion(
                    format!("{PREFIJO_ANALIZADOR}{}", g.destino),
                    format!("{}\t{}", g.titulo, tamano(g.space)),
                ));
            }
            out.push(Fila::Texto(t("Se abren en el analizador").into()));
            out.push(Fila::Separador);
            out.push(externo(EXTERNO_DESCARGAS, t("Abrir Descargas en Finder")));
        }
        Categoria::Resto => {
            if let Some(a) = aviso {
                out.push(a);
            } else if propias.is_empty() {
                out.push(Fila::Texto(t("Nada que limpiar desde aquí").into()));
            } else {
                out.extend(propias.iter().map(|l| limpieza(l)));
            }
            out.push(Fila::Separador);
            let mut apps: Vec<&Limpieza> = lista
                .iter()
                .filter(|l| l.categoria == CATEGORIA_APPS)
                .collect();
            apps.sort_by_key(|l| std::cmp::Reverse(l.space));
            if !apps.is_empty() {
                out.push(Fila::Texto(titulo_apps()));
                out.extend(apps.iter().take(APPS_EN_MENU).map(|l| {
                    accion(
                        format!("{PREFIJO_VER_APP}{}", l.id),
                        format!("{}\t{}", l.titulo, tamano(l.space)),
                    )
                }));
                out.push(Fila::Separador);
            }
            out.push(analizador("/", t("Ver desglose en el analizador")));
            out.push(externo(
                EXTERNO_ALMACENAMIENTO,
                t("Abrir Almacenamiento de macOS"),
            ));
        }
    }
    out
}

/// Past this, a project counts as forgotten: long enough that reinstalling is
/// no bother, and short enough to catch what is really stale.
pub const DIAS_OLVIDADO: u64 = 30;
/// How many projects the submenu lists; the rest are one click away.
const PROYECTOS_EN_MENU: usize = 12;

fn olvidados(lista: &[Limpieza]) -> impl Iterator<Item = &Limpieza> {
    lista.iter().filter(|l| {
        l.esta_en_proyectos() && !l.command.is_empty() && l.dias.is_some_and(|d| d >= DIAS_OLVIDADO)
    })
}

/// The top-level row for projects.
pub fn fila_proyectos(lista: &[Limpieza]) -> String {
    let total: u64 = lista
        .iter()
        .filter(|l| l.esta_en_proyectos())
        .map(|l| l.space)
        .sum();
    format!("{}\t{}", t("Proyectos"), tamano(total))
}

/// The projects submenu: what has been forgotten for a while, the largest
/// ones, and how many are not offered and why.
pub fn filas_proyectos(lista: &[Limpieza], aviso: Option<&str>) -> Vec<Fila> {
    let mut out = Vec::new();
    if let Some(a) = aviso {
        out.push(Fila::Texto(a.to_string()));
    }
    let total_olvidado: u64 = olvidados(lista).map(|l| l.space).sum();
    if aviso.is_none() && total_olvidado > 0 {
        out.push(accion(
            format!("{PREFIJO}{PROYECTOS_OLVIDADOS}"),
            format!(
                "{}\t{}",
                tf("Limpiar sin tocar hace {} días…", &[&DIAS_OLVIDADO]),
                tamano(total_olvidado)
            ),
        ));
        out.push(Fila::Separador);
    }
    let mut ofrecibles: Vec<&Limpieza> = lista
        .iter()
        .filter(|l| l.esta_en_proyectos() && !l.command.is_empty())
        .collect();
    ofrecibles.sort_by_key(|l| std::cmp::Reverse(l.space));
    let total = ofrecibles.len();
    for l in ofrecibles.into_iter().take(PROYECTOS_EN_MENU) {
        let hace = l.dias.map(|d| format!(" ({d} d)")).unwrap_or_default();
        out.push(accion(
            format!("{PREFIJO}{}", l.id),
            format!("{}{hace}…\t{}", l.titulo, tamano(l.space)),
        ));
    }
    if aviso.is_none() && total == 0 {
        out.push(Fila::Texto(t("Nada que limpiar en tus proyectos").into()));
    }
    let sin_ofrecer = lista
        .iter()
        .filter(|l| l.esta_en_proyectos() && l.command.is_empty())
        .count();
    if sin_ofrecer > 0 {
        out.push(Fila::Texto(tf(
            "{} sin ofrecer: podrían no reconstruirse",
            &[&sin_ofrecer],
        )));
    }
    out.push(Fila::Separador);
    out.push(analizador("/projects", t("Ver todos en el analizador")));
    out
}

/// The top-level row for worktrees.
pub fn fila_worktrees(lista: &[Limpieza]) -> String {
    let (n, total) = lista
        .iter()
        .filter(|l| l.esta_en_worktrees())
        .fold((0, 0), |(n, t), l| (n + 1, t + l.space));
    format!("Worktrees ({n})\t{}", tamano(total))
}

/// The worktrees submenu: what can go because it loses nothing, and how many
/// stay and why.
pub fn filas_worktrees(lista: &[Limpieza], aviso: Option<&str>) -> Vec<Fila> {
    let mut out = Vec::new();
    if let Some(a) = aviso {
        out.push(Fila::Texto(a.to_string()));
    }
    let mut limpios: Vec<&Limpieza> = lista
        .iter()
        .filter(|l| l.esta_en_worktrees() && !l.command.is_empty())
        .collect();
    limpios.sort_by_key(|l| std::cmp::Reverse(l.space));
    if aviso.is_none() && limpios.len() > 1 {
        let total: u64 = limpios.iter().map(|l| l.space).sum();
        out.push(accion(
            format!("{PREFIJO}{WORKTREES_LIMPIOS}"),
            format!(
                "{}\t{}",
                tf("Quitar los {} que no pierden nada…", &[&limpios.len()]),
                tamano(total)
            ),
        ));
        out.push(Fila::Separador);
    }
    if aviso.is_none() && limpios.is_empty() {
        out.push(Fila::Texto(
            t("Ninguno se puede quitar sin perder algo").into(),
        ));
    }
    out.extend(limpios.iter().map(|l| limpieza(l)));
    let mut motivos: Vec<(String, usize)> = Vec::new();
    for l in lista
        .iter()
        .filter(|l| l.esta_en_worktrees() && l.command.is_empty())
    {
        match motivos.iter_mut().find(|(m, _)| *m == l.motivo) {
            Some((_, n)) => *n += 1,
            None => motivos.push((l.motivo.clone(), 1)),
        }
    }
    motivos.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    if !motivos.is_empty() {
        out.push(Fila::Separador);
        out.extend(
            motivos
                .into_iter()
                .map(|(m, n)| Fila::Texto(format!("{n}: {m}"))),
        );
    }
    out
}

/// The top-level row for environments.
pub fn fila_ambientes(lista: &[Limpieza]) -> String {
    let total: u64 = lista
        .iter()
        .filter(|l| l.categoria == CATEGORIA_AMBIENTES)
        .map(|l| l.space)
        .sum();
    format!("{}\t{}", t("Ambientes"), tamano(total))
}

/// The environments submenu: what conda can clean, then the rest to inform.
pub fn filas_ambientes(lista: &[Limpieza], aviso: Option<&str>) -> Vec<Fila> {
    let propias: Vec<&Limpieza> = lista
        .iter()
        .filter(|l| l.categoria == CATEGORIA_AMBIENTES)
        .collect();
    let (limpiables, informan): (Vec<&Limpieza>, Vec<&Limpieza>) =
        propias.iter().partition(|l| !l.command.is_empty());
    let mut out = Vec::new();
    if let Some(a) = aviso {
        out.push(Fila::Texto(a.to_string()));
    } else if propias.is_empty() {
        out.push(Fila::Texto(t("No se encontró ninguno").into()));
    }
    out.extend(limpiables.iter().map(|l| limpieza(l)));
    if !informan.is_empty() {
        if !limpiables.is_empty() {
            out.push(Fila::Separador);
        }
        out.push(Fila::Texto(t("Instalados").into()));
        out.extend(
            informan
                .iter()
                .map(|l| Fila::Texto(format!("{}\t{}", l.titulo, tamano(l.space)))),
        );
    }
    out
}

/// The swap submenu. Nothing can delete swap: it only shrinks when the app
/// holding it quits, or with a restart, and the last lines say so.
pub fn filas_swap(cerrables: &[(String, u64)]) -> Vec<Fila> {
    let mut out = vec![Fila::Texto(t("Lo retiene").into())];
    if cerrables.is_empty() {
        out.push(Fila::Texto(t("Ninguna app en especial").into()));
    }
    out.extend(cerrables.iter().map(|(app, bytes)| {
        accion(
            format!("{PREFIJO_CERRAR}{app}"),
            format!("{}\t{}", tf("Cerrar {}…", &[app]), tamano(*bytes)),
        )
    }));
    out.push(Fila::Separador);
    out.push(externo(
        &format!("{}memoria", crate::monitor::PREFIJO),
        t("Abrir Monitor de Actividad"),
    ));
    out.push(Fila::Texto(
        t("Si no baja al cerrar, solo se libera al reiniciar").into(),
    ));
    out
}

/// The same rows for the panel: each action keeps its menu id, and a cleanup
/// carries its size and consequence from the engine's list.
pub fn a_vista(filas: &[Fila], lista: &[Limpieza]) -> Vec<FilaVista> {
    filas
        .iter()
        .map(|f| match f {
            Fila::Texto(t) => FilaVista::Texto(t.clone()),
            Fila::Separador => FilaVista::Separador,
            Fila::Accion { id, texto } => {
                let (titulo, detalle) = vista::partir_texto(texto);
                let limpieza = id
                    .strip_prefix(PREFIJO)
                    .and_then(|que| lista.iter().find(|l| l.id == que));
                FilaVista::Accion(AccionVista {
                    id: id.clone(),
                    titulo,
                    detalle,
                    bytes: limpieza.map(|l| l.space),
                    consecuencia: limpieza.map(|l| l.consecuencia.clone()),
                    admin: limpieza.is_some_and(|l| l.requiere_admin),
                    habilitada: true,
                })
            }
        })
        .collect()
}

/// Replaces what a submenu shows.
pub fn poner_filas(app: &AppHandle, submenu: &Submenu<Wry>, filas: &[Fila]) {
    if let Ok(viejos) = submenu.items() {
        for v in viejos {
            let _ = submenu.remove(&v as &dyn IsMenuItem<Wry>);
        }
    }
    for f in filas {
        let _ = match f {
            Fila::Texto(t) => {
                MenuItem::new(app, t, false, None::<&str>).and_then(|i| submenu.append(&i))
            }
            Fila::Accion { id, texto } => MenuItem::with_id(app, id, texto, true, None::<&str>)
                .and_then(|i| submenu.append(&i)),
            Fila::Separador => PredefinedMenuItem::separator(app).and_then(|i| submenu.append(&i)),
        };
    }
}

/// "Liberar lo seguro" and what it adds up to. It runs what comes back by
/// itself, without a download behind it: never the Trash, never Docker.
fn seguras(lista: &[Limpieza]) -> impl Iterator<Item = &Limpieza> {
    lista.iter().filter(|l| {
        l.consecuencia == REGENERA
            && !l.requiere_admin
            && (l.esta_en(Categoria::Caches)
                || l.esta_en(Categoria::Resto)
                || l.esta_en(Categoria::Tuyo))
    })
}

/// E4.6: the check boxes of "Liberar lo seguro"'s dialog, one per rule it
/// would run. Nothing else gets one: not the Trash, not Docker, not what asks
/// for a password, which keeps its own row and its own confirmation.
pub fn casillas_seguro(lista: &[Limpieza], excluidas: &[String]) -> Vec<Casilla> {
    seguro::casillas(
        seguras(lista).map(|l| (l.id.as_str(), l.titulo.as_str(), l.space)),
        excluidas,
    )
}

/// What runs after the dialog: the engine's safe rules whose id was checked.
/// An id the engine does not offer as safe right now runs nothing.
pub fn elegir_seguras(lista: &[Limpieza], ids: &[String]) -> Vec<Limpieza> {
    seguras(lista)
        .filter(|l| ids.contains(&l.id))
        .cloned()
        .collect()
}

/// Title, text and button of "Liberar lo seguro"'s dialog. What each rule
/// takes goes beside its check box, not in the text.
pub fn confirmacion_seguro() -> Confirmacion {
    Confirmacion {
        titulo: t("¿Qué quieres liberar?").into(),
        mensaje: format!(
            "{}\n\n{}\n\n{}",
            t(
                "Son datos que las apps vuelven a crear solas cuando los necesitan: \
               como mucho, la próxima vez que abras una app o compiles irá un poco más lento.",
            ),
            t("Lo que desmarques empezará desmarcado la próxima vez."),
            t("La cifra es una estimación; al terminar verás lo que se liberó de verdad.")
        ),
        boton: t("Liberar").into(),
        permanente: false,
    }
}

/// The text of the top-level "Liberar lo seguro" row, and whether it can be
/// clicked. The figure is what the dialog will start with checked: the rules
/// in `excluidas` (left unchecked last time, E4.6) do not count. With all of
/// them unchecked the row stays clickable, without a figure, so they can be
/// checked again.
pub fn fila_seguro(lista: &[Limpieza], excluidas: &[String]) -> (String, bool) {
    if seguras(lista).next().is_none() {
        return (t("Nada que liberar ahora mismo").into(), false);
    }
    let total: u64 = seguras(lista)
        .filter(|l| !excluidas.contains(&l.id))
        .map(|l| l.space)
        .sum();
    if total == 0 {
        (t("Liberar lo seguro…").into(), true)
    } else {
        (
            format!("{}\t{}", t("Liberar lo seguro…"), tamano(total)),
            true,
        )
    }
}

/// The analyzer's address for a page of it: `destino` replaces the path of the
/// server's address, and keeps its token.
pub fn url_en(url: &str, destino: &str) -> String {
    let Some((base, token)) = url.split_once("/?") else {
        return url.to_string();
    };
    // The token goes before a `#fragment`, or the server never sees it.
    let (camino, ancla) = match destino.split_once('#') {
        Some((c, a)) => (c, format!("#{a}")),
        None => (destino, String::new()),
    };
    let union = if camino.contains('?') { '&' } else { '?' };
    format!("{base}{camino}{union}{token}{ancla}")
}

/// What an external menu id opens. A fixed list: an id is never a path.
pub fn externo_de(id: &str, home: &str) -> Option<String> {
    match id {
        EXTERNO_CACHES => Some(format!("{home}/Library/Caches")),
        EXTERNO_DESCARGAS => Some(format!("{home}/Downloads")),
        EXTERNO_DOCKER => Some("/Applications/Docker.app".to_string()),
        EXTERNO_MONITOR => Some("/System/Applications/Utilities/Activity Monitor.app".to_string()),
        _ if id
            .strip_prefix(crate::monitor::PREFIJO)
            .and_then(crate::monitor::indice)
            .is_some() =>
        {
            Some("/System/Applications/Utilities/Activity Monitor.app".to_string())
        }
        EXTERNO_ALMACENAMIENTO => {
            Some("x-apple.systempreferences:com.apple.settings.Storage".to_string())
        }
        EXTERNO_ACCESO_TOTAL => Some(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles".to_string(),
        ),
        _ => None,
    }
}

/// What a click on `id` would run. Neither "everything" includes the Trash.
pub fn elegir(lista: &[Limpieza], id: &str) -> Vec<Limpieza> {
    match id {
        TODO => seguras(lista).cloned().collect(),
        PROYECTOS_OLVIDADOS => olvidados(lista).cloned().collect(),
        WORKTREES_LIMPIOS => lista
            .iter()
            .filter(|l| l.esta_en_worktrees() && !l.command.is_empty())
            .cloned()
            .collect(),
        TODAS_CACHES => lista
            .iter()
            .filter(|l| l.esta_en(Categoria::Caches) && l.consecuencia == REGENERA)
            .cloned()
            .collect(),
        _ => lista
            .iter()
            .filter(|l| l.id == id && !l.command.is_empty())
            .cloned()
            .collect(),
    }
}

/// Texts of the confirmation dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirmacion {
    pub titulo: String,
    pub mensaje: String,
    pub boton: String,
    pub permanente: bool,
}

/// A dialog taller than the screen hides its own buttons.
const LINEAS_EN_CONFIRMACION: usize = 10;

pub fn confirmacion(elegidas: &[Limpieza]) -> Confirmacion {
    let total: u64 = elegidas.iter().map(|l| l.space).sum();
    let permanente = elegidas.iter().any(Limpieza::es_permanente);
    let entorno = elegidas
        .iter()
        .any(|l| l.es_permanente() && l.categoria == CATEGORIA_AMBIENTES);
    let mut lineas: Vec<String> = elegidas
        .iter()
        .take(LINEAS_EN_CONFIRMACION)
        .map(|l| format!("• {} — {}", l.titulo, tamano(l.space)))
        .collect();
    if elegidas.len() > LINEAS_EN_CONFIRMACION {
        lineas.push(tf(
            "• y {} más",
            &[&(elegidas.len() - LINEAS_EN_CONFIRMACION)],
        ));
    }
    let proyectos = elegidas.iter().any(Limpieza::esta_en_proyectos);
    let worktrees = elegidas.iter().any(Limpieza::esta_en_worktrees);
    let admin = elegidas.iter().any(|l| l.requiere_admin);
    let descarga = elegidas.iter().any(|l| l.consecuencia == REDESCARGA);
    let docker = elegidas.iter().any(|l| l.esta_en(Categoria::Docker));
    let despues = if entorno {
        t(
            "Se borra el entorno y todo lo instalado en él, y no se puede deshacer. Si no tienes \
           cómo recrearlo, se pierde.",
        )
    } else if permanente {
        t("Lo que hay en la papelera se borra para siempre. Esto no se puede deshacer.")
    } else if admin {
        t(
            "macOS te pedirá tu contraseña: la app no la ve. Es lo que Simulator reconstruye la \
           próxima vez que lo abras, y la primera vez irá más lento.",
        )
    } else if worktrees {
        t(
            "Solo se quita la copia de trabajo: la rama y sus commits siguen en el repo. Antes se \
           comprueba de nuevo: si algo cambió desde la última medición, no se quita.",
        )
    } else if proyectos {
        t(
            "Tu código no se toca. Cuando vuelvas a esos proyectos habrá que reinstalar las \
           dependencias o volver a compilar.",
        )
    } else if descarga && !docker {
        t(
            "Habrá que volver a descargarlo cuando lo necesites, y según lo que sea puede tardar \
           y gastar datos.",
        )
    } else if descarga {
        t(
            "Las imágenes habrá que volver a descargarlas cuando las necesites, y los \
           contenedores parados se pierden. Lo que esté corriendo y los volúmenes no se tocan.",
        )
    } else {
        t(
            "Son datos que las apps vuelven a crear solas cuando los necesitan: \
           como mucho, la próxima vez que abras una app o compiles irá un poco más lento.",
        )
    };
    Confirmacion {
        titulo: if entorno {
            tf("¿Borrar este entorno ({})?", &[&tamano(total)])
        } else if permanente {
            tf("¿Vaciar la papelera ({})?", &[&tamano(total)])
        } else {
            tf("¿Liberar unos {}?", &[&tamano(total)])
        },
        mensaje: format!(
            "{}\n\n{}\n\n{}",
            lineas.join("\n"),
            despues,
            t("La cifra es una estimación; al terminar verás lo que se liberó de verdad.")
        ),
        boton: if entorno {
            t("Borrar entorno").into()
        } else if permanente {
            t("Vaciar la papelera").into()
        } else if worktrees {
            t("Quitar").into()
        } else if descarga && docker {
            t("Borrar imágenes").into()
        } else if descarga {
            t("Borrar").into()
        } else {
            t("Liberar").into()
        },
        permanente: permanente || descarga,
    }
}

/// What a run achieved: free space measured before and after, and the
/// commands that failed with their last error line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hecho {
    pub liberado: u64,
    pub fallos: Vec<(String, String)>,
    /// Docker keeps everything in one disk image, which may not shrink at once.
    pub docker: bool,
    /// What that image took before, when it can be watched.
    pub docker_antes: Option<u64>,
    /// Time ran out with the image possibly still shrinking.
    pub docker_pendiente: bool,
}

impl Hecho {
    /// Updates the figure with what Docker's image gave back. Measured on the
    /// image and not on the free space: over this long, free space also moves
    /// with whatever else is running, and none of that is this cleanup's doing.
    fn con_lo_que_encogio(mut self, minimo: Option<u64>, pendiente: bool) -> Self {
        if let (Some(a), Some(m)) = (self.docker_antes, minimo) {
            self.liberado = self.liberado.max(a.saturating_sub(m));
        }
        self.docker_pendiente = pendiente;
        self
    }
}

/// The notification after a run. The figure is always the measured one: a
/// `rm` that deleted nothing exits 0 just the same.
pub fn aviso_final(h: &Hecho) -> (String, String) {
    let titulo = if h.liberado >= 1024 * 1024 {
        tf("Liberados {}", &[&tamano(h.liberado)])
    } else {
        t("No se liberó espacio").to_string()
    };
    let cuerpo = match h.fallos.as_slice() {
        [] if h.docker_pendiente => t("Docker aún puede devolver más espacio.").to_string(),
        [] if h.liberado >= 1024 * 1024 => t("Medido en el disco antes y después.").to_string(),
        [] if h.docker => t("Docker puede tardar en devolver el espacio al disco.").to_string(),
        [] => t("Puede que una app lo estuviera usando, o que ya estuviera vacío.").to_string(),
        fallos => fallos
            .iter()
            .map(|(t, e)| format!("{t}: {e}"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    (titulo, cuerpo)
}

fn ultima_linea(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// An app launched from Finder gets a bare PATH (/usr/bin:/bin:…), where
/// `brew`, `npm` and `docker` are not found.
fn path_con_herramientas() -> String {
    let actual = std::env::var("PATH").unwrap_or_default();
    format!(
        "/opt/homebrew/bin:/usr/local/bin:/Applications/Docker.app/Contents/Resources/bin:{actual}"
    )
}

/// The only commands allowed to run as administrator, with the rule each belongs
/// to. A closed list: whatever the engine says, nothing else gets a password.
const CON_ADMIN: [(&str, &str); 1] = [(
    "simuladores_sistema",
    "find /Library/Developer/CoreSimulator/Caches -mindepth 1 -maxdepth 1 -exec rm -rf {} +",
)];

/// What macOS says when the user cancels its password dialog.
const CANCELADO_POR_EL_USUARIO: &str = "-128";

/// The AppleScript that runs a command with the administrator dialog. macOS asks
/// for the password; the app never sees it. `None` for anything not on the list.
pub fn guion_admin(l: &Limpieza) -> Option<String> {
    CON_ADMIN
        .iter()
        .any(|(id, cmd)| l.id == *id && l.command == *cmd)
        .then(|| {
            format!(
                "do shell script \"{}\" with administrator privileges",
                l.command
            )
        })
}

/// How far a run has got. `liberado` is measured on the disk, like the final
/// figure; `objetivo` is the engine's estimate.
#[derive(Debug, Clone, PartialEq)]
pub struct Avance {
    pub paso: usize,
    pub pasos: usize,
    pub titulo: String,
    pub liberado: u64,
    pub objetivo: u64,
    /// How far the run has got, for the bar: the most that was measured or
    /// that the finished steps were estimated at. Never goes back. Not a figure
    /// to show: a finished step may not have shown up on the disk yet, Docker's
    /// image gives its space back later.
    pub avanzado: u64,
}

/// A running cleanup never reads as finished, however far the estimate fell short.
const TOPE_AVANCE: f64 = 0.99;

impl Avance {
    /// How much of the bar to fill, between 0 and `TOPE_AVANCE`.
    pub fn fraccion(&self) -> f64 {
        let f = if self.objetivo > 0 {
            self.avanzado as f64 / self.objetivo as f64
        } else {
            // Nothing was estimated: all there is to go by is the steps.
            self.paso.saturating_sub(1) as f64 / self.pasos.max(1) as f64
        };
        f.clamp(0.0, TOPE_AVANCE)
    }

    /// Which step it is on, without what the step is called.
    pub fn encabezado(&self) -> String {
        if self.pasos > 1 {
            tf("Liberando {} de {}", &[&self.paso, &self.pasos])
        } else {
            t("Liberando").to_string()
        }
    }

    /// The estimate can fall short, so once the measured figure passes it only the
    /// measured figure is shown.
    pub fn cifras(&self) -> String {
        if self.liberado > self.objetivo {
            tf("{} liberados", &[&tamano(self.liberado)])
        } else {
            tf(
                "{} de {}",
                &[&tamano(self.liberado), &tamano(self.objetivo)],
            )
        }
    }

    /// All of it on one line: the row's title, and its tooltip.
    pub fn texto(&self) -> String {
        let cuenta = if self.pasos > 1 {
            tf("{} de {}: ", &[&self.paso, &self.pasos])
        } else {
            String::new()
        };
        tf(
            "Liberando {}{} · {}",
            &[&cuenta, &self.titulo, &self.cifras()],
        )
    }
}

/// How long to watch Docker's disk image after a cleanup, at most. It gives the
/// space back on its own schedule, not when the command ends, so measuring at
/// once would report that nothing was freed.
const TOPE_DOCKER: Duration = Duration::from_secs(180);
/// How long it must stay the same, once it has started to shrink, to call it done.
/// Long on purpose: it shrinks in stretches with pauses between them, and on a real
/// daemon a short wait stopped halfway and reported a figure that was too low.
const QUIETUD_DOCKER: Duration = Duration::from_secs(60);

/// What Docker's disk image takes on the disk, or `None` where it cannot be read:
/// another location, a remote daemon, or no Full Disk Access, without which
/// reading it would make macOS ask.
fn bytes_imagen_docker() -> Option<u64> {
    if !crate::analisis::hay_acceso_total_al_disco() {
        return None;
    }
    let casa = std::env::var_os("HOME")?;
    let ruta = std::path::Path::new(&casa)
        .join("Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw");
    std::fs::metadata(ruta).ok().map(|m| m.blocks() * 512)
}

/// Watches something shrink until it stops, or until `tope`. Returns its lowest
/// reading, and whether time ran out with it possibly still going.
fn esperar_que_encoja<L>(
    mut leer: L,
    antes: Option<u64>,
    tope: Duration,
    quietud: Duration,
    pausa: Duration,
) -> (Option<u64>, bool)
where
    L: FnMut() -> Option<u64>,
{
    let inicio = Instant::now();
    let mut minimo = antes;
    let mut ultimo_cambio = None;
    while inicio.elapsed() < tope {
        let ahora = leer();
        if let (Some(a), Some(m)) = (ahora, minimo) {
            if a < m {
                minimo = Some(a);
                ultimo_cambio = Some(Instant::now());
            }
        }
        if ultimo_cambio.is_some_and(|t: Instant| t.elapsed() >= quietud) {
            return (minimo, false);
        }
        std::thread::sleep(pausa);
    }
    (minimo, ultimo_cambio.is_some())
}

/// How often the free space is measured during a run. Reading it costs next to
/// nothing (see `POLL_INTERVAL` in `lib.rs`).
const INTERVALO_AVANCE: Duration = Duration::from_secs(1);

/// Runs the chosen cleanups one after another and measures the result, telling
/// `al_avanzar` how it goes: when each one starts, and every second while it
/// runs, since a single `rm -rf` of a big cache can take minutes.
pub fn ejecutar<A>(elegidas: &[Limpieza], al_avanzar: A) -> Hecho
where
    A: Fn(&Avance) + Sync,
{
    let antes = disk::read().map(|u| u.available);
    let imagen_antes = bytes_imagen_docker();
    let objetivo: u64 = elegidas.iter().map(|l| l.space).sum();
    let medido = || match (antes, disk::read().map(|u| u.available)) {
        (Some(a), Some(d)) => d.saturating_sub(a),
        _ => 0,
    };
    let maximo = AtomicU64::new(0);
    let mut fallos = Vec::new();
    for (i, l) in elegidas.iter().enumerate() {
        if l.requiere_admin && guion_admin(l).is_none() {
            fallos.push((
                l.titulo.clone(),
                t("no está en la lista permitida").to_string(),
            ));
            continue;
        }
        let terminados: u64 = elegidas[..i].iter().map(|l| l.space).sum();
        let avisar = || {
            let liberado = medido();
            let alcanzado = liberado.max(terminados);
            al_avanzar(&Avance {
                paso: i + 1,
                pasos: elegidas.len(),
                titulo: l.titulo.clone(),
                liberado,
                objetivo,
                avanzado: maximo.fetch_max(alcanzado, Ordering::SeqCst).max(alcanzado),
            })
        };
        avisar();
        let termino = AtomicBool::new(false);
        let r = std::thread::scope(|hilos| {
            hilos.spawn(|| {
                let mut ultimo = Instant::now();
                while !termino.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(50));
                    if ultimo.elapsed() >= INTERVALO_AVANCE {
                        ultimo = Instant::now();
                        avisar();
                    }
                }
            });
            let mut orden = if l.requiere_admin {
                let mut o = Command::new("/usr/bin/osascript");
                o.arg("-e").arg(guion_admin(l).unwrap_or_default());
                o
            } else {
                let mut o = Command::new("/bin/sh");
                o.arg("-c").arg(&l.command);
                o
            };
            let r = orden
                .env("PATH", path_con_herramientas())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .output();
            termino.store(true, Ordering::SeqCst);
            r
        });
        match r {
            Ok(o) if o.status.success() => {}
            // Cancelling the password dialog is a decision, not a failure.
            Ok(o)
                if l.requiere_admin
                    && String::from_utf8_lossy(&o.stderr).contains(CANCELADO_POR_EL_USUARIO) => {}
            Ok(o) => fallos.push((
                l.titulo.clone(),
                ultima_linea(&o.stderr).unwrap_or_else(|| tf("salió con {}", &[&o.status])),
            )),
            Err(e) => fallos.push((l.titulo.clone(), e.to_string())),
        }
    }
    // APFS frees blocks asynchronously; a moment's wait keeps the measured
    // figure from coming out short.
    std::thread::sleep(Duration::from_secs(1));
    let docker = elegidas
        .iter()
        .any(|l| l.esta_en(Categoria::Docker) || l.categoria == CATEGORIA_DOCKER_DETALLE);
    Hecho {
        liberado: medido(),
        docker_antes: if docker && fallos.is_empty() {
            imagen_antes
        } else {
            None
        },
        fallos,
        docker,
        docker_pendiente: false,
    }
}

/// What the engine lists beyond the caches, and the categories each mode fills.
/// Fastest first, so each section shows as soon as it is known.
const MODOS_DESARROLLO: [(&str, &[&str]); 6] = [
    ("--archivos", &[CATEGORIA_ARCHIVOS]),
    ("--docker-detalle", &[CATEGORIA_DOCKER_DETALLE]),
    ("--apps", &[CATEGORIA_APPS]),
    ("--ambientes", &[CATEGORIA_AMBIENTES]),
    ("--proyectos", &[CATEGORIA_PROYECTOS]),
    ("--worktrees", &[CATEGORIA_WORKTREES]),
];

/// Merges one mode's result into the list, in place of what it said before. A
/// failed mode leaves the previous rows: they say less than a fresh measure, but
/// more than nothing.
fn con_resultado(lista: &mut Vec<Limpieza>, categorias: &[&str], nuevas: Vec<Limpieza>) {
    lista.retain(|l| !categorias.contains(&l.categoria.as_str()));
    lista.extend(nuevas);
}

/// A section's top-level row: its figure once measured, never a "0 MB" before.
fn fila_o_espera(medida: bool, nombre: &str, fila: String) -> String {
    if medida {
        fila
    } else {
        format!("{nombre}\t…")
    }
}

/// The Development section's submenus.
pub struct Desarrollo {
    pub proyectos: Submenu<Wry>,
    pub worktrees: Submenu<Wry>,
    pub ambientes: Submenu<Wry>,
}

/// The cleanups' place in the menu and their current list.
pub struct Liberador {
    app: AppHandle,
    categorias: Vec<(Categoria, Submenu<Wry>)>,
    fila_seguro: MenuItem<Wry>,
    proyectos: Submenu<Wry>,
    worktrees: Submenu<Wry>,
    ambientes: Submenu<Wry>,
    motor: Option<Motor>,
    /// What the panel shows and may ask for: the same rows as the menu.
    vista: Arc<Vista>,
    lista: Mutex<Vec<Limpieza>>,
    /// What comes from the slower measures: projects and the like.
    desarrollo: Mutex<Vec<Limpieza>>,
    /// The rows that explain "Sistema y otros". Read-only.
    desglose: Mutex<Vec<String>>,
    refrescando: AtomicBool,
    refresco_pendiente: AtomicBool,
    /// The modes measured at least once.
    medidos: Mutex<Vec<&'static str>>,
    /// Whether the caches were measured at least once.
    caches_medidas: AtomicBool,
    ocupado: AtomicBool,
    /// E4.6: the rule ids the user left unchecked last time
    /// (`Ajustes::seguro_excluidas`), so the "Liberar lo seguro" row adds up
    /// what the dialog will start with checked.
    excluidas: Mutex<Vec<String>>,
}

impl Liberador {
    pub fn new(
        app: AppHandle,
        categorias: Vec<(Categoria, Submenu<Wry>)>,
        fila_seguro: MenuItem<Wry>,
        desarrollo: Desarrollo,
        motor: Option<Motor>,
        vista: Arc<Vista>,
    ) -> Arc<Self> {
        let Desarrollo {
            proyectos,
            worktrees,
            ambientes,
        } = desarrollo;
        let l = Arc::new(Liberador {
            app,
            categorias,
            fila_seguro,
            proyectos,
            worktrees,
            ambientes,
            motor,
            vista,
            lista: Mutex::new(Vec::new()),
            desarrollo: Mutex::new(Vec::new()),
            desglose: Mutex::new(Vec::new()),
            refrescando: AtomicBool::new(false),
            refresco_pendiente: AtomicBool::new(false),
            medidos: Mutex::new(Vec::new()),
            caches_medidas: AtomicBool::new(false),
            ocupado: AtomicBool::new(false),
            excluidas: Mutex::new(Vec::new()),
        });
        let texto = if l.motor.is_some() {
            t("Midiendo lo que se puede liberar…")
        } else {
            t("Motor de análisis no encontrado")
        };
        l.poner(&[], Some(texto));
        l
    }

    /// Rebuilds every submenu and the top-level row.
    fn poner(&self, lista: &[Limpieza], aviso: Option<&str>) {
        let mut con_desarrollo = lista.to_vec();
        con_desarrollo.extend(self.desarrollo.lock().unwrap().iter().cloned());
        for (c, submenu) in &self.categorias {
            let mut todas = filas(*c, &con_desarrollo, aviso);
            if *c == Categoria::Resto {
                let desglose = self.desglose.lock().unwrap();
                if !desglose.is_empty() {
                    let mut primero = vec![Fila::Texto(titulo_desglose())];
                    primero.extend(desglose.iter().cloned().map(Fila::Texto));
                    primero.push(Fila::Separador);
                    primero.append(&mut todas);
                    todas = primero;
                }
            }
            poner_filas(&self.app, submenu, &todas);
            self.vista.poner_grupo(
                clave(*c),
                GrupoVista {
                    titulo: c.nombre().to_string(),
                    resumen: None,
                    filas: a_vista(&todas, &con_desarrollo),
                },
            );
        }
        let (texto, activa) = match aviso {
            Some(a) => (a.to_string(), false),
            None => fila_seguro(lista, &self.excluidas.lock().unwrap()),
        };
        let _ = self.fila_seguro.set_text(&texto);
        let _ = self.fila_seguro.set_enabled(activa);
        self.vista.poner_grupo(
            vista::grupo::SEGURO,
            GrupoVista {
                filas: vec![vista::accion(&format!("{PREFIJO}{TODO}"), &texto, activa)],
                ..GrupoVista::default()
            },
        );
        self.poner_desarrollo(aviso);
        menu_nativo::aplicar(&self.app);
        crate::avisar_panel(&self.app);
    }

    /// Where an app of the list lives, to show it in Finder. Only what the
    /// engine listed: a menu id is never taken for a path.
    pub fn ruta_de_app(&self, id: &str) -> Option<String> {
        self.desarrollo
            .lock()
            .unwrap()
            .iter()
            .find(|l| l.id == id && l.categoria == CATEGORIA_APPS)
            .map(|l| l.descripcion.clone())
    }

    /// E4.6: the rule ids left unchecked last time, from the settings at
    /// start; `pedir` keeps it in step afterwards.
    pub fn poner_excluidas(&self, excluidas: Vec<String>) {
        *self.excluidas.lock().unwrap() = excluidas;
    }

    /// Keeps what "Sistema y otros" is made of, and shows it. It takes a while to
    /// measure, so it arrives on its own, whenever it is ready; not during a
    /// cleanup, or before the caches are known, when the next measure will show it.
    pub fn poner_desglose(&self, filas: Vec<String>) {
        self.vista.poner_desglose(filas.clone());
        *self.desglose.lock().unwrap() = filas;
        if self.caches_medidas.load(Ordering::SeqCst) && !self.ocupado.load(Ordering::SeqCst) {
            let lista = self.lista.lock().unwrap().clone();
            self.poner(&lista, None);
        }
    }

    fn poner_desarrollo(&self, aviso: Option<&str>) {
        let lista = self.desarrollo.lock().unwrap().clone();
        let medidos = self.medidos.lock().unwrap().clone();
        let medido = |modo: &str| medidos.contains(&modo);
        let espera = |modo: &str| aviso.or((!medido(modo)).then_some(t("Midiendo…")));

        let secciones = [
            (
                &self.proyectos,
                vista::grupo::PROYECTOS,
                fila_o_espera(
                    medido("--proyectos"),
                    t("Proyectos"),
                    fila_proyectos(&lista),
                ),
                filas_proyectos(&lista, espera("--proyectos")),
            ),
            (
                &self.worktrees,
                vista::grupo::WORKTREES,
                fila_o_espera(medido("--worktrees"), "Worktrees", fila_worktrees(&lista)),
                filas_worktrees(&lista, espera("--worktrees")),
            ),
            (
                &self.ambientes,
                vista::grupo::AMBIENTES,
                fila_o_espera(
                    medido("--ambientes"),
                    t("Ambientes"),
                    fila_ambientes(&lista),
                ),
                filas_ambientes(&lista, espera("--ambientes")),
            ),
        ];
        for (submenu, grupo, fila, filas) in secciones {
            let _ = submenu.set_text(&fila);
            poner_filas(&self.app, submenu, &filas);
            let (titulo, resumen) = vista::partir_texto(&fila);
            self.vista.poner_grupo(
                grupo,
                GrupoVista {
                    titulo,
                    resumen: resumen.filter(|r| r != "…"),
                    filas: a_vista(&filas, &lista),
                },
            );
        }
    }

    /// Re-measures and rebuilds the menu. Blocking: call it off the main
    /// thread.
    pub fn refrescar(&self) {
        // One at a time: two overlapping would interleave their rows. One asked
        // for meanwhile runs again at the end, since the disk may have changed.
        if self.refrescando.swap(true, Ordering::SeqCst) {
            self.refresco_pendiente.store(true, Ordering::SeqCst);
            return;
        }
        loop {
            self.refrescar_una_vez();
            if !self.refresco_pendiente.swap(false, Ordering::SeqCst) {
                break;
            }
        }
        self.refrescando.store(false, Ordering::SeqCst);
    }

    fn refrescar_una_vez(&self) {
        let Some(motor) = self.motor.as_ref() else {
            return;
        };
        if self.ocupado.load(Ordering::SeqCst) {
            return;
        }
        let medido = medir(motor);
        // A cleanup may have started while measuring: its progress must stay.
        if self.ocupado.load(Ordering::SeqCst) {
            return;
        }
        let aviso = match medido {
            Ok(lista) => {
                self.poner(&lista, None);
                *self.lista.lock().unwrap() = lista;
                self.caches_medidas.store(true, Ordering::SeqCst);
                None
            }
            // The reason goes to the log: a long line would widen the whole menu.
            Err(e) => {
                eprintln!("No se pudo medir lo que se puede liberar: {e}");
                // What was there may be gone: it is not offered from memory.
                self.lista.lock().unwrap().clear();
                self.poner(&[], Some(t("No se pudo medir")));
                Some(t("No se pudo medir"))
            }
        };
        // Last, because it is the slowest: the rest of the menu is ready. One by
        // one, because the slowest takes a good while and the others are useful now.
        for (modo, categorias) in MODOS_DESARROLLO {
            let medido = medir_desarrollo(motor, modo);
            if self.ocupado.load(Ordering::SeqCst) {
                return;
            }
            match medido {
                Ok(nuevas) => {
                    con_resultado(&mut self.desarrollo.lock().unwrap(), categorias, nuevas);
                    let mut medidos = self.medidos.lock().unwrap();
                    if !medidos.contains(&modo) {
                        medidos.push(modo);
                    }
                }
                Err(e) => eprintln!("No se pudo medir {modo}: {e}"),
            }
            self.poner_desarrollo(aviso);
            menu_nativo::aplicar(&self.app);
        }
        let lista = self.lista.lock().unwrap().clone();
        self.poner(&lista, aviso);
    }

    /// Handles a click on `id` (without the prefix): confirm, run, report.
    /// `al_empezar` and `al_terminar` let the caller animate the icon and
    /// notify; both run on a worker thread. "Liberar lo seguro" asks with a
    /// check box per rule (E4.6) and keeps in `ajustes` what was unchecked,
    /// saved in `dir_ajustes`.
    pub fn pedir<E, A, T>(
        self: &Arc<Self>,
        id: &str,
        ajustes: &Mutex<Ajustes>,
        dir_ajustes: Option<&std::path::Path>,
        al_empezar: E,
        al_avanzar: A,
        al_terminar: T,
    ) where
        E: FnOnce() + Send + 'static,
        A: Fn(Option<f64>) + Send + Sync + 'static,
        T: FnOnce(&Hecho) + Send + 'static,
    {
        let mut todas = self.lista.lock().unwrap().clone();
        todas.extend(self.desarrollo.lock().unwrap().iter().cloned());
        let elegidas = elegir(&todas, id);
        if elegidas.is_empty() || self.ocupado.load(Ordering::SeqCst) {
            return;
        }
        if id == TODO {
            let previas = ajustes.lock().unwrap().seguro_excluidas.clone();
            let casillas = casillas_seguro(&todas, &previas);
            let c = confirmacion_seguro();
            // Blocks until answered: the alert runs modal on the main thread.
            let Some(estados) =
                crate::dialogo::elegir_casillas(&c.titulo, &c.mensaje, &c.boton, &casillas)
            else {
                return;
            };
            let e = seguro::eleccion(&casillas, &estados, &previas);
            let copia = {
                let mut a = ajustes.lock().unwrap();
                a.seguro_excluidas = e.excluidas;
                a.clone()
            };
            *self.excluidas.lock().unwrap() = copia.seguro_excluidas.clone();
            if let Some(dir) = dir_ajustes {
                let _ = copia.guardar(dir);
            }
            let marcadas = elegir_seguras(&todas, &e.ejecutar);
            if !marcadas.is_empty() {
                self.lanzar(marcadas, al_empezar, al_avanzar, al_terminar);
            }
            return;
        }
        let c = confirmacion(&elegidas);
        let yo = Arc::clone(self);
        self.app
            .dialog()
            .message(c.mensaje)
            .title(c.titulo)
            .kind(if c.permanente {
                MessageDialogKind::Warning
            } else {
                MessageDialogKind::Info
            })
            .buttons(MessageDialogButtons::OkCancelCustom(
                c.boton,
                t("Cancelar").into(),
            ))
            .show(move |acepta| {
                if acepta {
                    yo.lanzar(elegidas, al_empezar, al_avanzar, al_terminar);
                }
            });
    }

    /// Runs what the user accepted, unless another cleanup is under way.
    fn lanzar<E, A, T>(
        self: &Arc<Self>,
        elegidas: Vec<Limpieza>,
        al_empezar: E,
        al_avanzar: A,
        al_terminar: T,
    ) where
        E: FnOnce() + Send + 'static,
        A: Fn(Option<f64>) + Send + Sync + 'static,
        T: FnOnce(&Hecho) + Send + 'static,
    {
        if self.ocupado.swap(true, Ordering::SeqCst) {
            return;
        }
        let yo = Arc::clone(self);
        yo.poner(&[], Some(t("Liberando espacio…")));
        std::thread::spawn(move || {
            al_empezar();
            let mut hecho = ejecutar(&elegidas, |avance| {
                let texto = avance.texto();
                let fraccion = avance.fraccion();
                let _ = yo.fila_seguro.set_text(&texto);
                yo.vista.poner_limpieza(Some(LimpiezaEnCurso {
                    texto: texto.clone(),
                    fraccion: Some(fraccion),
                }));
                crate::avisar_panel(&yo.app);
                menu_nativo::aplicar_con_barra(
                    &yo.app,
                    &texto,
                    menu_nativo::FilaProgreso {
                        encabezado: avance.encabezado(),
                        cifras: avance.cifras(),
                        detalle: avance.titulo.clone(),
                        fraccion,
                    },
                );
                al_avanzar(Some(fraccion));
            });
            // From here on nothing is known about how long it takes:
            // Docker gives the space back when it wants.
            al_avanzar(None);
            if hecho.docker_antes.is_some() {
                // Nothing is being deleted any more: the menu goes back
                // to work while Docker takes its time.
                yo.vista.poner_limpieza(None);
                yo.ocupado.store(false, Ordering::SeqCst);
                // Measured again, not restored: the old list still
                // offers what was just deleted.
                let aparte = Arc::clone(&yo);
                std::thread::spawn(move || aparte.refrescar());
                let (minimo, pendiente) = esperar_que_encoja(
                    bytes_imagen_docker,
                    hecho.docker_antes,
                    TOPE_DOCKER,
                    QUIETUD_DOCKER,
                    INTERVALO_AVANCE,
                );
                hecho = hecho.con_lo_que_encogio(minimo, pendiente);
                if yo.ocupado.swap(true, Ordering::SeqCst) {
                    // Another cleanup started meanwhile: it re-measures
                    // when it ends. This one only reports.
                    al_terminar(&hecho);
                    return;
                }
            }
            // Before measuring again, which takes about ten seconds:
            // the result is already known.
            yo.vista.poner_limpieza(None);
            al_terminar(&hecho);
            yo.poner(&[], Some(t("Midiendo lo que se puede liberar…")));
            yo.ocupado.store(false, Ordering::SeqCst);
            yo.refrescar();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    fn l(id: &str, consecuencia: &str, space: u64) -> Limpieza {
        Limpieza {
            id: id.into(),
            titulo: format!("T-{id}"),
            descripcion: String::new(),
            space,
            consecuencia: consecuencia.into(),
            categoria: if consecuencia == PERMANENTE {
                "tuyo".into()
            } else {
                "caches".into()
            },
            command: format!("echo {id}"),
            dias: None,
            motivo: String::new(),
            destino: String::new(),
            requiere_admin: false,
        }
    }

    #[test]
    fn solo_entra_lo_que_el_menu_puede_ofrecer() {
        let json = r#"[
            {"id":"logs","titulo":"Logs","descripcion":"","space":1,"consecuencia":"regenera","categoria":"caches","command":"x"},
            {"id":"docker_imagenes","titulo":"I","descripcion":"","space":1,"consecuencia":"redescarga","categoria":"docker","command":"docker image prune -a -f"},
            {"id":"malo","titulo":"M","descripcion":"","space":1,"consecuencia":"redescarga","categoria":"docker","command":"docker system prune -a --volumes -f"},
            {"id":"lista","titulo":"L","descripcion":"","space":1,"consecuencia":"solo_lista","categoria":"caches","command":"du"},
            {"id":"vacio","titulo":"V","descripcion":"","space":1,"consecuencia":"regenera","categoria":"caches","command":"  "},
            {"id":"papelera","titulo":"Papelera","descripcion":"","space":1,"consecuencia":"permanente","categoria":"tuyo","command":"y"}
        ]"#;
        let ids: Vec<String> = leer(json).unwrap().into_iter().map(|l| l.id).collect();
        assert_eq!(ids, vec!["logs", "docker_imagenes", "papelera"]);
    }

    fn ids(f: &[Fila]) -> Vec<String> {
        f.iter()
            .filter_map(|x| match x {
                Fila::Accion { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn la_papelera_va_en_tus_archivos_y_nunca_entra_en_liberar_lo_seguro() {
        let lista = vec![
            l("caches_de_apps", REGENERA, 6 * GB),
            l("logs", REGENERA, GB / 2),
            l("papelera", PERMANENTE, 2 * GB),
        ];
        assert!(!ids(&filas(Categoria::Caches, &lista, None)).contains(&"liberar:papelera".into()));
        assert!(ids(&filas(Categoria::Tuyo, &lista, None)).contains(&"liberar:papelera".into()));

        assert_eq!(
            fila_seguro(&lista, &[]),
            ("Liberar lo seguro…\t6,5 GB".to_string(), true)
        );
        let todo: Vec<String> = elegir(&lista, TODO).into_iter().map(|l| l.id).collect();
        assert_eq!(todo, vec!["caches_de_apps", "logs"]);
    }

    #[test]
    fn la_fila_de_lo_seguro_no_suma_lo_que_se_desmarco() {
        let lista = vec![l("logs", REGENERA, GB), l("npm", REGENERA, 2 * GB)];
        assert_eq!(
            fila_seguro(&lista, &["npm".into()]),
            ("Liberar lo seguro…\t1,0 GB".to_string(), true)
        );
        assert_eq!(
            fila_seguro(&lista, &["npm".into(), "logs".into()]),
            ("Liberar lo seguro…".to_string(), true),
            "all unchecked: still clickable, to check them again"
        );
        assert_eq!(
            fila_seguro(&[], &["npm".into()]),
            ("Nada que liberar ahora mismo".to_string(), false)
        );
    }

    #[test]
    fn liberar_lo_seguro_no_entra_en_docker() {
        let mut build = l("docker_build", REGENERA, 8 * GB);
        build.categoria = "docker".into();
        let lista = vec![build, l("logs", REGENERA, GB)];
        assert_eq!(elegir(&lista, TODO).len(), 1);
        assert!(fila_seguro(&lista, &[]).0.ends_with("1,0 GB"));
    }

    fn de_docker(id: &str, consecuencia: &str) -> Limpieza {
        let mut d = l(id, consecuencia, 4 * GB);
        d.categoria = "docker".into();
        d
    }

    #[test]
    fn docker_separa_lo_que_vuelve_solo_de_lo_que_hay_que_descargar() {
        let lista = vec![
            de_docker("docker_build", REGENERA),
            de_docker("docker_imagenes", REDESCARGA),
        ];
        let f = filas(Categoria::Docker, &lista, None);
        let pos = |t: &str| f.iter().position(|x| *x == Fila::Texto(t.into())).unwrap();
        let fila = |i: &str| {
            f.iter()
                .position(|x| matches!(x, Fila::Accion { id, .. } if id == i))
                .unwrap()
        };
        assert!(fila("liberar:docker_build") < pos("Hay que volver a descargar"));
        assert!(pos("Hay que volver a descargar") < fila("liberar:docker_imagenes"));
        assert!(!ids(&f).iter().any(|i| i == "liberar:todo"));
    }

    #[test]
    fn docker_apagado_lo_dice_y_no_ofrece_limpiar() {
        let f = filas(Categoria::Docker, &[], None);
        assert!(matches!(&f[0], Fila::Texto(t) if t.contains("apagado")));
        assert!(!ids(&f).iter().any(|i| i.starts_with(PREFIJO)));
    }

    #[test]
    fn docker_nombra_imagenes_y_deja_los_volumenes_sin_accion() {
        let detalle = |id: &str, cons: &str, cmd: &str| {
            let mut d = l(id, cons, GB);
            d.categoria = CATEGORIA_DOCKER_DETALLE.into();
            d.command = cmd.into();
            d
        };
        let lista = vec![
            detalle("libre", REDESCARGA, "docker image rm x"),
            detalle("usada", REDESCARGA, ""),
            detalle("vol", "solo_lista", ""),
        ];
        let f = filas(Categoria::Docker, &lista, None);
        let acciones = ids(&f);
        assert!(acciones.contains(&"liberar:libre".to_string()));
        assert!(!acciones
            .iter()
            .any(|i| i.contains("usada") || i.contains("vol")));
        assert!(f.contains(&Fila::Texto("T-vol\t1,0 GB".into())));
        assert!(!acciones.contains(&"externo:docker".to_string()));
        assert!(elegir(&lista, "vol").is_empty());
    }

    #[test]
    fn con_docker_apagado_ofrece_encenderlo_solo_con_un_clic() {
        let f = filas(Categoria::Docker, &[], None);
        assert!(ids(&f).contains(&"externo:docker".to_string()));
    }

    #[test]
    fn la_confirmacion_de_una_imagen_no_habla_de_contenedores() {
        let mut d = l("img", REDESCARGA, GB);
        d.categoria = CATEGORIA_DOCKER_DETALLE.into();
        let c = confirmacion(&[d]);
        assert_eq!(c.boton, "Borrar");
        assert!(!c.mensaje.contains("contenedores"));
    }

    #[test]
    fn la_confirmacion_de_docker_avisa_de_la_descarga_y_de_los_contenedores() {
        let c = confirmacion(&[de_docker("docker_imagenes", REDESCARGA)]);
        assert!(c.permanente, "se avisa con el diálogo de advertencia");
        assert_eq!(c.boton, "Borrar imágenes");
        assert!(c.mensaje.contains("volver a descargarlas"));
        assert!(c.mensaje.contains("contenedores parados"));
    }

    #[test]
    fn el_aviso_final_explica_que_docker_puede_tardar_en_devolver_el_espacio() {
        let (t, c) = aviso_final(&Hecho {
            docker: true,
            ..Hecho::default()
        });
        assert_eq!(t, "No se liberó espacio");
        assert!(c.contains("Docker puede tardar"));
    }

    #[test]
    fn limpiar_todas_solo_aparece_en_cachés_con_mas_de_una() {
        let una = filas(Categoria::Caches, &[l("logs", REGENERA, GB)], None);
        assert!(!ids(&una).contains(&"liberar:caches".to_string()));

        let lista = vec![l("logs", REGENERA, GB), l("npm", REGENERA, GB)];
        let dos = filas(Categoria::Caches, &lista, None);
        assert_eq!(ids(&dos)[0], "liberar:caches");
        assert_eq!(elegir(&lista, TODAS_CACHES).len(), 2);
    }

    #[test]
    fn lo_que_hay_que_descargar_no_entra_en_limpiar_todas_ni_en_lo_seguro() {
        let lista = vec![
            l("uv", REGENERA, GB),
            l("act", REGENERA, GB),
            l("modelos", REDESCARGA, 8 * GB),
        ];
        let f = filas(Categoria::Caches, &lista, None);
        assert!(f.contains(&Fila::Texto(titulo_descarga())));
        assert!(ids(&f).contains(&"liberar:modelos".to_string()));
        assert!(!elegir(&lista, TODAS_CACHES)
            .iter()
            .any(|x| x.id == "modelos"));
        assert!(!elegir(&lista, TODO).iter().any(|x| x.id == "modelos"));
        assert_eq!(fila_seguro(&lista, &[]).0, "Liberar lo seguro…\t2,0 GB");
    }

    #[test]
    fn la_confirmacion_de_una_cache_a_descargar_no_habla_de_imagenes() {
        let c = confirmacion(&[l("modelos", REDESCARGA, GB)]);
        assert_eq!(c.boton, "Borrar");
        assert!(c.mensaje.contains("volver a descargarlo"));
        assert!(!c.mensaje.contains("contenedores"));
    }

    fn proyecto(id: &str, dias: Option<u64>, space: u64) -> Limpieza {
        let mut p = l(id, REGENERA, space);
        p.categoria = CATEGORIA_PROYECTOS.into();
        p.dias = dias;
        p
    }

    #[test]
    fn limpiar_olvidados_no_toca_lo_reciente_ni_lo_que_no_se_ofrece() {
        let mut sin_comando = proyecto("c", Some(90), GB);
        sin_comando.command = String::new();
        let lista = vec![
            proyecto("viejo", Some(40), GB),
            proyecto("nuevo", Some(2), GB),
            proyecto("sin_fecha", None, GB),
            sin_comando,
        ];
        let ids_elegidos: Vec<String> = elegir(&lista, PROYECTOS_OLVIDADOS)
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(ids_elegidos, vec!["viejo"]);
    }

    #[test]
    fn un_proyecto_sin_comando_no_se_puede_elegir_ni_por_id() {
        let mut p = proyecto("c", Some(90), GB);
        p.command = String::new();
        assert!(elegir(&[p], "c").is_empty());
    }

    #[test]
    fn los_proyectos_no_entran_en_liberar_lo_seguro() {
        let lista = vec![proyecto("p", Some(90), 4 * GB), l("logs", REGENERA, GB)];
        assert_eq!(elegir(&lista, TODO).len(), 1);
        assert_eq!(fila_seguro(&lista, &[]).0, "Liberar lo seguro…\t1,0 GB");
    }

    #[test]
    fn el_submenu_de_proyectos_lista_y_dice_lo_que_no_ofrece() {
        let mut sin_comando = proyecto("c", Some(90), GB);
        sin_comando.command = String::new();
        let lista = vec![
            proyecto("a", Some(40), 2 * GB),
            proyecto("b", Some(1), 3 * GB),
            sin_comando,
        ];
        let f = filas_proyectos(&lista, None);
        let i = ids(&f);
        assert_eq!(i[0], "liberar:proyectos_olvidados");
        assert_eq!(i[1], "liberar:b", "el mayor primero");
        assert_eq!(i.last().unwrap(), "ir:/projects");
        assert!(f.contains(&Fila::Texto(
            "1 sin ofrecer: podrían no reconstruirse".into()
        )));
        assert_eq!(fila_proyectos(&lista), "Proyectos\t6,0 GB");
    }

    fn worktree(id: &str, motivo: &str, space: u64) -> Limpieza {
        let mut w = l(id, REGENERA, space);
        w.categoria = CATEGORIA_WORKTREES.into();
        w.motivo = motivo.into();
        if !motivo.is_empty() {
            w.command = String::new();
        }
        w
    }

    #[test]
    fn solo_se_quitan_los_worktrees_que_no_pierden_nada() {
        let lista = vec![
            worktree("a", "", GB),
            worktree("b", "", 2 * GB),
            worktree("c", "tiene cambios sin commit", 9 * GB),
            worktree("d", "la rama no está mergeada", GB),
            worktree("e", "la rama no está mergeada", GB),
        ];
        let f = filas_worktrees(&lista, None);
        assert_eq!(
            ids(&f),
            vec!["liberar:worktrees_limpios", "liberar:b", "liberar:a"]
        );
        assert!(f.contains(&Fila::Texto("2: la rama no está mergeada".into())));
        assert!(f.contains(&Fila::Texto("1: tiene cambios sin commit".into())));

        let elegidos: Vec<String> = elegir(&lista, WORKTREES_LIMPIOS)
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(elegidos, vec!["a", "b"]);
        assert_eq!(fila_worktrees(&lista), "Worktrees (5)\t14 GB");
    }

    #[test]
    fn los_worktrees_no_entran_en_liberar_lo_seguro() {
        assert!(elegir(&[worktree("a", "", GB)], TODO).is_empty());
    }

    #[test]
    fn la_confirmacion_de_un_worktree_dice_que_la_rama_sigue() {
        let c = confirmacion(&[worktree("a", "", GB)]);
        assert_eq!(c.boton, "Quitar");
        assert!(c.mensaje.contains("la rama y sus commits siguen"));
    }

    #[test]
    fn borrar_un_entorno_no_promete_que_se_pueda_recuperar() {
        let mut e = l("env", PERMANENTE, GB);
        e.categoria = CATEGORIA_AMBIENTES.into();
        let c = confirmacion(&[e]);
        assert_eq!(c.boton, "Borrar entorno");
        assert!(c.permanente);
        assert!(c.mensaje.contains("no se puede deshacer"));
        assert!(!c.mensaje.contains("papelera"));
        assert!(!c.titulo.contains("papelera"));
    }

    #[test]
    fn los_ambientes_solo_ofrecen_lo_que_tiene_comando() {
        let mut cache = l("pkgs", REDESCARGA, GB);
        cache.categoria = CATEGORIA_AMBIENTES.into();
        let mut brew = l("brew", REGENERA, 2 * GB);
        brew.categoria = CATEGORIA_AMBIENTES.into();
        brew.command = String::new();
        let lista = vec![cache, brew];

        let f = filas_ambientes(&lista, None);

        assert_eq!(ids(&f), vec!["liberar:pkgs"]);
        assert!(f.contains(&Fila::Texto("T-brew\t2,0 GB".into())));
        assert_eq!(fila_ambientes(&lista), "Ambientes\t3,0 GB");
        assert!(elegir(&lista, TODO).is_empty());
    }

    #[test]
    fn las_apps_solo_se_muestran_y_nunca_se_pueden_elegir_para_borrar() {
        let mut a = l("app:/Applications/X.app", "solo_lista", 4 * GB);
        a.categoria = CATEGORIA_APPS.into();
        a.command = String::new();
        let lista = vec![a];
        let f = filas(Categoria::Resto, &lista, None);
        assert!(ids(&f).contains(&"ver_app:app:/Applications/X.app".to_string()));
        assert!(!ids(&f).iter().any(|i| i.starts_with(PREFIJO)));
        assert!(elegir(&lista, "app:/Applications/X.app").is_empty());
    }

    #[test]
    fn los_grupos_de_archivos_llevan_al_analizador_y_nunca_borran() {
        let mut g = l("grupo:Videos", "solo_lista", 4 * GB);
        g.categoria = CATEGORIA_ARCHIVOS.into();
        g.titulo = "Videos (3)".into();
        g.command = String::new();
        g.destino = "/files?exts=.mp4,.mov".into();
        let f = filas(Categoria::Tuyo, &[g.clone()], None);
        assert!(ids(&f).contains(&"ir:/files?exts=.mp4,.mov".to_string()));
        assert!(elegir(&[g], "grupo:Videos").is_empty());
        assert!(!ids(&f).iter().any(|i| i.contains("grupo")));
    }

    fn con_admin(id: &str, command: &str) -> Limpieza {
        let mut a = l(id, REGENERA, 4 * GB);
        a.categoria = "resto".into();
        a.requiere_admin = true;
        a.command = command.into();
        a
    }

    #[test]
    fn solo_la_lista_cerrada_llega_al_dialogo_de_administrador() {
        let (id, cmd) = CON_ADMIN[0];
        let guion = guion_admin(&con_admin(id, cmd)).unwrap();
        assert!(guion.ends_with("with administrator privileges"));
        assert!(guion.contains(cmd));
        assert_eq!(guion_admin(&con_admin(id, "rm -rf /")), None);
        assert_eq!(guion_admin(&con_admin("otra", cmd)), None);
    }

    #[test]
    fn un_comando_fuera_de_la_lista_no_ejecuta_nada() {
        let h = ejecutar(
            &[con_admin("otra", "touch /tmp/no-debe-existir-e711")],
            |_| {},
        );
        assert!(!std::path::Path::new("/tmp/no-debe-existir-e711").exists());
        assert_eq!(h.fallos.len(), 1, "un guion vacío no finge haber limpiado");
    }

    #[test]
    fn lo_que_pide_contrasena_no_entra_en_liberar_lo_seguro_y_lo_avisa() {
        let (id, cmd) = CON_ADMIN[0];
        let a = con_admin(id, cmd);
        assert!(elegir(std::slice::from_ref(&a), TODO).is_empty());
        let f = filas(Categoria::Resto, std::slice::from_ref(&a), None);
        assert!(matches!(&f[0], Fila::Accion { texto, .. } if texto.contains("pide contraseña")));
        assert!(confirmacion(&[a])
            .mensaje
            .contains("te pedirá tu contraseña"));
    }

    #[test]
    fn las_casillas_de_lo_seguro_son_solo_lo_que_liberar_lo_seguro_ejecuta() {
        let (id, cmd) = CON_ADMIN[0];
        let lista = vec![
            l("caches_de_apps", REGENERA, 6 * GB),
            l("logs", REGENERA, GB),
            l("modelos", REDESCARGA, 8 * GB),
            l("papelera", PERMANENTE, 2 * GB),
            de_docker("docker_build", REGENERA),
            con_admin(id, cmd),
            proyecto("p", Some(90), GB),
        ];
        let c = casillas_seguro(&lista, &["logs".to_string()]);
        let ids: Vec<&str> = c.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["caches_de_apps", "logs"]);
        assert!(
            c[0].marcada && !c[1].marcada,
            "lo excluido empieza sin marcar"
        );
        assert_eq!(c[0].texto, "T-caches_de_apps — 6,0 GB");
    }

    #[test]
    fn solo_se_ejecutan_las_seguras_marcadas_y_un_id_ajeno_no_ejecuta_nada() {
        let (id, cmd) = CON_ADMIN[0];
        let lista = vec![
            l("caches_de_apps", REGENERA, 6 * GB),
            l("logs", REGENERA, GB),
            l("papelera", PERMANENTE, 2 * GB),
            de_docker("docker_build", REGENERA),
            con_admin(id, cmd),
        ];
        let pedidos: Vec<String> = ["logs", "papelera", "docker_build", id, "inventado"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let ids: Vec<String> = elegir_seguras(&lista, &pedidos)
            .into_iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(ids, vec!["logs"]);
        assert!(elegir_seguras(&lista, &[]).is_empty());
    }

    #[test]
    fn el_dialogo_de_lo_seguro_no_repite_la_lista_y_libera() {
        let c = confirmacion_seguro();
        assert_eq!(c.boton, "Liberar");
        assert!(!c.permanente);
        assert!(!c.mensaje.contains('•'), "cada regla va en su casilla");
        assert!(c.mensaje.contains("desmarcado la próxima vez"));
    }

    #[test]
    fn antes_de_medir_una_seccion_no_dice_cero() {
        assert_eq!(
            fila_o_espera(false, "Proyectos", fila_proyectos(&[])),
            "Proyectos\t…"
        );
        assert_eq!(
            fila_o_espera(true, "Proyectos", fila_proyectos(&[])),
            "Proyectos\t0 MB"
        );
    }

    #[test]
    fn cada_medicion_solo_reemplaza_lo_suyo() {
        let mut lista = vec![proyecto("viejo", None, GB), worktree("w", "", GB)];
        con_resultado(
            &mut lista,
            &[CATEGORIA_PROYECTOS],
            vec![proyecto("nuevo", None, GB)],
        );
        let ids: Vec<&str> = lista.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, vec!["w", "nuevo"]);
    }

    #[test]
    fn la_confirmacion_no_crece_sin_limite_y_dice_que_el_codigo_no_se_toca() {
        let lista: Vec<Limpieza> = (0..15)
            .map(|i| proyecto(&format!("p{i}"), Some(90), GB))
            .collect();
        let c = confirmacion(&lista);
        assert!(c.mensaje.contains("y 5 más"));
        assert!(c.mensaje.contains("Tu código no se toca"));
        assert_eq!(c.boton, "Liberar");
    }

    #[test]
    fn solo_cachés_ofrece_limpiar_todo() {
        let lista = vec![l("logs", REGENERA, GB), l("papelera", PERMANENTE, GB)];
        for c in [Categoria::Docker, Categoria::Tuyo, Categoria::Resto] {
            assert!(!ids(&filas(c, &lista, None))
                .iter()
                .any(|i| i == "liberar:todo" || i == "liberar:caches"));
        }
    }

    #[test]
    fn sistema_y_otros_no_ofrece_borrar_nada_si_el_motor_no_lo_propone() {
        let f = filas(Categoria::Resto, &[l("logs", REGENERA, GB)], None);
        assert!(!ids(&f).iter().any(|i| i.starts_with(PREFIJO)));
        assert_eq!(f[0], Fila::Texto("Nada que limpiar desde aquí".into()));
    }

    #[test]
    fn un_aviso_sustituye_las_limpiezas_pero_deja_las_salidas() {
        let f = filas(Categoria::Caches, &[], Some("Midiendo…"));
        assert_eq!(f[0], Fila::Texto("Midiendo…".into()));
        assert_eq!(ids(&f), vec!["externo:caches"]);
        assert!(!fila_seguro(&[], &[]).1);
    }

    #[test]
    fn el_swap_ofrece_cerrar_apps_y_no_promete_nada_mas() {
        let f = filas_swap(&[("Slack".to_string(), 4 * GB)]);
        assert_eq!(ids(&f), vec!["cerrar:Slack", "externo:monitor:memoria"]);
        assert!(matches!(&f[1], Fila::Accion { texto, .. } if texto == "Cerrar Slack…\t4,0 GB"));
        assert_eq!(
            f.last(),
            Some(&Fila::Texto(
                "Si no baja al cerrar, solo se libera al reiniciar".into()
            ))
        );
        assert_eq!(ids(&filas_swap(&[])), vec!["externo:monitor:memoria"]);
    }

    #[test]
    fn la_url_del_analizador_conserva_el_token_en_cualquier_pagina() {
        let u = "http://127.0.0.1:8123/?token=abc";
        assert_eq!(url_en(u, "/"), u);
        assert_eq!(url_en(u, "/files"), "http://127.0.0.1:8123/files?token=abc");
        assert_eq!(
            url_en(u, "/files?path=/Downloads/&orden=antiguedad"),
            "http://127.0.0.1:8123/files?path=/Downloads/&orden=antiguedad&token=abc"
        );
        assert_eq!(
            url_en(u, "/settings#avisos"),
            "http://127.0.0.1:8123/settings?token=abc#avisos"
        );
    }

    #[test]
    fn un_id_externo_nunca_es_una_ruta_cualquiera() {
        assert_eq!(
            externo_de(EXTERNO_DESCARGAS, "/Users/u").as_deref(),
            Some("/Users/u/Downloads")
        );
        assert_eq!(externo_de("/etc/passwd", "/Users/u"), None);
    }

    #[test]
    fn la_confirmacion_de_la_papelera_dice_que_no_se_puede_deshacer() {
        let c = confirmacion(&[l("papelera", PERMANENTE, 2 * GB)]);
        assert!(c.permanente);
        assert_eq!(c.boton, "Vaciar la papelera");
        assert!(c.mensaje.contains("no se puede deshacer"));

        let c = confirmacion(&[l("logs", REGENERA, GB)]);
        assert!(!c.permanente);
        assert!(!c.mensaje.contains("no se puede deshacer"));
        assert!(c.mensaje.contains("T-logs — 1,0 GB"));
    }

    #[test]
    fn el_aviso_final_da_la_cifra_medida_y_los_fallos() {
        let (t, _) = aviso_final(&Hecho {
            liberado: 3 * GB,
            ..Hecho::default()
        });
        assert_eq!(t, "Liberados 3,0 GB");
        let (t, c) = aviso_final(&Hecho {
            liberado: 0,
            fallos: vec![("Caché de npm".into(), "npm: command not found".into())],
            ..Hecho::default()
        });
        assert_eq!(t, "No se liberó espacio");
        assert!(c.contains("Caché de npm: npm: command not found"));
    }

    fn avance(paso: usize, pasos: usize, liberado: u64, objetivo: u64) -> Avance {
        Avance {
            paso,
            pasos,
            titulo: "Cache de npm".into(),
            liberado,
            objetivo,
            avanzado: liberado,
        }
    }

    #[test]
    fn el_nombre_de_lo_que_se_limpia_no_va_en_la_linea_de_las_cifras() {
        let a = avance(2, 4, 5 * GB, 12 * GB);
        assert_eq!(a.encabezado(), "Liberando 2 de 4");
        assert_eq!(a.cifras(), "5,0 GB de 12 GB");
        assert_eq!(avance(1, 1, GB, GB).encabezado(), "Liberando");
    }

    #[test]
    fn la_barra_se_llena_con_lo_avanzado_sin_decir_nunca_que_acabo() {
        assert_eq!(avance(1, 2, 0, 4 * GB).fraccion(), 0.0);
        assert_eq!(avance(1, 2, GB, 4 * GB).fraccion(), 0.25);
        // The estimate fell short, and there is still work under way.
        assert_eq!(avance(1, 2, 9 * GB, 4 * GB).fraccion(), TOPE_AVANCE);
    }

    #[test]
    fn sin_estimacion_la_barra_va_por_pasos() {
        assert_eq!(avance(1, 4, 0, 0).fraccion(), 0.0);
        assert_eq!(avance(3, 4, 0, 0).fraccion(), 0.5);
    }

    #[test]
    fn la_barra_avanza_con_cada_paso_aunque_el_disco_aun_no_lo_refleje_y_no_retrocede() {
        // Commands that free nothing: what moves the bar is the finished steps.
        let mut a = l("a", REGENERA, 3 * GB);
        let mut b = l("b", REGENERA, GB);
        a.command = "true".into();
        b.command = "true".into();
        let vistas = Mutex::new(Vec::new());
        ejecutar(&[a, b], |av| vistas.lock().unwrap().push(av.fraccion()));
        let vistas = vistas.into_inner().unwrap();
        assert!(vistas.len() >= 2, "{vistas:?}");
        assert!(*vistas.last().unwrap() >= 0.75, "{vistas:?}");
        assert!(vistas.windows(2).all(|p| p[0] <= p[1]), "{vistas:?}");
    }

    #[test]
    fn el_avance_dice_el_paso_y_lo_liberado_de_lo_estimado() {
        assert_eq!(
            avance(2, 4, 5 * GB, 12 * GB).texto(),
            "Liberando 2 de 4: Cache de npm · 5,0 GB de 12 GB"
        );
        assert_eq!(
            avance(1, 1, GB / 2, GB).texto(),
            "Liberando Cache de npm · 512 MB de 1,0 GB"
        );
    }

    #[test]
    fn si_se_libera_mas_de_lo_estimado_solo_da_lo_medido() {
        assert_eq!(
            avance(1, 1, 3 * GB, GB).texto(),
            "Liberando Cache de npm · 3,0 GB liberados"
        );
    }

    #[test]
    fn ejecutar_avisa_al_empezar_cada_paso_y_mientras_dura() {
        let mut lenta = l("lenta", REGENERA, GB);
        lenta.command = "sleep 3.5".into();
        let mut rapida = l("rapida", REGENERA, GB);
        rapida.command = "true".into();
        let vistos = Mutex::new(Vec::new());

        ejecutar(&[lenta, rapida], |a| {
            vistos.lock().unwrap().push((a.paso, a.pasos, a.objetivo));
        });

        let vistos = vistos.into_inner().unwrap();
        let del_primero = vistos.iter().filter(|v| v.0 == 1).count();
        assert!(del_primero >= 3, "al empezar y cada segundo: {vistos:?}");
        assert_eq!(vistos.last(), Some(&(2, 2, 2 * GB)));
    }

    const POCO: Duration = Duration::from_millis(1);

    fn lecturas(v: Vec<u64>) -> impl FnMut() -> Option<u64> {
        let mut i = 0;
        move || {
            let a = v[i.min(v.len() - 1)];
            i += 1;
            Some(a)
        }
    }

    #[test]
    fn la_espera_termina_cuando_deja_de_encoger() {
        let (m, pendiente) = esperar_que_encoja(
            lecturas(vec![100, 100, 80, 60, 60]),
            Some(100),
            Duration::from_secs(5),
            Duration::from_millis(20),
            POCO,
        );
        assert_eq!(m, Some(60));
        assert!(!pendiente);
    }

    #[test]
    fn si_se_acaba_el_tiempo_encogiendo_avisa_que_puede_seguir() {
        let mut v = 1_000_000u64;
        let (m, pendiente) = esperar_que_encoja(
            move || {
                v -= 1;
                Some(v)
            },
            Some(1_000_000),
            Duration::from_millis(30),
            Duration::from_secs(5),
            POCO,
        );
        assert!(m.unwrap() < 1_000_000);
        assert!(pendiente);
    }

    #[test]
    fn si_nunca_encoge_no_promete_mas() {
        let (m, pendiente) = esperar_que_encoja(
            lecturas(vec![100]),
            Some(100),
            Duration::from_millis(20),
            Duration::from_secs(5),
            POCO,
        );
        assert_eq!(m, Some(100));
        assert!(!pendiente);
    }

    #[test]
    fn si_ya_encogio_antes_de_la_primera_lectura_se_nota() {
        let (m, pendiente) = esperar_que_encoja(
            lecturas(vec![60]),
            Some(100),
            Duration::from_secs(5),
            Duration::from_millis(10),
            POCO,
        );
        assert_eq!(m, Some(60));
        assert!(!pendiente);
    }

    #[test]
    fn que_crezca_mientras_tanto_no_cuenta_como_liberado() {
        let (m, _) = esperar_que_encoja(
            lecturas(vec![100, 150, 200]),
            Some(100),
            Duration::from_millis(20),
            Duration::from_secs(5),
            POCO,
        );
        assert_eq!(m, Some(100));
    }

    #[test]
    fn lo_liberado_de_docker_sale_de_lo_que_encogio_su_imagen() {
        let h = Hecho {
            liberado: 0,
            docker: true,
            docker_antes: Some(10 * GB),
            ..Hecho::default()
        }
        .con_lo_que_encogio(Some(4 * GB), false);
        assert_eq!(h.liberado, 6 * GB);
        assert_eq!(aviso_final(&h).0, "Liberados 6,0 GB");
    }

    #[test]
    fn si_docker_puede_seguir_devolviendo_el_aviso_lo_dice() {
        let h = Hecho {
            liberado: GB,
            docker: true,
            docker_pendiente: true,
            ..Hecho::default()
        };
        assert!(aviso_final(&h).1.contains("aún puede devolver"));
    }

    #[test]
    fn ejecutar_informa_del_error_de_un_comando_que_falla() {
        let mut malo = l("x", REGENERA, 1);
        malo.command = "echo 'algo salió mal' >&2; exit 3".into();
        let h = ejecutar(&[malo], |_| {});
        assert_eq!(h.fallos, vec![("T-x".into(), "algo salió mal".into())]);
    }
}
