import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { estadoFalso } from './fuenteFalsa';
import { Memoria } from './Memoria';
import { conFuente } from './probar';

afterEach(cleanup);

describe('Memoria', () => {
  it('says it is measuring while there is no data', () => {
    const e = estadoFalso();
    e.memoria = null;
    expect(conFuente(<Memoria estado={e} />).getByRole('status').textContent).toBe('Midiendo…');
  });

  it('shows the ring with % used and the figures', () => {
    const r = conFuente(<Memoria estado={estadoFalso()} />);
    expect(r.getByRole('img', { name: 'Memoria: 56 % usada, 9,0 GB de 16 GB' })).toBeTruthy();
    expect(r.getByText('56 %')).toBeTruthy();
    expect(r.getByText('Normal').className).toMatch(/tono-ok/);
    // The hidden list of the ring.
    expect(r.getByText('Wired: 2,0 GB')).toBeTruthy();
  });

  it('shows the breakdown bar and rows, the swap culprit and the apps', () => {
    const r = conFuente(<Memoria estado={estadoFalso()} />);
    const det = r.getByRole('region', { name: 'Detalles' });
    expect(within(det).getByRole('img', { name: /^Reparto de la memoria: App 6,0 GB/ })).toBeTruthy();
    expect(within(det).getByText('Comprimida')).toBeTruthy();
    const swap = r.getByRole('region', { name: 'Swap' });
    fireEvent.click(within(swap).getByRole('button', { name: /Cerrar Navegador/ }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('cerrar:Navegador');
    const apps = r.getByRole('region', { name: 'Apps que más usan' });
    const filas = within(apps).getAllByRole('listitem');
    expect(filas).toHaveLength(5);
    expect(within(filas[4]).queryByRole('button')).toBeNull(); // nothing to close
    fireEvent.click(within(filas[1]).getByRole('button', { name: 'Cerrar…' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('cerrar:Editor de vídeo');
  });

  it('says "sin medir" for an unknown pressure or swap, never 0', () => {
    const e = estadoFalso();
    e.memoria!.presion = null;
    e.memoria!.swap = null;
    const r = conFuente(<Memoria estado={e} />);
    expect(r.getAllByText('sin medir')).toHaveLength(2);
  });

  it('summarises the last 24 h', () => {
    const r = conFuente(<Memoria estado={estadoFalso()} />);
    expect(r.getByRole('img', { name: /^Memoria usada en las últimas 24 h: de .* GB a .* GB; swap de 2,0 GB a 4,0 GB$/ })).toBeTruthy();
  });
});
