import { useState, useEffect } from 'react';
import { formatBytes } from '../lib/format';
import { authHeaders, notifyAuthInvalid } from '../lib/auth';
import type { Consecuencia } from '../lib/limpieza';

/** An agent never carries commands: it names rules of the engine's quick
 *  cleanup, and the backend resolves them (already through the deletion
 *  gate) when it runs. */
interface ReglaAgente {
  id: string;
  consecuencia: Consecuencia;
}

interface ReglaResuelta extends ReglaAgente {
  titulo: string;
  descripcion: string;
  space: number;
}

interface Agent {
  id: string;
  name: string;
  description: string;
  interval_hours: number;
  reglas: ReglaAgente[];
  enabled: boolean;
  last_run: string | null;
  last_freed: number;
  total_freed: number;
  run_count: number;
}

interface RunOutcome {
  dry_run: boolean;
  freed?: number;
  results?: { regla?: string; command: string; success: boolean; error?: string }[];
  reglas?: ReglaResuelta[];
  ausentes?: string[];
  mensaje?: string | null;
  error?: string;
}

/** What running a rule costs, in the words the confirmation uses. */
const QUE_CUESTA: Record<Consecuencia, string> = {
  regenera: 'vuelve sola',
  redescarga: 'hay que volver a descargarla',
  permanente: 'no se puede deshacer',
};

const resumenReglas = (reglas: ReglaAgente[]) => {
  if (reglas.length === 0) return 'Solo informa: no borra nada.';
  const costes = [...new Set(reglas.map(r => QUE_CUESTA[r.consecuencia] ?? r.consecuencia))];
  return `${reglas.length} ${reglas.length === 1 ? 'regla' : 'reglas'} del motor · ${costes.join(', ')}`;
};

export default function AgentsPanel() {
  const [agents, setAgents] = useState<Agent[]>([]);
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [lastOutcome, setLastOutcome] = useState<Record<string, RunOutcome>>({});

  const loadAgents = () => {
    fetch('/api/agents', { headers: authHeaders() }).then(r => {
      if (r.status === 401) {
        notifyAuthInvalid();
        throw new Error('Unauthorized');
      }
      return r.json();
    }).then(setAgents).catch(console.error);
  };

  useEffect(() => { loadAgents(); }, []);

  const toggle = async (id: string, enabled: boolean) => {
    const res = await fetch(`/api/agents/${id}/toggle?enabled=${enabled}`, { method: 'POST', headers: authHeaders() });
    if (res.status === 401) notifyAuthInvalid();
    loadAgents();
  };

  const runNow = async (id: string) => {
    setRunning(prev => new Set(prev).add(id));
    try {
      // The endpoint dry-runs by default (no confirm=true) and reports which
      // engine rules it would run right now. Use that to build an honest
      // confirmation prompt before actually executing anything.
      const dryRes = await fetch(`/api/agents/${id}/run`, { method: 'POST', headers: authHeaders() });
      if (dryRes.status === 401) notifyAuthInvalid();
      if (!dryRes.ok) {
        // Fail closed: if we can't even confirm what this agent would do,
        // never fall through to the destructive confirm=true call.
        setLastOutcome(prev => ({ ...prev, [id]: { dry_run: true, error: `No se pudo comprobar qué haría este agente (HTTP ${dryRes.status}). No se ejecuta.` } }));
        return;
      }
      const dry = await dryRes.json();
      if (!Array.isArray(dry.would_run) || !Array.isArray(dry.reglas)) {
        // Fail closed: an unexpected response shape is treated the same as a
        // failed probe, NOT as "nothing to run, safe to skip the confirmation."
        setLastOutcome(prev => ({ ...prev, [id]: { dry_run: true, error: 'Respuesta inesperada al comprobar este agente. No se ejecuta.' } }));
        return;
      }
      const reglas: ReglaResuelta[] = dry.reglas;
      const ausentes: string[] = Array.isArray(dry.ausentes) ? dry.ausentes : [];

      if (reglas.length === 0) {
        // Nothing the engine offers right now: there is nothing to confirm
        // and nothing to run.
        setLastOutcome(prev => ({ ...prev, [id]: { dry_run: true, reglas, ausentes, mensaje: dry.mensaje ?? 'Nada que limpiar ahora.' } }));
        return;
      }

      const ok = window.confirm(
        `¿Ejecutar "${agents.find(a => a.id === id)?.name ?? id}" de verdad?\n\n` +
        `Reglas del motor que se ejecutarán:\n${reglas.map(r => `  • ${r.titulo} — ${QUE_CUESTA[r.consecuencia] ?? r.consecuencia}`).join('\n')}\n` +
        (ausentes.length > 0 ? `\nSin nada que limpiar ahora (no se ejecutan): ${ausentes.join(', ')}\n` : '') +
        `\n¿Continuar?`
      );
      if (!ok) return;

      const res = await fetch(`/api/agents/${id}/run?confirm=true`, { method: 'POST', headers: authHeaders() });
      if (res.status === 401) notifyAuthInvalid();
      const outcome: RunOutcome = await res.json();
      setLastOutcome(prev => ({ ...prev, [id]: outcome }));
      loadAgents();
    } catch (e) {
      console.error(e);
      setLastOutcome(prev => ({ ...prev, [id]: { dry_run: false, error: 'La petición falló' } }));
    } finally {
      setRunning(prev => { const n = new Set(prev); n.delete(id); return n; });
    }
  };

  const intervalLabel = (hours: number) => {
    if (hours < 24) return `Cada ${hours} h`;
    if (hours < 168) return `Cada ${Math.round(hours / 24)} d`;
    return 'Semanal';
  };

  return (
    <div style={{ maxWidth: 600 }}>
      <div className="card">
        <h3 style={{ marginBottom: '0.25rem' }}>Agentes de fondo</h3>
        <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)', marginBottom: '1rem' }}>
          Ejecutan reglas de limpieza del motor, solo las que vuelven solas. Con el servidor activo
          el calendario solo simula; borrar de verdad pide «Ejecutar ahora» y tu confirmación.
        </p>

        {agents.map(agent => (
          <div key={agent.id} style={{
            padding: '0.75rem 0',
            borderTop: '1px solid var(--border)',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
              <label style={{ position: 'relative', width: 40, height: 22, cursor: 'pointer' }}>
                <input type="checkbox" checked={agent.enabled}
                  onChange={e => toggle(agent.id, e.target.checked)}
                  style={{ opacity: 0, width: 0, height: 0, position: 'absolute' }} />
                <div style={{
                  width: 40, height: 22, borderRadius: 11,
                  background: agent.enabled ? 'var(--success)' : 'var(--border)',
                  transition: 'background 0.2s', position: 'relative',
                }}>
                  <div style={{
                    width: 18, height: 18, borderRadius: '50%', background: 'white',
                    position: 'absolute', top: 2,
                    left: agent.enabled ? 20 : 2,
                    transition: 'left 0.2s',
                    boxShadow: '0 1px 3px rgba(0,0,0,0.2)',
                  }} />
                </div>
              </label>
              <div style={{ flex: 1 }}>
                <div style={{ fontWeight: 600, fontSize: '0.9rem' }}>{agent.name}</div>
                <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>{agent.description}</div>
                <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>{resumenReglas(agent.reglas ?? [])}</div>
              </div>
              <span style={{ fontSize: '0.7rem', color: 'var(--text-muted)' }}>{intervalLabel(agent.interval_hours)}</span>
              <button className="btn btn-ghost" onClick={() => runNow(agent.id)}
                disabled={running.has(agent.id)}
                style={{ fontSize: '0.7rem', padding: '0.2rem 0.5rem' }}>
                {running.has(agent.id) ? 'Ejecutando…' : 'Ejecutar ahora'}
              </button>
            </div>
            {agent.run_count > 0 && (
              <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)', marginTop: '0.3rem', marginLeft: '52px' }}>
                Última vez: {agent.last_run ? new Date(agent.last_run).toLocaleString() : 'nunca'}
                {agent.last_freed > 0 && ` · Liberado: ${formatBytes(agent.last_freed)}`}
                {agent.total_freed > 0 && ` · Total: ${formatBytes(agent.total_freed)}`}
              </div>
            )}
            {lastOutcome[agent.id] && (() => {
              const outcome = lastOutcome[agent.id];
              const failed = outcome.results?.filter(r => !r.success) ?? [];
              return (
                <div style={{ fontSize: '0.7rem', marginTop: '0.3rem', marginLeft: '52px' }}>
                  {outcome.error && <span style={{ color: 'var(--danger)' }}>{outcome.error}</span>}
                  {!outcome.error && outcome.dry_run && outcome.mensaje && (
                    <span style={{ color: 'var(--text-muted)' }}>{outcome.mensaje}</span>
                  )}
                  {!outcome.error && !outcome.dry_run && outcome.results !== undefined && (
                    <span style={{ color: failed.length > 0 ? 'var(--danger)' : 'var(--success)' }}>
                      {outcome.results.length === 0
                        ? (outcome.mensaje ?? 'Nada que ejecutar.')
                        : failed.length > 0
                          ? `Terminó con ${failed.length} error(es): ${failed.map(r => `${r.regla ?? ''} ${r.error ?? ''}`.trim()).join('; ')}`
                          : `Hecho — espacio libre medido: ${formatBytes(outcome.freed ?? 0)}.`}
                    </span>
                  )}
                </div>
              );
            })()}
          </div>
        ))}
      </div>
    </div>
  );
}
