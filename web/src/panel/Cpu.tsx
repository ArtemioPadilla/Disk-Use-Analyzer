// The Cpu tab (S2): load, its history, load averages and the busiest apps;
// below them the GPU (S6). No cores or frequencies; temperatures live in the
// Sistema tab (S5).

import { accionDe } from './accion';
import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { CpuPanel, GpuPanel } from './tipos';
import { AnilloPorcentaje } from './ui/Anillo';
import { BotonAccion } from './ui/Boton';
import { Cifra } from './ui/Cifra';
import { FilaDetalle } from './ui/FilaDetalle';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { comoPuntos, Serie } from './ui/Serie';

function resumen(t: Textos, valores: Array<number | null>, que: string): string {
  const pct = (n: number) => t.pct(n, n > 0 && n < 10 ? 1 : 0);
  const v = valores.filter((x): x is number => x !== null);
  if (!v.length) return `${que}: ${t.sinDatos}`;
  return t.entre(que, pct(Math.min(...v)), pct(Math.max(...v)));
}

/** S6: each GPU's use with its last two minutes, then the power figures. */
export function SeccionGpu({ gpu }: { gpu: GpuPanel }) {
  const t = useTextos();
  const pct = (n: number) => t.pct(n, n > 0 && n < 10 ? 1 : 0);
  const vatios = (w: number) => t.vatios(t.numero(w, w < 10 ? 1 : 0));
  const varias = gpu.gpus.length > 1;
  return (
    <Seccion titulo={t.gpu}>
      {gpu.gpus.map((g, i) => {
        const nombre = g.nombre ?? (varias ? t.gpuN(i + 1) : t.gpu);
        const partes = [
          [t.renderizado, g.renderizado],
          [t.teselado, g.teselado],
        ].filter((x): x is [string, number] => x[1] !== null);
        return (
          <div key={g.id} className="gpu">
            <div className="detalles">
              <FilaDetalle nombre={nombre} valor={g.uso === null ? '—' : pct(g.uso)} />
            </div>
            {g.serie.some((v) => v !== null) && (
              <div className="hero-mini">
                <Serie
                  capas={[{ nombre: t.uso, puntos: comoPuntos(g.serie), color: 'var(--cpu)', area: true }]}
                  vMax={100}
                  alto={36}
                  etiqueta={resumen(t, g.serie, t.usoGpuReciente(nombre))}
                />
              </div>
            )}
            {partes.length > 0 && (
              <div className="detalles">
                {partes.map(([n, v]) => (
                  <FilaDetalle key={n} nombre={n} valor={pct(v)} />
                ))}
              </div>
            )}
          </div>
        );
      })}
      {(gpu.vatios_gpu !== null || gpu.vatios_ane !== null) && (
        <div className="detalles">
          {gpu.vatios_gpu !== null && <FilaDetalle nombre={t.consumoGpu} valor={vatios(gpu.vatios_gpu)} />}
          {gpu.vatios_ane !== null && <FilaDetalle nombre={t.neuralEngine} valor={vatios(gpu.vatios_ane)} />}
        </div>
      )}
    </Seccion>
  );
}

export function Cpu({ cpu }: { cpu: CpuPanel | null }) {
  const t = useTextos();
  const pct = (n: number) => t.pct(n, n > 0 && n < 10 ? 1 : 0);
  if (!cpu) return <Midiendo />;
  const c = cpu;
  const tono = c.total >= 90 ? 'var(--critico)' : c.total >= 70 ? 'var(--aviso)' : 'var(--cpu)';
  return (
    <div className="pestana-contenido">
      <div className="hero">
        <AnilloPorcentaje porcentaje={c.total} color={tono} nombre={t.enUso} etiqueta={t.procesadorEnUso(pct(c.total))}>
          <span className="anillo-cifra">{pct(c.total)}</span>
          <span className="anillo-sub">{t.enUsoMinuscula}</span>
        </AnilloPorcentaje>
        <div className="hero-columna">
          <div className="hero-fila">
            <span className="hero-nombre">{t.nucleos}</span>
            <span className="hero-valor">{c.nucleos}</span>
          </div>
          {c.serie.length > 0 && (
            <div className="hero-mini">
              <Serie
                capas={[{ nombre: t.uso, puntos: comoPuntos(c.serie), color: 'var(--cpu)', area: true }]}
                vMax={100}
                alto={36}
                etiqueta={resumen(t, c.serie, t.usoReciente)}
              />
              <span className="hero-pie">{t.reciente}</span>
            </div>
          )}
        </div>
      </div>

      {c.historial && (
        <Seccion titulo={t.ultimas24h}>
          <Serie
            capas={[{ nombre: t.uso, puntos: c.historial, color: 'var(--cpu)', area: true }]}
            vMax={100}
            etiqueta={resumen(
              t,
              c.historial.map((p) => p.v),
              t.usoUltimas24h,
            )}
          />
        </Seccion>
      )}

      <Seccion titulo={t.cargaMedia}>
        <div className="cargas">
          {(['1 min', '5 min', '15 min'] as const).map((n, i) => (
            <Cifra key={n} grande etiqueta={n} valor={t.numero(c.carga[i], 2)} />
          ))}
        </div>
      </Seccion>

      <Seccion titulo={t.appsQueMasConsumen}>
        {c.apps === null ? (
          <Midiendo />
        ) : (
          <ListaApps
            etiqueta={t.appsQueMasProcesador}
            apps={[...c.apps]
              .sort((a, b) => b.porcentaje - a.porcentaje)
              .slice(0, 5)
              .map((a) => ({ id: a.id, nombre: a.nombre, valor: pct(a.porcentaje) }))}
          />
        )}
      </Seccion>

      {c.gpu && <SeccionGpu gpu={c.gpu} />}

      {c.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(c.monitor, t.abrirMonitor)} />
        </div>
      )}
    </div>
  );
}
