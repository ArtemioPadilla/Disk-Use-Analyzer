import { useState, useEffect } from 'react';
import { on } from '../lib/events';
import { t } from '../lib/i18n';

interface Task {
  id: string;
  label: string;
  status: 'running' | 'completed' | 'error';
  detail?: string;
}

export default function TaskList() {
  const [tasks, setTasks] = useState<Task[]>([]);

  useEffect(() => {
    const offs = [
      on('analysis:started', (session: any) => {
        setTasks(prev => [...prev, { id: session.id, label: t('tareas.analisisDe', { rutas: session.paths.join(', ') }), status: 'running' }]);
      }),
      on('analysis:progress', (data: any) => {
        setTasks(prev => prev.map(x =>
          x.status === 'running' && data.current_path
            ? { ...x, detail: `${data.progress ?? 0}% — ${data.current_path}` } : x
        ));
      }),
      on('analysis:completed', (data: any) => {
        setTasks(prev => prev.map(x => x.id === data.id ? { ...x, status: 'completed', detail: undefined } : x));
      }),
      on('analysis:error', (data: any) => {
        setTasks(prev => prev.map(x => x.status === 'running' ? { ...x, status: 'error', detail: data.message } : x));
      }),
      on('terminal:started', (data: any) => {
        setTasks(prev => [...prev, { id: data.pty_id, label: t('tareas.ejecutando', { comando: data.command || t('tareas.shell') }), status: 'running' }]);
      }),
      on('terminal:exited', (data: any) => {
        setTasks(prev => prev.map(x => x.id === data.pty_id ? { ...x, status: data.code === 0 ? 'completed' : 'error' } : x));
      }),
    ];
    return () => offs.forEach(off => off());
  }, []);

  // Hex values matching the --primary/--success/--danger tokens in global.css.
  // Kept as literals (not var()) so they can carry an alpha suffix below —
  // that alpha blends with --card-bg, giving a readable tint in both themes
  // instead of a fixed pastel that goes near-white-on-near-white in dark mode.
  const statusColors: Record<string, string> = { running: '#6366f1', completed: '#10b981', error: '#ef4444' };
  const statusLabels: Record<string, string> = { running: t('tareas.enCurso'), completed: t('tareas.terminada'), error: t('tareas.error') };

  if (tasks.length === 0) {
    return (
      <div className="card">
        <div style={{ fontWeight: 600, marginBottom: '0.5rem' }}>{t('tareas.titulo')}</div>
        <div style={{ color: 'var(--text-muted)', fontSize: '0.875rem', padding: '0.5rem 0' }}>
          {t('tareas.vacio')}
        </div>
      </div>
    );
  }

  return (
    <div className="card">
      <div style={{ fontWeight: 600, marginBottom: '0.5rem' }}>{t('tareas.titulo')}</div>
      {tasks.map(task => (
        <div key={task.id} style={{
          display: 'flex', alignItems: 'center', gap: '0.5rem',
          padding: '0.5rem', borderRadius: '6px', marginBottom: '0.35rem',
          background: statusColors[task.status] + '15',
        }}>
          <div style={{
            width: 8, height: 8, borderRadius: '50%', background: statusColors[task.status],
            animation: task.status === 'running' ? 'pulse 1.5s infinite' : 'none',
          }} />
          <span style={{ flex: 1, fontSize: '0.875rem' }}>
            {task.label}
            {task.detail && <span style={{ color: 'var(--text-muted)', marginLeft: '0.5rem', fontSize: '0.75rem' }}>{task.detail}</span>}
          </span>
          <span style={{
            fontSize: '0.7rem', padding: '0.2rem 0.5rem', borderRadius: '4px',
            background: statusColors[task.status] + '20', color: statusColors[task.status],
          }}>{statusLabels[task.status]}</span>
        </div>
      ))}
      <style>{`@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.4; } }`}</style>
    </div>
  );
}
