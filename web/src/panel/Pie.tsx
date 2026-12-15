import { useState } from 'react';
import { accionDe } from './accion';
import { useFuente } from './fuente';
import { useTextos } from './textos';
import type { PiePanel } from './tipos';
import { Boton, BotonAccion } from './ui/Boton';

/** Analyzer, alert rules, the native menu ("⋯"), version and updates. */
export function Pie({ pie }: { pie: PiePanel }) {
  const fuente = useFuente();
  const t = useTextos();
  // Opening the native menu from code is not guaranteed; when it fails, the
  // button gives way to a hint.
  const [sinMenu, setSinMenu] = useState(false);
  return (
    <footer className="pie">
      {pie.actualizacion && (
        <div className="actualizacion">
          <span>{t.hayVersionNueva}</span>
          <BotonAccion accion={pie.actualizacion} variante="primario" pequeno />
        </div>
      )}
      <div className="pie-fila">
        {pie.analizador && <BotonAccion accion={accionDe(pie.analizador, t.abrirAnalizador)} pequeno />}
        <span className="pie-espacio" />
        {pie.avisos && <BotonAccion accion={accionDe(pie.avisos, t.avisos)} pequeno />}
        {!sinMenu && (
          <Boton
            pequeno
            etiqueta={t.masOpciones}
            titulo={t.masOpciones}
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
      {sinMenu && <p className="nota centrada">{t.sinMenu}</p>}
      <div className="pie-version">{t.version(pie.version)}</div>
    </footer>
  );
}
