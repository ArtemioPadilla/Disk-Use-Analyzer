//! The panel: a window anchored under the tray icon, opened with a left click.
//!
//! A right click still opens the native menu, which keeps every action and
//! setting. The panel shows the same things with charts, and its buttons send
//! menu ids back (see `vista.rs`): it has no actions of its own.
//!
//! The window is created on the first click and hidden, not destroyed, when it
//! closes, so reopening is instant. After `VIDA_OCULTO` hidden it is destroyed
//! to give back the webview's memory. If it cannot be created at all, a left
//! click opens the menu instead: the icon never stops working.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::muestreo::{Demanda, Despertador, Pestana};

/// The window's label, also the target of the `panel:estado` event.
pub const ETIQUETA: &str = "panel";
/// Width in points, like Stats' popovers.
pub const ANCHO: f64 = 340.0;
/// Gap between the menu bar and the panel, and to the screen's edges, in points.
pub const MARGEN: f64 = 6.0;
/// Height until the page says how tall it is.
pub const ALTO_INICIAL: f64 = 520.0;
/// At most this share of the screen's height; beyond it the page scrolls.
pub const PARTE_MAXIMA: f64 = 0.8;
/// A click on the icon this soon after the panel closed for losing focus is
/// the click that made it lose focus: it must not reopen it.
pub const ESPERA_TRAS_FOCO: Duration = Duration::from_millis(250);
/// Destroyed after this long hidden.
pub const VIDA_OCULTO: Duration = Duration::from_secs(10 * 60);

/// A rectangle in physical pixels, origin top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caja {
    pub x: f64,
    pub y: f64,
    pub ancho: f64,
    pub alto: f64,
}

/// Top-left corner of the panel: centred under the icon, kept inside the
/// screen's work area, `margen` below the menu bar.
pub fn posicion(icono: Caja, ancho: f64, pantalla: Caja, margen: f64) -> (f64, f64) {
    let centro = icono.x + icono.ancho / 2.0;
    let minimo = pantalla.x + margen;
    let maximo = pantalla.x + pantalla.ancho - ancho - margen;
    let x = if maximo < minimo {
        pantalla.x
    } else {
        (centro - ancho / 2.0).clamp(minimo, maximo)
    };
    let y = (icono.y + icono.alto).max(pantalla.y) + margen;
    (x, y)
}

/// The height to give the panel: what the page asks for, at most
/// `PARTE_MAXIMA` of the screen, and never past its bottom edge.
pub fn alto_permitido(pedido: f64, pantalla: Caja, y: f64, margen: f64) -> f64 {
    let hasta_abajo = pantalla.y + pantalla.alto - y - margen;
    pedido
        .min(pantalla.alto * PARTE_MAXIMA)
        .min(hasta_abajo)
        .max(1.0)
}

/// Tells a click that should toggle the panel from the click that just made it
/// lose focus.
#[derive(Debug, Default)]
pub struct FiltroClic {
    cerrado_por_foco: Option<Instant>,
}

impl FiltroClic {
    pub fn cerro_por_foco(&mut self, ahora: Instant) {
        self.cerrado_por_foco = Some(ahora);
    }

    /// Whether a click at `ahora` should open the panel.
    pub fn abre(&mut self, ahora: Instant) -> bool {
        match self.cerrado_por_foco.take() {
            Some(t) => ahora.duration_since(t) > ESPERA_TRAS_FOCO,
            None => true,
        }
    }
}

/// The panel's shared state. The window code below is built only on macOS.
pub struct Panel {
    pub demanda: Arc<Mutex<Demanda>>,
    pub despertador: Despertador,
    filtro: Mutex<FiltroClic>,
    /// The icon's last known rectangle, to anchor a panel opened by shortcut.
    icono: Mutex<Option<Caja>>,
    oculto_desde: Mutex<Option<Instant>>,
    /// Height the page asked for, in points.
    alto: Mutex<f64>,
    visible: AtomicBool,
    /// The window could not be created: left click opens the menu.
    roto: AtomicBool,
    /// The tab to open on next time (the activity item opens on Actividad).
    abrir_en: Mutex<Option<Pestana>>,
}

impl Panel {
    pub fn new(demanda: Arc<Mutex<Demanda>>, despertador: Despertador) -> Self {
        Panel {
            demanda,
            despertador,
            filtro: Mutex::new(FiltroClic::default()),
            icono: Mutex::new(None),
            oculto_desde: Mutex::new(None),
            alto: Mutex::new(ALTO_INICIAL),
            visible: AtomicBool::new(false),
            roto: AtomicBool::new(false),
            abrir_en: Mutex::new(None),
        }
    }

    pub fn visible(&self) -> bool {
        self.visible.load(Ordering::SeqCst)
    }

    pub fn roto(&self) -> bool {
        self.roto.load(Ordering::SeqCst)
    }

    pub fn recordar_icono(&self, c: Caja) {
        *self.icono.lock().unwrap() = Some(c);
    }

    pub fn icono(&self) -> Option<Caja> {
        *self.icono.lock().unwrap()
    }

    pub fn abrir_en(&self, p: Option<Pestana>) {
        *self.abrir_en.lock().unwrap() = p;
    }

    pub fn tomar_pestana_inicial(&self) -> Option<Pestana> {
        self.abrir_en.lock().unwrap().take()
    }

    pub fn alto(&self) -> f64 {
        *self.alto.lock().unwrap()
    }

    pub fn poner_alto(&self, px: f64) {
        if px.is_finite() && px > 0.0 {
            *self.alto.lock().unwrap() = px;
        }
    }

    pub fn pestana(&self, p: Pestana) {
        self.demanda.lock().unwrap().pestana = Some(p);
    }

    fn marcar_visible(&self, si: bool) {
        self.visible.store(si, Ordering::SeqCst);
        self.demanda.lock().unwrap().panel_abierto = si;
        *self.oculto_desde.lock().unwrap() = (!si).then(Instant::now);
        if si {
            // Fresh figures for whoever just opened it.
            self.despertador.despertar();
        }
    }

    /// Hidden for longer than `VIDA_OCULTO`: time to destroy the window.
    pub fn caducado(&self, ahora: Instant) -> bool {
        self.oculto_desde
            .lock()
            .unwrap()
            .is_some_and(|t| ahora.duration_since(t) >= VIDA_OCULTO)
    }
}

#[cfg(target_os = "macos")]
mod ventana {
    use super::*;
    use tauri::utils::config::WindowEffectsConfig;
    use tauri::window::{Effect, EffectState};
    use tauri::{
        AppHandle, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl,
        WebviewWindow, WebviewWindowBuilder, WindowEvent,
    };

    /// A `tauri::Rect` (physical on macOS) as a `Caja`.
    pub fn caja_de(r: &tauri::Rect, escala: f64) -> Caja {
        let p = match r.position {
            Position::Physical(p) => (p.x as f64, p.y as f64),
            Position::Logical(l) => (l.x * escala, l.y * escala),
        };
        let s = match r.size {
            Size::Physical(s) => (s.width as f64, s.height as f64),
            Size::Logical(l) => (l.width * escala, l.height * escala),
        };
        Caja {
            x: p.0,
            y: p.1,
            ancho: s.0,
            alto: s.1,
        }
    }

    fn ventana(app: &AppHandle) -> Option<WebviewWindow> {
        app.get_webview_window(ETIQUETA)
    }

    fn crear(app: &AppHandle) -> tauri::Result<WebviewWindow> {
        let w = WebviewWindowBuilder::new(app, ETIQUETA, WebviewUrl::App("panel.html".into()))
            .title("Disk Use Analyzer")
            .inner_size(ANCHO, ALTO_INICIAL)
            .decorations(false)
            .transparent(true)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .shadow(true)
            .accept_first_mouse(true)
            .visible(false)
            .effects(WindowEffectsConfig {
                effects: vec![Effect::Popover],
                state: Some(EffectState::Active),
                radius: Some(10.0),
                color: None,
            })
            .build()?;
        if let Ok(ptr) = w.ns_window() {
            // Above full-screen apps and on every Space, like a menu.
            let ns = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
            ns.setCollectionBehavior(
                objc2_app_kit::NSWindowCollectionBehavior::CanJoinAllSpaces
                    | objc2_app_kit::NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
            ns.setLevel(objc2_app_kit::NSPopUpMenuWindowLevel);
        }
        let app2 = app.clone();
        w.on_window_event(move |e| {
            if let WindowEvent::Focused(false) = e {
                if let Some(p) = app2.try_state::<Arc<Panel>>() {
                    if p.visible() {
                        p.filtro.lock().unwrap().cerro_por_foco(Instant::now());
                        ocultar(&app2);
                    }
                }
            }
        });
        Ok(w)
    }

    /// Places and sizes the window for the icon's current rectangle.
    fn colocar(app: &AppHandle, w: &WebviewWindow, panel: &Panel) {
        let Some(icono) = panel.icono() else {
            return;
        };
        let Ok(Some(monitor)) = app.monitor_from_point(icono.x, icono.y) else {
            return;
        };
        let escala = monitor.scale_factor();
        let area = monitor.work_area();
        let pantalla = Caja {
            x: area.position.x as f64,
            y: area.position.y as f64,
            ancho: area.size.width as f64,
            alto: area.size.height as f64,
        };
        let ancho = ANCHO * escala;
        let margen = MARGEN * escala;
        let (x, y) = posicion(icono, ancho, pantalla, margen);
        let alto = alto_permitido(panel.alto() * escala, pantalla, y, margen);
        let _ = w.set_size(PhysicalSize::new(ancho.round() as u32, alto.round() as u32));
        let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }

    /// Shows the panel. Returns false when the window could not be created.
    pub fn mostrar(app: &AppHandle) -> bool {
        let Some(panel) = app.try_state::<Arc<Panel>>() else {
            return false;
        };
        let w = match ventana(app) {
            Some(w) => w,
            None => match crear(app) {
                Ok(w) => w,
                Err(e) => {
                    if !panel.roto.swap(true, Ordering::SeqCst) {
                        eprintln!(
                            "No se pudo crear el panel: {e}. El clic izquierdo abrirá el menú."
                        );
                    }
                    return false;
                }
            },
        };
        colocar(app, &w, &panel);
        panel.marcar_visible(true);
        let _ = w.show();
        let _ = w.set_focus();
        true
    }

    pub fn ocultar(app: &AppHandle) {
        if let Some(panel) = app.try_state::<Arc<Panel>>() {
            panel.marcar_visible(false);
        }
        if let Some(w) = ventana(app) {
            let _ = w.hide();
        }
    }

    /// A left click on the icon. Returns false when the menu should open instead.
    pub fn alternar(app: &AppHandle, icono: Option<Caja>) -> bool {
        let Some(panel) = app.try_state::<Arc<Panel>>() else {
            return false;
        };
        if panel.roto() {
            return false;
        }
        if let Some(c) = icono {
            panel.recordar_icono(c);
        }
        if panel.visible() {
            ocultar(app);
            return true;
        }
        if !panel.filtro.lock().unwrap().abre(Instant::now()) {
            return true;
        }
        mostrar(app)
    }

    /// The page asked for a height: resize if open.
    pub fn ajustar_alto(app: &AppHandle, px: f64) {
        let Some(panel) = app.try_state::<Arc<Panel>>() else {
            return;
        };
        panel.poner_alto(px);
        if panel.visible() {
            if let Some(w) = ventana(app) {
                colocar(app, &w, &panel);
            }
        }
    }

    /// Destroys the window once it has been hidden for a while.
    pub fn vigilar(app: AppHandle) {
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(60));
            let Some(panel) = app.try_state::<Arc<Panel>>() else {
                continue;
            };
            if panel.caducado(Instant::now()) {
                if let Some(w) = ventana(&app) {
                    let _ = w.destroy();
                }
                *panel.oculto_desde.lock().unwrap() = None;
            }
        });
    }
}

#[cfg(target_os = "macos")]
pub use ventana::{ajustar_alto, alternar, caja_de, mostrar, ocultar, vigilar};

#[cfg(test)]
mod tests {
    use super::*;

    const PANTALLA: Caja = Caja {
        x: 0.0,
        y: 48.0,
        ancho: 3024.0,
        alto: 1916.0,
    };

    fn icono(x: f64) -> Caja {
        Caja {
            x,
            y: 0.0,
            ancho: 60.0,
            alto: 48.0,
        }
    }

    #[test]
    fn el_panel_se_centra_bajo_el_icono() {
        let (x, y) = posicion(icono(1500.0), 680.0, PANTALLA, 12.0);
        assert_eq!(x, 1500.0 + 30.0 - 340.0);
        assert_eq!(y, 48.0 + 12.0);
    }

    #[test]
    fn junto_al_borde_derecho_no_se_sale_de_la_pantalla() {
        let (x, _) = posicion(icono(2980.0), 680.0, PANTALLA, 12.0);
        assert_eq!(x, 3024.0 - 680.0 - 12.0);
    }

    #[test]
    fn en_un_segundo_monitor_a_la_izquierda_usa_sus_coordenadas_negativas() {
        let izquierda = Caja {
            x: -1920.0,
            y: 25.0,
            ancho: 1920.0,
            alto: 1055.0,
        };
        let i = Caja {
            x: -1900.0,
            y: 0.0,
            ancho: 30.0,
            alto: 25.0,
        };
        let (x, y) = posicion(i, 340.0, izquierda, 6.0);
        assert_eq!(x, -1920.0 + 6.0);
        assert_eq!(y, 31.0);
    }

    #[test]
    fn una_pantalla_mas_estrecha_que_el_panel_lo_pega_a_la_izquierda() {
        let estrecha = Caja {
            x: 100.0,
            y: 25.0,
            ancho: 300.0,
            alto: 800.0,
        };
        assert_eq!(posicion(icono(200.0), 340.0, estrecha, 6.0).0, 100.0);
    }

    #[test]
    fn el_alto_no_pasa_del_ochenta_por_ciento_ni_del_borde_inferior() {
        let y = 60.0;
        assert_eq!(alto_permitido(500.0, PANTALLA, y, 12.0), 500.0);
        assert_eq!(alto_permitido(5000.0, PANTALLA, y, 12.0), 1916.0 * 0.8);
        let baja = Caja {
            alto: 300.0,
            ..PANTALLA
        };
        assert_eq!(
            alto_permitido(5000.0, baja, y, 12.0),
            300.0 * 0.8
        );
        // Opened low on the screen, the bottom edge is what limits it.
        assert_eq!(
            alto_permitido(5000.0, baja, 200.0, 12.0),
            48.0 + 300.0 - 200.0 - 12.0
        );
    }

    #[test]
    fn el_clic_que_hizo_perder_el_foco_no_reabre_el_panel() {
        let mut f = FiltroClic::default();
        let t = Instant::now();
        assert!(f.abre(t), "sin cierre previo, abre");
        f.cerro_por_foco(t);
        assert!(!f.abre(t + Duration::from_millis(100)));
        assert!(
            f.abre(t + Duration::from_millis(150)),
            "el filtro se usa una vez"
        );
        f.cerro_por_foco(t);
        assert!(f.abre(t + Duration::from_millis(400)));
    }

    #[test]
    fn abrirlo_lo_marca_en_la_demanda_y_cerrarlo_empieza_a_contar() {
        let p = Panel::new(
            Arc::new(Mutex::new(Demanda::default())),
            Despertador::default(),
        );
        p.marcar_visible(true);
        assert!(p.demanda.lock().unwrap().panel_abierto);
        assert!(!p.caducado(Instant::now() + VIDA_OCULTO * 2));
        p.marcar_visible(false);
        assert!(!p.demanda.lock().unwrap().panel_abierto);
        assert!(p.caducado(Instant::now() + VIDA_OCULTO));
        assert!(!p.caducado(Instant::now()));
    }
}
