import { useState, useEffect } from 'react';
import { api, type SystemInfo, type SessionResults } from '../lib/api';
import { formatBytes } from '../lib/format';
import { on } from '../lib/events';
import { idioma, t } from '../lib/i18n';
import { recuperable } from '../lib/limpieza';
import type { LimpiezaCompletada } from '../hooks/useCleanupRunner';

export default function StatsCards() {
  const [sysInfo, setSysInfo] = useState<SystemInfo | null>(null);
  const [results, setResults] = useState<SessionResults | null>(null);
  const [delta, setDelta] = useState<{ freed: number; show: boolean }>({ freed: 0, show: false });

  useEffect(() => {
    api.getSystemInfo().then(setSysInfo).catch(console.error);
    const off = on('analysis:completed', (data: SessionResults) => setResults(data));
    const offCleanup = on('cleanup:completed', (data: LimpiezaCompletada) => {
      // Measured on disk; null (not measured) shows nothing.
      const freed = data.space || 0;
      setDelta({ freed, show: true });
      // Re-fetch after a brief delay so the animation is visible
      setTimeout(() => {
        api.getSystemInfo().then(setSysInfo).catch(console.error);
      }, 500);
      // Hide delta after 5 seconds
      setTimeout(() => setDelta(prev => ({ ...prev, show: false })), 5000);
    });
    return () => { off(); offCleanup(); };
  }, []);

  const disk = sysInfo?.disk_usage;
  const summary = results?.results?.[0]?.report?.summary;
  // What the review sheet would offer, not the engine's recoverable_space.
  const total = recuperable(results);

  const cards = [
    {
      label: t('stats.discoUsado'),
      value: disk ? formatBytes(disk.used) : '—',
      sub: disk ? t('stats.deTotal', { total: formatBytes(disk.total), pct: ((disk.used / disk.total) * 100).toFixed(0) }) : '',
    },
    {
      label: t('stats.recuperable'),
      value: total !== null ? formatBytes(total) : '—',
      sub: summary ? t('stats.archivosGrandes', { n: summary.large_files_count }) : t('stats.haceFaltaAnalisis'),
      color: 'var(--success)',
    },
    {
      label: t('stats.analizados'),
      value: summary ? summary.files_scanned.toLocaleString(idioma()) : '—',
      sub: summary ? t('stats.cache', { cifra: formatBytes(summary.cache_size) }) : '',
    },
  ];

  return (
    <>
      <div style={{ display: 'flex', gap: '0.75rem', marginBottom: '1rem' }}>
        {cards.map((c, i) => (
          <div key={i} className="card" style={{ flex: 1 }}>
            <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)', marginBottom: '0.25rem' }}>{c.label}</div>
            <div style={{ fontWeight: 700, fontSize: '1.5rem', color: c.color }}>{c.value}</div>
            {c.sub && <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>{c.sub}</div>}
            {i === 0 && delta.show && delta.freed > 0 && (
              <div style={{
                color: 'var(--success)', fontSize: '0.85rem', fontWeight: 600,
                animation: 'fadeSlideUp 0.5s ease',
              }}>
                {t('stats.liberados', { cifra: formatBytes(delta.freed) })}
              </div>
            )}
          </div>
        ))}
      </div>
      <style>{`
        @keyframes fadeSlideUp {
          from { opacity: 0; transform: translateY(8px); }
          to { opacity: 1; transform: translateY(0); }
        }
      `}</style>
    </>
  );
}
