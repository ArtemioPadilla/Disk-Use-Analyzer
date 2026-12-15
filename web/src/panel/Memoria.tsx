// The Memoria tab (S1): the same figures as Activity Monitor, plus the swap
// culprit with its "Cerrar…", which Stats does not have.

import { formatoTamano } from '../lib/format';
import { accionDe, MONITOR } from './accion';
import { SwapFilas } from './Disco';
import { Midiendo } from './Midiendo';
import type { EstadoPanel, MemoriaPanel, Punto as PuntoSerie } from './tipos';
import { Anillo } from './ui/Anillo';
import { BarraApilada } from './ui/BarraApilada';
import { BotonAccion } from './ui/Boton';
import { FilaDetalle } from './ui/FilaDetalle';
import { Punto } from './ui/iconos';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { Serie } from './ui/Serie';

const PRESION = {
  normal: { texto: 'Normal', tono: 'ok' },
  aviso: { texto: 'Alta', tono: 'aviso' },
  critica: { texto: 'Crítica', tono: 'critico' },
} as const;

function extremos(p: PuntoSerie[]): string {
  const v = p.map((x) => x.v).filter((x): x is number => x !== null);
  return v.length ? `de ${formatoTamano(v[0])} a ${formatoTamano(v[v.length - 1])}` : 'sin datos';
}

function partes(m: MemoriaPanel) {
  return [
    { nombre: 'App', valor: m.app, color: 'var(--mem-app)' },
    { nombre: 'Wired', valor: m.wired, color: 'var(--mem-wired)' },
    { nombre: 'Comprimida', valor: m.comprimida, color: 'var(--mem-comprimida)' },
    { nombre: 'Caché', valor: m.cache, color: 'var(--mem-cache)' },
    { nombre: 'Libre', valor: m.libre, color: 'var(--libre-pista)' },
  ];
}

export function Memoria({ estado }: { estado: EstadoPanel }) {
  const m = estado.memoria;
  if (!m) return <Midiendo />;
  const pct = m.total > 0 ? Math.round((m.usada / m.total) * 100) : 0;
  const presion = m.presion ? PRESION[m.presion] : null;
  const p = partes(m);
  const limpiando = estado.analisis.modo === 'limpiando';
  return (
    <div className="pestana-contenido">
      <div className="hero">
        <Anillo
          segmentos={p.slice(0, 3).map((x) => ({ ...x, texto: formatoTamano(x.valor) }))}
          total={m.total}
          pista="var(--libre-pista)"
          resto={`Caché: ${formatoTamano(m.cache)}; libre: ${formatoTamano(m.libre)}`}
          etiqueta={`Memoria: ${pct} % usada, ${formatoTamano(m.usada)} de ${formatoTamano(m.total)}`}
        >
          <span className="anillo-cifra">{pct} %</span>
          <span className="anillo-sub">usada</span>
        </Anillo>
        <div className="hero-cifras">
          <div className="hero-fila">
            <Punto color="var(--mem-app)" />
            <span className="hero-nombre">Usada</span>
            <span className="hero-valor">{formatoTamano(m.usada)}</span>
            <span className="hero-pista">de {formatoTamano(m.total)}</span>
          </div>
          <div className="hero-fila">
            <Punto color={presion ? `var(--${presion.tono})` : 'var(--texto-3)'} />
            <span className="hero-nombre">Presión</span>
            <span className={`hero-valor${presion ? ` tono-${presion.tono}` : ' sin-medir'}`}>
              {presion ? presion.texto : 'sin medir'}
            </span>
          </div>
          <div className="hero-fila">
            <Punto color="var(--mem-swap)" />
            <span className="hero-nombre">Swap</span>
            <span className={`hero-valor${m.swap === null ? ' sin-medir' : ''}`}>
              {m.swap === null ? 'sin medir' : formatoTamano(m.swap)}
            </span>
          </div>
        </div>
      </div>

      {m.historial && (
        <Seccion titulo="Últimas 24 h">
          <Serie
            capas={[
              { nombre: 'Usada', puntos: m.historial.memoria, color: 'var(--mem-app)', area: true },
              { nombre: 'Swap', puntos: m.historial.swap, color: 'var(--mem-swap)' },
            ]}
            vMax={m.total}
            etiqueta={`Memoria usada en las últimas 24 h: ${extremos(m.historial.memoria)}; swap ${extremos(m.historial.swap)}`}
          />
          <div className="leyenda">
            <span>
              <Punto color="var(--mem-app)" /> Usada
            </span>
            <span>
              <Punto color="var(--mem-swap)" /> Swap
            </span>
          </div>
        </Seccion>
      )}

      <Seccion titulo="Detalles">
        <BarraApilada
          partes={p}
          etiqueta={`Reparto de la memoria: ${p.map((x) => `${x.nombre} ${formatoTamano(x.valor)}`).join(', ')}`}
        />
        <div className="detalles">
          {p.map((x) => (
            <FilaDetalle key={x.nombre} nombre={x.nombre} valor={formatoTamano(x.valor)} color={x.color} />
          ))}
        </div>
      </Seccion>

      <Seccion titulo="Swap">
        <SwapFilas estado={estado} bloqueado={limpiando} />
      </Seccion>

      <Seccion titulo="Apps que más usan">
        {m.apps === null ? (
          <Midiendo />
        ) : (
          <ListaApps
            etiqueta="Apps que más memoria usan"
            apps={[...m.apps]
              .sort((a, b) => b.bytes - a.bytes)
              .slice(0, 5)
              .map((a) => ({
                id: a.id,
                nombre: a.nombre,
                valor: formatoTamano(a.bytes),
                accion: a.cerrar ? { id: a.cerrar, titulo: 'Cerrar…' } : null,
              }))}
          />
        )}
      </Seccion>

      {m.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(m.monitor, MONITOR)} />
        </div>
      )}
    </div>
  );
}
