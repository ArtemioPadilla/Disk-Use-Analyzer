import { authHeaders, notifyAuthInvalid } from './auth';
import { idioma, t } from './i18n';

const BASE = '/api';

/** Sent with every request: the server writes rule titles in this language. */
const cabecerasIdioma = () => ({ 'Accept-Language': idioma() });

/**
 * Fired when the server can't be reached at all — the fetch itself rejects
 * before there is any response to inspect.
 *
 * This is not the same as a 401, and it used to fall through every branch of
 * `request()`: the tab just filled the console with ERR_CONNECTION_REFUSED
 * and the page looked frozen. It happens routinely, because the menu-bar app
 * starts this server and kills it again when the app quits, leaving whatever
 * tabs were open pointing at a dead port.
 */
export const SERVER_DOWN_EVENT = 'server:down';

// Deduped for the same reason as the auth notification: a single click can
// fire several parallel calls, and one banner per failed call would be noise.
let servidorCaidoAvisado = false;

function notifyServerDown(): void {
  if (typeof window === 'undefined' || servidorCaidoAvisado) return;
  servidorCaidoAvisado = true;
  window.dispatchEvent(new CustomEvent(SERVER_DOWN_EVENT));
}

export interface SystemInfo {
  platform: string;
  hostname: string;
  disk_usage: { total: number; used: number; free: number };
  // Server-side default for the "min size" analysis filter, set via the
  // `--min-size` CLI flag (disk_analyzer_web.py `/api/system/info`). Optional
  // because it falls back to a hardcoded default server-side too.
  default_min_size_mb?: number;
}

export interface DriveInfo {
  path: string;
  label: string;
  size?: number;
}

export interface AnalysisRequest {
  paths: string[];
  min_size_mb?: number;
}

export interface AnalysisSession {
  id: string;
  // 'interrupted' is what a "running" session gets rewritten to on server
  // restart (disk_analyzer_web.py `load_session_metadata`, Phase 1): a
  // restored session has no in-flight task backing it, so it would otherwise
  // hang as "running" forever.
  status: 'running' | 'completed' | 'error' | 'cancelled' | 'interrupted';
  progress: number;
  current_path: string;
  paths: string[];
  started_at: string;
  completed_at?: string;
  error?: string;
  // Attached opportunistically by the backend when disk usage was sampled
  // during the run (see `/api/sessions`, `/api/analysis/{id}/progress`).
  disk_used?: number;
  disk_total?: number;
}

export interface LargeFile {
  path: string;
  size: number;
  age_days: number;
  extension: string;
  is_cache: boolean;
  is_protected: boolean;
}

export interface Recommendation {
  tier: number;
  priority: string;
  type: string;
  description: string;
  space: number;
  command: string;
  /** Qué hace realmente el comando. Opcional: los informes viejos no lo traen. */
  efecto?: 'borra' | 'irreversible' | 'solo_lista';
  /** Identificador estable, ver Task 6. Opcional por la misma razón. */
  id?: string;
  /** Qué se pierde al ejecutarla. Ver CONSECUENCIAS en disk_analyzer_core.py. */
  consecuencia?: 'regenera' | 'redescarga' | 'permanente' | 'solo_lista';
}

export interface AnalysisReport {
  summary: {
    total_size: number;
    files_scanned: number;
    large_files_count: number;
    cache_size: number;
    old_files_size: number;
    recoverable_space: number;
    disk_usage: { total: number; used: number; free: number };
    docker_space: number;
    docker_reclaimable: number;
  };
  large_files: LargeFile[];
  cache_locations: { path: string; size: number; type: string }[];
  top_directories: [string, number][];
  file_types: [string, { count: number; size: number }][];
  recommendations: Recommendation[];
  docker: Record<string, any>;
  errors: string[];
}

export interface SessionResult {
  path: string;
  report: AnalysisReport;
  summary: Record<string, any>;
}

export interface SessionResults {
  id: string;
  status: string;
  results: SessionResult[];
}

/**
 * A reply with an error status. Still an `Error` with the same message as
 * before, so existing callers that only read `.message` see no change; the
 * ones that need to tell a 404 from a 500 read `status` instead of parsing it.
 */
/**
 * `/cleanup/execute`'s answer. A dry run answers in the same shape: nothing
 * in `deleted`, `freed_size` 0, the paths the deletion gate would refuse in
 * `errors`, and what it would delete in `actions` / `total_size`.
 */
export interface ResultadoLimpiezaServidor {
  dry_run: boolean;
  deleted: { path: string; size: number }[];
  errors: { path: string; error: string }[];
  freed_size: number;
  actions?: { path: string; size: number; type: string; action: string }[];
  total_size?: number;
}

export class ApiError extends Error {
  readonly status: number;
  readonly body: string;

  constructor(status: number, body: string) {
    super(`API ${status}: ${body}`);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }

  /** FastAPI's `detail`, when the body is its usual JSON. */
  get detail(): string | undefined {
    try {
      const d = JSON.parse(this.body)?.detail;
      return typeof d === 'string' ? d : undefined;
    } catch {
      return undefined;
    }
  }
}

/** The closed list of recorded metrics (`analyzer/historial.py`). */
export type MetricaMonitor =
  | 'libre' | 'purgable' | 'swap' | 'lectura' | 'escritura' | 'memoria' | 'presion' | 'cpu'
  /** Battery charge (%), CPU temperature (°C), network rates (bytes/s). */
  | 'bateria' | 'temperatura' | 'bajada' | 'subida';
export type RangoMonitor = '24h' | '7d' | '30d';

/** One bucket: its start (unix seconds) and mean. `v: null` is a gap — the
 * Mac was asleep — and must reach the chart as null, never as 0. */
export interface PuntoMonitor {
  t: number;
  v: number | null;
  min: number | null;
  max: number | null;
}

export interface SerieMonitor {
  metrica: MetricaMonitor;
  rango: RangoMonitor;
  /** Bucket width in seconds: 60 for 24 h, 600 for 7 and 30 days. */
  ancho: number;
  puntos: PuntoMonitor[];
  limpiezas: { t: number; bytes: number | null }[];
}

/**
 * How long any API call may take, reply and body included, before it fails
 * with a clear error. The server is local, so this is only reached when it
 * accepted the connection and then sat on it (busy with a scan, hung): without
 * a limit every `await api.x()` behind it waited forever and the page said
 * nothing. Calls that legitimately take longer pass their own `tiempoMaximo`.
 */
export const TIEMPO_MAXIMO_MS = 30_000;

/** Deleting on the server (`/cleanup/execute`) can walk large folders. */
const TIEMPO_BORRADO_MS = 10 * 60 * 1000;

async function request<T>(path: string, options?: RequestInit & { tiempoMaximo?: number }): Promise<T> {
  const { tiempoMaximo = TIEMPO_MAXIMO_MS, ...opciones } = options ?? {};
  const control = new AbortController();
  let expiro = false;
  const temporizador = setTimeout(() => { expiro = true; control.abort(); }, tiempoMaximo);
  const sinRespuesta = () => new Error(t('api.sinRespuesta', { segundos: Math.round(tiempoMaximo / 1000) }));
  try {
    let res: Response;
    try {
      res = await fetch(`${BASE}${path}`, {
        ...opciones,
        signal: control.signal,
        headers: {
          'Content-Type': 'application/json',
          ...cabecerasIdioma(),
          ...authHeaders(),
          ...(opciones.headers ?? {}),
        },
      });
    } catch (e) {
      // Our own limit: the server is there but did not answer. That is not
      // "server down", so no banner — the caller shows the error.
      if (expiro) throw sinRespuesta();
      // `fetch` only rejects when the request never got a reply: server down,
      // DNS, connection refused. Anything with a status code lands below.
      notifyServerDown();
      throw new Error(t('api.sinConexion', { error: (e as Error).message }));
    }
    if (res.status === 401) {
      // Stale/invalid token — most commonly because the server was restarted
      // (it mints a new token per run) and this tab still has the old one in
      // sessionStorage. Surface this distinctly instead of letting it look
      // like a generic failure (e.g. "empty dashboard, no explanation").
      notifyAuthInvalid();
      throw new Error(t('api.tokenInvalido'));
    }
    try {
      if (!res.ok) {
        const body = await res.text();
        throw new ApiError(res.status, body);
      }
      return await res.json();
    } catch (e) {
      // The limit also covers a body that never finishes arriving.
      if (expiro) throw sinRespuesta();
      throw e;
    }
  } finally {
    clearTimeout(temporizador);
  }
}

/** Pull a filename out of a Content-Disposition header, if the server sent one. */
function filenameFromContentDisposition(header: string | null): string | null {
  if (!header) return null;
  // RFC 5987 extended form (filename*=UTF-8''...) takes priority when present.
  const extended = header.match(/filename\*=UTF-8''([^;]+)/i);
  if (extended) return decodeURIComponent(extended[1]);
  const simple = header.match(/filename="?([^";]+)"?/i);
  return simple ? simple[1] : null;
}

/**
 * Download an export using an authenticated fetch instead of a plain link.
 *
 * `window.open`/`<a href>` navigation cannot attach the `X-Auth-Token`
 * header, so with auth enabled a direct link to `/api/export/...` always
 * returns 401. Fetching the blob ourselves keeps the token in a header
 * (never in a URL, browser history, or server access log) and lets us
 * trigger a normal browser download via a temporary object URL.
 */
export async function downloadExport(id: string, format: 'json' | 'csv' | 'html'): Promise<void> {
  const res = await fetch(`${BASE}/export/${id}/${format}`, {
    headers: { ...cabecerasIdioma(), ...authHeaders() },
  });
  if (res.status === 401) {
    notifyAuthInvalid();
    throw new Error(t('api.exportarToken'));
  }
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(t('api.exportarFallo', { estado: res.status, detalle: body || res.statusText }));
  }
  const blob = await res.blob();
  const fallbackPrefix = format === 'html' ? 'disk_report' : 'disk_analysis';
  const filename = filenameFromContentDisposition(res.headers.get('Content-Disposition'))
    ?? `${fallbackPrefix}_${id}.${format}`;

  const objectUrl = URL.createObjectURL(blob);
  try {
    const a = document.createElement('a');
    a.href = objectUrl;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

export const api = {
  getSystemInfo: () => request<SystemInfo>('/system/info'),
  getDrives: () => request<any>('/system/drives'),
  startAnalysis: (req: AnalysisRequest) =>
    request<{ session_id: string }>('/analysis/start', {
      method: 'POST',
      body: JSON.stringify(req),
    }),
  getProgress: (id: string) => request<AnalysisSession>(`/analysis/${id}/progress`),
  getResults: (id: string) => request<SessionResults>(`/analysis/${id}/results`),
  cancelAnalysis: (id: string) =>
    request<any>(`/analysis/${id}/cancel`, { method: 'POST' }),
  // Backend wraps the list (`/api/sessions` returns `{"sessions": [...]}`,
  // not a bare array) — every call site used to defensively unwrap this
  // with `Array.isArray(x) ? x : x.sessions` behind an `any` cast. Typing it
  // as it actually comes back removes the need for that.
  getSessions: () => request<{ sessions: AnalysisSession[] }>('/sessions'),
  previewCleanup: (paths: string[]) =>
    request<any>('/cleanup/preview', {
      method: 'POST',
      body: JSON.stringify({ paths, dry_run: true }),
    }),
  executeCleanup: (paths: string[]) =>
    request<ResultadoLimpiezaServidor>('/cleanup/execute', {
      method: 'POST',
      body: JSON.stringify({ paths, dry_run: false }),
      tiempoMaximo: TIEMPO_BORRADO_MS,
    }),
  deleteFile: (path: string) =>
    request<any>('/files/delete', {
      method: 'DELETE',
      body: JSON.stringify({ path }),
    }),
  createTerminal: (command?: string) =>
    request<{ pty_id: string; created_at: string }>('/terminal/create', {
      method: 'POST',
      body: JSON.stringify({ command }),
    }),
  resizeTerminal: (ptyId: string, cols: number, rows: number) =>
    request<any>(`/terminal/${ptyId}/resize`, {
      method: 'POST',
      body: JSON.stringify({ cols, rows }),
    }),
  killTerminal: (ptyId: string) =>
    request<any>(`/terminal/${ptyId}`, { method: 'DELETE' }),
  getTerminalSessions: () =>
    request<any[]>('/terminal/sessions'),
  getPersona: () => request<any>('/persona'),
  /** History recorded by the menu-bar app. 404 when the server was started
   * without it (`make web`): see `ApiError.status`. */
  getMonitorSerie: (metrica: MetricaMonitor, rango: RangoMonitor, volumen = '') =>
    request<SerieMonitor>(
      `/monitor/series?${new URLSearchParams({ metrica, rango, volumen })}`,
    ),
};

// ---------------------------------------------------------------------------
// Alert rules of the menu-bar app (B4): GET/PUT /api/bandeja/reglas.
//
// Same schema as desktop/src-tauri/src/reglas.rs and the validator in
// disk_analyzer_web.py. Rules only warn: there is no field for a command, a
// path or a cleanup rule, and the server rejects any unknown field. The
// endpoint exists only when the menu-bar app started this server
// (`--config-bandeja`); otherwise it answers 404 and `getReglasBandeja`
// resolves to null.

export type MetricaSimple =
  | 'libre_gb_menor_que'
  | 'usado_pct_mayor_que'
  | 'swap_gb_mayor_que'
  | 'presion_al_menos'
  | 'salud_disco'
  | 'lleno_en_dias_menor_que'
  /** Battery charge below the threshold, only while it discharges. */
  | 'bateria_pct_menor_que';

export type MetricaRegla = MetricaSimple | { crecimiento: { minutos: number } };

export interface ReglaAviso {
  id: string;
  metrica: MetricaRegla;
  /** Volume id; null is the main disk. Only for free and used space. */
  volumen: string | null;
  umbral: number;
  histeresis: number;
  durante_s: number;
  /** A dialog is only allowed on a critical rule. */
  tipo: 'notificacion' | 'dialogo';
  critica: boolean;
  activa: boolean;
}

export interface ReglasBandeja {
  version: 1;
  reglas: ReglaAviso[];
  /** What the app is using: `corrupto` and `version_futura` mean the defaults. */
  estado: 'ausente' | 'valido' | 'corrupto' | 'version_futura';
  detalle: string | null;
}

async function pedirBandeja(options?: RequestInit): Promise<Response | null> {
  let res: Response;
  try {
    res = await fetch(`${BASE}/bandeja/reglas`, {
      ...options,
      headers: { 'Content-Type': 'application/json', ...cabecerasIdioma(), ...authHeaders() },
    });
  } catch (e) {
    notifyServerDown();
    throw new Error(t('api.sinConexion', { error: (e as Error).message }));
  }
  if (res.status === 401) {
    notifyAuthInvalid();
    throw new Error(t('api.tokenBandeja'));
  }
  if (res.status === 404) return null;
  if (!res.ok) {
    // The server explains what it refused in `detail`, in Spanish.
    const cuerpo = await res.json().catch(() => null);
    const detalle = typeof cuerpo?.detail === 'string' ? cuerpo.detail : `Error ${res.status}`;
    throw new Error(detalle);
  }
  return res;
}

/** The rules, or null when this server was not started by the menu-bar app. */
export async function getReglasBandeja(): Promise<ReglasBandeja | null> {
  const res = await pedirBandeja();
  return res ? res.json() : null;
}

/** Replaces the rules file. Rejects with the server's reason if it refuses. */
export async function putReglasBandeja(reglas: ReglaAviso[]): Promise<ReglasBandeja> {
  const res = await pedirBandeja({
    method: 'PUT',
    body: JSON.stringify({ version: 1, reglas }),
  });
  if (!res) throw new Error(t('reglas.sinApp'));
  return res.json();
}
