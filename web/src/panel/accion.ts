import type { AccionPanel } from './tipos';

/**
 * A bare menu id that the contract sends on its own (`monitor`, `ver`,
 * `cerrar`…) as an action with its label. The id is passed through as is.
 */
export function accionDe(id: string, titulo: string, habilitada = true): AccionPanel {
  return { id, titulo, detalle: null, bytes: null, consecuencia: null, admin: false, habilitada };
}

export const MONITOR = 'Abrir Monitor de Actividad';
