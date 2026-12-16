import { useTextos } from './textos';

/** What a tab shows until Rust sends its first measurement. */
export function Midiendo() {
  const t = useTextos();
  return (
    <div className="midiendo" role="status">
      {t.midiendo}
    </div>
  );
}
