//! Desktop notifications through `UNUserNotificationCenter`.
//!
//! `tauri-plugin-notification` 2.4 posts through `NSUserNotification`, which
//! Apple deprecated in macOS 11. On macOS 27 its notifications never arrived
//! and it reported no error — the one failure mode a low-disk warning cannot
//! afford, since the user only finds out when the disk is already full. This
//! uses the replacement API directly.
//!
//! `UNUserNotificationCenter` raises an Objective-C exception when the process
//! is not inside an app bundle, so both entry points take `empaquetada` and do
//! nothing from `cargo run` or a test.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

/// Asks macOS for permission to show alerts. The first call shows the system
/// prompt; later calls return the stored answer without asking again.
pub fn pedir_permiso(empaquetada: bool) {
    if !empaquetada {
        return;
    }
    let centro = UNUserNotificationCenter::currentNotificationCenter();
    let al_responder = RcBlock::new(|_concedido: Bool, _error: *mut NSError| {});
    centro.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &al_responder,
    );
}

/// Posts a notification. Fire and forget: if the user denied permission,
/// macOS drops it, which is the user's call to make.
pub fn enviar(empaquetada: bool, titulo: &str, cuerpo: &str) {
    enviar_como(empaquetada, PREFIJO_DISCO, titulo, cuerpo);
}

/// Identifier prefix of the ordinary notifications.
pub const PREFIJO_DISCO: &str = "disco";
/// Identifier prefix of a growth alert (D9): clicking it opens the panel on
/// the Actividad tab.
pub const PREFIJO_ACTIVIDAD: &str = "actividad";

/// Posts a notification whose identifier starts with `prefijo`, which is
/// what `al_pulsar` gets back when the user clicks it.
pub fn enviar_como(empaquetada: bool, prefijo: &str, titulo: &str, cuerpo: &str) {
    if !empaquetada {
        return;
    }
    let centro = UNUserNotificationCenter::currentNotificationCenter();
    let contenido = UNMutableNotificationContent::new();
    contenido.setTitle(&NSString::from_str(titulo));
    contenido.setBody(&NSString::from_str(cuerpo));
    // A fresh identifier per notification: reusing one would make macOS
    // replace the previous alert instead of showing the new one.
    let id = NSString::from_str(&format!(
        "{prefijo}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let peticion =
        UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &contenido, None);
    centro.addNotificationRequest_withCompletionHandler(&peticion, None);
}

/// What runs when the user clicks one of our notifications: it gets the
/// identifier's prefix (`PREFIJO_DISCO`, `PREFIJO_ACTIVIDAD`).
type AlPulsar = Box<dyn Fn(&str) + Send + Sync>;
static AL_PULSAR: std::sync::OnceLock<AlPulsar> = std::sync::OnceLock::new();

objc2::define_class!(
    // Only answers clicks: without `willPresentNotification`, macOS shows a
    // notification exactly as it did with no delegate at all.
    #[unsafe(super(NSObject))]
    #[name = "DiskUseAnalyzerDelegadoAvisos"]
    struct Delegado;

    unsafe impl NSObjectProtocol for Delegado {}

    unsafe impl UNUserNotificationCenterDelegate for Delegado {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn pulsada(
            &self,
            _centro: &UNUserNotificationCenter,
            respuesta: &UNNotificationResponse,
            fin: &block2::DynBlock<dyn Fn()>,
        ) {
            let id = respuesta.notification().request().identifier().to_string();
            let prefijo = id.rsplit_once('-').map_or(id.as_str(), |(p, _)| p);
            if let Some(f) = AL_PULSAR.get() {
                f(prefijo);
            }
            fin.call(());
        }
    }
);

/// Sets what a click on a notification does. Once; later calls are ignored.
pub fn al_pulsar(empaquetada: bool, f: impl Fn(&str) + Send + Sync + 'static) {
    if !empaquetada || AL_PULSAR.set(Box::new(f)).is_err() {
        return;
    }
    use objc2::AllocAnyThread;
    let delegado: objc2::rc::Retained<Delegado> =
        unsafe { objc2::msg_send![Delegado::alloc(), init] };
    let centro = UNUserNotificationCenter::currentNotificationCenter();
    centro.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*delegado)));
    // The center keeps only a weak reference: the delegate lives as long as
    // the app.
    std::mem::forget(delegado);
}
