import { useEffect, useState, type CSSProperties } from 'react';
import {
  getReglasBandeja,
  putReglasBandeja,
  type MetricaRegla,
  type MetricaSimple,
  type ReglaAviso,
  type ReglasBandeja,
} from '../lib/api';
import { t, type Clave } from '../lib/i18n';

// Edits the menu-bar app's alert rules (B4). The app rereads the file when it
// changes, so a saved rule applies without restarting it. Rules only warn:
// this editor has nothing to run and sends nothing but the rule fields.

export const sinApp = () => t('reglas.sinApp');

type ClaveMetrica = MetricaSimple | 'crecimiento';

interface InfoMetrica {
  etiqueta: Clave;
  /** Shown as is, except 'dias', which is translated. */
  unidad: 'GB' | '%' | '' | 'dias';
  /** Threshold for a newly chosen metric. */
  umbral: number;
  histeresis: number;
  porVolumen: boolean;
  /** A line under the threshold saying when the rule can speak. */
  nota?: Clave;
}

const METRICAS: Record<ClaveMetrica, InfoMetrica> = {
  libre_gb_menor_que: { etiqueta: 'reglas.m.libre', unidad: 'GB', umbral: 20, histeresis: 2, porVolumen: true },
  usado_pct_mayor_que: { etiqueta: 'reglas.m.usado', unidad: '%', umbral: 90, histeresis: 2, porVolumen: true },
  swap_gb_mayor_que: { etiqueta: 'reglas.m.swap', unidad: 'GB', umbral: 10, histeresis: 2, porVolumen: false },
  presion_al_menos: { etiqueta: 'reglas.m.presion', unidad: '', umbral: 2, histeresis: 0, porVolumen: false },
  salud_disco: { etiqueta: 'reglas.m.salud', unidad: '', umbral: 0, histeresis: 0, porVolumen: false },
  crecimiento: { etiqueta: 'reglas.m.crecimiento', unidad: 'GB', umbral: 5, histeresis: 1, porVolumen: false },
  lleno_en_dias_menor_que: { etiqueta: 'reglas.m.lleno', unidad: 'dias', umbral: 7, histeresis: 1, porVolumen: false },
  bateria_pct_menor_que: {
    etiqueta: 'reglas.m.bateria', unidad: '%', umbral: 20, histeresis: 5, porVolumen: false, nota: 'reglas.notaBateria',
  },
};

function clave(m: MetricaRegla): ClaveMetrica {
  return typeof m === 'string' ? m : 'crecimiento';
}

function nuevaMetrica(c: ClaveMetrica): MetricaRegla {
  return c === 'crecimiento' ? { crecimiento: { minutos: 10 } } : c;
}

function idLibre(reglas: ReglaAviso[]): string {
  const usados = new Set(reglas.map(r => r.id));
  let n = reglas.length + 1;
  while (usados.has(`regla-${n}`)) n++;
  return `regla-${n}`;
}

const entrada: CSSProperties = {
  padding: '0.3rem 0.5rem', borderRadius: '6px', border: '1px solid var(--border)',
  background: 'var(--card-bg)', color: 'var(--text)', fontSize: '0.85rem',
};
const numero: CSSProperties = { ...entrada, width: '5.5rem' };
const fila: CSSProperties = { display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '0.5rem' };
const pista: CSSProperties = { fontSize: '0.75rem', color: 'var(--text-muted)' };

export default function ReglasEditor() {
  const [datos, setDatos] = useState<ReglasBandeja | null | undefined>(undefined);
  const [reglas, setReglas] = useState<ReglaAviso[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [guardado, setGuardado] = useState(false);
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    getReglasBandeja()
      .then(d => {
        setDatos(d);
        if (d) setReglas(d.reglas);
      })
      .catch(e => setError((e as Error).message));
  }, []);

  if (error && datos === undefined) {
    return <p role="alert" style={{ color: 'var(--danger)', fontSize: '0.85rem' }}>{error}</p>;
  }
  if (datos === undefined) return <p style={pista}>{t('reglas.cargando')}</p>;
  if (datos === null) return <p style={{ fontSize: '0.85rem', color: 'var(--text-muted)' }}>{sinApp()}</p>;

  const futura = datos.estado === 'version_futura';

  const cambiar = (i: number, cambio: Partial<ReglaAviso>) => {
    setGuardado(false);
    setReglas(prev => prev.map((r, j) => (j === i ? { ...r, ...cambio } : r)));
  };

  const elegirMetrica = (i: number, c: ClaveMetrica) => {
    const info = METRICAS[c];
    const r = reglas[i];
    cambiar(i, {
      metrica: nuevaMetrica(c),
      umbral: info.umbral,
      histeresis: info.histeresis,
      volumen: info.porVolumen ? r.volumen : null,
    });
  };

  const anadir = () => {
    setGuardado(false);
    setReglas(prev => [...prev, {
      id: idLibre(prev), metrica: 'libre_gb_menor_que', volumen: null, umbral: 30,
      histeresis: 2, durante_s: 0, tipo: 'notificacion', critica: false, activa: true,
    }]);
  };

  const guardar = async () => {
    setGuardando(true);
    setError(null);
    try {
      const d = await putReglasBandeja(reglas);
      setDatos(d);
      setReglas(d.reglas);
      setGuardado(true);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setGuardando(false);
    }
  };

  return (
    <div>
      <p style={{ ...pista, marginBottom: '0.75rem' }}>
        {t('reglas.soloAvisan')}
      </p>
      {datos.estado === 'corrupto' && (
        <p role="status" style={{ color: 'var(--warning)', fontSize: '0.85rem', marginBottom: '0.75rem' }}>
          {t('reglas.corrupto')}
        </p>
      )}
      {futura && (
        <p role="status" style={{ color: 'var(--warning)', fontSize: '0.85rem', marginBottom: '0.75rem' }}>
          {t('reglas.futura')}
        </p>
      )}

      {reglas.length === 0 && <p style={pista}>{t('reglas.sinReglas')}</p>}

      {reglas.map((r, i) => {
        const c = clave(r.metrica);
        const info = METRICAS[c];
        const nombre = t('reglas.regla', { id: r.id });
        return (
          <fieldset
            key={i}
            aria-label={nombre}
            disabled={futura}
            style={{ border: '1px solid var(--border)', borderRadius: '8px', padding: '0.6rem 0.75rem', marginBottom: '0.6rem', display: 'grid', gap: '0.45rem', opacity: r.activa ? 1 : 0.6 }}
          >
            <div style={fila}>
              <label style={{ ...fila, fontWeight: 600 }}>
                <input type="checkbox" checked={r.activa} onChange={e => cambiar(i, { activa: e.target.checked })} />
                {t('reglas.activa')}
              </label>
              <code style={{ ...pista, marginLeft: 'auto' }}>{r.id}</code>
              <button type="button" className="btn btn-ghost" onClick={() => { setGuardado(false); setReglas(prev => prev.filter((_, j) => j !== i)); }}>
                {t('reglas.quitar')}
              </button>
            </div>

            <div style={fila}>
              <select aria-label={t('reglas.queVigila')} value={c} style={entrada} onChange={e => elegirMetrica(i, e.target.value as ClaveMetrica)}>
                {(Object.keys(METRICAS) as ClaveMetrica[]).map(k => (
                  <option key={k} value={k}>{t(METRICAS[k].etiqueta)}</option>
                ))}
              </select>
              {c === 'presion_al_menos' ? (
                <select aria-label={t('reglas.umbral')} value={r.umbral} style={entrada} onChange={e => cambiar(i, { umbral: Number(e.target.value) })}>
                  <option value={1}>{t('reglas.alta')}</option>
                  <option value={2}>{t('reglas.critica')}</option>
                </select>
              ) : c !== 'salud_disco' && (
                <>
                  <input aria-label={t('reglas.umbral')} type="number" min={0} step="any" value={r.umbral} style={numero}
                    onChange={e => cambiar(i, { umbral: Number(e.target.value) })} />
                  <span style={pista}>{info.unidad === 'dias' ? t('reglas.dias') : info.unidad}</span>
                </>
              )}
              {typeof r.metrica !== 'string' && (
                <>
                  <span style={pista}>{t('reglas.en')}</span>
                  <input aria-label={t('reglas.minutos')} type="number" min={1} max={1440} step={1} value={r.metrica.crecimiento.minutos} style={numero}
                    onChange={e => cambiar(i, { metrica: { crecimiento: { minutos: Math.round(Number(e.target.value)) } } })} />
                  <span style={pista}>min</span>
                </>
              )}
            </div>

            {info.nota && <p style={{ ...pista, margin: 0 }}>{t(info.nota)}</p>}

            {info.porVolumen && (
              <div style={fila}>
                <label style={fila}>
                  <span style={pista}>{t('reglas.volumen')}</span>
                  <input aria-label={t('reglas.volumen')} type="text" value={r.volumen ?? ''} placeholder={t('reglas.discoPrincipal')} style={{ ...entrada, flex: 1 }}
                    onChange={e => cambiar(i, { volumen: e.target.value.trim() === '' ? null : e.target.value })} />
                </label>
              </div>
            )}

            <div style={fila}>
              {c !== 'salud_disco' && (
                <label style={fila}>
                  <span style={pista}>{t('reglas.margen')}</span>
                  <input aria-label={t('reglas.histeresis')} type="number" min={0} step="any" value={r.histeresis} style={numero}
                    onChange={e => cambiar(i, { histeresis: Number(e.target.value) })} />
                </label>
              )}
              <label style={fila}>
                <span style={pista}>{t('reglas.durante')}</span>
                <input aria-label={t('reglas.segundos')} type="number" min={0} max={86400} step={1} value={r.durante_s} style={numero}
                  onChange={e => cambiar(i, { durante_s: Math.max(0, Math.round(Number(e.target.value))) })} />
                <span style={pista}>s</span>
              </label>
            </div>

            <div style={fila}>
              <label style={fila}>
                <input type="checkbox" checked={r.critica}
                  onChange={e => cambiar(i, e.target.checked
                    ? { critica: true }
                    // A dialog is only for critical rules.
                    : { critica: false, tipo: 'notificacion' })} />
                {t('reglas.esCritica')}
              </label>
              <select aria-label={t('reglas.comoAvisa')} value={r.tipo} style={entrada}
                onChange={e => cambiar(i, { tipo: e.target.value as ReglaAviso['tipo'] })}>
                <option value="notificacion">{t('reglas.notificacion')}</option>
                <option value="dialogo" disabled={!r.critica}>{t('reglas.dialogo')}</option>
              </select>
            </div>
          </fieldset>
        );
      })}

      <div style={{ ...fila, marginTop: '0.5rem' }}>
        <button type="button" className="btn btn-ghost" onClick={anadir} disabled={futura}>{t('reglas.anadir')}</button>
        <button type="button" className="btn btn-primary" onClick={guardar} disabled={futura || guardando}>
          {guardando ? t('reglas.guardando') : t('reglas.guardar')}
        </button>
        {guardado && <span role="status" style={{ color: 'var(--success)', fontSize: '0.85rem' }}>{t('reglas.guardado')}</span>}
      </div>
      {error && <p role="alert" style={{ color: 'var(--danger)', fontSize: '0.85rem', marginTop: '0.5rem' }}>{error}</p>}
    </div>
  );
}
