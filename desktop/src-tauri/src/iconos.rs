//! App icons for the panel's lists, asked for by an opaque id.
//!
//! The panel never learns where an app lives: whoever lists an app registers
//! its bundle path here and hands the panel the id it gets back. The icon is
//! drawn once at 64 px (32 pt at 2×), turned into a PNG data URL, and cached.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Icon side in pixels.
pub const LADO: f64 = 64.0;

#[derive(Default)]
pub struct Iconos {
    rutas: Mutex<HashMap<String, PathBuf>>,
    cache: Mutex<HashMap<String, Option<String>>>,
}

/// The id for an app bundle: its name and a hash of its path, so two apps
/// with the same name stay apart and the path itself is not given away.
pub fn id_de(ruta: &Path) -> String {
    let nombre = ruta
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let token = crate::vista::opaco(&ruta.to_string_lossy());
    format!("app:{}:{}", limpiar(&nombre), &token[1..9])
}

/// Keeps letters, digits and spaces: the id is shown to nobody but must not
/// carry anything that reads as a path.
fn limpiar(nombre: &str) -> String {
    nombre
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect()
}

impl Iconos {
    pub fn registrar(&self, ruta: &Path) -> String {
        let id = id_de(ruta);
        self.rutas
            .lock()
            .unwrap()
            .insert(id.clone(), ruta.to_path_buf());
        id
    }

    /// The bundle registered under `id`, if any: only paths a reader found.
    pub fn ruta(&self, id: &str) -> Option<PathBuf> {
        self.rutas.lock().unwrap().get(id).cloned()
    }

    pub fn data_url(&self, id: &str) -> Option<String> {
        if let Some(hecho) = self.cache.lock().unwrap().get(id) {
            return hecho.clone();
        }
        let ruta = self.rutas.lock().unwrap().get(id).cloned()?;
        let url = png_de(&ruta).map(|png| format!("data:image/png;base64,{}", base64(&png)));
        self.cache
            .lock()
            .unwrap()
            .insert(id.to_string(), url.clone());
        url
    }
}

/// Standard base64 with padding.
pub fn base64(datos: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(datos.len().div_ceil(3) * 4);
    for trozo in datos.chunks(3) {
        let b = [
            trozo[0],
            *trozo.get(1).unwrap_or(&0),
            *trozo.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= trozo.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn png_de(ruta: &Path) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSImage, NSWorkspace,
    };
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

    let icono =
        NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&ruta.to_string_lossy()));
    let lado = NSSize::new(LADO, LADO);
    let lienzo = NSImage::initWithSize(NSImage::alloc(), lado);
    // `lockFocus` is deprecated in favour of drawing handlers, but it is the
    // short way to rasterise at one size, and it works on every macOS we run on.
    #[allow(deprecated)]
    {
        lienzo.lockFocus();
        icono.drawInRect_fromRect_operation_fraction(
            NSRect::new(NSPoint::new(0.0, 0.0), lado),
            NSRect::ZERO,
            NSCompositingOperation::Copy,
            1.0,
        );
        lienzo.unlockFocus();
    }
    let tiff = lienzo.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(png.to_vec())
}

#[cfg(not(target_os = "macos"))]
fn png_de(_: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_como_el_estandar() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn el_id_no_lleva_la_ruta_y_distingue_apps_con_el_mismo_nombre() {
        let a = id_de(Path::new("/Applications/Editor.app"));
        let b = id_de(Path::new("/Users/u/Applications/Editor.app"));
        assert!(a.starts_with("app:Editor:"));
        assert_ne!(a, b);
        assert!(!a.contains('/') && !b.contains("Users"));
    }

    #[test]
    fn un_id_desconocido_no_da_icono() {
        let i = Iconos::default();
        assert_eq!(i.data_url("app:Nada:00000000"), None);
        let id = i.registrar(Path::new("/Applications/Editor.app"));
        assert!(i.rutas.lock().unwrap().contains_key(&id));
    }
}
