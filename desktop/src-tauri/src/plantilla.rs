//! The text beside the ring, from a template: `$libre`, `$usado%`, `$lectura`…
//!
//! An unknown variable is left as written, so a typo shows instead of
//! vanishing. `\n` (typed as backslash-n in the dialog, or a real newline)
//! splits the label into two small lines. An empty template leaves only the
//! ring.

use crate::categorias::tamano;
use crate::textos::{t, tf};

/// The figures a template can show. None: not measured (yet), shown as "—".
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Valores {
    pub libre: Option<u64>,
    pub usado: Option<u64>,
    pub total: Option<u64>,
    pub purgable: Option<u64>,
    /// Bytes per second.
    pub lectura: Option<f64>,
    pub escritura: Option<f64>,
    pub swap: Option<u64>,
    pub memoria_pct: Option<f64>,
    pub cpu_pct: Option<f64>,
    /// The battery's charge (S4). None too on a Mac without one.
    pub bateria_pct: Option<f64>,
    /// Network, bytes per second, all interfaces (S3).
    pub bajada: Option<f64>,
    pub subida: Option<f64>,
    /// S5: the CPU's temperature, °C.
    pub temp_c: Option<f64>,
    /// S6: the busiest GPU's use, 0–100.
    pub gpu_pct: Option<f64>,
}

/// The variables, longest first where one is the start of another, so
/// `$usado%` wins over `$usado`. The names are the same in every language;
/// what they show is translated by `ayuda`.
pub const VARIABLES: [(&str, &str); 15] = [
    ("$libre%", "porcentaje libre"),
    ("$libre", "espacio libre"),
    ("$usado%", "porcentaje usado"),
    ("$usado", "espacio usado"),
    ("$purgable", "espacio purgable"),
    ("$lectura", "lectura por segundo"),
    ("$escritura", "escritura por segundo"),
    ("$swap", "swap en uso"),
    ("$memoria%", "memoria usada"),
    ("$cpu%", "carga de CPU"),
    ("$bateria%", "carga de la batería"),
    ("$bajada", "bajada de red por segundo"),
    ("$subida", "subida de red por segundo"),
    ("$temp", "temperatura de la CPU"),
    ("$gpu%", "uso de la GPU"),
];

/// The three labels the menu has always offered, now as templates.
pub const GB_LIBRES: &str = "$libre";
pub const PORCENTAJE: &str = "$usado%";
pub const AMBOS: &str = "$libre · $usado%";

const NADA: &str = "—";

fn gb(bytes: u64) -> String {
    format!("{:.0} GB", bytes as f64 / (1u64 << 30) as f64)
}

fn pct(v: f64) -> String {
    format!("{v:.0} %")
}

fn grados(c: f64) -> String {
    format!("{c:.0} °C")
}

/// Bytes per second, as the panel and the menu show them.
pub fn tasa(bytes_por_s: f64) -> String {
    crate::actividad::formato_tasa(bytes_por_s)
}

fn valor(var: &str, v: &Valores) -> Option<String> {
    let porcentaje = |parte: Option<u64>| match (parte, v.total) {
        (Some(p), Some(t)) if t > 0 => Some(pct(p as f64 / t as f64 * 100.0)),
        _ => None,
    };
    match var {
        "$libre%" => porcentaje(v.libre),
        "$libre" => v.libre.map(gb),
        "$usado%" => porcentaje(v.usado),
        "$usado" => v.usado.map(gb),
        "$purgable" => v.purgable.map(gb),
        "$lectura" => v.lectura.map(tasa),
        "$escritura" => v.escritura.map(tasa),
        "$swap" => v.swap.map(tamano),
        "$memoria%" => v.memoria_pct.map(pct),
        "$cpu%" => v.cpu_pct.map(pct),
        "$bateria%" => v.bateria_pct.map(pct),
        "$bajada" => v.bajada.map(tasa),
        "$subida" => v.subida.map(tasa),
        "$temp" => v.temp_c.map(grados),
        "$gpu%" => v.gpu_pct.map(pct),
        _ => None,
    }
}

/// The label's lines: one, two, or none (an empty template).
pub fn render(plantilla: &str, v: &Valores) -> Vec<String> {
    let plantilla = plantilla.replace("\\n", "\n");
    let mut lineas = Vec::new();
    for linea in plantilla.split('\n').take(2) {
        let mut out = String::new();
        let mut resto = linea;
        while let Some(i) = resto.find('$') {
            out.push_str(&resto[..i]);
            let cola = &resto[i..];
            match VARIABLES.iter().find(|(var, _)| cola.starts_with(var)) {
                Some((var, _)) => {
                    out.push_str(&valor(var, v).unwrap_or_else(|| NADA.to_string()));
                    resto = &cola[var.len()..];
                }
                None => {
                    out.push('$');
                    resto = &cola[1..];
                }
            }
        }
        out.push_str(resto);
        lineas.push(out);
    }
    if lineas.iter().all(|l| l.trim().is_empty()) {
        return Vec::new();
    }
    lineas
}

/// The template shows disk rates, so they must be read often (B2).
pub fn usa_actividad(plantilla: &str) -> bool {
    plantilla.contains("$lectura") || plantilla.contains("$escritura")
}

/// The template shows the battery: its reader runs with the panel closed (S4).
pub fn usa_bateria(plantilla: &str) -> bool {
    plantilla.contains("$bateria%")
}

/// The template shows network rates: the network reader keeps running with
/// the panel closed (S3).
pub fn usa_red(plantilla: &str) -> bool {
    plantilla.contains("$bajada") || plantilla.contains("$subida")
}

/// The template shows the CPU's temperature, so sensors must be read with
/// the panel closed (S5).
pub fn usa_temp(plantilla: &str) -> bool {
    plantilla.contains("$temp")
}

/// The template shows the GPU's use, so it must be read with the panel
/// closed (S6).
pub fn usa_gpu(plantilla: &str) -> bool {
    plantilla.contains("$gpu%")
}

/// The template shows something besides the disk: redraw when it changes.
pub fn usa_otras(plantilla: &str) -> bool {
    usa_actividad(plantilla)
        || usa_bateria(plantilla)
        || usa_red(plantilla)
        || usa_temp(plantilla)
        || usa_gpu(plantilla)
        || ["$swap", "$memoria%", "$cpu%"]
            .iter()
            .any(|v| plantilla.contains(v))
}

/// What the dialog lists under the field.
pub fn ayuda() -> String {
    let vars: Vec<String> = VARIABLES
        .iter()
        .map(|&(v, que)| format!("{v}: {}", t(que)))
        .collect();
    tf(
        "{}\n\nEscribe \\n para partirla en dos líneas. Vacía: solo el anillo.",
        &[&vars.join("\n")],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    #[test]
    fn cada_variable_explica_lo_que_muestra_tambien_en_ingles() {
        for (var, que) in VARIABLES {
            assert!(crate::textos::tiene_ingles(que), "{var}: {que}");
        }
    }

    fn v() -> Valores {
        Valores {
            libre: Some(13 * GB),
            usado: Some(87 * GB),
            total: Some(100 * GB),
            purgable: Some(2 * GB),
            lectura: Some(870_400.0),
            escritura: Some(13_002_342.0),
            swap: Some(GB),
            memoria_pct: Some(71.4),
            cpu_pct: Some(12.6),
            bateria_pct: Some(76.4),
            bajada: Some(2_621_440.0),
            subida: Some(51_200.0),
            temp_c: Some(52.4),
            gpu_pct: Some(7.6),
        }
    }

    #[test]
    fn cada_variable() {
        let r = |t: &str| render(t, &v()).join("|");
        assert_eq!(r("$libre"), "13 GB");
        assert_eq!(r("$usado"), "87 GB");
        assert_eq!(r("$usado%"), "87 %");
        assert_eq!(r("$libre%"), "13 %");
        assert_eq!(r("$purgable"), "2 GB");
        assert_eq!(r("$lectura"), "850 KB/s");
        assert_eq!(r("$escritura"), "12,4 MB/s");
        assert_eq!(r("$swap"), "1,0 GB");
        assert_eq!(r("$memoria%"), "71 %");
        assert_eq!(r("$cpu%"), "13 %");
        assert_eq!(r("$bajada"), "2,5 MB/s");
        assert_eq!(r("$subida"), "50 KB/s");
        assert_eq!(r("$bateria%"), "76 %");
        assert_eq!(r("$temp"), "52 °C");
        assert_eq!(r("$gpu%"), "8 %");
    }

    #[test]
    fn la_bateria_sin_bateria_es_una_raya_y_mantiene_vivo_su_lector() {
        assert_eq!(render("🔋$bateria%", &Valores::default()), vec!["🔋—"]);
        assert!(usa_bateria("$libre · $bateria%"));
        assert!(usa_otras("$bateria%"));
        assert!(!usa_bateria("$libre"));
        assert!(ayuda().contains("$bateria%"));
    }

    #[test]
    fn la_red_en_la_etiqueta_mantiene_vivo_su_lector() {
        assert!(usa_red("↓$bajada ↑$subida"));
        assert!(usa_red("$subida"));
        assert!(!usa_red("$libre · $lectura"));
        assert!(usa_otras("$bajada"), "redraw when it changes");
        assert!(!usa_actividad("$bajada"), "not the disk's reader");
        assert_eq!(
            render("$bajada", &Valores::default()),
            vec!["—"],
            "not measured yet: a dash, never 0"
        );
        assert!(ayuda().contains("$bajada") && ayuda().contains("$subida"));
    }

    #[test]
    fn temp_y_gpu_mantienen_su_lector_con_el_panel_cerrado() {
        assert!(usa_temp("CPU $temp") && !usa_temp("$cpu%"));
        assert!(usa_gpu("$gpu%") && !usa_gpu("$cpu%"));
        assert!(usa_otras("$temp") && usa_otras("$gpu%"));
        assert_eq!(
            render("$temp · $gpu%", &Valores::default()),
            vec!["— · —"],
            "sin sensores, una raya: nunca 0 °C"
        );
        assert!(ayuda().contains("$temp") && ayuda().contains("$gpu%"));
    }

    #[test]
    fn las_tres_etiquetas_de_siempre_salen_igual() {
        assert_eq!(render(GB_LIBRES, &v()), vec!["13 GB"]);
        assert_eq!(render(PORCENTAJE, &v()), vec!["87 %"]);
        assert_eq!(render(AMBOS, &v()), vec!["13 GB · 87 %"]);
    }

    #[test]
    fn una_desconocida_queda_intacta() {
        assert_eq!(render("$foo y $libre", &v()), vec!["$foo y 13 GB"]);
        assert_eq!(render("100$", &v()), vec!["100$"]);
    }

    #[test]
    fn la_variable_mas_larga_gana() {
        assert_eq!(render("$usado%/$usado", &v()), vec!["87 %/87 GB"]);
    }

    #[test]
    fn dos_lineas_y_vacia() {
        assert_eq!(
            render("$libre\\n↓$lectura ↑$escritura", &v()),
            vec!["13 GB", "↓850 KB/s ↑12,4 MB/s"]
        );
        assert_eq!(render("a\nb\nc", &v()).len(), 2, "two lines at most");
        assert!(render("", &v()).is_empty());
        assert!(render("  ", &v()).is_empty());
    }

    #[test]
    fn sin_medir_sale_una_raya() {
        assert_eq!(render("$lectura", &Valores::default()), vec!["—"]);
    }
}
