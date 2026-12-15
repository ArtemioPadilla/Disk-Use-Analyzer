//! "At this pace the disk fills in N days".
//!
//! Pure: it reads the free-space history (600 s buckets) and the measured
//! cleanups, and says nothing unless the trend is clear.
//!
//! 1. Only the last 72 h count.
//! 2. The series is cut at the last sharp rise: a recorded cleanup, or a
//!    jump of more than max(1 GB, 2 % of the disk). What came before is a
//!    different disk.
//! 3. At least 12 h after the cut, or no answer.
//! 4. The slope is Theil–Sen (the median of pairwise slopes), so one big
//!    download or a sleep does not tilt it.
//! 5. Losing less than 0.5 GB a day is not a trend.
//! 6. Only answers when the result is 60 days or less.

use crate::textos::{t, tf};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const VENTANA: i64 = 72 * 3600;
const MINIMO_TRAS_CORTE: i64 = 12 * 3600;
const PERDIDA_MINIMA_DIA: f64 = 0.5 * GB;
pub const DIAS_MAXIMOS: f64 = 60.0;
/// Pairwise slopes grow as n²; past this many points the series is thinned.
const PUNTOS_MAXIMOS: usize = 200;

/// The answer: days left, and the loss rate in bytes per day, for the
/// projection line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tendencia {
    pub dias: f64,
    pub perdida_dia: f64,
    /// The last point the projection starts from: (unix seconds, bytes free).
    pub desde: (i64, f64),
}

impl Tendencia {
    /// Free space projected `segundos` after the last point, never below 0.
    pub fn proyectar(&self, segundos: i64) -> f64 {
        (self.desde.1 - self.perdida_dia * segundos as f64 / 86_400.0).max(0.0)
    }
}

/// `serie`: (unix seconds, bytes free), any order. `limpiezas`: (unix
/// seconds, bytes freed). `total`: the disk's size in bytes.
pub fn tendencia(
    serie: &[(i64, f64)],
    limpiezas: &[(i64, u64)],
    ahora: i64,
    total: u64,
) -> Option<Tendencia> {
    let mut s: Vec<(i64, f64)> = serie
        .iter()
        .copied()
        .filter(|(t, v)| *t >= ahora - VENTANA && *t <= ahora && v.is_finite())
        .collect();
    s.sort_by_key(|p| p.0);
    if s.len() < 2 {
        return None;
    }
    let salto = GB.max(total as f64 * 0.02);
    let mut corte = 0;
    for i in 1..s.len() {
        let subida = s[i].1 - s[i - 1].1;
        let limpieza = limpiezas
            .iter()
            .any(|(t, _)| *t > s[i - 1].0 && *t <= s[i].0);
        if subida > salto || limpieza {
            corte = i;
        }
    }
    let s = &s[corte..];
    let (primero, ultimo) = (*s.first()?, *s.last()?);
    if ultimo.0 - primero.0 < MINIMO_TRAS_CORTE {
        return None;
    }
    let pendiente = theil_sen(&adelgazar(s, PUNTOS_MAXIMOS))?;
    let perdida_dia = -pendiente * 86_400.0;
    if perdida_dia < PERDIDA_MINIMA_DIA {
        return None;
    }
    let dias = ultimo.1.max(0.0) / perdida_dia;
    (dias <= DIAS_MAXIMOS).then_some(Tendencia {
        dias,
        perdida_dia,
        desde: ultimo,
    })
}

/// Days left, as the panel and the menu show it.
pub fn dias_hasta_lleno(
    serie: &[(i64, f64)],
    limpiezas: &[(i64, u64)],
    ahora: i64,
    total: u64,
) -> Option<f64> {
    tendencia(serie, limpiezas, ahora, total).map(|t| t.dias)
}

/// The menu shows it only when it is close.
pub const DIAS_PARA_EL_MENU: f64 = 7.0;

pub fn texto(dias: f64) -> String {
    if dias < 1.0 {
        t("se llena en menos de un día").to_string()
    } else {
        let n = dias.round() as u64;
        if n == 1 {
            tf("se llena en ~{} día", &[&n])
        } else {
            tf("se llena en ~{} días", &[&n])
        }
    }
}

fn adelgazar(s: &[(i64, f64)], n: usize) -> Vec<(i64, f64)> {
    if s.len() <= n {
        return s.to_vec();
    }
    let paso = s.len().div_ceil(n);
    s.iter().step_by(paso).copied().collect()
}

/// The median of the slopes between every pair of points (bytes per second).
fn theil_sen(s: &[(i64, f64)]) -> Option<f64> {
    let mut pendientes = Vec::with_capacity(s.len() * s.len() / 2);
    for i in 0..s.len() {
        for j in i + 1..s.len() {
            let dt = (s[j].0 - s[i].0) as f64;
            if dt > 0.0 {
                pendientes.push((s[j].1 - s[i].1) / dt);
            }
        }
    }
    if pendientes.is_empty() {
        return None;
    }
    pendientes.sort_by(|a, b| a.total_cmp(b));
    let m = pendientes.len() / 2;
    Some(if pendientes.len() % 2 == 0 {
        (pendientes[m - 1] + pendientes[m]) / 2.0
    } else {
        pendientes[m]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AHORA: i64 = 1_800_000_000;
    const TOTAL: u64 = 500 * 1024 * 1024 * 1024;

    /// A point every 10 minutes for `horas`, ending now, from `f(h)` in GB
    /// where h is hours before now.
    fn serie(horas: i64, f: impl Fn(f64) -> f64) -> Vec<(i64, f64)> {
        (0..=horas * 6)
            .map(|i| {
                let t = AHORA - horas * 3600 + i * 600;
                let h = (AHORA - t) as f64 / 3600.0;
                (t, f(h) * GB)
            })
            .collect()
    }

    /// Deterministic noise in [-1, 1].
    fn ruido(h: f64) -> f64 {
        ((h * 12.9898).sin() * 43_758.545).fract() * 2.0 - 1.0
    }

    #[test]
    fn un_disco_llano_no_dice_nada() {
        assert_eq!(
            dias_hasta_lleno(&serie(72, |_| 80.0), &[], AHORA, TOTAL),
            None
        );
    }

    #[test]
    fn el_ruido_sin_tendencia_no_dice_nada() {
        let s = serie(72, |h| 80.0 + ruido(h) * 0.8);
        assert_eq!(dias_hasta_lleno(&s, &[], AHORA, TOTAL), None);
    }

    #[test]
    fn una_caida_lineal_da_una_cifra_razonable() {
        // 3 GB a day lost, 30 GB left now: about 10 days.
        let s = serie(72, |h| 30.0 + 3.0 * h / 24.0 + ruido(h) * 0.3);
        let d = dias_hasta_lleno(&s, &[], AHORA, TOTAL).unwrap();
        assert!((9.0..=11.0).contains(&d), "{d}");
    }

    #[test]
    fn una_limpieza_en_medio_corta_la_serie() {
        // Fast loss before a cleanup 24 h ago, slow loss after.
        let s = serie(72, |h| {
            if h > 24.0 {
                10.0 + 10.0 * (h - 24.0) / 24.0
            } else {
                40.0 + 2.0 * h / 24.0
            }
        });
        let limpieza = [(AHORA - 24 * 3600 + 1, 30 * 1024 * 1024 * 1024)];
        let d = dias_hasta_lleno(&s, &limpieza, AHORA, TOTAL).unwrap();
        assert!(
            (18.0..=22.0).contains(&d),
            "only the part after the cleanup counts: {d}"
        );
    }

    #[test]
    fn un_salto_sin_limpieza_registrada_tambien_corta() {
        let s = serie(72, |h| {
            if h > 24.0 {
                10.0 + 10.0 * (h - 24.0) / 24.0
            } else {
                40.0 + 2.0 * h / 24.0
            }
        });
        let d = dias_hasta_lleno(&s, &[], AHORA, TOTAL).unwrap();
        assert!((18.0..=22.0).contains(&d), "{d}");
    }

    #[test]
    fn menos_de_doce_horas_tras_el_corte_no_dice_nada() {
        let s = serie(72, |h| if h > 6.0 { 5.0 } else { 40.0 + 5.0 * h / 24.0 });
        assert_eq!(dias_hasta_lleno(&s, &[], AHORA, TOTAL), None);
    }

    #[test]
    fn mas_de_sesenta_dias_no_dice_nada() {
        // 1 GB a day, 200 GB left: 200 days.
        let s = serie(72, |h| 200.0 + h / 24.0);
        assert_eq!(dias_hasta_lleno(&s, &[], AHORA, TOTAL), None);
    }

    #[test]
    fn perder_poco_no_es_tendencia() {
        // 0.3 GB a day, 5 GB left: 16 days, but too slow to call a trend.
        let s = serie(72, |h| 5.0 + 0.3 * h / 24.0);
        assert_eq!(dias_hasta_lleno(&s, &[], AHORA, TOTAL), None);
    }

    #[test]
    fn un_hueco_no_inclina_la_pendiente() {
        // Asleep for 10 hours in the middle: no points there.
        let s: Vec<_> = serie(72, |h| 30.0 + 3.0 * h / 24.0)
            .into_iter()
            .filter(|(t, _)| !(AHORA - 40 * 3600..AHORA - 30 * 3600).contains(t))
            .collect();
        let d = dias_hasta_lleno(&s, &[], AHORA, TOTAL).unwrap();
        assert!((9.5..=10.5).contains(&d), "{d}");
    }

    #[test]
    fn lo_anterior_a_72_horas_no_cuenta() {
        let mut s = serie(200, |h| {
            if h > 72.0 {
                1000.0
            } else {
                30.0 + 3.0 * h / 24.0
            }
        });
        s.retain(|(t, _)| *t != AHORA - 72 * 3600);
        let d = dias_hasta_lleno(&s, &[], AHORA, TOTAL).unwrap();
        assert!((9.5..=10.5).contains(&d), "{d}");
    }

    #[test]
    fn la_proyeccion_baja_y_no_pasa_de_cero() {
        let s = serie(72, |h| 3.0 + 3.0 * h / 24.0);
        let t = tendencia(&s, &[], AHORA, TOTAL).unwrap();
        assert!(t.proyectar(3600) < t.desde.1);
        assert_eq!(t.proyectar(30 * 86_400), 0.0);
    }

    #[test]
    fn el_texto() {
        assert_eq!(texto(0.4), "se llena en menos de un día");
        assert_eq!(texto(1.2), "se llena en ~1 día");
        assert_eq!(texto(6.6), "se llena en ~7 días");
    }
}
