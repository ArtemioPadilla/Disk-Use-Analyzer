import { useState, useEffect } from 'react';
import { api } from '../lib/api';
import ReglasEditor from './ReglasEditor';
import { t } from '../lib/i18n';

export default function Settings() {
  const [minSize, setMinSize] = useState(10);
  const [saved, setSaved] = useState(false);
  const [excludePaths, setExcludePaths] = useState<string[]>([]);
  const [newExclude, setNewExclude] = useState('');

  useEffect(() => {
    // Load from localStorage first, then server default
    const local = localStorage.getItem('disk-analyzer-min-size');
    if (local !== null) {
      setMinSize(Number(local));
    } else {
      api.getSystemInfo().then(info => {
        if (info.default_min_size_mb !== undefined) {
          setMinSize(info.default_min_size_mb);
        }
      }).catch(console.error);
    }
    const excluded = localStorage.getItem('disk-analyzer-exclude-paths');
    if (excluded) setExcludePaths(JSON.parse(excluded));
  }, []);

  const save = () => {
    localStorage.setItem('disk-analyzer-min-size', String(minSize));
    localStorage.setItem('disk-analyzer-exclude-paths', JSON.stringify(excludePaths));
    // Broadcast so NewAnalysisModal picks it up
    window.dispatchEvent(new CustomEvent('settings:updated', { detail: { minSize, excludePaths } }));
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
  };

  return (
    <div style={{ maxWidth: 600 }}>
      <div className="card" style={{ marginBottom: '1rem' }}>
        <h3 style={{ marginBottom: '1rem' }}>{t('ajustes.porDefecto')}</h3>

        <div style={{ marginBottom: '1.5rem' }}>
          <label style={{ fontWeight: 600, display: 'block', marginBottom: '0.5rem' }}>
            {t('ajustes.minimo', { n: minSize })}
            {minSize === 0 && <span style={{ color: 'var(--warning)', fontSize: '0.75rem', marginLeft: '0.5rem' }}>{t('comun.todosLento')}</span>}
          </label>
          <input
            type="range" min={0} max={500} value={minSize}
            onChange={e => setMinSize(Number(e.target.value))}
            style={{ width: '100%' }}
          />
          <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.7rem', color: 'var(--text-muted)', marginTop: '0.25rem' }}>
            <span>{t('ajustes.todos')}</span>
            <span>500 MB</span>
          </div>
        </div>

        <div style={{ marginBottom: '1.5rem' }}>
          <label style={{ fontWeight: 600, display: 'block', marginBottom: '0.5rem' }}>{t('ajustes.excluidas')}</label>
          <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)', marginBottom: '0.5rem' }}>
            {t('ajustes.excluidasAyuda')}
          </p>
          <div style={{ display: 'flex', gap: '0.5rem', marginBottom: '0.5rem' }}>
            <input type="text" placeholder={t('ajustes.rutaExcluir')} value={newExclude}
              onChange={e => setNewExclude(e.target.value)}
              onKeyDown={e => { if (e.key === 'Enter' && newExclude.trim()) { setExcludePaths(prev => [...prev, newExclude.trim()]); setNewExclude(''); } }}
              style={{ flex: 1, padding: '0.4rem 0.6rem', borderRadius: '6px', border: '1px solid var(--border)', background: 'var(--card-bg)', color: 'var(--text)', fontSize: '0.85rem' }} />
            <button className="btn btn-ghost" onClick={() => { if (newExclude.trim()) { setExcludePaths(prev => [...prev, newExclude.trim()]); setNewExclude(''); } }}>{t('comun.anadir')}</button>
          </div>
          {excludePaths.map((p, i) => (
            <div key={i} style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', padding: '0.25rem 0', fontSize: '0.85rem' }}>
              <code style={{ flex: 1, background: 'var(--page-bg)', padding: '0.2rem 0.5rem', borderRadius: '4px' }}>{p}</code>
              <button onClick={() => setExcludePaths(prev => prev.filter((_, idx) => idx !== i))}
                style={{ background: 'none', border: 'none', color: 'var(--danger)', cursor: 'pointer', fontSize: '0.8rem' }} aria-label={t('ajustes.quitar')} title={t('ajustes.quitar')}>x</button>
            </div>
          ))}
        </div>

        <div style={{ display: 'flex', gap: '0.5rem', alignItems: 'center' }}>
          <button className="btn btn-primary" onClick={save}>{t('comun.guardar')}</button>
          {saved && <span style={{ color: 'var(--success)', fontSize: '0.85rem' }}>{t('ajustes.guardado')}</span>}
        </div>
      </div>

      <div className="card" id="avisos" style={{ marginBottom: '1rem' }}>
        <h3 style={{ marginBottom: '1rem' }}>{t('ajustes.avisos')}</h3>
        <ReglasEditor />
      </div>

      <div className="card">
        <h3 style={{ marginBottom: '1rem' }}>{t('ajustes.cli')}</h3>
        <p style={{ fontSize: '0.85rem', color: 'var(--text-muted)', marginBottom: '0.5rem' }}>
          {t('ajustes.cliAyuda')}
        </p>
        <code style={{
          display: 'block', background: 'var(--page-bg)', padding: '0.5rem 0.75rem',
          borderRadius: '6px', fontSize: '0.8rem',
        }}>
          sudo make web min_size=0
        </code>
        <p style={{ fontSize: '0.75rem', color: 'var(--text-muted)', marginTop: '0.5rem' }}>
          {t('ajustes.cliNota')}
        </p>
      </div>
    </div>
  );
}
