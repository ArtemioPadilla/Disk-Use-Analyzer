import { useId, type ReactNode } from 'react';

/** A block with its title centred between two hairlines, as in Stats. */
export function Seccion({ titulo, children, className }: { titulo: string; children: ReactNode; className?: string }) {
  const id = useId();
  return (
    <section className={`seccion${className ? ` ${className}` : ''}`} aria-labelledby={id}>
      <h2 className="seccion-titulo" id={id}>
        <span>{titulo}</span>
      </h2>
      {children}
    </section>
  );
}
