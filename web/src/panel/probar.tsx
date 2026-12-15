// Test helpers: render a piece of the panel with a fake source whose methods
// are spies.

import { render } from '@testing-library/react';
import type { ReactElement } from 'react';
import { vi } from 'vitest';
import { FuenteContexto } from './fuente';
import { crearFuenteFalsa, estadoFalso, type FuenteFalsa } from './fuenteFalsa';
import type { EstadoPanel } from './tipos';

export function fuenteEspia(estado: EstadoPanel = estadoFalso()): FuenteFalsa {
  const f = crearFuenteFalsa(estado);
  vi.spyOn(f, 'accion');
  vi.spyOn(f, 'cerrar');
  vi.spyOn(f, 'pestana');
  vi.spyOn(f, 'pedirAlto');
  vi.spyOn(f, 'abrirMenu');
  vi.spyOn(f, 'iconoApp');
  return f;
}

export function conFuente(ui: ReactElement, fuente: FuenteFalsa = fuenteEspia()) {
  return { fuente, ...render(<FuenteContexto.Provider value={fuente}>{ui}</FuenteContexto.Provider>) };
}
