import { useId, useState, type ReactNode } from 'react';
import { Barra } from './Barra';
import { Chevron } from './iconos';

/** A card per volume or physical disk: title, usage bar, a line, a mini chart. */
export function Tarjeta({
  titulo,
  subtitulo,
  fraccion,
  color,
  linea,
  aviso,
  children,
  detalles,
  acciones,
}: {
  titulo: string;
  subtitulo?: string;
  fraccion?: number;
  color?: string;
  linea?: ReactNode;
  aviso?: string;
  children?: ReactNode;
  detalles?: ReactNode;
  acciones?: ReactNode;
}) {
  const [abierta, setAbierta] = useState(false);
  const id = useId();
  return (
    <div className="tarjeta">
      <div className="tarjeta-cabeza">
        <span className="tarjeta-titulo">{titulo}</span>
        {subtitulo && <span className="tarjeta-subtitulo">{subtitulo}</span>}
      </div>
      {fraccion !== undefined && <Barra fraccion={fraccion} color={color} />}
      {linea && <div className="tarjeta-linea">{linea}</div>}
      {aviso && <div className="tarjeta-aviso tono-aviso">{aviso}</div>}
      {children}
      {(detalles || acciones) && (
        <div className="tarjeta-pie">
          {detalles && (
            <button
              type="button"
              className="enlace tarjeta-detalles-boton"
              aria-expanded={abierta}
              aria-controls={id}
              onClick={() => setAbierta(!abierta)}
            >
              <Chevron abierto={abierta} />
              Detalles
            </button>
          )}
          {acciones && <div className="tarjeta-acciones">{acciones}</div>}
        </div>
      )}
      {detalles && abierta && (
        <div className="tarjeta-detalles" id={id}>
          {detalles}
        </div>
      )}
    </div>
  );
}
