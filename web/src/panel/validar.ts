// Runtime check of what Rust sends against `tipos.ts`.
//
// The types are erased at runtime, so a field Rust renamed would reach the
// components as `undefined` and render as a blank or, worse, as a 0. This
// walks the payload against a hand-written schema that mirrors `tipos.ts`
// and returns every problem with its path. Extra keys are allowed (Rust may
// be newer than the panel); missing keys and wrong JSON types are not.

import type { EstadoPanel } from './tipos';

type Esquema =
  | 'texto'
  | 'numero'
  | 'booleano'
  | { nulo: Esquema }
  | { lista: Esquema }
  | { objeto: Record<string, Esquema> }
  | { uno: readonly (string | number)[] }
  | { tupla: Esquema[] }
  | { segun: string; casos: Record<string, Record<string, Esquema>> };

const nulo = (e: Esquema): Esquema => ({ nulo: e });
const lista = (e: Esquema): Esquema => ({ lista: e });
const objeto = (o: Record<string, Esquema>): Esquema => ({ objeto: o });
const uno = (...v: (string | number)[]): Esquema => ({ uno: v });

const CONSECUENCIA = uno('regenera', 'redescarga', 'permanente');
const PESTANA = uno('disco', 'actividad', 'memoria', 'cpu', 'red', 'sistema');

const ACCION = objeto({
  id: 'texto',
  titulo: 'texto',
  detalle: nulo('texto'),
  bytes: nulo('numero'),
  consecuencia: nulo(CONSECUENCIA),
  admin: 'booleano',
  habilitada: 'booleano',
});

const FILA: Esquema = {
  segun: 'tipo',
  casos: {
    texto: { texto: 'texto' },
    accion: { accion: ACCION },
    separador: {},
  },
};

const PUNTO = objeto({ t: 'numero', v: nulo('numero') });
const TASA = objeto({ lectura: 'numero', escritura: 'numero' });
const TASA_RED = objeto({ bajada: 'numero', subida: 'numero' });
const TIPO_INTERFAZ = uno('wifi', 'ethernet', 'otra');

const ESTADO: Esquema = objeto({
  version: uno(1),
  idioma: uno('es', 'en'),
  pestanas: lista(PESTANA),
  pausado: 'booleano',
  disco: objeto({
    total: 'numero',
    libre: 'numero',
    purgable: 'numero',
    usado: 'numero',
    porcentaje: 'numero',
    estado: uno('ok', 'aviso', 'critico'),
    categorias: lista(
      objeto({
        id: uno('docker', 'caches', 'tuyo', 'resto'),
        nombre: 'texto',
        bytes: nulo('numero'),
        color: 'texto',
      }),
    ),
    dias_hasta_lleno: nulo('numero'),
  }),
  grupos: lista(
    objeto({
      id: 'texto',
      titulo: 'texto',
      resumen: nulo('texto'),
      color: nulo('texto'),
      filas: lista(FILA),
    }),
  ),
  liberar_seguro: nulo(ACCION),
  desglose: lista('texto'),
  swap: objeto({ bytes: nulo('numero'), texto: 'texto', filas: lista(FILA) }),
  analisis: objeto({
    modo: uno('inactivo', 'analizando', 'limpiando'),
    titulo: 'texto',
    detalle: nulo('texto'),
    fraccion: nulo('numero'),
    acciones: lista(ACCION),
  }),
  volumenes: nulo(
    lista(
      objeto({
        id: 'texto',
        nombre: 'texto',
        tipo: uno('arranque', 'interno', 'externo', 'red', 'imagen'),
        fs: 'texto',
        total: 'numero',
        libre: 'numero',
        cifrado: nulo('booleano'),
        protocolo: nulo('texto'),
        modelo: nulo('texto'),
        disco: nulo('texto'),
        sin_respuesta: 'booleano',
        acciones: lista(ACCION),
      }),
    ),
  ),
  actividad: nulo(
    objeto({
      actual: nulo(TASA),
      serie: lista(nulo(TASA)),
      discos: lista(
        objeto({
          id: 'texto',
          nombre: 'texto',
          volumenes: lista('texto'),
          actual: nulo(TASA),
          serie: lista(nulo(TASA)),
          leidos_total: 'numero',
          escritos_total: 'numero',
        }),
      ),
      apps: nulo(
        lista(
          objeto({
            id: 'texto',
            nombre: 'texto',
            lectura: 'numero',
            escritura: 'numero',
            ver: nulo('texto'),
          }),
        ),
      ),
      apps_incompletas: 'booleano',
      monitor: nulo('texto'),
    }),
  ),
  salud: nulo(
    objeto({
      disponible: 'booleano',
      nombre: nulo('texto'),
      vida_restante: nulo('numero'),
      veredicto: nulo(uno('buena', 'desgastada', 'revisar')),
      escrito: nulo('numero'),
      leido: nulo('numero'),
      temperatura_c: nulo('numero'),
      horas: nulo('numero'),
      ciclos: nulo('numero'),
      apagados_inesperados: nulo('numero'),
      errores_de_medio: nulo('numero'),
      repuesto: nulo('numero'),
      umbral_repuesto: nulo('numero'),
      avisos: lista('texto'),
    }),
  ),
  historial: nulo(
    objeto({
      libre: lista(PUNTO),
      purgable: lista(PUNTO),
      limpiezas: lista(objeto({ t: 'numero', bytes: 'numero' })),
      proyeccion: nulo(lista(PUNTO)),
      ver: nulo('texto'),
    }),
  ),
  memoria: nulo(
    objeto({
      total: 'numero',
      app: 'numero',
      wired: 'numero',
      comprimida: 'numero',
      cache: 'numero',
      libre: 'numero',
      usada: 'numero',
      presion: nulo(uno('normal', 'aviso', 'critica')),
      swap: nulo('numero'),
      apps: nulo(
        lista(objeto({ id: 'texto', nombre: 'texto', bytes: 'numero', cerrar: nulo('texto') })),
      ),
      historial: nulo(objeto({ memoria: lista(PUNTO), swap: lista(PUNTO) })),
      monitor: nulo('texto'),
    }),
  ),
  cpu: nulo(
    objeto({
      total: 'numero',
      carga: { tupla: ['numero', 'numero', 'numero'] },
      nucleos: 'numero',
      serie: lista(nulo('numero')),
      apps: nulo(lista(objeto({ id: 'texto', nombre: 'texto', porcentaje: 'numero' }))),
      historial: nulo(lista(PUNTO)),
      monitor: nulo('texto'),
      gpu: nulo(
        objeto({
          gpus: lista(
            objeto({
              id: 'texto',
              nombre: nulo('texto'),
              uso: nulo('numero'),
              renderizado: nulo('numero'),
              teselado: nulo('numero'),
              serie: lista(nulo('numero')),
            }),
          ),
          vatios_gpu: nulo('numero'),
          vatios_ane: nulo('numero'),
        }),
      ),
    }),
  ),
  sensores: nulo(
    objeto({
      temperaturas: lista(
        objeto({
          grupo: uno('cpu', 'cpu_rendimiento', 'cpu_eficiencia', 'gpu', 'chip', 'ssd', 'bateria', 'otros'),
          celsius: 'numero',
          maxima: 'numero',
          sensores: 'numero',
        }),
      ),
      ventiladores: lista(
        objeto({ numero: 'numero', rpm: nulo('numero'), minimo: nulo('numero'), maximo: nulo('numero') }),
      ),
    }),
  ),
  bateria: nulo(
    objeto({
      porcentaje: nulo('numero'),
      alimentacion: nulo(uno('cargando', 'adaptador', 'bateria')),
      minutos: nulo('numero'),
      ciclos: nulo('numero'),
      capacidad_diseno: nulo('numero'),
      capacidad_maxima: nulo('numero'),
      salud: nulo('numero'),
      temperatura_c: nulo('numero'),
      adaptador_w: nulo('numero'),
      condicion: nulo(uno('normal', 'revisar', 'fallo')),
    }),
  ),
  bluetooth: nulo(
    lista(
      objeto({
        nombre: 'texto',
        bateria: nulo('numero'),
        izquierda: nulo('numero'),
        derecha: nulo('numero'),
        estuche: nulo('numero'),
      }),
    ),
  ),
  red: nulo(
    objeto({
      actual: nulo(TASA_RED),
      serie: lista(nulo(TASA_RED)),
      interfaces: lista(
        objeto({
          id: 'texto',
          nombre: 'texto',
          tipo: TIPO_INTERFAZ,
          principal: 'booleano',
          actual: nulo(TASA_RED),
          bajados_total: 'numero',
          subidos_total: 'numero',
        }),
      ),
      conexion: nulo(
        objeto({
          interfaz: 'texto',
          nombre: 'texto',
          tipo: TIPO_INTERFAZ,
          ipv4: nulo('texto'),
          ipv6: nulo('texto'),
          router: nulo('texto'),
        }),
      ),
      latencia_ms: nulo('numero'),
      ip_publica: nulo('texto'),
      ip_publica_activa: 'booleano',
      ssid: nulo(objeto({ nombre: nulo('texto'), sin_permiso: 'booleano' })),
      apps: nulo(lista(objeto({ id: 'texto', nombre: 'texto', bajada: 'numero', subida: 'numero' }))),
      monitor: nulo('texto'),
    }),
  ),
  pie: objeto({
    analizador: nulo('texto'),
    avisos: nulo('texto'),
    version: 'texto',
    actualizacion: nulo(ACCION),
  }),
  primera_vez: nulo(
    objeto({
      acceso_total: 'booleano',
      abrir_acceso_total: 'texto',
      notificaciones: 'texto',
      actualizaciones: objeto({ activar: 'texto', desactivar: 'texto', activas: 'booleano' }),
      presets: lista(objeto({ id: 'texto', titulo: 'texto', descripcion: 'texto' })),
      terminar: 'texto',
    }),
  ),
});

/**
 * Text that looks like a path or a shell command. The panel must never
 * receive one (see `tipos.ts`); Rust has the same check over its output.
 */
const PROHIBIDO = ['/', '~', 'rm ', 'find ', 'docker '];

function esObjeto(x: unknown): x is Record<string, unknown> {
  return typeof x === 'object' && x !== null && !Array.isArray(x);
}

function revisar(x: unknown, e: Esquema, ruta: string, problemas: string[]): void {
  const donde = ruta || '(raíz)';
  if (e === 'texto') {
    if (typeof x !== 'string') {
      problemas.push(`${donde}: se esperaba texto`);
      return;
    }
    const malo = PROHIBIDO.find((p) => x.includes(p));
    if (malo) problemas.push(`${donde}: parece una ruta o un comando («${malo}»)`);
    return;
  }
  if (e === 'numero') {
    if (typeof x !== 'number' || !Number.isFinite(x)) problemas.push(`${donde}: se esperaba un número`);
    return;
  }
  if (e === 'booleano') {
    if (typeof x !== 'boolean') problemas.push(`${donde}: se esperaba verdadero o falso`);
    return;
  }
  if ('nulo' in e) {
    if (x !== null) revisar(x, e.nulo, ruta, problemas);
    return;
  }
  if ('uno' in e) {
    if (!e.uno.includes(x as string | number)) {
      problemas.push(`${donde}: valor fuera de lista (${JSON.stringify(x)})`);
    }
    return;
  }
  if ('lista' in e) {
    if (!Array.isArray(x)) {
      problemas.push(`${donde}: se esperaba una lista`);
      return;
    }
    x.forEach((v, i) => revisar(v, e.lista, `${ruta}[${i}]`, problemas));
    return;
  }
  if ('tupla' in e) {
    if (!Array.isArray(x) || x.length !== e.tupla.length) {
      problemas.push(`${donde}: se esperaba una lista de ${e.tupla.length}`);
      return;
    }
    e.tupla.forEach((sub, i) => revisar(x[i], sub, `${ruta}[${i}]`, problemas));
    return;
  }
  if (!esObjeto(x)) {
    problemas.push(`${donde}: se esperaba un objeto`);
    return;
  }
  let campos: Record<string, Esquema>;
  if ('segun' in e) {
    const caso = x[e.segun];
    if (typeof caso !== 'string' || !(caso in e.casos)) {
      problemas.push(`${ruta}.${e.segun}: valor fuera de lista (${JSON.stringify(caso)})`);
      return;
    }
    campos = e.casos[caso];
  } else {
    campos = e.objeto;
  }
  for (const [clave, sub] of Object.entries(campos)) {
    const hijo = ruta ? `${ruta}.${clave}` : clave;
    if (!(clave in x)) {
      problemas.push(`${hijo}: falta`);
      continue;
    }
    revisar(x[clave], sub, hijo, problemas);
  }
}

/** Every way `x` differs from `EstadoPanel`; empty when it matches. */
export function validar(x: unknown): string[] {
  const problemas: string[] = [];
  revisar(x, ESTADO, '', problemas);
  return problemas;
}

export function esEstadoPanel(x: unknown): x is EstadoPanel {
  return validar(x).length === 0;
}
