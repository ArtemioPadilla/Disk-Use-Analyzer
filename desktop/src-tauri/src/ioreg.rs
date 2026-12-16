//! IORegistry and power-source dictionaries as plain Rust values (S4, S7).
//!
//! The readers that look at registry properties (`bateria.rs`, `bluetooth.rs`)
//! get them through here as a `Mapa` of `Valor`s, so their parsing is pure and
//! tested on synthetic maps on any machine. The macOS half converts Core
//! Foundation values and lists the services of a class; every call is checked,
//! and a failure gives "no reading", never a panic.

use std::collections::BTreeMap;

/// A property value. Only what the readers need: anything else (data blobs,
/// dates) is `Otro`.
#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Entero(i64),
    Real(f64),
    Texto(String),
    Booleano(bool),
    Dicc(Mapa),
    Lista(Vec<Valor>),
    Otro,
}

pub type Mapa = BTreeMap<String, Valor>;

impl Valor {
    pub fn entero(&self) -> Option<i64> {
        match self {
            Valor::Entero(n) => Some(*n),
            Valor::Real(r) if r.is_finite() && r.fract() == 0.0 => Some(*r as i64),
            _ => None,
        }
    }
    pub fn real(&self) -> Option<f64> {
        match self {
            Valor::Entero(n) => Some(*n as f64),
            Valor::Real(r) if r.is_finite() => Some(*r),
            _ => None,
        }
    }
    pub fn texto(&self) -> Option<&str> {
        match self {
            Valor::Texto(s) => Some(s),
            _ => None,
        }
    }
    pub fn booleano(&self) -> Option<bool> {
        match self {
            Valor::Booleano(b) => Some(*b),
            // IOKit writes some flags as 0/1 numbers.
            Valor::Entero(0) => Some(false),
            Valor::Entero(1) => Some(true),
            _ => None,
        }
    }
    pub fn dicc(&self) -> Option<&Mapa> {
        match self {
            Valor::Dicc(m) => Some(m),
            _ => None,
        }
    }
}

pub fn entero(m: &Mapa, clave: &str) -> Option<i64> {
    m.get(clave)?.entero()
}

pub fn real(m: &Mapa, clave: &str) -> Option<f64> {
    m.get(clave)?.real()
}

pub fn texto<'a>(m: &'a Mapa, clave: &str) -> Option<&'a str> {
    m.get(clave)?.texto()
}

pub fn booleano(m: &Mapa, clave: &str) -> Option<bool> {
    m.get(clave)?.booleano()
}

pub fn dicc<'a>(m: &'a Mapa, clave: &str) -> Option<&'a Mapa> {
    m.get(clave)?.dicc()
}

#[cfg(target_os = "macos")]
pub use macos::{de_cf, servicio, servicios};

#[cfg(target_os = "macos")]
mod macos {
    use super::{Mapa, Valor};
    use std::ffi::CStr;

    use objc2_core_foundation::{
        CFArray, CFBoolean, CFDictionary, CFMutableDictionary, CFNumber, CFRetained, CFString,
        CFType,
    };
    use objc2_io_kit::{
        io_iterator_t, io_object_t, IOIteratorNext, IOObjectRelease,
        IORegistryEntryCreateCFProperties, IOServiceGetMatchingServices, IOServiceMatching,
    };

    /// `MACH_PORT_NULL`: the default main port (`kIOMainPortDefault` only
    /// exists from macOS 12).
    const PUERTO_POR_DEFECTO: libc::mach_port_t = 0;

    /// Nested dictionaries deeper than this are left out: the readers look two
    /// levels down at most, and a registry entry can hold large trees.
    const PROFUNDIDAD: usize = 4;

    /// Services of one class looked at, at most: a class with more than this
    /// is not one of the handful of batteries or HID devices a Mac has.
    const TOPE_SERVICIOS: usize = 64;

    /// An IOKit object we hold a reference to, released when dropped.
    struct Objeto(io_object_t);

    impl Drop for Objeto {
        fn drop(&mut self) {
            if self.0 != 0 {
                IOObjectRelease(self.0);
            }
        }
    }

    /// A Core Foundation value as a `Valor`.
    pub fn de_cf(v: &CFType) -> Valor {
        valor(v, PROFUNDIDAD)
    }

    fn valor(v: &CFType, profundidad: usize) -> Valor {
        if let Some(b) = v.downcast_ref::<CFBoolean>() {
            return Valor::Booleano(b.as_bool());
        }
        if let Some(n) = v.downcast_ref::<CFNumber>() {
            if n.is_float_type() {
                return n.as_f64().map_or(Valor::Otro, Valor::Real);
            }
            return n.as_i64().map_or(Valor::Otro, Valor::Entero);
        }
        if let Some(s) = v.downcast_ref::<CFString>() {
            return Valor::Texto(s.to_string());
        }
        if profundidad == 0 {
            return Valor::Otro;
        }
        if let Some(d) = v.downcast_ref::<CFDictionary>() {
            return Valor::Dicc(mapa(d, profundidad - 1));
        }
        if let Some(a) = v.downcast_ref::<CFArray>() {
            let a: &CFArray<CFType> = unsafe { a.cast_unchecked() };
            return Valor::Lista(a.iter().map(|x| valor(&x, profundidad - 1)).collect());
        }
        Valor::Otro
    }

    fn mapa(d: &CFDictionary, profundidad: usize) -> Mapa {
        let d: &CFDictionary<CFType, CFType> = unsafe { d.cast_unchecked() };
        let (claves, valores) = d.to_vecs();
        claves
            .iter()
            .zip(valores.iter())
            .filter_map(|(k, v)| {
                let k = k.downcast_ref::<CFString>()?.to_string();
                Some((k, valor(v, profundidad)))
            })
            .collect()
    }

    /// Every property of a registry entry.
    fn propiedades(o: &Objeto) -> Option<Mapa> {
        let mut d: *mut CFMutableDictionary = std::ptr::null_mut();
        let r = unsafe { IORegistryEntryCreateCFProperties(o.0, &mut d, None, 0) };
        if r != libc::KERN_SUCCESS {
            return None;
        }
        let d = std::ptr::NonNull::new(d)?;
        // Create rule: the dictionary is ours to release.
        let d: CFRetained<CFMutableDictionary> = unsafe { CFRetained::from_raw(d) };
        Some(mapa(&d, PROFUNDIDAD))
    }

    /// The properties of every service of class `clase` (or a subclass).
    /// `None`: IOKit did not answer. An empty list: no such service.
    pub fn servicios(clase: &CStr) -> Option<Vec<Mapa>> {
        let dicc = unsafe { IOServiceMatching(clase.as_ptr()) }?;
        // The matching dictionary is consumed by the call.
        let dicc: CFRetained<CFDictionary> = unsafe { CFRetained::cast_unchecked(dicc) };
        let mut it: io_iterator_t = 0;
        let r = unsafe { IOServiceGetMatchingServices(PUERTO_POR_DEFECTO, Some(dicc), &mut it) };
        if r != libc::KERN_SUCCESS {
            return None;
        }
        if it == 0 {
            return Some(Vec::new());
        }
        let it = Objeto(it);
        let mut out = Vec::new();
        for _ in 0..TOPE_SERVICIOS {
            let s = IOIteratorNext(it.0);
            if s == 0 {
                break;
            }
            if let Some(m) = propiedades(&Objeto(s)) {
                out.push(m);
            }
        }
        Some(out)
    }

    /// The properties of the first service of class `clase`. `None`: there is
    /// none, or IOKit did not answer.
    pub fn servicio(clase: &CStr) -> Option<Mapa> {
        servicios(clase)?.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_accesores_solo_dan_el_tipo_que_hay() {
        let mut m = Mapa::new();
        m.insert("n".into(), Valor::Entero(42));
        m.insert("r".into(), Valor::Real(3.0));
        m.insert("s".into(), Valor::Texto("hola".into()));
        m.insert("b".into(), Valor::Booleano(true));
        m.insert("uno".into(), Valor::Entero(1));
        let mut dentro = Mapa::new();
        dentro.insert("w".into(), Valor::Entero(96));
        m.insert("d".into(), Valor::Dicc(dentro));
        assert_eq!(entero(&m, "n"), Some(42));
        assert_eq!(entero(&m, "r"), Some(3), "un real entero vale como entero");
        assert_eq!(real(&m, "n"), Some(42.0));
        assert_eq!(texto(&m, "s"), Some("hola"));
        assert_eq!(texto(&m, "n"), None);
        assert_eq!(booleano(&m, "b"), Some(true));
        assert_eq!(booleano(&m, "uno"), Some(true), "IOKit escribe 0/1");
        assert_eq!(booleano(&m, "n"), None);
        assert_eq!(dicc(&m, "d").and_then(|d| entero(d, "w")), Some(96));
        assert_eq!(entero(&m, "falta"), None);
        assert_eq!(Valor::Real(f64::NAN).real(), None);
        assert_eq!(Valor::Real(2.5).entero(), None);
    }
}
