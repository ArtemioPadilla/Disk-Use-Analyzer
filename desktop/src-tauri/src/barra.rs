//! The tray item's own button, for what Tauri's tray API does not reach: the
//! VoiceOver label (B10) and a two-line title (B2).

use crate::estado::Estado;
use crate::textos::{decimal, t, tf};

/// What VoiceOver says for the icon: the free space and how worrying it is,
/// without opening anything.
pub fn etiqueta_accesible(libre_gb: f64, estado: Estado) -> String {
    let cifra = decimal(format!("{libre_gb:.1}"));
    let como = match estado {
        Estado::Ok => t("bien"),
        Estado::Aviso => t("aviso"),
        Estado::Critico => t("crítico"),
    };
    tf("Disk Use Analyzer: {} GB libres, {}", &[&cifra, &como])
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

/// Points of the two-line label: two lines of this fit the 22-point bar.
pub const PUNTOS_DOS_LINEAS: f64 = 9.0;

/// Two short lines stacked beside the ring, as Stats does for its network
/// item. Tauri only sets a plain title, so this replaces it with an
/// attributed one; call it after `set_title`, which it then overrides.
#[cfg(target_os = "macos")]
pub fn poner_dos_lineas(tray: &tauri::tray::TrayIcon, arriba: String, abajo: String) {
    con_boton(tray, move |b| {
        use objc2::runtime::AnyObject;
        use objc2_app_kit::{
            NSBaselineOffsetAttributeName, NSFont, NSFontAttributeName, NSFontWeightRegular,
            NSMutableParagraphStyle, NSParagraphStyleAttributeName,
        };
        use objc2_foundation::{NSAttributedString, NSDictionary, NSNumber, NSString};

        let fuente = unsafe {
            NSFont::monospacedDigitSystemFontOfSize_weight(PUNTOS_DOS_LINEAS, NSFontWeightRegular)
        };
        let estilo = NSMutableParagraphStyle::new();
        // Tight lines, so both fit in the bar's height.
        estilo.setMinimumLineHeight(PUNTOS_DOS_LINEAS + 1.0);
        estilo.setMaximumLineHeight(PUNTOS_DOS_LINEAS + 1.0);
        // To verify on a Mac, with and without a notch: the block sits
        // centred in the bar.
        let desplazamiento = NSNumber::new_f64(-(PUNTOS_DOS_LINEAS / 2.0));
        let claves = unsafe {
            [
                NSFontAttributeName,
                NSParagraphStyleAttributeName,
                NSBaselineOffsetAttributeName,
            ]
        };
        let valores: [&AnyObject; 3] = [fuente.as_ref(), estilo.as_ref(), desplazamiento.as_ref()];
        let atributos = NSDictionary::from_slices(&claves, &valores);
        let texto = unsafe {
            NSAttributedString::new_with_attributes(
                &NSString::from_str(&format!("{arriba}\n{abajo}")),
                &atributos,
            )
        };
        b.setAttributedTitle(&texto);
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
