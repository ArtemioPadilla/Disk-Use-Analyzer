import { useState, useEffect } from 'react';
import { on } from '../lib/events';
import { type SessionResults } from '../lib/api';
import { formatBytes } from '../lib/format';
import { pedirLimpieza, planDe, type Accion } from '../lib/limpieza';
import { t } from '../lib/i18n';

interface DockerStats {
  images: { count: number; size: number };
  containers: { count: number; stopped: number; size: number };
  volumes: { count: number; size: number };
  buildCache?: { size: number };
  total_space?: number;
  reclaimable?: number;
}

// Never `--volumes`: volumes hold containers' data (databases…), which do
// not come back by re-downloading anything. This is the same command the
// analysis recommends; the panel used to run a stronger one of its own.
const PRUNE_COMMAND = 'docker system prune -a -f';

export default function DockerPanel() {
  const [docker, setDocker] = useState<DockerStats | null>(null);
  const [accion, setAccion] = useState<Accion | null>(null);

  useEffect(() => {
    const off = on('analysis:completed', (data: SessionResults) => {
      const dockerData = data.results?.[0]?.report?.docker;
      if (dockerData && Object.keys(dockerData).length > 0) {
        setDocker(dockerData as DockerStats);
      }
      const plan = planDe((data.results || []).flatMap(r => r.report?.recommendations || []));
      setAccion(plan.acciones.find(a => a.clave === 'docker') ?? null);
    });
    return off;
  }, []);

  const pruneDocker = () => {
    const a: Accion = accion ?? {
      clave: 'docker',
      titulo: 'Docker',
      detalle: t('docker.detalle'),
      consecuencia: 'redescarga',
      estimado: docker?.reclaimable || 0,
      command: PRUNE_COMMAND,
    };
    pedirLimpieza({ acciones: [a], marcadas: [a.clave] });
  };

  if (!docker) return null;

  const totalSpace = docker.total_space ||
    (docker.images?.size || 0) + (docker.containers?.size || 0) +
    (docker.volumes?.size || 0) + (docker.buildCache?.size || 0);

  if (totalSpace === 0) return null;

  const items = [
    { icon: '🖼️', label: t('docker.imagenes'), count: docker.images?.count || 0, size: docker.images?.size || 0, extra: undefined as string | undefined },
    { icon: '📦', label: t('docker.contenedores'), count: docker.containers?.count || 0, size: docker.containers?.size || 0, extra: docker.containers?.stopped ? t('docker.parados', { n: docker.containers.stopped }) : undefined },
    { icon: '💾', label: t('docker.volumenes'), count: docker.volumes?.count || 0, size: docker.volumes?.size || 0, extra: undefined as string | undefined },
  ];
  if (docker.buildCache?.size) {
    items.push({ icon: '🔨', label: t('docker.cacheBuild'), count: 0, size: docker.buildCache.size, extra: undefined });
  }

  return (
    <div className="card" style={{ marginBottom: '1rem' }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '0.75rem' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
          <span style={{ fontSize: '1.2rem' }}>🐳</span>
          <span style={{ fontWeight: 600 }}>Docker</span>
          <span style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>{formatBytes(totalSpace)}</span>
        </div>
        <button className="btn btn-primary" onClick={pruneDocker}
          style={{ fontSize: '0.75rem', padding: '0.35rem 0.75rem' }}>
          {t('docker.limpiar')}
        </button>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(140px, 1fr))', gap: '0.5rem' }}>
        {items.filter(i => i.size > 0 || i.count > 0).map((item, idx) => (
          <div key={idx} style={{
            background: 'var(--page-bg)', borderRadius: '8px', padding: '0.6rem',
          }}>
            <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)', marginBottom: '0.25rem' }}>
              {item.icon} {item.label}
            </div>
            <div style={{ fontWeight: 600, fontSize: '0.95rem' }}>{formatBytes(item.size)}</div>
            <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>
              {item.count > 0 ? t('docker.elementos', { n: item.count }) : ''}
              {item.extra ? ` · ${item.extra}` : ''}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
