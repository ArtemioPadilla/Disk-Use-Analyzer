//! A native alert with a text field, for values the menu cannot offer as a
//! list: custom colours (B8) and the label template (B2). Also the check
//! boxes of "Liberar lo seguro" (E4.6).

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

/// E4.6: a native alert with one check box per `casillas`, each starting as
/// `Casilla::marcada`, and a line with what the checked ones add up to. The
/// first button frees and is disabled while nothing is checked. Returns each
/// box's state when that button is pressed; None when cancelled, or when not
/// on the main thread.
#[cfg(target_os = "macos")]
pub fn elegir_casillas(
    titulo: &str,
    explicacion: &str,
    boton: &str,
    casillas: &[crate::seguro::Casilla],
) -> Option<Vec<bool>> {
    use crate::textos::t;
    use objc2::rc::Retained;
    use objc2::sel;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSControlStateValueOff,
        NSControlStateValueOn, NSLayoutAttribute, NSStackView, NSTextField,
        NSUserInterfaceLayoutOrientation, NSView,
    };
    use objc2_foundation::{NSArray, NSSize, NSString};

    let mtm = MainThreadMarker::new()?;
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    let alerta = NSAlert::new(mtm);
    alerta.setMessageText(&NSString::from_str(titulo));
    alerta.setInformativeText(&NSString::from_str(explicacion));
    let liberar = alerta.addButtonWithTitle(&NSString::from_str(boton));
    alerta.addButtonWithTitle(&NSString::from_str(t("Cancelar")));

    let botones: Vec<(Retained<NSButton>, u64)> = casillas
        .iter()
        .map(|c| {
            // SAFETY: no target or action yet; `Casillas` sets both below.
            let b = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(&c.texto),
                    None,
                    None,
                    mtm,
                )
            };
            b.setState(if c.marcada {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            (b, c.bytes)
        })
        .collect();
    let total = NSTextField::labelWithString(&NSString::new(), mtm);
    let mut vistas: Vec<&NSView> = botones.iter().map(|(b, _)| &**b as &NSView).collect();
    vistas.push(&total);
    let pila = NSStackView::stackViewWithViews(&NSArray::from_slice(&vistas), mtm);
    pila.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    pila.setAlignment(NSLayoutAttribute::Leading);
    pila.setSpacing(6.0);

    let controlador = casillas_mac::Casillas::new(
        mtm,
        casillas_mac::Estado {
            casillas: botones.clone(),
            total: total.clone(),
            boton: liberar.clone(),
        },
    );
    for (b, _) in &botones {
        // SAFETY: `controlador` answers `cambio:`, and outlives the alert's
        // modal loop; a control does not retain its target.
        unsafe {
            b.setTarget(Some(&controlador));
            b.setAction(Some(sel!(cambio:)));
        }
    }
    controlador.actualizar();
    // Room for the longest title and the line under the boxes.
    let medida = pila.fittingSize();
    pila.setFrameSize(NSSize::new(medida.width.max(320.0), medida.height));
    alerta.setAccessoryView(Some(&pila));
    alerta.layout();

    let respuesta = alerta.runModal();
    let estados = botones
        .iter()
        .map(|(b, _)| b.state() == NSControlStateValueOn)
        .collect();
    drop(controlador);
    (respuesta == NSAlertFirstButtonReturn).then_some(estados)
}

#[cfg(not(target_os = "macos"))]
pub fn elegir_casillas(
    _titulo: &str,
    _explicacion: &str,
    _boton: &str,
    _casillas: &[crate::seguro::Casilla],
) -> Option<Vec<bool>> {
    None
}

/// The target of the check boxes: on every click, the line under them and
/// whether the button that frees can be pressed.
#[cfg(target_os = "macos")]
mod casillas_mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSButton, NSControlStateValueOn, NSTextField};
    use objc2_foundation::{NSObjectProtocol, NSString};

    pub struct Estado {
        /// Each box and the bytes its rule is estimated to free.
        pub casillas: Vec<(Retained<NSButton>, u64)>,
        pub total: Retained<NSTextField>,
        pub boton: Retained<NSButton>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "DiskUseAnalyzerCasillasSeguro"]
        #[ivars = Estado]
        pub struct Casillas;

        unsafe impl NSObjectProtocol for Casillas {}

        impl Casillas {
            #[unsafe(method(cambio:))]
            fn cambio(&self, _emisor: Option<&AnyObject>) {
                self.actualizar();
            }
        }
    );

    impl Casillas {
        pub fn new(mtm: MainThreadMarker, estado: Estado) -> Retained<Self> {
            let este = Self::alloc(mtm).set_ivars(estado);
            // SAFETY: NSObject's designated initializer.
            unsafe { msg_send![super(este), init] }
        }

        pub fn actualizar(&self) {
            let e = self.ivars();
            let estados: Vec<(bool, u64)> = e
                .casillas
                .iter()
                .map(|(b, bytes)| (b.state() == NSControlStateValueOn, *bytes))
                .collect();
            let (texto, activo) = crate::seguro::resumen(&estados);
            e.total.setStringValue(&NSString::from_str(&texto));
            e.boton.setEnabled(activo);
        }
    }
}
