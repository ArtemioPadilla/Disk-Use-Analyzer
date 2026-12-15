// Hand-made SVG series. A `null` is a gap (the Mac slept, a sample was
// missed): the line stops there and starts again, never bridging it and never
// dropping to zero.

import type { Punto, Tasa } from '../tipos';

const ANCHO = 300;

/** Runs of consecutive valid indices. Pure, for tests. */
export function tramos(n: number, valido: (i: number) => boolean): number[][] {
  const out: number[][] = [];
  let actual: number[] = [];
  for (let i = 0; i < n; i++) {
    if (valido(i)) actual.push(i);
    else if (actual.length) {
      out.push(actual);
      actual = [];
    }
  }
  if (actual.length) out.push(actual);
  return out;
}

const f = (n: number) => n.toFixed(2);

function linea(xs: number[], ys: number[]): string {
  // A lone sample still shows, as a dot (round caps on a tiny segment).
  if (xs.length === 1) return `M${f(xs[0])} ${f(ys[0])}h0.01`;
  return xs.map((x, i) => `${i ? 'L' : 'M'}${f(x)} ${f(ys[i])}`).join('');
}

function area(xs: number[], arriba: number[], abajo: number[]): string {
  if (xs.length < 2) return '';
  const ida = xs.map((x, i) => `${i ? 'L' : 'M'}${f(x)} ${f(arriba[i])}`).join('');
  const vuelta = xs
    .map((x, i) => [x, abajo[i]] as const)
    .reverse()
    .map(([x, y]) => `L${f(x)} ${f(y)}`)
    .join('');
  return `${ida}${vuelta}Z`;
}

export interface Capa {
  nombre: string;
  puntos: Punto[];
  color: string;
  area?: boolean;
  /** Stack this layer on top of these values (same length, same times). */
  base?: Punto[];
  discontinua?: boolean;
}

/** A time series, or several stacked. `marcas` are vertical ticks (cleanups). */
export function Serie({
  capas,
  etiqueta,
  alto = 64,
  marcas = [],
  vMax,
}: {
  capas: Capa[];
  etiqueta: string;
  alto?: number;
  marcas?: Array<{ t: number; titulo: string }>;
  vMax?: number;
}) {
  const ts = capas.flatMap((c) => c.puntos.map((p) => p.t));
  const tMin = ts.length ? Math.min(...ts) : 0;
  const tMax = ts.length ? Math.max(...ts) : 1;
  const altoDe = (c: Capa, i: number) => {
    const v = c.puntos[i]?.v;
    if (v === null || v === undefined) return null;
    if (!c.base) return v;
    const b = c.base[i]?.v;
    return b === null || b === undefined ? null : v + b;
  };
  const maximo =
    vMax ??
    Math.max(1, ...capas.flatMap((c) => c.puntos.map((_, i) => altoDe(c, i) ?? 0)));
  const x = (t: number) => (tMax > tMin ? ((t - tMin) / (tMax - tMin)) * ANCHO : ANCHO / 2);
  const margen = 2;
  const y = (v: number) => alto - margen / 2 - (Math.min(v, maximo) / maximo) * (alto - margen);
  const suelo = alto;

  return (
    <svg
      className="serie"
      viewBox={`0 0 ${ANCHO} ${alto}`}
      preserveAspectRatio="none"
      style={{ height: alto }}
      role="img"
      aria-label={etiqueta}
    >
      <line className="serie-suelo" x1="0" x2={ANCHO} y1={alto - 0.5} y2={alto - 0.5} vectorEffect="non-scaling-stroke" />
      {capas.map((c) => {
        const corridas = tramos(c.puntos.length, (i) => altoDe(c, i) !== null);
        return (
          <g key={c.nombre} data-capa={c.nombre}>
            {corridas.map((idx) => {
              const xs = idx.map((i) => x(c.puntos[i].t));
              const ys = idx.map((i) => y(altoDe(c, i) as number));
              const bajo = c.base ? idx.map((i) => y(c.base![i].v as number)) : idx.map(() => suelo);
              return (
                <g key={idx[0]}>
                  {c.area && <path className="serie-area" d={area(xs, ys, bajo)} fill={c.color} />}
                  <path
                    data-tramo=""
                    className={`serie-linea${c.discontinua ? ' discontinua' : ''}`}
                    d={linea(xs, ys)}
                    stroke={c.color}
                    vectorEffect="non-scaling-stroke"
                  />
                </g>
              );
            })}
          </g>
        );
      })}
      {marcas.map((m) => (
        <line
          key={m.t}
          className="serie-marca"
          data-marca=""
          x1={x(m.t)}
          x2={x(m.t)}
          y1="0"
          y2={alto}
          vectorEffect="non-scaling-stroke"
        >
          <title>{m.titulo}</title>
        </line>
      ))}
    </svg>
  );
}

/** Evenly spaced samples (one per second) as points, for `Serie`. */
export function comoPuntos(valores: Array<number | null>): Punto[] {
  return valores.map((v, i) => ({ t: i, v }));
}

/**
 * Read and write mirrored around a centre line: writes go up in red, reads
 * go down in blue, as in Stats.
 */
export function Espejo({
  serie,
  etiqueta,
  alto = 64,
  max,
}: {
  serie: Array<Tasa | null>;
  etiqueta: string;
  alto?: number;
  max?: number;
}) {
  const n = serie.length;
  const maximo = max ?? Math.max(1, ...serie.map((s) => (s ? Math.max(s.lectura, s.escritura) : 0)));
  const medio = alto / 2;
  const x = (i: number) => (n > 1 ? (i / (n - 1)) * ANCHO : ANCHO / 2);
  const corridas = tramos(n, (i) => serie[i] !== null);
  const escala = (v: number) => (Math.min(v, maximo) / maximo) * (medio - 1);
  return (
    <svg
      className="serie espejo"
      viewBox={`0 0 ${ANCHO} ${alto}`}
      preserveAspectRatio="none"
      style={{ height: alto }}
      role="img"
      aria-label={etiqueta}
    >
      {corridas.map((idx) => {
        const xs = idx.map(x);
        const arriba = idx.map((i) => medio - escala((serie[i] as Tasa).escritura));
        const abajo = idx.map((i) => medio + escala((serie[i] as Tasa).lectura));
        const centro = idx.map(() => medio);
        return (
          <g key={idx[0]}>
            <path className="serie-area" d={area(xs, arriba, centro)} fill="var(--escritura)" />
            <path data-tramo="escritura" className="serie-linea" d={linea(xs, arriba)} stroke="var(--escritura)" vectorEffect="non-scaling-stroke" />
            <path className="serie-area" d={area(xs, abajo, centro)} fill="var(--lectura)" />
            <path data-tramo="lectura" className="serie-linea" d={linea(xs, abajo)} stroke="var(--lectura)" vectorEffect="non-scaling-stroke" />
          </g>
        );
      })}
      <line className="serie-medio" x1="0" x2={ANCHO} y1={medio} y2={medio} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
