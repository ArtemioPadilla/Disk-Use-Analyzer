//! Readers and the scheduler that runs them.
//!
//! Each thing the app measures (disk usage, swap, volumes, I/O, memory…) is a
//! `Lector` with its own interval. One scheduler thread runs whichever are
//! due, catches a reader that panics, and sends what they read down a channel;
//! one consumer keeps the latest value of each (`Ultimas`), which the menu, the
//! panel and the alerts read.
//!
//! Readers slow down when nobody looks: `Demanda` says whether the panel is
//! open and on which tab, and each reader picks its interval from it.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::disk::DiskUsage;
use crate::smart::Salud;

/// The panel's tabs. Also what a reader looks at to decide how often to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pestana {
    #[default]
    Disco,
    Actividad,
    Memoria,
    Cpu,
    Red,
    Sistema,
}

/// What is on screen right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Demanda {
    pub panel_abierto: bool,
    pub pestana: Option<Pestana>,
    /// The tray label or the second item shows I/O rates (B2, B3).
    pub etiqueta_actividad: bool,
}

impl Demanda {
    /// The panel is open on `p`.
    pub fn mira(&self, p: Pestana) -> bool {
        self.panel_abierto && self.pestana == Some(p)
    }
}

/// The apps holding swap: the one to name, and the ones the menu may close.
pub type Culpables = (Option<String>, Vec<(String, u64)>);

/// What a reader produced.
#[derive(Debug, Clone)]
pub enum Muestra {
    Disco(DiskUsage),
    /// Swap in use, bytes.
    Swap(u64),
    /// Who holds the swap. Sent only when swap is worth mentioning, or empty.
    Culpables(Culpables),
    /// Every mounted volume the Finder would show.
    Volumenes(Vec<crate::volumenes::Volumen>),
    /// The boot disk's SMART health. `None`: the disk does not report it.
    Salud(Option<Salud>),
    /// Read and write rates per physical disk, with their last two minutes.
    Actividad(Vec<crate::actividad::DiscoActividad>),
    /// Who reads and writes, per app (only while someone looks, or for D9).
    UsoDisco(crate::procesos::UsoApps),
    /// Memory totals and pressure.
    Memoria(crate::ram::MemoriaTotales),
    /// The apps using the most memory (only with the Memoria tab open).
    MemoriaApps(Vec<(crate::procesos::AppDe, u64)>),
    /// Total load and load average.
    Cpu(crate::cpu::CpuTotales),
    /// The apps using the most CPU, % of one core (only with the CPU tab open).
    CpuApps(Vec<(crate::procesos::AppDe, f64)>),
    /// The internal battery (S4). `None`: this Mac has none.
    Bateria(Option<crate::bateria::Bateria>),
    /// Bluetooth devices with a battery level (S7).
    Bluetooth(Vec<crate::bluetooth::Dispositivo>),
    /// Network throughput per interface and in total (S3).
    Red(crate::red::RedTotales),
    /// The primary interface, router, latency and the opt-in figures (S3).
    RedInfo(crate::red::InfoRed),
    /// The apps using the network the most (only with the Red tab open).
    RedApps(Vec<(crate::procesos::AppDe, crate::estado_panel::TasaRed)>),
    /// Temperatures and fans (only with the Sistema tab open, or `$temp`).
    Sensores(crate::sensores::LecturaSensores),
    /// GPU use and power (only with the CPU tab open, or `$gpu%`).
    Gpu(crate::gpu::GpuTotales),
}

pub trait Lector: Send {
    fn nombre(&self) -> &'static str;
    /// May change at runtime, with what is on screen or with what was read.
    fn intervalo(&self, demanda: &Demanda) -> Duration;
    /// `None` means "could not read this time", never zero.
    fn leer(&mut self) -> Option<Muestra>;
}

/// After this many panics in a row a reader is switched off.
const PANICOS_MAXIMOS: u32 = 3;

/// While paused, how often the scheduler looks whether it still is.
const MIENTRAS_PAUSA: Duration = Duration::from_secs(1);

struct Ranura {
    lector: Box<dyn Lector>,
    ultima: Option<Instant>,
    panicos: u32,
    activo: bool,
}

/// Wakes the scheduler before its next due time.
#[derive(Clone, Default)]
pub struct Despertador {
    par: Arc<(Mutex<bool>, Condvar)>,
}

impl Despertador {
    /// Runs every reader now: the panel just opened and wants fresh values.
    pub fn despertar(&self) {
        let (m, c) = &*self.par;
        *m.lock().unwrap() = true;
        c.notify_all();
    }

    /// Waits until `hasta` or a `despertar`. True when woken.
    fn esperar(&self, hasta: Instant) -> bool {
        let (m, c) = &*self.par;
        let mut pedido = m.lock().unwrap();
        while !*pedido {
            let ahora = Instant::now();
            if ahora >= hasta {
                return false;
            }
            pedido = c.wait_timeout(pedido, hasta - ahora).unwrap().0;
        }
        *pedido = false;
        true
    }

    /// Takes a pending wake-up without waiting.
    fn tomar(&self) -> bool {
        std::mem::take(&mut *self.par.0.lock().unwrap())
    }
}

pub struct Planificador {
    ranuras: Vec<Ranura>,
    pausado: Arc<AtomicBool>,
    demanda: Arc<Mutex<Demanda>>,
    despertador: Despertador,
    forzar: bool,
}

impl Planificador {
    pub fn nuevo(
        lectores: Vec<Box<dyn Lector>>,
        pausado: Arc<AtomicBool>,
        demanda: Arc<Mutex<Demanda>>,
    ) -> Self {
        Planificador {
            ranuras: lectores
                .into_iter()
                .map(|lector| Ranura {
                    lector,
                    ultima: None,
                    panicos: 0,
                    activo: true,
                })
                .collect(),
            pausado,
            demanda,
            despertador: Despertador::default(),
            forzar: false,
        }
    }

    pub fn despertador(&self) -> Despertador {
        self.despertador.clone()
    }

    /// Pure scheduling: which readers are due at `ahora`, and when to wake next.
    /// A reader never read is due at once.
    pub fn vencidos(&mut self, ahora: Instant) -> (Vec<usize>, Instant) {
        if self.pausado.load(Ordering::SeqCst) {
            self.forzar = false;
            return (Vec::new(), ahora + MIENTRAS_PAUSA);
        }
        let demanda = *self.demanda.lock().unwrap();
        let forzar = std::mem::take(&mut self.forzar);
        let mut due = Vec::new();
        let mut proximo: Option<Instant> = None;
        for (i, r) in self.ranuras.iter().enumerate() {
            if !r.activo {
                continue;
            }
            let intervalo = r.lector.intervalo(&demanda);
            let toca = match r.ultima {
                None => ahora,
                Some(u) => u + intervalo,
            };
            if forzar || toca <= ahora {
                due.push(i);
                // Once read now, its next turn is a whole interval away.
                let siguiente = ahora + intervalo;
                proximo = Some(proximo.map_or(siguiente, |p| p.min(siguiente)));
            } else {
                proximo = Some(proximo.map_or(toca, |p| p.min(toca)));
            }
        }
        (due, proximo.unwrap_or(ahora + MIENTRAS_PAUSA))
    }

    /// Reads one reader, marking the time. A panic counts against it, and three
    /// in a row switch it off: one broken reader must never stop the others.
    pub fn leer(&mut self, i: usize, ahora: Instant) -> Option<Muestra> {
        let r = &mut self.ranuras[i];
        r.ultima = Some(ahora);
        match catch_unwind(AssertUnwindSafe(|| r.lector.leer())) {
            Ok(m) => {
                r.panicos = 0;
                m
            }
            Err(_) => {
                r.panicos += 1;
                if r.panicos >= PANICOS_MAXIMOS {
                    r.activo = false;
                    eprintln!(
                        "El lector «{}» falló {PANICOS_MAXIMOS} veces seguidas: se desactiva",
                        r.lector.nombre()
                    );
                }
                None
            }
        }
    }

    /// Runs the scheduler on its own thread until the receiver goes away.
    pub fn arrancar(mut self, salida: mpsc::Sender<Muestra>) {
        std::thread::spawn(move || loop {
            if self.despertador.tomar() {
                self.forzar = true;
            }
            let ahora = Instant::now();
            let (due, proximo) = self.vencidos(ahora);
            for i in due {
                if let Some(m) = self.leer(i, ahora) {
                    if salida.send(m).is_err() {
                        return;
                    }
                }
            }
            if self.despertador.esperar(proximo) {
                self.forzar = true;
            }
        });
    }
}

/// The latest value of each measure. `None`: not read yet, or it failed.
#[derive(Debug, Clone, Default)]
pub struct Ultimas {
    pub disco: Option<DiskUsage>,
    pub swap: Option<u64>,
    pub culpables: Option<Culpables>,
    pub volumenes: Option<Vec<crate::volumenes::Volumen>>,
    /// `Some(None)`: read, and the disk does not report its health.
    pub salud: Option<Option<Salud>>,
    pub actividad: Option<Vec<crate::actividad::DiscoActividad>>,
    pub uso_disco: Option<crate::procesos::UsoApps>,
    pub memoria: Option<crate::ram::MemoriaTotales>,
    pub memoria_apps: Option<Vec<(crate::procesos::AppDe, u64)>>,
    pub cpu: Option<crate::cpu::CpuTotales>,
    pub cpu_apps: Option<Vec<(crate::procesos::AppDe, f64)>>,
    /// `None` also when read and this Mac has no battery.
    pub bateria: Option<crate::bateria::Bateria>,
    /// When the battery was last read, with or without one: the alert rules
    /// ignore an old reading (`bateria::para_reglas`).
    pub bateria_leida: Option<Instant>,
    pub bluetooth: Option<Vec<crate::bluetooth::Dispositivo>>,
    pub red: Option<crate::red::RedTotales>,
    pub red_info: Option<crate::red::InfoRed>,
    pub red_apps: Option<Vec<(crate::procesos::AppDe, crate::estado_panel::TasaRed)>>,
    pub sensores: Option<crate::sensores::LecturaSensores>,
    pub gpu: Option<crate::gpu::GpuTotales>,
}

impl Ultimas {
    pub fn guardar(&mut self, m: &Muestra) {
        match m {
            Muestra::Disco(u) => self.disco = Some(*u),
            Muestra::Swap(b) => self.swap = Some(*b),
            Muestra::Culpables(c) => self.culpables = Some(c.clone()),
            Muestra::Volumenes(v) => self.volumenes = Some(v.clone()),
            Muestra::Salud(s) => self.salud = Some(*s),
            Muestra::Actividad(a) => self.actividad = Some(a.clone()),
            Muestra::UsoDisco(u) => self.uso_disco = Some(u.clone()),
            Muestra::Memoria(m) => self.memoria = Some(m.clone()),
            Muestra::MemoriaApps(a) => self.memoria_apps = Some(a.clone()),
            Muestra::Cpu(c) => self.cpu = Some(c.clone()),
            Muestra::CpuApps(a) => self.cpu_apps = Some(a.clone()),
            Muestra::Bateria(b) => {
                self.bateria = b.clone();
                self.bateria_leida = Some(Instant::now());
            }
            Muestra::Bluetooth(d) => self.bluetooth = Some(d.clone()),
            Muestra::Red(r) => self.red = Some(r.clone()),
            Muestra::RedInfo(i) => self.red_info = Some(i.clone()),
            Muestra::RedApps(a) => self.red_apps = Some(a.clone()),
            Muestra::Sensores(l) => self.sensores = Some(l.clone()),
            Muestra::Gpu(g) => self.gpu = Some(g.clone()),
        }
    }
}

// ---------------------------------------------------------------------------
// The readers the app had before this module, now as `Lector`s.

/// Disk usage costs about a microsecond to read: 5 s is responsive enough with
/// no cost worth discussing.
pub const INTERVALO_DISCO: Duration = Duration::from_secs(5);

/// `vm.swapusage` is one sysctl: as cheap as the disk.
pub const INTERVALO_SWAP: Duration = Duration::from_secs(5);

/// Finding who holds swap runs `top`, which samples for about a second. Once a
/// minute is plenty for something that changes slowly.
pub const INTERVALO_CULPABLES: Duration = Duration::from_secs(60);

/// SMART health: a few registry lookups and one log page from the NVMe
/// controller, milliseconds and no disk I/O. What it reports moves over weeks:
/// read at start and every 30 minutes, whatever is on screen.
pub const INTERVALO_SALUD: Duration = Duration::from_secs(30 * 60);

pub struct LectorDisco {
    pub leer: fn() -> Option<DiskUsage>,
    pub intervalo: Arc<Mutex<Duration>>,
}

impl Lector for LectorDisco {
    fn nombre(&self) -> &'static str {
        "disco"
    }
    fn intervalo(&self, _: &Demanda) -> Duration {
        *self.intervalo.lock().unwrap()
    }
    fn leer(&mut self) -> Option<Muestra> {
        (self.leer)().map(Muestra::Disco)
    }
}

pub struct LectorSwap {
    pub leer: fn() -> Option<u64>,
    pub intervalo: Arc<Mutex<Duration>>,
}

impl Lector for LectorSwap {
    fn nombre(&self) -> &'static str {
        "swap"
    }
    fn intervalo(&self, _: &Demanda) -> Duration {
        *self.intervalo.lock().unwrap()
    }
    fn leer(&mut self) -> Option<Muestra> {
        (self.leer)().map(Muestra::Swap)
    }
}

/// Who holds the swap. Only measured when swap is worth mentioning; while it
/// is and nobody has been named yet, it looks again on the next swap tick
/// instead of waiting a whole minute.
pub struct LectorCulpables {
    pub swap: fn() -> Option<u64>,
    pub medir: fn() -> Option<Culpables>,
    /// Swap below this is ordinary housekeeping.
    pub umbral: u64,
    pub sin_nombre: bool,
    pub intervalo_rapido: Arc<Mutex<Duration>>,
}

impl Lector for LectorCulpables {
    fn nombre(&self) -> &'static str {
        "culpables del swap"
    }
    fn intervalo(&self, d: &Demanda) -> Duration {
        if self.sin_nombre || d.mira(Pestana::Memoria) {
            *self.intervalo_rapido.lock().unwrap()
        } else {
            INTERVALO_CULPABLES
        }
    }
    fn leer(&mut self) -> Option<Muestra> {
        let swap = (self.swap)()?;
        if swap < self.umbral {
            self.sin_nombre = false;
            return Some(Muestra::Culpables((None, Vec::new())));
        }
        let c = (self.medir)().unwrap_or_default();
        self.sin_nombre = c.0.is_none();
        Some(Muestra::Culpables(c))
    }
}

/// The boot disk's health (`smart::leer`). Always produces a sample: "this
/// disk does not report its health" is an answer the panel shows, not a
/// failed read.
pub struct LectorSalud {
    pub leer: fn() -> Option<Salud>,
}

impl Default for LectorSalud {
    fn default() -> Self {
        LectorSalud {
            leer: crate::smart::leer,
        }
    }
}

impl Lector for LectorSalud {
    fn nombre(&self) -> &'static str {
        "salud del disco"
    }
    fn intervalo(&self, _: &Demanda) -> Duration {
        INTERVALO_SALUD
    }
    fn leer(&mut self) -> Option<Muestra> {
        Some(Muestra::Salud((self.leer)()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Falso {
        cada: Duration,
        rapido_con_panel: Option<Duration>,
        panica: bool,
        lecturas: Arc<Mutex<u32>>,
        devuelve_nada: bool,
    }

    impl Lector for Falso {
        fn nombre(&self) -> &'static str {
            "falso"
        }
        fn intervalo(&self, d: &Demanda) -> Duration {
            match self.rapido_con_panel {
                Some(r) if d.panel_abierto => r,
                _ => self.cada,
            }
        }
        fn leer(&mut self) -> Option<Muestra> {
            *self.lecturas.lock().unwrap() += 1;
            if self.panica {
                panic!("roto");
            }
            (!self.devuelve_nada).then_some(Muestra::Swap(1))
        }
    }

    fn falso(segundos: u64) -> (Box<dyn Lector>, Arc<Mutex<u32>>) {
        let n = Arc::new(Mutex::new(0));
        (
            Box::new(Falso {
                cada: Duration::from_secs(segundos),
                rapido_con_panel: None,
                panica: false,
                lecturas: Arc::clone(&n),
                devuelve_nada: false,
            }),
            n,
        )
    }

    fn plan(
        lectores: Vec<Box<dyn Lector>>,
    ) -> (Planificador, Arc<AtomicBool>, Arc<Mutex<Demanda>>) {
        let p = Arc::new(AtomicBool::new(false));
        let d = Arc::new(Mutex::new(Demanda::default()));
        (
            Planificador::nuevo(lectores, Arc::clone(&p), Arc::clone(&d)),
            p,
            d,
        )
    }

    /// Runs whatever is due at `t` and returns which ran and the next wake-up.
    fn paso(pl: &mut Planificador, t: Instant) -> (Vec<usize>, Instant) {
        let (due, prox) = pl.vencidos(t);
        for &i in &due {
            pl.leer(i, t);
        }
        (due, prox)
    }

    #[test]
    fn cada_lector_respeta_su_intervalo_y_el_siguiente_despertar_es_el_minimo() {
        let (a, _) = falso(5);
        let (b, _) = falso(60);
        let (mut pl, _, _) = plan(vec![a, b]);
        let t0 = Instant::now();
        let (due, prox) = paso(&mut pl, t0);
        assert_eq!(due, vec![0, 1], "nunca leídos: los dos tocan ya");
        assert_eq!(prox, t0 + Duration::from_secs(5));
        let (due, prox) = paso(&mut pl, t0 + Duration::from_secs(5));
        assert_eq!(due, vec![0]);
        assert_eq!(prox, t0 + Duration::from_secs(10));
        let (due, _) = paso(&mut pl, t0 + Duration::from_secs(60));
        assert_eq!(due, vec![0, 1]);
    }

    #[test]
    fn el_intervalo_cambia_con_lo_que_hay_en_pantalla() {
        let n = Arc::new(Mutex::new(0));
        let l: Box<dyn Lector> = Box::new(Falso {
            cada: Duration::from_secs(60),
            rapido_con_panel: Some(Duration::from_secs(1)),
            panica: false,
            lecturas: n,
            devuelve_nada: false,
        });
        let (mut pl, _, demanda) = plan(vec![l]);
        let t0 = Instant::now();
        paso(&mut pl, t0);
        assert!(paso(&mut pl, t0 + Duration::from_secs(2)).0.is_empty());
        demanda.lock().unwrap().panel_abierto = true;
        let (due, prox) = paso(&mut pl, t0 + Duration::from_secs(2));
        assert_eq!(due, vec![0]);
        assert_eq!(prox, t0 + Duration::from_secs(3));
    }

    #[test]
    fn en_pausa_no_vence_nada() {
        let (a, n) = falso(5);
        let (mut pl, pausado, _) = plan(vec![a]);
        pausado.store(true, Ordering::SeqCst);
        let t0 = Instant::now();
        let (due, prox) = paso(&mut pl, t0);
        assert!(due.is_empty());
        assert_eq!(prox, t0 + MIENTRAS_PAUSA);
        assert_eq!(*n.lock().unwrap(), 0);
        pausado.store(false, Ordering::SeqCst);
        assert_eq!(paso(&mut pl, t0).0, vec![0]);
    }

    #[test]
    fn un_lector_que_no_puede_leer_no_retrasa_a_los_demas() {
        let n = Arc::new(Mutex::new(0));
        let nada: Box<dyn Lector> = Box::new(Falso {
            cada: Duration::from_secs(5),
            rapido_con_panel: None,
            panica: false,
            lecturas: Arc::clone(&n),
            devuelve_nada: true,
        });
        let (b, nb) = falso(5);
        let (mut pl, _, _) = plan(vec![nada, b]);
        let t0 = Instant::now();
        assert!(pl.leer(0, t0).is_none());
        assert!(pl.leer(1, t0).is_some());
        assert_eq!(paso(&mut pl, t0 + Duration::from_secs(5)).0, vec![0, 1]);
        assert_eq!(*nb.lock().unwrap(), 2);
    }

    #[test]
    fn despertar_adelanta_lo_que_aun_no_tocaba() {
        let (a, _) = falso(60);
        let (mut pl, _, _) = plan(vec![a]);
        let t0 = Instant::now();
        paso(&mut pl, t0);
        assert!(paso(&mut pl, t0 + Duration::from_secs(1)).0.is_empty());
        pl.forzar = true;
        assert_eq!(paso(&mut pl, t0 + Duration::from_secs(1)).0, vec![0]);
        assert!(paso(&mut pl, t0 + Duration::from_secs(2)).0.is_empty());
    }

    #[test]
    fn un_lector_que_entra_en_panico_tres_veces_se_desactiva_y_los_demas_siguen() {
        let n = Arc::new(Mutex::new(0));
        let roto: Box<dyn Lector> = Box::new(Falso {
            cada: Duration::from_secs(5),
            rapido_con_panel: None,
            panica: true,
            lecturas: Arc::clone(&n),
            devuelve_nada: false,
        });
        let (b, _) = falso(5);
        let (mut pl, _, _) = plan(vec![roto, b]);
        let t0 = Instant::now();
        // Keep the test output clean: the panics are expected.
        let anterior = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        for k in 0..4 {
            paso(&mut pl, t0 + Duration::from_secs(5 * k));
        }
        std::panic::set_hook(anterior);
        assert_eq!(
            *n.lock().unwrap(),
            3,
            "tras tres pánicos no se vuelve a leer"
        );
        assert_eq!(paso(&mut pl, t0 + Duration::from_secs(20)).0, vec![1]);
    }

    #[test]
    fn el_despertador_despierta_antes_de_tiempo() {
        let d = Despertador::default();
        let otro = d.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            otro.despertar();
        });
        assert!(d.esperar(Instant::now() + Duration::from_secs(60)));
        assert!(!d.esperar(Instant::now() + Duration::from_millis(5)));
    }

    #[test]
    fn el_planificador_arrancado_envia_lo_que_leen_sus_lectores() {
        let (a, _) = falso(60);
        let (pl, _, _) = plan(vec![a]);
        let despertador = pl.despertador();
        let (tx, rx) = mpsc::channel();
        pl.arrancar(tx);
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
        despertador.despertar();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn los_culpables_solo_se_miden_con_swap_que_importe() {
        fn poco() -> Option<u64> {
            Some(1)
        }
        fn mucho() -> Option<u64> {
            Some(10 << 30)
        }
        fn sin_nadie() -> Option<Culpables> {
            Some((None, Vec::new()))
        }
        fn nunca() -> Option<Culpables> {
            panic!("no debía medir")
        }
        let rapido = Arc::new(Mutex::new(INTERVALO_SWAP));
        let mut l = LectorCulpables {
            swap: poco,
            medir: nunca,
            umbral: 4 << 30,
            sin_nombre: false,
            intervalo_rapido: Arc::clone(&rapido),
        };
        assert!(matches!(l.leer(), Some(Muestra::Culpables((None, v))) if v.is_empty()));
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_CULPABLES);
        l.swap = mucho;
        l.medir = sin_nadie;
        l.leer();
        assert_eq!(
            l.intervalo(&Demanda::default()),
            INTERVALO_SWAP,
            "sin nombre aún: vuelve a mirar en el siguiente tick"
        );
    }

    #[test]
    fn las_pestanas_viajan_en_minusculas_en_el_orden_del_panel() {
        let todas = [
            Pestana::Disco,
            Pestana::Actividad,
            Pestana::Memoria,
            Pestana::Cpu,
            Pestana::Red,
            Pestana::Sistema,
        ];
        assert_eq!(
            serde_json::to_string(&todas).unwrap(),
            r#"["disco","actividad","memoria","cpu","red","sistema"]"#
        );
        let p: Pestana = serde_json::from_str(r#""sistema""#).unwrap();
        assert_eq!(p, Pestana::Sistema);
    }

    #[test]
    fn sin_bateria_tambien_es_una_lectura() {
        let mut u = Ultimas::default();
        u.guardar(&Muestra::Bateria(Some(crate::bateria::Bateria {
            porcentaje: Some(50.0),
            alimentacion: None,
            minutos: None,
            ciclos: None,
            capacidad_diseno: None,
            capacidad_maxima: None,
            temperatura_c: None,
            adaptador_w: None,
            condicion: None,
        })));
        assert!(u.bateria.is_some());
        let leida = u.bateria_leida.expect("anota cuándo se leyó");
        u.guardar(&Muestra::Bateria(None));
        assert!(u.bateria_leida.unwrap() >= leida);
        assert_eq!(u.bateria, None, "un Mac de sobremesa: sin sección");
        u.guardar(&Muestra::Bluetooth(Vec::new()));
        assert_eq!(u.bluetooth, Some(Vec::new()), "leído: ningún dispositivo");
    }

    #[test]
    fn la_salud_se_lee_cada_media_hora_y_sin_smart_tambien_es_una_muestra() {
        fn sin_smart() -> Option<Salud> {
            None
        }
        let mut l = LectorSalud { leer: sin_smart };
        assert_eq!(l.intervalo(&Demanda::default()), INTERVALO_SALUD);
        let abierto = Demanda {
            panel_abierto: true,
            pestana: Some(Pestana::Disco),
            etiqueta_actividad: false,
        };
        assert_eq!(l.intervalo(&abierto), Duration::from_secs(1800));
        let m = l.leer().expect("sin SMART también es una respuesta");
        let mut u = Ultimas::default();
        assert_eq!(u.salud, None, "aún sin leer");
        u.guardar(&m);
        assert_eq!(u.salud, Some(None), "leído: el disco no informa");
    }
}
