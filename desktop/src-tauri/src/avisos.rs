//! Decides when the tray app should send a low-disk notification.
//!
//! The tray icon already changes colour, but a colour nobody looks at warns
//! nobody. This module turns the free-space reading into at most one
//! notification per threshold crossed, never one per poll: the poller runs
//! every 5 seconds, and a disk hovering at 19.9 / 20.1 GB would otherwise fire
//! a notification on every lap. Hence the hysteresis — going back up to a
//! better level requires clearing the threshold by `HISTERESIS_GB`.
//!
//! It also decides when a disk-health reading deserves a notification
//! (`VigiaSalud`, D6).

use crate::ajustes::SaludAvisada;
use crate::smart::{AvisosNvme, Salud};

/// Below this, the user should start freeing space.
pub const UMBRAL_BAJO_GB: f64 = 20.0;
/// Below this, macOS itself starts failing to save files and to update.
pub const UMBRAL_CRITICO_GB: f64 = 5.0;
/// How far above a threshold the disk must climb before that level re-arms.
pub const HISTERESIS_GB: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Normal,
    Bajo,
    Critico,
}

fn nivel_de(libre_gb: f64) -> Nivel {
    if libre_gb < UMBRAL_CRITICO_GB {
        Nivel::Critico
    } else if libre_gb < UMBRAL_BAJO_GB {
        Nivel::Bajo
    } else {
        Nivel::Normal
    }
}

/// A notification to send: the level just entered and the free space then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aviso {
    pub nivel: Nivel,
    pub libre_gb: f64,
}

/// Remembers the last level reported, so each crossing notifies once.
pub struct Vigia {
    nivel: Nivel,
}

impl Vigia {
    /// Starts watching from the current reading.
    ///
    /// Silent unless the disk is already critical. The app starts at every
    /// login, and a user who routinely sits at 15 GB free would otherwise get
    /// a "running low" notification every single morning — which is how
    /// notifications get turned off for good. Critical is different: below
    /// 5 GB things are already breaking, so it is worth saying at login.
    pub fn al_arrancar(libre_gb: f64) -> (Self, Option<Aviso>) {
        let nivel = nivel_de(libre_gb);
        let aviso = (nivel == Nivel::Critico).then_some(Aviso { nivel, libre_gb });
        (Self { nivel }, aviso)
    }

    /// Feeds a new reading. Returns a notification only when the disk has
    /// just got worse; getting better is silent.
    pub fn observar(&mut self, libre_gb: f64) -> Option<Aviso> {
        let bruto = nivel_de(libre_gb);
        if bruto > self.nivel {
            self.nivel = bruto;
            return Some(Aviso {
                nivel: bruto,
                libre_gb,
            });
        }
        // Improving: only re-arm once the disk clears the threshold of the
        // current level by the hysteresis margin.
        if bruto < self.nivel {
            let umbral = match self.nivel {
                Nivel::Critico => UMBRAL_CRITICO_GB,
                Nivel::Bajo => UMBRAL_BAJO_GB,
                Nivel::Normal => return None,
            };
            if libre_gb >= umbral + HISTERESIS_GB {
                self.nivel = nivel_de(libre_gb - HISTERESIS_GB).max(bruto);
            }
        }
        None
    }
}

/// Title and body of the notification, in Spanish.
///
/// `swap` is the swap size in GB and the app holding most of it, when that is
/// large enough to matter. It is the one cause of a full disk that deleting
/// files cannot fix, so it is exactly the one worth naming.
pub fn texto(aviso: &Aviso, swap: Option<(f64, &str)>) -> (String, String) {
    let titulo = match aviso.nivel {
        Nivel::Critico => format!("Disco casi lleno: quedan {:.1} GB", aviso.libre_gb),
        _ => format!("Queda poco espacio: {:.1} GB libres", aviso.libre_gb),
    };
    let mut cuerpo = match aviso.nivel {
        Nivel::Critico => {
            "macOS empezará a fallar al guardar archivos y al actualizarse.".to_string()
        }
        _ => "Conviene liberar espacio antes de que se llene.".to_string(),
    };
    if let Some((gb, app)) = swap {
        cuerpo.push_str(&format!(
            " El swap ocupa {gb:.1} GB y lo retiene {app}: cerrar o reiniciar esa app lo libera."
        ));
    }
    (titulo, cuerpo)
}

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

/// Title and body of the disk-health notification, in Spanish. It says what
/// the disk reports and what to do; it never predicts that the disk fails.
pub fn texto_salud(aviso: &AvisoSalud) -> (String, String) {
    let textos = aviso.nuevos.textos();
    if let Some((ultimo, resto)) = textos.split_last() {
        let cuerpo_inicial = if resto.is_empty() {
            format!("El disco informa de un problema: {ultimo}.")
        } else {
            format!(
                "El disco informa de varios problemas: {} y {ultimo}.",
                resto.join(", ")
            )
        };
        let mut cuerpo = cuerpo_inicial;
        if aviso.escalon_vida.is_some() {
            cuerpo.push_str(&format!(
                " Además, estima que le queda un {} % de vida útil.",
                aviso.vida_restante
            ));
        }
        cuerpo.push_str(" Haz una copia de seguridad.");
        return ("Aviso de salud del disco".to_string(), cuerpo);
    }
    (
        format!(
            "Al disco le queda un {} % de vida útil",
            aviso.vida_restante
        ),
        "Es la estimación del propio disco según lo que lleva escrito. \
         Conviene tener una copia de seguridad al día."
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrancar_con_poco_espacio_no_avisa_pero_critico_si() {
        assert_eq!(Vigia::al_arrancar(15.0).1, None);
        assert_eq!(Vigia::al_arrancar(80.0).1, None);
        let (_, aviso) = Vigia::al_arrancar(3.0);
        assert_eq!(aviso.map(|a| a.nivel), Some(Nivel::Critico));
    }

    #[test]
    fn cada_cruce_hacia_abajo_avisa_una_vez() {
        let (mut v, _) = Vigia::al_arrancar(40.0);
        assert_eq!(v.observar(30.0), None);
        assert_eq!(v.observar(19.0).map(|a| a.nivel), Some(Nivel::Bajo));
        assert_eq!(v.observar(18.0), None, "seguir bajo no vuelve a avisar");
        assert_eq!(v.observar(4.0).map(|a| a.nivel), Some(Nivel::Critico));
        assert_eq!(v.observar(3.0), None);
    }

    #[test]
    fn oscilar_en_el_umbral_no_dispara_una_tormenta_de_avisos() {
        let (mut v, _) = Vigia::al_arrancar(25.0);
        let mut avisos = 0;
        for i in 0..50 {
            let libre = if i % 2 == 0 { 19.9 } else { 20.1 };
            if v.observar(libre).is_some() {
                avisos += 1;
            }
        }
        assert_eq!(
            avisos, 1,
            "una oscilación de 0,2 GB solo puede avisar una vez"
        );
    }

    #[test]
    fn tras_recuperarse_de_verdad_vuelve_a_avisar() {
        let (mut v, _) = Vigia::al_arrancar(25.0);
        assert!(v.observar(19.0).is_some());
        assert_eq!(
            v.observar(21.0),
            None,
            "21 GB no supera el margen: no se rearma"
        );
        assert!(v.observar(19.0).is_none());
        assert_eq!(v.observar(23.0), None, "23 GB sí: se rearma en silencio");
        assert!(
            v.observar(19.0).is_some(),
            "y el siguiente cruce vuelve a avisar"
        );
    }

    #[test]
    fn desde_critico_recuperarse_a_bajo_rearma_solo_el_critico() {
        let (mut v, _) = Vigia::al_arrancar(3.0);
        assert_eq!(v.observar(8.0), None);
        assert_eq!(v.observar(4.0).map(|a| a.nivel), Some(Nivel::Critico));
        assert_eq!(v.observar(8.0), None);
        assert_eq!(
            v.observar(15.0),
            None,
            "sigue por debajo de 20: no avisa de 'bajo'"
        );
    }

    #[test]
    fn el_texto_nombra_el_swap_y_su_culpable_cuando_lo_hay() {
        let aviso = Aviso {
            nivel: Nivel::Critico,
            libre_gb: 3.2,
        };
        let (titulo, cuerpo) = texto(&aviso, Some((12.1, "Visual Studio Code")));
        assert!(titulo.contains("3.2 GB"));
        assert!(cuerpo.contains("12.1 GB") && cuerpo.contains("Visual Studio Code"));
        let (_, sin_swap) = texto(&aviso, None);
        assert!(!sin_swap.contains("swap"));
    }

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
