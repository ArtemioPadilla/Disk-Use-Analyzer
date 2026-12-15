// The Cpu tab (S2): load, its history, load averages and the busiest apps.
// No cores, frequencies or temperatures (S5).

import { formatoNumero } from '../lib/format';
import { accionDe, MONITOR } from './accion';
import { Midiendo } from './Midiendo';
import type { CpuPanel } from './tipos';
import { AnilloPorcentaje } from './ui/Anillo';
import { BotonAccion } from './ui/Boton';
import { Cifra } from './ui/Cifra';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { comoPuntos, Serie } from './ui/Serie';

const pct = (n: number) => `${formatoNumero(n, n > 0 && n < 10 ? 1 : 0)} %`;

function resumen(valores: Array<number | null>, que: string): string {
  const v = valores.filter((x): x is number => x !== null);
  if (!v.length) return `${que}: sin datos`;
  return `${que}: entre ${pct(Math.min(...v))} y ${pct(Math.max(...v))}`;
}

export function Cpu({ cpu }: { cpu: CpuPanel | null }) {
  if (!cpu) return <Midiendo />;
  const c = cpu;
  const tono = c.total >= 90 ? 'var(--critico)' : c.total >= 70 ? 'var(--aviso)' : 'var(--cpu)';
  return (
    <div className="pestana-contenido">
      <div className="hero">
        <AnilloPorcentaje porcentaje={c.total} color={tono} nombre="En uso" etiqueta={`Procesador: ${pct(c.total)} en uso`}>
          <span className="anillo-cifra">{pct(c.total)}</span>
          <span className="anillo-sub">en uso</span>
        </AnilloPorcentaje>
        <div className="hero-columna">
          <div className="hero-fila">
            <span className="hero-nombre">Núcleos</span>
            <span className="hero-valor">{c.nucleos}</span>
          </div>
          {c.serie.length > 0 && (
            <div className="hero-mini">
              <Serie
                capas={[{ nombre: 'Uso', puntos: comoPuntos(c.serie), color: 'var(--cpu)', area: true }]}
                vMax={100}
                alto={36}
                etiqueta={resumen(c.serie, 'Uso reciente del procesador')}
              />
              <span className="hero-pie">Reciente</span>
            </div>
          )}
        </div>
      </div>

      {c.historial && (
        <Seccion titulo="Últimas 24 h">
          <Serie
            capas={[{ nombre: 'Uso', puntos: c.historial, color: 'var(--cpu)', area: true }]}
            vMax={100}
            etiqueta={resumen(
              c.historial.map((p) => p.v),
              'Uso del procesador en las últimas 24 h',
            )}
          />
        </Seccion>
      )}

      <Seccion titulo="Carga media">
        <div className="cargas">
          {(['1 min', '5 min', '15 min'] as const).map((n, i) => (
            <Cifra key={n} grande etiqueta={n} valor={formatoNumero(c.carga[i], 2)} />
          ))}
        </div>
      </Seccion>

      <Seccion titulo="Apps que más consumen">
        {c.apps === null ? (
          <Midiendo />
        ) : (
          <ListaApps
            etiqueta="Apps que más procesador consumen"
            apps={[...c.apps]
              .sort((a, b) => b.porcentaje - a.porcentaje)
              .slice(0, 5)
              .map((a) => ({ id: a.id, nombre: a.nombre, valor: pct(a.porcentaje) }))}
          />
        )}
      </Seccion>

      {c.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(c.monitor, MONITOR)} />
        </div>
      )}
    </div>
  );
}
