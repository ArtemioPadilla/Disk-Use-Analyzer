import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { Cpu } from './Cpu';
import { escenario, estadoFalso } from './fuenteFalsa';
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

describe('GPU section (S6)', () => {
  it('shows each GPU with its use, its recent series, its parts and the power figures', () => {
    const r = conFuente(<Cpu cpu={estadoFalso().cpu} />);
    const gpu = r.getByRole('region', { name: 'GPU' });
    expect(within(gpu).getByText('Gráficos integrados').nextElementSibling?.textContent).toBe('18 %');
    expect(within(gpu).getByRole('img', { name: /^Uso reciente de Gráficos integrados: entre/ })).toBeTruthy();
    expect(within(gpu).getByText('Renderizado').nextElementSibling?.textContent).toBe('17 %');
    expect(within(gpu).getByText('Teselado').nextElementSibling?.textContent).toBe('6,0 %');
    expect(within(gpu).getByText('Consumo de la GPU').nextElementSibling?.textContent).toBe('2,4 W');
    expect(within(gpu).getByText('Neural Engine').nextElementSibling?.textContent).toBe('0,0 W');
  });

  it('lists two GPUs on an Intel Mac and has no power figures there', () => {
    const r = conFuente(<Cpu cpu={escenario('intel').cpu} />);
    const gpu = r.getByRole('region', { name: 'GPU' });
    expect(within(gpu).getByText('Gráficos dedicados').nextElementSibling?.textContent).toBe('37 %');
    expect(within(gpu).getAllByRole('img')).toHaveLength(2);
    expect(within(gpu).queryByText('Consumo de la GPU')).toBeNull();
  });

  it('names an unnamed GPU, shows a dash for an unknown use, and has no section without data', () => {
    const c = estadoFalso().cpu!;
    c.gpu = {
      gpus: [
        { id: 'a', nombre: null, uso: null, renderizado: null, teselado: null, serie: [] },
        { id: 'b', nombre: null, uso: 3, renderizado: null, teselado: null, serie: [null, 3] },
      ],
      vatios_gpu: null,
      vatios_ane: null,
    };
    const r = conFuente(<Cpu cpu={c} />);
    const gpu = r.getByRole('region', { name: 'GPU' });
    expect(within(gpu).getByText('GPU 1').nextElementSibling?.textContent).toBe('—');
    expect(within(gpu).getByText('GPU 2').nextElementSibling?.textContent).toBe('3,0 %');
    cleanup();
    const sin = conFuente(<Cpu cpu={{ ...c, gpu: null }} />);
    expect(sin.queryByRole('region', { name: 'GPU' })).toBeNull();
  });
});
