// Synthetic data for `npm run panel:dev` and the tests. Never measured on a
// real machine (public repo rule). Actions are logged, not run.

import type { Fuente } from './fuente';
import type { EstadoPanel } from './tipos';
import estadoJson from './fixtures/estado.json';
import primeraVezJson from './fixtures/estado-primera-vez.json';

export const ESTADO_FALSO = estadoJson as unknown as EstadoPanel;
export const ESTADO_PRIMERA_VEZ = primeraVezJson as unknown as EstadoPanel;

export interface FuenteFalsa extends Fuente {
  /** Every id passed to `accion`, in order. */
  readonly acciones: string[];
  /** Replaces the state and notifies subscribers, as Rust's event would. */
  emitir(e: EstadoPanel): void;
}

/** A copy of the main fixture, so a test can change it freely. */
export function estadoFalso(): EstadoPanel {
  return structuredClone(ESTADO_FALSO);
}

/**
 * Variants of the fixture for previews: `?escenario=` in panel:dev.
 */
const INACTIVO: EstadoPanel['analisis'] = {
  modo: 'inactivo',
  titulo: 'Sin análisis reciente',
  detalle: null,
  fraccion: null,
  acciones: [
    { id: 'analizar:disco', titulo: 'Disco completo', detalle: null, bytes: null, consecuencia: null, admin: false, habilitada: true },
    { id: 'analizar:personal', titulo: 'Carpeta personal', detalle: null, bytes: null, consecuencia: null, admin: false, habilitada: true },
    { id: 'analizar:elegir', titulo: 'Elegir carpeta…', detalle: null, bytes: null, consecuencia: null, admin: false, habilitada: true },
  ],
};

export function escenario(nombre: string | null): EstadoPanel {
  const e = estadoFalso();
  switch (nombre) {
    case 'primera-vez':
      return structuredClone(ESTADO_PRIMERA_VEZ);
    case 'sin-acceso':
      // No Full Disk Access: two categories cannot be measured.
      for (const c of e.disco.categorias) if (c.id === 'docker' || c.id === 'tuyo') c.bytes = null;
      e.analisis = INACTIVO;
      return e;
    case 'limpiando':
      e.analisis = {
        modo: 'limpiando',
        titulo: 'Liberando 2 de 5: Cachés de apps',
        detalle: '3,0 GB de 12 GB',
        fraccion: 0.25,
        acciones: [{ id: 'liberar:cancelar', titulo: 'Cancelar', detalle: null, bytes: null, consecuencia: null, admin: false, habilitada: true }],
      };
      return e;
    case 'vacio':
      // What a fresh install shows before the later stories fill their sections.
      e.liberar_seguro = null;
      e.volumenes = e.actividad = e.salud = e.historial = e.memoria = e.cpu = e.red = null;
      e.bateria = null;
      e.bluetooth = null;
      e.sensores = null;
      e.disco.dias_hasta_lleno = null;
      e.pie.actualizacion = null;
      e.analisis = INACTIVO;
      return e;
    case 'sin-bateria':
      // A desktop Mac with nothing on Bluetooth that reports a battery.
      e.bateria = null;
      e.bluetooth = [];
      return e;
    case 'intel':
      // An Intel Mac with a discrete GPU: two GPUs, no power figures, SMC
      // sensors without performance and efficiency cores (S5, S6).
      if (e.cpu) {
        e.cpu.gpu = {
          gpus: [
            { id: '1', nombre: 'Gráficos integrados', uso: 4, renderizado: null, teselado: null, serie: e.cpu.serie.map((v) => (v === null ? null : v / 5)) },
            { id: '2', nombre: 'Gráficos dedicados', uso: 37, renderizado: null, teselado: null, serie: e.cpu.serie },
          ],
          vatios_gpu: null,
          vatios_ane: null,
        };
      }
      e.sensores = {
        temperaturas: [
          { grupo: 'cpu', celsius: 71.5, maxima: 78, sensores: 8 },
          { grupo: 'gpu', celsius: 62, maxima: 62, sensores: 1 },
          { grupo: 'ssd', celsius: 41, maxima: 43, sensores: 2 },
          { grupo: 'otros', celsius: 55, maxima: 58, sensores: 2 },
        ],
        ventiladores: [{ numero: 1, rpm: 2600, minimo: 1200, maximo: 6000 }],
      };
      return e;
    case 'critico':
      e.disco.libre = 8 * 1024 ** 3;
      e.disco.purgable = 4 * 1024 ** 3;
      e.disco.porcentaje = 98;
      e.disco.estado = 'critico';
      e.disco.dias_hasta_lleno = 5;
      return e;
    default:
      return e;
  }
}

export function crearFuenteFalsa(inicial: EstadoPanel = estadoFalso(), registrar = false): FuenteFalsa {
  let actual = inicial;
  const oyentes = new Set<(e: EstadoPanel) => void>();
  const acciones: string[] = [];
  const log = (...a: unknown[]) => {
    if (registrar) console.info('[panel falso]', ...a);
  };
  return {
    acciones,
    emitir(e) {
      actual = e;
      oyentes.forEach((cb) => cb(e));
    },
    estado: () => Promise.resolve(actual),
    suscribir(cb) {
      oyentes.add(cb);
      return () => oyentes.delete(cb);
    },
    accion(id) {
      acciones.push(id);
      log('acción', id);
      return Promise.resolve();
    },
    iconoApp: () => Promise.resolve(null),
    pedirAlto: (px) => log('alto', px),
    pestana: (p) => log('pestaña', p),
    cerrar: () => log('cerrar'),
    abrirMenu: () => {
      log('menú');
      return Promise.resolve(false);
    },
  };
}
