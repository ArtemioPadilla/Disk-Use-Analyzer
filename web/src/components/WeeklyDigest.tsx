import { useState, useEffect } from 'react';
import { formatBytes } from '../lib/format';
import { authHeaders, notifyAuthInvalid } from '../lib/auth';
import { t } from '../lib/i18n';

interface Digest {
  generated_at: string;
  scans_this_week: number;
  total_scans: number;
  disk: { used: number; total: number; free: number; percent: number };
  growth: { bytes: number; direction: string; days_until_full: number | null };
  agents_log: string[];
}

export default function WeeklyDigest() {
  const [digest, setDigest] = useState<Digest | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    fetch('/api/digest', { headers: authHeaders() })
      .then(r => {
        if (r.status === 401) {
          notifyAuthInvalid();
          throw new Error('Unauthorized');
        }
        if (!r.ok) throw new Error(`Digest request failed: ${r.status}`);
        return r.json();
      })
      .then(setDigest)
      .catch(console.error)
      .finally(() => setLoading(false));
  }, []);

  if (loading) return <div style={{ textAlign: 'center', padding: '2rem', color: 'var(--text-muted)' }}>{t('resumenSemanal.cargando')}</div>;
  if (!digest) return <div className="card" style={{ textAlign: 'center', padding: '2rem', color: 'var(--text-muted)' }}>{t('resumenSemanal.sinResumen')}</div>;

  const growing = digest.growth.direction === 'up';
  const shrinking = digest.growth.direction === 'down';

  return (
    <div style={{ maxWidth: 600, margin: '0 auto' }}>
      {/* Header */}
      <div style={{
        background: 'linear-gradient(135deg, var(--primary), var(--secondary))',
        color: 'white', borderRadius: '12px', padding: '1.5rem', marginBottom: '1rem',
        textAlign: 'center',
      }}>
        <div style={{ fontSize: '0.8rem', opacity: 0.8, marginBottom: '0.5rem' }}>{t('resumenSemanal.titulo')}</div>
        <div style={{ fontSize: '1.8rem', fontWeight: 700 }}>{t('resumenSemanal.usado', { pct: digest.disk.percent })}</div>
        <div style={{ fontSize: '0.9rem', opacity: 0.9 }}>
          {t('resumenSemanal.deTotal', { usado: formatBytes(digest.disk.used), total: formatBytes(digest.disk.total), libre: formatBytes(digest.disk.free) })}
        </div>
      </div>

      {/* Growth */}
      <div className="card" style={{ marginBottom: '0.75rem' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
          <span style={{ fontSize: '1.5rem' }}>{growing ? '\u{1F4C8}' : shrinking ? '\u{1F4C9}' : '\u27A1\uFE0F'}</span>
          <div>
            <div style={{ fontWeight: 600 }}>
              {growing && t('resumenSemanal.crecio', { cifra: formatBytes(digest.growth.bytes) })}
              {shrinking && t('resumenSemanal.encogio', { cifra: formatBytes(Math.abs(digest.growth.bytes)) })}
              {!growing && !shrinking && t('resumenSemanal.estable')}
            </div>
            {digest.growth.days_until_full && (
              <div style={{
                fontSize: '0.8rem',
                color: digest.growth.days_until_full < 30 ? 'var(--danger)' : digest.growth.days_until_full < 90 ? 'var(--warning)' : 'var(--text-muted)',
              }}>
                {t('resumenSemanal.lleno', { n: digest.growth.days_until_full })}
                {digest.growth.days_until_full < 30 && ' \u26A0\uFE0F'}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Activity */}
      <div className="card" style={{ marginBottom: '0.75rem' }}>
        <div style={{ fontWeight: 600, marginBottom: '0.5rem' }}>{t('resumenSemanal.actividad')}</div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0.5rem' }}>
          <div style={{ background: 'var(--page-bg)', borderRadius: '8px', padding: '0.6rem', textAlign: 'center' }}>
            <div style={{ fontSize: '1.2rem', fontWeight: 700, color: 'var(--primary)' }}>{digest.scans_this_week}</div>
            <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>{t('resumenSemanal.semana')}</div>
          </div>
          <div style={{ background: 'var(--page-bg)', borderRadius: '8px', padding: '0.6rem', textAlign: 'center' }}>
            <div style={{ fontSize: '1.2rem', fontWeight: 700 }}>{digest.total_scans}</div>
            <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>{t('resumenSemanal.total')}</div>
          </div>
        </div>
      </div>

      {/* Agent log */}
      {digest.agents_log.length > 0 && (
        <div className="card" style={{ marginBottom: '0.75rem' }}>
          <div style={{ fontWeight: 600, marginBottom: '0.5rem' }}>{t('resumenSemanal.agentes')}</div>
          <div style={{ maxHeight: 150, overflowY: 'auto', fontSize: '0.75rem', fontFamily: 'monospace', color: 'var(--text-muted)' }}>
            {digest.agents_log.map((line, i) => (
              <div key={i} style={{ padding: '0.15rem 0' }}>{line}</div>
            ))}
          </div>
        </div>
      )}

      {/* Recommendation */}
      <div className="card" style={{ background: 'var(--page-bg)', textAlign: 'center' }}>
        <div style={{ fontSize: '0.85rem', color: 'var(--text-muted)', marginBottom: '0.75rem' }}>
          {digest.disk.percent > 85
            ? t('resumenSemanal.lleno85')
            : t('resumenSemanal.sano')}
        </div>
        <a href="/cleanup" className="btn btn-primary" style={{ textDecoration: 'none' }}>
          {digest.disk.percent > 85 ? t('resumenSemanal.limpiar') : t('resumenSemanal.opciones')}
        </a>
      </div>
    </div>
  );
}
