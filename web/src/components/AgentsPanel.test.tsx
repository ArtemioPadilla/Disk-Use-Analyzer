import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/react';
import AgentsPanel from './AgentsPanel';
import { ponerIdiomaNavegador } from '../test-setup';

const agente = {
  id: 'cache_cleaner',
  name: 'Limpiador de cachés',
  description: 'Vacía cachés',
  interval_hours: 168,
  reglas: [{ id: 'caches_de_apps', consecuencia: 'regenera' }, { id: 'npm', consecuencia: 'regenera' }],
  enabled: false,
  last_run: null,
  last_freed: 0,
  total_freed: 0,
  run_count: 0,
};

const soloInforma = { ...agente, id: 'node_scout', name: 'Explorador', reglas: [] };

const simulacion = {
  agent_id: 'cache_cleaner',
  dry_run: true,
  would_run: ['find /x -mindepth 1 -delete'],
  reglas: [{ id: 'caches_de_apps', titulo: 'Cachés de aplicaciones', descripcion: '', consecuencia: 'regenera', space: 1 }],
  ausentes: ['npm'],
  mensaje: 'Sin nada que limpiar ahora, no se ejecutan: npm.',
  freed: 0,
  results: [],
};

function servidor(dry: object) {
  const llamadas: string[] = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    llamadas.push(url);
    if (url === '/api/agents') return { ok: true, status: 200, json: async () => [agente, soloInforma] };
    if (url.endsWith('/run')) return { ok: true, status: 200, json: async () => dry };
    return { ok: true, status: 200, json: async () => ({ dry_run: false, freed: 0, results: [] }) };
  }));
  return llamadas;
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('AgentsPanel', () => {
  it('muestra las reglas del motor y qué cuestan, no comandos', async () => {
    servidor(simulacion);
    render(<AgentsPanel />);
    expect(await screen.findByText(/2 reglas del motor/)).toBeTruthy();
    expect(screen.getByText(/Solo informa/)).toBeTruthy();
  });

  it('la confirmación nombra título y consecuencia de cada regla, y lo que no sale', async () => {
    servidor(simulacion);
    const confirmar = vi.fn(() => false);
    vi.stubGlobal('confirm', confirmar);
    render(<AgentsPanel />);
    fireEvent.click((await screen.findAllByText('Ejecutar ahora'))[0]);
    await waitFor(() => expect(confirmar).toHaveBeenCalledTimes(1));
    const texto = (confirmar.mock.calls[0] as unknown as [string])[0];
    expect(texto).toContain('Cachés de aplicaciones');
    expect(texto).toContain('vuelve sola');
    expect(texto).toContain('npm');
    expect(texto).not.toContain('-delete');
  });

  it('si el motor no ofrece nada, no pide confirmación ni ejecuta', async () => {
    const llamadas = servidor({ ...simulacion, would_run: [], reglas: [], ausentes: ['caches_de_apps', 'npm'],
      mensaje: 'Ninguna de sus reglas tiene ahora nada que limpiar: no se ejecuta nada.' });
    const confirmar = vi.fn(() => true);
    vi.stubGlobal('confirm', confirmar);
    render(<AgentsPanel />);
    fireEvent.click((await screen.findAllByText('Ejecutar ahora'))[0]);
    expect(await screen.findByText(/no se ejecuta nada/)).toBeTruthy();
    expect(confirmar).not.toHaveBeenCalled();
    expect(llamadas.some(u => u.includes('confirm=true'))).toBe(false);
  });

  it('una respuesta sin reglas cancela sin ejecutar (falla cerrado)', async () => {
    const llamadas = servidor({ dry_run: true, would_run: ['algo'] });
    const confirmar = vi.fn(() => true);
    vi.stubGlobal('confirm', confirmar);
    render(<AgentsPanel />);
    fireEvent.click((await screen.findAllByText('Ejecutar ahora'))[0]);
    expect(await screen.findByText(/Respuesta inesperada/)).toBeTruthy();
    expect(confirmar).not.toHaveBeenCalled();
    expect(llamadas.some(u => u.includes('confirm=true'))).toBe(false);
  });
});

describe('AgentsPanel in English', () => {
  it('describes rules, costs and the confirmation in English', async () => {
    ponerIdiomaNavegador('en-US');
    servidor(simulacion);
    const confirmar = vi.fn(() => false);
    vi.stubGlobal('confirm', confirmar);
    render(<AgentsPanel />);
    expect(await screen.findByText(/2 engine rules · comes back by itself/)).toBeTruthy();
    expect(screen.getByText('Only reports: deletes nothing.')).toBeTruthy();
    expect(screen.getByText('Background agents')).toBeTruthy();
    fireEvent.click(screen.getAllByText('Run now')[0]);
    await waitFor(() => expect(confirmar).toHaveBeenCalled());
    const texto = (confirmar.mock.calls[0] as unknown as [string])[0];
    expect(texto).toContain('Engine rules that will run:');
    expect(texto).toContain('comes back by itself');
    expect(texto).not.toContain('vuelve sola');
  });
});
