import type { ReactNode } from 'react';
import { useFuente } from '../fuente';
import type { AccionPanel, Consecuencia } from '../tipos';
import { useTextos } from '../textos';
import { Candado } from './iconos';

export type Variante = 'primario' | 'secundario' | 'aviso' | 'destructivo';

/** How each consequence looks; the words that say what the user loses are in `textos.ts`. */
export const ESTILO_CONSECUENCIA: Record<Consecuencia, Variante> = {
  regenera: 'secundario',
  redescarga: 'aviso',
  permanente: 'destructivo',
};

export function Boton({
  variante = 'secundario',
  children,
  onClick,
  disabled,
  ancho,
  pequeno,
  admin,
  titulo,
  etiqueta,
  className,
}: {
  variante?: Variante;
  children: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
  ancho?: boolean;
  pequeno?: boolean;
  admin?: boolean;
  titulo?: string;
  /** Accessible name, when the visible text is a symbol. */
  etiqueta?: string;
  className?: string;
}) {
  const t = useTextos();
  const clases = ['boton', `boton-${variante}`, ancho && 'boton-ancho', pequeno && 'boton-pequeno', className]
    .filter(Boolean)
    .join(' ');
  return (
    <button type="button" className={clases} onClick={onClick} disabled={disabled} title={titulo} aria-label={etiqueta} data-variante={variante}>
      {children}
      {admin && (
        <>
          <Candado />
          <span className="solo-lector">{t.pideAdminLector}</span>
        </>
      )}
    </button>
  );
}

/**
 * A button that sends a menu id. Its look follows the action's consequence;
 * `bloqueado` disables it while a cleanup runs, on top of `habilitada`.
 */
export function BotonAccion({
  accion,
  etiqueta,
  variante,
  bloqueado,
  ancho,
  pequeno,
}: {
  accion: AccionPanel;
  etiqueta?: ReactNode;
  variante?: Variante;
  bloqueado?: boolean;
  ancho?: boolean;
  pequeno?: boolean;
}) {
  const fuente = useFuente();
  const t = useTextos();
  const estilo = accion.consecuencia ? ESTILO_CONSECUENCIA[accion.consecuencia] : null;
  return (
    <Boton
      variante={variante ?? estilo ?? 'secundario'}
      disabled={!accion.habilitada || bloqueado}
      onClick={() => void fuente.accion(accion.id)}
      ancho={ancho}
      pequeno={pequeno}
      admin={accion.admin}
      titulo={accion.admin ? t.pideAdmin : undefined}
    >
      {etiqueta ?? accion.titulo}
    </Boton>
  );
}
