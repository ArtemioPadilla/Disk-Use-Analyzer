//! What the panel shows, built from what the app already measured.
//!
//! `EstadoPanel` mirrors `web/src/panel/tipos.ts` field by field; a test
//! compares the shape of an example against the frontend's fixture
//! (`web/src/panel/fixtures/estado.json`), so neither side can change alone.
//!
//! Two rules hold here and are tested:
//! - nothing carries a path or a shell command: the panel gets figures, texts
//!   and opaque menu ids;
//! - what could not be measured is `null`, never zero.

use serde::Serialize;

use crate::ajustes::{Colores, Rgb};
use crate::categorias::{self, Categoria, Reparto};
use crate::disk::DiskUsage;
use crate::estado::{self, Estado};
use crate::muestreo::{Pestana, Ultimas};
use crate::smart::{self, Salud};
use crate::textos::t;
use crate::vista::{self, AccionVista, FilaVista, Foto};

pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    Ok,
    Aviso,
    Critico,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccionPanel {
    pub id: String,
    pub titulo: String,
    pub detalle: Option<String>,
    pub bytes: Option<u64>,
    pub consecuencia: Option<String>,
    pub admin: bool,
    pub habilitada: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum FilaPanel {
    Texto { texto: String },
    Accion { accion: AccionPanel },
    Separador,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoriaPanel {
    pub id: &'static str,
    pub nombre: &'static str,
    pub bytes: Option<u64>,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiscoPanel {
    pub total: u64,
    pub libre: u64,
    pub purgable: u64,
    pub usado: u64,
    pub porcentaje: f64,
    pub estado: Nivel,
    pub categorias: Vec<CategoriaPanel>,
    pub dias_hasta_lleno: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GrupoPanel {
    pub id: String,
    pub titulo: String,
    pub resumen: Option<String>,
    pub color: Option<String>,
    pub filas: Vec<FilaPanel>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    Inactivo,
    Analizando,
    Limpiando,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnalisisPanel {
    pub modo: Modo,
    pub titulo: String,
    pub detalle: Option<String>,
    pub fraccion: Option<f64>,
    pub acciones: Vec<AccionPanel>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwapPanel {
    pub bytes: Option<u64>,
    pub texto: String,
    pub filas: Vec<FilaPanel>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoVolumen {
    Arranque,
    Interno,
    Externo,
    Red,
    Imagen,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VolumenPanel {
    pub id: String,
    pub nombre: String,
    pub tipo: TipoVolumen,
    pub fs: String,
    pub total: u64,
    pub libre: u64,
    pub cifrado: Option<bool>,
    pub protocolo: Option<String>,
    pub modelo: Option<String>,
    pub disco: Option<String>,
    pub sin_respuesta: bool,
    pub acciones: Vec<AccionPanel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tasa {
    pub lectura: f64,
    pub escritura: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiscoFisicoPanel {
    pub id: String,
    pub nombre: String,
    pub volumenes: Vec<String>,
    pub actual: Option<Tasa>,
    pub serie: Vec<Option<Tasa>>,
    pub leidos_total: u64,
    pub escritos_total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppUso {
    pub id: String,
    pub nombre: String,
    pub lectura: f64,
    pub escritura: f64,
    pub ver: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActividadPanel {
    pub actual: Option<Tasa>,
    pub serie: Vec<Option<Tasa>>,
    pub discos: Vec<DiscoFisicoPanel>,
    pub apps: Option<Vec<AppUso>>,
    pub apps_incompletas: bool,
    pub monitor: Option<String>,
}

pub use crate::smart::Veredicto;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SaludPanel {
    pub disponible: bool,
    pub nombre: Option<String>,
    pub vida_restante: Option<u8>,
    pub veredicto: Option<Veredicto>,
    pub escrito: Option<u64>,
    pub leido: Option<u64>,
    pub temperatura_c: Option<i16>,
    pub horas: Option<u64>,
    pub ciclos: Option<u64>,
    pub apagados_inesperados: Option<u64>,
    pub errores_de_medio: Option<u64>,
    pub repuesto: Option<u8>,
    pub umbral_repuesto: Option<u8>,
    pub avisos: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Punto {
    pub t: i64,
    pub v: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MarcaLimpieza {
    pub t: i64,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistorialPanel {
    pub libre: Vec<Punto>,
    pub purgable: Vec<Punto>,
    pub limpiezas: Vec<MarcaLimpieza>,
    pub proyeccion: Option<Vec<Punto>>,
    pub ver: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppMemoria {
    pub id: String,
    pub nombre: String,
    pub bytes: u64,
    pub cerrar: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Presion {
    Normal,
    Aviso,
    Critica,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistorialMemoria {
    pub memoria: Vec<Punto>,
    pub swap: Vec<Punto>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoriaPanel {
    pub total: u64,
    pub app: u64,
    pub wired: u64,
    pub comprimida: u64,
    pub cache: u64,
    pub libre: u64,
    pub usada: u64,
    pub presion: Option<Presion>,
    pub swap: Option<u64>,
    pub apps: Option<Vec<AppMemoria>>,
    pub historial: Option<HistorialMemoria>,
    pub monitor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppCpu {
    pub id: String,
    pub nombre: String,
    pub porcentaje: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CpuPanel {
    pub total: f64,
    pub carga: [f64; 3],
    pub nucleos: u32,
    pub serie: Vec<Option<f64>>,
    pub apps: Option<Vec<AppCpu>>,
    pub historial: Option<Vec<Punto>>,
    pub monitor: Option<String>,
    /// S6: the GPU section, `None` until read or on a Mac without one.
    pub gpu: Option<GpuPanel>,
}

/// S6: one GPU. `id` is opaque (a React key); `nombre` is the model, `None`
/// when the registry did not say.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GpuFilaPanel {
    pub id: String,
    pub nombre: Option<String>,
    pub uso: Option<f64>,
    pub renderizado: Option<f64>,
    pub teselado: Option<f64>,
    pub serie: Vec<Option<f64>>,
}

/// S6: the GPUs and, on Apple Silicon, the GPU's and Neural Engine's watts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GpuPanel {
    pub gpus: Vec<GpuFilaPanel>,
    pub vatios_gpu: Option<f64>,
    pub vatios_ane: Option<f64>,
}

pub use crate::sensores::Grupo as GrupoTemperatura;

/// S5: a group of temperature sensors: average, hottest, how many.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TemperaturaPanel {
    pub grupo: GrupoTemperatura,
    pub celsius: f64,
    pub maxima: f64,
    pub sensores: u32,
}

/// S5: a fan, 1-based. Figures in rpm, `None` where the SMC did not say.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VentiladorPanel {
    pub numero: u32,
    pub rpm: Option<f64>,
    pub minimo: Option<f64>,
    pub maximo: Option<f64>,
}

/// S5: the Sistema tab's temperatures and fans. Both empty: this Mac
/// reports neither.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SensoresPanel {
    pub temperaturas: Vec<TemperaturaPanel>,
    pub ventiladores: Vec<VentiladorPanel>,
}

pub use crate::bateria::{Alimentacion, Condicion};

/// The battery section of the Sistema tab (S4). Absent on a Mac without one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BateriaPanel {
    pub porcentaje: Option<f64>,
    pub alimentacion: Option<Alimentacion>,
    /// To empty on battery, to full while charging; `null` while macOS
    /// estimates.
    pub minutos: Option<u32>,
    pub ciclos: Option<u32>,
    /// mAh.
    pub capacidad_diseno: Option<u32>,
    pub capacidad_maxima: Option<u32>,
    /// Maximum over design capacity, percent, at most 100.
    pub salud: Option<f64>,
    pub temperatura_c: Option<f64>,
    pub adaptador_w: Option<u32>,
    pub condicion: Option<Condicion>,
}

/// A device with a battery, in the Sistema tab (S7). Headphones give left,
/// right and case; the rest `bateria`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DispositivoBt {
    pub nombre: String,
    pub bateria: Option<u8>,
    pub izquierda: Option<u8>,
    pub derecha: Option<u8>,
    pub estuche: Option<u8>,
}

/// Bytes per second received and sent (S3).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct TasaRed {
    pub bajada: f64,
    pub subida: f64,
}

impl std::ops::AddAssign for TasaRed {
    fn add_assign(&mut self, o: TasaRed) {
        self.bajada += o.bajada;
        self.subida += o.subida;
    }
}

/// What kind of link an interface is. `Otra`: anything else, or not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoInterfaz {
    Wifi,
    Ethernet,
    Otra,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InterfazPanel {
    /// Its BSD name ("en0"), which is no path.
    pub id: String,
    /// The name System Settings gives it ("Wi-Fi"), or the BSD name.
    pub nombre: String,
    pub tipo: TipoInterfaz,
    pub principal: bool,
    pub actual: Option<TasaRed>,
    pub bajados_total: u64,
    pub subidos_total: u64,
}

/// The interface the Mac reaches the internet through.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConexionPanel {
    pub interfaz: String,
    pub nombre: String,
    pub tipo: TipoInterfaz,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub router: Option<String>,
}

/// The Wi-Fi network's name, when the setting is on. `nombre` null and
/// `sin_permiso` false: not on a Wi-Fi network.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SsidPanel {
    pub nombre: Option<String>,
    pub sin_permiso: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppRed {
    pub id: String,
    pub nombre: String,
    pub bajada: f64,
    pub subida: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RedPanel {
    pub actual: Option<TasaRed>,
    pub serie: Vec<Option<TasaRed>>,
    pub interfaces: Vec<InterfazPanel>,
    /// None: not connected, or not read yet.
    pub conexion: Option<ConexionPanel>,
    pub latencia_ms: Option<f64>,
    /// Only with Ajustes › Red › IP pública on.
    pub ip_publica: Option<String>,
    pub ip_publica_activa: bool,
    /// Only with Ajustes › Red › nombre de la red Wi-Fi on.
    pub ssid: Option<SsidPanel>,
    pub apps: Option<Vec<AppRed>>,
    pub monitor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PiePanel {
    pub analizador: Option<String>,
    pub avisos: Option<String>,
    pub version: String,
    pub actualizacion: Option<AccionPanel>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Actualizaciones {
    pub activar: String,
    pub desactivar: String,
    pub activas: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preset {
    pub id: String,
    pub titulo: String,
    pub descripcion: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimeraVezPanel {
    pub acceso_total: bool,
    pub abrir_acceso_total: String,
    pub notificaciones: String,
    pub actualizaciones: Actualizaciones,
    pub presets: Vec<Preset>,
    pub terminar: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EstadoPanel {
    pub version: u32,
    /// "es" or "en": the language the panel writes its own texts in.
    pub idioma: String,
    pub pestanas: Vec<Pestana>,
    pub pausado: bool,
    pub disco: DiscoPanel,
    pub grupos: Vec<GrupoPanel>,
    pub liberar_seguro: Option<AccionPanel>,
    pub desglose: Vec<String>,
    pub swap: SwapPanel,
    pub analisis: AnalisisPanel,
    pub volumenes: Option<Vec<VolumenPanel>>,
    pub actividad: Option<ActividadPanel>,
    pub salud: Option<SaludPanel>,
    pub historial: Option<HistorialPanel>,
    pub memoria: Option<MemoriaPanel>,
    pub cpu: Option<CpuPanel>,
    pub bateria: Option<BateriaPanel>,
    /// `null` until read; an empty list when no device reports a battery.
    pub bluetooth: Option<Vec<DispositivoBt>>,
    pub red: Option<RedPanel>,
    pub sensores: Option<SensoresPanel>,
    pub pie: PiePanel,
    pub primera_vez: Option<PrimeraVezPanel>,
}

/// The sections later stories add, measured elsewhere and passed in whole.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    pub dias_hasta_lleno: Option<f64>,
    pub volumenes: Option<Vec<VolumenPanel>>,
    pub actividad: Option<ActividadPanel>,
    pub salud: Option<SaludPanel>,
    pub historial: Option<HistorialPanel>,
    pub memoria: Option<MemoriaPanel>,
    pub cpu: Option<CpuPanel>,
    pub bateria: Option<BateriaPanel>,
    pub bluetooth: Option<Vec<DispositivoBt>>,
    pub red: Option<RedPanel>,
    pub sensores: Option<SensoresPanel>,
    pub primera_vez: Option<PrimeraVezPanel>,
    pub actualizacion: Option<AccionPanel>,
    /// Menu id of the analyzer's alert rules page (B4).
    pub avisos: Option<String>,
}

/// Everything `construir` reads.
pub struct Entrada<'a> {
    pub ultimas: &'a Ultimas,
    pub reparto: &'a Reparto,
    pub reparto_medido: bool,
    pub colores: &'a Colores,
    pub foto: &'a Foto,
    pub version_app: &'a str,
    /// The UI language ("es" | "en"); anything else is sent as "es".
    pub idioma: String,
    pub pausado: bool,
    pub pestanas: Vec<Pestana>,
    pub extras: Extras,
}

/// The two languages the panel knows: "en" stays "en", anything else is "es".
pub fn idioma_panel(idioma: &str) -> String {
    if idioma == "en" { "en" } else { "es" }.to_string()
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn color_de(c: Categoria, colores: &Colores) -> Rgb {
    match c {
        Categoria::Docker => colores.docker,
        Categoria::Caches => colores.caches,
        Categoria::Tuyo => colores.tuyo,
        Categoria::Resto => colores.resto,
    }
}

pub fn clave(c: Categoria) -> &'static str {
    match c {
        Categoria::Docker => "docker",
        Categoria::Caches => "caches",
        Categoria::Tuyo => "tuyo",
        Categoria::Resto => "resto",
    }
}

pub(crate) fn accion_panel(a: &AccionVista) -> AccionPanel {
    AccionPanel {
        id: vista::opaco(&a.id),
        titulo: a.titulo.clone(),
        detalle: a.detalle.clone(),
        bytes: a.bytes,
        consecuencia: a.consecuencia.clone(),
        admin: a.admin,
        habilitada: a.habilitada,
    }
}

fn filas_panel(filas: &[FilaVista]) -> Vec<FilaPanel> {
    filas
        .iter()
        .map(|f| match f {
            FilaVista::Texto(t) => FilaPanel::Texto { texto: t.clone() },
            FilaVista::Accion(a) => FilaPanel::Accion {
                accion: accion_panel(a),
            },
            FilaVista::Separador => FilaPanel::Separador,
        })
        .collect()
}

fn acciones_de(filas: &[FilaVista]) -> Vec<AccionPanel> {
    filas
        .iter()
        .filter_map(|f| match f {
            FilaVista::Accion(a) => Some(accion_panel(a)),
            _ => None,
        })
        .collect()
}

fn categorias_panel(e: &Entrada, uso: Option<&DiskUsage>) -> Vec<CategoriaPanel> {
    Categoria::TODAS
        .iter()
        .map(|&c| {
            let bytes = match (uso, e.reparto_medido) {
                (Some(u), true) => match c {
                    Categoria::Docker if e.reparto.docker.is_none() => None,
                    Categoria::Tuyo if e.reparto.tuyo.is_none() => None,
                    _ => Some(categorias::bytes_de(c, u, e.reparto)),
                },
                _ => None,
            };
            CategoriaPanel {
                id: clave(c),
                nombre: c.nombre(),
                bytes,
                color: hex(color_de(c, e.colores)),
            }
        })
        .collect()
}

const ORDEN_GRUPOS: [&str; 7] = [
    "docker",
    "caches",
    "tuyo",
    "resto",
    vista::grupo::PROYECTOS,
    vista::grupo::WORKTREES,
    vista::grupo::AMBIENTES,
];

pub fn construir(e: Entrada) -> EstadoPanel {
    let uso = e.ultimas.disco.as_ref();
    let disco = match uso {
        Some(u) => DiscoPanel {
            total: u.total,
            libre: u.available,
            purgable: u.purgeable,
            usado: u.used,
            porcentaje: u.percent,
            estado: match estado::classify(*u) {
                Estado::Ok => Nivel::Ok,
                Estado::Aviso => Nivel::Aviso,
                Estado::Critico => Nivel::Critico,
            },
            categorias: categorias_panel(&e, Some(u)),
            dias_hasta_lleno: e.extras.dias_hasta_lleno,
        },
        None => DiscoPanel {
            total: 0,
            libre: 0,
            purgable: 0,
            usado: 0,
            porcentaje: 0.0,
            estado: Nivel::Ok,
            categorias: categorias_panel(&e, None),
            dias_hasta_lleno: None,
        },
    };
    let grupos = ORDEN_GRUPOS
        .iter()
        .filter_map(|id| {
            let g = e.foto.grupos.get(*id)?;
            let color = Categoria::TODAS
                .iter()
                .find(|c| clave(**c) == *id)
                .map(|c| hex(color_de(*c, e.colores)));
            Some(GrupoPanel {
                id: id.to_string(),
                titulo: g.titulo.clone(),
                resumen: g.resumen.clone(),
                color,
                filas: filas_panel(&g.filas),
            })
        })
        .collect();
    let liberar_seguro = e
        .foto
        .grupos
        .get(vista::grupo::SEGURO)
        .and_then(|g| acciones_de(&g.filas).into_iter().next())
        .filter(|a| a.habilitada);
    let swap_grupo = e.foto.grupos.get(vista::grupo::SWAP);
    let swap = SwapPanel {
        bytes: e.ultimas.swap,
        texto: swap_grupo.map(|g| g.titulo.clone()).unwrap_or_default(),
        filas: swap_grupo
            .map(|g| filas_panel(&g.filas))
            .unwrap_or_default(),
    };
    let modo = if e.foto.limpieza.is_some() {
        Modo::Limpiando
    } else if e.foto.analisis.analizando {
        Modo::Analizando
    } else {
        Modo::Inactivo
    };
    let (titulo, detalle, fraccion) = match &e.foto.limpieza {
        Some(l) => {
            let (t, d) = vista::partir_texto(&l.texto);
            (t, d, l.fraccion)
        }
        None => (
            e.foto.analisis.titulo.clone(),
            e.foto.analisis.detalle.clone(),
            None,
        ),
    };
    let analisis = AnalisisPanel {
        modo,
        titulo,
        detalle,
        fraccion,
        acciones: e
            .foto
            .grupos
            .get(vista::grupo::ANALISIS)
            .map(|g| acciones_de(&g.filas))
            .unwrap_or_default(),
    };
    let analizador = e
        .foto
        .grupos
        .get(vista::grupo::PIE)
        .and_then(|g| acciones_de(&g.filas).into_iter().find(|a| a.habilitada))
        .map(|a| a.id);
    EstadoPanel {
        version: VERSION,
        idioma: idioma_panel(&e.idioma),
        pestanas: e.pestanas,
        pausado: e.pausado,
        disco,
        grupos,
        liberar_seguro,
        desglose: e.foto.desglose.clone(),
        swap,
        analisis,
        volumenes: e.extras.volumenes,
        actividad: e.extras.actividad,
        salud: e.extras.salud,
        historial: e.extras.historial,
        memoria: e.extras.memoria,
        cpu: e.extras.cpu,
        bateria: e.extras.bateria,
        bluetooth: e.extras.bluetooth,
        red: e.extras.red,
        sensores: e.extras.sensores,
        pie: PiePanel {
            analizador,
            avisos: e.extras.avisos,
            version: e.version_app.to_string(),
            actualizacion: e.extras.actualizacion,
        },
        primera_vez: e.extras.primera_vez,
    }
}

/// The panel's "last 24 h" chart from the history: 10-minute points, a
/// `null` wherever the Mac slept, the measured cleanups, and the projection
/// line when there is a trend.
/// A recorded series as the panel's charts take it: hourly-ish buckets, with
/// the gaps (sleep) kept as `null`, never as zeros.
pub fn serie_panel(p: &[crate::historial::Punto]) -> Vec<Punto> {
    use crate::historial::{agrupar, con_huecos, ANCHO_GRUESO};
    con_huecos(&agrupar(p, ANCHO_GRUESO), 2 * ANCHO_GRUESO)
        .into_iter()
        .map(|p| Punto { t: p.t, v: p.v })
        .collect()
}

pub fn historial_panel(
    libre: &[crate::historial::Punto],
    purgable: &[crate::historial::Punto],
    limpiezas: &[crate::historial::Evento],
    tendencia: Option<&crate::prediccion::Tendencia>,
    ver: Option<String>,
) -> HistorialPanel {
    let serie = serie_panel;
    /// How far ahead the dashed line goes.
    const ADELANTE: i64 = 6 * 3600;
    HistorialPanel {
        libre: serie(libre),
        purgable: serie(purgable),
        limpiezas: limpiezas
            .iter()
            .filter_map(|e| {
                Some(MarcaLimpieza {
                    t: e.ts,
                    bytes: u64::try_from(e.bytes?).ok()?,
                })
            })
            .collect(),
        proyeccion: tendencia.map(|t| {
            vec![
                Punto {
                    t: t.desde.0,
                    v: Some(t.desde.1),
                },
                Punto {
                    t: t.desde.0 + ADELANTE,
                    v: Some(t.proyectar(ADELANTE)),
                },
            ]
        }),
        ver,
    }
}

/// The «Salud» section of the Disk tab from a SMART reading (D5).
///
/// `nombre` says which disk: `smart::leer` reads the one the Mac boots from.
pub fn salud_panel(s: &Salud) -> SaludPanel {
    SaludPanel {
        disponible: true,
        nombre: Some(nombre_disco_salud().to_string()),
        vida_restante: Some(s.vida_restante),
        veredicto: Some(smart::veredicto(s)),
        escrito: Some(s.escrito),
        leido: Some(s.leido),
        temperatura_c: s.temperatura_c,
        horas: Some(s.horas),
        ciclos: Some(s.ciclos),
        apagados_inesperados: Some(s.apagados_inesperados),
        errores_de_medio: Some(s.errores_de_medio),
        repuesto: Some(s.repuesto),
        umbral_repuesto: Some(s.umbral_repuesto),
        avisos: s
            .avisos
            .textos()
            .into_iter()
            .map(mayuscula_inicial)
            .collect(),
    }
}

/// The disk `salud_panel` describes.
pub fn nombre_disco_salud() -> &'static str {
    t("Disco de arranque")
}

impl SaludPanel {
    /// The disk answered, but not with SMART: the panel says «Este disco no
    /// informa de su salud». Every figure is `null`, never zero.
    pub fn no_disponible() -> Self {
        SaludPanel {
            disponible: false,
            nombre: Some(nombre_disco_salud().to_string()),
            vida_restante: None,
            veredicto: None,
            escrito: None,
            leido: None,
            temperatura_c: None,
            horas: None,
            ciclos: None,
            apagados_inesperados: None,
            errores_de_medio: None,
            repuesto: None,
            umbral_repuesto: None,
            avisos: Vec::new(),
        }
    }
}

/// `Extras::salud` from the latest reading: `None` until the first one.
pub fn salud_de(ultimas: &Ultimas) -> Option<SaludPanel> {
    ultimas.salud.as_ref().map(|s| {
        s.as_ref()
            .map_or_else(SaludPanel::no_disponible, salud_panel)
    })
}

fn mayuscula_inicial(t: &str) -> String {
    let mut c = t.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Menu ids in sections built outside `construir` (volumes, apps) go through
/// this too.
pub fn id_panel(id: &str) -> String {
    vista::opaco(id)
}

/// Looks for anything that reads as a path or a shell command in every string
/// of a serialized state. Returns the offending strings.
pub fn rutas_o_comandos(v: &serde_json::Value) -> Vec<String> {
    let mut malos = Vec::new();
    fn recorrer(v: &serde_json::Value, malos: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => {
                let sospechoso = s.starts_with('/')
                    || s.starts_with('~')
                    || s.contains("/Users/")
                    || s.contains("/Library/")
                    || ["rm ", "find ", "docker ", "sudo ", "&&", "; ", "$("]
                        .iter()
                        .any(|p| s.contains(p));
                if sospechoso {
                    malos.push(s.clone());
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| recorrer(x, malos)),
            serde_json::Value::Object(o) => o.values().for_each(|x| recorrer(x, malos)),
            _ => {}
        }
    }
    recorrer(v, &mut malos);
    malos
}

#[cfg(test)]
pub mod ejemplo {
    //! A synthetic state with every section filled, for tests.
    use super::*;

    pub const GB: u64 = 1 << 30;

    pub fn accion(id: &str, titulo: &str) -> AccionPanel {
        AccionPanel {
            id: id.into(),
            titulo: titulo.into(),
            detalle: Some("1 GB".into()),
            bytes: Some(GB),
            consecuencia: Some("regenera".into()),
            admin: false,
            habilitada: true,
        }
    }

    fn serie() -> Vec<Punto> {
        vec![Punto { t: 0, v: Some(1.0) }, Punto { t: 600, v: None }]
    }

    pub fn extras() -> Extras {
        let tasa = Tasa {
            lectura: 1.0,
            escritura: 2.0,
        };
        Extras {
            dias_hasta_lleno: Some(5.0),
            volumenes: Some(vec![VolumenPanel {
                id: "vol".into(),
                nombre: "Externo".into(),
                tipo: TipoVolumen::Externo,
                fs: "apfs".into(),
                total: 100 * GB,
                libre: 50 * GB,
                cifrado: Some(false),
                protocolo: Some("USB".into()),
                modelo: Some("Modelo".into()),
                disco: Some("disco".into()),
                sin_respuesta: false,
                acciones: vec![accion("volumen:abrir:vol", "Abrir en Finder")],
            }]),
            actividad: Some(ActividadPanel {
                actual: Some(tasa),
                serie: vec![Some(tasa), None],
                discos: vec![DiscoFisicoPanel {
                    id: "disco".into(),
                    nombre: "Disco".into(),
                    volumenes: vec!["Externo".into()],
                    actual: Some(tasa),
                    serie: vec![Some(tasa), None],
                    leidos_total: GB,
                    escritos_total: GB,
                }],
                apps: Some(vec![AppUso {
                    id: "app:1".into(),
                    nombre: "Editor".into(),
                    lectura: 1.0,
                    escritura: 2.0,
                    ver: Some("ver_proceso:1".into()),
                }]),
                apps_incompletas: true,
                monitor: Some("externo:monitor:disco".into()),
            }),
            salud: Some(SaludPanel {
                disponible: true,
                nombre: Some("Interno".into()),
                vida_restante: Some(90),
                veredicto: Some(Veredicto::Buena),
                escrito: Some(GB),
                leido: Some(GB),
                temperatura_c: Some(40),
                horas: Some(10),
                ciclos: Some(10),
                apagados_inesperados: Some(0),
                errores_de_medio: Some(0),
                repuesto: Some(100),
                umbral_repuesto: Some(10),
                avisos: vec!["Aviso".into()],
            }),
            historial: Some(HistorialPanel {
                libre: serie(),
                purgable: serie(),
                limpiezas: vec![MarcaLimpieza { t: 0, bytes: GB }],
                proyeccion: Some(serie()),
                ver: Some("ir:/monitor".into()),
            }),
            memoria: Some(MemoriaPanel {
                total: 16 * GB,
                app: GB,
                wired: GB,
                comprimida: GB,
                cache: GB,
                libre: GB,
                usada: 3 * GB,
                presion: Some(Presion::Normal),
                swap: Some(GB),
                apps: Some(vec![AppMemoria {
                    id: "app:1".into(),
                    nombre: "Editor".into(),
                    bytes: GB,
                    cerrar: Some("cerrar:Editor".into()),
                }]),
                historial: Some(HistorialMemoria {
                    memoria: serie(),
                    swap: serie(),
                }),
                monitor: Some("externo:monitor:memoria".into()),
            }),
            cpu: Some(CpuPanel {
                total: 10.0,
                carga: [1.0, 1.5, 2.0],
                nucleos: 8,
                serie: vec![Some(10.0), None],
                apps: Some(vec![AppCpu {
                    id: "app:1".into(),
                    nombre: "Editor".into(),
                    porcentaje: 12.0,
                }]),
                historial: Some(serie()),
                monitor: Some("externo:monitor:cpu".into()),
                gpu: Some(GpuPanel {
                    gpus: vec![GpuFilaPanel {
                        id: "1".into(),
                        nombre: Some("GPU".into()),
                        uso: Some(30.0),
                        renderizado: Some(28.0),
                        teselado: Some(9.0),
                        serie: vec![Some(30.0), None],
                    }],
                    vatios_gpu: Some(1.5),
                    vatios_ane: Some(0.0),
                }),
            }),
            sensores: Some(SensoresPanel {
                temperaturas: vec![TemperaturaPanel {
                    grupo: GrupoTemperatura::Cpu,
                    celsius: 50.0,
                    maxima: 60.0,
                    sensores: 4,
                }],
                ventiladores: vec![VentiladorPanel {
                    numero: 1,
                    rpm: Some(1800.0),
                    minimo: Some(1200.0),
                    maximo: Some(5000.0),
                }],
            }),
            bateria: Some(BateriaPanel {
                porcentaje: Some(76.0),
                alimentacion: Some(Alimentacion::Bateria),
                minutos: Some(312),
                ciclos: Some(123),
                capacidad_diseno: Some(5000),
                capacidad_maxima: Some(4600),
                salud: Some(92.0),
                temperatura_c: Some(30.5),
                adaptador_w: None,
                condicion: Some(Condicion::Normal),
            }),
            bluetooth: Some(vec![DispositivoBt {
                nombre: "Auriculares".into(),
                bateria: None,
                izquierda: Some(90),
                derecha: Some(88),
                estuche: Some(40),
            }]),
            red: Some(RedPanel {
                actual: Some(TasaRed {
                    bajada: 1.0,
                    subida: 2.0,
                }),
                serie: vec![
                    Some(TasaRed {
                        bajada: 1.0,
                        subida: 2.0,
                    }),
                    None,
                ],
                interfaces: vec![InterfazPanel {
                    id: "en0".into(),
                    nombre: "Wi-Fi".into(),
                    tipo: TipoInterfaz::Wifi,
                    principal: true,
                    actual: None,
                    bajados_total: GB,
                    subidos_total: GB,
                }],
                conexion: Some(ConexionPanel {
                    interfaz: "en0".into(),
                    nombre: "Wi-Fi".into(),
                    tipo: TipoInterfaz::Wifi,
                    ipv4: Some("192.0.2.10".into()),
                    ipv6: Some("2001:db8::10".into()),
                    router: Some("192.0.2.1".into()),
                }),
                latencia_ms: Some(3.5),
                ip_publica: Some("198.51.100.7".into()),
                ip_publica_activa: true,
                ssid: Some(SsidPanel {
                    nombre: Some("Casa".into()),
                    sin_permiso: false,
                }),
                apps: Some(vec![AppRed {
                    id: "app:1".into(),
                    nombre: "Navegador".into(),
                    bajada: 1.0,
                    subida: 2.0,
                }]),
                monitor: Some("externo:monitor:red".into()),
            }),
            primera_vez: None,
            actualizacion: Some(accion("actualizar:instalar", "Instalar")),
            avisos: Some("ir:/settings#avisos".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ejemplo::*;
    use super::*;
    use crate::ajustes::PaletaId;
    use crate::vista::{accion as fila_accion, AnalisisVista, GrupoVista, LimpiezaEnCurso};

    fn uso() -> DiskUsage {
        DiskUsage {
            total: 500 * GB,
            used: 400 * GB,
            available: 100 * GB,
            purgeable: 10 * GB,
            percent: 80.0,
        }
    }

    fn foto() -> Foto {
        let mut f = Foto::default();
        f.grupos.insert(
            "caches".into(),
            GrupoVista {
                titulo: "Cachés".into(),
                resumen: Some("10 GB".into()),
                filas: vec![
                    FilaVista::Texto("Vuelve sola".into()),
                    FilaVista::Accion(AccionVista {
                        id: "liberar:npm".into(),
                        titulo: "npm".into(),
                        detalle: Some("1 GB".into()),
                        bytes: Some(GB),
                        consecuencia: Some("regenera".into()),
                        admin: false,
                        habilitada: true,
                    }),
                    FilaVista::Separador,
                ],
            },
        );
        f.grupos.insert(
            vista::grupo::SEGURO.into(),
            GrupoVista {
                filas: vec![fila_accion(
                    "liberar:todo",
                    "Liberar lo seguro…\t10 GB",
                    true,
                )],
                ..GrupoVista::default()
            },
        );
        f.grupos.insert(
            vista::grupo::SWAP.into(),
            GrupoVista {
                titulo: "Swap\t1,0 GB".into(),
                filas: vec![fila_accion("cerrar:Editor", "Cerrar Editor…\t1 GB", true)],
                ..GrupoVista::default()
            },
        );
        f.grupos.insert(
            vista::grupo::ANALISIS.into(),
            GrupoVista {
                filas: vec![
                    fila_accion("analizar:disco", "Disco completo", true),
                    fila_accion("cancelar", "Cancelar análisis", false),
                ],
                ..GrupoVista::default()
            },
        );
        f.grupos.insert(
            vista::grupo::PIE.into(),
            GrupoVista {
                filas: vec![fila_accion("abrir", "Abrir analizador completo", true)],
                ..GrupoVista::default()
            },
        );
        f.analisis = AnalisisVista {
            analizando: false,
            titulo: "Sin análisis reciente".into(),
            detalle: None,
        };
        f.desglose = vec!["Volúmenes del sistema\t10 GB".into()];
        f
    }

    fn entrada<'a>(
        ultimas: &'a Ultimas,
        reparto: &'a Reparto,
        colores: &'a Colores,
        foto: &'a Foto,
        medido: bool,
    ) -> Entrada<'a> {
        Entrada {
            ultimas,
            reparto,
            reparto_medido: medido,
            colores,
            foto,
            version_app: "0.0.0",
            idioma: "es".into(),
            pausado: false,
            pestanas: vec![Pestana::Disco, Pestana::Actividad],
            extras: Extras::default(),
        }
    }

    fn ultimas() -> Ultimas {
        Ultimas {
            disco: Some(uso()),
            swap: Some(GB),
            ..Ultimas::default()
        }
    }

    #[test]
    fn sin_acceso_total_docker_y_tus_archivos_son_null_nunca_cero() {
        let (u, f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        let r = Reparto {
            docker: None,
            caches: 10 * GB,
            tuyo: None,
        };
        let e = construir(entrada(&u, &r, &c, &f, true));
        let bytes = |id: &str| {
            e.disco
                .categorias
                .iter()
                .find(|x| x.id == id)
                .unwrap()
                .bytes
        };
        assert_eq!(bytes("docker"), None);
        assert_eq!(bytes("tuyo"), None);
        assert_eq!(bytes("caches"), Some(10 * GB));
        assert!(bytes("resto").unwrap() > 0);
    }

    #[test]
    fn antes_de_medir_las_categorias_ninguna_cifra_es_cero() {
        let (u, f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        let e = construir(entrada(&u, &Reparto::default(), &c, &f, false));
        assert!(e.disco.categorias.iter().all(|x| x.bytes.is_none()));
        assert_eq!(e.disco.libre, 100 * GB);
    }

    #[test]
    fn durante_una_limpieza_el_modo_y_la_fraccion_salen_de_la_limpieza() {
        let (u, mut f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        f.limpieza = Some(LimpiezaEnCurso {
            texto: "Liberando npm…\t40 %".into(),
            fraccion: Some(0.4),
        });
        let e = construir(entrada(&u, &Reparto::default(), &c, &f, false));
        assert_eq!(e.analisis.modo, Modo::Limpiando);
        assert_eq!(e.analisis.fraccion, Some(0.4));
        assert_eq!(e.analisis.titulo, "Liberando npm");
    }

    #[test]
    fn sin_nada_seguro_que_liberar_no_hay_boton() {
        let (u, mut f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        f.grupos.insert(
            vista::grupo::SEGURO.into(),
            GrupoVista {
                filas: vec![fila_accion(
                    "liberar:todo",
                    "Nada que liberar ahora mismo",
                    false,
                )],
                ..GrupoVista::default()
            },
        );
        let e = construir(entrada(&u, &Reparto::default(), &c, &f, false));
        assert!(e.liberar_seguro.is_none());
    }

    #[test]
    fn los_grupos_llevan_su_color_y_sus_filas_en_el_orden_del_menu() {
        let (u, f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        let e = construir(entrada(&u, &Reparto::default(), &c, &f, false));
        assert_eq!(e.grupos.len(), 1);
        assert_eq!(e.grupos[0].id, "caches");
        assert_eq!(e.grupos[0].color.as_deref(), Some("#ff9f0a"));
        assert_eq!(e.grupos[0].filas.len(), 3);
        assert_eq!(
            e.liberar_seguro.as_ref().unwrap().id,
            vista::opaco("liberar:todo")
        );
        assert_eq!(e.pie.analizador, Some(vista::opaco("abrir")));
        assert_eq!(e.analisis.acciones.len(), 2);
    }

    #[test]
    fn el_estado_serializado_no_lleva_rutas_ni_comandos() {
        let (u, f, c, r) = (
            ultimas(),
            foto(),
            PaletaId::Sistema.colores(),
            Reparto::default(),
        );
        let mut e = entrada(&u, &r, &c, &f, false);
        e.extras = extras();
        let json = serde_json::to_value(construir(e)).unwrap();
        assert_eq!(rutas_o_comandos(&json), Vec::<String>::new());
    }

    #[test]
    fn el_detector_de_rutas_y_comandos_si_detecta() {
        let v = serde_json::json!({"a": ["/Users/x", {"b": "rm -rf x"}], "c": "~/.npm"});
        assert_eq!(rutas_o_comandos(&v).len(), 3);
    }

    /// Shape of a JSON value: keys and kinds, recursively. `null` on either side
    /// matches anything (an `Option` that happens to be empty).
    fn compatibles(a: &serde_json::Value, b: &serde_json::Value, ruta: &str) -> Result<(), String> {
        use serde_json::Value as V;
        match (a, b) {
            (V::Null, _) | (_, V::Null) => Ok(()),
            (V::Bool(_), V::Bool(_)) | (V::String(_), V::String(_)) => Ok(()),
            (V::Number(_), V::Number(_)) => Ok(()),
            (V::Object(x), V::Object(y)) => {
                let kx: std::collections::BTreeSet<_> = x.keys().collect();
                let ky: std::collections::BTreeSet<_> = y.keys().collect();
                if kx != ky {
                    return Err(format!(
                        "{ruta}: claves distintas: solo en Rust {:?}, solo en el fixture {:?}",
                        kx.difference(&ky).collect::<Vec<_>>(),
                        ky.difference(&kx).collect::<Vec<_>>()
                    ));
                }
                for k in kx {
                    compatibles(&x[k], &y[k], &format!("{ruta}.{k}"))?;
                }
                Ok(())
            }
            (V::Array(x), V::Array(y)) => {
                // Each element of one side must match some element of the
                // other: arrays of tagged rows mix variants.
                for (i, ex) in x.iter().enumerate() {
                    if !y.is_empty() && !y.iter().any(|ey| compatibles(ex, ey, "").is_ok()) {
                        return Err(format!(
                            "{ruta}[{i}]: ningún elemento del fixture tiene esta forma: {ex}"
                        ));
                    }
                }
                Ok(())
            }
            _ => Err(format!("{ruta}: tipos distintos: {a} frente a {b}")),
        }
    }

    #[test]
    fn la_forma_del_estado_coincide_con_el_fixture_del_panel() {
        let ruta = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../web/src/panel/fixtures/estado.json"
        );
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(ruta).expect("falta el fixture del panel"),
        )
        .unwrap();
        let (u, f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        let r = Reparto {
            docker: Some(GB),
            caches: GB,
            tuyo: Some(GB),
        };
        let mut e = entrada(&u, &r, &c, &f, true);
        e.extras = extras();
        let rust = serde_json::to_value(construir(e)).unwrap();
        compatibles(&rust, &fixture, "estado").unwrap();
    }

    #[test]
    fn el_idioma_llega_al_panel_y_solo_puede_ser_es_o_en() {
        let (u, f, c) = (ultimas(), foto(), PaletaId::Sistema.colores());
        let r = Reparto::default();
        for (pedido, enviado) in [("en", "en"), ("es", "es"), ("fr", "es"), ("", "es")] {
            let mut e = entrada(&u, &r, &c, &f, false);
            e.idioma = pedido.into();
            let v = serde_json::to_value(construir(e)).unwrap();
            assert_eq!(v["idioma"], enviado, "pedido {pedido:?}");
        }
    }

    #[test]
    fn el_historial_del_panel_ensena_el_reposo_como_hueco() {
        use crate::historial::{Evento, Punto as P};
        let p = |t: i64, v: f64| P {
            t,
            v: Some(v),
            minimo: v,
            maximo: v,
        };
        let t0 = 1_800_000_000;
        // Two 10-minute buckets, eight hours asleep, one more.
        let libre = vec![
            p(t0, 5.0),
            p(t0 + 60, 7.0),
            p(t0 + 600, 4.0),
            p(t0 + 8 * 3600, 3.0),
        ];
        let limpiezas = vec![
            Evento {
                ts: t0 + 30,
                tipo: "limpieza".into(),
                bytes: Some(1000),
                detalle: None,
            },
            Evento {
                ts: t0 + 40,
                tipo: "limpieza".into(),
                bytes: None,
                detalle: None,
            },
        ];
        let h = historial_panel(&libre, &[], &limpiezas, None, Some(id_panel("ir:/monitor")));
        let vs: Vec<_> = h.libre.iter().map(|p| p.v).collect();
        assert_eq!(vs, vec![Some(6.0), Some(4.0), None, Some(3.0)]);
        assert_eq!(
            h.limpiezas,
            vec![MarcaLimpieza {
                t: t0 + 30,
                bytes: 1000
            }]
        );
        assert!(h.proyeccion.is_none());
        let json = serde_json::to_value(&h).unwrap();
        assert!(
            json["libre"][2]["v"].is_null(),
            "a gap travels as null, never 0"
        );
        assert!(rutas_o_comandos(&json).is_empty());
    }

    #[test]
    fn la_salud_del_panel_lleva_cada_cifra_a_su_campo() {
        use crate::smart::{AvisosNvme, Salud};
        let s = Salud {
            vida_restante: 15,
            escrito: 3 * GB,
            leido: 2 * GB,
            temperatura_c: None,
            horas: 100,
            ciclos: 20,
            apagados_inesperados: 1,
            errores_de_medio: 0,
            repuesto: 9,
            umbral_repuesto: 10,
            avisos: AvisosNvme(AvisosNvme::REPUESTO),
        };
        let p = salud_panel(&s);
        assert!(p.disponible);
        assert_eq!(p.vida_restante, Some(15));
        assert_eq!(p.veredicto, Some(Veredicto::Revisar));
        assert_eq!((p.escrito, p.leido), (Some(3 * GB), Some(2 * GB)));
        assert_eq!(p.temperatura_c, None, "sin sensor es null, no 0");
        assert_eq!((p.horas, p.ciclos), (Some(100), Some(20)));
        assert_eq!(p.apagados_inesperados, Some(1));
        assert_eq!(p.errores_de_medio, Some(0));
        assert_eq!((p.repuesto, p.umbral_repuesto), (Some(9), Some(10)));
        assert_eq!(p.avisos, vec!["Queda poco espacio de reserva".to_string()]);
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["veredicto"], "revisar");
        assert!(rutas_o_comandos(&json).is_empty());
    }

    #[test]
    fn sin_smart_el_panel_lo_dice_y_antes_de_leer_no_hay_seccion() {
        let mut u = ultimas();
        assert_eq!(salud_de(&u), None, "aún sin leer");
        u.salud = Some(None);
        let p = salud_de(&u).unwrap();
        assert!(!p.disponible);
        assert_eq!(p.vida_restante, None);
        assert_eq!(p.veredicto, None);
        assert!(p.avisos.is_empty());
        let json = serde_json::to_value(&p).unwrap();
        assert!(json["escrito"].is_null() && json["horas"].is_null());
    }
}
