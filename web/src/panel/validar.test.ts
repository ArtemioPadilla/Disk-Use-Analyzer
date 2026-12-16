import { describe, it, expect } from 'vitest';
import { esEstadoPanel, validar } from './validar';
import estado from './fixtures/estado.json';
import primeraVez from './fixtures/estado-primera-vez.json';

const copia = (): Record<string, any> => structuredClone(estado) as Record<string, any>;

describe('validar', () => {
  it('accepts both fixtures', () => {
    expect(validar(estado)).toEqual([]);
    expect(validar(primeraVez)).toEqual([]);
    expect(esEstadoPanel(estado)).toBe(true);
  });

  it('the main fixture fills every section, so Rust can compare every shape', () => {
    for (const clave of ['volumenes', 'actividad', 'salud', 'historial', 'memoria', 'cpu', 'red', 'liberar_seguro']) {
      expect(estado[clave as keyof typeof estado], clave).not.toBeNull();
    }
    expect(estado.primera_vez).toBeNull();
    expect(primeraVez.primera_vez).not.toBeNull();
    // Each kind of row appears at least once.
    const tipos = new Set(estado.grupos.flatMap((g) => g.filas.map((f) => f.tipo)));
    expect([...tipos].sort()).toEqual(['accion', 'separador', 'texto']);
  });

  it('rejects what is not an object', () => {
    expect(validar(null)).toEqual(['(raíz): se esperaba un objeto']);
    expect(esEstadoPanel('hola')).toBe(false);
  });

  it('reports a missing key with its path', () => {
    const e = copia();
    delete e.disco.purgable;
    expect(validar(e)).toEqual(['disco.purgable: falta']);
  });

  it('reports a renamed key inside a list', () => {
    const e = copia();
    e.disco.categorias[1].tamano = e.disco.categorias[1].bytes;
    delete e.disco.categorias[1].bytes;
    expect(validar(e)).toEqual(['disco.categorias[1].bytes: falta']);
  });

  it('reports a zero sent as a string and a broken enum', () => {
    const e = copia();
    e.disco.libre = '0';
    e.disco.estado = 'bien';
    expect(validar(e)).toEqual([
      'disco.libre: se esperaba un número',
      'disco.estado: valor fuera de lista ("bien")',
    ]);
  });

  it('checks each kind of row by its tag', () => {
    const e = copia();
    e.grupos[0].filas[0] = { tipo: 'accion', accion: { id: 'x' } };
    e.grupos[0].filas[1] = { tipo: 'boton' };
    const p = validar(e);
    expect(p).toContain('grupos[0].filas[0].accion.titulo: falta');
    expect(p).toContain('grupos[0].filas[1].tipo: valor fuera de lista ("boton")');
  });

  it('rejects a path or a command anywhere in the text', () => {
    const e = copia();
    e.desglose.push('Caché\t/Library/Caches');
    e.grupos[0].filas[0].accion.id = 'rm -rf algo';
    const p = validar(e);
    expect(p).toContain('desglose[4]: parece una ruta o un comando («/»)');
    expect(p).toContain('grupos[0].filas[0].accion.id: parece una ruta o un comando («rm »)');
  });

  it('checks the load-average triple', () => {
    const e = copia();
    e.cpu.carga = [1, 2];
    expect(validar(e)).toEqual(['cpu.carga: se esperaba una lista de 3']);
  });

  it('allows null for gaps and unmeasured figures, and extra keys', () => {
    const e = copia();
    e.disco.categorias[0].bytes = null;
    e.actividad.serie[0] = null;
    e.campo_nuevo = 1;
    expect(validar(e)).toEqual([]);
  });

  it('rejects null where the contract has none', () => {
    const e = copia();
    e.disco = null;
    expect(validar(e)).toEqual(['disco: se esperaba un objeto']);
  });
});
