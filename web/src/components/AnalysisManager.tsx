/**
 * AnalysisManager — persistent component mounted in MainLayout.
 * Manages WebSocket connection for analysis progress and emits events.
 * Does NOT unmount when modals close.
 */
import { useState, useEffect, useRef } from 'react';
import { api } from '../lib/api';
import { withToken, notifyAuthInvalid } from '../lib/auth';
import { on, emit } from '../lib/events';
import { t } from '../lib/i18n';

export default function AnalysisManager() {
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [wsRetry, setWsRetry] = useState(0);
  const wsRef = useRef<WebSocket | null>(null);
  const sessionIdRef = useRef<string | null>(null);

  // Keep ref in sync for use in callbacks
  useEffect(() => {
    sessionIdRef.current = sessionId;
  }, [sessionId]);

  // Reattach to an in-progress analysis on mount. A full page navigation
  // remounts this island with sessionId = null, which would otherwise lose
  // the progress stream for an analysis started on another page.
  useEffect(() => {
    (async () => {
      try {
        const { sessions } = await api.getSessions();
        const active = sessions.find(s => s.status === 'running');
        // Best-effort reattach: if there's nothing running, or the request
        // fails, this is indistinguishable from "no analysis in progress" —
        // nothing to surface to the user either way.
        if (active) setSessionId(active.id);
      } catch { /* no active session, nothing to reattach */ }
    })();
  }, []);

  // Listen for analysis:start-request from NewAnalysisModal
  useEffect(() => {
    const off = on('analysis:start-request', async (data: { paths: string[]; minSizeMb: number }) => {
      try {
        const { session_id } = await api.startAnalysis({
          paths: data.paths,
          min_size_mb: data.minSizeMb,
        });
        setSessionId(session_id);
        emit('analysis:started', {
          id: session_id,
          status: 'running',
          progress: 0,
          current_path: '',
          paths: data.paths,
          started_at: new Date().toISOString(),
        });
      } catch (e: any) {
        emit('analysis:error', { message: e.message || t('analisis.noArranca') });
      }
    });
    return off;
  }, []);

  // Connect WebSocket when we have a session
  useEffect(() => {
    if (!sessionId) return;

    const wsUrl = withToken(`ws://${window.location.host}/ws/${sessionId}`);
    const ws = new WebSocket(wsUrl);
    wsRef.current = ws;

    ws.onopen = () => {
      console.log(`[AnalysisManager] WS connected for session ${sessionId}`);
    };

    ws.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data);

        if (data.type === 'progress' || data.type === 'file_progress') {
          emit('analysis:progress', data);
        }

        if (data.type === 'completed') {
          const sid = sessionIdRef.current;
          if (sid) {
            api.getResults(sid).then(r => {
              emit('analysis:completed', r);
              setSessionId(null);
            }).catch(() => {
              emit('analysis:error', { message: t('analisis.sinResultados') });
              setSessionId(null);
            });
          }
        }

        if (data.type === 'cancelled') {
          emit('analysis:cancelled', { id: sessionIdRef.current });
          setSessionId(null);
        }

        if (data.type === 'error') {
          emit('analysis:error', data);
          setSessionId(null);
        }
      } catch {
        // ignore non-JSON messages
      }
    };

    ws.onclose = (event) => {
      console.log(`[AnalysisManager] WS closed for session ${sessionId}`);
      if (event.code === 1008) {
        // Server rejected the token — looping the reconnect/toast every 2s
        // forever would never succeed and would spam the user. Surface the
        // real problem once and stop tracking this session instead.
        notifyAuthInvalid();
        setSessionId(null);
        return;
      }
      // Only warn if we still expected to be connected
      if (sessionIdRef.current === sessionId) {
        emit('toast:show', { message: t('analisis.conexionPerdida'), type: 'error' });
        // Try to reconnect after 2 seconds
        setTimeout(() => {
          if (sessionIdRef.current === sessionId) {
            setWsRetry(r => r + 1);
          }
        }, 2000);
      }
    };

    ws.onerror = () => ws.close();

    return () => {
      ws.close();
    };
  }, [sessionId, wsRetry]);

  // No UI — this is a headless component
  return null;
}
