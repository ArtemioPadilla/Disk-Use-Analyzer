// The panel's own words, in Spanish and English. The language comes from Rust
// in `EstadoPanel.idioma`; until the first state arrives, from the webview.
// Texts that Rust sends (group titles, rule titles, menu figures) arrive
// already written in the right language and are not translated here.
//
// `en` is typed as `Textos`, so a key missing in either language does not
// compile; `textos.test.ts` checks the same at run time.

import { createContext, useContext } from 'react';
import {
  formatoEntero,
  formatoNumero,
  formatoPorcentaje,
  formatoTamano,
  formatoTasa,
  formatoTotal,
} from '../lib/format';
import type {
  Alimentacion,
  CondicionBateria,
  Consecuencia,
  GrupoTemperatura,
  Nivel,
  Pestana,
  TipoInterfaz,
  Veredicto,
  VolumenPanel,
} from './tipos';

export type Idioma = 'es' | 'en';

type Tono = 'ok' | 'aviso' | 'critico';

function cifras(idioma: Idioma) {
  return {
    tamano: (b: number) => formatoTamano(b, idioma),
    tasa: (b: number) => formatoTasa(b, idioma),
    total: (b: number) => formatoTotal(b, idioma),
    entero: (n: number) => formatoEntero(n, idioma),
    numero: (n: number, decimales = 0) => formatoNumero(n, decimales, idioma),
    pct: (n: number, decimales = 0) => formatoPorcentaje(n, decimales, idioma),
  };
}

const es = {
  ...cifras('es'),

  // App, header and footer
  enPausa: 'En pausa',
  datosIlegibles: 'El panel recibió datos que no entiende. Actualiza la app.',
  midiendo: 'Midiendo…',
  hayVersionNueva: 'Hay una versión nueva',
  abrirAnalizador: 'Abrir analizador completo',
  avisos: 'Avisos…',
  masOpciones: 'Más opciones',
  sinMenu: 'clic derecho en el icono para más opciones',
  version: (v: string) => `Versión ${v}`,

  // Tabs
  secciones: 'Secciones',
  pestana: {
    disco: 'Disco',
    actividad: 'Actividad',
    memoria: 'Memoria',
    cpu: 'CPU',
    red: 'Red',
    sistema: 'Sistema',
  } as Record<Pestana, string>,

  // Rows and buttons
  nivel: {
    ok: { texto: 'Bien', tono: 'ok' },
    aviso: { texto: 'Poco espacio', tono: 'aviso' },
    critico: { texto: 'Casi lleno', tono: 'critico' },
  } as Record<Nivel, { texto: string; tono: Tono }>,
  liberar: 'Liberar…',
  consecuencia: {
    regenera: 'vuelve sola',
    redescarga: 'hay que descargarla',
    permanente: 'a la papelera',
  } as Record<Consecuencia, string>,
  pideAdmin: 'Pide la contraseña de administrador',
  pideAdminLector: ' (pide la contraseña de administrador)',
  abrirMonitor: 'Abrir Monitor de Actividad',
  mostrarEnFinder: 'Mostrar en Finder',
  cerrarApp: 'Cerrar…',
  sinDatos: 'sin datos',
  sinMedir: 'sin medir',
  ultimas24h: 'Últimas 24 h',
  swap: 'Swap',

  // Disco
  sinAcceso: 'hace falta Acceso total al disco',
  dias: (n: number) => {
    if (n < 1) return 'menos de 1 día';
    const d = Math.round(n);
    return `~${d} ${d === 1 ? 'día' : 'días'}`;
  },
  libreDos: (libre: string) => `Libre: ${libre}`,
  etiquetaDisco: (libre: string, total: string, pct: string) => `Disco: ${libre} libres de ${total}, ${pct} usado`,
  libres: 'libres',
  libre: 'Libre',
  purgable: 'Purgable',
  purgablePista: 'macOS lo libera cuando quiere',
  usado: 'Usado',
  estado: 'Estado',
  seLlenaEn: 'Se llena en',
  proyeccion: 'Proyección',
  limpieza: 'Limpieza',
  limpiezaDe: (cifra: string) => `Limpieza: ${cifra}`,
  historialEtiqueta: (desde: string | null, hasta: string | null, limpiezas: number, huecos: boolean) =>
    (desde !== null && hasta !== null
      ? `Espacio libre en las últimas 24 h: de ${desde} a ${hasta}`
      : 'Espacio libre en las últimas 24 h: sin datos') +
    (limpiezas ? `, ${limpiezas} ${limpiezas === 1 ? 'limpieza' : 'limpiezas'}` : '') +
    (huecos ? ', con huecos sin medir' : ''),
  verHistorial: 'Ver historial…',
  desglose: 'Desglose',
  tipoVolumen: {
    arranque: 'Arranque',
    interno: 'Interno',
    externo: 'Externo',
    red: 'Red',
    imagen: 'Imagen de disco',
  } as Record<VolumenPanel['tipo'], string>,
  volumenes: 'Volúmenes',
  sistemaDeArchivos: 'Sistema de archivos',
  conexion: 'Conexión',
  modelo: 'Modelo',
  cifrado: 'Cifrado',
  si: 'Sí',
  no: 'No',
  libresDe: (libre: string, total: string) => `${libre} de ${total} libres`,
  noResponde: 'No responde: las cifras pueden ser antiguas',
  actividadDe: (nombre: string) => `Actividad de ${nombre} en los últimos 2 min`,
  veredicto: {
    buena: { texto: 'Buena', tono: 'ok' },
    desgastada: { texto: 'Desgastada', tono: 'aviso' },
    revisar: { texto: 'Revisar', tono: 'critico' },
  } as Record<Veredicto, { texto: string; tono: Tono }>,
  salud: 'Salud',
  sinSalud: 'Este disco no informa de su salud',
  datosEscritos: 'Datos escritos',
  datosLeidos: 'Datos leídos',
  temperatura: 'Temperatura',
  horasDeUso: 'Horas de uso',
  encendidos: 'Encendidos',
  apagadosInesperados: 'Apagados inesperados',
  erroresDeMedio: 'Errores de medio',
  repuesto: 'Repuesto',
  repuestoMinimo: (repuesto: string, minimo: string) => `${repuesto} (mínimo ${minimo})`,
  deVida: 'de vida',
  enUso: 'En uso',
  queOcupa: 'Qué ocupa',
  soloLoSeguro: 'Solo lo que vuelve solo; nada de tus archivos',
  desarrollo: 'Desarrollo',
  analisis: 'Análisis',

  // Actividad
  lectura: 'Lectura',
  escritura: 'Escritura',
  ultimos2min: 'Últimos 2 min',
  actividadDelDisco: 'Actividad del disco en los últimos 2 min',
  resumenEspejo: (que: string, lectura: string, escritura: string) =>
    `${que}: lectura hasta ${lectura}, escritura hasta ${escritura}`,
  discos: 'Discos',
  sinMuestra: 'Sin muestra',
  desdeElArranque: (leidos: string, escritos: string) => `Desde el arranque: ${leidos} leídos · ${escritos} escritos`,
  quienUsaElDisco: 'Quién usa el disco',
  ningunaApp: 'Ninguna app lee ni escribe ahora',
  appsQueLeen: 'Apps que más leen o escriben',
  procesosSinPermisos: 'Los procesos del sistema no se pueden medir sin permisos',

  // Cpu
  entre: (que: string, min: string, max: string) => `${que}: entre ${min} y ${max}`,
  procesadorEnUso: (pct: string) => `Procesador: ${pct} en uso`,
  enUsoMinuscula: 'en uso',
  nucleos: 'Núcleos',
  uso: 'Uso',
  usoReciente: 'Uso reciente del procesador',
  reciente: 'Reciente',
  usoUltimas24h: 'Uso del procesador en las últimas 24 h',
  cargaMedia: 'Carga media',
  appsQueMasConsumen: 'Apps que más consumen',
  appsQueMasProcesador: 'Apps que más procesador consumen',

  // GPU (S6), in the Cpu tab
  gpu: 'GPU',
  gpuN: (n: number) => `GPU ${n}`,
  usoGpuReciente: (nombre: string) => `Uso reciente de ${nombre}`,
  renderizado: 'Renderizado',
  teselado: 'Teselado',
  consumoGpu: 'Consumo de la GPU',
  neuralEngine: 'Neural Engine',
  vatios: (w: string) => `${w} W`,

  // Temperatures and fans (S5), in the Sistema tab
  temperaturas: 'Temperaturas',
  grupoTemperatura: {
    cpu: 'CPU',
    cpu_rendimiento: 'Núcleos de rendimiento',
    cpu_eficiencia: 'Núcleos de eficiencia',
    gpu: 'GPU',
    chip: 'Chip',
    ssd: 'SSD',
    bateria: 'Batería',
    otros: 'Otros',
  } as Record<GrupoTemperatura, string>,
  grados: (c: string) => `${c} °C`,
  maximaDe: (c: string) => `máx. ${c}`,
  temperaturaDe: (grupo: string, media: string, maxima: string) => `${grupo}: ${media}, la más alta ${maxima}`,
  ventiladores: 'Ventiladores',
  ventilador: 'Ventilador',
  ventiladorN: (n: number) => `Ventilador ${n}`,
  rpm: (n: string) => `${n} rpm`,
  rangoRpm: (min: string, max: string) => `de ${min} a ${max} rpm`,
  sinSensores: 'Este Mac no informa de sus temperaturas ni de sus ventiladores.',

  // Memoria
  presion: {
    normal: { texto: 'Normal', tono: 'ok' },
    aviso: { texto: 'Alta', tono: 'aviso' },
    critica: { texto: 'Crítica', tono: 'critico' },
  } as Record<'normal' | 'aviso' | 'critica', { texto: string; tono: Tono }>,
  deA: (desde: string, hasta: string) => `de ${desde} a ${hasta}`,
  parteMemoria: { app: 'App', wired: 'Wired', comprimida: 'Comprimida', cache: 'Caché', libre: 'Libre' },
  cacheYLibre: (cache: string, libre: string) => `Caché: ${cache}; libre: ${libre}`,
  etiquetaMemoria: (pct: string, usada: string, total: string) => `Memoria: ${pct} usada, ${usada} de ${total}`,
  usadaMinuscula: 'usada',
  usada: 'Usada',
  deTotal: (total: string) => `de ${total}`,
  presionTitulo: 'Presión',
  memoriaUltimas24h: (memoria: string, swap: string) => `Memoria usada en las últimas 24 h: ${memoria}; swap ${swap}`,
  detalles: 'Detalles',
  repartoMemoria: (partes: string) => `Reparto de la memoria: ${partes}`,
  appsQueMasUsan: 'Apps que más usan',
  appsQueMasMemoria: 'Apps que más memoria usan',

  // Sistema: battery (S4) and devices (S7)
  bateria: 'Batería',
  alimentacion: {
    cargando: 'Cargando',
    adaptador: 'Con adaptador',
    bateria: 'Con batería',
  } as Record<Alimentacion, string>,
  alimentacionCorta: {
    cargando: 'cargando',
    adaptador: 'conectada',
    bateria: 'con batería',
  } as Record<Alimentacion, string>,
  etiquetaBateria: (pct: string, estado: string | null) => `Batería: ${pct}${estado ? `, ${estado}` : ''}`,
  hastaVaciarse: 'Hasta vaciarse',
  hastaLlenarse: 'Hasta llenarse',
  calculando: 'Calculando…',
  duracion: (min: number) => {
    const h = Math.floor(min / 60);
    const m = Math.round(min % 60);
    return h ? `${h} h ${m} min` : `${m} min`;
  },
  saludBateria: 'Salud de la batería',
  capacidadMaximaMinuscula: 'capacidad máxima',
  capacidad: 'Capacidad',
  mahDe: (max: string, diseno: string) => `${max} de ${diseno} mAh`,
  mah: (n: string) => `${n} mAh`,
  ciclos: 'Ciclos',
  adaptador: 'Adaptador',
  condicion: 'Condición',
  condicionValor: {
    normal: { texto: 'Normal', tono: 'ok' },
    revisar: { texto: 'Se recomienda revisión', tono: 'aviso' },
    fallo: { texto: 'Fallo permanente', tono: 'critico' },
  } as Record<CondicionBateria, { texto: string; tono: Tono }>,
  dispositivos: 'Dispositivos',
  izquierdo: 'Izq.',
  derecho: 'Der.',
  estuche: 'Estuche',
  nivelesDe: (nombre: string, niveles: string) => `${nombre}: ${niveles}`,
  sinBateriaNiDispositivos: 'Este Mac no tiene batería y ningún dispositivo conectado informa de la suya.',
  sinDispositivos: 'Ningún dispositivo conectado informa de su batería.',
  pistaAuriculares: 'Para ver los auriculares: Ajustes › Sistema › Incluir auriculares.',
  // Red
  bajada: 'Bajada',
  subida: 'Subida',
  traficoDeRed: 'Tráfico de red en los últimos 2 min',
  resumenRed: (que: string, bajada: string, subida: string) => `${que}: bajada hasta ${bajada}, subida hasta ${subida}`,
  sinConexion: 'Sin conexión',
  interfaz: 'Interfaz',
  tipoInterfaz: { wifi: 'Wi-Fi', ethernet: 'Ethernet', otra: 'Otra' } as Record<TipoInterfaz, string>,
  redWifi: 'Red Wi-Fi',
  sinPermisoUbicacion: 'Sin permiso de Ubicación',
  sinWifi: 'Sin red Wi-Fi',
  router: 'Router',
  latencia: 'Latencia al router',
  milisegundos: (n: string) => `${n} ms`,
  sinRespuesta: 'sin respuesta',
  ipPublica: 'IP pública',
  consultando: 'consultando…',
  interfaces: 'Interfaces',
  principal: 'principal',
  enTotal: (bajados: string, subidos: string) => `En total: ${bajados} recibidos · ${subidos} enviados`,
  quienUsaLaRed: 'Quién usa la red',
  ningunaAppRed: 'Ninguna app usa la red ahora',
  appsQueMasRed: 'Apps que más usan la red',

  // Welcome
  pasos: ['Bienvenida', 'Acceso total al disco', 'Avisos', 'Actualizaciones', 'Qué enseñar'],
  pasoDe: (n: number, total: number) => `Paso ${n} de ${total}`,
  bienvenida1: 'Vigila el espacio de tu disco desde la barra de menús y te dice qué puedes liberar sin perder nada.',
  bienvenida2: 'Nada se borra sin que lo confirmes, y siempre sabrás qué vuelve solo y qué no.',
  accesoExplica:
    'Para medir Docker y tus archivos, macOS pide el Acceso total al disco. Sin él, esas cifras salen como «sin medir».',
  concedido: '✓ Concedido',
  abrirAjustes: 'Abrir Ajustes del Sistema',
  seMarcaSolo: 'Se marca solo cuando vuelvas a abrir la app.',
  avisosExplica: 'Un aviso cuando quede poco espacio o el disco informe de un problema. Nada más.',
  permitirAvisos: 'Permitir avisos',
  actualizacionesExplica: '¿Buscar versiones nuevas automáticamente? Solo consulta GitHub; nada de tu Mac sale de él.',
  buscarActualizaciones: 'Buscar actualizaciones',
  elegido: ' (elegido)',
  queEnsenarExplica: 'Elige qué enseña el panel. Se cambia después en el menú, en Ajustes › Secciones.',
  queEnsenar: 'Qué enseñar',
  atras: 'Atrás',
  terminar: 'Terminar',
  siguiente: 'Siguiente',
};

export type Textos = typeof es;

const en: Textos = {
  ...cifras('en'),

  enPausa: 'Paused',
  datosIlegibles: 'The panel received data it does not understand. Update the app.',
  midiendo: 'Measuring…',
  hayVersionNueva: 'A new version is available',
  abrirAnalizador: 'Open full analyzer',
  avisos: 'Alerts…',
  masOpciones: 'More options',
  sinMenu: 'right-click the icon for more options',
  version: (v: string) => `Version ${v}`,

  secciones: 'Sections',
  pestana: {
    disco: 'Disk',
    actividad: 'Activity',
    memoria: 'Memory',
    cpu: 'CPU',
    red: 'Network',
    sistema: 'System',
  },

  nivel: {
    ok: { texto: 'Good', tono: 'ok' },
    aviso: { texto: 'Low on space', tono: 'aviso' },
    critico: { texto: 'Almost full', tono: 'critico' },
  },
  liberar: 'Free up…',
  consecuencia: {
    regenera: 'comes back by itself',
    redescarga: 'must be downloaded again',
    permanente: 'gone for good',
  },
  pideAdmin: 'Asks for the administrator password',
  pideAdminLector: ' (asks for the administrator password)',
  abrirMonitor: 'Open Activity Monitor',
  mostrarEnFinder: 'Show in Finder',
  cerrarApp: 'Quit…',
  sinDatos: 'no data',
  sinMedir: 'not measured',
  ultimas24h: 'Last 24 h',
  swap: 'Swap',

  sinAcceso: 'needs Full Disk Access',
  dias: (n: number) => {
    if (n < 1) return 'less than 1 day';
    const d = Math.round(n);
    return `~${d} ${d === 1 ? 'day' : 'days'}`;
  },
  libreDos: (libre: string) => `Free: ${libre}`,
  etiquetaDisco: (libre: string, total: string, pct: string) => `Disk: ${libre} free of ${total}, ${pct} used`,
  libres: 'free',
  libre: 'Free',
  purgable: 'Purgeable',
  purgablePista: 'macOS frees it when it needs to',
  usado: 'Used',
  estado: 'Status',
  seLlenaEn: 'Full in',
  proyeccion: 'Projection',
  limpieza: 'Cleanup',
  limpiezaDe: (cifra: string) => `Cleanup: ${cifra}`,
  historialEtiqueta: (desde: string | null, hasta: string | null, limpiezas: number, huecos: boolean) =>
    (desde !== null && hasta !== null
      ? `Free space over the last 24 h: from ${desde} to ${hasta}`
      : 'Free space over the last 24 h: no data') +
    (limpiezas ? `, ${limpiezas} ${limpiezas === 1 ? 'cleanup' : 'cleanups'}` : '') +
    (huecos ? ', with unmeasured gaps' : ''),
  verHistorial: 'View history…',
  desglose: 'Breakdown',
  tipoVolumen: {
    arranque: 'Startup',
    interno: 'Internal',
    externo: 'External',
    red: 'Network',
    imagen: 'Disk image',
  },
  volumenes: 'Volumes',
  sistemaDeArchivos: 'File system',
  conexion: 'Connection',
  modelo: 'Model',
  cifrado: 'Encrypted',
  si: 'Yes',
  no: 'No',
  libresDe: (libre: string, total: string) => `${libre} free of ${total}`,
  noResponde: 'Not responding: figures may be out of date',
  actividadDe: (nombre: string) => `${nombre} activity over the last 2 min`,
  veredicto: {
    buena: { texto: 'Good', tono: 'ok' },
    desgastada: { texto: 'Worn', tono: 'aviso' },
    revisar: { texto: 'Check it', tono: 'critico' },
  },
  salud: 'Health',
  sinSalud: 'This disk does not report its health',
  datosEscritos: 'Data written',
  datosLeidos: 'Data read',
  temperatura: 'Temperature',
  horasDeUso: 'Power-on hours',
  encendidos: 'Power cycles',
  apagadosInesperados: 'Unexpected shutdowns',
  erroresDeMedio: 'Media errors',
  repuesto: 'Spare',
  repuestoMinimo: (repuesto: string, minimo: string) => `${repuesto} (minimum ${minimo})`,
  deVida: 'life left',
  enUso: 'In use',
  queOcupa: 'What takes up space',
  soloLoSeguro: 'Only what comes back by itself; none of your files',
  desarrollo: 'Development',
  analisis: 'Analysis',

  lectura: 'Read',
  escritura: 'Write',
  ultimos2min: 'Last 2 min',
  actividadDelDisco: 'Disk activity over the last 2 min',
  resumenEspejo: (que: string, lectura: string, escritura: string) =>
    `${que}: reads up to ${lectura}, writes up to ${escritura}`,
  discos: 'Disks',
  sinMuestra: 'No sample',
  desdeElArranque: (leidos: string, escritos: string) => `Since startup: ${leidos} read · ${escritos} written`,
  quienUsaElDisco: 'Who is using the disk',
  ningunaApp: 'No app is reading or writing right now',
  appsQueLeen: 'Apps reading or writing the most',
  procesosSinPermisos: 'System processes cannot be measured without permissions',

  entre: (que: string, min: string, max: string) => `${que}: between ${min} and ${max}`,
  procesadorEnUso: (pct: string) => `Processor: ${pct} in use`,
  enUsoMinuscula: 'in use',
  nucleos: 'Cores',
  uso: 'Usage',
  usoReciente: 'Recent processor usage',
  reciente: 'Recent',
  usoUltimas24h: 'Processor usage over the last 24 h',
  cargaMedia: 'Load average',
  appsQueMasConsumen: 'Top apps',
  appsQueMasProcesador: 'Apps using the most processor',

  gpu: 'GPU',
  gpuN: (n: number) => `GPU ${n}`,
  usoGpuReciente: (nombre: string) => `Recent ${nombre} usage`,
  renderizado: 'Renderer',
  teselado: 'Tiler',
  consumoGpu: 'GPU power',
  neuralEngine: 'Neural Engine',
  vatios: (w: string) => `${w} W`,

  temperaturas: 'Temperatures',
  grupoTemperatura: {
    cpu: 'CPU',
    cpu_rendimiento: 'Performance cores',
    cpu_eficiencia: 'Efficiency cores',
    gpu: 'GPU',
    chip: 'Chip',
    ssd: 'SSD',
    bateria: 'Battery',
    otros: 'Other',
  },
  grados: (c: string) => `${c} °C`,
  maximaDe: (c: string) => `max. ${c}`,
  temperaturaDe: (grupo: string, media: string, maxima: string) => `${grupo}: ${media}, hottest ${maxima}`,
  ventiladores: 'Fans',
  ventilador: 'Fan',
  ventiladorN: (n: number) => `Fan ${n}`,
  rpm: (n: string) => `${n} rpm`,
  rangoRpm: (min: string, max: string) => `${min} to ${max} rpm`,
  sinSensores: 'This Mac does not report its temperatures or its fans.',

  presion: {
    normal: { texto: 'Normal', tono: 'ok' },
    aviso: { texto: 'High', tono: 'aviso' },
    critica: { texto: 'Critical', tono: 'critico' },
  },
  deA: (desde: string, hasta: string) => `from ${desde} to ${hasta}`,
  parteMemoria: { app: 'App', wired: 'Wired', comprimida: 'Compressed', cache: 'Cached', libre: 'Free' },
  cacheYLibre: (cache: string, libre: string) => `Cached: ${cache}; free: ${libre}`,
  etiquetaMemoria: (pct: string, usada: string, total: string) => `Memory: ${pct} used, ${usada} of ${total}`,
  usadaMinuscula: 'used',
  usada: 'Used',
  deTotal: (total: string) => `of ${total}`,
  presionTitulo: 'Pressure',
  memoriaUltimas24h: (memoria: string, swap: string) => `Memory used over the last 24 h: ${memoria}; swap ${swap}`,
  detalles: 'Details',
  repartoMemoria: (partes: string) => `Memory breakdown: ${partes}`,
  appsQueMasUsan: 'Top apps',
  appsQueMasMemoria: 'Apps using the most memory',

  bateria: 'Battery',
  alimentacion: {
    cargando: 'Charging',
    adaptador: 'On power adapter',
    bateria: 'On battery',
  },
  alimentacionCorta: {
    cargando: 'charging',
    adaptador: 'plugged in',
    bateria: 'on battery',
  },
  etiquetaBateria: (pct: string, estado: string | null) => `Battery: ${pct}${estado ? `, ${estado}` : ''}`,
  hastaVaciarse: 'Until empty',
  hastaLlenarse: 'Until full',
  calculando: 'Calculating…',
  duracion: (min: number) => {
    const h = Math.floor(min / 60);
    const m = Math.round(min % 60);
    return h ? `${h} h ${m} min` : `${m} min`;
  },
  saludBateria: 'Battery health',
  capacidadMaximaMinuscula: 'maximum capacity',
  capacidad: 'Capacity',
  mahDe: (max: string, diseno: string) => `${max} of ${diseno} mAh`,
  mah: (n: string) => `${n} mAh`,
  ciclos: 'Cycle count',
  adaptador: 'Power adapter',
  condicion: 'Condition',
  condicionValor: {
    normal: { texto: 'Normal', tono: 'ok' },
    revisar: { texto: 'Service recommended', tono: 'aviso' },
    fallo: { texto: 'Permanent failure', tono: 'critico' },
  },
  dispositivos: 'Devices',
  izquierdo: 'L',
  derecho: 'R',
  estuche: 'Case',
  nivelesDe: (nombre: string, niveles: string) => `${nombre}: ${niveles}`,
  sinBateriaNiDispositivos: 'This Mac has no battery, and no connected device reports one.',
  sinDispositivos: 'No connected device reports its battery.',
  pistaAuriculares: 'To see headphones: Settings › System › Include Headphones.',
  bajada: 'Download',
  subida: 'Upload',
  traficoDeRed: 'Network traffic over the last 2 min',
  resumenRed: (que: string, bajada: string, subida: string) => `${que}: download up to ${bajada}, upload up to ${subida}`,
  sinConexion: 'Not connected',
  interfaz: 'Interface',
  tipoInterfaz: { wifi: 'Wi-Fi', ethernet: 'Ethernet', otra: 'Other' },
  redWifi: 'Wi-Fi network',
  sinPermisoUbicacion: 'No Location permission',
  sinWifi: 'Not on Wi-Fi',
  router: 'Router',
  latencia: 'Latency to router',
  milisegundos: (n: string) => `${n} ms`,
  sinRespuesta: 'no reply',
  ipPublica: 'Public IP',
  consultando: 'asking…',
  interfaces: 'Interfaces',
  principal: 'primary',
  enTotal: (bajados: string, subidos: string) => `In total: ${bajados} received · ${subidos} sent`,
  quienUsaLaRed: 'Who is using the network',
  ningunaAppRed: 'No app is using the network right now',
  appsQueMasRed: 'Apps using the network the most',

  pasos: ['Welcome', 'Full Disk Access', 'Alerts', 'Updates', 'What to show'],
  pasoDe: (n: number, total: number) => `Step ${n} of ${total}`,
  bienvenida1: 'Keeps an eye on your disk space from the menu bar and tells you what you can free up without losing anything.',
  bienvenida2: 'Nothing is deleted until you confirm it, and you will always know what comes back by itself and what does not.',
  accesoExplica:
    'To measure Docker and your files, macOS asks for Full Disk Access. Without it, those figures show as “not measured”.',
  concedido: '✓ Granted',
  abrirAjustes: 'Open System Settings',
  seMarcaSolo: 'It is ticked by itself the next time you open the app.',
  avisosExplica: 'An alert when space runs low or the disk reports a problem. Nothing else.',
  permitirAvisos: 'Allow alerts',
  actualizacionesExplica: 'Check for new versions automatically? It only asks GitHub; nothing on your Mac leaves it.',
  buscarActualizaciones: 'Check for updates',
  elegido: ' (selected)',
  queEnsenarExplica: 'Choose what the panel shows. You can change it later in the menu, under Settings › Sections.',
  queEnsenar: 'What to show',
  atras: 'Back',
  terminar: 'Finish',
  siguiente: 'Next',
};

export const TEXTOS: Record<Idioma, Textos> = { es, en };

/** "es…" is Spanish; any other language is English. */
export function idiomaDe(etiqueta: string | null | undefined): Idioma {
  return etiqueta && etiqueta.toLowerCase().startsWith('es') ? 'es' : 'en';
}

/** The webview's language, used only until Rust sends its own. */
export function idiomaDelSistema(): Idioma {
  return typeof navigator === 'undefined' ? 'es' : idiomaDe(navigator.language);
}

/** Spanish unless App says otherwise, so a piece rendered alone is Spanish. */
export const IdiomaContexto = createContext<Idioma>('es');

export function useTextos(): Textos {
  return TEXTOS[useContext(IdiomaContexto)];
}
