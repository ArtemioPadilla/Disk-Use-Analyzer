//! Decides when a disk-health reading deserves a notification (`VigiaSalud`,
//! D6): once per new warning, never once per poll.
//!
//! Low-disk notifications moved to the alert rules (`reglas.rs`), whose
//! defaults reproduce what this module used to hard-code.

use crate::ajustes::SaludAvisada;
use crate::smart::{AvisosNvme, Salud};
use crate::textos::{t, tf};

// ---------------------------------------------------------------------------
// Disk health (D6).

/// Remaining-life steps that each notify once, highest first. A step is
/// reached when the remaining life is at or below it.
pub const ESCALONES_VIDA: [u8; 3] = [10, 5, 1];

/// The deepest step `vida` has reached, if any.
fn escalon_de(vida: u8) -> Option<u8> {
    ESCALONES_VIDA.iter().rev().copied().find(|&e| vida <= e)
}

/// A disk-health notification to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvisoSalud {
    /// Warning bits that just appeared (empty when it is only a life step).
    pub nuevos: AvisosNvme,
    /// The life step just reached, if one was.
    pub escalon_vida: Option<u8>,
    pub vida_restante: u8,
}

/// Turns each SMART reading into at most one notification, and only for what
/// is new: a warning bit not raised before, or a lower life step.
///
/// What was already notified lives in the settings (`SaludAvisada`), so a
/// restart does not repeat it: the caller builds the watcher from
/// `Ajustes::salud_avisada` and saves `estado()` back whenever it changes.
/// A bit that clears is forgotten, so if it comes back it notifies again.
pub struct VigiaSalud {
    estado: SaludAvisada,
}

impl VigiaSalud {
    pub fn nuevo(ya_avisado: SaludAvisada) -> Self {
        VigiaSalud { estado: ya_avisado }
    }

    /// What to persist.
    pub fn estado(&self) -> SaludAvisada {
        self.estado
    }

    pub fn observar(&mut self, s: &Salud) -> Option<AvisoSalud> {
        let activos = s.avisos.0 & AvisosNvme::CONOCIDOS;
        let nuevos = activos & !self.estado.avisos;
        // Cleared bits are dropped, so they re-arm.
        self.estado.avisos = activos;

        let escalon = escalon_de(s.vida_restante);
        let baja = match (escalon, self.estado.escalon_vida) {
            (Some(e), Some(antes)) => e < antes,
            (Some(_), None) => true,
            (None, _) => false,
        };
        // Life only goes down on one disk; if it went up this is another
        // disk, and its steps start over.
        if baja || escalon.is_none_or(|e| Some(e) > self.estado.escalon_vida) {
            self.estado.escalon_vida = escalon;
        }

        (nuevos != 0 || baja).then_some(AvisoSalud {
            nuevos: AvisosNvme(nuevos),
            escalon_vida: escalon.filter(|_| baja),
            vida_restante: s.vida_restante,
        })
    }
}

/// Title and body of the disk-health notification. It says what the disk
/// reports and what to do; it never predicts that the disk fails.
pub fn texto_salud(aviso: &AvisoSalud) -> (String, String) {
    let textos = aviso.nuevos.textos();
    if let Some((ultimo, resto)) = textos.split_last() {
        let cuerpo_inicial = if resto.is_empty() {
            tf("El disco informa de un problema: {}.", &[ultimo])
        } else {
            tf(
                "El disco informa de varios problemas: {} y {}.",
                &[&resto.join(", "), ultimo],
            )
        };
        let mut cuerpo = cuerpo_inicial;
        if aviso.escalon_vida.is_some() {
            cuerpo.push_str(&tf(
                " Además, estima que le queda un {} % de vida útil.",
                &[&aviso.vida_restante],
            ));
        }
        cuerpo.push_str(t(" Haz una copia de seguridad."));
        return (t("Aviso de salud del disco").to_string(), cuerpo);
    }
    (
        tf(
            "Al disco le queda un {} % de vida útil",
            &[&aviso.vida_restante],
        ),
        t(
            "Es la estimación del propio disco según lo que lleva escrito. \
           Conviene tener una copia de seguridad al día.",
        )
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salud(vida: u8, avisos: u8) -> Salud {
        Salud {
            vida_restante: vida,
            escrito: 0,
            leido: 0,
            temperatura_c: Some(40),
            horas: 0,
            ciclos: 0,
            apagados_inesperados: 0,
            errores_de_medio: 0,
            repuesto: 100,
            umbral_repuesto: 10,
            avisos: AvisosNvme(avisos),
        }
    }

    const REPUESTO: u8 = AvisosNvme::REPUESTO;
    const TEMPERATURA: u8 = AvisosNvme::TEMPERATURA;

    #[test]
    fn un_disco_sano_no_avisa() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        assert_eq!(v.observar(&salud(95, 0)), None);
        assert_eq!(v.estado(), SaludAvisada::default());
    }

    #[test]
    fn el_primer_aviso_avisa_una_vez() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        let a = v.observar(&salud(95, REPUESTO)).expect("bit nuevo");
        assert_eq!(a.nuevos, AvisosNvme(REPUESTO));
        assert_eq!(a.escalon_vida, None);
        assert_eq!(
            v.observar(&salud(95, REPUESTO)),
            None,
            "sigue igual: no repite"
        );
    }

    #[test]
    fn tras_reiniciar_no_repite_lo_ya_avisado() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        assert!(v.observar(&salud(4, REPUESTO)).is_some());
        let guardado = v.estado();
        // Round trip through the settings file format.
        let json = serde_json::to_string(&guardado).unwrap();
        let mut otra = VigiaSalud::nuevo(serde_json::from_str(&json).unwrap());
        assert_eq!(otra.observar(&salud(4, REPUESTO)), None);
    }

    #[test]
    fn un_bit_nuevo_avisa_solo_de_el() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        v.observar(&salud(95, REPUESTO));
        let a = v.observar(&salud(95, REPUESTO | TEMPERATURA)).unwrap();
        assert_eq!(a.nuevos, AvisosNvme(TEMPERATURA));
    }

    #[test]
    fn cada_escalon_de_vida_avisa_una_vez() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        let mut avisados = Vec::new();
        for vida in (0..=30).rev() {
            if let Some(a) = v.observar(&salud(vida, 0)) {
                assert!(a.nuevos.ninguno());
                avisados.push((vida, a.escalon_vida));
            }
        }
        assert_eq!(
            avisados,
            vec![(10, Some(10)), (5, Some(5)), (1, Some(1))],
            "10, 5 y 1 %, una vez cada uno"
        );
    }

    #[test]
    fn saltarse_escalones_avisa_una_sola_vez_del_mas_bajo() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        assert_eq!(v.observar(&salud(30, 0)), None);
        let a = v.observar(&salud(3, 0)).unwrap();
        assert_eq!(a.escalon_vida, Some(5));
        assert_eq!(v.observar(&salud(2, 0)), None);
    }

    #[test]
    fn un_bit_que_desaparece_y_vuelve_avisa_otra_vez() {
        let mut v = VigiaSalud::nuevo(SaludAvisada::default());
        assert!(v.observar(&salud(95, TEMPERATURA)).is_some());
        assert_eq!(v.observar(&salud(95, 0)), None, "desaparecer no avisa");
        assert_eq!(v.estado().avisos, 0, "y se olvida");
        let a = v.observar(&salud(95, TEMPERATURA)).expect("vuelve: avisa");
        assert_eq!(a.nuevos, AvisosNvme(TEMPERATURA));
    }

    #[test]
    fn otro_disco_con_mas_vida_rearma_los_escalones() {
        let mut v = VigiaSalud::nuevo(SaludAvisada {
            avisos: 0,
            escalon_vida: Some(5),
        });
        assert_eq!(v.observar(&salud(4, 0)), None);
        assert_eq!(v.observar(&salud(90, 0)), None);
        assert_eq!(v.estado().escalon_vida, None);
        assert!(v.observar(&salud(9, 0)).is_some());
    }

    #[test]
    fn el_texto_dice_que_pasa_y_que_hacer_sin_predecir_un_fallo() {
        let bit = AvisoSalud {
            nuevos: AvisosNvme(REPUESTO),
            escalon_vida: None,
            vida_restante: 80,
        };
        let (_, cuerpo) = texto_salud(&bit);
        assert_eq!(
            cuerpo,
            "El disco informa de un problema: queda poco espacio de reserva. \
             Haz una copia de seguridad."
        );
        let dos = AvisoSalud {
            nuevos: AvisosNvme(REPUESTO | TEMPERATURA),
            escalon_vida: Some(5),
            vida_restante: 4,
        };
        let (_, cuerpo_dos) = texto_salud(&dos);
        assert!(cuerpo_dos.contains("reserva y su temperatura"));
        assert!(cuerpo_dos.contains("4 %"));
        let vida = AvisoSalud {
            nuevos: AvisosNvme(0),
            escalon_vida: Some(10),
            vida_restante: 9,
        };
        let (titulo_vida, cuerpo_vida) = texto_salud(&vida);
        assert!(titulo_vida.contains("9 %"));
        for t in [&cuerpo, &cuerpo_dos, &titulo_vida, &cuerpo_vida] {
            assert!(!t.contains("fallar"), "{t}");
            assert!(!t.contains("va a"), "{t}");
        }
        for bits in 0..32u8 {
            for t in AvisosNvme(bits).textos() {
                assert!(!t.contains("fallar"));
            }
        }
    }
}
