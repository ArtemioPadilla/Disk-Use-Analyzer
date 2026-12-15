//! Opening Activity Monitor on the tab that matches what the user was
//! looking at: Disk from the Actividad tab, Memory from Memoria, CPU from CPU.
//!
//! Activity Monitor keeps its last tab in `com.apple.ActivityMonitor` ›
//! `SelectedTab`; writing it before opening the app selects the tab. If the
//! app is already open it may stay where it was, which is acceptable.

/// Menu id suffix, after `externo:`, of "open Activity Monitor on a tab".
pub const PREFIJO: &str = "monitor:";

/// The tabs, by the index Activity Monitor stores.
pub fn indice(seccion: &str) -> Option<i64> {
    match seccion {
        "cpu" => Some(1),
        "memoria" => Some(2),
        "energia" => Some(3),
        "disco" => Some(4),
        "red" => Some(5),
        _ => None,
    }
}

/// The menu id that opens Activity Monitor on `seccion`.
pub fn id(seccion: &str) -> String {
    format!("{}{PREFIJO}{seccion}", crate::liberar::PREFIJO_EXTERNO)
}

/// Writes the tab Activity Monitor opens on. Failure is silent: the app still
/// opens, on whatever tab it had.
#[cfg(target_os = "macos")]
pub fn elegir_pestana(indice: i64) {
    use std::ffi::{c_char, c_void};
    type Ref = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    const SINT64: isize = 4;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(a: Ref, s: *const c_char, enc: u32) -> Ref;
        fn CFNumberCreate(a: Ref, tipo: isize, valor: *const c_void) -> Ref;
        fn CFPreferencesSetAppValue(clave: Ref, valor: Ref, app: Ref);
        fn CFPreferencesAppSynchronize(app: Ref) -> u8;
        fn CFRelease(r: Ref);
    }
    unsafe {
        let app = CFStringCreateWithCString(
            std::ptr::null(),
            c"com.apple.ActivityMonitor".as_ptr(),
            UTF8,
        );
        let clave = CFStringCreateWithCString(std::ptr::null(), c"SelectedTab".as_ptr(), UTF8);
        let valor = CFNumberCreate(std::ptr::null(), SINT64, (&indice as *const i64).cast());
        if !app.is_null() && !clave.is_null() && !valor.is_null() {
            CFPreferencesSetAppValue(clave, valor, app);
            CFPreferencesAppSynchronize(app);
        }
        for r in [app, clave, valor] {
            if !r.is_null() {
                CFRelease(r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_seccion_su_pestana() {
        assert_eq!(indice("cpu"), Some(1));
        assert_eq!(indice("memoria"), Some(2));
        assert_eq!(indice("disco"), Some(4));
        assert_eq!(indice("../../etc"), None);
        assert_eq!(indice(""), None);
    }
}
