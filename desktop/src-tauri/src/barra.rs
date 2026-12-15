//! The tray item's own button, for what Tauri's tray API does not reach: the
//! VoiceOver label (B10) and a two-line title (B2).

use crate::estado::Estado;

/// What VoiceOver says for the icon: the free space and how worrying it is,
/// without opening anything.
pub fn etiqueta_accesible(libre_gb: f64, estado: Estado) -> String {
    let cifra = format!("{libre_gb:.1}").replace('.', ",");
    let como = match estado {
        Estado::Ok => "bien",
        Estado::Aviso => "aviso",
        Estado::Critico => "crítico",
    };
    format!("Disk Use Analyzer: {cifra} GB libres, {como}")
}

/// Runs `f` with the tray item's `NSStatusBarButton`, on the main thread.
#[cfg(target_os = "macos")]
pub fn con_boton<F>(tray: &tauri::tray::TrayIcon, f: F)
where
    F: FnOnce(&objc2_app_kit::NSStatusBarButton) + Send + 'static,
{
    let _ = tray.with_inner_tray_icon(move |t| {
        let Some(item) = t.ns_status_item() else {
            return;
        };
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        if let Some(boton) = item.button(mtm) {
            f(&boton);
        }
    });
}

/// Sets what VoiceOver reads for the icon.
#[cfg(target_os = "macos")]
pub fn poner_etiqueta_accesible(tray: &tauri::tray::TrayIcon, texto: String) {
    con_boton(tray, move |b| {
        use objc2_app_kit::NSAccessibility;
        b.setAccessibilityLabel(Some(&objc2_foundation::NSString::from_str(&texto)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voiceover_dice_lo_libre_y_el_estado() {
        assert_eq!(
            etiqueta_accesible(82.04, Estado::Ok),
            "Disk Use Analyzer: 82,0 GB libres, bien"
        );
        assert_eq!(
            etiqueta_accesible(30.0, Estado::Aviso),
            "Disk Use Analyzer: 30,0 GB libres, aviso"
        );
        assert_eq!(
            etiqueta_accesible(4.5, Estado::Critico),
            "Disk Use Analyzer: 4,5 GB libres, crítico"
        );
    }
}
