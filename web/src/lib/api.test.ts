/**
 * Qué hace `request()` cuando el API deja de responder.
 *
 * Son dos fallos distintos y hasta ahora solo uno estaba cubierto:
 *
 * - **401**: hay servidor, pero rechaza el token. Ya avisaba.
 * - **Sin conexión**: no hay servidor. `fetch` rechaza antes de que exista
 *   ninguna respuesta que mirar, así que se colaba por debajo de todas las
 *   ramas: la pestaña llenaba la consola de ERR_CONNECTION_REFUSED y la
 *   página parecía colgada, sin decir nada.
 *
 * El segundo caso pasa de forma rutinaria: la app de bandeja arranca este
 * servidor y lo mata al salir, dejando las pestañas abiertas apuntando a un
 * puerto muerto.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { api, SERVER_DOWN_EVENT, TIEMPO_MAXIMO_MS } from './api';
import { AUTH_INVALID_EVENT } from './auth';

function espiarEvento(nombre: string) {
  const espia = vi.fn();
  window.addEventListener(nombre, espia);
  return { espia, quitar: () => window.removeEventListener(nombre, espia) };
}

describe('request cuando el API no responde', () => {
  beforeEach(() => {
    vi.resetModules();
    sessionStorage.clear();
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  // Va el primero a propósito: el aviso de servidor caído se deduplica por
  // carga de página, así que si este test corriera después, el "no se avisó"
  // pasaría por el deduplicado en vez de por la lógica.
  it('un 401 sigue avisando de token inválido, no de servidor caído', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({ status: 401, ok: false, text: async () => '' }),
    );
    const { espia: espiaAuth, quitar: q1 } = espiarEvento(AUTH_INVALID_EVENT);
    const { espia: espiaCaido, quitar: q2 } = espiarEvento(SERVER_DOWN_EVENT);
    try {
      await expect(api.createTerminal()).rejects.toThrow(/401/);
      expect(espiaAuth).toHaveBeenCalled();
      expect(espiaCaido).not.toHaveBeenCalled();
    } finally {
      q1();
      q2();
    }
  });

  it('avisa de que el servidor no está cuando fetch ni siquiera conecta', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockRejectedValue(new TypeError('Failed to fetch')),
    );
    const { espia, quitar } = espiarEvento(SERVER_DOWN_EVENT);
    try {
      await expect(api.createTerminal()).rejects.toThrow(
        /No se pudo conectar con el servidor/,
      );
      expect(espia).toHaveBeenCalled();
    } finally {
      quitar();
    }
  });

  it('no confunde un servidor caído con un token caducado', async () => {
    // Decir "sesión caducada" cuando no hay nadie escuchando manda al usuario
    // a buscar el problema donde no está.
    vi.stubGlobal(
      'fetch',
      vi.fn().mockRejectedValue(new TypeError('Failed to fetch')),
    );
    const { espia: espiaAuth, quitar } = espiarEvento(AUTH_INVALID_EVENT);
    try {
      await expect(api.createTerminal()).rejects.toThrow();
      expect(espiaAuth).not.toHaveBeenCalled();
    } finally {
      quitar();
    }
  });

  // Un servidor que acepta la conexión y no contesta (ocupado con un
  // análisis, colgado) dejaba cada `await api.x()` esperando para siempre:
  // la página no avisaba de nada. Ahora cada petición tiene un límite.
  it('una petición que no recibe respuesta expira con un error claro', async () => {
    vi.useFakeTimers();
    try {
      const fetch = vi.fn((_url: string, init?: RequestInit) => new Promise((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
      }));
      vi.stubGlobal('fetch', fetch);
      const { espia: espiaCaido, quitar } = espiarEvento(SERVER_DOWN_EVENT);
      try {
        const promesa = api.getSystemInfo();
        const comprobacion = expect(promesa).rejects.toThrow(/no respondió en 30 s/);
        await vi.advanceTimersByTimeAsync(TIEMPO_MAXIMO_MS);
        await comprobacion;
        // Busy is not down: the "server is gone" banner stays for refused connections.
        expect(espiaCaido).not.toHaveBeenCalled();
      } finally {
        quitar();
      }
    } finally {
      vi.useRealTimers();
    }
  });

  it('el límite no corta una respuesta que llega a tiempo, y se puede ampliar por llamada', async () => {
    vi.useFakeTimers();
    try {
      let senal: AbortSignal | undefined;
      vi.stubGlobal('fetch', vi.fn(async (_url: string, init?: RequestInit) => {
        senal = init?.signal ?? undefined;
        return { ok: true, status: 200, json: async () => ({ ok: 1 }) };
      }));
      await expect(api.getSystemInfo()).resolves.toEqual({ ok: 1 });
      await vi.advanceTimersByTimeAsync(TIEMPO_MAXIMO_MS * 2);
      expect(senal?.aborted).toBe(false);

      // Deleting on the server can take minutes: that call waits longer.
      let rechazada = false;
      vi.stubGlobal('fetch', vi.fn((_url: string, init?: RequestInit) => new Promise((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
      })));
      const borrado = api.executeCleanup(['/x']).catch(() => { rechazada = true; });
      await vi.advanceTimersByTimeAsync(TIEMPO_MAXIMO_MS);
      expect(rechazada).toBe(false);
      await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
      await borrado;
      expect(rechazada).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});
