import type { KeyboardEvent } from 'react';
import { useTextos } from '../textos';
import type { Pestana } from '../tipos';

/** A segmented control. Arrows move between tabs; ⌘1–⌘4 live in App. */
export function Pestanas({
  pestanas,
  activa,
  onCambio,
}: {
  pestanas: Pestana[];
  activa: Pestana;
  onCambio: (p: Pestana) => void;
}) {
  const t = useTextos();
  const mover = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    const paso = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!paso) return;
    e.preventDefault();
    const siguiente = pestanas[(i + paso + pestanas.length) % pestanas.length];
    onCambio(siguiente);
    document.getElementById(`pestana-${siguiente}`)?.focus();
  };
  return (
    <div className="pestanas" role="tablist" aria-label={t.secciones}>
      {pestanas.map((p, i) => (
        <button
          key={p}
          type="button"
          role="tab"
          id={`pestana-${p}`}
          aria-selected={p === activa}
          aria-controls={`contenido-${p}`}
          className={`pestana${p === activa ? ' activa' : ''}`}
          onClick={() => onCambio(p)}
          onKeyDown={(e) => mover(e, i)}
          title={`${t.pestana[p]} (⌘${i + 1})`}
        >
          {t.pestana[p]}
        </button>
      ))}
    </div>
  );
}
