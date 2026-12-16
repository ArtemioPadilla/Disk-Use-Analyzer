//! D9: when free space falls fast, who was writing.
//!
//! The fall itself is a growth rule of `reglas.rs` (`Metrica::Crecimiento`).
//! This module keeps, while such a rule is on, how much each app wrote in
//! the last minutes, from the per-app samples of D4, and names the top ones
//! when the rule fires. Bytes written are not space taken (a file can be
//! rewritten, or deleted again), so the text says "lo que más escribió", never
//! "lo que ocupó".

use crate::categorias::tamano;
use crate::procesos::UsoApps;
use crate::textos::tf;
use std::collections::VecDeque;

/// How many apps the alert names.
pub const CULPABLES: usize = 3;

/// Writes per app, one entry per sample, for the longest window a rule uses.
#[derive(Debug, Default)]
pub struct Escrituras {
    /// `(seconds, [(app, bytes written in that sample)])`, oldest first.
    muestras: VecDeque<(u64, Vec<(String, u64)>)>,
}

impl Escrituras {
    /// Keeps one sample taken at `t` (seconds on any steady clock), and drops
    /// what is older than `ventana_s` before it.
    pub fn anotar(&mut self, t: u64, uso: &UsoApps, ventana_s: u64) {
        let segundos = if uso.segundos.is_finite() {
            uso.segundos.max(0.0)
        } else {
            0.0
        };
        let apps = uso
            .apps
            .iter()
            .map(|(app, tasa)| {
                (
                    app.nombre.clone(),
                    (tasa.escritura.max(0.0) * segundos) as u64,
                )
            })
            .filter(|(_, b)| *b > 0)
            .collect();
        self.muestras.push_back((t, apps));
        while self
            .muestras
            .front()
            .is_some_and(|(t0, _)| t.saturating_sub(*t0) > ventana_s)
        {
            self.muestras.pop_front();
        }
    }

    /// The apps that wrote the most from `desde` on, most first, at most `n`.
    pub fn culpables(&self, desde: u64, n: usize) -> Vec<(String, u64)> {
        let mut total: Vec<(String, u64)> = Vec::new();
        for (_, apps) in self.muestras.iter().filter(|(t, _)| *t >= desde) {
            for (app, b) in apps {
                match total.iter_mut().find(|(a, _)| a == app) {
                    Some(e) => e.1 += b,
                    None => total.push((app.clone(), *b)),
                }
            }
        }
        total.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        total.truncate(n);
        total
    }

    pub fn vaciar(&mut self) {
        self.muestras.clear();
    }
}

/// The body of the growth alert when someone was measured writing.
pub fn texto(culpables: &[(String, u64)]) -> Option<String> {
    if culpables.is_empty() {
        return None;
    }
    let lista: Vec<String> = culpables
        .iter()
        .map(|(app, b)| format!("{app} ({})", tamano(*b)))
        .collect();
    Some(tf("Lo que más escribió: {}.", &[&lista.join(", ")]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estado_panel::Tasa;
    use crate::procesos::AppDe;

    const MB: f64 = (1u64 << 20) as f64;

    fn uso(apps: &[(&str, f64)], segundos: f64) -> UsoApps {
        UsoApps {
            apps: apps
                .iter()
                .map(|(n, mb_s)| {
                    (
                        AppDe {
                            nombre: n.to_string(),
                            bundle: None,
                        },
                        Tasa {
                            lectura: 0.0,
                            escritura: mb_s * MB,
                        },
                    )
                })
                .collect(),
            incompletas: false,
            segundos,
        }
    }

    #[test]
    fn suma_lo_escrito_en_la_ventana_y_ordena() {
        let mut e = Escrituras::default();
        e.anotar(0, &uso(&[("A", 10.0), ("B", 1.0)], 60.0), 600);
        e.anotar(60, &uso(&[("B", 20.0)], 60.0), 600);
        e.anotar(120, &uso(&[("C", 1.0)], 60.0), 600);
        let c = e.culpables(0, CULPABLES);
        assert_eq!(c[0], ("B".to_string(), (21.0 * 60.0 * MB) as u64));
        assert_eq!(c[1].0, "A");
        assert_eq!(c[2].0, "C");
        assert_eq!(e.culpables(60, 1)[0].0, "B", "only from t=60");
    }

    #[test]
    fn olvida_lo_que_sale_de_la_ventana() {
        let mut e = Escrituras::default();
        e.anotar(0, &uso(&[("Vieja", 100.0)], 60.0), 600);
        e.anotar(700, &uso(&[("Nueva", 1.0)], 60.0), 600);
        let c = e.culpables(0, CULPABLES);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0, "Nueva");
    }

    #[test]
    fn sin_escrituras_no_nombra_a_nadie() {
        let mut e = Escrituras::default();
        e.anotar(0, &uso(&[("A", 0.0)], 60.0), 600);
        e.anotar(60, &uso(&[("B", 5.0)], f64::NAN), 600);
        assert!(e.culpables(0, CULPABLES).is_empty());
        assert_eq!(texto(&[]), None);
    }

    #[test]
    fn el_texto_dice_escribio_no_ocupo() {
        let t = texto(&[("Docker".into(), 3 << 30), ("Xcode".into(), 512 << 20)]).unwrap();
        assert_eq!(t, "Lo que más escribió: Docker (3,0 GB), Xcode (512 MB).");
    }
}
