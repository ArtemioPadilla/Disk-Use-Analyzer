import type { ReactNode } from 'react';
import { accionDe } from '../accion';
import { BotonAccion } from './Boton';
import { IconoAppGenerico } from './iconos';
import { useIcono } from './useIcono';

export interface FilaApp {
  id: string;
  nombre: string;
  valor: ReactNode;
  /** "Mostrar en Finder", "Cerrar…": a menu id with its label. */
  accion?: { id: string; titulo: string } | null;
}

function IconoApp({ id }: { id: string }) {
  const url = useIcono(id);
  return url ? <img className="icono-app" src={url} alt="" /> : <IconoAppGenerico className="icono-app" />;
}

/** Apps with their icon, a value and an optional button. */
export function ListaApps({
  apps,
  etiqueta,
  apilado,
}: {
  apps: FilaApp[];
  etiqueta: string;
  /** Value under the name, for long values next to a button. */
  apilado?: boolean;
}) {
  return (
    <ul className={`lista-apps${apilado ? ' apilado' : ''}`} aria-label={etiqueta}>
      {apps.map((a) => (
        <li key={a.id} className="lista-apps-fila">
          <IconoApp id={a.id} />
          <span className="lista-apps-texto">
            <span className="lista-apps-nombre">{a.nombre}</span>
            <span className="lista-apps-valor">{a.valor}</span>
          </span>
          {a.accion && <BotonAccion accion={accionDe(a.accion.id, a.accion.titulo)} pequeno />}
        </li>
      ))}
    </ul>
  );
}
