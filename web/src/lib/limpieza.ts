/**
 * The single model behind every cleanup screen.
 *
 * Recommendations are grouped by what the user loses, not by an abstract risk
 * level: "comes back by itself", "has to be downloaded again", "gone for
 * good". That is the question a person asks before deleting anything, and
 * the answer decides what is pre-selected (only what comes back by itself).
 *
 * Nothing here runs anything. Screens call `pedirLimpieza()`, which opens the
 * review sheet (RevisarLimpieza); that sheet is the only place that hands
 * commands to useCleanupRunner.
 */
import type { Recommendation, SessionResults } from './api';
import { emit } from './events';
import { t } from './i18n';

export type Consecuencia = 'regenera' | 'redescarga' | 'permanente';

export interface Accion {
  /** Stable key: the rule id when there is one. */
  clave: string;
  titulo: string;
  detalle: string;
  consecuencia: Consecuencia;
  /** The analysis's estimate, in bytes. Never shown as "freed". */
  estimado: number;
  command: string;
}

export interface Plan {
  acciones: Accion[];
  /** Rules that only show a list (old downloads, VMs…): worth a look, but
   *  running them frees nothing, so they are never offered as cleanup. */
  paraRevisar: Recommendation[];
  /** The report predates the safety marks (`efecto`): its commands were
   *  built before the deletion gate and must not run. A new analysis fixes it. */
  informeAntiguo: boolean;
}

export const CONSECUENCIAS: Consecuencia[] = ['regenera', 'redescarga', 'permanente'];

// Titles and help are read in the browser's language each time (lib/i18n).
export const TEXTO_CONSECUENCIA: Record<Consecuencia, { titulo: string; ayuda: string; color: string; preseleccion: boolean }> = {
  regenera: {
    get titulo() { return t('limpieza.regenera.titulo'); },
    get ayuda() { return t('limpieza.regenera.ayuda'); },
    color: 'var(--success)',
    preseleccion: true,
  },
  redescarga: {
    get titulo() { return t('limpieza.redescarga.titulo'); },
    get ayuda() { return t('limpieza.redescarga.ayuda'); },
    color: 'var(--warning)',
    preseleccion: false,
  },
  permanente: {
    get titulo() { return t('limpieza.permanente.titulo'); },
    get ayuda() { return t('limpieza.permanente.ayuda'); },
    color: 'var(--danger)',
    preseleccion: false,
  },
};

const ejecutable = (r: { command?: string }) => Boolean(r.command?.trim()) && !r.command!.trim().startsWith('#');

/** One of the three consequences that delete something (not `solo_lista`). */
const borra = (c: unknown): c is Consecuencia => CONSECUENCIAS.includes(c as Consecuencia);

/**
 * Whether an action may be offered as cleanup at all: one of the three
 * consequences that delete something, and a command that is not empty or a
 * comment. The review sheet checks every action it receives with this, so a
 * screen that builds its own `Accion` cannot slip a list-only command (or a
 * consequence the web does not know) through to the runner.
 */
export function ofrecible(a: Accion): boolean {
  return borra(a.consecuencia) && ejecutable(a);
}

export function planDe(recs: Recommendation[]): Plan {
  const acciones: Accion[] = [];
  const paraRevisar: Recommendation[] = [];
  const vistos = new Set<string>();
  let informeAntiguo = false;

  for (const r of recs) {
    if (r.efecto === 'solo_lista' || r.consecuencia === 'solo_lista' || (r.command && !ejecutable(r))) {
      paraRevisar.push(r);
      continue;
    }
    if (!ejecutable(r)) continue;
    if (!r.efecto) {
      informeAntiguo = true;
      continue;
    }
    if (vistos.has(r.command)) continue;
    vistos.add(r.command);
    acciones.push({
      clave: r.id ?? r.command,
      titulo: r.type,
      detalle: r.description,
      // A rule that declares what it does but not what it costs (or a cost
      // this version does not know) is treated as the worst case: never
      // pre-selected, red warning.
      consecuencia: borra(r.consecuencia) ? r.consecuencia : 'permanente',
      estimado: r.space || 0,
      command: r.command,
    });
  }
  return { acciones, paraRevisar, informeAntiguo };
}

export function totalEstimado(acciones: Accion[]): number {
  return acciones.reduce((s, a) => s + a.estimado, 0);
}

/**
 * What an analysis says can be freed: the estimate of what the review sheet
 * would offer, summed over every scanned path. What only lists (old
 * downloads, huge files, VMs…) is not in it — running it frees nothing — and
 * neither is a report made before the deletion gate, which runs nothing.
 * This replaces the engine's `summary.recoverable_space`, which adds old
 * large files and other things no button runs. Null without an analysis.
 */
export function recuperable(datos: SessionResults | null | undefined): number | null {
  if (!datos) return null;
  const recs = (datos.results || []).flatMap(r => r.report?.recommendations || []);
  return totalEstimado(planDe(recs).acciones);
}

// Where the File Browser shows what a list-only rule is about (see
// FileTable: `path` is a substring search, `exts` a list of extensions,
// `orden=antiguedad` sorts oldest first). Rules missing here open the whole
// browser, largest first — still a list to review, never a command.
const FILTROS_REVISION: Record<string, Record<string, string>> = {
  descargas_antiguas: { path: '/Downloads/', orden: 'antiguedad' },
  maquinas_virtuales: { exts: '.vmdk,.vdi,.qcow2' },
  cache_general: { path: '/.cache/' },
  runtimes_simuladores: { path: 'runtime' },
};

/** The File Browser, filtered to what a list-only recommendation is about. */
export function enlaceRevision(r: Recommendation): string {
  const filtro = r.id ? FILTROS_REVISION[r.id] : undefined;
  return filtro ? `/files?${new URLSearchParams(filtro)}` : '/files';
}

export function preseleccion(acciones: Accion[]): Set<string> {
  return new Set(acciones.filter(a => TEXTO_CONSECUENCIA[a.consecuencia]?.preseleccion === true).map(a => a.clave));
}

export interface PeticionLimpieza {
  acciones: Accion[];
  /** Keys to tick when the sheet opens. Defaults to `preseleccion()`. */
  marcadas?: string[];
}

/** Opens the review sheet. Nothing runs until the user confirms there. */
export function pedirLimpieza(peticion: PeticionLimpieza): void {
  emit('cleanup:review', peticion);
}
