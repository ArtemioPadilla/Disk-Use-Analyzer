import { describe, it, expect } from 'vitest';
import { enlaceRevision, ofrecible, planDe, preseleccion, recuperable, totalEstimado } from './limpieza';
import type { Recommendation } from './api';

const rec = (over: Partial<Recommendation>): Recommendation => ({
  tier: 1, priority: '', type: 'Tipo', description: 'desc', space: 1000, command: 'cmd', efecto: 'borra', ...over,
});

describe('planDe', () => {
  it('agrupa por consecuencia y solo preselecciona lo que vuelve solo', () => {
    const plan = planDe([
      rec({ id: 'logs', command: 'rm logs', consecuencia: 'regenera' }),
      rec({ id: 'docker', command: 'docker system prune -a -f', consecuencia: 'redescarga', efecto: 'irreversible' }),
      rec({ id: 'papelera', command: 'rm trash', consecuencia: 'permanente' }),
    ]);
    expect(plan.acciones.map(a => a.consecuencia)).toEqual(['regenera', 'redescarga', 'permanente']);
    expect([...preseleccion(plan.acciones)]).toEqual(['logs']);
  });

  it('lo que solo lista va aparte y no suma como liberable', () => {
    const plan = planDe([
      rec({ id: 'logs', space: 10, consecuencia: 'regenera' }),
      rec({ id: 'descargas', command: 'find ~/Downloads -ls', space: 5000, efecto: 'solo_lista', consecuencia: 'solo_lista' }),
      rec({ id: 'gigantes', command: '# Revisa la lista', space: 9000, efecto: 'solo_lista' }),
    ]);
    expect(plan.acciones.map(a => a.clave)).toEqual(['logs']);
    expect(totalEstimado(plan.acciones)).toBe(10);
    expect(plan.paraRevisar.map(r => r.id)).toEqual(['descargas', 'gigantes']);
  });

  it('un informe sin marcas de seguridad no ofrece nada que ejecutar', () => {
    // Tal cual venía en un informe de abril: el glob entre comillas no borraba nada.
    const plan = planDe([rec({ efecto: undefined, command: "rm -rf '/Users/x/Library/Logs/*'" })]);
    expect(plan.acciones).toEqual([]);
    expect(plan.informeAntiguo).toBe(true);
  });

  it('sin consecuencia declarada se trata como irreversible y no se preselecciona', () => {
    const plan = planDe([rec({ id: 'rara', consecuencia: undefined })]);
    expect(plan.acciones[0].consecuencia).toBe('permanente');
    expect(preseleccion(plan.acciones).size).toBe(0);
  });

  it('una consecuencia que la web no conoce se trata como irreversible', () => {
    const plan = planDe([rec({ id: 'futura', consecuencia: 'otra' as any })]);
    expect(plan.acciones[0].consecuencia).toBe('permanente');
    expect(preseleccion(plan.acciones).size).toBe(0);
  });

  it('no repite un mismo comando', () => {
    const plan = planDe([rec({ id: 'a', consecuencia: 'regenera' }), rec({ id: 'b', consecuencia: 'regenera' })]);
    expect(plan.acciones).toHaveLength(1);
  });
});

describe('ofrecible', () => {
  const accion = { clave: 'x', titulo: 'x', detalle: '', estimado: 1, command: 'rm x', consecuencia: 'regenera' as const };

  it('solo deja pasar las tres consecuencias que borran y un comando de verdad', () => {
    expect(ofrecible(accion)).toBe(true);
    expect(ofrecible({ ...accion, consecuencia: 'solo_lista' as any })).toBe(false);
    expect(ofrecible({ ...accion, consecuencia: undefined as any })).toBe(false);
    expect(ofrecible({ ...accion, command: '' })).toBe(false);
    expect(ofrecible({ ...accion, command: '  # Revisa la lista' })).toBe(false);
  });
});

describe('enlaceRevision', () => {
  const url = (id: string) => new URL(enlaceRevision(rec({ id, efecto: 'solo_lista', consecuencia: 'solo_lista' })), 'http://x');

  it('las descargas antiguas abren el explorador en Descargas, por antigüedad', () => {
    const u = url('descargas_antiguas');
    expect(u.pathname).toBe('/files');
    expect(u.searchParams.get('path')).toBe('/Downloads/');
    expect(u.searchParams.get('orden')).toBe('antiguedad');
  });

  it('las máquinas virtuales filtran por extensión', () => {
    expect(url('maquinas_virtuales').searchParams.get('exts')).toBe('.vmdk,.vdi,.qcow2');
  });

  it('una regla sin filtro propio abre el explorador entero', () => {
    expect(enlaceRevision(rec({ id: 'archivos_gigantes' }))).toBe('/files');
    expect(enlaceRevision(rec({ id: undefined }))).toBe('/files');
  });
});

describe('recuperable', () => {
  it('suma solo lo que se puede ejecutar, no lo que solo lista', () => {
    const results = [{ report: { recommendations: [
      rec({ id: 'logs', command: 'rm logs', space: 10, consecuencia: 'regenera' }),
      rec({ id: 'docker', command: 'docker system prune -a -f', space: 20, consecuencia: 'redescarga' }),
      rec({ id: 'descargas_antiguas', command: 'find ~/Downloads -ls', space: 18e9, efecto: 'solo_lista', consecuencia: 'solo_lista' }),
    ] } }];
    expect(recuperable({ results } as any)).toBe(30);
  });

  it('sin análisis es null; un informe antiguo, que no ejecuta nada, suma cero', () => {
    expect(recuperable(null)).toBeNull();
    expect(recuperable({ results: [{ report: { recommendations: [rec({ efecto: undefined })] } }] } as any)).toBe(0);
  });
});
