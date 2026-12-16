// jsdom says the browser is "en-US". The UI follows the browser's language,
// and most tests assert Spanish texts, so every test starts in Spanish; a
// test that wants English sets `navigator.language` itself (see
// `ponerIdiomaNavegador`), and the next test starts in Spanish again.

import { beforeEach } from 'vitest';

export function ponerIdiomaNavegador(idioma: string): void {
  Object.defineProperty(window.navigator, 'language', { value: idioma, configurable: true });
}

beforeEach(() => {
  ponerIdiomaNavegador('es-ES');
});
