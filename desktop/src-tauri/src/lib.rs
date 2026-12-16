use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub mod actividad;
pub mod actualizar;
pub mod ajustes;
pub mod analisis;
pub mod anillo;
pub mod avisos;
pub mod barra;
pub mod bateria;
pub mod bluetooth;
pub mod categorias;
pub mod cpu;
pub mod crecimiento;
pub mod desglose;
pub mod dialogo;
pub mod disk;
pub mod estado;
pub mod estado_panel;
pub mod gpu;
pub mod historial;
pub mod iconos;
pub mod ioreg;
pub mod item_actividad;
pub mod latencia;
pub mod liberar;
pub mod memoria;
pub mod menu_nativo;
pub mod monitor;
pub mod muestreo;
pub mod notificar;
pub mod panel;
pub mod plantilla;
pub mod prediccion;
pub mod primera_vez;
pub mod procesos;
pub mod progreso;
pub mod ram;
pub mod red;
pub mod red_apps;
pub mod red_menu;
pub mod red_opciones;
pub mod reglas;
pub mod seguro;
pub mod sensores;
pub mod servidor;
pub mod smart;
pub mod textos;
pub mod vista;
pub mod volumenes;
pub mod volumenes_app;

use ajustes::{Ajustes, Atajo, Etiqueta, PaletaId};
use analisis::AnalisisManager;
use categorias::{Categoria, Reparto};
use disk::DiskUsage;
use estado_panel::EstadoPanel;
use historial::{Historial, Metrica};
use liberar::Liberador;
use muestreo::{Demanda, Despertador, Lector, Muestra, Pestana, Planificador, Ultimas};
use panel::Panel;
use servidor::Servidor;
use textos::{t, tf};
use vista::Vista;

/// How often the category split is re-measured. It runs `du` over the cache
/// folders (and, with Full Disk Access, the user's folders), which takes
/// seconds and spins the disk; the split changes slowly, the free gap is the
/// part that has to be live, and that one is redrawn on every tick anyway.
const INTERVALO_CATEGORIAS: Duration = Duration::from_secs(30 * 60);

/// Time between frames of the "working" sweep: a turn every ~1.4 s.
const FOTOGRAMA: Duration = Duration::from_millis(120);

/// Whether this process is running from a packaged `.app` bundle.
///
/// Launch-at-login registers the path of the running executable. From
/// `cargo run` or a test, that path is a `target/debug` binary, and
/// registering it would leave a login item pointing at a build artefact.
fn es_app_empaquetada(ejecutable: &std::path::Path) -> bool {
    ejecutable
        .to_string_lossy()
        .contains(".app/Contents/MacOS/")
}

/// Turns launch-at-login on the first time the packaged app runs, and from
/// then on respects whatever the user chose in the menu. Returns whether it is
/// on.
///
/// The user asked for the app to start with the computer: it didn't after a
/// reboot, so they never saw the disk filling up. On by default for that
/// reason — but only once, via a marker file, so switching it off sticks.
fn configurar_arranque(app: &tauri::App) -> bool {
    let auto = app.autolaunch();
    let Some(dir) = app.path().app_config_dir().ok() else {
        return auto.is_enabled().unwrap_or(false);
    };
    let marcador = dir.join("arranque-configurado");
    if !marcador.exists() {
        let _ = auto.enable();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&marcador, "");
    } else if auto.is_enabled().unwrap_or(false) {
        // Re-register every launch so the login item follows the app if it
        // was moved or replaced by an update.
        let _ = auto.enable();
    }
    auto.is_enabled().unwrap_or(false)
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

fn cifra(bytes: u64) -> String {
    textos::decimal(format!("{:.1}", gb(bytes)))
}

/// The free figure leads: it's the number that actually drives
/// `estado::classify`'s thresholds (25 GB / 75 GB), so it's the one that
/// explains *why* the icon is the color it is.
fn texto_libre(u: &DiskUsage) -> String {
    let base = tf(
        "{} GB libres de {} GB",
        &[&cifra(u.available), &cifra(u.total)],
    );
    // Purgeable space is shown apart, never added to the free figure: like
    // swap, it is disk the user can neither see in Finder nor delete, and
    // macOS gives it back only when it decides to.
    if gb(u.purgeable) >= 1.0 {
        tf("{} (+{} GB purgables)", &[&base, &cifra(u.purgeable)])
    } else {
        base
    }
}

fn color_de(c: Categoria, colores: &ajustes::Colores) -> ajustes::Rgb {
    match c {
        Categoria::Docker => colores.docker,
        Categoria::Caches => colores.caches,
        Categoria::Tuyo => colores.tuyo,
        Categoria::Resto => colores.resto,
    }
}

fn icono_punto(c: Categoria, colores: &ajustes::Colores) -> Option<Image<'static>> {
    Image::from_bytes(&anillo::png_punto(color_de(c, colores))?).ok()
}

/// One menu row per category, in the ring's order.
type FilasCategorias = Vec<(Categoria, Submenu<tauri::Wry>)>;

fn poner_puntos(filas: &FilasCategorias, colores: &ajustes::Colores) {
    for (c, item) in filas {
        let _ = item.set_icon(icono_punto(*c, colores));
    }
}

/// Adds or removes a row below the scan status. There is no hidden state for
/// a menu item, and an empty line would look like a glitch.
fn poner_fila(
    menu: &Menu<tauri::Wry>,
    item: &MenuItem<tauri::Wry>,
    puesta: &AtomicBool,
    texto: Option<&str>,
) {
    match texto {
        Some(t) => {
            let _ = item.set_text(t);
            if !puesta.swap(true, Ordering::SeqCst) {
                let estado = menu
                    .items()
                    .ok()
                    .and_then(|v| v.iter().position(|i| i.id().as_ref() == ID_ESTADO));
                if let Some(pos) = estado {
                    let _ = menu.insert(item, pos + 1);
                }
            }
        }
        None => {
            if puesta.swap(false, Ordering::SeqCst) {
                let _ = menu.remove(item);
            }
        }
    }
}

const ID_ESTADO: &str = "estado_analisis";

/// How many apps the swap submenu offers to close.
const APPS_DE_SWAP: usize = 3;

/// Rebuilds the swap submenu, only when it says something new.
fn poner_swap(
    app: &tauri::AppHandle,
    submenu: &Submenu<tauri::Wry>,
    actuales: &mut Vec<liberar::Fila>,
    cerrables: &[(String, u64)],
) {
    let nuevas = liberar::filas_swap(cerrables);
    if nuevas != *actuales {
        liberar::poner_filas(app, submenu, &nuevas);
        *actuales = nuevas;
    }
}

/// The rows a scan touches.
#[derive(Clone)]
struct FilasAnalisis {
    app: tauri::AppHandle,
    vista: Arc<Vista>,
    hay_motor: bool,
    menu: Menu<tauri::Wry>,
    analizar: Submenu<tauri::Wry>,
    estado: MenuItem<tauri::Wry>,
    detalle: MenuItem<tauri::Wry>,
    detalle_puesta: Arc<AtomicBool>,
    cancelar: MenuItem<tauri::Wry>,
    cancelar_puesta: Arc<AtomicBool>,
    informe: MenuItem<tauri::Wry>,
}

impl FilasAnalisis {
    /// Writes the scan's buttons for the panel: the same ones the menu has
    /// enabled right now.
    fn publicar(&self, corriendo: bool) {
        let libre = self.hay_motor && !corriendo;
        let mut filas = vec![
            vista::accion("analizar:disco", t("Disco completo"), libre),
            vista::accion("analizar:personal", t("Carpeta personal"), libre),
            vista::accion("analizar:elegir", t("Elegir carpeta…"), libre),
        ];
        if corriendo {
            filas.push(vista::accion("cancelar", t("Cancelar análisis"), true));
        }
        filas.push(vista::accion(
            "ultimo_informe",
            t("Ver último resultado"),
            analisis::ruta_informe().exists(),
        ));
        self.vista.poner_grupo(
            vista::grupo::ANALISIS,
            vista::GrupoVista {
                filas,
                ..vista::GrupoVista::default()
            },
        );
        let mut a = self.vista.foto().analisis;
        a.analizando = corriendo;
        self.vista.poner_analisis(a);
        avisar_panel(&self.app);
    }

    /// The status line, in the menu and in the panel.
    fn poner_estado(&self, texto: &str, detalle: Option<&str>) {
        let _ = self.estado.set_text(texto);
        self.vista.poner_estado_analisis(texto, detalle);
    }

    fn empieza(&self) {
        let _ = self.analizar.set_enabled(false);
        let _ = self.cancelar.set_enabled(true);
        poner_fila(
            &self.menu,
            &self.cancelar,
            &self.cancelar_puesta,
            Some(t("Cancelar análisis")),
        );
        self.publicar(true);
    }

    fn termina(&self) {
        let _ = self.analizar.set_enabled(true);
        poner_fila(&self.menu, &self.detalle, &self.detalle_puesta, None);
        poner_fila(&self.menu, &self.cancelar, &self.cancelar_puesta, None);
        let _ = self.informe.set_enabled(analisis::ruta_informe().exists());
        self.publicar(false);
    }
}

/// Starts a scan of `ruta` and keeps the menu up to date until it ends.
fn iniciar_analisis(
    app: &tauri::AppHandle,
    manager: &Arc<AnalisisManager>,
    filas: &FilasAnalisis,
    liberador: &Arc<Liberador>,
    ruta: &std::path::Path,
    nombre: &str,
) {
    if manager.is_running() {
        return;
    }
    let pintor = app.try_state::<Arc<Pintor>>().map(|p| Arc::clone(&p));
    let pintor_fin = pintor.clone();
    let liberador_fin = Arc::clone(liberador);
    let filas_fin = filas.clone();
    let app_fin = app.clone();
    let nombre_fin = nombre.to_string();
    // Held while writing the status line, and set once the scan is over: the
    // progress thread and the start below must never overwrite the final
    // summary.
    let terminado = Arc::new(Mutex::new(false));
    let terminado_fin = Arc::clone(&terminado);
    // Before `start`, not after: a scan that ends at once would otherwise stop
    // the sweep before it began, and leave it spinning for good.
    if let Some(p) = pintor.as_ref() {
        p.animar();
    }
    filas.empieza();
    let inicio = manager.start(ruta, move |resultado| {
        let mut fin = terminado_fin.lock().unwrap();
        *fin = true;
        filas_fin.poner_estado(&resultado.resumen(), None);
        // Says what the report is of: a volume, a folder, the whole disk.
        let _ = filas_fin
            .informe
            .set_text(tf("Ver último resultado: {}", &[&nombre_fin]));
        filas_fin.termina();
        drop(fin);
        menu_nativo::aplicar(&app_fin);
        if let Some(p) = pintor_fin {
            p.parar();
        }
        liberador_fin.refrescar();
    });
    match inicio {
        Ok(()) => {
            let filas = filas.clone();
            let manager = Arc::clone(manager);
            let app = app.clone();
            let poner = move |estado: &str, cuentas: Option<&str>| {
                let fin = terminado.lock().unwrap();
                if !*fin {
                    filas.poner_estado(estado, cuentas);
                    poner_fila(&filas.menu, &filas.detalle, &filas.detalle_puesta, cuentas);
                    menu_nativo::aplicar(&app);
                    avisar_panel(&app);
                }
                !*fin
            };
            poner(&tf("Analizando {}…", &[&nombre]), None);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(p) = manager.progreso() else {
                    if manager.is_running() {
                        continue;
                    }
                    break;
                };
                let (estado, cuentas) = p.lineas();
                if !poner(&estado, cuentas.as_deref()) {
                    break;
                }
            });
        }
        Err(e) => {
            if let Some(p) = pintor.as_ref() {
                p.parar();
            }
            filas.termina();
            filas.poner_estado(&tf("No se pudo iniciar: {}", &[&e]), None);
            menu_nativo::aplicar(app);
        }
    }
}

fn icono_anillo(uso: &DiskUsage, reparto: &Reparto, ajustes: &Ajustes) -> Option<Image<'static>> {
    let t = anillo::trozos(uso, reparto, &ajustes.colores());
    Image::from_bytes(&anillo::png(&t)?).ok()
}

/// Draws the tray: the ring and the text beside it. Shared by the poller,
/// the category measurer and the menu, so a change of palette or label shows
/// at once instead of on the next tick.
struct Pintor {
    tray: TrayIcon,
    ajustes: Arc<Mutex<Ajustes>>,
    reparto: Arc<Mutex<Reparto>>,
    /// What is on screen now. Redrawing only on change: swapping the tray
    /// image every 5 s makes it flicker on some macOS versions.
    ultimo: Mutex<(Vec<anillo::Trozo>, String)>,
    /// How many things (a scan, a cleanup) want the sweep running now.
    animando: AtomicUsize,
    /// Whether the thread that draws the sweep is alive, so a quick
    /// stop-start never ends up with two of them.
    hilo_animacion: AtomicBool,
    /// How full the ring is while a cleanup runs. `None` means the length of
    /// the work is unknown, which is what the sweep says.
    llenado: Mutex<Option<f64>>,
    /// Asks for the category split to be measured again now. Holds one request:
    /// several while a measure runs come to the same new measure.
    remedir: mpsc::SyncSender<()>,
    /// What VoiceOver reads for the icon, set only when it changes.
    voz: Mutex<String>,
    /// The figures of the volume chosen for the bar, when it is not the
    /// boot one. Its ring has no categories: they are measured on the boot
    /// volume only.
    volumen: Mutex<Option<DiskUsage>>,
    /// Measurements paused: the ring fades and the text says so.
    pausado: Arc<AtomicBool>,
    /// The latest readings, for the label's `$lectura`, `$cpu%`…
    ultimas: Arc<Mutex<Ultimas>>,
}

/// What the alert rules compare against, from the latest readings.
fn entrada_reglas(
    uso: &DiskUsage,
    u: &Ultimas,
    caidas_gb: Vec<(u32, f64)>,
    app: &tauri::AppHandle,
) -> reglas::Entrada {
    let dias = leer_historial(app).tendencia.map(|t| t.dias);
    reglas::Entrada {
        libre_gb: Some(gb(uso.available)),
        usado_pct: Some(uso.percent),
        swap_gb: u.swap.map(gb),
        presion: u
            .memoria
            .as_ref()
            .and_then(|m| m.presion.as_ref())
            .map(|p| match p {
                estado_panel::Presion::Normal => 0,
                estado_panel::Presion::Aviso => 1,
                estado_panel::Presion::Critica => 2,
            }),
        // Unknown both before the first reading and on a disk that does not
        // report its health.
        salud_revisar: u
            .salud
            .flatten()
            .map(|s| smart::veredicto(&s) == smart::Veredicto::Revisar),
        caidas_gb,
        // Known history and no trend means the disk is not filling up.
        dias_hasta_lleno: match dias {
            Some(d) => Some(d),
            None if u.disco.is_some() => Some(f64::INFINITY),
            None => None,
        },
        volumenes: u
            .volumenes
            .iter()
            .flatten()
            .filter(|v| v.total > 0)
            .map(|v| reglas::VolumenEntrada {
                id: v.id.clone(),
                nombre: v.nombre.clone(),
                libre_gb: gb(v.libre),
                usado_pct: v.total.saturating_sub(v.libre) as f64 / v.total as f64 * 100.0,
            })
            .collect(),
        // Only a recent reading, and only with a battery.
        bateria: bateria::para_reglas(u.bateria.as_ref(), u.bateria_leida.map(|t| t.elapsed())),
    }
}

/// What a label template can show, from the disk shown in the bar and the
/// latest readings of everything else.
fn valores_etiqueta(uso: &DiskUsage, u: &Ultimas) -> plantilla::Valores {
    let tasa = u.actividad.as_ref().and_then(|discos| {
        discos.iter().filter_map(|d| d.actual).fold(None, |acc, t| {
            let (l, e) = acc.unwrap_or((0.0, 0.0));
            Some((l + t.lectura, e + t.escritura))
        })
    });
    plantilla::Valores {
        libre: Some(uso.available),
        usado: Some(uso.total.saturating_sub(uso.available)),
        total: Some(uso.total),
        purgable: Some(uso.purgeable),
        lectura: tasa.map(|t| t.0),
        escritura: tasa.map(|t| t.1),
        swap: u.swap,
        memoria_pct: u
            .memoria
            .as_ref()
            .filter(|m| m.desglose.total > 0)
            .map(|m| m.desglose.usada as f64 / m.desglose.total as f64 * 100.0),
        cpu_pct: u.cpu.as_ref().map(|c| c.total),
        bateria_pct: u.bateria.as_ref().and_then(|b| b.porcentaje),
        bajada: red::tasas_etiqueta(u.red.as_ref()).map(|t| t.bajada),
        subida: red::tasas_etiqueta(u.red.as_ref()).map(|t| t.subida),
        temp_c: u.sensores.as_ref().and_then(sensores::temperatura_cpu),
        gpu_pct: u.gpu.as_ref().and_then(gpu::uso_maximo),
    }
}

/// The text beside the ring: the usual one, plus how far a cleanup has got. The
/// usual one stays, since the free space is what a cleanup is there to change.
fn titulo_con_avance(habitual: &str, fraccion: Option<f64>) -> String {
    match fraccion {
        Some(f) if habitual.is_empty() => format!("{} %", (f * 100.0).floor() as u32),
        Some(f) => format!("{habitual} · {} %", (f * 100.0).floor() as u32),
        None => habitual.to_string(),
    }
}

/// Waits for the next pass over the categories. True when it is the periodic one,
/// which also lists what can be freed; a cleanup that asks for a pass has its own
/// way of doing that, and listing it twice would run the slow measures for nothing.
fn esperar_repaso(pedidos: &mpsc::Receiver<()>, tope: Duration) -> bool {
    !matches!(pedidos.recv_timeout(tope), Ok(()))
}

impl Pintor {
    fn pintar(&self, uso: &DiskUsage) {
        let ajustes = self.ajustes.lock().unwrap().clone();
        let otro = *self.volumen.lock().unwrap();
        let (uso, reparto) = match otro.as_ref() {
            Some(v) => (v, Reparto::default()),
            None => (uso, *self.reparto.lock().unwrap()),
        };
        let mut trozos = anillo::trozos(uso, &reparto, &ajustes.colores());
        let valores = valores_etiqueta(uso, &self.ultimas.lock().unwrap());
        let mut titulo = plantilla::render(ajustes.plantilla(), &valores).join("\n");
        if ajustes.tono_estado {
            anillo::tenir_libre(&mut trozos, anillo::color_libre(estado::classify(*uso)));
        }
        if self.pausado.load(Ordering::SeqCst) {
            trozos = anillo::atenuar(&trozos);
            titulo = if titulo.is_empty() {
                t("en pausa").into()
            } else {
                tf("{} · en pausa", &[&titulo])
            };
        }
        let voz = barra::etiqueta_accesible(gb(uso.available), estado::classify(*uso));
        {
            let mut actual = self.voz.lock().unwrap();
            if *actual != voz {
                #[cfg(target_os = "macos")]
                barra::poner_etiqueta_accesible(&self.tray, voz.clone());
                *actual = voz;
            }
        }
        let mut ultimo = self.ultimo.lock().unwrap();
        if ultimo.0 != trozos {
            // While the sweep runs it draws every frame from `ultimo`, so it
            // picks this change up on its own.
            if self.animando.load(Ordering::SeqCst) == 0 {
                self.poner_icono(anillo::png(&trozos));
            }
            ultimo.0 = trozos;
        }
        if ultimo.1 != titulo {
            // While a cleanup runs `llenar` writes the title, with this in it.
            if self.llenado.lock().unwrap().is_none() {
                self.poner_titulo(&titulo);
            }
            ultimo.1 = titulo;
        }
    }
}

impl Pintor {
    fn poner_icono(&self, png: Option<Vec<u8>>) {
        if let Some(img) = png.and_then(|b| Image::from_bytes(&b).ok()) {
            let _ = self.tray.set_icon(Some(img));
        }
    }

    /// Starts the sweep over the ring. Every call needs one `parar`.
    fn animar(self: &Arc<Self>) {
        self.animando.fetch_add(1, Ordering::SeqCst);
        if self.hilo_animacion.swap(true, Ordering::SeqCst) {
            return;
        }
        let yo = Arc::clone(self);
        std::thread::spawn(move || loop {
            let mut n = 0;
            while yo.animando.load(Ordering::SeqCst) > 0 {
                let trozos = yo.ultimo.lock().unwrap().0.clone();
                let llenado = *yo.llenado.lock().unwrap();
                yo.poner_icono(match llenado {
                    Some(f) => anillo::png_llenado(&trozos, f, n),
                    None => anillo::png_barrido(&trozos, n),
                });
                n = (n + 1) % anillo::FOTOGRAMAS;
                std::thread::sleep(FOTOGRAMA);
            }
            let trozos = yo.ultimo.lock().unwrap().0.clone();
            yo.poner_icono(anillo::png(&trozos));
            yo.hilo_animacion.store(false, Ordering::SeqCst);
            // Someone may have started it again between the loop seeing zero
            // and the flag going down; if so, keep going in this thread.
            if yo.animando.load(Ordering::SeqCst) == 0
                || yo.hilo_animacion.swap(true, Ordering::SeqCst)
            {
                break;
            }
        });
    }

    /// Fills the inner disc under the sweep and adds the percentage to the text
    /// beside it, or with `None` goes back to the sweep alone and the usual text.
    /// Drawn by the thread `animar` started. Called every second during a run, so the text also picks up
    /// the free space that `pintar` keeps up to date.
    fn llenar(&self, fraccion: Option<f64>) {
        *self.llenado.lock().unwrap() = fraccion;
        let habitual = self.ultimo.lock().unwrap().1.clone();
        self.poner_titulo(&titulo_con_avance(&habitual, fraccion));
    }

    /// One line as Tauri sets it; two, small and stacked, on the button.
    fn poner_titulo(&self, titulo: &str) {
        let _ = self.tray.set_title(Some(titulo));
        #[cfg(target_os = "macos")]
        if let Some((a, b)) = titulo.split_once('\n') {
            barra::poner_dos_lineas(&self.tray, a.to_string(), b.to_string());
        }
    }

    fn parar(&self) {
        let _ = self
            .animando
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
    }
}

fn como_menu(items: &[CheckMenuItem<tauri::Wry>]) -> Vec<&dyn IsMenuItem<tauri::Wry>> {
    items
        .iter()
        .map(|i| i as &dyn IsMenuItem<tauri::Wry>)
        .collect()
}

/// Makes a group of check items behave like radio buttons: macOS toggles the
/// clicked one on its own, so every item is set explicitly.
fn marcar_uno(items: &[CheckMenuItem<tauri::Wry>], elegido: usize) {
    for (i, item) in items.iter().enumerate() {
        let _ = item.set_checked(i == elegido);
    }
}

/// What `despachar` needs to run a menu id.
struct Mando {
    etiqueta_items: Vec<CheckMenuItem<tauri::Wry>>,
    paleta_items: Vec<CheckMenuItem<tauri::Wry>>,
    ajustes: Arc<Mutex<Ajustes>>,
    dir_ajustes: Option<std::path::PathBuf>,
    filas_categorias: FilasCategorias,
    arranque_item: CheckMenuItem<tauri::Wry>,
    manager: Arc<AnalisisManager>,
    servidor: Arc<Servidor>,
    motor_web: Option<analisis::Motor>,
    abrir_item: MenuItem<tauri::Wry>,
    filas_analisis: FilasAnalisis,
    liberador: Arc<Liberador>,
    empaquetada: bool,
    historial: Arc<Historial>,
    historial_item: CheckMenuItem<tauri::Wry>,
    dias_items: Vec<CheckMenuItem<tauri::Wry>>,
    intervalo_items: Vec<CheckMenuItem<tauri::Wry>>,
    pausa_item: CheckMenuItem<tauri::Wry>,
    atajo_items: Vec<CheckMenuItem<tauri::Wry>>,
    tono_item: CheckMenuItem<tauri::Wry>,
    actividad_item: CheckMenuItem<tauri::Wry>,
    secciones_items: Vec<CheckMenuItem<tauri::Wry>>,
    /// S7: Ajustes › Sistema › "Incluir auriculares".
    auriculares_item: CheckMenuItem<tauri::Wry>,
}

/// Ajustes › Sistema › "Incluir auriculares" (S7).
const ID_AURICULARES: &str = "sistema:auriculares";

/// The readers, what they last read, and what is on screen.
pub struct Muestreo {
    pub ultimas: Arc<Mutex<Ultimas>>,
    pub pausado: Arc<AtomicBool>,
    pub demanda: Arc<Mutex<Demanda>>,
    pub despertador: Despertador,
    /// The disk and swap interval (B1 makes it a setting).
    pub intervalo: Arc<Mutex<Duration>>,
    /// Keeps per-app disk use sampled with the panel closed, for "what grew"
    /// (D9).
    pub crecimiento: Arc<AtomicBool>,
    /// S4: the bar's label shows `$bateria%`, so the battery is read with
    /// the panel closed.
    pub bateria_en_barra: Arc<AtomicBool>,
    /// S7: Ajustes › Sistema › "Incluir auriculares" (`system_profiler`).
    pub auriculares: Arc<AtomicBool>,
    /// The label shows `$bajada`/`$subida`: network rates with the panel
    /// closed (S3).
    pub etiqueta_red: Arc<AtomicBool>,
    /// Ajustes › Red: public IP and Wi-Fi name, both off unless turned on.
    pub red_opciones: red_opciones::Opciones,
    /// The label shows `$temp` / `$gpu%`: their readers keep reading with
    /// the panel closed (S5, S6).
    pub etiqueta_temp: Arc<AtomicBool>,
    pub etiqueta_gpu: Arc<AtomicBool>,
    /// An active low-battery rule: the battery is read every minute with the
    /// panel closed (`reglas::vigila_bateria`).
    pub bateria_por_reglas: Arc<AtomicBool>,
    /// The history is recording: battery, network and the CPU's temperature
    /// are read once a minute with the panel closed, as the CPU is.
    pub para_historial: Arc<AtomicBool>,
    planificador: Mutex<Option<Planificador>>,
}

fn culpables_del_swap() -> Option<muestreo::Culpables> {
    memoria::medir_culpables(APPS_DE_SWAP)
}

impl Muestreo {
    fn nuevo() -> Self {
        let pausado = Arc::new(AtomicBool::new(false));
        let demanda = Arc::new(Mutex::new(Demanda::default()));
        let intervalo = Arc::new(Mutex::new(muestreo::INTERVALO_DISCO));
        let crecimiento = Arc::new(AtomicBool::new(false));
        let bateria_en_barra = Arc::new(AtomicBool::new(false));
        let auriculares = Arc::new(AtomicBool::new(false));
        let etiqueta_red = Arc::new(AtomicBool::new(false));
        let red_opciones = red_opciones::Opciones::default();
        let etiqueta_temp = Arc::new(AtomicBool::new(false));
        let etiqueta_gpu = Arc::new(AtomicBool::new(false));
        let bateria_por_reglas = Arc::new(AtomicBool::new(false));
        let para_historial = Arc::new(AtomicBool::new(false));
        let lectores: Vec<Box<dyn Lector>> = vec![
            Box::new(muestreo::LectorDisco {
                leer: disk::read,
                intervalo: Arc::clone(&intervalo),
            }),
            Box::new(muestreo::LectorSwap {
                leer: memoria::swap_usado,
                intervalo: Arc::clone(&intervalo),
            }),
            Box::new(muestreo::LectorCulpables {
                swap: memoria::swap_usado,
                medir: culpables_del_swap,
                umbral: (memoria::UMBRAL_SWAP_GB * (1u64 << 30) as f64) as u64,
                sin_nombre: false,
                intervalo_rapido: Arc::clone(&intervalo),
            }),
            Box::new(volumenes::LectorVolumenes {
                leer: volumenes::listar,
            }),
            Box::new(muestreo::LectorSalud::default()),
            Box::new(actividad::LectorActividad::nuevo()),
            Box::new(procesos::LectorUsoDisco::nuevo(Arc::clone(&crecimiento))),
            Box::new(ram::LectorMemoria::nuevo()),
            Box::new(ram::LectorMemoriaApps::nuevo()),
            Box::new(cpu::LectorCpu::nuevo()),
            Box::new(cpu::LectorCpuApps::nuevo()),
            // S4, S7: the Sistema tab.
            Box::new(bateria::LectorBateria::nuevo(
                Arc::clone(&bateria_en_barra),
                Arc::clone(&bateria_por_reglas),
                Arc::clone(&para_historial),
            )),
            Box::new(bluetooth::LectorBluetooth::nuevo(Arc::clone(&auriculares))),
            // S3: network.
            Box::new(
                red::LectorRed::nuevo(Arc::clone(&etiqueta_red))
                    .con_historial(Arc::clone(&para_historial)),
            ),
            Box::new(red::LectorRedInfo::nuevo(red_opciones.clone())),
            Box::new(red_apps::LectorRedApps::nuevo()),
            // S5, S6.
            Box::new(
                sensores::LectorSensores::nuevo(Arc::clone(&etiqueta_temp))
                    .con_historial(Arc::clone(&para_historial)),
            ),
            Box::new(gpu::LectorGpu::nuevo(Arc::clone(&etiqueta_gpu))),
        ];
        let planificador =
            Planificador::nuevo(lectores, Arc::clone(&pausado), Arc::clone(&demanda));
        Muestreo {
            ultimas: Arc::new(Mutex::new(Ultimas::default())),
            pausado,
            demanda,
            despertador: planificador.despertador(),
            intervalo,
            crecimiento,
            bateria_en_barra,
            auriculares,
            etiqueta_red,
            red_opciones,
            etiqueta_temp,
            etiqueta_gpu,
            bateria_por_reglas,
            para_historial,
            planificador: Mutex::new(Some(planificador)),
        }
    }

    fn arrancar(&self, salida: mpsc::Sender<Muestra>) {
        if let Some(p) = self.planificador.lock().unwrap().take() {
            p.arrancar(salida);
        }
    }
}

/// The swap submenu, for the panel.
fn poner_vista_swap(vista: &Vista, texto: &str, filas: &[liberar::Fila]) {
    vista.poner_grupo(
        vista::grupo::SWAP,
        vista::GrupoVista {
            titulo: texto.to_string(),
            resumen: None,
            filas: liberar::a_vista(filas, &[]),
        },
    );
}

/// "Mostrar en Finder" for an app a process reader found: the id carries the
/// icon id, and the path is only ever the one that reader registered.
const PREFIJO_REVELAR: &str = "revelar:";

fn id_revelar(app: &procesos::AppDe, iconos: &iconos::Iconos) -> Option<String> {
    let bundle = app.bundle.as_ref()?;
    Some(format!(
        "{PREFIJO_REVELAR}{}",
        iconos.registrar(std::path::Path::new(bundle))
    ))
}

fn id_cerrar(app: &procesos::AppDe) -> Option<String> {
    memoria::cerrable(app).then(|| format!("{}{}", liberar::PREFIJO_CERRAR, app.nombre))
}

/// The actions the Actividad, Memoria and CPU tabs may ask for, offered as a
/// menu group so the panel's tokens resolve to them and to nothing else.
fn poner_vista_procesos(vista: &Vista, iconos: &iconos::Iconos, u: &Ultimas) {
    let mut filas: Vec<vista::FilaVista> = ["disco", "memoria", "cpu", "red"]
        .into_iter()
        .map(|s| vista::accion(&monitor::id(s), t("Abrir Monitor de Actividad"), true))
        .collect();
    let apps = u
        .uso_disco
        .iter()
        .flat_map(|x| x.apps.iter().take(actividad::APPS_EN_PANEL).map(|(a, _)| a))
        .chain(
            u.memoria_apps
                .iter()
                .flat_map(|x| x.iter().take(ram::APPS_EN_PANEL).map(|(a, _)| a)),
        )
        .chain(
            u.cpu_apps
                .iter()
                .flat_map(|x| x.iter().take(cpu::APPS_EN_PANEL).map(|(a, _)| a)),
        );
    for app in apps {
        if let Some(id) = id_revelar(app, iconos) {
            filas.push(vista::accion(&id, t("Mostrar en Finder"), true));
        }
    }
    for (app, _) in u
        .memoria_apps
        .iter()
        .flat_map(|x| x.iter().take(ram::APPS_EN_PANEL))
    {
        if let Some(id) = id_cerrar(app) {
            filas.push(vista::accion(&id, &tf("Cerrar {}…", &[&app.nombre]), true));
        }
    }
    vista.poner_grupo(
        vista::grupo::PROCESOS,
        vista::GrupoVista {
            filas,
            ..vista::GrupoVista::default()
        },
    );
}

/// The panel id of the physical disk under a volume. It walks the IOKit
/// registry, and the panel asks on every update: kept per volume and BSD
/// name, which change together when a disk is unplugged and another takes
/// its name.
fn disco_de(v: &volumenes::Volumen) -> Option<String> {
    use std::collections::HashMap;
    static HECHOS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    let bsd = v.bsd.as_deref()?;
    let clave = format!("{}|{bsd}", v.id);
    let mut hechos = HECHOS.lock().unwrap();
    let hechos = hechos.get_or_insert_with(HashMap::new);
    if let Some(d) = hechos.get(&clave) {
        return d.clone();
    }
    let d = actividad::disco_de_volumen(bsd);
    hechos.insert(clave, d.clone());
    d
}

/// Everything the panel shows, right now.
fn estado_actual(app: &tauri::AppHandle) -> Option<EstadoPanel> {
    let muestreo = app.try_state::<Arc<Muestreo>>()?;
    let vista = app.try_state::<Arc<Vista>>()?;
    let pintor = app.try_state::<Arc<Pintor>>()?;
    let reparto = *pintor.reparto.lock().unwrap();
    let (colores, secciones, primera_vez_hecha, actualizar_auto) = {
        let a = pintor.ajustes.lock().unwrap();
        (
            a.colores(),
            a.secciones,
            a.primera_vez_hecha,
            a.actualizar_auto,
        )
    };
    let actualizacion = app
        .try_state::<Arc<actualizar::Actualizador>>()
        .and_then(|a| actualizar::accion_panel(&a.estado()));
    let ultimas = muestreo.ultimas.lock().unwrap().clone();
    let mut foto = vista.foto();
    if !secciones.desarrollo {
        for g in [
            vista::grupo::PROYECTOS,
            vista::grupo::WORKTREES,
            vista::grupo::AMBIENTES,
        ] {
            foto.grupos.remove(g);
        }
    }
    let version = app.package_info().version.to_string();
    Some(estado_panel::construir(estado_panel::Entrada {
        ultimas: &ultimas,
        reparto: &reparto,
        reparto_medido: reparto != Reparto::default(),
        colores: &colores,
        foto: &foto,
        version_app: &version,
        idioma: textos::actual().codigo().to_string(),
        pausado: muestreo.pausado.load(Ordering::SeqCst),
        pestanas: primera_vez::pestanas(&secciones),
        extras: {
            let leido = leer_historial(app);
            let volumenes = ultimas.volumenes.as_ref().map(|todos| {
                let (ocultos, externos) = app
                    .try_state::<Arc<volumenes_app::MenuVolumenes>>()
                    .map(|m| {
                        let a = m.ajustes.lock().unwrap();
                        (a.ocultos.clone(), a.externos)
                    })
                    .unwrap_or((Vec::new(), true));
                volumenes::panel(
                    &volumenes::visibles(todos, &ocultos, externos),
                    &foto,
                    &disco_de,
                )
            });
            let iconos = app.try_state::<Arc<iconos::Iconos>>();
            let iconos = iconos.as_deref().map(Arc::as_ref);
            let icono = |r: &std::path::Path| {
                iconos
                    .map(|i| i.registrar(r))
                    .unwrap_or_else(|| iconos::id_de(r))
            };
            let ver = |a: &procesos::AppDe| iconos.and_then(|i| id_revelar(a, i));
            let actividad = ultimas.actividad.as_ref().map(|discos| {
                actividad::actividad_panel(discos, ultimas.uso_disco.as_ref(), &icono, &ver)
            });
            let memoria = ultimas.memoria.as_ref().map(|t| {
                ram::memoria_panel(
                    t,
                    ultimas.swap,
                    ultimas.memoria_apps.as_deref(),
                    leido.memoria.clone(),
                    &icono,
                )
            });
            let cpu = ultimas.cpu.as_ref().map(|t| {
                let mut p =
                    cpu::cpu_panel(t, ultimas.cpu_apps.as_deref(), leido.cpu.clone(), &icono);
                p.gpu = ultimas.gpu.as_ref().and_then(gpu::gpu_panel);
                p
            });
            let red = red::red_panel(
                ultimas.red.as_ref(),
                ultimas.red_info.as_ref(),
                ultimas.red_apps.as_deref(),
                &icono,
            );
            // S5: the SMART temperature (D5) covers the SSD when no live
            // sensor does.
            let sensores = ultimas.sensores.as_ref().map(|l| {
                let smart = ultimas
                    .salud
                    .flatten()
                    .and_then(|s| s.temperatura_c)
                    .map(f64::from);
                sensores::sensores_panel(l, smart)
            });
            estado_panel::Extras {
                dias_hasta_lleno: leido.tendencia.map(|t| t.dias),
                historial: leido.panel,
                actividad,
                memoria,
                cpu,
                bateria: ultimas.bateria.as_ref().map(bateria::bateria_panel),
                bluetooth: ultimas.bluetooth.as_deref().map(bluetooth::bluetooth_panel),
                red,
                sensores,
                volumenes,
                salud: estado_panel::salud_de(&ultimas),
                avisos: Some(estado_panel::id_panel(ID_REGLAS)),
                primera_vez: (!primera_vez_hecha).then(|| {
                    primera_vez::panel(analisis::hay_acceso_total_al_disco(), actualizar_auto)
                }),
                actualizacion,
            }
        },
    }))
}

/// What the history says, read at most once a minute: the panel asks on every
/// update, and the trend moves on a scale of hours.
#[derive(Default, Clone)]
struct LecturaHistorial {
    cuando: Option<std::time::Instant>,
    panel: Option<estado_panel::HistorialPanel>,
    tendencia: Option<prediccion::Tendencia>,
    memoria: Option<estado_panel::HistorialMemoria>,
    cpu: Option<Vec<estado_panel::Punto>>,
}

#[derive(Default)]
struct CacheHistorial(Mutex<LecturaHistorial>);

const VIDA_LECTURA_HISTORIAL: Duration = Duration::from_secs(60);

fn leer_historial(app: &tauri::AppHandle) -> LecturaHistorial {
    let Some(cache) = app.try_state::<Arc<CacheHistorial>>() else {
        return LecturaHistorial::default();
    };
    {
        let c = cache.0.lock().unwrap();
        if c.cuando
            .is_some_and(|t| t.elapsed() < VIDA_LECTURA_HISTORIAL)
        {
            return c.clone();
        }
    }
    let total = app
        .try_state::<Arc<Muestreo>>()
        .and_then(|m| m.ultimas.lock().unwrap().disco.map(|d| d.total));
    let leido = app
        .try_state::<Arc<Historial>>()
        .filter(|h| h.activo())
        .and_then(|h| h.lector())
        .map(|base| leer_base(&base, total.unwrap_or(0)))
        .unwrap_or_default();
    let leido = LecturaHistorial {
        cuando: Some(std::time::Instant::now()),
        ..leido
    };
    *cache.0.lock().unwrap() = leido.clone();
    leido
}

fn leer_base(base: &historial::Base, total: u64) -> LecturaHistorial {
    let ahora = historial::ahora();
    let dia = ahora - 24 * 3600;
    let tres_dias = ahora - 72 * 3600;
    let serie = |m, desde| base.serie(m, "", desde, ahora + 1).unwrap_or_default();
    let libre_72 = historial::agrupar(&serie(Metrica::Libre, tres_dias), historial::ANCHO_GRUESO);
    let limpiezas = base
        .eventos("limpieza", tres_dias, ahora + 1)
        .unwrap_or_default();
    let tendencia = prediccion::tendencia(
        &libre_72
            .iter()
            .filter_map(|p| Some((p.t, p.v?)))
            .collect::<Vec<_>>(),
        &limpiezas
            .iter()
            .filter_map(|e| Some((e.ts, u64::try_from(e.bytes?).ok()?)))
            .collect::<Vec<_>>(),
        ahora,
        total,
    );
    let libre = serie(Metrica::Libre, dia);
    let panel = (!libre.is_empty()).then(|| {
        estado_panel::historial_panel(
            &libre,
            &serie(Metrica::Purgable, dia),
            &limpiezas
                .into_iter()
                .filter(|e| e.ts >= dia)
                .collect::<Vec<_>>(),
            tendencia.as_ref(),
            Some(estado_panel::id_panel(ID_MONITOR)),
        )
    });
    let no_vacia = |m| Some(serie(m, dia)).filter(|p| !p.is_empty());
    let memoria = no_vacia(Metrica::Memoria).map(|m| estado_panel::HistorialMemoria {
        memoria: estado_panel::serie_panel(&m),
        swap: estado_panel::serie_panel(&serie(Metrica::Swap, dia)),
    });
    let cpu = no_vacia(Metrica::Cpu).map(|c| estado_panel::serie_panel(&c));
    LecturaHistorial {
        cuando: None,
        panel,
        tendencia,
        memoria,
        cpu,
    }
}

/// Opens the analyzer on its history page.
const ID_MONITOR: &str = "ir:/monitor";

/// Opens the analyzer where the alert rules are edited.
const ID_REGLAS: &str = "ir:/settings#avisos";

/// Sends the panel what changed, only while it is open: nobody reads it
/// otherwise, and building it costs a copy of everything.
pub fn avisar_panel(app: &tauri::AppHandle) {
    let abierto = app.try_state::<Arc<Panel>>().is_some_and(|p| p.visible());
    if !abierto {
        return;
    }
    if let Some(e) = estado_actual(app) {
        let _ = app.emit_to(panel::ETIQUETA, "panel:estado", e);
    }
}

/// The second menu-bar item (B3): created or removed as the setting says,
/// with no restart.
fn poner_item_actividad(app: &tauri::AppHandle, si: bool) {
    let Some(estado) = app.try_state::<Arc<Mutex<item_actividad::Estado>>>() else {
        return;
    };
    let existe = app.tray_by_id(item_actividad::ID).is_some();
    let paso = estado.lock().unwrap().poner(si, existe);
    match paso {
        item_actividad::Paso::Crear => {
            let (a, b) = item_actividad::lineas(None);
            let creado = TrayIconBuilder::with_id(item_actividad::ID)
                .title(format!("{a}\n{b}"))
                .tooltip(t("Actividad del disco"))
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        clic_actividad(tray, &rect);
                    }
                })
                .build(app);
            if let Err(e) = creado {
                eprintln!("No se pudo crear el ítem de actividad: {e}");
            }
        }
        item_actividad::Paso::Quitar => {
            let _ = app.remove_tray_by_id(item_actividad::ID);
        }
        item_actividad::Paso::Nada => {}
    }
    if let Some(m) = app.try_state::<Arc<Muestreo>>() {
        let discos = m
            .ultimas
            .lock()
            .unwrap()
            .actividad
            .clone()
            .unwrap_or_default();
        actualizar_item_actividad(app, &discos);
    }
}

fn actualizar_item_actividad(app: &tauri::AppHandle, discos: &[actividad::DiscoActividad]) {
    let Some(estado) = app.try_state::<Arc<Mutex<item_actividad::Estado>>>() else {
        return;
    };
    let total = (!discos.is_empty())
        .then(|| item_actividad::total(discos))
        .flatten();
    let Some(titulo) = estado.lock().unwrap().titulo(total) else {
        return;
    };
    if let Some(tray) = app.tray_by_id(item_actividad::ID) {
        let _ = tray.set_title(Some(&titulo));
        #[cfg(target_os = "macos")]
        if let Some((a, b)) = titulo.split_once('\n') {
            barra::poner_dos_lineas(&tray, a.to_string(), b.to_string());
        }
    }
}

/// Disk rates are read every couple of seconds only while something shows
/// them: the label's template or the second item.
fn poner_demanda_etiqueta(app: &tauri::AppHandle) {
    let (Some(muestreo), Some(pintor)) = (
        app.try_state::<Arc<Muestreo>>(),
        app.try_state::<Arc<Pintor>>(),
    ) else {
        return;
    };
    let (si, bateria, red, temp, gpu) = {
        let a = pintor.ajustes.lock().unwrap();
        let p = a.plantilla();
        (
            a.actividad_en_barra || plantilla::usa_actividad(p),
            plantilla::usa_bateria(p),
            plantilla::usa_red(p),
            plantilla::usa_temp(p),
            plantilla::usa_gpu(p),
        )
    };
    let antes = muestreo.bateria_en_barra.swap(bateria, Ordering::Relaxed);
    let mut cambio = {
        let mut d = muestreo.demanda.lock().unwrap();
        let cambio = d.etiqueta_actividad != si;
        d.etiqueta_actividad = si;
        cambio
    };
    cambio |= muestreo.etiqueta_red.swap(red, Ordering::Relaxed) != red;
    // S5, S6: `$temp` and `$gpu%` keep their readers going.
    cambio |= muestreo.etiqueta_temp.swap(temp, Ordering::Relaxed) != temp;
    cambio |= muestreo.etiqueta_gpu.swap(gpu, Ordering::Relaxed) != gpu;
    if cambio || antes != bateria {
        muestreo.despertador.despertar();
    }
}

/// Redraws the label when its template shows what just changed.
fn repintar_si(pintor: &Pintor, muestreo: &Muestreo, usa: fn(&str) -> bool) {
    let usa = usa(pintor.ajustes.lock().unwrap().plantilla());
    let disco = muestreo.ultimas.lock().unwrap().disco;
    if let (true, Some(uso)) = (usa, disco) {
        pintor.pintar(&uso);
    }
}

/// The Desarrollo rows of the menu. Tauri cannot hide a row, so turning the
/// section off takes them out, and turning it on puts them back after `ancla`.
/// The updater's rows (R2): Ajustes › Actualizaciones, and one row in the
/// main menu while an update is available, where it can be seen.
struct MenuActualizar {
    menu: Menu<tauri::Wry>,
    sub: Submenu<tauri::Wry>,
    filas: Mutex<Vec<MenuItem<tauri::Wry>>>,
    aviso: MenuItem<tauri::Wry>,
    aviso_puesto: AtomicBool,
    /// The main menu row the aviso goes before.
    ancla: tauri::menu::MenuId,
    auto_item: CheckMenuItem<tauri::Wry>,
}

/// Rebuilds the update rows, the panel's group and its footer from the
/// updater's state. Main thread only.
fn refrescar_actualizar(app: &tauri::AppHandle) {
    let (Some(act), Some(m)) = (
        app.try_state::<Arc<actualizar::Actualizador>>(),
        app.try_state::<Arc<MenuActualizar>>(),
    ) else {
        return;
    };
    let e = act.estado();
    {
        let mut filas = m.filas.lock().unwrap();
        for f in filas.drain(..) {
            let _ = m.sub.remove(&f);
        }
        for (i, f) in actualizar::filas_menu(&e).into_iter().enumerate() {
            if let Ok(item) = MenuItem::with_id(app, f.id, &f.texto, f.activa, None::<&str>) {
                if m.sub.insert(&item, i).is_ok() {
                    filas.push(item);
                }
            }
        }
    }
    let _ = m.auto_item.set_enabled(e != actualizar::Estado::Apagado);
    match actualizar::texto_aviso(&e) {
        Some(t) => {
            let _ = m.aviso.set_text(t);
            if !m.aviso_puesto.load(Ordering::SeqCst) {
                let pos = m
                    .menu
                    .items()
                    .ok()
                    .and_then(|v| v.iter().position(|k| k.id() == &m.ancla));
                if let Some(pos) = pos {
                    if m.menu.insert(&m.aviso, pos).is_ok() {
                        m.aviso_puesto.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
        None => {
            if m.aviso_puesto.swap(false, Ordering::SeqCst) {
                let _ = m.menu.remove(&m.aviso);
            }
        }
    }
    if let Some(vista) = app.try_state::<Arc<Vista>>() {
        vista.poner_grupo(
            actualizar::GRUPO,
            vista::GrupoVista {
                filas: actualizar::filas_vista(&e),
                ..vista::GrupoVista::default()
            },
        );
    }
    menu_nativo::aplicar(app);
    avisar_panel(app);
}

/// The automatic check, from the menu's check box or the welcome: saved, and
/// read by the schedule on its next tick.
fn poner_actualizar_auto(m: &Mando, app: &tauri::AppHandle, si: bool) {
    let a = {
        let mut a = m.ajustes.lock().unwrap();
        a.actualizar_auto = si;
        a.clone()
    };
    if let Some(dir) = m.dir_ajustes.as_deref() {
        let _ = a.guardar(dir);
    }
    if let Some(ma) = app.try_state::<Arc<MenuActualizar>>() {
        let _ = ma.auto_item.set_checked(si);
    }
    avisar_panel(app);
}

struct BloqueDesarrollo {
    menu: Menu<tauri::Wry>,
    ancla: tauri::menu::MenuId,
    filas: Vec<tauri::menu::MenuItemKind<tauri::Wry>>,
    visible: AtomicBool,
}

fn poner_desarrollo(app: &tauri::AppHandle, si: bool) {
    let Some(b) = app.try_state::<Arc<BloqueDesarrollo>>() else {
        return;
    };
    if b.visible.swap(si, Ordering::SeqCst) == si {
        return;
    }
    if si {
        let Some(pos) = b
            .menu
            .items()
            .ok()
            .and_then(|v| v.iter().position(|k| k.id() == &b.ancla))
        else {
            return;
        };
        for (i, fila) in b.filas.iter().enumerate() {
            let _ = b.menu.insert(fila, pos + 1 + i);
        }
    } else {
        for fila in &b.filas {
            let _ = b.menu.remove(fila);
        }
    }
    menu_nativo::aplicar(app);
}

/// The welcome's actions and Ajustes › Secciones. True when `id` was one.
fn primera_vez_menu(app: &tauri::AppHandle, m: &Arc<Mando>, id: &str) -> bool {
    let guardar = |a: &Ajustes| {
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = a.guardar(dir);
        }
    };
    let aplicar = |s: ajustes::Secciones| {
        for (item, (clave, _)) in m.secciones_items.iter().zip(primera_vez::SECCIONES) {
            let _ = item.set_checked(primera_vez::seccion(&s, clave).unwrap_or(true));
        }
        poner_desarrollo(app, s.desarrollo);
        avisar_panel(app);
    };
    if id == primera_vez::ID_NOTIFICACIONES {
        notificar::pedir_permiso(m.empaquetada);
    } else if id == primera_vez::ID_ACTUALIZAR_SI || id == primera_vez::ID_ACTUALIZAR_NO {
        poner_actualizar_auto(m, app, id == primera_vez::ID_ACTUALIZAR_SI);
    } else if id == primera_vez::ID_TERMINAR {
        let a = {
            let mut a = m.ajustes.lock().unwrap();
            a.primera_vez_hecha = true;
            a.clone()
        };
        guardar(&a);
        poner_vista_primera_vez(app, false);
        avisar_panel(app);
    } else if let Some(s) = id
        .strip_prefix(primera_vez::PREFIJO_PRESET)
        .and_then(primera_vez::preset)
    {
        let a = {
            let mut a = m.ajustes.lock().unwrap();
            a.secciones = s;
            a.clone()
        };
        guardar(&a);
        aplicar(s);
    } else if let Some(clave) = id.strip_prefix(primera_vez::PREFIJO_SECCION) {
        let Some(item) = primera_vez::SECCIONES
            .iter()
            .position(|(c, _)| *c == clave)
            .and_then(|i| m.secciones_items.get(i))
        else {
            return true;
        };
        let si = item.is_checked().unwrap_or(true);
        let a = {
            let mut a = m.ajustes.lock().unwrap();
            primera_vez::poner_seccion(&mut a.secciones, clave, si);
            a.clone()
        };
        guardar(&a);
        aplicar(a.secciones);
    } else {
        return false;
    }
    true
}

/// Offers the welcome's ids to the panel while it is shown.
fn poner_vista_primera_vez(app: &tauri::AppHandle, si: bool) {
    let Some(vista) = app.try_state::<Arc<Vista>>() else {
        return;
    };
    let filas = if si {
        primera_vez::ids()
            .into_iter()
            .map(|(id, texto)| vista::accion(&id, texto, true))
            .collect()
    } else {
        Vec::new()
    };
    vista.poner_grupo(
        vista::grupo::PRIMERA_VEZ,
        vista::GrupoVista {
            filas,
            ..vista::GrupoVista::default()
        },
    );
}

/// A left click on the activity item: the panel on Actividad, anchored here.
fn clic_actividad(tray: &TrayIcon, rect: &tauri::Rect) {
    #[cfg(target_os = "macos")]
    {
        let app = tray.app_handle();
        let escala = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(2.0);
        if let Some(p) = app.try_state::<Arc<Panel>>() {
            if !p.visible() {
                p.abrir_en(Some(Pestana::Actividad));
            }
        }
        panel::alternar(app, Some(panel::caja_de(rect, escala)));
    }
    let _ = (tray, rect);
}

/// A left click on the icon: the panel, or the menu if the panel cannot open.
fn clic_izquierdo(tray: &TrayIcon, rect: &tauri::Rect) {
    #[cfg(target_os = "macos")]
    {
        let app = tray.app_handle();
        let escala = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(2.0);
        if panel::alternar(app, Some(panel::caja_de(rect, escala))) {
            return;
        }
    }
    let _ = rect;
    abrir_menu_nativo(tray);
}

/// The global shortcut: the panel, anchored to the icon as with a click.
fn atajo_pulsado(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let caja = app.tray_by_id(menu_nativo::ID_BANDEJA).and_then(|t| {
            let rect = t.rect().ok().flatten()?;
            let escala = app
                .primary_monitor()
                .ok()
                .flatten()
                .map(|m| m.scale_factor())
                .unwrap_or(2.0);
            Some(panel::caja_de(&rect, escala))
        });
        if panel::alternar(app, caja) {
            return;
        }
    }
    if let Some(tray) = app.tray_by_id(menu_nativo::ID_BANDEJA) {
        abrir_menu_nativo(&tray);
    }
}

/// Registers `atajo`, replacing whatever was registered. Err when another
/// app holds it.
fn registrar_atajo(app: &tauri::AppHandle, atajo: Atajo) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let Some(m) = atajo.modificadores() else {
        return Ok(());
    };
    let mut mods = Modifiers::empty();
    if m.ctrl {
        mods |= Modifiers::CONTROL;
    }
    if m.opcion {
        mods |= Modifiers::ALT;
    }
    if m.cmd {
        mods |= Modifiers::SUPER;
    }
    gs.register(Shortcut::new(Some(mods), Code::KeyD))
        .map_err(|e| e.to_string())
}

/// Puts the ticks of Ajustes › Atajo right, marking one another app holds.
fn poner_atajo(items: &[CheckMenuItem<tauri::Wry>], elegido: Atajo, en_uso: Option<Atajo>) {
    for (item, a) in items.iter().zip(Atajo::TODOS) {
        let _ = item.set_checked(a == elegido);
        let texto = if Some(a) == en_uso {
            tf("{} (en uso)", &[&a.nombre()])
        } else {
            a.nombre().to_string()
        };
        let _ = item.set_text(texto);
    }
}

fn abrir_menu_nativo(tray: &TrayIcon) {
    let _ = tray.with_inner_tray_icon(|t| t.show_menu());
}

// ---------------------------------------------------------------------------
// The panel's commands. Only these, and the `panel:estado` event, are what its
// webview may use (`capabilities/panel.json`).

#[tauri::command]
fn estado_panel(app: tauri::AppHandle) -> Result<EstadoPanel, String> {
    estado_actual(&app).ok_or_else(|| t("La app aún está arrancando").to_string())
}

/// A button of the panel. `id` is the token the panel got; it runs only if it
/// stands for a menu id the menu offers right now.
#[tauri::command]
fn accion(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let vista = app
        .try_state::<Arc<Vista>>()
        .ok_or_else(|| t("La app aún está arrancando").to_string())?;
    let Some(real) = vista::resolver(&vista.foto(), &id) else {
        eprintln!("El panel pidió una acción que el menú no ofrece ahora: {id}");
        return Err(t("Esa acción ya no está disponible").into());
    };
    let a = app.clone();
    app.run_on_main_thread(move || despachar(&a, &real))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn icono_app(app: tauri::AppHandle, id: String) -> Option<String> {
    app.try_state::<Arc<iconos::Iconos>>()?.data_url(&id)
}

#[tauri::command]
fn pedir_alto(app: tauri::AppHandle, px: f64) {
    #[cfg(target_os = "macos")]
    panel::ajustar_alto(&app, px);
    let _ = (app, px);
}

#[tauri::command]
fn pestana(app: tauri::AppHandle, pestana: Pestana) {
    if let Some(p) = app.try_state::<Arc<Panel>>() {
        p.pestana(pestana);
        p.despertador.despertar();
    }
}

#[tauri::command]
fn cerrar_panel(app: tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    panel::ocultar(&app);
    let _ = app;
}

#[tauri::command]
fn abrir_menu(app: tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    panel::ocultar(&app);
    if let Some(tray) = app.tray_by_id(menu_nativo::ID_BANDEJA) {
        abrir_menu_nativo(&tray);
    }
}

/// Ajustes › Historial: record or not, how long to keep, and delete.
fn historial_menu(app: &tauri::AppHandle, m: &Arc<Mando>, id: &str) {
    let guardar = |a: Ajustes| {
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = a.guardar(dir);
        }
    };
    if id == "historial:guardar" {
        let si = m.historial_item.is_checked().unwrap_or(true);
        m.historial.poner_activo(si);
        let mut a = m.ajustes.lock().unwrap();
        a.historial = si;
        guardar(a.clone());
    } else if let Some(i) = id
        .strip_prefix("historial:dias:")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|i| *i < historial::DIAS_POSIBLES.len())
    {
        marcar_uno(&m.dias_items, i);
        let dias = historial::DIAS_POSIBLES[i];
        m.historial.poner_retencion(dias);
        let mut a = m.ajustes.lock().unwrap();
        a.dias_historial = dias;
        guardar(a.clone());
    } else if id == "historial:borrar" {
        let historial = Arc::clone(&m.historial);
        app.dialog()
            .message(t(
                "Se borran las cifras guardadas de espacio libre, swap y limpiezas. \
                 La app sigue grabando a partir de ahora.",
            ))
            .title(t("¿Borrar el historial?"))
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                t("Borrar").into(),
                t("Cancelar").into(),
            ))
            .show(move |si| {
                if si {
                    historial.borrar();
                }
            });
    }
}

/// Ajustes › Exportar, Importar and Restablecer. Importing and resetting
/// write the files and restart the app, so every menu tick, reader and rule
/// starts from the new values.
fn ajustes_fichero(app: &tauri::AppHandle, m: &Arc<Mando>, que: &str) {
    let Some(dir) = m.dir_ajustes.clone() else {
        return;
    };
    let reiniciar = {
        let m = Arc::clone(m);
        let app = app.clone();
        move || {
            m.servidor.kill_blocking();
            m.manager.kill_blocking();
            app.restart();
        }
    };
    let avisar = |app: &tauri::AppHandle, titulo: &str, texto: String| {
        app.dialog()
            .message(texto)
            .title(titulo)
            .kind(MessageDialogKind::Warning)
            .show(|_| {});
    };
    match que {
        "exportar" => {
            let actuales = m.ajustes.lock().unwrap().clone();
            let otros: Vec<(String, serde_json::Value)> = ajustes::OTROS_FICHEROS
                .iter()
                .filter_map(|(clave, fichero)| {
                    let t = std::fs::read_to_string(dir.join(fichero)).ok()?;
                    Some((clave.to_string(), serde_json::from_str(&t).ok()?))
                })
                .collect();
            let texto = ajustes::exportar(&actuales, &otros);
            let a = app.clone();
            app.dialog()
                .file()
                .add_filter("JSON", &["json"])
                .set_file_name("ajustes-disk-use-analyzer.json")
                .save_file(move |destino| {
                    let Some(ruta) = destino.and_then(|d| d.into_path().ok()) else {
                        return;
                    };
                    if let Err(e) = std::fs::write(&ruta, texto) {
                        avisar(&a, t("No se pudieron exportar los ajustes"), e.to_string());
                    }
                });
        }
        "importar" => {
            let a = app.clone();
            app.dialog()
                .file()
                .add_filter("JSON", &["json"])
                .pick_file(move |elegido| {
                    let Some(ruta) = elegido.and_then(|d| d.into_path().ok()) else {
                        return;
                    };
                    let leido = std::fs::read_to_string(&ruta)
                        .map_err(|e| e.to_string())
                        .and_then(|t| ajustes::importar(&t));
                    let i = match leido {
                        Ok(i) => i,
                        Err(e) => return avisar(&a, t("No se pudieron importar los ajustes"), e),
                    };
                    let mut texto = t("La app se reinicia para aplicarlos.").to_string();
                    if !i.desconocidas.is_empty() {
                        texto.push_str(&tf(
                            "\n\nEsta versión no conoce y deja fuera: {}.",
                            &[&i.desconocidas.join(", ")],
                        ));
                    }
                    let a2 = a.clone();
                    a.dialog()
                        .message(texto)
                        .title(t("¿Importar estos ajustes?"))
                        .kind(MessageDialogKind::Info)
                        .buttons(MessageDialogButtons::OkCancelCustom(
                            t("Importar y reiniciar").into(),
                            t("Cancelar").into(),
                        ))
                        .show(move |si| {
                            if !si {
                                return;
                            }
                            let mut error = i.ajustes.guardar(&dir).err().map(|e| e.to_string());
                            for (clave, valor) in &i.otros {
                                let Some((_, fichero)) =
                                    ajustes::OTROS_FICHEROS.iter().find(|(c, _)| c == clave)
                                else {
                                    continue;
                                };
                                let tmp = dir.join(format!("{fichero}.tmp"));
                                let escrito = serde_json::to_vec_pretty(valor)
                                    .map_err(|e| e.to_string())
                                    .and_then(|b| {
                                        std::fs::write(&tmp, b).map_err(|e| e.to_string())
                                    })
                                    .and_then(|_| {
                                        std::fs::rename(&tmp, dir.join(fichero))
                                            .map_err(|e| e.to_string())
                                    });
                                if let Err(e) = escrito {
                                    error.get_or_insert(e);
                                }
                            }
                            match error {
                                Some(e) => avisar(&a2, t("No se pudieron importar los ajustes"), e),
                                None => reiniciar(),
                            }
                        });
                });
        }
        "restablecer" => {
            app.dialog()
                .message(t(
                    "Vuelven los valores de fábrica: etiqueta, colores, intervalo, volúmenes \
                     y avisos. El historial se conserva. La app se reinicia.",
                ))
                .title(t("¿Restablecer los ajustes?"))
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    t("Restablecer").into(),
                    t("Cancelar").into(),
                ))
                .show(move |si| {
                    if !si {
                        return;
                    }
                    let _ = std::fs::remove_file(dir.join("ajustes.json"));
                    for (_, fichero) in ajustes::OTROS_FICHEROS {
                        let _ = std::fs::remove_file(dir.join(fichero));
                    }
                    reiniciar();
                });
        }
        _ => {}
    }
}

/// A click on a volume's row, or on Ajustes › Volúmenes.
fn volumen_menu(app: &tauri::AppHandle, m: &Arc<Mando>, id: &str) {
    let (Some(menu), Some(muestreo), Some(vista)) = (
        app.try_state::<Arc<volumenes_app::MenuVolumenes>>(),
        app.try_state::<Arc<Muestreo>>(),
        app.try_state::<Arc<Vista>>(),
    ) else {
        return;
    };
    let todos = muestreo
        .ultimas
        .lock()
        .unwrap()
        .volumenes
        .clone()
        .unwrap_or_default();
    match menu.despachar(app, id, &todos, &vista) {
        volumenes_app::Despues::Nada => {}
        volumenes_app::Despues::Analizar(ruta, nombre) => iniciar_analisis(
            app,
            &m.manager,
            &m.filas_analisis,
            &m.liberador,
            &ruta,
            &nombre,
        ),
        volumenes_app::Despues::Barra => {
            if let Some(pintor) = app.try_state::<Arc<Pintor>>() {
                *pintor.volumen.lock().unwrap() =
                    menu.volumen_de_barra(&todos).map(volumenes::como_uso);
                if let Some(uso) = disk::read() {
                    pintor.pintar(&uso);
                }
            }
        }
    }
    menu_nativo::aplicar(app);
    avisar_panel(app);
}

/// Runs a menu id: the one place the menu's clicks and the panel's buttons go.
/// The panel only reaches here with an id `vista` says is offered right now.
pub fn despachar(app: &tauri::AppHandle, id: &str) {
    let Some(m) = app.try_state::<Arc<Mando>>() else {
        return;
    };
    let m = Arc::clone(&m);
    let empaquetada = m.empaquetada;
    let eleccion = |prefijo: &str| {
        id.strip_prefix(prefijo)
            .and_then(|n| n.parse::<usize>().ok())
    };
    if let Some(i) = eleccion("etiqueta:").filter(|i| *i < Etiqueta::TODAS.len()) {
        marcar_uno(&m.etiqueta_items, i);
        m.ajustes.lock().unwrap().etiqueta = Etiqueta::TODAS[i];
    } else if id == "etiqueta:personalizada" {
        let actuales = m.ajustes.lock().unwrap().clone();
        let antes = Etiqueta::TODAS
            .iter()
            .position(|e| *e == actuales.etiqueta)
            .unwrap_or(Etiqueta::TODAS.len());
        let inicial = actuales.plantilla().to_string();
        match dialogo::pedir_texto(
            t("Etiqueta personalizada"),
            &tf(
                "Lo que se ve junto al anillo.\n\n{}",
                &[&plantilla::ayuda()],
            ),
            &inicial.replace('\n', "\\n"),
        ) {
            Some(t) => {
                marcar_uno(&m.etiqueta_items, Etiqueta::TODAS.len());
                let mut a = m.ajustes.lock().unwrap();
                a.plantilla = Some(t.trim().to_string());
                a.etiqueta = Etiqueta::Personalizada;
            }
            // Cancelled: the tick macOS flipped goes back.
            None => {
                marcar_uno(&m.etiqueta_items, antes);
                return;
            }
        }
    } else if let Some(i) = eleccion("paleta:").filter(|i| *i < PaletaId::TODAS.len()) {
        marcar_uno(&m.paleta_items, i);
        m.ajustes.lock().unwrap().paleta = PaletaId::TODAS[i];
    } else if id == "paleta:personalizados" {
        let actuales = m.ajustes.lock().unwrap().clone();
        let antes = PaletaId::TODAS
            .iter()
            .position(|p| *p == actuales.paleta)
            .unwrap_or(PaletaId::TODAS.len());
        let pedido = dialogo::pedir_texto(
            t("Colores personalizados"),
            t(
                "Cuatro colores en hexadecimal, separados por espacios, en este orden: \
               Docker, cachés, tus archivos, sistema y otros.",
            ),
            &actuales.colores().a_texto(),
        );
        match pedido.as_deref().map(ajustes::Colores::de_texto) {
            Some(Some(c)) => {
                marcar_uno(&m.paleta_items, PaletaId::TODAS.len());
                let mut a = m.ajustes.lock().unwrap();
                a.personalizados = Some(c);
                a.paleta = PaletaId::Personalizada;
            }
            Some(None) => {
                marcar_uno(&m.paleta_items, antes);
                app.dialog()
                    .message(t(
                        "Escribe cuatro colores como #0a84ff, separados por espacios.",
                    ))
                    .title(t("Esos colores no se entienden"))
                    .kind(MessageDialogKind::Warning)
                    .show(|_| {});
                return;
            }
            // Cancelled: the tick macOS flipped goes back.
            None => {
                marcar_uno(&m.paleta_items, antes);
                return;
            }
        }
    } else if id == "tono" {
        let si = m.tono_item.is_checked().unwrap_or(false);
        m.ajustes.lock().unwrap().tono_estado = si;
    } else if id == "actividad_barra" {
        let si = m.actividad_item.is_checked().unwrap_or(false);
        m.ajustes.lock().unwrap().actividad_en_barra = si;
        poner_item_actividad(app, si);
    }
    if id.starts_with("etiqueta:")
        || id.starts_with("paleta:")
        || id == "tono"
        || id == "actividad_barra"
    {
        let actuales = m.ajustes.lock().unwrap().clone();
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = actuales.guardar(dir);
        }
        poner_demanda_etiqueta(app);
        poner_puntos(&m.filas_categorias, &actuales.colores());
        if let (Some(uso), Some(pintor)) = (disk::read(), app.try_state::<Arc<Pintor>>()) {
            pintor.pintar(&uso);
        }
        return;
    }
    if id.starts_with("historial:") {
        historial_menu(app, &m, id);
        return;
    }
    if let Some(i) = eleccion("intervalo:").filter(|i| *i < ajustes::INTERVALOS.len()) {
        marcar_uno(&m.intervalo_items, i);
        let actuales = {
            let mut a = m.ajustes.lock().unwrap();
            a.intervalo_s = ajustes::INTERVALOS[i];
            a.clone()
        };
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = actuales.guardar(dir);
        }
        if let Some(mu) = app.try_state::<Arc<Muestreo>>() {
            *mu.intervalo.lock().unwrap() = actuales.intervalo();
            mu.despertador.despertar();
        }
        return;
    }
    if let Some(que) = id.strip_prefix("ajustes:") {
        ajustes_fichero(app, &m, que);
        return;
    }
    if primera_vez_menu(app, &m, id) {
        return;
    }
    if id == ID_AURICULARES {
        let si = m.auriculares_item.is_checked().unwrap_or(false);
        let actuales = {
            let mut a = m.ajustes.lock().unwrap();
            a.auriculares_bt = si;
            a.clone()
        };
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = actuales.guardar(dir);
        }
        if let Some(mu) = app.try_state::<Arc<Muestreo>>() {
            mu.auriculares.store(si, Ordering::Relaxed);
            mu.despertador.despertar();
        }
        return;
    }
    if let Some(r) = app.try_state::<Arc<red_menu::MenuRed>>() {
        if r.despachar(app, id, &m.ajustes, m.dir_ajustes.as_deref()) {
            avisar_panel(app);
            return;
        }
    }
    if let Some(i) = eleccion("atajo:").filter(|i| *i < Atajo::TODOS.len()) {
        let quiere = Atajo::TODOS[i];
        let (puesto, en_uso) = match registrar_atajo(app, quiere) {
            Ok(()) => (quiere, None),
            Err(_) => {
                // Another app holds it: back to none, and say so.
                let _ = registrar_atajo(app, Atajo::Ninguno);
                (Atajo::Ninguno, Some(quiere))
            }
        };
        poner_atajo(&m.atajo_items, puesto, en_uso);
        let actuales = {
            let mut a = m.ajustes.lock().unwrap();
            a.atajo = puesto;
            a.clone()
        };
        if let Some(dir) = m.dir_ajustes.as_deref() {
            let _ = actuales.guardar(dir);
        }
        return;
    }
    if id == "pausa" {
        let si = m.pausa_item.is_checked().unwrap_or(false);
        if let Some(mu) = app.try_state::<Arc<Muestreo>>() {
            mu.pausado.store(si, Ordering::SeqCst);
            if !si {
                mu.despertador.despertar();
            }
            let disco = mu.ultimas.lock().unwrap().disco;
            if let (Some(uso), Some(pintor)) = (disco, app.try_state::<Arc<Pintor>>()) {
                pintor.pintar(&uso);
            }
        }
        avisar_panel(app);
        return;
    }
    if id.starts_with(volumenes::PREFIJO) {
        volumen_menu(app, &m, id);
        return;
    }
    if id == "arranque" {
        // macOS already flipped the tick; apply whatever
        // it now shows, then re-read the real state so the
        // tick never lies if the change failed.
        let auto = app.autolaunch();
        let quiere = m.arranque_item.is_checked().unwrap_or(false);
        let _ = if quiere {
            auto.enable()
        } else {
            auto.disable()
        };
        let _ = m
            .arranque_item
            .set_checked(auto.is_enabled().unwrap_or(false));
    } else if id == actualizar::ID_BUSCAR {
        if let Some(a) = app.try_state::<Arc<actualizar::Actualizador>>() {
            a.buscar(app, true);
        }
    } else if id == actualizar::ID_NOVEDADES {
        if let Some(a) = app.try_state::<Arc<actualizar::Actualizador>>() {
            a.ver_novedades();
        }
    } else if id == actualizar::ID_INSTALAR || id == actualizar::ID_AVISO {
        if let Some(a) = app.try_state::<Arc<actualizar::Actualizador>>() {
            let m = Arc::clone(&m);
            // As on quit: nothing we started may outlive the restart.
            a.instalar(app, move || {
                m.manager.cancel();
                m.servidor.kill_blocking();
                m.manager.kill_blocking();
            });
        }
    } else if id == actualizar::ID_AUTO {
        // macOS has already toggled the check box.
        let si = app
            .try_state::<Arc<MenuActualizar>>()
            .and_then(|ma| ma.auto_item.is_checked().ok())
            .unwrap_or(true);
        poner_actualizar_auto(&m, app, si);
    } else if id == "quit" {
        // El servidor web también: lo arrancamos nosotros,
        // así que no debe sobrevivirnos ocupando su puerto.
        m.servidor.kill_blocking();
        // Block briefly (bounded by KILL_REAP_TIMEOUT)
        // so the scan's process group is confirmed dead
        // before the app actually tears down -- "no
        // orphans on quit" has to hold regardless of
        // whether RunEvent::ExitRequested also fires.
        m.manager.kill_blocking();
        app.exit(0);
    } else if let Some(que) = id.strip_prefix(liberar::PREFIJO) {
        let Some(pintor) = app.try_state::<Arc<Pintor>>() else {
            return;
        };
        let (al_empezar, al_avanzar, al_terminar) = (
            Arc::clone(&pintor),
            Arc::clone(&pintor),
            Arc::clone(&pintor),
        );
        let historial = Arc::clone(&m.historial);
        m.liberador.pedir(
            que,
            &m.ajustes,
            m.dir_ajustes.as_deref(),
            move || al_empezar.animar(),
            move |fraccion| {
                al_avanzar.llenar(fraccion);
                // The commands ended: what they freed is
                // known to Docker and to `du` right now.
                if fraccion.is_none() {
                    let _ = al_avanzar.remedir.try_send(());
                }
            },
            move |hecho| {
                al_terminar.parar();
                // Docker's image has finished shrinking, and
                // what is not Docker comes out of its size.
                if hecho.docker {
                    let _ = al_terminar.remedir.try_send(());
                }
                if hecho.liberado > 0 {
                    historial.evento("limpieza", Some(hecho.liberado as i64), None);
                }
                let (titulo, cuerpo) = liberar::aviso_final(hecho);
                notificar::enviar(empaquetada, &titulo, &cuerpo);
                if let Some(uso) = disk::read() {
                    al_terminar.pintar(&uso);
                }
            },
        );
    } else if let Some(que) = id.strip_prefix(liberar::PREFIJO_EXTERNO) {
        let home = std::env::var("HOME").unwrap_or_default();
        #[cfg(target_os = "macos")]
        if let Some(i) = que.strip_prefix(monitor::PREFIJO).and_then(monitor::indice) {
            monitor::elegir_pestana(i);
        }
        if let Some(destino) = liberar::externo_de(que, &home) {
            let _ = if destino.starts_with('/') {
                tauri_plugin_opener::open_path(destino, None::<&str>)
            } else {
                tauri_plugin_opener::open_url(destino, None::<&str>)
            };
        }
    } else if id == "abrir" || id.starts_with(liberar::PREFIJO_ANALIZADOR) {
        let pagina = id
            .strip_prefix(liberar::PREFIJO_ANALIZADOR)
            .unwrap_or("/")
            .to_string();
        // Arrancar FastAPI lleva varios segundos, así que
        // el ítem lo dice en vez de parecer que el clic no
        // hizo nada.
        let volver = m.abrir_item.clone();
        let _ = m.abrir_item.set_text(t("Arrancando el analizador…"));
        let _ = m.abrir_item.set_enabled(false);
        m.servidor.abrir(m.motor_web.as_ref(), move |resultado| {
            let _ = volver.set_enabled(true);
            match resultado {
                Ok(url) => {
                    let _ = volver.set_text(t("Abrir analizador completo"));
                    let _ =
                        tauri_plugin_opener::open_url(liberar::url_en(&url, &pagina), None::<&str>);
                }
                Err(e) => {
                    let _ = volver.set_text(tf("No se pudo abrir: {}", &[&e]));
                }
            }
        });
    } else if let Some(icono) = id.strip_prefix(PREFIJO_REVELAR) {
        if let Some(ruta) = app
            .try_state::<Arc<iconos::Iconos>>()
            .and_then(|i| i.ruta(icono))
        {
            let _ = tauri_plugin_opener::reveal_item_in_dir(ruta);
        }
    } else if let Some(que) = id.strip_prefix(liberar::PREFIJO_VER_APP) {
        if let Some(ruta) = m.liberador.ruta_de_app(que) {
            let _ = tauri_plugin_opener::reveal_item_in_dir(ruta);
        }
    } else if let Some(que) = id.strip_prefix(liberar::PREFIJO_CERRAR) {
        let que = que.to_string();
        app.dialog()
            .message(t(
                "Se cierra como si eligieras Salir: te preguntará si quieres \
                     guardar lo que tengas abierto.\n\nEl swap puede tardar en \
                     bajar. Si no baja, solo se libera al reiniciar.",
            ))
            .title(tf("¿Cerrar {}?", &[&que]))
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                t("Cerrar").into(),
                t("Cancelar").into(),
            ))
            .show(move |acepta| {
                if acepta && !memoria::cerrar(&que) {
                    notificar::enviar(
                        empaquetada,
                        &tf("No se pudo cerrar {}", &[&que]),
                        t("Puede que ya estuviera cerrada."),
                    );
                }
            });
    } else if id == "cancelar" {
        if m.manager.cancel() {
            let _ = m.filas_analisis.cancelar.set_text(t("Cancelando…"));
            let _ = m.filas_analisis.cancelar.set_enabled(false);
        }
    } else if id == "ultimo_informe" {
        let _ = tauri_plugin_opener::open_path(analisis::ruta_informe(), None::<&str>);
    } else if id == "analizar:disco" {
        iniciar_analisis(
            app,
            &m.manager,
            &m.filas_analisis,
            &m.liberador,
            std::path::Path::new(analisis::RUTA_DISCO),
            t("disco completo"),
        );
    } else if id == "analizar:personal" {
        let home = std::env::var("HOME").unwrap_or_default();
        iniciar_analisis(
            app,
            &m.manager,
            &m.filas_analisis,
            &m.liberador,
            std::path::Path::new(&home),
            t("carpeta personal"),
        );
    } else if id == "analizar:elegir" {
        let (app, manager, filas, liberador) = (
            app.clone(),
            Arc::clone(&m.manager),
            m.filas_analisis.clone(),
            Arc::clone(&m.liberador),
        );
        app.clone().dialog().file().pick_folder(move |carpeta| {
            let Some(ruta) = carpeta.and_then(|c| c.into_path().ok()) else {
                return;
            };
            let nombre = ruta
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| ruta.to_string_lossy().into_owned());
            iniciar_analisis(&app, &manager, &filas, &liberador, &ruta, &nombre);
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(actualizar::plugin())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _atajo, evento| {
                    if evento.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let a = app.clone();
                        let _ = app.run_on_main_thread(move || atajo_pulsado(&a));
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            estado_panel,
            accion,
            icono_app,
            pedir_alto,
            pestana,
            cerrar_panel,
            abrir_menu
        ])
        .setup(|app| {
            // First of all: every text below is built in this language, and
            // the menu ids are the same in both.
            textos::poner(textos::del_sistema());
            app.manage(Arc::new(iconos::Iconos::default()));
            // A menu bar app must not appear in the Dock or Cmd+Tab.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Read once, synchronously, before the tray exists, so the very
            // first frame already shows the real disk state instead of a
            // placeholder that only gets corrected 5s later by the poller.
            let lectura_inicial = disk::read();
            let dir_ajustes = app.path().app_config_dir().ok();
            let ajustes_iniciales = dir_ajustes
                .as_deref()
                .map(Ajustes::cargar)
                .unwrap_or_default();
            let ajustes = Arc::new(Mutex::new(ajustes_iniciales.clone()));
            let reparto = Arc::new(Mutex::new(Reparto::default()));

            let libre_item = MenuItem::with_id(
                app,
                "libre",
                lectura_inicial
                    .as_ref()
                    .map(texto_libre)
                    .unwrap_or_else(|| t("Libre: no disponible").to_string()),
                false,
                None::<&str>,
            )?;
            let filas_categorias: FilasCategorias = Categoria::TODAS
                .iter()
                .map(|c| {
                    Submenu::with_id_and_icon(
                        app,
                        c.id_menu(),
                        format!("{}\t…", c.nombre()),
                        true,
                        icono_punto(*c, &ajustes_iniciales.colores()),
                    )
                    .map(|m| (*c, m))
                })
                .collect::<tauri::Result<_>>()?;
            let titulo = |t: &str| MenuItem::new(app, t, false, None::<&str>);
            let titulo_disco = titulo(t("Disco"))?;
            let titulo_memoria = titulo(t("Memoria"))?;
            let titulo_analisis = titulo(t("Análisis"))?;
            let detalle_item = MenuItem::new(app, "", false, None::<&str>)?;
            let cancelar_item =
                MenuItem::with_id(app, "cancelar", t("Cancelar análisis"), true, None::<&str>)?;
            let informe_item = MenuItem::with_id(
                app,
                "ultimo_informe",
                t("Ver último resultado"),
                analisis::ruta_informe().exists(),
                None::<&str>,
            )?;
            let analizar_menu = Submenu::with_items(
                app,
                t("Analizar"),
                true,
                &[
                    &MenuItem::with_id(
                        app,
                        "analizar:disco",
                        t("Disco completo"),
                        true,
                        Some("Cmd+R"),
                    )?,
                    &MenuItem::with_id(
                        app,
                        "analizar:personal",
                        t("Carpeta personal"),
                        true,
                        None::<&str>,
                    )?,
                    &MenuItem::with_id(
                        app,
                        "analizar:elegir",
                        t("Elegir carpeta…"),
                        true,
                        None::<&str>,
                    )?,
                    &PredefinedMenuItem::separator(app)?,
                    &informe_item,
                ],
            )?;
            let estado_analisis_item = MenuItem::with_id(
                app,
                ID_ESTADO,
                t("Sin análisis reciente"),
                false,
                None::<&str>,
            )?;
            let abrir_item = MenuItem::with_id(
                app,
                "abrir",
                t("Abrir analizador completo"),
                true,
                Some("Cmd+O"),
            )?;
            let empaquetada = std::env::current_exe()
                .map(|e| es_app_empaquetada(&e))
                .unwrap_or(false);
            let arranque_activo = empaquetada && configurar_arranque(app);
            // Off (and never touching the network) without a public key in
            // this build or outside a .app. Its changes come from any thread.
            let actualizador =
                actualizar::Actualizador::nuevo(app.handle(), empaquetada, |app, _| {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || refrescar_actualizar(&a));
                });
            app.manage(Arc::clone(&actualizador));
            // Ask now, at startup, rather than on the first low-disk warning:
            // the system prompt would otherwise appear exactly when the user
            // is busiest, and the warning itself would be lost behind it.
            notificar::pedir_permiso(empaquetada);
            {
                // A growth alert (D9) opens the panel where the writers are.
                let h = app.handle().clone();
                notificar::al_pulsar(empaquetada, move |prefijo| {
                    if prefijo != notificar::PREFIJO_ACTIVIDAD {
                        return;
                    }
                    if let Some(p) = h.try_state::<Arc<Panel>>() {
                        p.abrir_en(Some(Pestana::Actividad));
                    }
                    #[cfg(target_os = "macos")]
                    if !panel::mostrar(&h) {
                        if let Some(tray) = h.tray_by_id(menu_nativo::ID_BANDEJA) {
                            abrir_menu_nativo(&tray);
                        }
                    }
                });
            }
            let arranque_item = CheckMenuItem::with_id(
                app,
                "arranque",
                t("Abrir al iniciar sesión"),
                empaquetada,
                arranque_activo,
                None::<&str>,
            )?;
            let swap_inicial = memoria::swap_usado().map(gb).unwrap_or(0.0);
            let swap_menu = Submenu::new(app, memoria::texto_swap(swap_inicial), true)?;
            liberar::poner_filas(app.handle(), &swap_menu, &liberar::filas_swap(&[]));
            let quit_item = MenuItem::with_id(
                app,
                "quit",
                t("Salir de Disk Use Analyzer"),
                true,
                Some("Cmd+Q"),
            )?;

            let mut etiqueta_items = Etiqueta::TODAS
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("etiqueta:{i}"),
                        e.nombre(),
                        true,
                        *e == ajustes_iniciales.etiqueta,
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            etiqueta_items.push(CheckMenuItem::with_id(
                app,
                "etiqueta:personalizada",
                Etiqueta::Personalizada.nombre(),
                true,
                ajustes_iniciales.etiqueta == Etiqueta::Personalizada,
                None::<&str>,
            )?);
            let paleta_items = PaletaId::TODAS
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("paleta:{i}"),
                        p.nombre(),
                        true,
                        *p == ajustes_iniciales.paleta,
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            // The user's own colours: the last of the palette ticks.
            let mut paleta_items = paleta_items;
            paleta_items.push(CheckMenuItem::with_id(
                app,
                "paleta:personalizados",
                t("Personalizados…"),
                true,
                ajustes_iniciales.paleta == PaletaId::Personalizada,
                None::<&str>,
            )?);
            let tono_item = CheckMenuItem::with_id(
                app,
                "tono",
                t("Tono según estado"),
                true,
                ajustes_iniciales.tono_estado,
                None::<&str>,
            )?;
            let sep_paleta = PredefinedMenuItem::separator(app)?;
            let etiqueta_menu = Submenu::with_items(
                app,
                t("Mostrar junto al icono"),
                true,
                &como_menu(&etiqueta_items),
            )?;
            let mut filas_paleta = como_menu(&paleta_items);
            filas_paleta.extend([&sep_paleta as &dyn IsMenuItem<tauri::Wry>, &tono_item]);
            let paleta_menu = Submenu::with_items(app, t("Colores"), true, &filas_paleta)?;
            let titulo_desarrollo = titulo(t("Desarrollo"))?;
            let proyectos_menu = Submenu::new(app, format!("{}\t…", t("Proyectos")), true)?;
            let worktrees_menu = Submenu::new(app, "Worktrees\t…", true)?;
            let ambientes_menu = Submenu::new(app, format!("{}\t…", t("Ambientes")), true)?;
            let seguro_item = MenuItem::with_id(
                app,
                format!("{}{}", liberar::PREFIJO, liberar::TODO),
                t("Midiendo lo que se puede liberar…"),
                false,
                None::<&str>,
            )?;

            let historial = Arc::new(match dir_ajustes.as_deref() {
                Some(dir) => Historial::arrancar(
                    dir,
                    ajustes_iniciales.historial,
                    ajustes_iniciales.dias_historial,
                ),
                None => Historial::apagado(),
            });
            app.manage(Arc::clone(&historial));
            let historial_item = CheckMenuItem::with_id(
                app,
                "historial:guardar",
                t("Guardar historial"),
                true,
                ajustes_iniciales.historial,
                None::<&str>,
            )?;
            let dias_items = historial::DIAS_POSIBLES
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("historial:dias:{i}"),
                        tf("Conservar {} días", &[d]),
                        true,
                        *d == ajustes_iniciales.dias_historial,
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            let borrar_historial_item = MenuItem::with_id(
                app,
                "historial:borrar",
                t("Borrar historial…"),
                true,
                None::<&str>,
            )?;
            let sep_historial = PredefinedMenuItem::separator(app)?;
            let mut filas_historial: Vec<&dyn IsMenuItem<tauri::Wry>> =
                vec![&historial_item, &sep_historial];
            filas_historial.extend(como_menu(&dias_items));
            let sep_historial2 = PredefinedMenuItem::separator(app)?;
            let ver_historial_item =
                MenuItem::with_id(app, ID_MONITOR, t("Ver historial…"), true, None::<&str>)?;
            filas_historial.extend([
                &sep_historial2 as &dyn IsMenuItem<tauri::Wry>,
                &ver_historial_item,
                &borrar_historial_item,
            ]);
            let historial_menu = Submenu::with_items(app, t("Historial"), true, &filas_historial)?;
            let reglas_item =
                MenuItem::with_id(app, ID_REGLAS, t("Reglas de aviso…"), true, None::<&str>)?;
            let intervalo_items = ajustes::INTERVALOS
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("intervalo:{i}"),
                        format!("{s} s"),
                        true,
                        Duration::from_secs(*s) == ajustes_iniciales.intervalo(),
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            let intervalo_menu = Submenu::with_items(
                app,
                t("Actualizar cada"),
                true,
                &como_menu(&intervalo_items),
            )?;
            let atajo_items = Atajo::TODOS
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("atajo:{i}"),
                        a.nombre(),
                        true,
                        *a == ajustes_iniciales.atajo,
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            let atajo_menu = Submenu::with_items(
                app,
                t("Atajo para abrir el panel"),
                true,
                &como_menu(&atajo_items),
            )?;
            let secciones_items = primera_vez::SECCIONES
                .iter()
                .map(|&(clave, texto)| {
                    CheckMenuItem::with_id(
                        app,
                        format!("{}{clave}", primera_vez::PREFIJO_SECCION),
                        t(texto),
                        true,
                        primera_vez::seccion(&ajustes_iniciales.secciones, clave).unwrap_or(true),
                        None::<&str>,
                    )
                })
                .collect::<tauri::Result<Vec<_>>>()?;
            let secciones_menu =
                Submenu::with_items(app, t("Secciones"), true, &como_menu(&secciones_items))?;
            // S7: Ajustes › Sistema.
            let auriculares_item = CheckMenuItem::with_id(
                app,
                ID_AURICULARES,
                t("Incluir auriculares (lento: usa system_profiler)"),
                true,
                ajustes_iniciales.auriculares_bt,
                None::<&str>,
            )?;
            let sistema_menu = Submenu::with_items(app, t("Sistema"), true, &[&auriculares_item])?;
            let actividad_item = CheckMenuItem::with_id(
                app,
                "actividad_barra",
                t("Mostrar actividad en la barra"),
                true,
                ajustes_iniciales.actividad_en_barra,
                None::<&str>,
            )?;
            let pausa_item = CheckMenuItem::with_id(
                app,
                "pausa",
                t("Pausar mediciones"),
                true,
                false,
                None::<&str>,
            )?;
            let exportar_item = MenuItem::with_id(
                app,
                "ajustes:exportar",
                t("Exportar ajustes…"),
                true,
                None::<&str>,
            )?;
            let importar_item = MenuItem::with_id(
                app,
                "ajustes:importar",
                t("Importar ajustes…"),
                true,
                None::<&str>,
            )?;
            let restablecer_item = MenuItem::with_id(
                app,
                "ajustes:restablecer",
                t("Restablecer ajustes…"),
                true,
                None::<&str>,
            )?;
            let sep_ajustes = PredefinedMenuItem::separator(app)?;
            // The state rows go above the separator (`refrescar_actualizar`).
            let actualizar_auto_item = CheckMenuItem::with_id(
                app,
                actualizar::ID_AUTO,
                t("Buscar actualizaciones automáticamente"),
                actualizador.estado() != actualizar::Estado::Apagado,
                ajustes_iniciales.actualizar_auto,
                None::<&str>,
            )?;
            let sep_actualizar = PredefinedMenuItem::separator(app)?;
            let actualizar_menu = Submenu::with_items(
                app,
                t("Actualizaciones"),
                true,
                &[&sep_actualizar, &actualizar_auto_item],
            )?;
            let aviso_actualizar = MenuItem::with_id(
                app,
                actualizar::ID_AVISO,
                t("Actualización disponible"),
                true,
                None::<&str>,
            )?;
            let menu_volumenes = Arc::new(volumenes_app::MenuVolumenes::new(
                app.handle(),
                dir_ajustes.clone(),
            )?);
            app.manage(Arc::clone(&menu_volumenes));
            let menu_red = Arc::new(red_menu::MenuRed::nuevo(app.handle(), &ajustes_iniciales)?);
            app.manage(Arc::clone(&menu_red));
            let ajustes_menu = Submenu::with_items(
                app,
                t("Ajustes"),
                true,
                &[
                    &etiqueta_menu,
                    &paleta_menu,
                    &intervalo_menu,
                    &pausa_item,
                    &actividad_item,
                    &secciones_menu,
                    &sistema_menu,
                    &atajo_menu,
                    &menu_volumenes.ajustes_sub,
                    &menu_red.sub,
                    &historial_menu,
                    &reglas_item,
                    &arranque_item,
                    &actualizar_menu,
                    &sep_ajustes,
                    &exportar_item,
                    &importar_item,
                    &restablecer_item,
                ],
            )?;

            let mut filas_menu: Vec<&dyn IsMenuItem<tauri::Wry>> = vec![&titulo_disco, &libre_item];
            filas_menu.extend(
                filas_categorias
                    .iter()
                    .map(|(_, i)| i as &dyn IsMenuItem<tauri::Wry>),
            );
            let separador = || PredefinedMenuItem::separator(app);
            let (sep1, sep2, sep3, sep4, sep5) = (
                separador()?,
                separador()?,
                separador()?,
                separador()?,
                separador()?,
            );
            filas_menu.extend([
                &menu_volumenes.submenu as &dyn IsMenuItem<tauri::Wry>,
                &sep1,
                &titulo_desarrollo,
                &proyectos_menu,
                &worktrees_menu,
                &ambientes_menu,
                &sep5,
                &titulo_memoria,
                &swap_menu,
                &sep2,
                &titulo_analisis,
                &analizar_menu,
                &estado_analisis_item,
                &sep3,
                &seguro_item,
                &abrir_item,
                &sep4,
                &ajustes_menu,
                &quit_item,
            ]);
            let menu = Menu::with_items(app, &filas_menu)?;
            app.manage(Arc::new(BloqueDesarrollo {
                menu: menu.clone(),
                ancla: sep1.id().clone(),
                filas: vec![
                    titulo_desarrollo.kind(),
                    proyectos_menu.kind(),
                    worktrees_menu.kind(),
                    ambientes_menu.kind(),
                    sep5.kind(),
                ],
                visible: AtomicBool::new(true),
            }));
            poner_desarrollo(app.handle(), ajustes_iniciales.secciones.desarrollo);
            app.manage(Arc::new(MenuActualizar {
                menu: menu.clone(),
                sub: actualizar_menu,
                filas: Mutex::new(Vec::new()),
                aviso: aviso_actualizar,
                aviso_puesto: AtomicBool::new(false),
                ancla: sep4.id().clone(),
                auto_item: actualizar_auto_item,
            }));

            // El motor empaquetado dentro de la .app es el que hace que la
            // app sea autocontenida; si no está (modo desarrollo), se cae al
            // venv del repositorio.
            // Barrer antes de nada lo que dejó un cierre forzoso anterior.
            analisis::limpiar_temporales_huerfanos();

            let motor = analisis::localizar_motor(app.path().resource_dir().ok());
            let hay_motor = motor.is_some();
            menu_volumenes.poner_motor(hay_motor);
            let manager = Arc::new(AnalisisManager::new(motor.clone()));
            let servidor = Arc::new(Servidor::new());
            servidor.poner_historial(dir_ajustes.as_ref().map(|d| d.join(historial::FICHERO)));
            servidor.poner_config_bandeja(dir_ajustes.clone());
            app.manage(Arc::new(CacheHistorial::default()));
            // Managed state so the shutdown handler in `run()` below (which
            // runs outside `setup` and has no closure access to `manager`)
            // can still reach it to guarantee cleanup on any exit path, not
            // just the "quit" menu item.
            app.manage(Arc::clone(&manager));
            app.manage(Arc::clone(&servidor));
            let vista = Arc::new(Vista::default());
            app.manage(Arc::clone(&vista));
            let liberador = Liberador::new(
                app.handle().clone(),
                filas_categorias.clone(),
                seguro_item,
                liberar::Desarrollo {
                    proyectos: proyectos_menu,
                    worktrees: worktrees_menu,
                    ambientes: ambientes_menu,
                },
                motor.clone(),
                Arc::clone(&vista),
            );
            liberador.poner_excluidas(ajustes_iniciales.seguro_excluidas.clone());

            // Decirlo desde el arranque, no solo al pulsar: sin motor, el
            // indicador de disco sigue siendo perfectamente útil, así que la
            // app no se rompe -- pero el usuario tiene que saber por qué esa
            // opción está apagada.
            if !hay_motor {
                let _ = analizar_menu.set_enabled(false);
                let _ = estado_analisis_item.set_text(t("Motor de análisis no encontrado"));
            } else if !analisis::hay_acceso_total_al_disco() {
                // Decirlo al arrancar y no al terminar: el escaneo del disco
                // completo tarda un par de minutos, y hacer esperar todo eso
                // para anunciar un permiso que falta desde el principio es
                // gratuito.
                let _ = estado_analisis_item.set_text(t(
                    "Sin acceso total al disco: el análisis saldrá incompleto",
                ));
            }

            // Left click opens the panel; the menu stays on right click.
            let mut tray_builder = TrayIconBuilder::with_id(menu_nativo::ID_BANDEJA)
                .menu(&menu)
                .show_menu_on_left_click(false);
            let icono_inicial = lectura_inicial
                .as_ref()
                .and_then(|u| icono_anillo(u, &Reparto::default(), &ajustes_iniciales));
            match icono_inicial {
                Some(icon) => tray_builder = tray_builder.icon(icon),
                _ => {
                    // Disk read (or icon decode) failed at startup: fall
                    // back to the bundle icon rather than showing nothing.
                    if let Some(icon) = app.default_window_icon() {
                        tray_builder = tray_builder.icon(icon.clone());
                    }
                }
            }

            let filas_analisis = FilasAnalisis {
                app: app.handle().clone(),
                vista: Arc::clone(&vista),
                hay_motor,
                menu: menu.clone(),
                analizar: analizar_menu.clone(),
                estado: estado_analisis_item.clone(),
                detalle: detalle_item.clone(),
                detalle_puesta: Arc::new(AtomicBool::new(false)),
                cancelar: cancelar_item.clone(),
                cancelar_puesta: Arc::new(AtomicBool::new(false)),
                informe: informe_item.clone(),
            };
            filas_analisis.publicar(false);
            let _ = estado_analisis_item
                .text()
                .map(|t| vista.poner_estado_analisis(&t, None));
            vista.poner_grupo(
                vista::grupo::PIE,
                vista::GrupoVista {
                    // The first enabled one is the panel's footer button; the
                    // monitor is offered here so the history chart can open it.
                    filas: vec![
                        vista::accion("abrir", t("Abrir analizador completo"), true),
                        vista::accion(ID_MONITOR, t("Ver historial…"), true),
                        vista::accion(ID_REGLAS, t("Reglas de aviso…"), true),
                    ],
                    ..vista::GrupoVista::default()
                },
            );
            app.manage(Arc::new(Mando {
                etiqueta_items,
                paleta_items,
                ajustes: Arc::clone(&ajustes),
                dir_ajustes: dir_ajustes.clone(),
                filas_categorias: filas_categorias.clone(),
                arranque_item: arranque_item.clone(),
                manager: Arc::clone(&manager),
                servidor: Arc::clone(&servidor),
                motor_web: motor.clone(),
                abrir_item: abrir_item.clone(),
                filas_analisis,
                liberador: Arc::clone(&liberador),
                empaquetada,
                historial: Arc::clone(&historial),
                historial_item: historial_item.clone(),
                dias_items,
                intervalo_items,
                pausa_item,
                atajo_items: atajo_items.clone(),
                tono_item,
                actividad_item: actividad_item.clone(),
                secciones_items: secciones_items.clone(),
                auriculares_item,
            }));
            refrescar_actualizar(app.handle());
            actualizador.programar(app.handle(), {
                let a = Arc::clone(&ajustes);
                move || a.lock().unwrap().actualizar_auto
            });
            // After the tray exists: the shortcut opens the panel on it.
            let atajo = ajustes_iniciales.atajo;
            if let Err(e) = registrar_atajo(app.handle(), atajo) {
                eprintln!("El atajo {} no se pudo registrar: {e}", atajo.nombre());
                poner_atajo(&atajo_items, Atajo::Ninguno, Some(atajo));
            }

            let tray = tray_builder
                .on_menu_event(|app, event| despachar(app, event.id().as_ref()))
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        clic_izquierdo(tray, &rect);
                    }
                })
                .build(app)?;

            let muestreo = Arc::new(Muestreo::nuevo());
            *muestreo.intervalo.lock().unwrap() = ajustes_iniciales.intervalo();
            muestreo
                .auriculares
                .store(ajustes_iniciales.auriculares_bt, Ordering::Relaxed);
            muestreo
                .red_opciones
                .ip_publica
                .store(ajustes_iniciales.ip_publica, Ordering::Relaxed);
            muestreo
                .red_opciones
                .ssid
                .store(ajustes_iniciales.ssid_wifi, Ordering::Relaxed);
            // Battery, network and temperature history (the consumer keeps
            // this in step with Ajustes › Historial).
            muestreo
                .para_historial
                .store(historial.activo() && !historial.roto(), Ordering::Relaxed);
            app.manage(Arc::clone(&muestreo));
            let (pide_remedir, pedidos_remedir) = mpsc::sync_channel(1);
            let pintor = Arc::new(Pintor {
                pausado: Arc::clone(&muestreo.pausado),
                ultimas: Arc::clone(&muestreo.ultimas),
                tray,
                ajustes: Arc::clone(&ajustes),
                reparto: Arc::clone(&reparto),
                ultimo: Mutex::new((Vec::new(), String::new())),
                animando: AtomicUsize::new(0),
                hilo_animacion: AtomicBool::new(false),
                llenado: Mutex::new(None),
                remedir: pide_remedir,
                voz: Mutex::new(String::new()),
                volumen: Mutex::new(None),
            });
            app.manage(Arc::clone(&pintor));
            if let Some(uso) = lectura_inicial.as_ref() {
                pintor.pintar(uso);
            }
            app.manage(Arc::new(Mutex::new(item_actividad::Estado::default())));
            if !ajustes_iniciales.primera_vez_hecha {
                poner_vista_primera_vez(app.handle(), true);
                // The panel anchors to the icon, which macOS places a moment
                // after it is created.
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1500));
                    let h2 = h.clone();
                    let _ = h.run_on_main_thread(move || atajo_pulsado(&h2));
                });
            }
            poner_item_actividad(app.handle(), ajustes_iniciales.actividad_en_barra);
            poner_demanda_etiqueta(app.handle());
            menu_nativo::aplicar(app.handle());

            // The category split, measured off the main thread: the first
            // pass runs `du` for a few seconds, and the tray must be up and
            // showing the free gap before that finishes.
            {
                let pintor = Arc::clone(&pintor);
                let liberador = Arc::clone(&liberador);
                let mut listar = true;
                std::thread::spawn(move || loop {
                    // Probed on every pass, not once: cheap, and it also
                    // notices the permission being revoked. Granting it
                    // still needs a relaunch; macOS does not re-evaluate a
                    // running process.
                    let medido = categorias::medir(analisis::hay_acceso_total_al_disco());
                    *pintor.reparto.lock().unwrap() = medido;
                    if let Some(uso) = disk::read() {
                        pintor.pintar(&uso);
                        // On its own thread: it reads a lot, and "Liberar lo
                        // seguro" must not wait for it.
                        let liberador = Arc::clone(&liberador);
                        std::thread::spawn(move || {
                            let acceso = analisis::hay_acceso_total_al_disco();
                            liberador.poner_desglose(desglose::filas(
                                &desglose::medir(acceso),
                                categorias::bytes_de(Categoria::Resto, &uso, &medido),
                                acceso,
                            ));
                        });
                    }
                    // After the split, not before: both run `du`, and the
                    // ring is what the user sees first.
                    if listar {
                        liberador.refrescar();
                    }
                    listar = esperar_repaso(&pedidos_remedir, INTERVALO_CATEGORIAS);
                });
            }

            // Readers on a scheduler, and one consumer that keeps the latest of
            // each and refreshes the menu, the ring, the alerts and the panel.
            let panel = Arc::new(Panel::new(
                Arc::clone(&muestreo.demanda),
                muestreo.despertador.clone(),
            ));
            app.manage(Arc::clone(&panel));
            #[cfg(target_os = "macos")]
            panel::vigilar(app.handle().clone());
            {
                let (tx, rx) = mpsc::channel();
                muestreo.arrancar(tx);
                let pintor = Arc::clone(&pintor);
                let libre_item = libre_item.clone();
                let filas_categorias = filas_categorias.clone();
                let app_poller = app.handle().clone();
                let swap_menu = swap_menu.clone();
                let vista = Arc::clone(&vista);
                let muestreo = Arc::clone(&muestreo);
                let mut filas_swap = liberar::filas_swap(&[]);
                let (cargadas, mut recarga_reglas) = match dir_ajustes.as_deref() {
                    Some(d) => {
                        let (c, r) = reglas::cargar_y_vigilar(d);
                        (c, Some(r))
                    }
                    None => (reglas::cargar(std::path::Path::new("/nonexistent")), None),
                };
                if let Some(p) = cargadas.problema() {
                    eprintln!("reglas de aviso: {p}");
                }
                let entrada_inicial = reglas::Entrada {
                    libre_gb: lectura_inicial.map(|u| gb(u.available)),
                    usado_pct: lectura_inicial.map(|u| u.percent),
                    ..reglas::Entrada::default()
                };
                let (mut evaluador, avisos_iniciales) =
                    reglas::Evaluador::al_arrancar(&cargadas.reglas, &entrada_inicial);
                // Per-app writes are sampled only while a growth rule is on.
                muestreo.crecimiento.store(
                    !reglas::ventanas(evaluador.reglas()).is_empty(),
                    Ordering::Relaxed,
                );
                // And the battery with the panel closed only while a
                // low-battery rule is on.
                muestreo.bateria_por_reglas.store(
                    reglas::vigila_bateria(evaluador.reglas()),
                    Ordering::Relaxed,
                );
                let mut escrituras = crecimiento::Escrituras::default();
                // Free space over the longest growth window, for `caidas_gb`.
                let mut lecturas_libre: std::collections::VecDeque<(u64, f64)> =
                    std::collections::VecDeque::new();
                let arranque = std::time::Instant::now();
                let app_avisos = app.handle().clone();
                let mut culpable: Option<String> = None;
                let historial = Arc::clone(&historial);
                let historial_item = historial_item.clone();
                let mut historial_roto = false;
                let ajustes_salud = Arc::clone(&ajustes);
                let dir_salud = dir_ajustes.clone();
                let mut vigia_salud = avisos::VigiaSalud::nuevo(ajustes_iniciales.salud_avisada);
                std::thread::spawn(move || {
                    let notificar =
                        |aviso: &reglas::Aviso,
                         culpable: &Option<String>,
                         swap: u64,
                         escritores: Option<String>| {
                            let swap_gb = gb(swap);
                            let swap = culpable
                                .as_deref()
                                .filter(|_| swap_gb >= memoria::UMBRAL_SWAP_GB)
                                .map(|app| (swap_gb, app));
                            let (titulo, cuerpo) = reglas::texto(aviso, swap);
                            let crece =
                                matches!(aviso.metrica, reglas::Metrica::Crecimiento { .. });
                            let cuerpo = escritores.unwrap_or(cuerpo);
                            match aviso.tipo {
                                // Only a critical rule may interrupt (`validar`).
                                reglas::TipoAviso::Dialogo if aviso.critica => {
                                    app_avisos
                                        .dialog()
                                        .message(cuerpo)
                                        .title(titulo)
                                        .kind(MessageDialogKind::Warning)
                                        .show(|_| {});
                                }
                                _ if crece => notificar::enviar_como(
                                    empaquetada,
                                    notificar::PREFIJO_ACTIVIDAD,
                                    &titulo,
                                    &cuerpo,
                                ),
                                _ => notificar::enviar(empaquetada, &titulo, &cuerpo),
                            }
                        };
                    if !avisos_iniciales.is_empty() {
                        culpable = memoria::medir_culpables(0).and_then(|(app, _)| app);
                        for aviso in &avisos_iniciales {
                            notificar(aviso, &culpable, memoria::swap_usado().unwrap_or(0), None);
                        }
                    }
                    // Several readers come due together: handle all that is
                    // waiting, then touch the menu once.
                    while let Ok(primera) = rx.recv() {
                        let mut lote = vec![primera];
                        lote.extend(rx.try_iter());
                        for m in lote {
                            muestreo.ultimas.lock().unwrap().guardar(&m);
                            match m {
                                Muestra::Swap(bytes) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_otras);
                                    historial.anotar(Metrica::Swap, "", bytes as f64);
                                    let texto = memoria::texto_swap(gb(bytes));
                                    let _ = swap_menu.set_text(&texto);
                                    poner_vista_swap(&vista, &texto, &filas_swap);
                                }
                                Muestra::Culpables((app, cerrables)) => {
                                    culpable = app;
                                    poner_swap(
                                        &app_poller,
                                        &swap_menu,
                                        &mut filas_swap,
                                        &cerrables,
                                    );
                                    let texto = swap_menu.text().unwrap_or_default();
                                    poner_vista_swap(&vista, &texto, &filas_swap);
                                }
                                Muestra::Salud(Some(s)) => {
                                    if let Some(a) = vigia_salud.observar(&s) {
                                        let (titulo, cuerpo) = avisos::texto_salud(&a);
                                        notificar::enviar(empaquetada, &titulo, &cuerpo);
                                    }
                                    // Saved even when nothing was notified, so a
                                    // warning that cleared is forgotten on disk too.
                                    let estado = vigia_salud.estado();
                                    let mut a = ajustes_salud.lock().unwrap();
                                    if a.salud_avisada != estado {
                                        a.salud_avisada = estado;
                                        if let Some(dir) = dir_salud.as_deref() {
                                            let _ = a.guardar(dir);
                                        }
                                    }
                                }
                                Muestra::Salud(None) => {}
                                Muestra::Actividad(discos) => {
                                    actualizar_item_actividad(&app_poller, &discos);
                                    repintar_si(&pintor, &muestreo, plantilla::usa_actividad);
                                    let total = discos.iter().filter_map(|d| d.actual).fold(
                                        None,
                                        |acc: Option<(f64, f64)>, t| {
                                            let (l, e) = acc.unwrap_or_default();
                                            Some((l + t.lectura, e + t.escritura))
                                        },
                                    );
                                    if let Some((l, e)) = total {
                                        historial.anotar(Metrica::Lectura, "", l);
                                        historial.anotar(Metrica::Escritura, "", e);
                                    }
                                }
                                Muestra::Memoria(t) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_otras);
                                    historial.anotar(Metrica::Memoria, "", t.desglose.usada as f64);
                                    if let Some(p) = t.presion {
                                        let nivel = match p {
                                            estado_panel::Presion::Normal => 0.0,
                                            estado_panel::Presion::Aviso => 1.0,
                                            estado_panel::Presion::Critica => 2.0,
                                        };
                                        historial.anotar(Metrica::Presion, "", nivel);
                                    }
                                }
                                Muestra::Cpu(t) => {
                                    historial.anotar(Metrica::Cpu, "", t.total);
                                    repintar_si(&pintor, &muestreo, plantilla::usa_otras);
                                }
                                // S5, S6: only the label may need them here.
                                Muestra::Sensores(l) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_temp);
                                    if let Some(c) = sensores::temperatura_cpu(&l) {
                                        historial.anotar(Metrica::Temperatura, "", c);
                                    }
                                }
                                Muestra::Gpu(_) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_gpu);
                                }
                                Muestra::UsoDisco(u) => {
                                    let ventana = reglas::ventanas(evaluador.reglas())
                                        .last()
                                        .map_or(0, |m| u64::from(*m) * 60);
                                    if ventana > 0 {
                                        escrituras.anotar(
                                            arranque.elapsed().as_secs(),
                                            &u,
                                            ventana,
                                        );
                                    }
                                    if let Some(i) = app_poller.try_state::<Arc<iconos::Iconos>>() {
                                        let u = muestreo.ultimas.lock().unwrap().clone();
                                        poner_vista_procesos(&vista, &i, &u);
                                    }
                                }
                                Muestra::Bateria(b) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_bateria);
                                    // No battery, no series: never a zero.
                                    if let Some(p) = b.and_then(|b| b.porcentaje) {
                                        historial.anotar(Metrica::Bateria, "", p);
                                    }
                                }
                                Muestra::Bluetooth(_) => {}
                                Muestra::Red(r) => {
                                    repintar_si(&pintor, &muestreo, plantilla::usa_red);
                                    if let Some(t) = r.actual {
                                        historial.anotar(Metrica::Bajada, "", t.bajada);
                                        historial.anotar(Metrica::Subida, "", t.subida);
                                    }
                                }
                                Muestra::RedInfo(_) | Muestra::RedApps(_) => {}
                                Muestra::MemoriaApps(_) | Muestra::CpuApps(_) => {
                                    if let Some(i) = app_poller.try_state::<Arc<iconos::Iconos>>() {
                                        let u = muestreo.ultimas.lock().unwrap().clone();
                                        poner_vista_procesos(&vista, &i, &u);
                                    }
                                }
                                Muestra::Volumenes(todos) => {
                                    if let Some(menu) =
                                        app_poller.try_state::<Arc<volumenes_app::MenuVolumenes>>()
                                    {
                                        menu.actualizar(&app_poller, &todos, &vista, false);
                                        let otro =
                                            menu.volumen_de_barra(&todos).map(volumenes::como_uso);
                                        let cambio = *pintor.volumen.lock().unwrap() != otro;
                                        *pintor.volumen.lock().unwrap() = otro;
                                        if cambio || otro.is_some() {
                                            if let Some(uso) =
                                                muestreo.ultimas.lock().unwrap().disco
                                            {
                                                pintor.pintar(&uso);
                                            }
                                        }
                                    }
                                }
                                Muestra::Disco(usage) => {
                                    historial.anotar(Metrica::Libre, "", usage.available as f64);
                                    historial.anotar(Metrica::Purgable, "", usage.purgeable as f64);
                                    let mut texto = texto_libre(&usage);
                                    // The trend shows in the menu only when it is close.
                                    if let Some(d) = leer_historial(&app_poller)
                                        .tendencia
                                        .map(|t| t.dias)
                                        .filter(|d| *d <= prediccion::DIAS_PARA_EL_MENU)
                                    {
                                        texto = format!("{texto} · {}", prediccion::texto(d));
                                    }
                                    let _ = libre_item.set_text(texto);
                                    let reparto = *pintor.reparto.lock().unwrap();
                                    if reparto != Reparto::default() {
                                        for (c, item) in &filas_categorias {
                                            let _ = item
                                                .set_text(categorias::fila(*c, &usage, &reparto));
                                        }
                                    }
                                    if let Some(c) =
                                        recarga_reglas.as_mut().and_then(|r| r.si_cambio())
                                    {
                                        if let Some(p) = c.problema() {
                                            eprintln!("reglas de aviso: {p}");
                                        }
                                        evaluador.recargar(&c.reglas);
                                        let crece =
                                            !reglas::ventanas(evaluador.reglas()).is_empty();
                                        muestreo.crecimiento.store(crece, Ordering::Relaxed);
                                        if !crece {
                                            escrituras.vaciar();
                                        }
                                        muestreo.bateria_por_reglas.store(
                                            reglas::vigila_bateria(evaluador.reglas()),
                                            Ordering::Relaxed,
                                        );
                                    }
                                    let t = arranque.elapsed().as_secs();
                                    lecturas_libre.push_back((t, gb(usage.available)));
                                    let ventanas = reglas::ventanas(evaluador.reglas());
                                    let mas_larga =
                                        ventanas.last().map_or(0, |m| u64::from(*m) * 60);
                                    // Keep one reading older than the longest
                                    // window: the one it starts with.
                                    while lecturas_libre.len() > 1
                                        && lecturas_libre.get(1).is_some_and(|(t1, _)| {
                                            t.saturating_sub(*t1) >= mas_larga
                                        })
                                    {
                                        lecturas_libre.pop_front();
                                    }
                                    let entrada = {
                                        let u = muestreo.ultimas.lock().unwrap();
                                        entrada_reglas(
                                            &usage,
                                            &u,
                                            reglas::caidas(
                                                lecturas_libre.make_contiguous(),
                                                &ventanas,
                                            ),
                                            &app_poller,
                                        )
                                    };
                                    let avisos =
                                        evaluador.observar(&entrada, std::time::Instant::now());
                                    for aviso in &avisos {
                                        historial.evento(
                                            "aviso",
                                            (aviso.metrica == reglas::Metrica::LibreGbMenorQue
                                                && aviso.volumen.is_none())
                                            .then_some(usage.available as i64),
                                            Some(&aviso.regla),
                                        );
                                        let swap = muestreo.ultimas.lock().unwrap().swap;
                                        let escritores = match aviso.metrica {
                                            reglas::Metrica::Crecimiento { minutos } => {
                                                crecimiento::texto(&escrituras.culpables(
                                                    t.saturating_sub(u64::from(minutos) * 60),
                                                    crecimiento::CULPABLES,
                                                ))
                                            }
                                            _ => None,
                                        };
                                        notificar(aviso, &culpable, swap.unwrap_or(0), escritores);
                                    }
                                    pintor.pintar(&usage);
                                }
                            }
                        }
                        muestreo
                            .para_historial
                            .store(historial.activo() && !historial.roto(), Ordering::Relaxed);
                        if !historial_roto && historial.roto() {
                            // Said once, where the setting is.
                            historial_roto = true;
                            let _ = historial_item.set_text(t("Guardar historial (no disponible)"));
                            let _ = historial_item.set_enabled(false);
                        }
                        menu_nativo::aplicar(&app_poller);
                        avisar_panel(&app_poller);
                    }
                });
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            // Defensive backstop: if the app ever exits some other way than
            // the "quit" menu item (which already calls `kill_blocking`
            // itself), still make sure a running scan is killed before the
            // process actually goes away. `kill_blocking` is a no-op when
            // nothing is running, so this is safe to call unconditionally
            // on every exit.
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(manager) = app_handle.try_state::<Arc<AnalisisManager>>() {
                    manager.kill_blocking();
                }
                if let Some(servidor) = app_handle.try_state::<Arc<Servidor>>() {
                    servidor.kill_blocking();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::es_app_empaquetada;
    use std::path::Path;

    #[test]
    fn lo_purgable_se_muestra_aparte_y_nunca_suma_como_libre() {
        use super::{texto_libre, DiskUsage};
        let g = 1024 * 1024 * 1024;
        let u = |purgeable| DiskUsage {
            total: 460 * g,
            used: 446 * g,
            available: 14 * g,
            purgeable,
            percent: 97.0,
        };
        assert_eq!(texto_libre(&u(0)), "14,0 GB libres de 460,0 GB");
        assert_eq!(
            texto_libre(&u(g / 2)),
            "14,0 GB libres de 460,0 GB",
            "menos de 1 GB no merece ruido"
        );
        assert_eq!(
            texto_libre(&u(5 * g + g / 2)),
            "14,0 GB libres de 460,0 GB (+5,5 GB purgables)"
        );
    }

    #[test]
    fn solo_la_app_empaquetada_se_registra_para_arrancar() {
        assert!(es_app_empaquetada(Path::new(
            "/Applications/Disk Use Analyzer.app/Contents/MacOS/Disk Use Analyzer"
        )));
        assert!(!es_app_empaquetada(Path::new(
            "/Users/u/repo/desktop/src-tauri/target/debug/desktop"
        )));
    }
}

#[cfg(test)]
mod tests_repaso {
    use super::*;

    #[test]
    fn durante_una_limpieza_el_titulo_conserva_lo_habitual_y_suma_el_porcentaje() {
        assert_eq!(titulo_con_avance("35 GB", Some(0.426)), "35 GB · 42 %");
        assert_eq!(titulo_con_avance("", Some(0.42)), "42 %");
        assert_eq!(titulo_con_avance("35 GB", None), "35 GB");
    }

    #[test]
    fn un_repaso_pedido_no_espera_al_periodico_ni_vuelve_a_listar() {
        let (pide, pedidos) = mpsc::sync_channel(1);
        pide.try_send(()).unwrap();
        // A long limit: if the request were not seen, the test would hang here.
        assert!(!esperar_repaso(&pedidos, Duration::from_secs(600)));
    }

    #[test]
    fn el_repaso_periodico_tambien_lista_lo_que_se_puede_liberar() {
        let (_pide, pedidos) = mpsc::sync_channel::<()>(1);
        assert!(esperar_repaso(&pedidos, Duration::from_millis(1)));
    }

    #[test]
    fn varios_pedidos_mientras_se_mide_acaban_en_un_solo_repaso() {
        let (pide, pedidos) = mpsc::sync_channel(1);
        pide.try_send(()).unwrap();
        assert!(pide.try_send(()).is_err());
        assert!(!esperar_repaso(&pedidos, Duration::from_millis(1)));
        assert!(esperar_repaso(&pedidos, Duration::from_millis(1)));
    }
}
