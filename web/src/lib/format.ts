import { idioma, t } from './i18n';

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

export function formatBytes(bytes: number): string {
  if (bytes === 0) return '0 B';
  const i = Math.floor(Math.log(bytes) / Math.log(1024));
  const val = bytes / Math.pow(1024, i);
  return `${val.toFixed(i === 0 ? 0 : 2)} ${UNITS[i]}`;
}

export function formatAge(days: number): string {
  if (days < 1) return t('edad.hoy');
  if (days < 7) return t('edad.dias', { n: days });
  if (days < 30) return t('edad.semanas', { n: Math.floor(days / 7) });
  if (days < 365) return t('edad.meses', { n: Math.floor(days / 30) });
  const anos = (days / 365).toFixed(1);
  return t('edad.anos', { n: idioma() === 'es' ? anos.replace('.', ',') : anos });
}

const PATH_DESCRIPTIONS: [RegExp, string][] = [
  [/\/Library\/Developer\/CoreSimulator\/Caches/i, 'Xcode Simulator Caches'],
  [/\/Library\/Developer\/CoreSimulator\/Devices/i, 'Xcode Simulator Devices'],
  [/\/Library\/Caches\/com\.apple\.dt\.Xcode/i, 'Xcode Build Cache'],
  [/\/Library\/Developer\/Xcode\/DerivedData/i, 'Xcode Derived Data'],
  [/\/Library\/Developer\/Xcode\/Archives/i, 'Xcode Archives'],
  [/\/Library\/Developer\/Xcode\/iOS DeviceSupport/i, 'Xcode Device Support'],
  [/\.npm\/_cacache/i, 'npm Package Cache'],
  [/\/node_modules/i, 'Node.js Dependencies'],
  [/\.cache\/yarn/i, 'Yarn Package Cache'],
  [/\.pnpm-store/i, 'pnpm Package Store'],
  [/\/Library\/Caches\/Homebrew/i, 'Homebrew Cache'],
  [/\/Library\/Caches\/pip/i, 'Python pip Cache'],
  [/\.cargo\/registry/i, 'Rust Cargo Cache'],
  [/\.gradle\/caches/i, 'Gradle Build Cache'],
  [/\.m2\/repository/i, 'Maven Repository Cache'],
  [/\/Library\/Caches\/Google\/Chrome/i, 'Chrome Browser Cache'],
  [/\/Library\/Caches\/com\.spotify/i, 'Spotify Cache'],
  [/\/Library\/Caches\/com\.microsoft\.VSCode/i, 'VS Code Cache'],
  [/\/Library\/Application Support\/Docker/i, 'Docker Desktop Data'],
  [/Docker\.raw/i, 'Docker Disk Image'],
  [/\/Library\/Application Support\/Slack/i, 'Slack App Data'],
  [/\/Library\/Application Support\/discord/i, 'Discord App Data'],
  [/\/Library\/Logs/i, 'System Logs'],
  [/\/Library\/Caches\/CloudKit/i, 'iCloud Cache'],
  [/\/Library\/Caches\/com\.apple\.Safari/i, 'Safari Cache'],
  [/\/\.Trash/i, 'Trash'],
  [/\/Downloads\//i, 'Downloads'],
  [/\/Library\/Mail/i, 'Mail App Data'],
  [/\/Music\/Music\/Media/i, 'Music Library'],
  [/\/Photos Library/i, 'Photos Library'],
  [/\/Library\/Application Support\/MobileSync/i, 'iOS Backups'],
  [/\/Library\/Containers/i, 'App Sandbox Data'],
  [/\/\.continue/i, 'Continue AI Cache'],
  [/\/\.vscode/i, 'VS Code Settings'],
  [/\/.local\/share\/Trash/i, 'Trash (Linux)'],
];

export function describePath(path: string): string | null {
  for (const [pattern, description] of PATH_DESCRIPTIONS) {
    if (pattern.test(path)) return description;
  }
  return null;
}

// --- Formatting shared by the menu-bar panel --------------------------------
// These mirror the Rust side (`categorias::tamano` and its rate twin), so the
// panel and the native menu write the same figure the same way. Cases live in
// `fixtures/*.json`, which both test suites read. Spanish is the default and
// writes a decimal comma; English writes a decimal point.

const KIB = 1024;
const MIB = KIB * 1024;
const GIB = MIB * 1024;

/** The two languages the figures are written in. */
export type IdiomaCifras = 'es' | 'en';

/** A number with a decimal comma (es) or point (en). */
export function formatoNumero(n: number, decimales = 0, idioma: IdiomaCifras = 'es'): string {
  const s = n.toFixed(decimales);
  return idioma === 'en' ? s : s.replace('.', ',');
}

/**
 * A size as the menu writes it: whole gigabytes from 10 GB, one decimal
 * between 1 and 10 GB, whole megabytes below.
 */
export function formatoTamano(bytes: number, idioma: IdiomaCifras = 'es'): string {
  const b = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  const g = b / GIB;
  if (g >= 10) return `${g.toFixed(0)} GB`;
  if (g >= 1) return `${formatoNumero(g, 1, idioma)} GB`;
  return `${Math.floor(b / MIB)} MB`;
}

/**
 * A transfer rate in bytes per second: "0 KB/s", "850 KB/s", "12,4 MB/s",
 * "1,2 GB/s". Kilobytes are whole; megabytes keep one decimal below 100.
 */
export function formatoTasa(bytesPorSegundo: number, idioma: IdiomaCifras = 'es'): string {
  const b = Number.isFinite(bytesPorSegundo) && bytesPorSegundo > 0 ? bytesPorSegundo : 0;
  const kb = Math.round(b / KIB);
  if (kb < 1000) return `${kb} KB/s`;
  const mb = b / MIB;
  if (mb < 100) {
    // 99.96 MB/s would print "100,0": jump to the whole-number form instead.
    const una = Math.round(mb * 10) / 10;
    return una < 100 ? `${formatoNumero(una, 1, idioma)} MB/s` : `${una.toFixed(0)} MB/s`;
  }
  if (Math.round(mb) < 1000) return `${Math.round(mb)} MB/s`;
  return `${formatoNumero(b / GIB, 1, idioma)} GB/s`;
}

/** A lifetime total (data written to a disk): terabytes from 1 TB. */
export function formatoTotal(bytes: number, idioma: IdiomaCifras = 'es'): string {
  const b = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  const t = b / (GIB * 1024);
  if (t >= 1) return `${formatoNumero(t, t >= 100 ? 0 : 1, idioma)} TB`;
  return formatoTamano(b, idioma);
}

/**
 * An integer for counts. Spanish (RAE): no separator for four digits, a space
 * every three from five ("12 000"). English: a comma every three ("1,200").
 */
export function formatoEntero(n: number, idioma: IdiomaCifras = 'es'): string {
  const s = Math.round(n).toString();
  if (idioma === 'en') return s.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return s.length <= 4 ? s : s.replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
}

/** A percentage: "40 %" in Spanish, "40%" in English. */
export function formatoPorcentaje(n: number, decimales = 0, idioma: IdiomaCifras = 'es'): string {
  return `${formatoNumero(n, decimales, idioma)}${idioma === 'en' ? '' : ' '}%`;
}
