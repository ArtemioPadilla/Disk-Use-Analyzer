import { useEffect, useRef, useState } from 'react';
import {
  api,
  ApiError,
  type MetricaMonitor,
  type PuntoMonitor,
  type RangoMonitor,
  type SerieMonitor,
} from '../lib/api';
import { t } from '../lib/i18n';
import { formatBytes } from '../lib/format';

/**
 * Charts of the history the menu-bar app records: free + purgeable space,
 * swap, disk read/write rate, battery charge, the CPU's temperature and the
 * network's rates, over 24 h, 7 d or 30 d.
 *
 * The app records battery, temperature and network once a minute while its
 * history is on, with the panel closed too (more often while the panel shows
 * them). A Mac without a battery records no battery series, and the chart is
 * left out rather than drawn empty or at zero.
 *
 * Gaps are the point of this page as much as the values: where the Mac was
 * asleep the server sends `v: null`, and that null must reach Plotly as null
 * (with `connectgaps: false`) so the line breaks. A 0 would draw a cliff to
 * "disk full", and bridging would draw a ramp across a night nobody measured.
 */

export const mensajeSinHistorial = () => t('monitor.sinHistorial');

const RANGOS: RangoMonitor[] = ['24h', '7d', '30d'];

const METRICAS: MetricaMonitor[] = [
  'libre', 'purgable', 'swap', 'lectura', 'escritura', 'bateria', 'temperatura', 'bajada', 'subida',
];

export type Series = Record<MetricaMonitor, SerieMonitor | undefined>;

// Categorical slots 1, 2 and 8 of the reference palette, light and dark steps,
// checked with the dataviz validator (CVD and contrast) on both surfaces.
const COLORES = {
  light: { azul: '#257de0', naranja: '#f47230', rojo: '#ec4647', texto: '#6b7280', rejilla: '#e5e7eb' },
  dark: { azul: '#338ced', naranja: '#e76624', rojo: '#eb6263', texto: '#9ca3af', rejilla: '#374151' },
};
type Tema = keyof typeof COLORES;

const fecha = (t: number) => new Date(t * 1000);
const tasa = (v: number) => `${formatBytes(Math.max(0, v))}/s`;
const pct = (v: number) => `${Math.round(v)} %`;
const grados = (v: number) => `${Math.round(v)} °C`;

// Cleanups are disk events: the charts that are not about the disk get none.
const SIN_MARCAS = { shapes: [], annotations: [] };

/** Splits a series at its null gap markers into runs of real values. */
export function tramos(ts: number[], ys: (number | null)[]): { t: number[]; y: number[] }[] {
  const fuera: { t: number[]; y: number[] }[] = [];
  let actual: { t: number[]; y: number[] } | null = null;
  ys.forEach((y, i) => {
    if (y === null) {
      actual = null;
      return;
    }
    if (!actual) {
      actual = { t: [], y: [] };
      fuera.push(actual);
    }
    actual.t.push(ts[i]);
    actual.y.push(y);
  });
  return fuera;
}

/**
 * Free space with purgeable stacked on top, done by hand rather than with
 * Plotly's `stackgroup`: a stack interpolates over missing values, which
 * would bridge exactly the gaps we must keep. The top line is
 * libre + purgable where both exist at that bucket, and null otherwise.
 *
 * Plotly's fills ignore `connectgaps: false` (a `tozeroy` area bridges a
 * null), so the shading is drawn per run, in fill-only traces, under the two
 * lines that carry the nulls, the hover and the legend.
 */
export function trazasEspacio(libre: PuntoMonitor[], purgable: PuntoMonitor[], tema: Tema = 'light') {
  const c = COLORES[tema];
  const purgablePorT = new Map(purgable.map((p) => [p.t, p.v]));
  const ts = libre.map((p) => p.t);
  const indice = new Map(ts.map((t, i) => [t, i]));
  const abajo = libre.map((p) => p.v);
  const arriba = libre.map((p) => {
    const pu = purgablePorT.get(p.t);
    return p.v === null || pu === null || pu === undefined ? null : p.v + pu;
  });
  const purgableReal = libre.map((p) => purgablePorT.get(p.t) ?? null);

  const relleno = (t: number[], y: number[], fill: string, color: string) => ({
    type: 'scatter', mode: 'none', x: t.map(fecha), y,
    fill, fillcolor: `${color}33`, hoverinfo: 'skip', showlegend: false,
  });
  // `tonexty` fills down to the trace right before it, so each band goes
  // straight after the area of the same run.
  const rellenos = tramos(ts, abajo).flatMap((tramo) => {
    const capa = [relleno(tramo.t, tramo.y, 'tozeroy', c.azul)];
    const enTramo = new Set(tramo.t);
    const banda = tramos(ts, arriba.map((v, i) => (enTramo.has(ts[i]) ? v : null)));
    for (const b of banda) {
      // The band needs its own floor over exactly its own buckets. It has to
      // be a fill itself (a transparent one): Plotly's `tonexty` skips a
      // previous trace that draws nothing.
      const piso = b.t.map((t) => abajo[indice.get(t)!] as number);
      capa.push({ ...relleno(b.t, piso, 'tozeroy', c.azul), fillcolor: 'rgba(0,0,0,0)' });
      capa.push(relleno(b.t, b.y, 'tonexty', c.naranja));
    }
    return capa;
  });

  return [
    ...rellenos,
    {
      type: 'scatter', mode: 'lines', name: t('monitor.libre'),
      x: ts.map(fecha),
      y: abajo,
      text: abajo.map((v) => (v === null ? '' : formatBytes(v))),
      hovertemplate: `${t('monitor.libre')}: %{text}<extra></extra>`,
      line: { color: c.azul, width: 2 },
      connectgaps: false,
    },
    {
      type: 'scatter', mode: 'lines', name: t('monitor.purgable'),
      x: ts.map(fecha),
      y: arriba,
      text: purgableReal.map((v) => (v === null ? '' : formatBytes(v))),
      hovertemplate: `${t('monitor.purgable')}: %{text}<extra></extra>`,
      line: { color: c.naranja, width: 2 },
      connectgaps: false,
    },
  ];
}

function linea(nombre: string, puntos: PuntoMonitor[], color: string, formato: (v: number) => string) {
  return {
    type: 'scatter', mode: 'lines', name: nombre,
    x: puntos.map((p) => fecha(p.t)),
    y: puntos.map((p) => p.v),
    text: puntos.map((p) => (p.v === null ? '' : formato(p.v))),
    hovertemplate: `${nombre}: %{text}<extra></extra>`,
    line: { color, width: 2 },
    connectgaps: false,
  };
}

export function trazasSwap(swap: PuntoMonitor[], tema: Tema = 'light') {
  return [linea(t('monitor.swap'), swap, COLORES[tema].azul, formatBytes)];
}

export function trazasES(lectura: PuntoMonitor[], escritura: PuntoMonitor[], tema: Tema = 'light') {
  const c = COLORES[tema];
  return [
    linea(t('monitor.lectura'), lectura, c.azul, tasa),
    linea(t('monitor.escritura'), escritura, c.rojo, tasa),
  ];
}

export function trazasBateria(bateria: PuntoMonitor[], tema: Tema = 'light') {
  return [linea(t('monitor.bateria'), bateria, COLORES[tema].azul, pct)];
}

export function trazasTemperatura(temperatura: PuntoMonitor[], tema: Tema = 'light') {
  return [linea(t('monitor.temperatura'), temperatura, COLORES[tema].rojo, grados)];
}

export function trazasRed(bajada: PuntoMonitor[], subida: PuntoMonitor[], tema: Tema = 'light') {
  const c = COLORES[tema];
  return [
    linea(t('monitor.bajada'), bajada, c.azul, tasa),
    linea(t('monitor.subida'), subida, c.naranja, tasa),
  ];
}

/** One dashed vertical line per measured cleanup, labelled with what it freed. */
export function marcasLimpieza(limpiezas: SerieMonitor['limpiezas'], tema: Tema = 'light') {
  const c = COLORES[tema];
  return {
    shapes: limpiezas.map((l) => ({
      type: 'line', xref: 'x', yref: 'paper',
      x0: fecha(l.t), x1: fecha(l.t), y0: 0, y1: 1,
      line: { color: c.texto, width: 1, dash: 'dot' },
    })),
    annotations: limpiezas.map((l) => ({
      x: fecha(l.t), xref: 'x', y: 1, yref: 'paper', yanchor: 'bottom',
      text: l.bytes ? t('monitor.limpiezaCifra', { cifra: formatBytes(l.bytes) }) : t('monitor.limpieza'),
      showarrow: false, font: { size: 10, color: c.texto },
    })),
  };
}

const conDatos = (...ps: (PuntoMonitor[] | undefined)[]) =>
  ps.some((p) => p?.some((x) => x.v !== null));

function resumen(puntos: PuntoMonitor[] | undefined, formato: (v: number) => string): string {
  const vs = (puntos ?? []).map((p) => p.v).filter((v): v is number => v !== null);
  if (vs.length === 0) return t('monitor.sinDatos');
  return t('monitor.resumen', {
    ahora: formato(vs[vs.length - 1]),
    min: formato(Math.min(...vs)),
    max: formato(Math.max(...vs)),
  });
}

// One import shared by the three charts, loaded on first use.
let plotlyCargado: Promise<any> | null = null;
const cargarPlotly = () => (plotlyCargado ??= import('plotly.js-dist-min'));

function temaActual(): Tema {
  if (typeof document === 'undefined') return 'light';
  return document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light';
}

function Grafica({ titulo, trazas, layoutExtra, formatoY, vacio, descripcion, tema }: {
  titulo: string;
  trazas: any[];
  layoutExtra: { shapes: any[]; annotations: any[] };
  formatoY: (v: number) => string;
  vacio: boolean;
  descripcion: string;
  tema: Tema;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const plotly = useRef<any>(null);

  useEffect(() => {
    const div = ref.current;
    if (!div || vacio) return;
    let vivo = true;
    const c = COLORES[tema];
    // Tick labels in bytes: compute a few nice values from the data range.
    const ys = trazas.flatMap((t) => t.y).filter((v: number | null): v is number => v !== null);
    const max = ys.length ? Math.max(...ys) : 0;
    const ticks = max > 0 ? [0, max / 4, max / 2, (3 * max) / 4, max] : [0];
    cargarPlotly().then((Plotly) => {
      if (!vivo) return;
      plotly.current = Plotly;
      Plotly.react(div, trazas, {
        height: 240,
        margin: { t: 24, r: 12, b: 36, l: 72 },
        paper_bgcolor: 'transparent',
        plot_bgcolor: 'transparent',
        font: { color: c.texto, size: 11 },
        hovermode: 'x unified',
        showlegend: trazas.length > 1,
        legend: { orientation: 'h', x: 0, y: -0.2 },
        xaxis: { type: 'date', gridcolor: c.rejilla, showspikes: true, spikemode: 'across', spikethickness: 1 },
        yaxis: {
          gridcolor: c.rejilla, rangemode: 'tozero', zeroline: false,
          tickvals: ticks, ticktext: ticks.map(formatoY),
        },
        ...layoutExtra,
      }, { responsive: true, displayModeBar: false });
    });
    return () => {
      vivo = false;
    };
  }, [trazas, layoutExtra, vacio, tema, formatoY]);

  useEffect(() => () => {
    if (ref.current && plotly.current) plotly.current.purge(ref.current);
  }, []);

  return (
    <section className="card" style={{ marginBottom: '1rem' }} aria-label={titulo}>
      <div style={{ fontWeight: 600, fontSize: '0.9rem' }}>{titulo}</div>
      <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)', marginBottom: '0.5rem' }}>
        {descripcion}
      </div>
      {vacio
        ? <div style={{ fontSize: '0.85rem', color: 'var(--text-muted)', padding: '1rem 0' }}>{t('monitor.sinDatosRango')}</div>
        : <div ref={ref} data-testid={`grafica-${titulo}`} />}
    </section>
  );
}

export default function MonitorCharts() {
  const [rango, setRango] = useState<RangoMonitor>('24h');
  const [series, setSeries] = useState<Series | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cargando, setCargando] = useState(true);
  const [tema, setTema] = useState<Tema>(temaActual);

  // Follow the theme toggle in the top bar.
  useEffect(() => {
    if (typeof MutationObserver === 'undefined') return;
    const obs = new MutationObserver(() => setTema(temaActual()));
    obs.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => obs.disconnect();
  }, []);

  useEffect(() => {
    let vivo = true;
    setCargando(true);
    Promise.all(METRICAS.map((m) => api.getMonitorSerie(m, rango)))
      .then((todas) => {
        if (!vivo) return;
        setSeries(Object.fromEntries(METRICAS.map((m, i) => [m, todas[i]])) as Series);
        setError(null);
      })
      .catch((e: unknown) => {
        if (!vivo) return;
        setSeries(null);
        if (e instanceof ApiError && e.status === 404) {
          // The server's 404 detail is Spanish; only its first word is read.
          setError(e.detail?.startsWith('Todavía') ? t('monitor.aunVacio') : mensajeSinHistorial());
        } else {
          setError(t('monitor.noCargo', { error: (e as Error).message }));
        }
      })
      .finally(() => vivo && setCargando(false));
    return () => {
      vivo = false;
    };
  }, [rango]);

  const selector = (
    <div role="group" aria-label={t('monitor.rango')} style={{ display: 'flex', gap: '0.5rem', marginBottom: '1rem' }}>
      {RANGOS.map((r) => (
        <button
          key={r}
          type="button"
          className={`btn ${r === rango ? 'btn-primary' : 'btn-ghost'}`}
          aria-pressed={r === rango}
          onClick={() => setRango(r)}
        >
          {t(`monitor.${r}`)}
        </button>
      ))}
    </div>
  );

  if (error) {
    return (
      <div>
        {selector}
        <div className="card" role="status" style={{ color: 'var(--text-muted)' }}>{error}</div>
      </div>
    );
  }

  if (!series) {
    return (
      <div>
        {selector}
        <div className="card" style={{ color: 'var(--text-muted)' }}>{cargando ? t('monitor.cargando') : ''}</div>
      </div>
    );
  }

  // Cleanups are disk events: mark them on every chart, the same list for all.
  const marcas = marcasLimpieza(series.libre?.limpiezas ?? [], tema);
  const p = (m: MetricaMonitor) => series[m]?.puntos ?? [];

  return (
    <div>
      {selector}
      <Grafica
        titulo={t('monitor.espacioLibre')}
        descripcion={t('monitor.descEspacio', {
          libre: resumen(p('libre'), formatBytes),
          purgable: resumen(p('purgable'), formatBytes),
        })}
        trazas={trazasEspacio(p('libre'), p('purgable'), tema)}
        layoutExtra={marcas}
        formatoY={formatBytes}
        vacio={!conDatos(p('libre'))}
        tema={tema}
      />
      <Grafica
        titulo={t('monitor.swap')}
        descripcion={t('monitor.descSwap', { swap: resumen(p('swap'), formatBytes) })}
        trazas={trazasSwap(p('swap'), tema)}
        layoutExtra={marcas}
        formatoY={formatBytes}
        vacio={!conDatos(p('swap'))}
        tema={tema}
      />
      <Grafica
        titulo={t('monitor.lecturaEscritura')}
        descripcion={t('monitor.descES', {
          lectura: resumen(p('lectura'), tasa),
          escritura: resumen(p('escritura'), tasa),
        })}
        trazas={trazasES(p('lectura'), p('escritura'), tema)}
        layoutExtra={marcas}
        formatoY={tasa}
        vacio={!conDatos(p('lectura'), p('escritura'))}
        tema={tema}
      />
      {/* No battery recorded in this range (a desktop Mac has none): no chart. */}
      {conDatos(p('bateria')) && (
        <Grafica
          titulo={t('monitor.bateria')}
          descripcion={t('monitor.descBateria', { bateria: resumen(p('bateria'), pct) })}
          trazas={trazasBateria(p('bateria'), tema)}
          layoutExtra={SIN_MARCAS}
          formatoY={pct}
          vacio={false}
          tema={tema}
        />
      )}
      <Grafica
        titulo={t('monitor.temperatura')}
        descripcion={t('monitor.descTemperatura', { temperatura: resumen(p('temperatura'), grados) })}
        trazas={trazasTemperatura(p('temperatura'), tema)}
        layoutExtra={SIN_MARCAS}
        formatoY={grados}
        vacio={!conDatos(p('temperatura'))}
        tema={tema}
      />
      <Grafica
        titulo={t('monitor.red')}
        descripcion={t('monitor.descRed', {
          bajada: resumen(p('bajada'), tasa),
          subida: resumen(p('subida'), tasa),
        })}
        trazas={trazasRed(p('bajada'), p('subida'), tema)}
        layoutExtra={SIN_MARCAS}
        formatoY={tasa}
        vacio={!conDatos(p('bajada'), p('subida'))}
        tema={tema}
      />
    </div>
  );
}
