// The panel: header, tabs and the visible tab, or the welcome the first time.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Actividad } from './Actividad';
import { Cpu } from './Cpu';
import { Disco } from './Disco';
import { FuenteContexto, type Fuente } from './fuente';
import { Memoria } from './Memoria';
import { Midiendo } from './Midiendo';
import { Pie } from './Pie';
import { PrimeraVez } from './PrimeraVez';
import { Sistema } from './Sistema';
import { Red } from './Red';
import { IdiomaContexto, idiomaDelSistema, TEXTOS } from './textos';
import type { EstadoPanel, Pestana } from './tipos';
import { Cabecera } from './ui/Cabecera';
import { Pestanas } from './ui/Pestanas';
import { validar } from './validar';

const CONOCIDAS: Pestana[] = ['disco', 'actividad', 'memoria', 'cpu', 'red', 'sistema'];

/** Tabs to show: known ones, in Rust's order, Disco always first. */
export function pestanasVisibles(e: EstadoPanel): Pestana[] {
  const resto = e.pestanas.filter((p, i) => p !== 'disco' && CONOCIDAS.includes(p) && e.pestanas.indexOf(p) === i);
  return ['disco', ...resto];
}

function Contenido({ estado, pestana }: { estado: EstadoPanel; pestana: Pestana }) {
  switch (pestana) {
    case 'actividad':
      return <Actividad actividad={estado.actividad} />;
    case 'memoria':
      return <Memoria estado={estado} />;
    case 'cpu':
      return <Cpu cpu={estado.cpu} />;
    case 'sistema':
      return <Sistema estado={estado} />;
    case 'red':
      return <Red red={estado.red} />;
    default:
      return <Disco estado={estado} />;
  }
}

export function App({ fuente }: { fuente: Fuente }) {
  const [estado, setEstado] = useState<EstadoPanel | null>(null);
  const [problemas, setProblemas] = useState<string[]>([]);
  const [elegida, setElegida] = useState<Pestana>('disco');
  const raiz = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let vivo = true;
    const recibir = (x: unknown) => {
      if (!vivo) return;
      const p = validar(x);
      if (p.length) {
        // Keep the last good state on screen; say what was wrong in the console.
        console.warn('[panel] estado que no cumple tipos.ts:', p);
        setProblemas(p);
        return;
      }
      setProblemas([]);
      setEstado(x as EstadoPanel);
    };
    fuente.estado().then(recibir, (err) => console.warn('[panel] estado_panel falló:', err));
    const quitar = fuente.suscribir(recibir);
    return () => {
      vivo = false;
      quitar();
    };
  }, [fuente]);

  const pestanas = estado ? pestanasVisibles(estado) : (['disco'] as Pestana[]);
  const activa = pestanas.includes(elegida) ? elegida : pestanas[0];
  const bienvenida = estado?.primera_vez ?? null;
  // Rust's language once it arrives; the webview's (the Mac's) until then.
  const idioma = estado?.idioma ?? idiomaDelSistema();
  const t = TEXTOS[idioma];
  // In the same commit as the texts: a passive effect would run in a later
  // task, and in between English text sits under lang="es".
  useLayoutEffect(() => {
    document.documentElement.lang = idioma;
  }, [idioma]);

  // Rust only measures what the visible tab shows (P0.2's demand).
  const listo = estado !== null;
  useEffect(() => {
    if (listo && !bienvenida) fuente.pestana(activa);
  }, [fuente, activa, listo, bienvenida]);

  const cambiar = useCallback((p: Pestana) => setElegida(p), []);

  useEffect(() => {
    const tecla = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        fuente.cerrar();
        return;
      }
      if (e.metaKey && !e.altKey && !e.ctrlKey && /^[1-9]$/.test(e.key) && !bienvenida) {
        const p = pestanas[Number(e.key) - 1];
        if (p) {
          e.preventDefault();
          setElegida(p);
        }
      }
    };
    window.addEventListener('keydown', tecla);
    return () => window.removeEventListener('keydown', tecla);
  }, [fuente, pestanas, bienvenida]);

  // The window is as tall as the content: Rust sizes it (capped) on request.
  useEffect(() => {
    const el = raiz.current;
    if (!el) return;
    const medir = () => fuente.pedirAlto(Math.ceil(el.getBoundingClientRect().height));
    medir();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(medir);
    ro.observe(el);
    return () => ro.disconnect();
  }, [fuente]);

  return (
    <FuenteContexto.Provider value={fuente}>
      <IdiomaContexto.Provider value={idioma}>
      <div className="panel" ref={raiz}>
        <Cabecera
          titulo="Disk Use Analyzer"
          derecha={estado?.pausado ? <span className="chip chip-aviso">{t.enPausa}</span> : null}
        />
        {!estado ? (
          problemas.length ? (
            <p className="nota centrada tono-critico" role="alert">
              {t.datosIlegibles}
            </p>
          ) : (
            <Midiendo />
          )
        ) : bienvenida ? (
          <PrimeraVez primeraVez={bienvenida} />
        ) : (
          <>
            {pestanas.length > 1 && <Pestanas pestanas={pestanas} activa={activa} onCambio={cambiar} />}
            <main id={`contenido-${activa}`} role="tabpanel" aria-labelledby={`pestana-${activa}`} className="contenido">
              <Contenido estado={estado} pestana={activa} />
            </main>
            <Pie pie={estado.pie} />
          </>
        )}
      </div>
      </IdiomaContexto.Provider>
    </FuenteContexto.Provider>
  );
}
