//! The volumes in the menu: the "Volúmenes" submenu with what each volume
//! offers, and Ajustes › Volúmenes. The pure part is `volumenes.rs`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::menu::{CheckMenuItem, IsMenuItem, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::liberar::{self, Fila};
use crate::textos::{t, tf};
use crate::vista::{self, FilaVista, Vista};
use crate::volumenes::{self, AjustesVolumenes, Pedido, TipoVolumen, Volumen};

/// The free figures in the submenu are redrawn at most this often when
/// nothing else changed: rebuilding a menu every 5 s is not free.
const REFRESCO_TEXTOS: Duration = Duration::from_secs(60);

pub struct MenuVolumenes {
    pub submenu: Submenu<Wry>,
    pub ajustes_sub: Submenu<Wry>,
    pub ajustes: Mutex<AjustesVolumenes>,
    dir: Option<PathBuf>,
    hay_motor: AtomicBool,
    /// What the menus were last built from, and when.
    hecho: Mutex<(String, Option<Instant>)>,
}

/// What `lib.rs` has to do after a volume click.
pub enum Despues {
    Nada,
    Analizar(PathBuf, String),
    /// The ring's volume changed: repaint.
    Barra,
}

impl MenuVolumenes {
    pub fn new(app: &AppHandle, dir: Option<PathBuf>) -> tauri::Result<Self> {
        let ajustes = dir
            .as_deref()
            .map(AjustesVolumenes::cargar)
            .unwrap_or_default();
        let submenu = Submenu::new(app, t("Volúmenes"), true)?;
        submenu.append(&MenuItem::new(
            app,
            t("Buscando volúmenes…"),
            false,
            None::<&str>,
        )?)?;
        let ajustes_sub = Submenu::new(app, t("Volúmenes"), true)?;
        Ok(Self {
            submenu,
            ajustes_sub,
            ajustes: Mutex::new(ajustes),
            dir,
            hay_motor: AtomicBool::new(false),
            hecho: Mutex::new((String::new(), None)),
        })
    }

    /// Whether "Analizar" can run: known once the engine is located.
    pub fn poner_motor(&self, hay: bool) {
        self.hay_motor.store(hay, Ordering::Relaxed);
    }

    fn guardar(&self) {
        if let Some(dir) = self.dir.as_deref() {
            let _ = self.ajustes.lock().unwrap().guardar(dir);
        }
    }

    /// The volume the ring shows, if it is not the boot one and is mounted.
    pub fn volumen_de_barra<'a>(&self, todos: &'a [Volumen]) -> Option<&'a Volumen> {
        let id = self.ajustes.lock().unwrap().barra.clone()?;
        todos
            .iter()
            .find(|v| v.id == id && v.tipo != TipoVolumen::Arranque && !v.sin_respuesta)
    }

    /// Rebuilds the menus and the panel's registry when the volumes, or the
    /// choices about them, changed.
    pub fn actualizar(&self, app: &AppHandle, todos: &[Volumen], vista: &Vista, forzar: bool) {
        if self.ajustes.lock().unwrap().recordar(todos) {
            self.guardar();
        }
        let ajustes = self.ajustes.lock().unwrap().clone();
        let vis = volumenes::visibles(todos, &ajustes.ocultos, ajustes.externos);
        let firma = format!("{}\n{:?}", volumenes::firma(&vis), ajustes);
        {
            let mut hecho = self.hecho.lock().unwrap();
            let viejo = hecho.1.is_none_or(|t| t.elapsed() >= REFRESCO_TEXTOS);
            if !forzar && hecho.0 == firma && !viejo {
                return;
            }
            *hecho = (firma, Some(Instant::now()));
        }
        let grupo = volumenes::grupo(&vis, self.hay_motor.load(Ordering::Relaxed));
        let filas: Vec<Fila> = grupo
            .filas
            .iter()
            .map(|f| match f {
                FilaVista::Texto(t) => Fila::Texto(t.clone()),
                FilaVista::Separador => Fila::Separador,
                FilaVista::Accion(a) => Fila::Accion {
                    id: a.id.clone(),
                    texto: a.titulo.clone(),
                },
            })
            .collect();
        liberar::poner_filas(app, &self.submenu, &filas);
        vista.poner_grupo(vista::grupo::VOLUMENES, grupo);
        self.poner_ajustes(app, todos, &ajustes);
    }

    fn poner_ajustes(&self, app: &AppHandle, todos: &[Volumen], a: &AjustesVolumenes) {
        let sub = &self.ajustes_sub;
        if let Ok(viejos) = sub.items() {
            for v in viejos {
                let _ = sub.remove(&v as &dyn IsMenuItem<Wry>);
            }
        }
        let check = |id: &str, texto: &str, marcado: bool| {
            CheckMenuItem::with_id(app, id, texto, true, marcado, None::<&str>)
                .and_then(|i| sub.append(&i))
        };
        let titulo = |texto: &str| {
            MenuItem::new(app, texto, false, None::<&str>).and_then(|i| sub.append(&i))
        };
        let separador = || PredefinedMenuItem::separator(app).and_then(|i| sub.append(&i));
        let _ = check(
            volumenes::ID_EXTERNOS,
            t("Mostrar discos externos"),
            a.externos,
        );
        if !a.vistos.is_empty() {
            let _ = separador();
            let _ = titulo(t("Mostrar en el menú y el panel"));
            for (id, nombre) in &a.vistos {
                let _ = check(
                    &format!("{}mostrar:{id}", volumenes::PREFIJO),
                    nombre,
                    !a.ocultos.contains(id),
                );
            }
        }
        let _ = separador();
        let _ = titulo(t("Volumen de la barra"));
        let _ = check(
            volumenes::ID_BARRA_ARRANQUE,
            t("Disco de arranque"),
            a.barra.is_none(),
        );
        for v in todos
            .iter()
            .filter(|v| v.tipo != TipoVolumen::Arranque && !v.sin_respuesta)
        {
            let _ = check(
                &volumenes::id_barra(v),
                &v.nombre,
                a.barra.as_deref() == Some(v.id.as_str()),
            );
        }
    }

    /// Handles a `vol:` menu id. Unknown or stale ids do nothing.
    pub fn despachar(
        &self,
        app: &AppHandle,
        id: &str,
        todos: &[Volumen],
        vista: &Vista,
    ) -> Despues {
        let Some(pedido) = volumenes::resolver(id, todos) else {
            // A tick macOS flipped on an item that no longer stands for
            // anything: put the menu back as it is.
            self.actualizar(app, todos, vista, true);
            return Despues::Nada;
        };
        match pedido {
            Pedido::Abrir(v) => {
                let _ = tauri_plugin_opener::open_path(&v.montaje, None::<&str>);
                Despues::Nada
            }
            Pedido::Analizar(v) => Despues::Analizar(v.montaje.clone(), v.nombre.clone()),
            Pedido::Expulsar(v) => {
                expulsar_con_confirmacion(app, v.clone());
                Despues::Nada
            }
            Pedido::Mostrar(vol) => {
                self.ajustes.lock().unwrap().alternar_oculto(vol);
                self.guardar();
                self.actualizar(app, todos, vista, true);
                Despues::Nada
            }
            Pedido::Externos => {
                {
                    let mut a = self.ajustes.lock().unwrap();
                    a.externos = !a.externos;
                }
                self.guardar();
                self.actualizar(app, todos, vista, true);
                Despues::Nada
            }
            Pedido::Barra(vol) => {
                self.ajustes.lock().unwrap().barra = vol.map(str::to_string);
                self.guardar();
                self.actualizar(app, todos, vista, true);
                Despues::Barra
            }
        }
    }
}

fn expulsar_con_confirmacion(app: &AppHandle, v: Volumen) {
    let a = app.clone();
    app.dialog()
        .message(tf(
            "Cierra antes lo que tengas abierto en «{}». macOS no deja expulsar un disco en uso.",
            &[&v.nombre],
        ))
        .title(tf("¿Expulsar «{}»?", &[&v.nombre]))
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            t("Expulsar").into(),
            t("Cancelar").into(),
        ))
        .show(move |si| {
            if !si {
                return;
            }
            std::thread::spawn(move || {
                #[cfg(target_os = "macos")]
                let r = volumenes::expulsar(&v.montaje);
                #[cfg(not(target_os = "macos"))]
                let r: Result<(), String> = Err(t("solo en macOS").into());
                if let Err(e) = r {
                    a.dialog()
                        .message(e)
                        .title(tf("No se pudo expulsar «{}»", &[&v.nombre]))
                        .kind(MessageDialogKind::Warning)
                        .show(|_| {});
                }
            });
        });
}
