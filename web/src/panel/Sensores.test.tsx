import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, within } from '@testing-library/react';
import { escenario, estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';
import { Sensores, tonoTemperatura } from './Sensores';
import { IdiomaContexto } from './textos';
import type { SensoresPanel } from './tipos';

afterEach(cleanup);

// The Sistema tab is assembled elsewhere: this harness renders the section
// on its own, as the tab will.
function sensores(): SensoresPanel {
  return structuredClone(estadoFalso().sensores!);
}

describe('Sensores', () => {
  it('says it is measuring until the first reading', () => {
    const r = conFuente(<Sensores sensores={null} />);
    expect(r.getByRole('status').textContent).toBe('Midiendo…');
    expect(r.getByRole('region', { name: 'Temperaturas' })).toBeTruthy();
  });

  it('shows each group with its average, and its hottest sensor when it differs', () => {
    const r = conFuente(<Sensores sensores={sensores()} />);
    const filas = within(r.getByRole('region', { name: 'Temperaturas' })).getAllByRole('listitem');
    expect(filas.map((f) => f.textContent)).toEqual([
      'CPUmáx. 61 °C52 °C',
      'Núcleos de rendimientomáx. 61 °C55 °C',
      'Núcleos de eficienciamáx. 48 °C47 °C',
      'GPUmáx. 46 °C44 °C',
      'Chipmáx. 50 °C48 °C',
      'SSD38 °C',
      'Batería31 °C',
    ]);
    expect(filas[0].getAttribute('aria-label')).toBe('CPU: 52 °C, la más alta 61 °C');
    expect(filas[1].className).toBe('sensor-sub');
  });

  it('numbers the fans when there are several, with their range', () => {
    const r = conFuente(<Sensores sensores={sensores()} />);
    const filas = within(r.getByRole('region', { name: 'Ventiladores' })).getAllByRole('listitem');
    expect(filas).toHaveLength(2);
    expect(filas[0].textContent).toBe('Ventilador 11840 rpmde 1200 a 5800 rpm');
  });

  it('names a lone fan without a number and shows a dash when its speed is unknown', () => {
    const s = sensores();
    s.ventiladores = [{ numero: 1, rpm: null, minimo: null, maximo: null }];
    const r = conFuente(<Sensores sensores={s} />);
    const fila = within(r.getByRole('region', { name: 'Ventiladores' })).getByRole('listitem');
    expect(fila.textContent).toBe('Ventilador—');
  });

  it('says so when the Mac reports no sensors, and leaves out an empty half', () => {
    const r = conFuente(<Sensores sensores={{ temperaturas: [], ventiladores: [] }} />);
    expect(r.getByText('Este Mac no informa de sus temperaturas ni de sus ventiladores.')).toBeTruthy();
    cleanup();
    const sinVentiladores = { ...sensores(), ventiladores: [] };
    const r2 = conFuente(<Sensores sensores={sinVentiladores} />);
    expect(r2.queryByRole('region', { name: 'Ventiladores' })).toBeNull();
  });

  it('turns a hot group amber or red, with thresholds per kind of part', () => {
    expect(tonoTemperatura('cpu', 75)).toBeUndefined();
    expect(tonoTemperatura('cpu', 92)).toBe('aviso');
    expect(tonoTemperatura('gpu', 100)).toBe('critico');
    expect(tonoTemperatura('bateria', 42)).toBe('aviso');
    expect(tonoTemperatura('ssd', 85)).toBe('critico');
    const s = sensores();
    s.temperaturas[6].celsius = 52;
    const r = conFuente(<Sensores sensores={s} />);
    expect(r.container.querySelectorAll('.tono-critico')).toHaveLength(1);
  });

  it('speaks English', () => {
    const r = render(
      <IdiomaContexto.Provider value="en">
        <Sensores sensores={escenario('intel').sensores} />
      </IdiomaContexto.Provider>,
    );
    const filas = within(r.getByRole('region', { name: 'Temperatures' })).getAllByRole('listitem');
    expect(filas.map((f) => f.textContent)).toEqual(['CPUmax. 78 °C72 °C', 'GPU62 °C', 'SSDmax. 43 °C41 °C', 'Othermax. 58 °C55 °C']);
    expect(within(r.getByRole('region', { name: 'Fans' })).getByRole('listitem').textContent).toBe(
      'Fan2,600 rpm1,200 to 6,000 rpm',
    );
  });
});
