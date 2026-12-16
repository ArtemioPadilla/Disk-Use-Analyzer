import { useState, useEffect } from 'react';
import { api, type AnalysisSession } from '../lib/api';
import { emit } from '../lib/events';
import { formatBytes } from '../lib/format';
import { idioma, t, type Clave } from '../lib/i18n';
import { recuperable } from '../lib/limpieza';

const ESTADOS = ['completed', 'running', 'error', 'cancelled', 'interrupted'];

export default function SessionList() {
  const [sessions, setSessions] = useState<AnalysisSession[]>([]);
  const [loading, setLoading] = useState(true);
  const [comparing, setComparing] = useState<string[]>([]);
  const [comparison, setComparison] = useState<any>(null);

  useEffect(() => {
    api.getSessions()
      .then(({ sessions: list }) => {
        setSessions(list.sort((a, b) => new Date(b.started_at).getTime() - new Date(a.started_at).getTime()));
      })
      .catch(console.error)
      .finally(() => setLoading(false));
  }, []);

  const loadSession = (id: string) => {
    // A full page navigation remounts every island, so an event dispatched
    // here would die with this page before the dashboard could receive it.
    // Pass the id in the URL instead — HeroScan reads it on mount and fetches
    // that specific session.
    window.location.href = `/?session=${encodeURIComponent(id)}`;
  };

  const runComparison = async () => {
    try {
      const [r1, r2] = await Promise.all(comparing.map(id => api.getResults(id)));
      const s1 = r1.results?.[0]?.report?.summary;
      const s2 = r2.results?.[0]?.report?.summary;
      if (s1 && s2) {
        // What each analysis offered to free, not the engine's recoverable_space.
        const rec1 = recuperable(r1) ?? 0;
        const rec2 = recuperable(r2) ?? 0;
        setComparison({
          session1: comparing[0],
          session2: comparing[1],
          s1, s2, rec1, rec2,
          sizeDelta: s2.total_size - s1.total_size,
          filesDelta: s2.files_scanned - s1.files_scanned,
          recoverableDelta: rec2 - rec1,
        });
      }
    } catch (e) {
      alert(t('sesiones.sinComparar'));
    }
  };

  const statusColors: Record<string, string> = { completed: '#10b981', running: '#6366f1', error: '#ef4444' };

  if (loading) return <div style={{ textAlign: 'center', padding: '2rem', color: 'var(--text-muted)' }}>{t('sesiones.cargando')}</div>;

  if (sessions.length === 0) {
    return (
      <div className="card" style={{ textAlign: 'center', padding: '3rem', color: 'var(--text-muted)' }}>
        <div style={{ fontSize: '2.5rem', marginBottom: '0.75rem' }}>🕘</div>
        <div style={{ marginBottom: '0.5rem', fontWeight: 500 }}>{t('sesiones.vacio')}</div>
        <p style={{ fontSize: '0.85rem', marginBottom: '1.5rem' }}>{t('comun.empezar')}</p>
        <button className="btn btn-primary" onClick={() => emit('analysis:new')}>
          {t('comun.nuevoAnalisis')}
        </button>
      </div>
    );
  }

  return (
    <div>
      {comparing.length === 2 && (
        <div style={{ marginBottom: '1rem' }}>
          <button className="btn btn-primary" onClick={runComparison}>{t('sesiones.comparar')}</button>
        </div>
      )}

      {comparison && (
        <div className="card" style={{ marginBottom: '1rem', background: 'var(--page-bg)' }}>
          <h3 style={{ marginBottom: '0.75rem' }}>{t('sesiones.comparacion')}</h3>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: '0.5rem', fontSize: '0.85rem' }}>
            <div></div>
            <div style={{ fontWeight: 600, textAlign: 'center' }}>{t('sesiones.antes')}</div>
            <div style={{ fontWeight: 600, textAlign: 'center' }}>{t('sesiones.despues')}</div>

            <div style={{ color: 'var(--text-muted)' }}>{t('sesiones.tamanoTotal')}</div>
            <div style={{ textAlign: 'center' }}>{formatBytes(comparison.s1.total_size)}</div>
            <div style={{ textAlign: 'center' }}>
              {formatBytes(comparison.s2.total_size)}
              <span style={{ color: comparison.sizeDelta > 0 ? 'var(--danger)' : 'var(--success)', marginLeft: '0.25rem', fontSize: '0.75rem' }}>
                {comparison.sizeDelta > 0 ? '\u2191' : '\u2193'}{formatBytes(Math.abs(comparison.sizeDelta))}
              </span>
            </div>

            <div style={{ color: 'var(--text-muted)' }}>{t('sesiones.analizados')}</div>
            <div style={{ textAlign: 'center' }}>{comparison.s1.files_scanned.toLocaleString(idioma())}</div>
            <div style={{ textAlign: 'center' }}>{comparison.s2.files_scanned.toLocaleString(idioma())}</div>

            <div style={{ color: 'var(--text-muted)' }}>{t('sesiones.recuperable')}</div>
            <div style={{ textAlign: 'center' }}>{formatBytes(comparison.rec1)}</div>
            <div style={{ textAlign: 'center' }}>
              {formatBytes(comparison.rec2)}
              <span style={{ color: comparison.recoverableDelta > 0 ? 'var(--warning)' : 'var(--success)', marginLeft: '0.25rem', fontSize: '0.75rem' }}>
                {comparison.recoverableDelta > 0 ? '\u2191' : '\u2193'}{formatBytes(Math.abs(comparison.recoverableDelta))}
              </span>
            </div>

            <div style={{ color: 'var(--text-muted)' }}>{t('sesiones.cache')}</div>
            <div style={{ textAlign: 'center' }}>{formatBytes(comparison.s1.cache_size)}</div>
            <div style={{ textAlign: 'center' }}>{formatBytes(comparison.s2.cache_size)}</div>
          </div>
        </div>
      )}

      {sessions.map(session => (
        <div key={session.id} className="card" style={{ marginBottom: '0.5rem', display: 'flex', alignItems: 'center', gap: '1rem' }}>
          {session.status === 'completed' && (
            <input type="checkbox" checked={comparing.includes(session.id)}
              onChange={() => {
                setComparing(prev => {
                  if (prev.includes(session.id)) return prev.filter(id => id !== session.id);
                  if (prev.length >= 2) return [prev[1], session.id];
                  return [...prev, session.id];
                });
              }}
              style={{ marginRight: '0.5rem' }}
            />
          )}
          <div style={{ flex: 1 }}>
            <div style={{ fontWeight: 600, fontSize: '0.9rem', marginBottom: '0.25rem' }}>{session.paths?.join(', ') || session.id}</div>
            <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
              {new Date(session.started_at).toLocaleString(idioma())}
              {session.completed_at && t('sesiones.terminado', { fecha: new Date(session.completed_at).toLocaleString(idioma()) })}
            </div>
            {session.disk_used && (
              <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>
                {t('sesiones.disco', { cifra: formatBytes(session.disk_used) })}
                {session.disk_total && t('sesiones.deTotal', { cifra: formatBytes(session.disk_total) })}
              </div>
            )}
          </div>
          <span style={{
            fontSize: '0.7rem', padding: '0.15rem 0.5rem', borderRadius: '4px',
            background: (statusColors[session.status] || '#6b7280') + '20',
            color: statusColors[session.status] || '#6b7280',
          }}>{ESTADOS.includes(session.status) ? t(`sesiones.estado.${session.status}` as Clave) : session.status}</span>
          {session.status === 'completed' && (
            <button className="btn btn-ghost" onClick={() => loadSession(session.id)} style={{ fontSize: '0.8rem' }}>{t('sesiones.cargar')}</button>
          )}
        </div>
      ))}
    </div>
  );
}
