import { useState } from 'react';
import { accionDe } from './accion';
import { useFuente } from './fuente';
import type { PiePanel } from './tipos';
import { Boton, BotonAccion } from './ui/Boton';

/** Analyzer, alert rules, the native menu ("⋯"), version and updates. */
export function Pie({ pie }: { pie: PiePanel }) {
  const fuente = useFuente();
  // Opening the native menu from code is not guaranteed; when it fails, the
  // button gives way to a hint.
  const [sinMenu, setSinMenu] = useState(false);
  return (
    <footer className="pie">
      {pie.actualizacion && (
        <div className="actualizacion">
          <span>Hay una versión nueva</span>
          <BotonAccion accion={pie.actualizacion} variante="primario" pequeno />
        </div>
      )}
      <div className="pie-fila">
        {pie.analizador && <BotonAccion accion={accionDe(pie.analizador, 'Abrir analizador completo')} pequeno />}
        <span className="pie-espacio" />
        {pie.avisos && <BotonAccion accion={accionDe(pie.avisos, 'Avisos…')} pequeno />}
        {!sinMenu && (
          <Boton
            pequeno
            etiqueta="Más opciones"
            titulo="Más opciones"
            className="boton-menu"
            onClick={() => {
              void fuente.abrirMenu().then((ok) => {
                if (!ok) setSinMenu(true);
              });
            }}
          >
            ⋯
          </Boton>
        )}
      </div>
      {sinMenu && <p className="nota centrada">clic derecho en el icono para más opciones</p>}
      <div className="pie-version">Versión {pie.version}</div>
    </footer>
  );
}
