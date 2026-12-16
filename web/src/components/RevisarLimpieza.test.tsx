import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen, fireEvent, act } from '@testing-library/react';
import RevisarLimpieza from './RevisarLimpieza';
import { emit } from '../lib/events';
import { pedirLimpieza, type Accion } from '../lib/limpieza';
import { ponerIdiomaNavegador } from '../test-setup';

const run = vi.fn();
vi.mock('../hooks/useCleanupRunner', () => ({
  useCleanupRunner: () => ({ run, completed: new Set<string>(), running: new Set<string>(), error: null, reset: vi.fn() }),
}));

const acc = (clave: string, consecuencia: Accion['consecuencia'], estimado = 1e9): Accion => ({
  clave, titulo: clave, detalle: `detalle ${clave}`, consecuencia, estimado, command: `cmd-${clave}`,
});
const ACCIONES = [acc('logs', 'regenera'), acc('docker', 'redescarga'), acc('papelera', 'permanente')];

beforeEach(() => {
  // These cases check the English texts; the Spanish ones are at the end.
  ponerIdiomaNavegador('en-US');
  run.mockClear();
  // Page mode loads the latest analysis on mount; keep that offline.
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 404 }));
});
afterEach(cleanup);

const abrir = (marcadas?: string[]) => act(() => pedirLimpieza({ acciones: ACCIONES, marcadas }));
const casilla = (nombre: string) => screen.getByRole('checkbox', { name: nombre }) as HTMLInputElement;

describe('RevisarLimpieza (hoja)', () => {
  it('abrirla no ejecuta nada, y solo viene marcado lo que vuelve solo', () => {
    render(<RevisarLimpieza />);
    abrir();
    expect(screen.getByRole('dialog')).toBeTruthy();
    expect(casilla('logs').checked).toBe(true);
    expect(casilla('docker').checked).toBe(false);
    expect(casilla('papelera').checked).toBe(false);
    expect(run).not.toHaveBeenCalled();
  });

  it('cancelar no ejecuta nada', () => {
    render(<RevisarLimpieza />);
    abrir();
    fireEvent.click(screen.getByText('Cancel'));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(run).not.toHaveBeenCalled();
  });

  it('solo ejecuta lo marcado, y avisa si algo no se puede deshacer', () => {
    render(<RevisarLimpieza />);
    abrir();
    fireEvent.click(casilla('papelera'));
    expect(screen.getByText('Includes items that cannot be undone.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    expect(run.mock.calls.map(c => c[0].command)).toEqual(['cmd-logs', 'cmd-papelera']);
  });

  it('muestra lo medido de cada elemento, no la estimación, y los fallos', () => {
    render(<RevisarLimpieza />);
    abrir(['logs', 'docker']);
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    act(() => emit('cleanup:completed', { command: 'cmd-logs', space: 300 * 1024 * 1024 }));
    act(() => emit('cleanup:failed', { command: 'cmd-docker', motivo: 'Exited with code 1' }));
    expect(screen.getByText(/^✓ 300\.00 MB freed$/)).toBeTruthy();
    expect(screen.getByText('✗ Exited with code 1')).toBeTruthy();
    expect(screen.getByText(/freed \(measured\)/)).toBeTruthy();
    expect(screen.getByText('Done')).toBeTruthy();
  });

  it('dice la verdad cuando un comando no liberó nada', () => {
    render(<RevisarLimpieza />);
    abrir(['logs']);
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    act(() => emit('cleanup:completed', { command: 'cmd-logs', space: 0 }));
    expect(screen.getByText('✓ Done · nothing measurable freed')).toBeTruthy();
  });

  it('sin medición no muestra cifra: ni la estimación ni cero', () => {
    render(<RevisarLimpieza />);
    abrir(['logs']);
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    act(() => emit('cleanup:completed', { command: 'cmd-logs', space: null }));
    expect(screen.getByText('✓ Done · not measured')).toBeTruthy();
    expect(screen.queryByText(/1\.00 GB freed/)).toBeNull();
    expect(screen.getByText(/1 not measured/)).toBeTruthy();
  });

  it('al runner no le pasa la estimación: no tiene cifra que acreditar', () => {
    render(<RevisarLimpieza />);
    abrir(['logs']);
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    expect(run.mock.calls).toEqual([[{ command: 'cmd-logs', label: 'logs' }]]);
  });

  it('lo que solo lista no se ofrece aunque un botón lo pida', () => {
    // Defensa en profundidad: una pantalla que construyera su propia acción
    // con un comando de solo listar (o sin comando) no llega al runner.
    render(<RevisarLimpieza />);
    const lista = { ...acc('descargas', 'solo_lista' as Accion['consecuencia']), command: 'find ~/Downloads -mtime +30 -ls' };
    const comentario = { ...acc('gigantes', 'regenera'), command: '# Revisa la lista' };
    act(() => pedirLimpieza({ acciones: [acc('logs', 'regenera'), lista, comentario], marcadas: ['logs', 'descargas', 'gigantes'] }));
    expect(screen.queryByRole('checkbox', { name: 'descargas' })).toBeNull();
    expect(screen.queryByRole('checkbox', { name: 'gigantes' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    expect(run.mock.calls.map(c => c[0].command)).toEqual(['cmd-logs']);
  });

  it('sin marcas explícitas tampoco se rompe ni ofrece lo que solo lista', () => {
    render(<RevisarLimpieza />);
    const lista = { ...acc('descargas', 'solo_lista' as Accion['consecuencia']), command: 'find ~/Downloads -ls' };
    act(() => pedirLimpieza({ acciones: [lista, acc('logs', 'regenera')] }));
    expect(screen.queryByRole('checkbox', { name: 'descargas' })).toBeNull();
    expect(casilla('logs').checked).toBe(true);
  });
});

describe('RevisarLimpieza (página)', () => {
  it('sin ningún análisis lo dice y ofrece hacer uno', async () => {
    render(<RevisarLimpieza modo="pagina" />);
    expect(await screen.findByText('No analysis yet')).toBeTruthy();
  });

  it('un informe antiguo no ofrece nada que ejecutar y lo explica', () => {
    render(<RevisarLimpieza modo="pagina" />);
    act(() => emit('analysis:completed', {
      results: [{ report: { recommendations: [
        { tier: 1, priority: '', type: 'Logs', description: '', space: 5, command: "rm -rf '/Users/x/Library/Logs/*'" },
      ] } }],
    }));
    expect(screen.getByText(/older version/)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('lo que solo lista abre el explorador filtrado y nunca llega al runner', () => {
    render(<RevisarLimpieza modo="pagina" />);
    act(() => emit('analysis:completed', {
      results: [{ report: { recommendations: [
        { id: 'logs', tier: 1, priority: '', type: 'Logs', description: '', space: 5, command: 'rm logs', efecto: 'borra', consecuencia: 'regenera' },
        { id: 'descargas_antiguas', tier: 2, priority: '', type: 'Old downloads', description: '', space: 18e9,
          command: 'find ~/Downloads -mtime +30 -size +10M -type f -ls', efecto: 'solo_lista', consecuencia: 'solo_lista' },
      ] } }],
    }));
    expect(screen.queryByRole('checkbox', { name: 'Old downloads' })).toBeNull();
    const enlace = screen.getByRole('link', { name: /See in Files/ }) as HTMLAnchorElement;
    const url = new URL(enlace.href);
    expect(url.pathname).toBe('/files');
    expect(url.searchParams.get('path')).toBe('/Downloads/');
    expect(url.searchParams.get('orden')).toBe('antiguedad');
    // The estimate of what only lists is not part of what the button frees.
    expect(screen.getByRole('button', { name: /^Free ~5 B$/ })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Free ~/ }));
    expect(run.mock.calls.map(c => c[0].command)).toEqual(['rm logs']);
  });
});

describe('invariante', () => {
  it('ningún componente decide por el `tier` en crudo: se agrupa por consecuencia', () => {
    // E3.2: los botones por lotes que leían `tier` (WhatIfSandbox,
    // GuidedDeclutter, CleanupWizard) se quitaron; que no vuelva ninguno.
    const fuentes = import.meta.glob(['./*.tsx', './*.ts', '../lib/*.ts', '../hooks/*.ts', '!./*.test.*', '!../lib/*.test.*', '!../hooks/*.test.*'],
      { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
    const culpables = Object.entries(fuentes).filter(([, codigo]) => /\.tier\b/.test(codigo)).map(([f]) => f);
    expect(culpables).toEqual([]);
  });

  it('ningún componente salvo la hoja de revisión puede ejecutar limpiezas', () => {
    const fuentes = import.meta.glob(['./*.tsx', './*.ts', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
    expect(Object.keys(fuentes).length).toBeGreaterThan(10);
    const culpables = Object.entries(fuentes)
      .filter(([f]) => f !== './RevisarLimpieza.tsx')
      .filter(([, codigo]) => /\brun\b[^}]*\}\s*=\s*useCleanupRunner\(|useCleanupRunner\(\)\s*\.\s*run\b/.test(codigo))
      .map(([f]) => f);
    expect(culpables).toEqual([]);
  });
});

describe('RevisarLimpieza en español', () => {
  beforeEach(() => ponerIdiomaNavegador('es-ES'));

  it('habla español con el navegador en español', () => {
    render(<RevisarLimpieza />);
    abrir();
    expect(screen.getByText('Revisa antes de liberar espacio')).toBeTruthy();
    expect(screen.getByText('Vuelve solo')).toBeTruthy();
    expect(screen.getByText('Se pierde para siempre')).toBeTruthy();
    expect(screen.getByRole('button', { name: /^Liberar ~/ })).toBeTruthy();
    expect(screen.getByText('Cancelar')).toBeTruthy();
  });
});
