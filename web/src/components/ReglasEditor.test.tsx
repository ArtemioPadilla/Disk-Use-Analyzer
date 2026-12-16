import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, within } from '@testing-library/react';
import ReglasEditor, { sinApp } from './ReglasEditor';
import { ponerIdiomaNavegador } from '../test-setup';
import Settings from './Settings';
import porDefecto from '../../../desktop/src-tauri/src/reglas-por-defecto.json';

const URL_REGLAS = '/api/bandeja/reglas';

function respuesta(status: number, cuerpo: unknown) {
  return { ok: status >= 200 && status < 300, status, json: async () => cuerpo, text: async () => JSON.stringify(cuerpo) };
}

/** A fake server: GET answers `get`, PUT echoes the body unless `put` says otherwise. */
function servidor(get: { status: number; cuerpo?: unknown }, put?: { status: number; cuerpo: unknown }) {
  const puts: any[] = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string, opts?: RequestInit) => {
    if (url === URL_REGLAS && opts?.method === 'PUT') {
      const enviado = JSON.parse(String(opts.body));
      puts.push(enviado);
      if (put) return respuesta(put.status, put.cuerpo);
      return respuesta(200, { ...enviado, estado: 'valido', detalle: null });
    }
    if (url === URL_REGLAS) return respuesta(get.status, get.cuerpo ?? { detail: 'Not Found' });
    return respuesta(200, {});
  }));
  return puts;
}

const conDefecto = (estado = 'ausente') => ({ status: 200, cuerpo: { ...porDefecto, estado, detalle: null } });

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('ReglasEditor', () => {
  it('sin la app de la barra (404) dice que se abra desde ella', async () => {
    servidor({ status: 404 });
    render(<ReglasEditor />);
    expect(await screen.findByText(sinApp())).toBeTruthy();
    expect(screen.queryByText('Guardar avisos')).toBeNull();
  });

  it('muestra las reglas que usa la app', async () => {
    servidor(conDefecto());
    render(<ReglasEditor />);
    expect(await screen.findByRole('group', { name: 'Regla libre-bajo' })).toBeTruthy();
    const umbrales = screen.getAllByLabelText('Umbral') as HTMLInputElement[];
    expect(umbrales.map(u => u.value)).toEqual(porDefecto.reglas.map(r => String(r.umbral)));
  });

  it('guarda lo editado con el esquema exacto y nada más', async () => {
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    const bajo = await screen.findByRole('group', { name: 'Regla libre-bajo' });
    fireEvent.change(within(bajo).getByLabelText('Umbral'), { target: { value: '35' } });
    fireEvent.click(screen.getByText('Guardar avisos'));
    expect(await screen.findByText(/Guardado/)).toBeTruthy();
    expect(puts).toHaveLength(1);
    expect(puts[0].version).toBe(1);
    expect(puts[0].reglas[0].umbral).toBe(35);
    expect(puts[0].reglas[1]).toEqual(porDefecto.reglas[1]);
    for (const r of puts[0].reglas) {
      expect(Object.keys(r).sort()).toEqual(
        ['activa', 'critica', 'durante_s', 'histeresis', 'id', 'metrica', 'tipo', 'umbral', 'volumen'],
      );
    }
    expect(Object.keys(puts[0]).sort()).toEqual(['reglas', 'version']);
  });

  it('enseña por qué el servidor rechazó las reglas', async () => {
    servidor(conDefecto(), { status: 422, cuerpo: { detail: '«x»: umbral fuera de rango para esta métrica.' } });
    render(<ReglasEditor />);
    await screen.findByRole('group', { name: 'Regla libre-bajo' });
    fireEvent.click(screen.getByText('Guardar avisos'));
    expect((await screen.findByRole('alert')).textContent).toContain('umbral fuera de rango');
    expect(screen.queryByText(/Guardado/)).toBeNull();
  });

  it('añade una regla nueva con id propio, y el diálogo solo vale para las críticas', async () => {
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    await screen.findByRole('group', { name: 'Regla libre-bajo' });
    fireEvent.click(screen.getByText('Añadir regla'));
    const id = `regla-${porDefecto.reglas.length + 1}`;
    const nueva = screen.getByRole('group', { name: `Regla ${id}` });
    const dialogo = within(nueva).getByRole('option', { name: 'Diálogo' }) as HTMLOptionElement;
    expect(dialogo.disabled).toBe(true);
    fireEvent.click(within(nueva).getByLabelText(/Crítica/));
    expect(dialogo.disabled).toBe(false);
    fireEvent.change(within(nueva).getByLabelText('Cómo avisa'), { target: { value: 'dialogo' } });
    fireEvent.click(within(nueva).getByLabelText(/Crítica/));
    expect((within(nueva).getByLabelText('Cómo avisa') as HTMLSelectElement).value).toBe('notificacion');

    fireEvent.change(within(nueva).getByLabelText('Qué vigila'), { target: { value: 'crecimiento' } });
    fireEvent.change(within(nueva).getByLabelText('Minutos'), { target: { value: '30' } });
    fireEvent.click(screen.getByText('Guardar avisos'));
    await screen.findByText(/Guardado/);
    expect(puts[0].reglas[porDefecto.reglas.length]).toMatchObject({
      id, metrica: { crecimiento: { minutos: 30 } }, volumen: null, critica: false, tipo: 'notificacion',
    });
  });

  it('las reglas de batería llegan apagadas y se encienden y guardan como las demás', async () => {
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    const baja = await screen.findByRole('group', { name: 'Regla bateria-baja' });
    const critica = screen.getByRole('group', { name: 'Regla bateria-critica' });
    expect((within(baja).getByLabelText('Qué vigila') as HTMLSelectElement).value).toBe('bateria_pct_menor_que');
    expect(within(baja).getByRole('option', { name: 'Batería por debajo de' })).toBeTruthy();
    expect(within(baja).getByText('%')).toBeTruthy();
    expect(within(baja).getByText(/mientras se descarga/)).toBeTruthy();
    expect(within(baja).queryByLabelText('Volumen')).toBeNull();
    const activa = within(critica).getByLabelText('Activa') as HTMLInputElement;
    expect(activa.checked).toBe(false);
    fireEvent.click(activa);
    fireEvent.click(screen.getByText('Guardar avisos'));
    await screen.findByText(/Guardado/);
    const enviada = puts[0].reglas.find((r: { id: string }) => r.id === 'bateria-critica');
    expect(enviada).toEqual({ ...porDefecto.reglas.find(r => r.id === 'bateria-critica'), activa: true });
  });

  it('elegir batería en una regla nueva pone 20 % y quita el volumen', async () => {
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    await screen.findByRole('group', { name: 'Regla libre-bajo' });
    fireEvent.click(screen.getByText('Añadir regla'));
    const nueva = screen.getByRole('group', { name: `Regla regla-${porDefecto.reglas.length + 1}` });
    fireEvent.change(within(nueva).getByLabelText('Volumen'), { target: { value: 'UUID-1' } });
    fireEvent.change(within(nueva).getByLabelText('Qué vigila'), { target: { value: 'bateria_pct_menor_que' } });
    fireEvent.click(screen.getByText('Guardar avisos'));
    await screen.findByText(/Guardado/);
    expect(puts[0].reglas[porDefecto.reglas.length]).toMatchObject({
      metrica: 'bateria_pct_menor_que', umbral: 20, histeresis: 5, volumen: null,
    });
  });

  it('un volumen vacío es el disco principal', async () => {
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    const bajo = await screen.findByRole('group', { name: 'Regla libre-bajo' });
    fireEvent.change(within(bajo).getByLabelText('Volumen'), { target: { value: 'UUID-1' } });
    fireEvent.change(within(bajo).getByLabelText('Volumen'), { target: { value: '  ' } });
    fireEvent.click(screen.getByText('Guardar avisos'));
    await screen.findByText(/Guardado/);
    expect(puts[0].reglas[0].volumen).toBeNull();
  });

  it('con reglas de una versión más nueva no deja guardar', async () => {
    servidor(conDefecto('version_futura'));
    render(<ReglasEditor />);
    expect(await screen.findByText(/versión más nueva/)).toBeTruthy();
    expect((screen.getByText('Guardar avisos') as HTMLButtonElement).disabled).toBe(true);
  });

  it('avisa si el fichero estaba roto', async () => {
    servidor(conDefecto('corrupto'));
    render(<ReglasEditor />);
    expect(await screen.findByText(/no se pudo leer/)).toBeTruthy();
  });
});

describe('Settings', () => {
  it('tiene la sección de avisos con su ancla', async () => {
    servidor({ status: 404 });
    const { container } = render(<Settings />);
    const seccion = container.querySelector('#avisos');
    expect(seccion).toBeTruthy();
    expect(seccion!.textContent).toContain('Avisos de la app de la barra');
    expect(await within(seccion as HTMLElement).findByText(sinApp())).toBeTruthy();
  });
});

describe('ReglasEditor in English', () => {
  it('labels the rules in English and saves the same fields', async () => {
    ponerIdiomaNavegador('en-US');
    const puts = servidor(conDefecto());
    render(<ReglasEditor />);
    const bajo = await screen.findByRole('group', { name: 'Rule libre-bajo' });
    expect(within(bajo).getByRole('option', { name: 'Free space below' })).toBeTruthy();
    fireEvent.change(within(bajo).getByLabelText('Threshold'), { target: { value: '35' } });
    fireEvent.click(screen.getByText('Save alerts'));
    expect(await screen.findByText(/^Saved\./)).toBeTruthy();
    expect(puts).toHaveLength(1);
    expect(puts[0].reglas.find((r: { id: string }) => r.id === 'libre-bajo').umbral).toBe(35);
  });

  it('names the battery rule in English', async () => {
    ponerIdiomaNavegador('en-US');
    servidor(conDefecto());
    render(<ReglasEditor />);
    const baja = await screen.findByRole('group', { name: 'Rule bateria-baja' });
    expect(within(baja).getByRole('option', { name: 'Battery below' })).toBeTruthy();
    expect(within(baja).getByText(/while it discharges/)).toBeTruthy();
  });

  it('says where the alerts come from without the app', async () => {
    ponerIdiomaNavegador('en-US');
    servidor({ status: 404 });
    render(<ReglasEditor />);
    expect(await screen.findByText(/used by the menu-bar app/)).toBeTruthy();
  });
});
