import { useEffect, useState } from 'react';
import { authHeaders } from '../lib/auth';
import { formatBytes } from '../lib/format';
import { pedirLimpieza, type Accion } from '../lib/limpieza';
import { t } from '../lib/i18n';

export interface Artefacto {
  id: string;
  titulo: string;
  ruta: string;
  space: number;
  dias: number | null;
  worktree: boolean;
  reproducible: boolean;
  ignorado: boolean;
  command: string;
}

/** Why an artifact is not offered, for the rows without a command. */
export function motivo(a: Artefacto): string {
  if (!a.ignorado) return t('proyectos.noIgnorado');
  if (!a.reproducible) return t('proyectos.noReproducible');
  return '';
}

export function accionDe(a: Artefacto): Accion {
  return {
    clave: a.id,
    titulo: a.titulo,
    detalle: t('proyectos.detalle', { ruta: a.ruta }),
    consecuencia: 'regenera',
    estimado: a.space,
    command: a.command,
  };
}

/** Everything goes through the review sheet: this page never runs a command. */
export default function ProyectosTabla() {
  const [lista, setLista] = useState<Artefacto[] | null>(null);
  const [error, setError] = useState(false);

  useEffect(() => {
    fetch('/api/proyectos', { headers: authHeaders() })
      .then(r => (r.ok ? r.json() : Promise.reject(r.status)))
      .then(d => setLista(d.proyectos))
      .catch(() => setError(true));
  }, []);

  if (error) return <p>{t('proyectos.error')}</p>;
  if (lista === null) return <p>{t('proyectos.midiendo')}</p>;
  if (lista.length === 0) return <p>{t('proyectos.vacio')}</p>;

  return (
    <table style={{ width: '100%', borderCollapse: 'collapse' }}>
      <thead>
        <tr>
          <th align="left">{t('proyectos.proyecto')}</th>
          <th align="right">{t('proyectos.tamano')}</th>
          <th align="right">{t('proyectos.sinTocar')}</th>
          <th />
        </tr>
      </thead>
      <tbody>
        {lista.map(a => (
          <tr key={a.id}>
            <td title={a.ruta}>
              {a.titulo}
              {a.worktree ? t('proyectos.worktree') : ''}
            </td>
            <td align="right">{formatBytes(a.space)}</td>
            <td align="right">{a.dias === null ? '—' : t('proyectos.dias', { n: a.dias })}</td>
            <td align="right">
              {a.command ? (
                <button onClick={() => {
                  const accion = accionDe(a);
                  pedirLimpieza({ acciones: [accion], marcadas: [accion.clave] });
                }}>{t('proyectos.limpiar')}</button>
              ) : (
                <span>{motivo(a)}</span>
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
