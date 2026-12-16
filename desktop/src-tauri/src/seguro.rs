//! E4.6: which of "Liberar lo seguro"'s rules the user wants to run.
//!
//! The confirmation dialog shows one check box per rule the engine offers as
//! safe, all of them checked except those the user unchecked last time, which
//! `Ajustes::seguro_excluidas` remembers. Pure: no AppKit, no engine. The
//! dialog itself is `dialogo::elegir_casillas`; what it may run is still only
//! what the engine listed, filtered again by `liberar::elegir_seguras`.

use crate::categorias::tamano;
use crate::textos::{t, tf};

/// One check box of the dialog: one rule of the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Casilla {
    pub id: String,
    /// The rule's title and its estimated size.
    pub texto: String,
    pub bytes: u64,
    /// How it starts.
    pub marcada: bool,
}

/// The check boxes for the rules offered, given as `(id, title, bytes)` in the
/// engine's order. A rule that shows up more than once is one box with its
/// sizes added up. Every box starts checked, except the ids in `excluidas`; an
/// excluded id the engine does not offer now changes nothing.
pub fn casillas<'a, I>(ofrecidas: I, excluidas: &[String]) -> Vec<Casilla>
where
    I: IntoIterator<Item = (&'a str, &'a str, u64)>,
{
    let mut out: Vec<(String, String, u64)> = Vec::new();
    for (id, titulo, bytes) in ofrecidas {
        match out.iter_mut().find(|(i, _, _)| i == id) {
            Some((_, _, b)) => *b += bytes,
            None => out.push((id.to_string(), titulo.to_string(), bytes)),
        }
    }
    out.into_iter()
        .map(|(id, titulo, bytes)| Casilla {
            marcada: !excluidas.contains(&id),
            texto: format!("{titulo} — {}", tamano(bytes)),
            id,
            bytes,
        })
        .collect()
}

/// The line under the boxes, and whether the button that frees can be pressed:
/// never with nothing checked.
pub fn resumen(estados: &[(bool, u64)]) -> (String, bool) {
    let marcadas: Vec<u64> = estados.iter().filter(|e| e.0).map(|e| e.1).collect();
    if marcadas.is_empty() {
        (t("Nada marcado: no se liberará nada.").to_string(), false)
    } else {
        (
            tf("Marcado: unos {}", &[&tamano(marcadas.iter().sum::<u64>())]),
            true,
        )
    }
}

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eleccion {
    /// The ids to run, in the dialog's order.
    pub ejecutar: Vec<String>,
    /// What to remember as unchecked for next time, sorted.
    pub excluidas: Vec<String>,
}

/// Reads the dialog's answer: `estados[i]` is box `i` checked. A box with no
/// state counts as unchecked: nothing runs that was not clearly chosen. What
/// was excluded before and is not offered now stays excluded, so a rule that
/// had nothing to clean this time comes back unchecked when it does.
pub fn eleccion(casillas: &[Casilla], estados: &[bool], previas: &[String]) -> Eleccion {
    let marcada = |i: usize| estados.get(i).copied().unwrap_or(false);
    let ejecutar = casillas
        .iter()
        .enumerate()
        .filter(|(i, _)| marcada(*i))
        .map(|(_, c)| c.id.clone())
        .collect();
    let mut excluidas: Vec<String> = previas
        .iter()
        .filter(|p| !casillas.iter().any(|c| c.id == **p))
        .cloned()
        .chain(
            casillas
                .iter()
                .enumerate()
                .filter(|(i, _)| !marcada(*i))
                .map(|(_, c)| c.id.clone()),
        )
        .collect();
    excluidas.sort();
    excluidas.dedup();
    Eleccion {
        ejecutar,
        excluidas,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    fn excl(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn todas_empiezan_marcadas_menos_las_excluidas() {
        let c = casillas(
            [("logs", "Logs", GB), ("npm", "Cache de npm", 2 * GB)],
            &excl(&["npm"]),
        );
        assert_eq!(c.len(), 2);
        assert!(c[0].marcada);
        assert!(!c[1].marcada);
        assert_eq!(c[0].texto, "Logs — 1,0 GB");
        assert_eq!(c[1].bytes, 2 * GB);
    }

    #[test]
    fn una_excluida_que_ya_no_existe_se_ignora() {
        let c = casillas([("logs", "Logs", GB)], &excl(&["ya_no_existe"]));
        assert_eq!(c.len(), 1);
        assert!(c[0].marcada);
    }

    #[test]
    fn una_regla_repetida_es_una_sola_casilla() {
        let c = casillas([("logs", "Logs", GB), ("logs", "Logs", GB)], &[]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].bytes, 2 * GB);
    }

    #[test]
    fn sin_nada_marcado_no_se_puede_liberar() {
        let (texto, activo) = resumen(&[(false, GB), (false, GB)]);
        assert!(!activo);
        assert_eq!(texto, "Nada marcado: no se liberará nada.");
        assert!(!resumen(&[]).1);
        assert_eq!(
            resumen(&[(true, GB), (false, 4 * GB), (true, GB / 2)]),
            ("Marcado: unos 1,5 GB".to_string(), true)
        );
    }

    #[test]
    fn solo_se_ejecuta_lo_marcado() {
        let c = casillas([("logs", "L", GB), ("npm", "N", GB), ("uv", "U", GB)], &[]);
        let e = eleccion(&c, &[true, false, true], &[]);
        assert_eq!(e.ejecutar, excl(&["logs", "uv"]));
        assert_eq!(e.excluidas, excl(&["npm"]));
    }

    #[test]
    fn una_casilla_sin_estado_no_se_ejecuta() {
        let c = casillas([("logs", "L", GB), ("npm", "N", GB)], &[]);
        let e = eleccion(&c, &[true], &[]);
        assert_eq!(e.ejecutar, excl(&["logs"]));
        assert_eq!(e.excluidas, excl(&["npm"]));
        assert!(eleccion(&c, &[], &[]).ejecutar.is_empty());
    }

    #[test]
    fn volver_a_marcar_quita_la_exclusion_y_lo_no_ofrecido_se_recuerda() {
        let previas = excl(&["npm", "xcode_deriveddata"]);
        let c = casillas([("logs", "L", GB), ("npm", "N", GB)], &previas);
        assert!(!c[1].marcada, "npm empieza sin marcar");
        let e = eleccion(&c, &[true, true], &previas);
        assert_eq!(e.ejecutar, excl(&["logs", "npm"]));
        assert_eq!(
            e.excluidas,
            excl(&["xcode_deriveddata"]),
            "npm se volvió a marcar; la otra no se ofreció y sigue excluida"
        );
    }
}
