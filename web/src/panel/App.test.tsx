import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import hojaDeEstilo from './panel.css?raw';
import { App, pestanasVisibles } from './App';
import { escenario, estadoFalso } from './fuenteFalsa';
import { fuenteEspia } from './probar';
import type { EstadoPanel } from './tipos';

afterEach(cleanup);

async function pintar(e: EstadoPanel = estadoFalso()) {
  const fuente = fuenteEspia(e);
  const r = render(<App fuente={fuente} />);
  await r.findByRole('contentinfo').catch(() => r.findByRole('heading', { level: 2 }));
  // The state arrives outside act(), so React runs passive effects in a later
  // task than the commit findBy* sees: wait for the one that tells Rust which
  // tab is visible (none while the welcome is up).
  if (!e.primera_vez) await waitFor(() => expect(fuente.pestana).toHaveBeenCalled());
  return { ...r, fuente };
}

const enfocables = (raiz: HTMLElement) =>
  [...raiz.querySelectorAll<HTMLElement>('button, a[href], input, [tabindex]')].filter(
    (el) => !(el as HTMLButtonElement).disabled && el.tabIndex >= 0,
  );

describe('App: tabs', () => {
  it('shows the tabs from the data, Disco first, and tells Rust which is visible', async () => {
    const r = await pintar();
    const tabs = r.getAllByRole('tab');
    expect(tabs.map((t) => t.textContent)).toEqual(['Disco', 'Actividad', 'Memoria', 'CPU', 'Red', 'Sistema']);
    expect(tabs[0].getAttribute('aria-selected')).toBe('true');
    expect(r.fuente.pestana).toHaveBeenLastCalledWith('disco');
    fireEvent.click(tabs[2]);
    expect(r.getByRole('tabpanel', { name: 'Memoria' })).toBeTruthy();
    expect(r.fuente.pestana).toHaveBeenLastCalledWith('memoria');
  });

  it('keeps Disco first and drops unknown or repeated tabs', () => {
    const e = estadoFalso();
    e.pestanas = ['cpu', 'disco', 'cpu', 'otra' as never];
    expect(pestanasVisibles(e)).toEqual(['disco', 'cpu']);
  });

  it('switches tabs with ⌘1–⌘6 and with the arrows', async () => {
    const r = await pintar();
    fireEvent.keyDown(window, { key: '3', metaKey: true });
    expect(r.getByRole('tab', { name: 'Memoria' }).getAttribute('aria-selected')).toBe('true');
    fireEvent.keyDown(window, { key: '4', metaKey: true });
    expect(r.fuente.pestana).toHaveBeenLastCalledWith('cpu');
    fireEvent.keyDown(window, { key: '5', metaKey: true });
    expect(r.fuente.pestana).toHaveBeenLastCalledWith('red');
    fireEvent.keyDown(window, { key: '6', metaKey: true });
    expect(r.fuente.pestana).toHaveBeenLastCalledWith('sistema');
    // Without ⌘ a digit does nothing.
    fireEvent.keyDown(window, { key: '1' });
    expect(r.getByRole('tab', { name: 'Sistema' }).getAttribute('aria-selected')).toBe('true');
    fireEvent.keyDown(r.getByRole('tab', { name: 'Sistema' }), { key: 'ArrowRight' });
    expect(r.getByRole('tab', { name: 'Disco' }).getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement).toBe(r.getByRole('tab', { name: 'Disco' }));
  });

  it('ignores ⌘ shortcuts past the tabs it has', async () => {
    const e = estadoFalso();
    e.pestanas = ['disco', 'memoria'];
    const r = await pintar(e);
    fireEvent.keyDown(window, { key: '4', metaKey: true });
    expect(r.getByRole('tab', { name: 'Disco' }).getAttribute('aria-selected')).toBe('true');
  });

  it('hides the tab bar when there is only Disco', async () => {
    const e = estadoFalso();
    e.pestanas = ['disco'];
    const r = await pintar(e);
    expect(r.queryByRole('tablist')).toBeNull();
  });
});

describe('App: keyboard and screen readers', () => {
  it('Esc closes the panel', async () => {
    const r = await pintar();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(r.fuente.cerrar).toHaveBeenCalledTimes(1);
  });

  it('focus follows the visual order: tabs, content, footer', async () => {
    const r = await pintar();
    const orden = enfocables(r.container).map((el) => el.getAttribute('aria-label') ?? el.textContent?.trim());
    expect(orden.slice(0, 5)).toEqual(['Disco', 'Actividad', 'Memoria', 'CPU', 'Red']);
    expect(orden.slice(-4)).toEqual(['Instalar la versión 0.2.0', 'Abrir analizador completo', 'Avisos…', 'Más opciones']);
    const i = (t: string) => orden.findIndex((x) => x?.startsWith(t));
    // Sections, top to bottom.
    expect(i('Ver historial')).toBeLessThan(i('Docker'));
    expect(i('Docker')).toBeLessThan(i('Liberar lo seguro'));
    expect(i('Liberar lo seguro')).toBeLessThan(i('Proyectos'));
    expect(i('Proyectos')).toBeLessThan(i('Cancelar'));
    expect(i('Cancelar')).toBeLessThan(i('Abrir en Finder'));
    // Nothing jumps the queue.
    expect(r.container.querySelectorAll('[tabindex]:not([tabindex="0"]):not([tabindex="-1"])')).toHaveLength(0);
  });

  it('the stylesheet never reorders things visually', () => {
    const css = hojaDeEstilo;
    expect(css).not.toMatch(/(^|[\s;{])order\s*:/);
    expect(css).not.toMatch(/-reverse/);
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)/);
    expect(css).toMatch(/@media \(prefers-contrast: more\)/);
  });

  it('every chart on every tab is an image with a summary', async () => {
    const r = await pintar();
    let graficas = 0;
    for (const tab of ['Disco', 'Actividad', 'Memoria', 'CPU', 'Red']) {
      fireEvent.click(r.getByRole('tab', { name: tab }));
      const svgs = r.container.querySelectorAll('svg:not([aria-hidden="true"])');
      expect(svgs.length, tab).toBeGreaterThan(0);
      for (const svg of svgs) {
        expect(svg.getAttribute('role'), tab).toBe('img');
        expect(svg.getAttribute('aria-label')?.length, tab).toBeGreaterThan(10);
      }
      for (const barra of r.container.querySelectorAll('.barra-apilada')) {
        expect(barra.getAttribute('aria-label')).toBeTruthy();
      }
      graficas += svgs.length;
    }
    expect(graficas).toBeGreaterThan(8);
  });

  it('the ring has a hidden list with every category and its size', async () => {
    const r = await pintar();
    const lista = r.container.querySelector('.anillo ul.solo-lector') as HTMLElement;
    expect([...lista.querySelectorAll('li')].map((li) => li.textContent)).toEqual([
      'Docker: 40 GB',
      'Cachés: 25 GB',
      'Tus archivos: 180 GB',
      'Sistema y otros: 135 GB',
      'Libre: 120 GB',
    ]);
  });
});

describe('App: data and window', () => {
  it('asks Rust for a window as tall as the content', async () => {
    const r = await pintar();
    expect(r.fuente.pedirAlto).toHaveBeenCalled();
    expect(typeof vi.mocked(r.fuente.pedirAlto).mock.calls[0][0]).toBe('number');
  });

  it('follows the state Rust pushes', async () => {
    const r = await pintar();
    const e = estadoFalso();
    e.disco.estado = 'critico';
    act(() => r.fuente.emitir(e));
    expect(r.getByText('Casi lleno')).toBeTruthy();
  });

  it('keeps the last good state when Rust sends one that breaks the contract', async () => {
    const aviso = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const r = await pintar();
    act(() => r.fuente.emitir({ version: 1 } as never));
    expect(r.getByText('Bien')).toBeTruthy();
    expect(aviso).toHaveBeenCalled();
    aviso.mockRestore();
  });

  it('says so when the first state is unreadable', async () => {
    const aviso = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const fuente = fuenteEspia({ version: 2 } as never);
    const r = render(<App fuente={fuente} />);
    expect((await r.findByRole('alert')).textContent).toMatch(/no entiende/);
    aviso.mockRestore();
  });

  it('shows the welcome instead of the tabs the first time', async () => {
    const r = await pintar(escenario('primera-vez'));
    expect(r.queryByRole('tablist')).toBeNull();
    expect(r.getByText('Paso 1 de 5')).toBeTruthy();
    expect(r.fuente.pestana).not.toHaveBeenCalled();
  });

  it('shows the pause', async () => {
    const e = estadoFalso();
    e.pausado = true;
    const r = await pintar(e);
    expect(r.getByText('En pausa')).toBeTruthy();
  });
});

describe('App: footer', () => {
  it('sends the footer ids from the data', async () => {
    const r = await pintar();
    fireEvent.click(r.getByRole('button', { name: 'Abrir analizador completo' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('abrir_analizador');
    fireEvent.click(r.getByRole('button', { name: 'Avisos…' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('ir:avisos');
    fireEvent.click(r.getByRole('button', { name: 'Instalar la versión 0.2.0' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('actualizar');
    expect(r.getByText('Versión 0.1.0')).toBeTruthy();
  });

  it('"⋯" opens the native menu, and gives way to a hint when it cannot', async () => {
    const r = await pintar();
    fireEvent.click(r.getByRole('button', { name: 'Más opciones' }));
    expect(r.fuente.abrirMenu).toHaveBeenCalled();
    await waitFor(() => expect(r.getByText('clic derecho en el icono para más opciones')).toBeTruthy());
    expect(r.queryByRole('button', { name: 'Más opciones' })).toBeNull();
  });

  it('keeps "⋯" when the menu opens', async () => {
    const fuente = fuenteEspia();
    vi.mocked(fuente.abrirMenu).mockResolvedValue(true);
    const r = render(<App fuente={fuente} />);
    fireEvent.click(await r.findByRole('button', { name: 'Más opciones' }));
    await Promise.resolve();
    expect(r.queryByText(/clic derecho/)).toBeNull();
  });

  it('hides what the data leaves out', async () => {
    const e = estadoFalso();
    e.pie = { analizador: null, avisos: null, version: '0.1.0', actualizacion: null };
    const r = await pintar(e);
    expect(r.queryByRole('button', { name: 'Avisos…' })).toBeNull();
    expect(r.queryByText('Hay una versión nueva')).toBeNull();
  });
});
