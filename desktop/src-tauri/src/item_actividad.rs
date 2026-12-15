//! B3: a second menu-bar item with the disk's read and write rates, two small
//! lines like the network item of other monitors. Off by default; a click
//! opens the panel on the Actividad tab, anchored to this item.

use crate::actividad::formato_tasa;
use crate::estado_panel::Tasa;

/// The tray id of the second item.
pub const ID: &str = "actividad";

/// The two lines: reads, then writes. "—" while there is no reading.
pub fn lineas(t: Option<Tasa>) -> (String, String) {
    match t {
        Some(t) => (
            format!("↓ {}", formato_tasa(t.lectura)),
            format!("↑ {}", formato_tasa(t.escritura)),
        ),
        None => ("↓ —".into(), "↑ —".into()),
    }
}

/// All physical disks together.
pub fn total(discos: &[crate::actividad::DiscoActividad]) -> Option<Tasa> {
    discos.iter().filter_map(|d| d.actual).fold(None, |acc, t| {
        let a = acc.unwrap_or(Tasa {
            lectura: 0.0,
            escritura: 0.0,
        });
        Some(Tasa {
            lectura: a.lectura + t.lectura,
            escritura: a.escritura + t.escritura,
        })
    })
}

/// Whether the item should exist and what it last showed: switching it
/// on and off needs no restart, and the text is set only when it changes.
#[derive(Debug, Default, PartialEq)]
pub struct Estado {
    pub encendido: bool,
    pub ultimo: Option<String>,
}

/// What to do with the item after a change of setting.
#[derive(Debug, PartialEq, Eq)]
pub enum Paso {
    Crear,
    Quitar,
    Nada,
}

impl Estado {
    pub fn poner(&mut self, si: bool, existe: bool) -> Paso {
        self.encendido = si;
        match (si, existe) {
            (true, false) => {
                self.ultimo = None;
                Paso::Crear
            }
            (false, true) => Paso::Quitar,
            _ => Paso::Nada,
        }
    }

    /// The title to set, only when it changed and the item is on.
    pub fn titulo(&mut self, t: Option<Tasa>) -> Option<String> {
        if !self.encendido {
            return None;
        }
        let (a, b) = lineas(t);
        let nuevo = format!("{a}\n{b}");
        if self.ultimo.as_deref() == Some(nuevo.as_str()) {
            return None;
        }
        self.ultimo = Some(nuevo.clone());
        Some(nuevo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dos_lineas_con_flechas() {
        let t = Tasa {
            lectura: 870_400.0,
            escritura: 13_002_342.0,
        };
        assert_eq!(
            lineas(Some(t)),
            ("↓ 850 KB/s".to_string(), "↑ 12,4 MB/s".to_string())
        );
        assert_eq!(lineas(None), ("↓ —".to_string(), "↑ —".to_string()));
    }

    #[test]
    fn el_ajuste_enciende_y_apaga_sin_reiniciar() {
        let mut e = Estado::default();
        assert_eq!(e.poner(true, false), Paso::Crear);
        assert!(e.titulo(None).is_some());
        assert_eq!(e.poner(true, true), Paso::Nada, "already there");
        assert_eq!(e.poner(false, true), Paso::Quitar);
        assert_eq!(e.titulo(None), None, "off: nothing to set");
        assert_eq!(e.poner(false, false), Paso::Nada);
        assert_eq!(e.poner(true, false), Paso::Crear, "and back on");
        assert!(e.titulo(None).is_some(), "a new item gets its text again");
    }

    #[test]
    fn solo_cambia_el_texto_cuando_cambia() {
        let mut e = Estado::default();
        e.poner(true, false);
        let t = Tasa {
            lectura: 2048.0,
            escritura: 0.0,
        };
        assert!(e.titulo(Some(t)).is_some());
        assert_eq!(e.titulo(Some(t)), None);
        assert!(e.titulo(None).is_some());
    }
}
