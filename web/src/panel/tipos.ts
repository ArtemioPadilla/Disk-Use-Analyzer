// The contract between the menu-bar app (Rust, `estado_panel.rs`) and the panel.
//
// Rust serializes `EstadoPanel` with serde; this file is its mirror. A shared
// fixture (`fixtures/estado.json`) is produced by a Rust test and checked here,
// so the two sides cannot drift apart silently.
//
// Rules the panel relies on:
// - Every `id` of an action is an opaque menu id. The panel never builds one:
//   it sends back what it received, and Rust only accepts ids that are in the
//   menu at that moment.
// - No field carries a path or a shell command.
// - `null` means "could not measure", never zero.
// - Sections of later stories are `null` until the app measures them.

export type Pestana = 'disco' | 'actividad' | 'memoria' | 'cpu' | 'red' | 'sistema';
export type Nivel = 'ok' | 'aviso' | 'critico';
export type Consecuencia = 'regenera' | 'redescarga' | 'permanente';

/** One action the panel can trigger: a menu id and how to show it. */
export interface AccionPanel {
  id: string;
  titulo: string;
  /** What goes on the right: usually a size, already formatted. */
  detalle: string | null;
  bytes: number | null;
  consecuencia: Consecuencia | null;
  /** Asks for the administrator password. */
  admin: boolean;
  habilitada: boolean;
}

/** One row of a group, as the menu's submenu has it. */
export type FilaPanel =
  | { tipo: 'texto'; texto: string }
  | { tipo: 'accion'; accion: AccionPanel }
  | { tipo: 'separador' };

export type CategoriaId = 'docker' | 'caches' | 'tuyo' | 'resto';

export interface CategoriaPanel {
  id: CategoriaId;
  nombre: string;
  /** `null`: not measured (e.g. no Full Disk Access). */
  bytes: number | null;
  /** `#rrggbb`, the same colour the tray ring uses. */
  color: string;
}

export interface DiscoPanel {
  total: number;
  /** Strictly free, as alerts use it. */
  libre: number;
  /** What macOS can reclaim on its own. Shown, never added to `libre`. */
  purgable: number;
  usado: number;
  /** Used, 0–100. */
  porcentaje: number;
  estado: Nivel;
  categorias: CategoriaPanel[];
  /** "At this pace it fills in N days" (D8). `null` when there is no clear trend. */
  dias_hasta_lleno: number | null;
}

/** A group of rows: a category's submenu, or Projects, Worktrees, Environments. */
export interface GrupoPanel {
  id: string;
  titulo: string;
  /** The figure the menu row shows (e.g. "12,3 GB"), when there is one. */
  resumen: string | null;
  color: string | null;
  filas: FilaPanel[];
}

export interface AnalisisPanel {
  modo: 'inactivo' | 'analizando' | 'limpiando';
  /** The status line ("Analizando disco completo…", "Sin análisis reciente"). */
  titulo: string;
  detalle: string | null;
  /** 0–1 while a cleanup runs; `null` when the length is unknown. */
  fraccion: number | null;
  /** Analyze disk / home / choose folder / cancel / last result. */
  acciones: AccionPanel[];
}

export interface SwapPanel {
  bytes: number | null;
  /** The menu's swap line. */
  texto: string;
  /** Apps holding it, each with its "Cerrar…" action. */
  filas: FilaPanel[];
}

export interface VolumenPanel {
  id: string;
  nombre: string;
  tipo: 'arranque' | 'interno' | 'externo' | 'red' | 'imagen';
  fs: string;
  total: number;
  libre: number;
  cifrado: boolean | null;
  protocolo: string | null;
  modelo: string | null;
  /** The physical disk it lives on, to match `DiscoFisicoPanel.id`. */
  disco: string | null;
  /** A network volume that did not answer in time: figures are stale. */
  sin_respuesta: boolean;
  /** Open in Finder, analyze, eject. */
  acciones: AccionPanel[];
}

/** Bytes per second. */
export interface Tasa {
  lectura: number;
  escritura: number;
}

export interface DiscoFisicoPanel {
  id: string;
  nombre: string;
  /** Names of the volumes on it. */
  volumenes: string[];
  actual: Tasa | null;
  /** One sample per second, oldest first; `null` = no sample. */
  serie: Array<Tasa | null>;
  leidos_total: number;
  escritos_total: number;
}

/** An app as the panel shows it. `id` is opaque: use it for `iconoApp`. */
export interface AppUso {
  id: string;
  nombre: string;
  lectura: number;
  escritura: number;
  /** "Mostrar en Finder", when it is an `.app`. */
  ver: string | null;
}

export interface ActividadPanel {
  actual: Tasa | null;
  serie: Array<Tasa | null>;
  discos: DiscoFisicoPanel[];
  /** `null` until measured; only measured with the tab open. */
  apps: AppUso[] | null;
  /** Some system processes could not be measured without privileges. */
  apps_incompletas: boolean;
  /** Opens Activity Monitor on its Disk tab. */
  monitor: string | null;
}

export type Veredicto = 'buena' | 'desgastada' | 'revisar';

export interface SaludPanel {
  /** The disk reports SMART data at all. */
  disponible: boolean;
  nombre: string | null;
  vida_restante: number | null;
  veredicto: Veredicto | null;
  escrito: number | null;
  leido: number | null;
  temperatura_c: number | null;
  horas: number | null;
  ciclos: number | null;
  apagados_inesperados: number | null;
  errores_de_medio: number | null;
  repuesto: number | null;
  umbral_repuesto: number | null;
  /** Human texts of the active NVMe warnings. */
  avisos: string[];
}

/** A point of a series. `t`: unix seconds. `v: null` is a gap (the Mac slept). */
export interface Punto {
  t: number;
  v: number | null;
}

export interface HistorialPanel {
  libre: Punto[];
  purgable: Punto[];
  /** Measured cleanups, to mark on the chart. */
  limpiezas: Array<{ t: number; bytes: number }>;
  /** Dashed projection line (D8), when there is a trend. */
  proyeccion: Punto[] | null;
  /** Opens the analyzer on `/monitor`. */
  ver: string | null;
}

export interface AppMemoria {
  id: string;
  nombre: string;
  bytes: number;
  cerrar: string | null;
}

export interface MemoriaPanel {
  total: number;
  app: number;
  wired: number;
  comprimida: number;
  cache: number;
  libre: number;
  usada: number;
  presion: 'normal' | 'aviso' | 'critica' | null;
  swap: number | null;
  apps: AppMemoria[] | null;
  historial: { memoria: Punto[]; swap: Punto[] } | null;
  monitor: string | null;
}

export interface AppCpu {
  id: string;
  nombre: string;
  /** Of one core, as Activity Monitor shows it: can pass 100. */
  porcentaje: number;
}

export interface CpuPanel {
  /** Whole machine, 0–100. */
  total: number;
  /** Load average over 1, 5 and 15 minutes. */
  carga: [number, number, number];
  nucleos: number;
  serie: Array<number | null>;
  apps: AppCpu[] | null;
  historial: Punto[] | null;
  monitor: string | null;
  /** S6: the GPU section. `null` until read, or on a Mac without a GPU to show. */
  gpu: GpuPanel | null;
}

/** S6: one GPU. `id` is opaque (a list key). Percentages 0–100. */
export interface GpuFilaPanel {
  id: string;
  /** The model as the Mac names it; `null` when it did not say. */
  nombre: string | null;
  uso: number | null;
  /** Apple Silicon only. */
  renderizado: number | null;
  teselado: number | null;
  /** The last two minutes, oldest first; `null` = gap. */
  serie: Array<number | null>;
}

export interface GpuPanel {
  gpus: GpuFilaPanel[];
  /** Watts, Apple Silicon only. `null` = not measured (never 0 for unknown). */
  vatios_gpu: number | null;
  /** Neural Engine watts, Apple Silicon only. */
  vatios_ane: number | null;
}

/** S5: what a group of temperature sensors measures. */
export type GrupoTemperatura =
  | 'cpu'
  | 'cpu_rendimiento'
  | 'cpu_eficiencia'
  | 'gpu'
  | 'chip'
  | 'ssd'
  | 'bateria'
  | 'otros';

/** S5: a group's average and hottest sensor, °C. */
export interface TemperaturaPanel {
  grupo: GrupoTemperatura;
  celsius: number;
  maxima: number;
  sensores: number;
}

/** S5: a fan, numbered from 1. rpm; `null` where the Mac did not say. */
export interface VentiladorPanel {
  numero: number;
  rpm: number | null;
  minimo: number | null;
  maximo: number | null;
}

/** S5: the Sistema tab's temperatures and fans. Both empty: this Mac reports neither. */
export interface SensoresPanel {
  temperaturas: TemperaturaPanel[];
  ventiladores: VentiladorPanel[];
}

export interface PiePanel {
  /** "Abrir analizador completo". */
  analizador: string | null;
  /** Opens the analyzer's alert rules page (B4). */
  avisos: string | null;
  version: string;
  /** An update is available (R2). */
  actualizacion: AccionPanel | null;
}

export interface PrimeraVezPanel {
  acceso_total: boolean;
  /** Opens System Settings › Privacy › Full Disk Access. */
  abrir_acceso_total: string;
  notificaciones: string;
  actualizaciones: { activar: string; desactivar: string; activas: boolean };
  presets: Array<{ id: string; titulo: string; descripcion: string }>;
  terminar: string;
}

export interface EstadoPanel {
  version: 1;
  idioma: 'es' | 'en';
  /** Tabs to show, in order. Disco is always first. */
  pestanas: Pestana[];
  /** Measurements are paused (B1). */
  pausado: boolean;
  disco: DiscoPanel;
  grupos: GrupoPanel[];
  /** "Liberar lo seguro · N GB". `null` while measuring or when nothing is safe. */
  liberar_seguro: AccionPanel | null;
  /** "Sistema y otros" broken down, read-only lines. */
  desglose: string[];
  swap: SwapPanel;
  analisis: AnalisisPanel;
  volumenes: VolumenPanel[] | null;
  actividad: ActividadPanel | null;
  salud: SaludPanel | null;
  historial: HistorialPanel | null;
  memoria: MemoriaPanel | null;
  cpu: CpuPanel | null;
  /** S5: `null` until the Sistema tab (or `$temp`) has read them once. */
  sensores: SensoresPanel | null;
  pie: PiePanel;
  /** The welcome replaces the tabs the first time (B9). */
  primera_vez: PrimeraVezPanel | null;
}
