import type { ReactNode } from 'react';

/** A labelled figure: small label, big value, optional hint. */
export function Cifra({
  etiqueta,
  valor,
  icono,
  pista,
  tono,
  grande,
}: {
  etiqueta: string;
  valor: ReactNode;
  icono?: ReactNode;
  pista?: string;
  tono?: 'ok' | 'aviso' | 'critico' | 'lectura' | 'escritura';
  grande?: boolean;
}) {
  return (
    <div className={`cifra${grande ? ' cifra-grande' : ''}`}>
      <div className="cifra-etiqueta">
        {icono}
        <span>{etiqueta}</span>
      </div>
      <div className={`cifra-valor${tono ? ` tono-${tono}` : ''}`}>{valor}</div>
      {pista && <div className="cifra-pista">{pista}</div>}
    </div>
  );
}
