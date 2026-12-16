import type { ReactNode } from 'react';
import { useTextos } from '../textos';

export interface Segmento {
  nombre: string;
  /** `null`: not measured. Drawn as nothing, never as a zero-width slice. */
  valor: number | null;
  color: string;
  /** What a screen reader hears for it, e.g. "40 GB" or "sin medir". */
  texto: string;
}

const R = 42;
const CIRCUNFERENCIA = 2 * Math.PI * R;
/** A hairline between slices, in the same units as the circumference. */
const HUECO = 1.2;

/** The arcs to draw: `[length, offset]` per visible slice. Pure, for tests. */
export function arcos(valores: Array<number | null>, total: number): Array<[number, number] | null> {
  if (!(total > 0)) return valores.map(() => null);
  const visibles = valores.filter((v) => v !== null && v > 0).length;
  let inicio = 0;
  return valores.map((v) => {
    if (v === null || !(v > 0)) return null;
    const largo = Math.min((v / total) * CIRCUNFERENCIA, CIRCUNFERENCIA - inicio);
    const arco: [number, number] = [Math.max(0, largo - (visibles > 1 ? HUECO : 0)), inicio];
    inicio += largo;
    return largo > 0 ? arco : null;
  });
}

/**
 * A ring of slices over a track. The track is what is left (free space), and
 * takes the `pista` colour. A visually hidden list repeats every slice in
 * text, for VoiceOver.
 */
export function Anillo({
  segmentos,
  total,
  etiqueta,
  pista,
  resto,
  children,
  tamano = 112,
}: {
  segmentos: Segmento[];
  total: number;
  etiqueta: string;
  pista?: string;
  /** The track's own line in the hidden list, e.g. "Libre: 120 GB". */
  resto?: string;
  children?: ReactNode;
  tamano?: number;
}) {
  const a = arcos(
    segmentos.map((s) => s.valor),
    total,
  );
  return (
    <div className="anillo" style={{ width: tamano, height: tamano }}>
      <svg viewBox="0 0 100 100" role="img" aria-label={etiqueta}>
        <circle className="anillo-pista" cx="50" cy="50" r={R} style={pista ? { stroke: pista } : undefined} />
        {a.map((arco, i) =>
          arco ? (
            <circle
              key={segmentos[i].nombre}
              data-segmento={segmentos[i].nombre}
              className="anillo-segmento"
              cx="50"
              cy="50"
              r={R}
              stroke={segmentos[i].color}
              strokeDasharray={`${arco[0].toFixed(3)} ${CIRCUNFERENCIA.toFixed(3)}`}
              strokeDashoffset={(-arco[1]).toFixed(3)}
              transform="rotate(-90 50 50)"
            />
          ) : null,
        )}
      </svg>
      {children && <div className="anillo-centro">{children}</div>}
      <ul className="solo-lector">
        {segmentos.map((s) => (
          <li key={s.nombre}>
            {s.nombre}: {s.texto}
          </li>
        ))}
        {resto && <li>{resto}</li>}
      </ul>
    </div>
  );
}

/** The percent variant: one slice of `porcentaje` out of 100. */
export function AnilloPorcentaje({
  porcentaje,
  color,
  etiqueta,
  nombre,
  children,
  tamano,
}: {
  porcentaje: number;
  color: string;
  etiqueta: string;
  nombre: string;
  children?: ReactNode;
  tamano?: number;
}) {
  const t = useTextos();
  const p = Math.min(100, Math.max(0, porcentaje));
  return (
    <Anillo
      segmentos={[{ nombre, valor: p, color, texto: t.pct(Math.round(p)) }]}
      total={100}
      etiqueta={etiqueta}
      tamano={tamano}
    >
      {children}
    </Anillo>
  );
}
