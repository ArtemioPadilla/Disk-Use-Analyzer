// The welcome (B9): five steps that replace the tabs the first time. Every
// button sends a menu id from `PrimeraVezPanel`; nothing is decided here.

import { useState } from 'react';
import { useFuente } from './fuente';
import type { PrimeraVezPanel } from './tipos';
import { Boton } from './ui/Boton';

const PASOS = ['Bienvenida', 'Acceso total al disco', 'Avisos', 'Actualizaciones', 'Qué enseñar'];

export function PrimeraVez({ primeraVez }: { primeraVez: PrimeraVezPanel }) {
  const fuente = useFuente();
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
        Paso {paso + 1} de {PASOS.length}
      </p>
      <h2 className="paso-titulo">{PASOS[paso]}</h2>

      <div className="paso-cuerpo">
        {paso === 0 && (
          <>
            <p>Vigila el espacio de tu disco desde la barra de menús y te dice qué puedes liberar sin perder nada.</p>
            <p>Nada se borra sin que lo confirmes, y siempre sabrás qué vuelve solo y qué no.</p>
          </>
        )}
        {paso === 1 && (
          <>
            <p>
              Para medir Docker y tus archivos, macOS pide el Acceso total al disco. Sin él, esas cifras salen como
              «sin medir».
            </p>
            {pv.acceso_total ? (
              <p className="paso-estado tono-ok">✓ Concedido</p>
            ) : (
              <>
                <Boton variante="primario" ancho onClick={() => enviar(pv.abrir_acceso_total)}>
                  Abrir Ajustes del Sistema
                </Boton>
                <p className="nota centrada">Se marca solo cuando vuelvas a abrir la app.</p>
              </>
            )}
          </>
        )}
        {paso === 2 && (
          <>
            <p>Un aviso cuando quede poco espacio o el disco informe de un problema. Nada más.</p>
            <Boton variante="primario" ancho onClick={() => enviar(pv.notificaciones)}>
              Permitir avisos
            </Boton>
          </>
        )}
        {paso === 3 && (
          <>
            <p>¿Buscar versiones nuevas automáticamente? Solo consulta GitHub; nada de tu Mac sale de él.</p>
            <div className="opciones-dos" role="group" aria-label="Buscar actualizaciones">
              <Boton
                variante={pv.actualizaciones.activas ? 'primario' : 'secundario'}
                onClick={() => enviar(pv.actualizaciones.activar)}
                className="opcion"
              >
                Sí
                {pv.actualizaciones.activas && <span className="solo-lector"> (elegido)</span>}
              </Boton>
              <Boton
                variante={!pv.actualizaciones.activas ? 'primario' : 'secundario'}
                onClick={() => enviar(pv.actualizaciones.desactivar)}
                className="opcion"
              >
                No
                {!pv.actualizaciones.activas && <span className="solo-lector"> (elegido)</span>}
              </Boton>
            </div>
          </>
        )}
        {paso === 4 && (
          <>
            <p>Elige qué enseña el panel. Se cambia después en el menú, en Ajustes › Secciones.</p>
            <div className="presets" role="radiogroup" aria-label="Qué enseñar">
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
          <Boton onClick={() => setPaso(paso - 1)}>Atrás</Boton>
        ) : (
          <span />
        )}
        {ultimo ? (
          <Boton variante="primario" onClick={() => enviar(pv.terminar)}>
            Terminar
          </Boton>
        ) : (
          <Boton variante="primario" onClick={() => setPaso(paso + 1)}>
            Siguiente
          </Boton>
        )}
      </div>
    </div>
  );
}
