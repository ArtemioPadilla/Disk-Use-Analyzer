import type { ReactNode } from 'react';

/** Title in the centre, small slots on each side, as Stats' popovers. */
export function Cabecera({ titulo, izquierda, derecha }: { titulo: string; izquierda?: ReactNode; derecha?: ReactNode }) {
  return (
    <header className="cabecera">
      <div className="cabecera-lado">{izquierda}</div>
      <h1 className="cabecera-titulo">{titulo}</h1>
      <div className="cabecera-lado cabecera-derecha">{derecha}</div>
    </header>
  );
}
