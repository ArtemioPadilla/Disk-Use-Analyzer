// E3.3: the "recoverable" figure every screen shows is what the review sheet
// would offer — never the engine's `summary.recoverable_space`, which also
// counts what only lists (old downloads, huge files, VMs…) and so promises
// space no button can free.
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen, act, waitFor, fireEvent } from '@testing-library/react';
import StatsCards from './StatsCards';
import NarrativeSummary from './NarrativeSummary';
import ToastNotification from './ToastNotification';
import NotificationManager from './NotificationManager';
import SessionList from './SessionList';
import { emit } from '../lib/events';
import { api } from '../lib/api';

vi.mock('../lib/api', () => ({
  api: { getSystemInfo: vi.fn(), getSessions: vi.fn(), getResults: vi.fn() },
}));

const GB = 1024 ** 3;

// 2 GB of logs that the sheet offers, 18 GB of old downloads that it only
// lists; the engine's summary adds them up to 20 GB.
const resultados = (logs = 2 * GB) => ({
  session_id: 's',
  results: [{
    path: '/Users/x',
    summary: {},
    report: {
      summary: {
        total_size: 100 * GB, files_scanned: 1000, large_files_count: 3, cache_size: logs,
        old_files_size: 18 * GB, recoverable_space: logs + 18 * GB,
        disk_usage: { total: 500 * GB, used: 400 * GB, free: 100 * GB },
        docker_space: 0, docker_reclaimable: 0,
      },
      large_files: [], cache_locations: [], top_directories: [], file_types: [], docker: {}, errors: [],
      recommendations: [
        { id: 'logs', tier: 1, priority: '', type: 'Logs', description: '', space: logs, command: 'rm logs', efecto: 'borra', consecuencia: 'regenera' },
        { id: 'descargas_antiguas', tier: 2, priority: '', type: 'Descargas', description: '', space: 18 * GB,
          command: 'find ~/Downloads -mtime +30 -ls', efecto: 'solo_lista', consecuencia: 'solo_lista' },
      ],
    },
  }],
});

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(api.getSystemInfo).mockResolvedValue({ disk_usage: { total: 500 * GB, used: 400 * GB, free: 100 * GB } } as any);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('el total recuperable', () => {
  it('la tarjeta del panel no suma lo que solo lista', async () => {
    render(<StatsCards />);
    act(() => emit('analysis:completed', resultados()));
    expect(screen.getByText('2.00 GB')).toBeTruthy();
    expect(screen.queryByText('20.00 GB')).toBeNull();
  });

  it('el resumen narrativo tampoco', () => {
    render(<NarrativeSummary />);
    act(() => emit('analysis:completed', resultados()));
    expect(screen.getByText(/Se pueden recuperar 2\.00 GB/)).toBeTruthy();
  });

  it('ni el aviso de análisis terminado', () => {
    render(<ToastNotification />);
    act(() => emit('analysis:completed', resultados()));
    expect(screen.getByText(/Se pueden recuperar 2\.00 GB/)).toBeTruthy();
  });

  it('ni la notificación del sistema', () => {
    const creadas: { titulo: string; body?: string }[] = [];
    class FalsaNotificacion {
      static permission = 'granted';
      static requestPermission = vi.fn();
      constructor(titulo: string, opciones?: { body?: string }) { creadas.push({ titulo, body: opciones?.body }); }
    }
    vi.stubGlobal('Notification', FalsaNotificacion);
    render(<NotificationManager />);
    act(() => emit('analysis:completed', resultados()));
    expect(creadas[0].body).toMatch(/2\.00 GB/);
    expect(creadas[0].body).not.toMatch(/20\.00 GB/);
  });

  it('ni la comparación de dos sesiones', async () => {
    vi.mocked(api.getSessions).mockResolvedValue({ sessions: [
      { id: 'a', status: 'completed', started_at: '2026-01-02T00:00:00Z', paths: ['/'] },
      { id: 'b', status: 'completed', started_at: '2026-01-01T00:00:00Z', paths: ['/'] },
    ] } as any);
    vi.mocked(api.getResults).mockImplementation(async (id: string) => (id === 'a' ? resultados(1 * GB) : resultados(3 * GB)) as any);
    render(<SessionList />);
    const casillas = await screen.findAllByRole('checkbox');
    fireEvent.click(casillas[0]);
    fireEvent.click(casillas[1]);
    fireEvent.click(screen.getByRole('button', { name: /Comparar/ }));
    await waitFor(() => expect(screen.getByText('Recuperable')).toBeTruthy());
    const fila = screen.getByText('Recuperable').parentElement!;
    expect(fila.textContent).toContain('1.00 GB');
    expect(fila.textContent).toContain('3.00 GB');
    expect(fila.textContent).not.toContain('19.00 GB');
  });
});
