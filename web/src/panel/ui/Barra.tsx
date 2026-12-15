/** A thin bar: usage of a volume, a category's share, or progress. */
export function Barra({
  fraccion,
  color,
  etiqueta,
  progreso,
}: {
  fraccion: number;
  color?: string;
  etiqueta?: string;
  /** Announce it as a progress bar instead of a decorative bar. */
  progreso?: boolean;
}) {
  const f = Number.isFinite(fraccion) ? Math.min(1, Math.max(0, fraccion)) : 0;
  const pct = Math.round(f * 100);
  const accesible = progreso
    ? { role: 'progressbar', 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': pct, 'aria-label': etiqueta }
    : { 'aria-hidden': true as const };
  return (
    <div className={`barra${progreso ? ' barra-progreso' : ''}`} {...accesible}>
      <div className="barra-relleno" style={{ width: `${f * 100}%`, background: color }} />
    </div>
  );
}
