import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { Disco } from './Disco';
import { escenario, estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';
import type { EstadoPanel } from './tipos';

afterEach(cleanup);

const pintar = (e: EstadoPanel = estadoFalso()) => conFuente(<Disco estado={e} />);

function abrir(r: ReturnType<typeof pintar>, nombre: RegExp) {
  fireEvent.click(r.getByRole('button', { name: nombre }));
}

/** The row of an action, by its visible title. */
function fila(r: ReturnType<typeof pintar>, titulo: string): HTMLElement {
  return r.getByText(titulo).closest('.fila-accion') as HTMLElement;
}

describe('Disco: hero', () => {
  it('shows free in the ring and the four figures', () => {
    const r = pintar();
    expect(r.getByRole('img', { name: /Disco: 120 GB libres de 500 GB, 76 % usado/ })).toBeTruthy();
    expect(r.getByText('macOS lo libera cuando quiere')).toBeTruthy();
    expect(r.getByText('Bien')).toBeTruthy();
    expect(r.getAllByText('Purgable').length).toBeGreaterThan(0);
  });

  it('shows days until full, amber at 7 days or less, and nothing when null', () => {
    const e = estadoFalso();
    let r = pintar(e);
    expect(r.getByTestId('dias-hasta-lleno').textContent).toMatch(/~40 días/);
    expect(r.getByTestId('dias-hasta-lleno').querySelector('.tono-aviso')).toBeNull();
    cleanup();
    e.disco.dias_hasta_lleno = 5;
    r = pintar(e);
    expect(r.getByTestId('dias-hasta-lleno').querySelector('.tono-aviso')?.textContent).toBe('~5 días');
    cleanup();
    e.disco.dias_hasta_lleno = null;
    r = pintar(e);
    expect(r.queryByTestId('dias-hasta-lleno')).toBeNull();
  });
});

describe('Disco: without Full Disk Access', () => {
  it('says "sin medir", never 0, for what could not be measured', () => {
    const r = pintar(escenario('sin-acceso'));
    expect(r.getAllByText('sin medir')).toHaveLength(2);
    expect(r.getAllByText('hace falta Acceso total al disco')).toHaveLength(2);
    for (const id of ['docker', 'tuyo']) {
      const cat = r.container.querySelector(`[data-categoria="${id}"]`) as HTMLElement;
      expect(cat.textContent).toMatch(/sin medir/);
      expect(cat.textContent).not.toMatch(/(^|\D)0( |,0 )(MB|GB)/);
    }
    // The ring's hidden list says it too.
    expect(r.getByText('Docker: sin medir')).toBeTruthy();
    expect(r.getByText('Tus archivos: sin medir')).toBeTruthy();
  });
});

describe('Disco: categories and their actions', () => {
  it('opens a category on click with its group rows', () => {
    const r = pintar();
    expect(r.queryByText('Caché de paquetes')).toBeNull();
    const boton = r.getByRole('button', { name: /Cachés.*25 GB/ });
    expect(boton.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(boton);
    expect(boton.getAttribute('aria-expanded')).toBe('true');
    expect(r.getByText('Caché de paquetes')).toBeTruthy();
    expect(r.getByText('Registros del sistema')).toBeTruthy();
  });

  it('styles each consequence with its button and words', () => {
    const r = pintar();
    abrir(r, /Cachés.*25 GB/);
    abrir(r, /Docker.*40 GB/);
    abrir(r, /Tus archivos/);
    const casos: Array<[string, string, string]> = [
      ['Caché de paquetes', 'secundario', 'vuelve sola'],
      ['Imágenes sin usar', 'aviso', 'hay que descargarla'],
      ['Vaciar la papelera', 'destructivo', 'a la papelera'],
    ];
    for (const [titulo, variante, texto] of casos) {
      const f = fila(r, titulo);
      expect(within(f).getByRole('button', { name: 'Liberar…' }).dataset.variante).toBe(variante);
      expect(within(f).getByText(texto)).toBeTruthy();
    }
  });

  it('a button sends its own row id', () => {
    const r = pintar();
    abrir(r, /Docker.*40 GB/);
    fireEvent.click(within(fila(r, 'Imágenes sin usar')).getByRole('button', { name: 'Liberar…' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('liberar:docker_imagenes');
    abrir(r, /Tus archivos/);
    fireEvent.click(r.getByRole('button', { name: /Descargas.*9,0 GB/ }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('ir:descargas');
    fireEvent.click(r.getByRole('button', { name: /Liberar lo seguro/ }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('liberar:todo');
  });

  it('"Sistema y otros" shows its breakdown, read-only', () => {
    const r = pintar();
    abrir(r, /Sistema y otros/);
    const desglose = r.getByLabelText('Desglose');
    expect(within(desglose).getByText('Instantáneas locales')).toBeTruthy();
    expect(within(desglose).getByText('6,0 GB')).toBeTruthy();
    expect(within(desglose).queryAllByRole('button')).toHaveLength(0);
  });

  it('marks an action that asks for the administrator password', () => {
    const r = pintar();
    abrir(r, /Cachés.*25 GB/);
    expect(within(fila(r, 'Cachés de simuladores')).getByRole('button').textContent).toMatch(/administrador/);
  });
});

describe('Disco: "Liberar lo seguro"', () => {
  it('is a full-width primary button with the size', () => {
    const r = pintar();
    const b = r.getByRole('button', { name: /Liberar lo seguro/ });
    expect(b.textContent).toBe('Liberar lo seguro · 26 GB');
    expect(b.dataset.variante).toBe('primario');
    expect(b.className).toMatch(/boton-ancho/);
  });

  it('is absent when there is nothing safe to free', () => {
    const e = estadoFalso();
    e.liberar_seguro = null;
    const r = pintar(e);
    expect(r.queryByRole('button', { name: /Liberar lo seguro/ })).toBeNull();
  });
});

describe('Disco: cleanup in progress', () => {
  it('disables cleanup buttons and shows the progress bar', () => {
    const r = pintar(escenario('limpiando'));
    const barra = r.getByRole('progressbar');
    expect(barra.getAttribute('aria-valuenow')).toBe('25');
    expect(r.getByText('Liberando 2 de 5: Cachés de apps')).toBeTruthy();
    expect((r.getByRole('button', { name: /Liberar lo seguro/ }) as HTMLButtonElement).disabled).toBe(true);
    abrir(r, /Cachés.*25 GB/);
    for (const b of r.getAllByRole('button', { name: 'Liberar…' })) expect((b as HTMLButtonElement).disabled).toBe(true);
    // Cancelling stays possible.
    const cancelar = r.getByRole('button', { name: 'Cancelar' }) as HTMLButtonElement;
    expect(cancelar.disabled).toBe(false);
    fireEvent.click(cancelar);
    expect(r.fuente.accion).toHaveBeenLastCalledWith('liberar:cancelar');
  });

  it('shows no bar when the length is unknown, and disabled analysis actions stay disabled', () => {
    const e = estadoFalso();
    e.analisis.fraccion = null;
    const r = pintar(e);
    expect(r.queryByRole('progressbar')).toBeNull();
    expect((r.getByRole('button', { name: 'Ver último resultado' }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('Disco: other sections', () => {
  it('keeps development groups collapsed until opened', () => {
    const r = pintar();
    expect(r.queryByText('Olvidados (más de 30 d)')).toBeNull();
    abrir(r, /Proyectos/);
    expect(r.getByText('Olvidados (más de 30 d)')).toBeTruthy();
  });

  it('shows swap with the app holding it', () => {
    const r = pintar();
    const swap = r.getByRole('region', { name: 'Swap' });
    expect(within(swap).getByText('4,0 GB')).toBeTruthy();
    fireEvent.click(within(swap).getByRole('button', { name: /Cerrar Navegador/ }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('cerrar:Navegador');
  });

  it('shows a card per volume, with activity where the disk has some', () => {
    const r = pintar();
    const vol = r.getByRole('region', { name: 'Volúmenes' });
    expect(within(vol).getByText('120 GB de 500 GB libres')).toBeTruthy();
    expect(within(vol).getByRole('img', { name: /Actividad de Disco interno/ })).toBeTruthy();
    expect(within(vol).getAllByRole('img')).toHaveLength(2); // the network volume has no disk
    expect(within(vol).getByText('No responde: las cifras pueden ser antiguas')).toBeTruthy();
    expect(within(vol).queryByText('APFS')).toBeNull();
    fireEvent.click(within(vol).getAllByRole('button', { name: 'Detalles' })[0]);
    expect(within(vol).getByText('APFS')).toBeTruthy();
    fireEvent.click(within(vol).getByRole('button', { name: 'Expulsar…' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('volumen:expulsar:vol-copias');
  });

  it('hides sections whose data is not there yet', () => {
    const r = pintar(escenario('vacio'));
    for (const t of ['Volúmenes', 'Salud', 'Últimas 24 h']) expect(r.queryByRole('region', { name: t })).toBeNull();
  });

  it('shows health, or says the disk does not report it', () => {
    const e = estadoFalso();
    let r = pintar(e);
    const salud = r.getByRole('region', { name: 'Salud' });
    expect(within(salud).getByText('92 %')).toBeTruthy();
    expect(within(salud).getByText('Revisar').className).toMatch(/chip-critico/);
    expect(within(salud).getByText('100 % (mínimo 10 %)')).toBeTruthy();
    cleanup();
    e.salud = { ...e.salud!, disponible: false };
    r = pintar(e);
    expect(r.getByText('Este disco no informa de su salud')).toBeTruthy();
  });

  it('summarises the last 24 h, with gaps and cleanup marks', () => {
    const r = pintar();
    const g = r.getByRole('img', { name: /^Espacio libre en las últimas 24 h/ });
    expect(g.getAttribute('aria-label')).toMatch(/de 130 GB a \d+ GB, 1 limpieza, con huecos sin medir/);
    expect(g.querySelectorAll('[data-marca]')).toHaveLength(1);
    expect(g.querySelectorAll('.discontinua')).toHaveLength(1);
    fireEvent.click(r.getByRole('button', { name: 'Ver historial…' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('ir:monitor');
  });
});
