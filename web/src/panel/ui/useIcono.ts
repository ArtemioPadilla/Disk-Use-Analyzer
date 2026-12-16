import { useEffect, useState } from 'react';
import { useFuente, type Fuente } from '../fuente';

// One request per app id and source, shared by every list that shows it.
const caches = new WeakMap<Fuente, Map<string, Promise<string | null>>>();

export function useIcono(id: string): string | null {
  const fuente = useFuente();
  const [icono, setIcono] = useState<string | null>(null);
  useEffect(() => {
    let cache = caches.get(fuente);
    if (!cache) caches.set(fuente, (cache = new Map()));
    let p = cache.get(id);
    if (!p) {
      p = fuente.iconoApp(id).catch(() => null);
      cache.set(id, p);
    }
    let vivo = true;
    p.then((url) => {
      // Only data: URLs; anything else would need a looser CSP anyway.
      if (vivo) setIcono(url && url.startsWith('data:image/') ? url : null);
    });
    return () => {
      vivo = false;
    };
  }, [fuente, id]);
  return icono;
}
