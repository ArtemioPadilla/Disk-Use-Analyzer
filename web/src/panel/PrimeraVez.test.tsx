import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent } from '@testing-library/react';
import { escenario } from './fuenteFalsa';
import { PrimeraVez } from './PrimeraVez';
import { conFuente } from './probar';

afterEach(cleanup);

const pv = () => escenario('primera-vez').primera_vez!;

describe('PrimeraVez', () => {
  it('walks the five steps, sending each step\'s menu id', () => {
    const r = conFuente(<PrimeraVez primeraVez={pv()} />);
    const siguiente = () => fireEvent.click(r.getByRole('button', { name: 'Siguiente' }));
    expect(r.getByText('Paso 1 de 5')).toBeTruthy();
    expect(r.queryByRole('button', { name: 'Atrás' })).toBeNull();

    siguiente();
    expect(r.getByRole('heading', { name: 'Acceso total al disco' })).toBeTruthy();
    fireEvent.click(r.getByRole('button', { name: 'Abrir Ajustes del Sistema' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('externo:acceso_total');

    siguiente();
    fireEvent.click(r.getByRole('button', { name: 'Permitir avisos' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('permiso:notificaciones');

    siguiente();
    expect(r.getByRole('button', { name: /^Sí/ }).dataset.variante).toBe('primario');
    fireEvent.click(r.getByRole('button', { name: /^No/ }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('actualizaciones:no');

    siguiente();
    expect(r.getByText('Paso 5 de 5')).toBeTruthy();
    expect(r.queryByRole('button', { name: 'Siguiente' })).toBeNull();
    const desarrollador = r.getByRole('radio', { name: /Desarrollador/ });
    fireEvent.click(desarrollador);
    expect(desarrollador.getAttribute('aria-checked')).toBe('true');
    expect(r.fuente.accion).toHaveBeenLastCalledWith('preset:desarrollador');
    fireEvent.click(r.getByRole('button', { name: 'Terminar' }));
    expect(r.fuente.accion).toHaveBeenLastCalledWith('primera_vez:terminar');

    fireEvent.click(r.getByRole('button', { name: 'Atrás' }));
    expect(r.getByText('Paso 4 de 5')).toBeTruthy();
  });

  it('marks Full Disk Access as granted instead of offering the button', () => {
    const r = conFuente(<PrimeraVez primeraVez={{ ...pv(), acceso_total: true }} />);
    fireEvent.click(r.getByRole('button', { name: 'Siguiente' }));
    expect(r.getByText('✓ Concedido')).toBeTruthy();
    expect(r.queryByRole('button', { name: 'Abrir Ajustes del Sistema' })).toBeNull();
  });
});
