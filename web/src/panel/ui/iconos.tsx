// Small inline icons. Hand-drawn SVG so the panel ships no icon font.

interface P {
  className?: string;
}

/** The icon an app gets when the app gives none. */
export function IconoAppGenerico({ className }: P) {
  return (
    <svg className={className} viewBox="0 0 20 20" aria-hidden="true" data-testid="icono-generico">
      <rect x="2.5" y="2.5" width="15" height="15" rx="4" fill="var(--relleno-fuerte)" stroke="var(--separador)" />
      <rect x="6" y="6" width="3" height="3" rx="0.8" fill="var(--texto-3)" />
      <rect x="11" y="6" width="3" height="3" rx="0.8" fill="var(--texto-3)" />
      <rect x="6" y="11" width="3" height="3" rx="0.8" fill="var(--texto-3)" />
      <rect x="11" y="11" width="3" height="3" rx="0.8" fill="var(--texto-3)" />
    </svg>
  );
}

export function Chevron({ abierto }: { abierto: boolean }) {
  return (
    <svg className={`chevron${abierto ? ' abierto' : ''}`} viewBox="0 0 10 10" aria-hidden="true">
      <path d="M3.5 2 L6.5 5 L3.5 8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function Candado() {
  return (
    <svg className="candado" viewBox="0 0 10 12" aria-hidden="true">
      <rect x="1" y="5" width="8" height="6.5" rx="1.5" fill="currentColor" />
      <path d="M3 5 V3.5 a2 2 0 0 1 4 0 V5" fill="none" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

/** A coloured dot, the same one a category has everywhere. */
export function Punto({ color }: { color: string }) {
  return <span className="punto" style={{ background: color }} aria-hidden="true" />;
}

export function Flecha({ sentido }: { sentido: 'abajo' | 'arriba' }) {
  return (
    <span className={`flecha flecha-${sentido}`} aria-hidden="true">
      {sentido === 'abajo' ? '↓' : '↑'}
    </span>
  );
}
