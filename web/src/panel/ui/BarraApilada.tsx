export interface Parte {
  nombre: string;
  valor: number;
  color: string;
}

/**
 * Widths in percent with one decimal that add up to exactly 100, by largest
 * remainder: rounding each part on its own can leave the bar at 99.9 % or
 * push it to 100.1 %.
 */
export function porcentajes(valores: number[]): number[] {
  const limpios = valores.map((v) => (Number.isFinite(v) && v > 0 ? v : 0));
  const suma = limpios.reduce((a, b) => a + b, 0);
  if (suma <= 0) return limpios.map(() => 0);
  const exactos = limpios.map((v) => (v / suma) * 1000); // in tenths of a percent
  const base = exactos.map(Math.floor);
  let falta = 1000 - base.reduce((a, b) => a + b, 0);
  const orden = exactos
    .map((e, i) => [e - Math.floor(e), i] as const)
    .filter(([, i]) => limpios[i] > 0)
    .sort((x, y) => y[0] - x[0] || x[1] - y[1]);
  for (let k = 0; falta > 0 && orden.length > 0; k = (k + 1) % orden.length, falta--) {
    base[orden[k][1]] += 1;
  }
  return base.map((t) => t / 10);
}

/** A horizontal bar split in parts, as Stats shows memory. */
export function BarraApilada({ partes, etiqueta }: { partes: Parte[]; etiqueta: string }) {
  const p = porcentajes(partes.map((x) => x.valor));
  return (
    <div className="barra-apilada" role="img" aria-label={etiqueta}>
      {partes.map((x, i) =>
        p[i] > 0 ? (
          <span key={x.nombre} data-parte={x.nombre} style={{ width: `${p[i]}%`, background: x.color }} />
        ) : null,
      )}
    </div>
  );
}
