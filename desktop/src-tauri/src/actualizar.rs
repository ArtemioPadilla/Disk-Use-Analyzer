//! R2: in-app updates, through `tauri-plugin-updater`.
//!
//! Updates are signed with a Tauri key (minisign), not with Apple: the public
//! half is `plugins.updater.pubkey` in `tauri.conf.json`, the private half
//! never enters the repository. With no public key, or when not running from
//! a `.app`, the updater is off (`Estado::Apagado`) and never even asks
//! GitHub.
//!
//! Nothing is installed without a yes in a native dialog. The only network
//! call is to the endpoint in `tauri.conf.json` (the repository's GitHub
//! releases), made on its own only while `Ajustes::actualizar_auto` is on.
//!
//! The decisions (versions, schedule, texts) live in `logica`, which has no
//! Tauri in it and is tested on its own.

pub mod logica;
pub use logica::*;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use tauri::AppHandle;

use crate::textos::{t, tf};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The plugin, with `es_mas_nueva` in place of its own comparison, so a
/// prerelease is never offered whatever `latest.json` says.
pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new()
        .default_version_comparator(|actual, remota| {
            es_mas_nueva(&actual.to_string(), &remota.version.to_string())
        })
        .build()
}

type AlCambiar = Box<dyn Fn(&AppHandle, &Estado) + Send + Sync>;

/// The updater's state, shared by the schedule, the menu and the panel.
pub struct Actualizador {
    arranque: Instant,
    estado: Mutex<Estado>,
    /// When the last check ended (wall clock, so a sleeping Mac still checks
    /// once a day) and whether it failed.
    ultima: Mutex<Option<(SystemTime, bool)>>,
    /// The update the last check found, ready to download.
    pendiente: Mutex<Option<Update>>,
    al_cambiar: AlCambiar,
}

impl Actualizador {
    /// `empaquetada`: running from a `.app` (an update replaces the bundle;
    /// from `cargo run` there is none). `al_cambiar` runs after every change
    /// of state, on whatever thread made it: it must not block, and anything
    /// that touches the menu has to hop to the main thread.
    pub fn nuevo(
        app: &AppHandle,
        empaquetada: bool,
        al_cambiar: impl Fn(&AppHandle, &Estado) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let encendido = empaquetada && clave_configurada(app.config().plugins.0.get("updater"));
        Arc::new(Self {
            arranque: Instant::now(),
            estado: Mutex::new(if encendido {
                Estado::Inactivo
            } else {
                Estado::Apagado
            }),
            ultima: Mutex::new(None),
            pendiente: Mutex::new(None),
            al_cambiar: Box::new(al_cambiar),
        })
    }

    pub fn estado(&self) -> Estado {
        self.estado.lock().unwrap().clone()
    }

    fn poner(&self, app: &AppHandle, e: Estado) {
        *self.estado.lock().unwrap() = e.clone();
        (self.al_cambiar)(app, &e);
    }

    /// Moves from `desde` to `a` only if the state still allows it, in one
    /// lock, so two checks or two installs never run at once.
    fn pasar(&self, app: &AppHandle, desde: impl Fn(&Estado) -> bool, a: Estado) -> bool {
        {
            let mut e = self.estado.lock().unwrap();
            if !desde(&e) {
                return false;
            }
            *e = a.clone();
        }
        (self.al_cambiar)(app, &a);
        true
    }

    /// The automatic checks: a minute after launch, then once a day, only
    /// while `activada()` says so (read each time, so the menu's check box
    /// takes effect at once). Does nothing when the updater is off.
    pub fn programar(
        self: &Arc<Self>,
        app: &AppHandle,
        activada: impl Fn() -> bool + Send + 'static,
    ) {
        if self.estado() == Estado::Apagado {
            return;
        }
        let yo = Arc::clone(self);
        let app = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(60));
            let ultima = yo.ultima.lock().unwrap().map(|(cuando, fallo)| Ultima {
                // A clock set backwards counts as "long ago": check.
                hace: SystemTime::now().duration_since(cuando).unwrap_or(CADA),
                fallo,
            });
            if toca_comprobar(activada(), yo.arranque.elapsed(), ultima) {
                yo.buscar(&app, false);
            }
        });
    }

    /// Asks the endpoint whether there is a newer version. `manual`: the user
    /// asked from the menu, so "nothing new" and failures are said in a
    /// dialog; an automatic check stays quiet. Never downloads anything.
    pub fn buscar(self: &Arc<Self>, app: &AppHandle, manual: bool) {
        let previo = self.estado();
        let libre = |e: &Estado| {
            matches!(
                e,
                Estado::Inactivo | Estado::Fallo(_) | Estado::Disponible { .. }
            )
        };
        if !self.pasar(app, libre, Estado::Buscando) {
            return;
        }
        let yo = Arc::clone(self);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let resultado = match app.updater() {
                Ok(u) => u.check().await,
                Err(e) => Err(e),
            };
            *yo.ultima.lock().unwrap() = Some((SystemTime::now(), resultado.is_err()));
            match resultado {
                Ok(Some(update)) => {
                    let version = update.version.clone();
                    *yo.pendiente.lock().unwrap() = Some(update);
                    yo.poner(&app, Estado::Disponible { version });
                }
                Ok(None) => {
                    *yo.pendiente.lock().unwrap() = None;
                    yo.poner(&app, Estado::Inactivo);
                    if manual {
                        avisar(
                            &app,
                            t("No hay actualizaciones"),
                            &tf(
                                "Tienes la versión más reciente ({}).",
                                &[&app.package_info().version],
                            ),
                        );
                    }
                }
                Err(e) => {
                    eprintln!("Buscar actualizaciones: {e}");
                    // A failed check does not hide an update already found.
                    let siguiente = match previo {
                        Estado::Disponible { .. } => previo,
                        _ => {
                            Estado::Fallo(t("No se pudo comprobar si hay versiones nuevas.").into())
                        }
                    };
                    yo.poner(&app, siguiente);
                    if manual {
                        avisar(
                            &app,
                            t("No se pudo buscar actualizaciones"),
                            &tf("Comprueba la conexión e inténtalo más tarde.\n\n{}", &[&e]),
                        );
                    }
                }
            }
        });
    }

    /// «Instalar y reiniciar…»: a native confirmation first, and only on yes
    /// the download, its signature check, the install and the restart.
    /// `antes_de_reiniciar` runs once the new version is in place and just
    /// before the restart: cancel the analysis or cleanup in progress, stop
    /// the web server. If the user says no, or anything fails, nothing
    /// changes on disk and the update stays offered.
    pub fn instalar(
        self: &Arc<Self>,
        app: &AppHandle,
        antes_de_reiniciar: impl FnOnce() + Send + 'static,
    ) {
        let Estado::Disponible { version } = self.estado() else {
            return;
        };
        let yo = Arc::clone(self);
        let a = app.clone();
        app.dialog()
            .message(texto_confirmacion(&version))
            .title(tf("¿Instalar la versión {}?", &[&version]))
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancelCustom(
                t("Instalar y reiniciar").into(),
                t("Cancelar").into(),
            ))
            .show(move |si| {
                if si {
                    yo.descargar_e_instalar(&a, version, antes_de_reiniciar);
                }
            });
    }

    fn descargar_e_instalar(
        self: &Arc<Self>,
        app: &AppHandle,
        version: String,
        antes_de_reiniciar: impl FnOnce() + Send + 'static,
    ) {
        let Some(update) = self.pendiente.lock().unwrap().clone() else {
            return;
        };
        let la_misma = |e: &Estado| matches!(e, Estado::Disponible { version: v } if *v == version);
        let empieza = Estado::Instalando {
            version: version.clone(),
            porcentaje: None,
        };
        if update.version != version || !self.pasar(app, la_misma, empieza) {
            return;
        }
        let yo = Arc::clone(self);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let mut descargado = 0u64;
            let mut visto = None;
            let resultado = update
                .download_and_install(
                    |trozo, total| {
                        descargado += trozo as u64;
                        let p = porcentaje(descargado, total);
                        if p != visto {
                            visto = p;
                            yo.poner(
                                &app,
                                Estado::Instalando {
                                    version: version.clone(),
                                    porcentaje: p,
                                },
                            );
                        }
                    },
                    || {
                        yo.poner(
                            &app,
                            Estado::Instalando {
                                version: version.clone(),
                                porcentaje: Some(100),
                            },
                        )
                    },
                )
                .await;
            match resultado {
                Ok(()) => {
                    antes_de_reiniciar();
                    app.restart();
                }
                Err(e) => {
                    eprintln!("Instalar la actualización {version}: {e}");
                    yo.poner(&app, Estado::Disponible { version });
                    avisar(&app, t("No se instaló la actualización"), &texto_error(&e));
                }
            }
        });
    }

    /// «Actualización disponible: vX»: the release notes on GitHub.
    pub fn ver_novedades(&self) {
        if let Estado::Disponible { version } = self.estado() {
            let _ = tauri_plugin_opener::open_url(url_novedades(&version), None::<&str>);
        }
    }
}

fn texto_error(e: &tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => t(
            "La descarga no pasó la comprobación de firma, así que no se instaló nada. \
             Sigues con la versión que tenías.",
        )
        .into(),
        otro => tf(
            "No se pudo descargar o instalar. Sigues con la versión que tenías.\n\n{}",
            &[&otro],
        ),
    }
}

fn avisar(app: &AppHandle, titulo: &str, texto: &str) {
    app.dialog()
        .message(texto)
        .title(titulo)
        .kind(MessageDialogKind::Info)
        .show(|_| {});
}
