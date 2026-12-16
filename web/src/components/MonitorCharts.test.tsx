import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor } from '@testing-library/react';
import MonitorCharts, { mensajeSinHistorial, trazasEspacio } from './MonitorCharts';
import { api, ApiError, type PuntoMonitor, type SerieMonitor } from '../lib/api';
import { ponerIdiomaNavegador } from '../test-setup';

const plotly = vi.hoisted(() => ({ react: vi.fn(), newPlot: vi.fn(), purge: vi.fn() }));
vi.mock('plotly.js-dist-min', () => ({ ...plotly, default: plotly }));

vi.mock('../lib/api', async (original) => {
  const real = await original<typeof import('../lib/api')>();
  return { ...real, api: { getMonitorSerie: vi.fn() } };
});

const getMonitorSerie = vi.mocked(api.getMonitorSerie);

// Synthetic: two runs of buckets with a sleep in between, sent as the server
// sends it, with an explicit `v: null` gap marker.
const T = 1_800_000_000;
const puntos = (v: number): PuntoMonitor[] => [
  { t: T, v, min: v, max: v },
  { t: T + 60, v, min: v, max: v },
  { t: T + 120, v: null, min: null, max: null },
  { t: T + 3600, v, min: v, max: v },
];

const serie = (metrica: SerieMonitor['metrica'], v: number): SerieMonitor => ({
  metrica, rango: '24h', ancho: 60, puntos: puntos(v), limpiezas: [{ t: T + 30, bytes: 1024 }],
});

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  cleanup();
});

describe('MonitorCharts', () => {
  it('los null llegan a Plotly como null, no como 0, y sin unir los huecos', async () => {
    getMonitorSerie.mockImplementation(async (m) => serie(m, m === 'purgable' ? 10 : 100));
    render(<MonitorCharts />);

    await waitFor(() => expect(plotly.react).toHaveBeenCalledTimes(6));
    for (const [, trazas] of plotly.react.mock.calls) {
      const lineas = trazas.filter((t: any) => t.mode === 'lines');
      expect(lineas.length).toBeGreaterThan(0);
      for (const traza of lineas) {
        expect(traza.y[2]).toBeNull();
        expect(traza.y).not.toContain(0);
        expect(traza.connectgaps).toBe(false);
      }
      // Fills ignore connectgaps, so none may span the gap: each shaded run
      // stays on one side of it.
      const corte = new Date((T + 120) * 1000).getTime();
      for (const relleno of trazas.filter((t: any) => t.fill && t.fill !== 'none')) {
        const xs = relleno.x.map((d: Date) => d.getTime());
        expect(xs.every((x: number) => x < corte) || xs.every((x: number) => x > corte)).toBe(true);
        expect(relleno.y).not.toContain(null);
      }
    }
    // The stacked top line is libre + purgable where both exist, null in the gap.
    const espacio = plotly.react.mock.calls.find(([, t]) => t.some((x: any) => x.name === 'Libre'))![1];
    expect(espacio.find((x: any) => x.name === 'Purgable').y).toEqual([110, 110, null, 110]);
    // Every disk chart marks the cleanup; battery, temperature and network do not.
    for (const [, trazas, layout] of plotly.react.mock.calls) {
      const nombres = trazas.map((x: any) => x.name);
      const deDisco = ['Libre', 'Swap', 'Lectura'].some((n) => nombres.includes(n));
      expect(layout.shapes).toHaveLength(deDisco ? 1 : 0);
    }
    expect(getMonitorSerie).toHaveBeenCalledWith('libre', '24h');
  });

  it('sin historial (404) explica de dónde sale', async () => {
    getMonitorSerie.mockRejectedValue(
      new ApiError(404, JSON.stringify({ detail: 'El historial lo graba la app de la barra' })),
    );
    render(<MonitorCharts />);
    expect(await screen.findByText(mensajeSinHistorial())).toBeTruthy();
    expect(plotly.react).not.toHaveBeenCalled();
  });

  it('otro error no se disfraza de «sin historial»', async () => {
    getMonitorSerie.mockRejectedValue(new ApiError(503, '{"detail":"No se pudo leer el historial"}'));
    render(<MonitorCharts />);
    expect(await screen.findByText(/No se pudo cargar el historial/)).toBeTruthy();
    expect(screen.queryByText(mensajeSinHistorial())).toBeNull();
  });
});

describe('MonitorCharts: batería, temperatura y red', () => {
  it('pide las series nuevas y las dibuja con sus huecos y sus unidades', async () => {
    getMonitorSerie.mockImplementation(async (m) => serie(m, ({ bateria: 64, temperatura: 48 } as any)[m] ?? 100));
    render(<MonitorCharts />);
    await waitFor(() => expect(plotly.react).toHaveBeenCalledTimes(6));
    for (const m of ['bateria', 'temperatura', 'bajada', 'subida']) {
      expect(getMonitorSerie).toHaveBeenCalledWith(m, '24h');
    }
    const traza = (nombre: string) =>
      plotly.react.mock.calls.flatMap(([, t]) => t).find((x: any) => x.name === nombre);
    expect(traza('Batería').y).toEqual([64, 64, null, 64]);
    expect(traza('Batería').text[0]).toBe('64 %');
    expect(traza('Temperatura de la CPU').text[0]).toBe('48 °C');
    expect(traza('Bajada').y).toEqual([100, 100, null, 100]);
    expect(traza('Subida').connectgaps).toBe(false);
    expect(screen.getByRole('region', { name: 'Red' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Temperatura de la CPU' }).textContent).toMatch(/cada minuto/);
  });

  it('un Mac sin batería no enseña la gráfica de batería, ni con ceros ni vacía', async () => {
    getMonitorSerie.mockImplementation(async (m) =>
      m === 'bateria' ? { metrica: m, rango: '24h', ancho: 60, puntos: [], limpiezas: [] } : serie(m, 100));
    render(<MonitorCharts />);
    await waitFor(() => expect(plotly.react).toHaveBeenCalledTimes(5));
    expect(screen.queryByRole('region', { name: 'Batería' })).toBeNull();
    const nombres = plotly.react.mock.calls.flatMap(([, t]) => t.map((x: any) => x.name));
    expect(nombres).not.toContain('Batería');
  });

  it('sin sensores ni red grabada, esas gráficas dicen que no hay datos', async () => {
    const vacia = (m: SerieMonitor['metrica']): SerieMonitor => ({ metrica: m, rango: '24h', ancho: 60, puntos: [], limpiezas: [] });
    getMonitorSerie.mockImplementation(async (m) =>
      ['temperatura', 'bajada', 'subida'].includes(m) ? vacia(m) : serie(m, 100));
    render(<MonitorCharts />);
    await waitFor(() => expect(plotly.react).toHaveBeenCalledTimes(4));
    const red = screen.getByRole('region', { name: 'Red' });
    expect(red.textContent).toContain('Sin datos en este rango.');
  });
});

describe('trazasEspacio', () => {
  it('si falta el purgable en un cubo, la banda se corta ahí en vez de inventar', () => {
    const libre = puntos(100);
    const purgable = [{ t: T, v: 5, min: 5, max: 5 }];
    const trazas = trazasEspacio(libre, purgable);
    expect(trazas.find((t: any) => t.name === 'Libre')!.y).toEqual([100, 100, null, 100]);
    expect(trazas.find((t: any) => t.name === 'Purgable')!.y).toEqual([105, null, null, null]);
    // Two shaded runs of free space, and a purgeable band only where it exists.
    const areas = trazas.filter((t: any) => t.fill === 'tozeroy' && t.fillcolor !== 'rgba(0,0,0,0)');
    expect(areas).toHaveLength(2);
    const bandas = trazas.filter((t: any) => t.fill === 'tonexty');
    expect(bandas).toHaveLength(1);
    expect(bandas[0].y).toEqual([105]);
  });
});

describe('MonitorCharts in English', () => {
  it('names charts, traces and ranges in English', async () => {
    ponerIdiomaNavegador('en-US');
    getMonitorSerie.mockImplementation(async (m) => serie(m, m === 'purgable' ? 10 : 100));
    render(<MonitorCharts />);
    await waitFor(() => expect(plotly.react).toHaveBeenCalledTimes(6));
    expect(screen.getByRole('region', { name: 'Free space' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Network' })).toBeTruthy();
    expect(screen.getByText('7 days')).toBeTruthy();
    const nombres = plotly.react.mock.calls.flatMap(([, t]) => t.map((x: any) => x.name)).filter(Boolean);
    expect(nombres).toEqual(expect.arrayContaining([
      'Free', 'Purgeable', 'Swap', 'Read', 'Write', 'Battery', 'CPU temperature', 'Download', 'Upload',
    ]));
  });

  it('explains the missing history in English', async () => {
    ponerIdiomaNavegador('en-US');
    getMonitorSerie.mockRejectedValue(new ApiError(404, JSON.stringify({ detail: 'x' })));
    render(<MonitorCharts />);
    expect(await screen.findByText(/recorded by the menu-bar app/)).toBeTruthy();
  });
});
