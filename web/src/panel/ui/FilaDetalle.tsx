import type { ReactNode } from 'react';
import { Punto } from './iconos';

/** Name and value on one line, with the dot of its colour. */
export function FilaDetalle({
  nombre,
  valor,
  color,
  tono,
}: {
  nombre: ReactNode;
  valor: ReactNode;
  color?: string;
  tono?: 'ok' | 'aviso' | 'critico';
}) {
  return (
    <div className="fila-detalle">
      {color && <Punto color={color} />}
      <span className="fila-detalle-nombre">{nombre}</span>
      <span className={`fila-detalle-valor${tono ? ` tono-${tono}` : ''}`}>{valor}</span>
    </div>
  );
}
