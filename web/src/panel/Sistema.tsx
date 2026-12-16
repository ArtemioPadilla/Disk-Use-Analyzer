// The Sistema tab: the battery (S4) and the batteries of connected devices
// (S7). A Mac without a battery shows no battery section at all, never "0 %".
// Temperatures and fans (S5) get their own section here, from another file.

import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { BateriaPanel, DispositivoBt, EstadoPanel } from './tipos';
import { AnilloPorcentaje } from './ui/Anillo';
import { Barra } from './ui/Barra';
import { FilaDetalle } from './ui/FilaDetalle';
import { Seccion } from './ui/Seccion';

type Tono = 'ok' | 'aviso' | 'critico';

/** Low charge: amber at 20 %, red at 10 %, as macOS warns. */
function tonoCarga(p: number): Tono {
  return p <= 10 ? 'critico' : p <= 20 ? 'aviso' : 'ok';
}

const COLOR: Record<Tono, string> = { ok: 'var(--ok)', aviso: 'var(--aviso)', critico: 'var(--critico)' };

function Bateria({ b }: { b: BateriaPanel }) {
  const t = useTextos();
  const pct = b.porcentaje !== null ? t.pct(Math.round(b.porcentaje)) : '—';
  const estado = b.alimentacion ? t.alimentacion[b.alimentacion] : null;
  const tono = b.porcentaje !== null && b.alimentacion !== 'cargando' ? tonoCarga(b.porcentaje) : 'ok';
  // Time left only means something on battery or while charging.
  const tiempo =
    b.alimentacion === 'bateria' ? t.hastaVaciarse : b.alimentacion === 'cargando' ? t.hastaLlenarse : null;
  const condicion = b.condicion ? t.condicionValor[b.condicion] : null;
  const filas: Array<[string, string, Tono?]> = [];
  if (b.capacidad_maxima !== null)
    filas.push([
      t.capacidad,
      b.capacidad_diseno !== null
        ? t.mahDe(t.entero(b.capacidad_maxima), t.entero(b.capacidad_diseno))
        : t.mah(t.entero(b.capacidad_maxima)),
    ]);
  if (b.ciclos !== null) filas.push([t.ciclos, t.entero(b.ciclos)]);
  if (b.temperatura_c !== null) filas.push([t.temperatura, `${t.numero(b.temperatura_c, 1)} °C`]);
  return (
    <>
      <div className="hero">
        <AnilloPorcentaje
          porcentaje={b.porcentaje ?? 0}
          color={COLOR[tono]}
          nombre={t.bateria}
          etiqueta={t.etiquetaBateria(pct, estado)}
        >
          <span className="anillo-cifra">{pct}</span>
          {b.alimentacion && <span className="anillo-sub">{t.alimentacionCorta[b.alimentacion]}</span>}
        </AnilloPorcentaje>
        <div className="hero-columna">
          {estado && (
            <div className="hero-fila">
              <span className="hero-nombre">{t.estado}</span>
              <span className="hero-valor">{estado}</span>
            </div>
          )}
          {tiempo && (
            <div className="hero-fila">
              <span className="hero-nombre">{tiempo}</span>
              <span className="hero-valor">
                {b.minutos !== null ? t.duracion(b.minutos) : <span className="hero-extra">{t.calculando}</span>}
              </span>
            </div>
          )}
          {b.adaptador_w !== null && (
            <div className="hero-fila">
              <span className="hero-nombre">{t.adaptador}</span>
              <span className="hero-valor">{t.vatios(t.entero(b.adaptador_w))}</span>
            </div>
          )}
        </div>
      </div>

      {(b.salud !== null || condicion || filas.length > 0) && (
        <Seccion titulo={t.saludBateria}>
          {(b.salud !== null || condicion) && (
            <div className="salud-hero">
              {b.salud !== null && (
                <div className="salud-vida">
                  <span className={`salud-cifra tono-${b.salud < 80 ? 'aviso' : 'ok'}`}>
                    {t.pct(Math.round(b.salud))}
                  </span>
                  <span className="salud-sub">{t.capacidadMaximaMinuscula}</span>
                </div>
              )}
              {condicion && <span className={`chip chip-${condicion.tono}`}>{condicion.texto}</span>}
            </div>
          )}
          {filas.length > 0 && (
            <div className="detalles">
              {filas.map(([n, v, tono]) => (
                <FilaDetalle key={n} nombre={n} valor={v} tono={tono} />
              ))}
            </div>
          )}
        </Seccion>
      )}
    </>
  );
}

/** "I 90 % · D 88 % · Estuche 40 %", or the one level. */
function niveles(t: Textos, d: DispositivoBt): string {
  const partes: string[] = [];
  if (d.bateria !== null) partes.push(t.pct(d.bateria));
  if (d.izquierda !== null) partes.push(`${t.izquierdo} ${t.pct(d.izquierda)}`);
  if (d.derecha !== null) partes.push(`${t.derecho} ${t.pct(d.derecha)}`);
  if (d.estuche !== null) partes.push(`${t.estuche} ${t.pct(d.estuche)}`);
  return partes.join(' · ');
}

function Dispositivos({ lista }: { lista: DispositivoBt[] }) {
  const t = useTextos();
  const auriculares = lista.some((d) => d.izquierda !== null || d.derecha !== null || d.estuche !== null);
  return (
    <Seccion titulo={t.dispositivos}>
      {lista.length === 0 ? (
        <p className="nota centrada">{t.sinDispositivos}</p>
      ) : (
        <ul className="dispositivos">
          {lista.map((d) => {
            const texto = niveles(t, d);
            const minimo = Math.min(...[d.bateria, d.izquierda, d.derecha].filter((x): x is number => x !== null));
            const tono = Number.isFinite(minimo) ? tonoCarga(minimo) : undefined;
            return (
              <li key={d.nombre} className="dispositivo" aria-label={t.nivelesDe(d.nombre, texto)}>
                <span className="dispositivo-nombre" aria-hidden="true">
                  {d.nombre}
                </span>
                {d.bateria !== null && (
                  <span className="dispositivo-barra">
                    <Barra fraccion={d.bateria / 100} color={COLOR[tonoCarga(d.bateria)]} />
                  </span>
                )}
                <span className={`dispositivo-valor${tono && tono !== 'ok' ? ` tono-${tono}` : ''}`} aria-hidden="true">
                  {texto}
                </span>
              </li>
            );
          })}
        </ul>
      )}
      {!auriculares && <p className="nota centrada">{t.pistaAuriculares}</p>}
    </Seccion>
  );
}

export function Sistema({ estado }: { estado: EstadoPanel }) {
  const t = useTextos();
  const b = estado.bateria;
  const bt = estado.bluetooth;
  if (!b && bt === null) return <Midiendo />;
  return (
    <div className="pestana-contenido">
      {b && <Bateria b={b} />}
      {/*
        S5 (temperatures and fans) goes here, in its own file:
          {estado.sensores && <Sensores sensores={estado.sensores} />}
        Keep it between the battery and the devices, and keep its data in its
        own `EstadoPanel` field.
      */}
      {!b && bt?.length === 0 ? (
        <div className="sistema-vacio">
          <p className="nota centrada">{t.sinBateriaNiDispositivos}</p>
          <p className="nota centrada">{t.pistaAuriculares}</p>
        </div>
      ) : (
        bt !== null && <Dispositivos lista={bt} />
      )}
    </div>
  );
}
