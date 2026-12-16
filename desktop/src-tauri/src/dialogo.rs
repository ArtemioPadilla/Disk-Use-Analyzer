//! A native alert with a text field, for values the menu cannot offer as a
//! list: custom colours (B8) and the label template (B2).

/// Asks for a line of text. None when cancelled, or when not on the main
/// thread (an alert can only run there).
#[cfg(target_os = "macos")]
pub fn pedir_texto(titulo: &str, explicacion: &str, inicial: &str) -> Option<String> {
    use crate::textos::t;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSTextField};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

    let mtm = MainThreadMarker::new()?;
    // A menu-bar app is never frontmost: without this the alert opens
    // behind whatever the user was using.
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    let alerta = NSAlert::new(mtm);
    alerta.setMessageText(&NSString::from_str(titulo));
    alerta.setInformativeText(&NSString::from_str(explicacion));
    alerta.addButtonWithTitle(&NSString::from_str(t("Aceptar")));
    alerta.addButtonWithTitle(&NSString::from_str(t("Cancelar")));
    let campo = NSTextField::initWithFrame(
        NSTextField::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(320.0, 24.0)),
    );
    campo.setStringValue(&NSString::from_str(inicial));
    alerta.setAccessoryView(Some(&campo));
    alerta.window().setInitialFirstResponder(Some(&campo));
    let respuesta = alerta.runModal();
    (respuesta == NSAlertFirstButtonReturn).then(|| campo.stringValue().to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn pedir_texto(_titulo: &str, _explicacion: &str, _inicial: &str) -> Option<String> {
    None
}
