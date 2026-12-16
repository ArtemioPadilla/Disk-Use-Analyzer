import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, within } from '@testing-library/react';
import { ponerIdiomaNavegador } from '../test-setup';
import { App } from './App';
import { escenario, estadoFalso } from './fuenteFalsa';
import { fuenteEspia } from './probar';
import { idiomaDe, TEXTOS } from './textos';
import { validar } from './validar';
import type { EstadoPanel } from './tipos';

afterEach(cleanup);

/** Every key path of a dictionary, with the kind of value it holds. */
function forma(x: unknown, ruta = ''): string[] {
  if (Array.isArray(x)) return [`${ruta}: lista de ${x.length}`];
  if (x !== null && typeof x === 'object') {
    return Object.keys(x)
      .sort()
      .flatMap((k) => forma((x as Record<string, unknown>)[k], ruta ? `${ruta}.${k}` : k));
  }
  return [`${ruta}: ${typeof x}`];
}

function textosHoja(x: unknown): string[] {
  if (typeof x === 'string') return [x];
  if (Array.isArray(x)) return x.flatMap(textosHoja);
  if (x !== null && typeof x === 'object') return Object.values(x).flatMap(textosHoja);
  return [];
}

describe('panel dictionary', () => {
  it('has the same keys, of the same kind, in Spanish and English', () => {
    expect(forma(TEXTOS.en)).toEqual(forma(TEXTOS.es));
  });

  it('has no empty text in either language', () => {
    for (const idioma of ['es', 'en'] as const) {
      for (const t of textosHoja(TEXTOS[idioma])) expect(t.trim(), idioma).not.toBe('');
    }
  });

  it('parameterised texts take the same arguments in both languages', () => {
    const es = TEXTOS.es as Record<string, unknown>;
    const en = TEXTOS.en as Record<string, unknown>;
    for (const k of Object.keys(es)) {
      if (typeof es[k] === 'function') {
        expect((en[k] as (...a: unknown[]) => unknown).length, k).toBe((es[k] as (...a: unknown[]) => unknown).length);
      }
    }
  });

  it('writes figures with a comma in Spanish and a point in English', () => {
    const b = 2.5 * 1024 ** 3;
    expect(TEXTOS.es.tamano(b)).toBe('2,5 GB');
    expect(TEXTOS.en.tamano(b)).toBe('2.5 GB');
    expect(TEXTOS.es.pct(40)).toBe('40 %');
    expect(TEXTOS.en.pct(40)).toBe('40%');
  });

  it('reads a language tag: es… is Spanish, anything else English', () => {
    expect(idiomaDe('es-ES')).toBe('es');
    expect(idiomaDe('es')).toBe('es');
    expect(idiomaDe('ES-mx')).toBe('es');
    expect(idiomaDe('en-US')).toBe('en');
    expect(idiomaDe('fr-FR')).toBe('en');
    expect(idiomaDe('')).toBe('en');
    expect(idiomaDe(undefined)).toBe('en');
  });
});

function enIngles(e: EstadoPanel = estadoFalso()): EstadoPanel {
  e.idioma = 'en';
  return e;
}

async function pintar(e: EstadoPanel) {
  const fuente = fuenteEspia(e);
  const r = render(<App fuente={fuente} />);
  await r.findByRole('contentinfo').catch(() => r.findByRole('heading', { level: 2 }));
  return r;
}

describe('panel in English', () => {
  it('the contract accepts "en" and nothing but "es" or "en"', () => {
    expect(validar(enIngles())).toEqual([]);
    const e = estadoFalso() as unknown as Record<string, unknown>;
    e.idioma = 'fr';
    expect(validar(e)).toHaveLength(1);
  });

  it('writes its own texts in the language Rust sends', async () => {
    const r = await pintar(enIngles());
    expect(r.getAllByRole('tab').map((t) => t.textContent)).toEqual(['Disk', 'Activity', 'Memory', 'CPU', 'Network', 'System']);
    expect(r.getByText('What takes up space')).toBeTruthy();
    expect(r.getAllByText('Purgeable').length).toBeGreaterThan(0);
    expect(r.getByRole('contentinfo').textContent).toContain('Version');
    expect(r.queryByText('Qué ocupa')).toBeNull();
    expect(document.documentElement.lang).toBe('en');
  });

  it('writes figures with a decimal point in English', async () => {
    const e = enIngles();
    e.disco.libre = 2.5 * 1024 ** 3;
    const r = await pintar(e);
    const hero = r.container.querySelector('.hero-cifras') as HTMLElement;
    expect(within(hero).getAllByText('2.5 GB').length).toBeGreaterThan(0);
  });

  it('Rust decides over the browser: a Spanish state on an English Mac is Spanish', async () => {
    ponerIdiomaNavegador('en-US');
    const r = await pintar(estadoFalso());
    expect(r.getByText('Qué ocupa')).toBeTruthy();
  });

  it('before the first state, follows the browser', async () => {
    ponerIdiomaNavegador('en-US');
    const fuente = fuenteEspia(estadoFalso());
    fuente.estado = () => new Promise(() => {});
    const r = render(<App fuente={fuente} />);
    expect(r.getByRole('status').textContent).toBe('Measuring…');
  });

  it('the welcome speaks English too', async () => {
    const r = await pintar(enIngles(escenario('primera-vez')));
    expect(r.getByRole('heading', { level: 2 }).textContent).toBe('Welcome');
    expect(r.getByText('Step 1 of 5')).toBeTruthy();
    expect(r.getByRole('button', { name: 'Next' })).toBeTruthy();
  });
});
