import { describe, it, expect } from 'vitest';
import { LIMITE, revisar } from './presupuesto-panel.mjs';

const js = (gzip, texto = 'x') => ({ nombre: 'a.js', gzip, texto });

describe('presupuesto del panel', () => {
  it('passes a build within budget', () => {
    expect(revisar([js(40 * 1024), js(20 * 1024)]).problemas).toEqual([]);
  });

  it('fails one byte over 150 KB gzipped', () => {
    expect(revisar([js(LIMITE)]).problemas).toEqual([]);
    const { problemas } = revisar([js(LIMITE - 10), js(11)]);
    expect(problemas).toHaveLength(1);
    expect(problemas[0]).toMatch(/límite es 150 KB/);
  });

  it('fails when Plotly is bundled', () => {
    expect(revisar([js(10, 'var Plotly = {}')]).problemas).toEqual(['a.js incluye Plotly']);
  });

  it('fails an empty build', () => {
    expect(revisar([]).problemas).toEqual(['no hay ningún .js: ¿falló el build?']);
  });
});
