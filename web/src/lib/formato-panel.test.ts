import { describe, it, expect } from 'vitest';
import { formatoEntero, formatoNumero, formatoTamano, formatoTasa, formatoTotal } from './format';
import casosTasa from './fixtures/formato-tasa.json';
import casosTamano from './fixtures/formato-tamano.json';

// The same fixtures are read by the Rust twins, so the menu and the panel
// cannot write the same figure two different ways.
describe('formatoTasa', () => {
  it.each(casosTasa)('$bytes_por_segundo B/s → $texto', ({ bytes_por_segundo, texto }) => {
    expect(formatoTasa(bytes_por_segundo)).toBe(texto);
  });

  it('never prints a negative or broken rate', () => {
    expect(formatoTasa(-5)).toBe('0 KB/s');
    expect(formatoTasa(Number.NaN)).toBe('0 KB/s');
  });
});

describe('formatoTamano', () => {
  it.each(casosTamano)('$bytes B → $texto', ({ bytes, texto }) => {
    expect(formatoTamano(bytes)).toBe(texto);
  });
});

describe('formatoNumero', () => {
  it('uses a decimal comma', () => {
    expect(formatoNumero(2.45, 2)).toBe('2,45');
    expect(formatoNumero(3)).toBe('3');
  });
});

describe('formatoTotal', () => {
  it('switches to terabytes from 1 TB', () => {
    expect(formatoTotal(20 * 1024 ** 4)).toBe('20,0 TB');
    expect(formatoTotal(512 * 1024 ** 3)).toBe('512 GB');
  });
});

describe('formatoEntero', () => {
  it('groups from five digits only', () => {
    expect(formatoEntero(2000)).toBe('2000');
    expect(formatoEntero(120000)).toBe('120 000');
  });
});
