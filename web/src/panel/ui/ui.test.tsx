import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, waitFor } from '@testing-library/react';
import { conFuente, fuenteEspia } from '../probar';
import { Anillo, AnilloPorcentaje, arcos } from './Anillo';
import { BarraApilada, porcentajes } from './BarraApilada';
import { BotonAccion } from './Boton';
import { ListaApps } from './ListaApps';
import { Seccion } from './Seccion';
import { comoPuntos, Espejo, Serie, tramos } from './Serie';
import { accionDe } from '../accion';

afterEach(cleanup);

describe('Serie', () => {
  it('cuts the line at each null instead of bridging or dropping to zero', () => {
    const { container } = render(
      <Serie etiqueta="x" capas={[{ nombre: 'a', color: 'red', puntos: comoPuntos([1, 2, null, 3, 4, null, null, 5]) }]} />,
    );
    const lineas = container.querySelectorAll('path[data-tramo]');
    expect(lineas).toHaveLength(3);
    // No path goes down to the floor (y = height) where the gap is.
    for (const l of lineas) expect(l.getAttribute('d')).not.toMatch(/ 64\.00/);
  });

  it('finds runs of valid samples', () => {
    expect(tramos(6, (i) => i !== 2)).toEqual([[0, 1], [3, 4, 5]]);
    expect(tramos(3, () => false)).toEqual([]);
  });

  it('stacks a layer on its base and gaps where either is missing', () => {
    const base = comoPuntos([1, 1, null, 1]);
    const { container } = render(
      <Serie etiqueta="x" capas={[{ nombre: 'p', color: 'g', area: true, base, puntos: comoPuntos([1, 1, 1, 1]) }]} />,
    );
    expect(container.querySelectorAll('path[data-tramo]')).toHaveLength(2);
  });

  it('draws a lone sample as a dot', () => {
    const { container } = render(<Serie etiqueta="x" capas={[{ nombre: 'a', color: 'red', puntos: comoPuntos([null, 3, null]) }]} />);
    expect(container.querySelector('path[data-tramo]')?.getAttribute('d')).toMatch(/h0\.01$/);
  });

  it('is an image with its summary', () => {
    const { getByRole } = render(<Serie etiqueta="Espacio libre: de 1 a 2 GB" capas={[]} />);
    expect(getByRole('img').getAttribute('aria-label')).toBe('Espacio libre: de 1 a 2 GB');
  });
});

describe('Espejo', () => {
  it('draws write up and read down, cut at gaps', () => {
    const t = { lectura: 10, escritura: 5 };
    const { container } = render(<Espejo etiqueta="x" serie={[t, t, null, t, t]} />);
    expect(container.querySelectorAll('path[data-tramo="escritura"]')).toHaveLength(2);
    expect(container.querySelectorAll('path[data-tramo="lectura"]')).toHaveLength(2);
  });
});

describe('Anillo', () => {
  it('draws no slice for a zero, and keeps it in the hidden list', () => {
    const { container, getByText } = render(
      <Anillo
        etiqueta="Disco"
        total={100}
        segmentos={[
          { nombre: 'A', valor: 40, color: 'red', texto: '40 GB' },
          { nombre: 'B', valor: 0, color: 'blue', texto: '0 MB' },
          { nombre: 'C', valor: 20, color: 'green', texto: '20 GB' },
        ]}
      />,
    );
    const dibujados = [...container.querySelectorAll('[data-segmento]')].map((s) => s.getAttribute('data-segmento'));
    expect(dibujados).toEqual(['A', 'C']);
    expect(getByText('B: 0 MB')).toBeTruthy();
    for (const s of container.querySelectorAll('circle')) {
      expect(s.outerHTML).not.toMatch(/NaN|Infinity/);
    }
  });

  it('with every slice unmeasured draws only the track and says so', () => {
    const { container, getByRole, getByText } = render(
      <Anillo
        etiqueta="Disco sin medir"
        total={100}
        segmentos={[
          { nombre: 'A', valor: null, color: 'red', texto: 'sin medir' },
          { nombre: 'B', valor: null, color: 'blue', texto: 'sin medir' },
        ]}
      />,
    );
    expect(container.querySelectorAll('[data-segmento]')).toHaveLength(0);
    expect(container.querySelectorAll('circle.anillo-pista')).toHaveLength(1);
    expect(getByRole('img').getAttribute('aria-label')).toBe('Disco sin medir');
    expect(getByText('A: sin medir')).toBeTruthy();
  });

  it('survives a zero total', () => {
    expect(arcos([1, null], 0)).toEqual([null, null]);
  });

  it('never draws past a full turn', () => {
    const [a, b] = arcos([80, 80], 100) as [number, number][];
    expect(a[1]).toBe(0);
    // The second slice ends no later than the full circumference.
    expect(b[1] + b[0]).toBeLessThanOrEqual(2 * Math.PI * 42);
  });

  it('has a percent variant', () => {
    const { container, getByRole } = render(<AnilloPorcentaje porcentaje={130} color="red" nombre="Uso" etiqueta="CPU: 100 %" />);
    expect(container.querySelectorAll('[data-segmento]')).toHaveLength(1);
    expect(getByRole('img').getAttribute('aria-label')).toBe('CPU: 100 %');
  });
});

describe('BarraApilada', () => {
  it('adds up to exactly 100 % even when each part rounds', () => {
    const casos = [[1, 1, 1], [1, 1, 1, 1, 1, 1, 1], [6, 2, 1, 4, 3], [0.1, 99.9, 0.0001], [7, 0, 0]];
    for (const v of casos) {
      const p = porcentajes(v);
      expect(Math.round(p.reduce((a, b) => a + b, 0) * 10)).toBe(1000);
    }
  });

  it('renders widths that add to 100 % and skips empty parts', () => {
    const { container, getByRole } = render(
      <BarraApilada
        etiqueta="Memoria"
        partes={[
          { nombre: 'a', valor: 1, color: 'red' },
          { nombre: 'b', valor: 1, color: 'blue' },
          { nombre: 'c', valor: 1, color: 'green' },
          { nombre: 'd', valor: 0, color: 'grey' },
        ]}
      />,
    );
    const anchos = [...container.querySelectorAll<HTMLElement>('[data-parte]')].map((s) => parseFloat(s.style.width));
    expect(anchos).toHaveLength(3);
    expect(Math.round(anchos.reduce((a, b) => a + b, 0) * 10)).toBe(1000);
    expect(getByRole('img').getAttribute('aria-label')).toBe('Memoria');
  });

  it('is all zeros when there is nothing', () => {
    expect(porcentajes([0, 0])).toEqual([0, 0]);
  });
});

describe('ListaApps', () => {
  it('uses the generic icon when the app gives none', async () => {
    const { getAllByTestId } = conFuente(
      <ListaApps etiqueta="Apps" apps={[{ id: 'app.a', nombre: 'A', valor: '1 GB' }]} />,
    );
    await waitFor(() => expect(getAllByTestId('icono-generico')).toHaveLength(1));
  });

  it('shows the app icon when there is one, asking once per id', async () => {
    const fuente = fuenteEspia();
    fuente.iconoApp = async (id) => (id === 'app.b' ? 'data:image/png;base64,AAAA' : null);
    const espia = vi.spyOn(fuente, 'iconoApp');
    const { container, getAllByTestId } = conFuente(
      <>
        <ListaApps etiqueta="Apps" apps={[{ id: 'app.a', nombre: 'A', valor: '1' }, { id: 'app.b', nombre: 'B', valor: '2' }]} />
        <ListaApps etiqueta="Otra" apps={[{ id: 'app.b', nombre: 'B', valor: '2' }]} />
      </>,
      fuente,
    );
    await waitFor(() => expect(container.querySelectorAll('img.icono-app')).toHaveLength(2));
    expect(getAllByTestId('icono-generico')).toHaveLength(1);
    expect(espia.mock.calls.map((c) => c[0]).sort()).toEqual(['app.a', 'app.b']);
  });

  it('refuses an icon that is not a data: image', async () => {
    const fuente = fuenteEspia();
    fuente.iconoApp = async () => 'https://ejemplo.invalid/icono.png';
    const { getAllByTestId } = conFuente(<ListaApps etiqueta="Apps" apps={[{ id: 'app.z', nombre: 'Z', valor: '1' }]} />, fuente);
    await new Promise((r) => setTimeout(r, 0));
    expect(getAllByTestId('icono-generico')).toHaveLength(1);
  });

  it('sends the row action id', () => {
    const { getByRole, fuente } = conFuente(
      <ListaApps etiqueta="Apps" apps={[{ id: 'app.a', nombre: 'A', valor: '1', accion: { id: 'cerrar:A', titulo: 'Cerrar…' } }]} />,
    );
    getByRole('button', { name: 'Cerrar…' }).click();
    expect(fuente.accion).toHaveBeenCalledWith('cerrar:A');
  });
});

describe('BotonAccion', () => {
  it('styles each consequence', () => {
    const { getByRole } = conFuente(
      <>
        <BotonAccion accion={{ ...accionDe('a', 'Regenera'), consecuencia: 'regenera' }} />
        <BotonAccion accion={{ ...accionDe('b', 'Redescarga'), consecuencia: 'redescarga' }} />
        <BotonAccion accion={{ ...accionDe('c', 'Permanente'), consecuencia: 'permanente' }} />
        <BotonAccion accion={accionDe('d', 'Nada')} />
      </>,
    );
    expect(getByRole('button', { name: 'Regenera' }).dataset.variante).toBe('secundario');
    expect(getByRole('button', { name: 'Redescarga' }).dataset.variante).toBe('aviso');
    expect(getByRole('button', { name: 'Permanente' }).dataset.variante).toBe('destructivo');
    expect(getByRole('button', { name: 'Nada' }).dataset.variante).toBe('secundario');
  });

  it('says when it asks for the administrator password', () => {
    const { getByRole } = conFuente(<BotonAccion accion={{ ...accionDe('a', 'Simuladores'), admin: true }} />);
    expect(getByRole('button').textContent).toMatch(/contraseña de administrador/);
  });

  it('is disabled when the action is not enabled', () => {
    const { getByRole, fuente } = conFuente(<BotonAccion accion={accionDe('a', 'X', false)} />);
    const b = getByRole('button') as HTMLButtonElement;
    expect(b.disabled).toBe(true);
    b.click();
    expect(fuente.accion).not.toHaveBeenCalled();
  });
});

describe('Seccion', () => {
  it('is a region named by its centred title', () => {
    const { getByRole } = render(
      <Seccion titulo="Últimas 24 h">
        <p>x</p>
      </Seccion>,
    );
    expect(getByRole('region', { name: 'Últimas 24 h' })).toBeTruthy();
  });
});
