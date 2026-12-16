import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, within } from '@testing-library/react';
import { estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';
import { Sistema } from './Sistema';
import { IdiomaContexto } from './textos';
import type { EstadoPanel } from './tipos';

afterEach(cleanup);

function con(cambiar: (e: EstadoPanel) => void = () => {}) {
  const e = estadoFalso();
  cambiar(e);
  return e;
}

describe('Sistema', () => {
  it('says it is measuring until something is read', () => {
    const e = con((x) => {
      x.bateria = null;
      x.bluetooth = null;
      x.sensores = null;
    });
    expect(conFuente(<Sistema estado={e} />).getByRole('status').textContent).toBe('Midiendo…');
  });

  it('shows the charge, the time left and the battery health', () => {
    const r = conFuente(<Sistema estado={con()} />);
    expect(r.getByRole('img', { name: 'Batería: 76 %, Con batería' })).toBeTruthy();
    expect(r.getByText('Hasta vaciarse')).toBeTruthy();
    expect(r.getByText('5 h 12 min')).toBeTruthy();
    const salud = r.getByRole('region', { name: 'Salud de la batería' });
    expect(within(salud).getByText('92 %')).toBeTruthy();
    expect(within(salud).getByText('Normal')).toBeTruthy();
    expect(within(salud).getByText('4600 de 5000 mAh')).toBeTruthy();
    expect(within(salud).getByText('123')).toBeTruthy();
    expect(within(salud).getByText('30,5 °C')).toBeTruthy();
    expect(r.queryByText('Adaptador'), 'on battery: no adapter row').toBeNull();
  });

  it('says it is calculating while macOS estimates, and shows the adapter while charging', () => {
    const r = conFuente(
      <Sistema
        estado={con((x) => {
          x.bateria = { ...x.bateria!, alimentacion: 'cargando', minutos: null, adaptador_w: 96 };
        })}
      />,
    );
    expect(r.getByText('Hasta llenarse')).toBeTruthy();
    expect(r.getByText('Calculando…')).toBeTruthy();
    expect(r.getByText('96 W')).toBeTruthy();
  });

  it('on the adapter without charging there is no time row', () => {
    const r = conFuente(
      <Sistema estado={con((x) => void (x.bateria = { ...x.bateria!, alimentacion: 'adaptador', minutos: null }))} />,
    );
    expect(r.getByText('Con adaptador')).toBeTruthy();
    expect(r.queryByText('Calculando…')).toBeNull();
    expect(r.queryByText('Hasta vaciarse')).toBeNull();
  });

  it('leaves out every figure macOS did not give, never showing a zero', () => {
    const r = conFuente(
      <Sistema
        estado={con((x) => {
          x.bateria = {
            porcentaje: 50,
            alimentacion: null,
            minutos: null,
            ciclos: null,
            capacidad_diseno: null,
            capacidad_maxima: null,
            salud: null,
            temperatura_c: null,
            adaptador_w: null,
            condicion: null,
          };
        })}
      />,
    );
    expect(r.queryByRole('region', { name: 'Salud de la batería' })).toBeNull();
    expect(r.queryByText(/^0/)).toBeNull();
  });

  it('lists the devices, with left, right and case for headphones', () => {
    const r = conFuente(<Sistema estado={con()} />);
    const items = within(r.getByRole('region', { name: 'Dispositivos' })).getAllByRole('listitem');
    expect(items.map((i) => i.getAttribute('aria-label'))).toEqual([
      'Auriculares: Izq. 90 % · Der. 88 % · Estuche 40 %',
      'Ratón: 12 %',
      'Teclado: 76 %',
    ]);
    expect(items[1].querySelector('.tono-aviso'), 'low battery stands out').toBeTruthy();
    expect(r.queryByText(/Incluir auriculares/), 'headphones are shown: no hint').toBeNull();
  });

  it('on a Mac without a battery shows no battery section, and says so when nothing reports one', () => {
    const sinBateria = con((x) => (x.bateria = null));
    const r = conFuente(<Sistema estado={sinBateria} />);
    expect(r.queryByRole('img')).toBeNull();
    expect(r.queryByText(/%/, { selector: '.anillo-cifra' })).toBeNull();
    expect(r.getByRole('region', { name: 'Dispositivos' })).toBeTruthy();
    cleanup();
    const nada = conFuente(<Sistema estado={con((x) => ((x.bateria = null), (x.bluetooth = []), (x.sensores = null)))} />);
    expect(nada.getByText(/no tiene batería/)).toBeTruthy();
    expect(nada.getByText(/Incluir auriculares/)).toBeTruthy();
    expect(nada.queryByRole('region')).toBeNull();
  });

  it('puts the temperatures between the battery and the devices, and shows them on a Mac with nothing else', () => {
    const r = conFuente(<Sistema estado={con()} />);
    const nombres = r.getAllByRole('region').map((n) => n.getAttribute('aria-label') ?? n.querySelector('h2,h3')?.textContent);
    const temp = nombres.indexOf('Temperaturas');
    expect(temp).toBeGreaterThan(nombres.indexOf('Salud de la batería'));
    expect(temp).toBeLessThan(nombres.indexOf('Dispositivos'));
    cleanup();
    const solo = conFuente(<Sistema estado={con((x) => ((x.bateria = null), (x.bluetooth = null)))} />);
    expect(solo.queryByRole('status')).toBeNull();
    expect(solo.getByRole('region', { name: 'Temperaturas' })).toBeTruthy();
  });

  it('writes in English when Rust says so', () => {
    const r = conFuente(
      <IdiomaContexto.Provider value="en">
        <Sistema estado={con()} />
      </IdiomaContexto.Provider>,
    );
    expect(r.getByRole('img', { name: 'Battery: 76%, On battery' })).toBeTruthy();
    expect(r.getByText('Until empty')).toBeTruthy();
    expect(r.getByRole('region', { name: 'Battery health' })).toBeTruthy();
    expect(r.getByText('4,600 of 5,000 mAh')).toBeTruthy();
    expect(r.getByText('L 90% · R 88% · Case 40%')).toBeTruthy();
  });
});
