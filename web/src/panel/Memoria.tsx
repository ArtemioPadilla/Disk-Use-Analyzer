// The Memoria tab (S1): the same figures as Activity Monitor, plus the swap
// culprit with its "Cerrar…", which Stats does not have.

import { accionDe } from './accion';
import { SwapFilas } from './Disco';
import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { EstadoPanel, MemoriaPanel, Punto as PuntoSerie } from './tipos';
import { Anillo } from './ui/Anillo';
import { BarraApilada } from './ui/BarraApilada';
import { BotonAccion } from './ui/Boton';
import { FilaDetalle } from './ui/FilaDetalle';
import { Punto } from './ui/iconos';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { Serie } from './ui/Serie';

function extremos(t: Textos, p: PuntoSerie[]): string {
  const v = p.map((x) => x.v).filter((x): x is number => x !== null);
  return v.length ? t.deA(t.tamano(v[0]), t.tamano(v[v.length - 1])) : t.sinDatos;
}

function partes(t: Textos, m: MemoriaPanel) {
  const n = t.parteMemoria;
  return [
    { nombre: n.app, valor: m.app, color: 'var(--mem-app)' },
    { nombre: n.wired, valor: m.wired, color: 'var(--mem-wired)' },
    { nombre: n.comprimida, valor: m.comprimida, color: 'var(--mem-comprimida)' },
    { nombre: n.cache, valor: m.cache, color: 'var(--mem-cache)' },
    { nombre: n.libre, valor: m.libre, color: 'var(--libre-pista)' },
  ];
}

export function Memoria({ estado }: { estado: EstadoPanel }) {
  const t = useTextos();
  const m = estado.memoria;
  if (!m) return <Midiendo />;
  const pct = t.pct(m.total > 0 ? Math.round((m.usada / m.total) * 100) : 0);
  const presion = m.presion ? t.presion[m.presion] : null;
  const p = partes(t, m);
  const limpiando = estado.analisis.modo === 'limpiando';
  return (
    <div className="pestana-contenido">
      <div className="hero">
        <Anillo
          segmentos={p.slice(0, 3).map((x) => ({ ...x, texto: t.tamano(x.valor) }))}
          total={m.total}
          pista="var(--libre-pista)"
          resto={t.cacheYLibre(t.tamano(m.cache), t.tamano(m.libre))}
          etiqueta={t.etiquetaMemoria(pct, t.tamano(m.usada), t.tamano(m.total))}
        >
          <span className="anillo-cifra">{pct}</span>
          <span className="anillo-sub">{t.usadaMinuscula}</span>
        </Anillo>
        <div className="hero-cifras">
          <div className="hero-fila">
            <Punto color="var(--mem-app)" />
            <span className="hero-nombre">{t.usada}</span>
            <span className="hero-valor">{t.tamano(m.usada)}</span>
            <span className="hero-pista">{t.deTotal(t.tamano(m.total))}</span>
          </div>
          <div className="hero-fila">
            <Punto color={presion ? `var(--${presion.tono})` : 'var(--texto-3)'} />
            <span className="hero-nombre">{t.presionTitulo}</span>
            <span className={`hero-valor${presion ? ` tono-${presion.tono}` : ' sin-medir'}`}>
              {presion ? presion.texto : t.sinMedir}
            </span>
          </div>
          <div className="hero-fila">
            <Punto color="var(--mem-swap)" />
            <span className="hero-nombre">{t.swap}</span>
            <span className={`hero-valor${m.swap === null ? ' sin-medir' : ''}`}>
              {m.swap === null ? t.sinMedir : t.tamano(m.swap)}
            </span>
          </div>
        </div>
      </div>

      {m.historial && (
        <Seccion titulo={t.ultimas24h}>
          <Serie
            capas={[
              { nombre: t.usada, puntos: m.historial.memoria, color: 'var(--mem-app)', area: true },
              { nombre: t.swap, puntos: m.historial.swap, color: 'var(--mem-swap)' },
            ]}
            vMax={m.total}
            etiqueta={t.memoriaUltimas24h(extremos(t, m.historial.memoria), extremos(t, m.historial.swap))}
          />
          <div className="leyenda">
            <span>
              <Punto color="var(--mem-app)" /> {t.usada}
            </span>
            <span>
              <Punto color="var(--mem-swap)" /> {t.swap}
            </span>
          </div>
        </Seccion>
      )}

      <Seccion titulo={t.detalles}>
        <BarraApilada
          partes={p}
          etiqueta={t.repartoMemoria(p.map((x) => `${x.nombre} ${t.tamano(x.valor)}`).join(', '))}
        />
        <div className="detalles">
          {p.map((x) => (
            <FilaDetalle key={x.nombre} nombre={x.nombre} valor={t.tamano(x.valor)} color={x.color} />
          ))}
        </div>
      </Seccion>

      <Seccion titulo={t.swap}>
        <SwapFilas estado={estado} bloqueado={limpiando} />
      </Seccion>

      <Seccion titulo={t.appsQueMasUsan}>
        {m.apps === null ? (
          <Midiendo />
        ) : (
          <ListaApps
            etiqueta={t.appsQueMasMemoria}
            apps={[...m.apps]
              .sort((a, b) => b.bytes - a.bytes)
              .slice(0, 5)
              .map((a) => ({
                id: a.id,
                nombre: a.nombre,
                valor: t.tamano(a.bytes),
                accion: a.cerrar ? { id: a.cerrar, titulo: t.cerrarApp } : null,
              }))}
          />
        )}
      </Seccion>

      {m.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(m.monitor, t.abrirMonitor)} />
        </div>
      )}
    </div>
  );
}
