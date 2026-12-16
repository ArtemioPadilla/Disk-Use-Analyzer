import { useState, useEffect, useRef } from 'react';
import { api } from '../lib/api';
import { on, emit } from '../lib/events';
import { idioma, t } from '../lib/i18n';

export default function ProgressBar() {
  const [active, setActive] = useState(false);
  const [progress, setProgress] = useState(0);
  const [message, setMessage] = useState('');
  const [filesScanned, setFilesScanned] = useState(0);
  // Only ever read inside the ETA calculation below, never rendered directly
  // — a ref avoids a pointless extra re-render on every "analysis:started".
  const startTimeRef = useRef<number | null>(null);
  const [eta, setEta] = useState<string>('');
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    const offs = [
      on('analysis:started', (data: any) => {
        setActive(true);
        setProgress(0);
        setMessage(t('progreso.empezando'));
        setFilesScanned(0);
        startTimeRef.current = Date.now();
        setEta('');
        setSessionId(data.id || null);
        setCancelling(false);
      }),
      on('analysis:progress', (data: any) => {
        if (data.progress !== undefined) {
          setProgress(data.progress);
          // Calculate ETA once we have enough progress data
          if (data.progress > 5 && startTimeRef.current) {
            const elapsed = (Date.now() - startTimeRef.current) / 1000;
            const rate = data.progress / elapsed;
            const remaining = (100 - data.progress) / rate;
            if (remaining < 60) setEta(t('progreso.segundos', { n: Math.ceil(remaining) }));
            else if (remaining < 3600) setEta(t('progreso.minutos', { n: Math.ceil(remaining / 60) }));
            else setEta(t('progreso.horas', { n: (remaining / 3600).toFixed(1) }));
          }
        }
        if (data.current_path) setMessage(data.current_path);
        if (data.files_scanned) setFilesScanned(data.files_scanned);
      }),
      on('analysis:completed', () => {
        setProgress(100);
        setMessage(t('progreso.completo'));
        setEta('');
        setTimeout(() => setActive(false), 2000);
      }),
      on('analysis:error', () => {
        setMessage(t('progreso.fallo'));
        setEta('');
        setTimeout(() => setActive(false), 3000);
      }),
      on('analysis:cancelled', () => {
        setMessage(t('progreso.cancelado'));
        setProgress(0);
        setTimeout(() => setActive(false), 2000);
      }),
    ];
    return () => offs.forEach(off => off());
  }, []);

  const handleCancel = async () => {
    if (!sessionId || cancelling) return;
    setCancelling(true);
    try {
      await api.cancelAnalysis(sessionId);
      emit('analysis:cancelled', { id: sessionId });
    } catch (e) {
      console.error('Cancel failed:', e);
      setCancelling(false);
    }
  };

  if (!active) return null;

  return (
    <div style={{
      background: 'var(--card-bg)', borderBottom: '1px solid var(--border)',
      padding: '0.5rem 1.5rem', flexShrink: 0,
    }}>
      {/* Progress bar track */}
      <div style={{
        height: 6, background: 'var(--border)', borderRadius: 3,
        overflow: 'hidden', marginBottom: '0.4rem',
      }}>
        <div style={{
          height: '100%', borderRadius: 3,
          width: `${Math.max(progress, 2)}%`,
          background: progress >= 100
            ? 'var(--success)'
            : 'linear-gradient(90deg, var(--primary), var(--secondary))',
          transition: 'width 0.3s ease',
        }} />
      </div>
      {/* Info line */}
      <div style={{
        display: 'flex', justifyContent: 'space-between',
        fontSize: '0.75rem', color: 'var(--text-muted)',
      }}>
        <span style={{
          overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
          maxWidth: '60%',
        }}>
          {message}
        </span>
        <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
          {progress < 100 && (
            <button onClick={handleCancel} disabled={cancelling}
              style={{
                background: 'none', border: '1px solid var(--danger)', color: 'var(--danger)',
                padding: '0.15rem 0.5rem', borderRadius: '4px', fontSize: '0.7rem',
                cursor: cancelling ? 'default' : 'pointer', opacity: cancelling ? 0.5 : 1,
              }}>
              {cancelling ? t('progreso.cancelando') : t('comun.cancelar')}
            </button>
          )}
          <span>
            {t('progreso.archivos', { pct: progress.toFixed(0), n: filesScanned.toLocaleString(idioma()) })}{eta && ` \u00b7 ${eta}`}
          </span>
        </div>
      </div>
    </div>
  );
}
