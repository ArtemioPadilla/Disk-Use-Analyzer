// The welcome (B9): five steps that replace the tabs the first time. Every
// button sends a menu id from `PrimeraVezPanel`; nothing is decided here.

import { useState } from 'react';
import { useFuente } from './fuente';
import { useTextos } from './textos';
import type { PrimeraVezPanel } from './tipos';
import { Boton } from './ui/Boton';

export function PrimeraVez({ primeraVez }: { primeraVez: PrimeraVezPanel }) {
  const fuente = useFuente();
  const t = useTextos();
  const PASOS = t.pasos;
  const [paso, setPaso] = useState(0);
  const [preset, setPreset] = useState<string | null>(null);
  const enviar = (id: string) => void fuente.accion(id);
  const pv = primeraVez;
  const ultimo = paso === PASOS.length - 1;

  return (
    <div className="primera-vez">
      <div className="pasos" aria-hidden="true">
        {PASOS.map((p, i) => (
          <span key={p} className={`paso-punto${i === paso ? ' actual' : i < paso ? ' hecho' : ''}`} />
        ))}
      </div>
      <p className="paso-cuenta" aria-live="polite">
        {t.pasoDe(paso + 1, PASOS.length)}
      </p>
      <h2 className="paso-titulo">{PASOS[paso]}</h2>

      <div className="paso-cuerpo">
        {paso === 0 && (
          <>
            <p>{t.bienvenida1}</p>
            <p>{t.bienvenida2}</p>
          </>
        )}
        {paso === 1 && (
          <>
            <p>{t.accesoExplica}</p>
            {pv.acceso_total ? (
              <p className="paso-estado tono-ok">{t.concedido}</p>
            ) : (
              <>
                <Boton variante="primario" ancho onClick={() => enviar(pv.abrir_acceso_total)}>
                  {t.abrirAjustes}
                </Boton>
                <p className="nota centrada">{t.seMarcaSolo}</p>
              </>
            )}
          </>
        )}
        {paso === 2 && (
          <>
            <p>{t.avisosExplica}</p>
            <Boton variante="primario" ancho onClick={() => enviar(pv.notificaciones)}>
              {t.permitirAvisos}
            </Boton>
          </>
        )}
        {paso === 3 && (
          <>
            <p>{t.actualizacionesExplica}</p>
            <div className="opciones-dos" role="group" aria-label={t.buscarActualizaciones}>
              <Boton
                variante={pv.actualizaciones.activas ? 'primario' : 'secundario'}
                onClick={() => enviar(pv.actualizaciones.activar)}
                className="opcion"
              >
                {t.si}
                {pv.actualizaciones.activas && <span className="solo-lector">{t.elegido}</span>}
              </Boton>
              <Boton
                variante={!pv.actualizaciones.activas ? 'primario' : 'secundario'}
                onClick={() => enviar(pv.actualizaciones.desactivar)}
                className="opcion"
              >
                {t.no}
                {!pv.actualizaciones.activas && <span className="solo-lector">{t.elegido}</span>}
              </Boton>
            </div>
          </>
        )}
        {paso === 4 && (
          <>
            <p>{t.queEnsenarExplica}</p>
            <div className="presets" role="radiogroup" aria-label={t.queEnsenar}>
              {pv.presets.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  role="radio"
                  aria-checked={preset === p.id}
                  className={`preset${preset === p.id ? ' elegido' : ''}`}
                  onClick={() => {
                    setPreset(p.id);
                    enviar(p.id);
                  }}
                >
                  <span className="preset-titulo">{p.titulo}</span>
                  <span className="preset-descripcion">{p.descripcion}</span>
                </button>
              ))}
            </div>
          </>
        )}
      </div>

      <div className="paso-navegacion">
        {paso > 0 ? (
          <Boton onClick={() => setPaso(paso - 1)}>{t.atras}</Boton>
        ) : (
          <span />
        )}
        {ultimo ? (
          <Boton variante="primario" onClick={() => enviar(pv.terminar)}>
            {t.terminar}
          </Boton>
        ) : (
          <Boton variante="primario" onClick={() => setPaso(paso + 1)}>
            {t.siguiente}
          </Boton>
        )}
      </div>
    </div>
  );
}
