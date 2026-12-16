import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { Actividad } from './Actividad';
import { estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';

afterEach(cleanup);

describe('Actividad', () => {
  it('says it is measuring while there is no data', () => {
    const r = conFuente(<Actividad actividad={null} />);
    expect(r.getByRole('status').textContent).toBe('Midiendo…');
  });

  it('shows read and write now, the mirrored chart and a card per disk', () => {
    const r = conFuente(<Actividad actividad={estadoFalso().actividad} />);
    expect(r.getByText('13,0 MB/s').className).toMatch(/tono-lectura/);
    expect(r.getByText('850 KB/s').className).toMatch(/tono-escritura/);
    expect(r.getByRole('img', { name: /^Actividad del disco en los últimos 2 min: lectura hasta/ })).toBeTruthy();
    const discos = r.getByRole('region', { name: 'Discos' });
    expect(within(discos).getByText('Disco interno')).toBeTruthy();
    expect(within(discos).getByText('Disco USB')).toBeTruthy();
    expect(within(discos).getByText(/30,0 TB leídos · 20,0 TB escritos/)).toBeTruthy();
  });

  it('lists the top 5 apps with ↓↑ and "Mostrar en Finder" only for apps', () => {
    const e = estadoFalso();
    e.actividad!.apps!.push({ id: 'app.sexta', nombre: 'Sexta', lectura: 1, escritura: 1, ver: null });
    const r = conFuente(<Actividad actividad={e.actividad} />);
    const quien = r.getByRole('region', { name: 'Quién usa el disco' });
    const filas = within(quien).getAllByRole('listitem');
    expect(filas.map((f) => f.querySelector('.lista-apps-nombre')?.textContent)).toEqual([
      'Navegador',
      'Editor de vídeo',
      'Copias de seguridad',
      'Música',
      'Correo',
    ]);
    expect(within(filas[0]).getByText('↓ 6,0 MB/s')).toBeTruthy();
    expect(within(filas[2]).queryByRole('button')).toBeNull();
    fireEvent.click(within(filas[1]).getByRole('button', { name: 'Mostrar en Finder' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('ver_app:editor');
    expect(within(quien).getByText('Los procesos del sistema no se pueden medir sin permisos')).toBeTruthy();
  });

  it('measures apps only once the tab is open: null apps say "Midiendo…"', () => {
    const e = estadoFalso();
    e.actividad!.apps = null;
    e.actividad!.apps_incompletas = false;
    const r = conFuente(<Actividad actividad={e.actividad} />);
    const quien = r.getByRole('region', { name: 'Quién usa el disco' });
    expect(within(quien).getByRole('status').textContent).toBe('Midiendo…');
    expect(within(quien).queryByText(/sin permisos/)).toBeNull();
  });

  it('opens Activity Monitor with its menu id', () => {
    const r = conFuente(<Actividad actividad={estadoFalso().actividad} />);
    fireEvent.click(r.getByRole('button', { name: 'Abrir Monitor de Actividad' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('externo:monitor_disco');
  });
});
