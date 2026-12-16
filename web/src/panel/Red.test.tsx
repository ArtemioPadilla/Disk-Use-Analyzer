import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, within } from '@testing-library/react';
import { Red } from './Red';
import { estadoFalso } from './fuenteFalsa';
import { conFuente } from './probar';
import type { RedPanel } from './tipos';

afterEach(cleanup);

const red = (): RedPanel => structuredClone(estadoFalso().red!);

describe('Red', () => {
  it('says it is measuring while there is no data', () => {
    expect(conFuente(<Red red={null} />).getByRole('status').textContent).toBe('Midiendo…');
  });

  it('shows download and upload, the chart, the connection and the top apps', () => {
    const r = conFuente(<Red red={red()} />);
    expect(r.getByText('3,3 MB/s')).toBeTruthy();
    expect(r.getAllByText('240 KB/s').length).toBeGreaterThan(0);
    expect(r.getByRole('img', { name: /^Tráfico de red en los últimos 2 min: bajada hasta/ })).toBeTruthy();
    const conexion = r.getByRole('region', { name: 'Conexión' });
    for (const texto of ['Wi-Fi (en0)', 'Casa', '192.0.2.34', '2001:db8:4a::1c', '192.0.2.1', '4,2 ms', '203.0.113.25']) {
      expect(within(conexion).getByText(texto), texto).toBeTruthy();
    }
    const interfaces = within(r.getByRole('region', { name: 'Interfaces' }));
    expect(interfaces.getByText('en0 · principal')).toBeTruthy();
    expect(interfaces.getByText('Ethernet')).toBeTruthy();
    const apps = within(r.getByRole('region', { name: 'Quién usa la red' })).getAllByRole('listitem');
    expect(apps).toHaveLength(5);
    expect(apps[0].textContent).toMatch(/Navegador.*2,0 MB\/s.*180 KB\/s/);
    fireEvent.click(r.getByRole('button', { name: 'Abrir Monitor de Actividad' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('externo:monitor_red');
  });

  it('a gap in the series stays a gap', () => {
    const r = conFuente(<Red red={red()} />);
    // Three missing seconds split each line in two runs.
    expect(r.container.querySelectorAll('[data-tramo="lectura"]')).toHaveLength(2);
  });

  it('the opt-in rows only show when turned on, and never invent a figure', () => {
    const e = red();
    e.ip_publica = null;
    e.ip_publica_activa = false;
    e.ssid = null;
    let r = conFuente(<Red red={e} />);
    expect(r.queryByText('IP pública')).toBeNull();
    expect(r.queryByText('Red Wi-Fi')).toBeNull();
    cleanup();
    e.ip_publica_activa = true;
    e.ssid = { nombre: null, sin_permiso: true };
    r = conFuente(<Red red={e} />);
    expect(r.getByText('consultando…')).toBeTruthy();
    expect(r.getByText('Sin permiso de Ubicación')).toBeTruthy();
    cleanup();
    e.ssid = { nombre: null, sin_permiso: false };
    r = conFuente(<Red red={e} />);
    expect(r.getByText('Sin red Wi-Fi')).toBeTruthy();
  });

  it('without a reply from the router, or without a connection, says so', () => {
    const e = red();
    e.latencia_ms = null;
    e.actual = null;
    let r = conFuente(<Red red={e} />);
    expect(r.getByText('sin respuesta')).toBeTruthy();
    expect(r.getAllByText('—').length).toBeGreaterThanOrEqual(2);
    cleanup();
    e.conexion = null;
    e.apps = [];
    r = conFuente(<Red red={e} />);
    expect(r.getByText('Sin conexión')).toBeTruthy();
    expect(r.getByText('Ninguna app usa la red ahora')).toBeTruthy();
  });

  it('lists apps as measuring until the first two nettop runs are in', () => {
    const e = red();
    e.apps = null;
    const r = conFuente(<Red red={e} />);
    expect(within(r.getByRole('region', { name: 'Quién usa la red' })).getByRole('status')).toBeTruthy();
  });
});
