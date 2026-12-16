//! Ajustes › Red (S3): the two opt-in network figures, as check items. Both
//! start off; the texts say what turning them on does.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use tauri::menu::{CheckMenuItem, Submenu};
use tauri::Manager;

use crate::ajustes::Ajustes;
use crate::red_opciones::{self, ID_IP_PUBLICA, ID_SSID};
use crate::textos::t;

pub struct MenuRed {
    pub sub: Submenu<tauri::Wry>,
    ip_publica: CheckMenuItem<tauri::Wry>,
    ssid: CheckMenuItem<tauri::Wry>,
}

impl MenuRed {
    pub fn nuevo(app: &tauri::AppHandle, a: &Ajustes) -> tauri::Result<Self> {
        let ip_publica = CheckMenuItem::with_id(
            app,
            ID_IP_PUBLICA,
            t("Mostrar la IP pública (consulta un servicio externo)"),
            true,
            a.ip_publica,
            None::<&str>,
        )?;
        let ssid = CheckMenuItem::with_id(
            app,
            ID_SSID,
            t("Mostrar el nombre de la red Wi-Fi (pide permiso de Ubicación)"),
            true,
            a.ssid_wifi,
            None::<&str>,
        )?;
        let sub = Submenu::with_items(app, t("Red"), true, &[&ip_publica, &ssid])?;
        Ok(MenuRed {
            sub,
            ip_publica,
            ssid,
        })
    }

    /// A click on one of its items. True when `id` was one.
    pub fn despachar(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        ajustes: &Mutex<Ajustes>,
        dir: Option<&Path>,
    ) -> bool {
        let (item, ip) = match id {
            ID_IP_PUBLICA => (&self.ip_publica, true),
            ID_SSID => (&self.ssid, false),
            _ => return false,
        };
        let si = item.is_checked().unwrap_or(false);
        let actuales = {
            let mut a = ajustes.lock().unwrap();
            if ip {
                a.ip_publica = si;
            } else {
                a.ssid_wifi = si;
            }
            a.clone()
        };
        if let Some(dir) = dir {
            let _ = actuales.guardar(dir);
        }
        if let Some(m) = app.try_state::<Arc<crate::Muestreo>>() {
            let o = &m.red_opciones;
            let bandera = if ip { &o.ip_publica } else { &o.ssid };
            bandera.store(si, Ordering::Relaxed);
            m.despertador.despertar();
        }
        if si && !ip {
            red_opciones::pedir_permiso();
        }
        true
    }
}
