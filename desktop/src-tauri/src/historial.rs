//! Persistent history of a few aggregated figures (free space, purgeable
//! space, swap…), so the panel and the web can draw what happened while
//! nobody was looking.
//!
//! One SQLite file in the app's config directory, in WAL mode so the Python
//! web server can read it while the app writes. The schema lives in
//! `historial.sql`, which the Python side loads too.
//!
//! - Samples are folded into 60 s buckets (min, max, sum, n) in memory and
//!   written once a minute in one transaction, by a thread of its own.
//! - Once an hour, 60 s buckets older than 48 h are merged into 600 s ones,
//!   and anything older than the retention (7, 30 or 90 days) goes.
//! - Where there are no buckets there are no points: a Mac asleep is a gap,
//!   never a zero.
//! - If the file cannot be opened, history is off for this session and says
//!   so; it never blocks the sampler.
//!
//! Only aggregated figures go in: no path, file name or app name.

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const ESQUEMA: &str = include_str!("historial.sql");
pub const VERSION_ESQUEMA: i64 = 1;
pub const FICHERO: &str = "historial.sqlite";

/// Bucket widths, in seconds.
pub const ANCHO_FINO: i64 = 60;
pub const ANCHO_GRUESO: i64 = 600;
/// Fine buckets older than this are merged into coarse ones.
pub const EDAD_COMPACTAR: i64 = 48 * 3600;
pub const DIAS_POSIBLES: [u32; 3] = [7, 30, 90];
pub const DIAS_POR_DEFECTO: u32 = 30;

const CADA_ESCRITURA: Duration = Duration::from_secs(60);
const CADA_MANTENIMIENTO: Duration = Duration::from_secs(3600);

/// The metrics stored. A closed list so a typo cannot open a new series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metrica {
    Libre,
    Purgable,
    Swap,
    Lectura,
    Escritura,
    Memoria,
    Presion,
    Cpu,
    /// Battery charge, 0–100. Never written on a Mac without a battery.
    Bateria,
    /// The CPU's temperature in °C, the bar's `$temp`.
    Temperatura,
    /// Network rates over every counted interface, bytes per second.
    Bajada,
    Subida,
}

impl Metrica {
    pub fn clave(self) -> &'static str {
        match self {
            Metrica::Libre => "libre",
            Metrica::Purgable => "purgable",
            Metrica::Swap => "swap",
            Metrica::Lectura => "lectura",
            Metrica::Escritura => "escritura",
            Metrica::Memoria => "memoria",
            Metrica::Presion => "presion",
            Metrica::Cpu => "cpu",
            Metrica::Bateria => "bateria",
            Metrica::Temperatura => "temperatura",
            Metrica::Bajada => "bajada",
            Metrica::Subida => "subida",
        }
    }
}

/// One point of a series: the bucket's start and its mean. `v: None` marks a
/// gap the chart must not bridge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Punto {
    pub t: i64,
    pub v: Option<f64>,
    pub minimo: f64,
    pub maximo: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub ts: i64,
    pub tipo: String,
    pub bytes: Option<i64>,
    pub detalle: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Cubo {
    minimo: f64,
    maximo: f64,
    suma: f64,
    n: i64,
}

impl Cubo {
    fn nuevo(v: f64) -> Self {
        Cubo {
            minimo: v,
            maximo: v,
            suma: v,
            n: 1,
        }
    }
    fn sumar(&mut self, v: f64) {
        self.minimo = self.minimo.min(v);
        self.maximo = self.maximo.max(v);
        self.suma += v;
        self.n += 1;
    }
}

pub fn inicio_cubo(ts: i64, ancho: i64) -> i64 {
    ts.div_euclid(ancho) * ancho
}

pub fn ahora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The database, without threads: every operation the writer and the readers
/// need, testable on an in-memory connection.
pub struct Base {
    con: Connection,
}

impl Base {
    pub fn abrir(ruta: &Path) -> rusqlite::Result<Self> {
        let con = Connection::open(ruta)?;
        con.pragma_update(None, "journal_mode", "WAL")?;
        con.pragma_update(None, "synchronous", "NORMAL")?;
        con.busy_timeout(Duration::from_secs(2))?;
        Self::preparar(con)
    }

    /// For the panel's charts: never writes, never migrates.
    pub fn abrir_lectura(ruta: &Path) -> rusqlite::Result<Self> {
        let con = Connection::open_with_flags(
            ruta,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        con.busy_timeout(Duration::from_secs(1))?;
        Ok(Base { con })
    }

    pub fn en_memoria() -> rusqlite::Result<Self> {
        Self::preparar(Connection::open_in_memory()?)
    }

    /// Creates or migrates the schema by `user_version`.
    fn preparar(con: Connection) -> rusqlite::Result<Self> {
        let version: i64 = con.pragma_query_value(None, "user_version", |f| f.get(0))?;
        if version > VERSION_ESQUEMA {
            // A newer app wrote this file: reading is fine, but writing with
            // an older schema could corrupt it.
            return Err(rusqlite::Error::InvalidQuery);
        }
        if version < VERSION_ESQUEMA {
            con.execute_batch(ESQUEMA)?;
            con.pragma_update(None, "user_version", VERSION_ESQUEMA)?;
        }
        Ok(Base { con })
    }

    pub fn version(&self) -> rusqlite::Result<i64> {
        self.con
            .pragma_query_value(None, "user_version", |f| f.get(0))
    }

    /// Adds fine buckets in one transaction, merging into what is there.
    fn escribir(&mut self, cubos: &HashMap<(Metrica, String, i64), Cubo>) -> rusqlite::Result<()> {
        if cubos.is_empty() {
            return Ok(());
        }
        let tx = self.con.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO serie (metrica, volumen, cubo, ancho, minimo, maximo, suma, n)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (metrica, volumen, ancho, cubo) DO UPDATE SET
                   minimo = min(minimo, excluded.minimo),
                   maximo = max(maximo, excluded.maximo),
                   suma = suma + excluded.suma,
                   n = n + excluded.n",
            )?;
            for ((m, vol, cubo), c) in cubos {
                st.execute(params![
                    m.clave(),
                    vol,
                    cubo,
                    ANCHO_FINO,
                    c.minimo,
                    c.maximo,
                    c.suma,
                    c.n
                ])?;
            }
        }
        tx.commit()
    }

    pub fn anotar_evento(&self, e: &Evento) -> rusqlite::Result<()> {
        self.con.execute(
            "INSERT INTO evento (ts, tipo, bytes, detalle) VALUES (?1, ?2, ?3, ?4)",
            params![e.ts, e.tipo, e.bytes, e.detalle],
        )?;
        Ok(())
    }

    /// Merges fine buckets older than 48 h into coarse ones, keeping min,
    /// max and mean (sum and n add up).
    pub fn compactar(&mut self, ahora: i64) -> rusqlite::Result<usize> {
        let limite = inicio_cubo(ahora - EDAD_COMPACTAR, ANCHO_GRUESO);
        let tx = self.con.transaction()?;
        tx.execute(
            "INSERT INTO serie (metrica, volumen, cubo, ancho, minimo, maximo, suma, n)
             SELECT metrica, volumen, (cubo / ?2) * ?2, ?2, min(minimo), max(maximo), sum(suma), sum(n)
             FROM serie WHERE ancho = ?3 AND cubo < ?1
             GROUP BY metrica, volumen, (cubo / ?2) * ?2
             ON CONFLICT (metrica, volumen, ancho, cubo) DO UPDATE SET
               minimo = min(minimo, excluded.minimo),
               maximo = max(maximo, excluded.maximo),
               suma = suma + excluded.suma,
               n = n + excluded.n",
            params![limite, ANCHO_GRUESO, ANCHO_FINO],
        )?;
        let borrados = tx.execute(
            "DELETE FROM serie WHERE ancho = ?2 AND cubo < ?1",
            params![limite, ANCHO_FINO],
        )?;
        tx.commit()?;
        Ok(borrados)
    }

    /// Drops everything older than the retention.
    pub fn podar(&self, ahora: i64, dias: u32) -> rusqlite::Result<()> {
        let limite = ahora - i64::from(dias) * 86_400;
        self.con
            .execute("DELETE FROM serie WHERE cubo < ?1", params![limite])?;
        self.con
            .execute("DELETE FROM evento WHERE ts < ?1", params![limite])?;
        Ok(())
    }

    pub fn borrar_todo(&self) -> rusqlite::Result<()> {
        self.con
            .execute_batch("DELETE FROM serie; DELETE FROM evento;")?;
        // Give the pages back: "delete history" should shrink the file.
        let _ = self.con.execute_batch("VACUUM;");
        Ok(())
    }

    /// The series between two instants, both widths, oldest first. Buckets
    /// that do not exist give no point.
    pub fn serie(
        &self,
        m: Metrica,
        volumen: &str,
        desde: i64,
        hasta: i64,
    ) -> rusqlite::Result<Vec<Punto>> {
        let mut st = self.con.prepare_cached(
            "SELECT cubo, minimo, maximo, suma, n FROM serie
             WHERE metrica = ?1 AND volumen = ?2 AND cubo >= ?3 AND cubo < ?4 AND n > 0
             ORDER BY cubo, ancho",
        )?;
        let filas = st.query_map(params![m.clave(), volumen, desde, hasta], |f| {
            let suma: f64 = f.get(3)?;
            let n: i64 = f.get(4)?;
            Ok(Punto {
                t: f.get(0)?,
                minimo: f.get(1)?,
                maximo: f.get(2)?,
                v: Some(suma / n as f64),
            })
        })?;
        filas.collect()
    }

    pub fn eventos(&self, tipo: &str, desde: i64, hasta: i64) -> rusqlite::Result<Vec<Evento>> {
        let mut st = self.con.prepare_cached(
            "SELECT ts, tipo, bytes, detalle FROM evento
             WHERE tipo = ?1 AND ts >= ?2 AND ts < ?3 ORDER BY ts",
        )?;
        let filas = st.query_map(params![tipo, desde, hasta], |f| {
            Ok(Evento {
                ts: f.get(0)?,
                tipo: f.get(1)?,
                bytes: f.get(2)?,
                detalle: f.get(3)?,
            })
        })?;
        filas.collect()
    }

    pub fn ultimo(&self, m: Metrica, volumen: &str) -> rusqlite::Result<Option<i64>> {
        self.con
            .query_row(
                "SELECT max(cubo) FROM serie WHERE metrica = ?1 AND volumen = ?2",
                params![m.clave(), volumen],
                |f| f.get::<_, Option<i64>>(0),
            )
            .optional()
            .map(Option::flatten)
    }
}

/// Inserts a `v: None` point wherever two neighbours are further apart than
/// `hueco` seconds, so a chart breaks the line instead of drawing a ramp
/// across a night the Mac slept.
pub fn con_huecos(puntos: &[Punto], hueco: i64) -> Vec<Punto> {
    let mut fuera = Vec::with_capacity(puntos.len());
    for (i, p) in puntos.iter().enumerate() {
        if i > 0 && p.t - puntos[i - 1].t > hueco {
            fuera.push(Punto {
                t: puntos[i - 1].t + 1,
                v: None,
                minimo: f64::NAN,
                maximo: f64::NAN,
            });
        }
        fuera.push(*p);
    }
    fuera
}

/// Regroups points into buckets of `ancho` seconds (mean of the means, the
/// widest min and max). Only buckets with points come out.
pub fn agrupar(puntos: &[Punto], ancho: i64) -> Vec<Punto> {
    let mut fuera: Vec<(Punto, usize)> = Vec::new();
    for p in puntos {
        let Some(v) = p.v else { continue };
        let t = inicio_cubo(p.t, ancho);
        match fuera.last_mut() {
            Some((q, n)) if q.t == t => {
                q.v = Some(q.v.unwrap_or(0.0) + v);
                q.minimo = q.minimo.min(p.minimo);
                q.maximo = q.maximo.max(p.maximo);
                *n += 1;
            }
            _ => fuera.push((
                Punto {
                    t,
                    v: Some(v),
                    minimo: p.minimo,
                    maximo: p.maximo,
                },
                1,
            )),
        }
    }
    fuera
        .into_iter()
        .map(|(mut p, n)| {
            p.v = p.v.map(|s| s / n as f64);
            p
        })
        .collect()
}

/// Thins a series to at most `n` points by averaging neighbours, keeping
/// gaps as gaps. The panel's chart has room for about a hundred.
pub fn reducir(puntos: &[Punto], n: usize) -> Vec<Punto> {
    if n == 0 || puntos.len() <= n {
        return puntos.to_vec();
    }
    let paso = puntos.len().div_ceil(n);
    puntos
        .chunks(paso)
        .map(|trozo| {
            let llenos: Vec<f64> = trozo.iter().filter_map(|p| p.v).collect();
            let v = if llenos.len() < trozo.len() {
                // A gap inside the chunk stays a gap: averaging across it
                // would draw a value nobody measured.
                None
            } else {
                Some(llenos.iter().sum::<f64>() / llenos.len() as f64)
            };
            Punto {
                t: trozo[0].t,
                v,
                minimo: trozo.iter().map(|p| p.minimo).fold(f64::INFINITY, f64::min),
                maximo: trozo
                    .iter()
                    .map(|p| p.maximo)
                    .fold(f64::NEG_INFINITY, f64::max),
            }
        })
        .collect()
}

enum Orden {
    Valor(Metrica, String, i64, f64),
    Evento(Evento),
    Retencion(u32),
    Borrar,
}

/// The writer thread's handle. Cheap to share; every call is a channel
/// send, so the sampler never waits on the disk.
pub struct Historial {
    tx: Mutex<Option<Sender<Orden>>>,
    activo: AtomicBool,
    roto: Arc<AtomicBool>,
    ruta: PathBuf,
}

impl Historial {
    /// Starts the writer on `dir/historial.sqlite`. If the file cannot be
    /// opened the handle still works: `roto()` says so and every call is a
    /// no-op.
    pub fn arrancar(dir: &Path, activo: bool, dias: u32) -> Self {
        let ruta = dir.join(FICHERO);
        let roto = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<Orden>();
        let ruta_hilo = ruta.clone();
        let roto_hilo = Arc::clone(&roto);
        let dir = dir.to_path_buf();
        let lanzado = std::thread::Builder::new()
            .name("historial".into())
            .spawn(move || {
                let base = std::fs::create_dir_all(&dir)
                    .map_err(|_| rusqlite::Error::InvalidPath(dir.clone()))
                    .and_then(|_| Base::abrir(&ruta_hilo));
                let Ok(mut base) = base else {
                    roto_hilo.store(true, Ordering::Relaxed);
                    // Drain so senders never pile up memory.
                    for _ in rx {}
                    return;
                };
                escritor(&mut base, rx, dias, &roto_hilo);
            });
        if lanzado.is_err() {
            roto.store(true, Ordering::Relaxed);
        }
        Historial {
            tx: Mutex::new(Some(tx)),
            activo: AtomicBool::new(activo),
            roto,
            ruta,
        }
    }

    /// A handle with no file behind it, for when the app has no config
    /// directory: every call is a no-op and `roto()` says so.
    pub fn apagado() -> Self {
        Historial {
            tx: Mutex::new(None),
            activo: AtomicBool::new(false),
            roto: Arc::new(AtomicBool::new(true)),
            ruta: PathBuf::new(),
        }
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    pub fn roto(&self) -> bool {
        self.roto.load(Ordering::Relaxed)
    }

    pub fn activo(&self) -> bool {
        self.activo.load(Ordering::Relaxed)
    }

    pub fn poner_activo(&self, si: bool) {
        self.activo.store(si, Ordering::Relaxed);
    }

    fn enviar(&self, o: Orden) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            let _ = tx.send(o);
        }
    }

    pub fn anotar(&self, m: Metrica, volumen: &str, valor: f64) {
        if self.activo() && valor.is_finite() {
            self.enviar(Orden::Valor(m, volumen.to_string(), ahora(), valor));
        }
    }

    /// A measured cleanup or a warning, to mark on the chart. `detalle` is a
    /// rule id or a short label, never a path.
    pub fn evento(&self, tipo: &str, bytes: Option<i64>, detalle: Option<&str>) {
        if self.activo() {
            self.enviar(Orden::Evento(Evento {
                ts: ahora(),
                tipo: tipo.to_string(),
                bytes,
                detalle: detalle.map(str::to_string),
            }));
        }
    }

    pub fn poner_retencion(&self, dias: u32) {
        self.enviar(Orden::Retencion(dias));
    }

    /// Empties the file; recording carries on.
    pub fn borrar(&self) {
        self.enviar(Orden::Borrar);
    }

    /// A read-only connection for the charts, or None while history is off
    /// or broken.
    pub fn lector(&self) -> Option<Base> {
        if self.roto() {
            return None;
        }
        Base::abrir_lectura(&self.ruta).ok()
    }
}

fn escritor(base: &mut Base, rx: mpsc::Receiver<Orden>, mut dias: u32, roto: &AtomicBool) {
    let mut pendientes: HashMap<(Metrica, String, i64), Cubo> = HashMap::new();
    let mut proxima_escritura = Instant::now() + CADA_ESCRITURA;
    // Maintain once at start: the app may have been closed for days.
    let mut proximo_mantenimiento = Instant::now();
    let mut fallos = 0u32;
    loop {
        let ahora_i = Instant::now();
        let espera = proxima_escritura
            .min(proximo_mantenimiento)
            .saturating_duration_since(ahora_i);
        let mut fin = false;
        match rx.recv_timeout(espera) {
            Ok(Orden::Valor(m, vol, ts, v)) => {
                pendientes
                    .entry((m, vol, inicio_cubo(ts, ANCHO_FINO)))
                    .and_modify(|c| c.sumar(v))
                    .or_insert_with(|| Cubo::nuevo(v));
            }
            Ok(Orden::Evento(e)) => {
                let _ = base.anotar_evento(&e);
            }
            Ok(Orden::Retencion(d)) => {
                dias = d;
                proximo_mantenimiento = Instant::now();
            }
            Ok(Orden::Borrar) => {
                pendientes.clear();
                let _ = base.borrar_todo();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => fin = true,
        }
        let ahora_i = Instant::now();
        if fin || ahora_i >= proxima_escritura {
            match base.escribir(&pendientes) {
                Ok(()) => {
                    pendientes.clear();
                    fallos = 0;
                }
                Err(_) => {
                    fallos += 1;
                    // A full disk or a locked file: keep the buckets a few
                    // minutes, then give up rather than grow without bound.
                    if fallos >= 5 {
                        pendientes.clear();
                        roto.store(true, Ordering::Relaxed);
                    }
                }
            }
            proxima_escritura = ahora_i + CADA_ESCRITURA;
        }
        if !fin && ahora_i >= proximo_mantenimiento {
            let t = ahora();
            let _ = base.compactar(t);
            let _ = base.podar(t, dias);
            proximo_mantenimiento = ahora_i + CADA_MANTENIMIENTO;
        }
        if fin {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valores(base: &mut Base, m: Metrica, vs: &[(i64, f64)]) {
        let mut cubos = HashMap::new();
        for (ts, v) in vs {
            cubos
                .entry((m, String::new(), inicio_cubo(*ts, ANCHO_FINO)))
                .and_modify(|c: &mut Cubo| c.sumar(*v))
                .or_insert_with(|| Cubo::nuevo(*v));
        }
        base.escribir(&cubos).unwrap();
    }

    const T0: i64 = 1_800_000_000; // a multiple of 600

    #[test]
    fn el_esquema_crea_la_version() {
        let b = Base::en_memoria().unwrap();
        assert_eq!(b.version().unwrap(), VERSION_ESQUEMA);
    }

    #[test]
    fn agrega_minimo_maximo_y_media_en_el_cubo() {
        let mut b = Base::en_memoria().unwrap();
        valores(
            &mut b,
            Metrica::Libre,
            &[(T0, 10.0), (T0 + 5, 30.0), (T0 + 59, 20.0)],
        );
        let s = b.serie(Metrica::Libre, "", T0, T0 + 600).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].t, T0);
        assert_eq!(s[0].v, Some(20.0));
        assert_eq!((s[0].minimo, s[0].maximo), (10.0, 30.0));
    }

    #[test]
    fn dos_escrituras_al_mismo_cubo_se_suman() {
        let mut b = Base::en_memoria().unwrap();
        valores(&mut b, Metrica::Libre, &[(T0, 10.0)]);
        valores(&mut b, Metrica::Libre, &[(T0 + 30, 30.0)]);
        let s = b.serie(Metrica::Libre, "", T0, T0 + 60).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].v, Some(20.0));
    }

    #[test]
    fn cambia_de_cubo_al_cruzar_el_minuto() {
        let mut b = Base::en_memoria().unwrap();
        valores(&mut b, Metrica::Swap, &[(T0 + 59, 1.0), (T0 + 60, 2.0)]);
        let s = b.serie(Metrica::Swap, "", T0, T0 + 600).unwrap();
        assert_eq!(s.iter().map(|p| p.t).collect::<Vec<_>>(), vec![T0, T0 + 60]);
    }

    #[test]
    fn las_metricas_y_los_volumenes_no_se_mezclan() {
        let mut b = Base::en_memoria().unwrap();
        valores(&mut b, Metrica::Libre, &[(T0, 1.0)]);
        valores(&mut b, Metrica::Purgable, &[(T0, 2.0)]);
        assert_eq!(
            b.serie(Metrica::Libre, "", T0, T0 + 60).unwrap()[0].v,
            Some(1.0)
        );
        assert!(b
            .serie(Metrica::Libre, "otro", T0, T0 + 60)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn compactar_conserva_minimo_maximo_y_media() {
        let mut b = Base::en_memoria().unwrap();
        // Ten fine buckets in one coarse bucket, three days ago.
        let viejo = T0 - 3 * 86_400;
        let vs: Vec<(i64, f64)> = (0..10).map(|i| (viejo + i * 60, i as f64)).collect();
        valores(&mut b, Metrica::Libre, &vs);
        // And one recent bucket that must stay fine.
        valores(&mut b, Metrica::Libre, &[(T0, 100.0)]);
        let borrados = b.compactar(T0).unwrap();
        assert_eq!(borrados, 10);
        let s = b.serie(Metrica::Libre, "", viejo, viejo + 600).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].v, Some(4.5));
        assert_eq!((s[0].minimo, s[0].maximo), (0.0, 9.0));
        assert_eq!(b.serie(Metrica::Libre, "", T0, T0 + 60).unwrap().len(), 1);
        // Compacting twice changes nothing.
        assert_eq!(b.compactar(T0).unwrap(), 0);
        assert_eq!(
            b.serie(Metrica::Libre, "", viejo, viejo + 600).unwrap()[0].v,
            Some(4.5)
        );
    }

    #[test]
    fn podar_quita_lo_anterior_a_la_retencion() {
        let mut b = Base::en_memoria().unwrap();
        valores(
            &mut b,
            Metrica::Libre,
            &[(T0 - 8 * 86_400, 1.0), (T0 - 86_400, 2.0)],
        );
        b.anotar_evento(&Evento {
            ts: T0 - 8 * 86_400,
            tipo: "limpieza".into(),
            bytes: Some(1),
            detalle: None,
        })
        .unwrap();
        b.podar(T0, 7).unwrap();
        let s = b.serie(Metrica::Libre, "", 0, T0 + 1).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].v, Some(2.0));
        assert!(b.eventos("limpieza", 0, T0).unwrap().is_empty());
    }

    #[test]
    fn un_reposo_es_un_hueco_y_no_un_cero() {
        let mut b = Base::en_memoria().unwrap();
        // Awake for two minutes, asleep for eight hours, awake again.
        let despierta = T0 + 8 * 3600;
        valores(
            &mut b,
            Metrica::Libre,
            &[(T0, 5.0), (T0 + 60, 5.0), (despierta, 4.0)],
        );
        let s = b.serie(Metrica::Libre, "", T0, despierta + 60).unwrap();
        assert_eq!(s.len(), 3, "no invented points");
        assert!(s.iter().all(|p| p.v != Some(0.0)));
        let h = con_huecos(&s, 3 * ANCHO_FINO);
        assert_eq!(h.len(), 4);
        assert_eq!(h[2].v, None, "the night is a gap");
        assert_eq!(h[3].v, Some(4.0));
    }

    #[test]
    fn agrupar_en_cubos_de_diez_minutos() {
        let p = |t: i64, v: f64| Punto {
            t,
            v: Some(v),
            minimo: v,
            maximo: v,
        };
        let s = vec![p(T0, 1.0), p(T0 + 60, 3.0), p(T0 + 600, 10.0)];
        let g = agrupar(&s, ANCHO_GRUESO);
        assert_eq!(g.len(), 2);
        assert_eq!(
            (g[0].t, g[0].v, g[0].minimo, g[0].maximo),
            (T0, Some(2.0), 1.0, 3.0)
        );
        assert_eq!((g[1].t, g[1].v), (T0 + 600, Some(10.0)));
    }

    #[test]
    fn reducir_respeta_los_huecos() {
        let p = |t: i64, v: Option<f64>| Punto {
            t,
            v,
            minimo: 0.0,
            maximo: 1.0,
        };
        let s = vec![
            p(0, Some(1.0)),
            p(60, Some(3.0)),
            p(120, None),
            p(180, Some(5.0)),
        ];
        let r = reducir(&s, 2);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].v, Some(2.0));
        assert_eq!(r[1].v, None);
        assert_eq!(reducir(&s, 10), s);
    }

    #[test]
    fn borrar_vacia_y_se_puede_seguir_grabando() {
        let mut b = Base::en_memoria().unwrap();
        valores(&mut b, Metrica::Libre, &[(T0, 1.0)]);
        b.borrar_todo().unwrap();
        assert!(b.serie(Metrica::Libre, "", 0, i64::MAX).unwrap().is_empty());
        valores(&mut b, Metrica::Libre, &[(T0 + 60, 2.0)]);
        assert_eq!(b.serie(Metrica::Libre, "", 0, i64::MAX).unwrap().len(), 1);
    }

    #[test]
    fn eventos_se_leen_por_tipo_y_rango() {
        let b = Base::en_memoria().unwrap();
        for (ts, tipo) in [(T0, "limpieza"), (T0 + 1, "aviso"), (T0 + 2, "limpieza")] {
            b.anotar_evento(&Evento {
                ts,
                tipo: tipo.into(),
                bytes: Some(ts - T0),
                detalle: None,
            })
            .unwrap();
        }
        let e = b.eventos("limpieza", T0, T0 + 10).unwrap();
        assert_eq!(
            e.iter().map(|e| e.bytes).collect::<Vec<_>>(),
            vec![Some(0), Some(2)]
        );
    }

    fn dir_temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("historial-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn un_fichero_de_una_version_futura_no_se_toca() {
        let d = dir_temporal("futura");
        let ruta = d.join(FICHERO);
        {
            let c = Connection::open(&ruta).unwrap();
            c.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(Base::abrir(&ruta).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn una_version_cero_se_migra() {
        let d = dir_temporal("migra");
        let ruta = d.join(FICHERO);
        drop(Connection::open(&ruta).unwrap());
        let b = Base::abrir(&ruta).unwrap();
        assert_eq!(b.version().unwrap(), VERSION_ESQUEMA);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn las_metricas_nuevas_caben_en_un_fichero_de_antes_sin_tocar_lo_grabado() {
        // A file recorded by the previous build: version 1, free space only.
        let d = dir_temporal("nuevas");
        let ruta = d.join(FICHERO);
        {
            let mut b = Base::abrir(&ruta).unwrap();
            valores(&mut b, Metrica::Libre, &[(T0, 10.0), (T0 + 60, 20.0)]);
        }
        let mut b = Base::abrir(&ruta).unwrap();
        assert_eq!(b.version().unwrap(), 1, "no schema change, no migration");
        valores(&mut b, Metrica::Bateria, &[(T0 + 120, 80.0)]);
        valores(
            &mut b,
            Metrica::Temperatura,
            &[(T0 + 120, 45.0), (T0 + 130, 47.0)],
        );
        valores(&mut b, Metrica::Bajada, &[(T0 + 120, 1e6)]);
        valores(&mut b, Metrica::Subida, &[(T0 + 120, 2e5)]);
        let libre = b.serie(Metrica::Libre, "", T0, T0 + 600).unwrap();
        assert_eq!(
            libre.iter().map(|p| p.v).collect::<Vec<_>>(),
            vec![Some(10.0), Some(20.0)]
        );
        let temp = b.serie(Metrica::Temperatura, "", T0, T0 + 600).unwrap();
        assert_eq!(temp.len(), 1);
        assert_eq!(temp[0].v, Some(46.0));
        assert_eq!((temp[0].minimo, temp[0].maximo), (45.0, 47.0));
        for m in [Metrica::Bateria, Metrica::Bajada, Metrica::Subida] {
            assert_eq!(b.serie(m, "", T0, T0 + 600).unwrap().len(), 1, "{m:?}");
        }
        let claves: std::collections::HashSet<_> = [
            Metrica::Libre,
            Metrica::Purgable,
            Metrica::Swap,
            Metrica::Lectura,
            Metrica::Escritura,
            Metrica::Memoria,
            Metrica::Presion,
            Metrica::Cpu,
            Metrica::Bateria,
            Metrica::Temperatura,
            Metrica::Bajada,
            Metrica::Subida,
        ]
        .iter()
        .map(|m| m.clave())
        .collect();
        assert_eq!(claves.len(), 12, "every metric has its own key");
        drop(b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn un_lector_en_wal_no_bloquea_al_escritor() {
        let d = dir_temporal("wal");
        let ruta = d.join(FICHERO);
        let mut w = Base::abrir(&ruta).unwrap();
        valores(&mut w, Metrica::Libre, &[(T0, 1.0)]);
        let r = Base::abrir_lectura(&ruta).unwrap();
        // Hold a read transaction open across a write.
        r.con.execute_batch("BEGIN").unwrap();
        assert_eq!(r.serie(Metrica::Libre, "", 0, i64::MAX).unwrap().len(), 1);
        let t = Instant::now();
        valores(&mut w, Metrica::Libre, &[(T0 + 60, 2.0)]);
        assert!(
            t.elapsed() < Duration::from_millis(500),
            "the write waited on the reader"
        );
        // The reader still sees its snapshot until it ends the transaction.
        assert_eq!(r.serie(Metrica::Libre, "", 0, i64::MAX).unwrap().len(), 1);
        r.con.execute_batch("COMMIT").unwrap();
        assert_eq!(r.serie(Metrica::Libre, "", 0, i64::MAX).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn el_hilo_escribe_al_cerrarse_y_un_directorio_imposible_no_rompe() {
        let d = dir_temporal("hilo");
        {
            let h = Historial::arrancar(&d, true, 30);
            h.anotar(Metrica::Libre, "", 7.0);
            h.evento("limpieza", Some(10), Some("caches"));
            // Dropping the handle closes the channel; the thread flushes.
        }
        let mut ok = false;
        for _ in 0..50 {
            if let Ok(b) = Base::abrir_lectura(&d.join(FICHERO)) {
                if b.serie(Metrica::Libre, "", 0, i64::MAX)
                    .map(|s| s.len())
                    .unwrap_or(0)
                    == 1
                {
                    ok = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(ok, "the last minute is written when the app quits");
        let _ = std::fs::remove_dir_all(&d);

        let imposible = Path::new("/dev/null/no-existe");
        let h = Historial::arrancar(imposible, true, 30);
        h.anotar(Metrica::Libre, "", 1.0);
        for _ in 0..50 {
            if h.roto() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(h.roto());
        assert!(h.lector().is_none());
    }

    #[test]
    fn apagado_no_graba() {
        let d = dir_temporal("apagado");
        {
            let h = Historial::arrancar(&d, false, 30);
            h.anotar(Metrica::Libre, "", 7.0);
        }
        std::thread::sleep(Duration::from_millis(100));
        let n = Base::abrir_lectura(&d.join(FICHERO))
            .and_then(|b| b.serie(Metrica::Libre, "", 0, i64::MAX))
            .map(|s| s.len())
            .unwrap_or(0);
        assert_eq!(n, 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
