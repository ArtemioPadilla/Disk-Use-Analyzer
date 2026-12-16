// The web UI's dictionary: both languages have the same keys and the same
// placeholders, the browser's language picks one, and the static markup of
// the Astro pages follows it too.
import { describe, it, expect, vi, afterEach } from 'vitest';
import { TEXTOS, idioma, idiomaDe, t, traducirPagina, type Clave } from './i18n';
import { api } from './api';
import { ponerIdiomaNavegador } from '../test-setup';

const huecos = (texto: string) => [...texto.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  delete document.documentElement.dataset.i18nTitulo;
});

describe('the dictionary', () => {
  it('has the same keys in Spanish and English', () => {
    expect(Object.keys(TEXTOS.en).sort()).toEqual(Object.keys(TEXTOS.es).sort());
  });

  it('has the same placeholders in both languages', () => {
    for (const clave of Object.keys(TEXTOS.es) as Clave[]) {
      expect(huecos(TEXTOS.en[clave]), clave).toEqual(huecos(TEXTOS.es[clave]));
    }
  });

  it('has no empty text', () => {
    for (const lengua of ['es', 'en'] as const) {
      for (const [clave, texto] of Object.entries(TEXTOS[lengua])) {
        expect(texto.trim(), `${lengua}.${clave}`).not.toBe('');
      }
    }
  });
});

describe('the language', () => {
  it('is Spanish for any "es" tag and English for anything else', () => {
    expect(idiomaDe('es')).toBe('es');
    expect(idiomaDe('es-MX')).toBe('es');
    expect(idiomaDe('ES-es')).toBe('es');
    expect(idiomaDe('en-US')).toBe('en');
    expect(idiomaDe('fr-FR')).toBe('en');
    expect(idiomaDe('')).toBe('en');
    expect(idiomaDe(undefined)).toBe('en');
  });

  it('follows the browser on every call', () => {
    ponerIdiomaNavegador('es-AR');
    expect(idioma()).toBe('es');
    expect(t('pagina.ajustes')).toBe('Ajustes');
    ponerIdiomaNavegador('en-GB');
    expect(idioma()).toBe('en');
    expect(t('pagina.ajustes')).toBe('Settings');
  });
});

describe('t()', () => {
  it('fills the placeholders it is given and leaves the rest visible', () => {
    ponerIdiomaNavegador('en-US');
    expect(t('agentes.cadaH', { n: 6 })).toBe('Every 6 h');
    expect(t('agentes.cadaH')).toBe('Every {n} h');
    ponerIdiomaNavegador('es-ES');
    expect(t('agentes.cadaH', { n: 6 })).toBe('Cada 6 h');
  });
});

describe('traducirPagina', () => {
  const marcado = () => {
    document.documentElement.dataset.i18nTitulo = 'pagina.archivos';
    document.body.innerHTML = `
      <span data-i18n="pagina.ajustes">Ajustes</span>
      <button data-i18n-aria="pagina.tema" aria-label="Cambiar tema"></button>
      <input data-i18n-placeholder="archivos.buscar" placeholder="Buscar archivos..." />
      <span data-i18n="no.existe">se queda</span>`;
  };

  it('switches the static markup and the title to English', () => {
    ponerIdiomaNavegador('en-US');
    marcado();
    traducirPagina();
    expect(document.querySelector('[data-i18n="pagina.ajustes"]')!.textContent).toBe('Settings');
    expect(document.querySelector('button')!.getAttribute('aria-label')).toBe('Toggle theme');
    expect((document.querySelector('input') as HTMLInputElement).placeholder).toBe('Search files...');
    expect(document.querySelector('[data-i18n="no.existe"]')!.textContent).toBe('se queda');
    expect(document.title).toBe('File Browser — Disk Analyzer');
  });

  it('keeps Spanish for a Spanish browser', () => {
    marcado();
    traducirPagina();
    expect(document.querySelector('[data-i18n="pagina.ajustes"]')!.textContent).toBe('Ajustes');
    expect(document.title).toBe('Archivos — Disk Analyzer');
  });
});

describe('the API client', () => {
  it('asks the server for the browser language', async () => {
    ponerIdiomaNavegador('en-US');
    const fetch = vi.fn(async () => ({ ok: true, status: 200, json: async () => ({}) }));
    vi.stubGlobal('fetch', fetch);
    await api.getSystemInfo();
    const cabeceras = (fetch.mock.calls[0] as unknown as [string, RequestInit])[1].headers as Record<string, string>;
    expect(cabeceras['Accept-Language']).toBe('en');
  });
});
