// Where the panel gets its data and sends its clicks.
//
// `fuenteTauri` talks to the menu-bar app; `fuenteFalsa` (fuenteFalsa.ts)
// serves synthetic fixtures for `npm run panel:dev` and the tests. The panel
// has no actions of its own: `accion` sends back a menu id it received, and
// Rust only accepts ids that are in the menu at that moment.

import { createContext, useContext } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { EstadoPanel, Pestana } from './tipos';

export interface Fuente {
  estado(): Promise<EstadoPanel>;
  suscribir(cb: (e: EstadoPanel) => void): () => void;
  /** A menu id, validated in Rust. */
  accion(id: string): Promise<void>;
  /** A `data:` URL, or `null` when the app has no icon to give. */
  iconoApp(id: string): Promise<string | null>;
  pedirAlto(px: number): void;
  /** Tells Rust which tab is visible, so it measures only what is shown. */
  pestana(p: Pestana): void;
  /** Hides the panel (Esc). */
  cerrar(): void;
  /** Opens the native menu. Resolves `false` when that is not possible. */
  abrirMenu(): Promise<boolean>;
}

const nada = () => {};

export const fuenteTauri: Fuente = {
  estado: () => invoke<EstadoPanel>('estado_panel'),
  suscribir(cb) {
    let quitar: (() => void) | null = null;
    let terminado = false;
    listen<EstadoPanel>('panel:estado', (e) => cb(e.payload)).then(
      (un) => {
        // Unsubscribed before `listen` resolved: drop it right away.
        if (terminado) un();
        else quitar = un;
      },
      nada,
    );
    return () => {
      terminado = true;
      quitar?.();
    };
  },
  accion: (id) => invoke<void>('accion', { id }),
  iconoApp: (id) => invoke<string | null>('icono_app', { id }).catch(() => null),
  pedirAlto: (px) => void invoke('pedir_alto', { px }).catch(nada),
  pestana: (p) => void invoke('pestana', { pestana: p }).catch(nada),
  cerrar: () => void invoke('cerrar_panel').catch(nada),
  abrirMenu: () =>
    invoke<boolean | null>('abrir_menu').then(
      (r) => r !== false,
      () => false,
    ),
};

export const FuenteContexto = createContext<Fuente | null>(null);

export function useFuente(): Fuente {
  const f = useContext(FuenteContexto);
  if (!f) throw new Error('useFuente fuera de <FuenteContexto.Provider>');
  return f;
}
