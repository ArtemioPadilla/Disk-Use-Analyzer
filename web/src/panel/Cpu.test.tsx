import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { Cpu } from './Cpu';
import { estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';

afterEach(cleanup);

describe('Cpu', () => {
  it('says it is measuring while there is no data', () => {
    expect(conFuente(<Cpu cpu={null} />).getByRole('status').textContent).toBe('Midiendo…');
  });

  it('shows the load ring, the three load averages and the top apps', () => {
    const r = conFuente(<Cpu cpu={estadoFalso().cpu} />);
    expect(r.getByRole('img', { name: 'Procesador: 23 % en uso' })).toBeTruthy();
    const carga = r.getByRole('region', { name: 'Carga media' });
    expect(['2,50', '2,00', '1,75'].map((v) => within(carga).getByText(v))).toHaveLength(3);
    const apps = within(r.getByRole('region', { name: 'Apps que más consumen' })).getAllByRole('listitem');
    expect(apps).toHaveLength(5);
    expect(apps[0].textContent).toMatch(/Compilador.*120 %/);
    expect(r.getByRole('img', { name: /^Uso del procesador en las últimas 24 h: entre/ })).toBeTruthy();
    fireEvent.click(r.getByRole('button', { name: 'Abrir Monitor de Actividad' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('externo:monitor_cpu');
  });

  it('turns the ring amber and red under heavy load', () => {
    const c = estadoFalso().cpu!;
    const r = conFuente(<Cpu cpu={{ ...c, total: 95 }} />);
    expect(r.container.querySelector('[data-segmento]')?.getAttribute('stroke')).toBe('var(--critico)');
  });
});
