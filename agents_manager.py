"""Background agents that automate disk maintenance tasks."""

import asyncio
import json
import shutil
import subprocess
import time
from datetime import datetime
from pathlib import Path
from typing import Dict, List, Optional, Tuple

from disk_analyzer_core import CONSECUENCIAS, DiskAnalyzerCore

AGENTS_FILE = Path.home() / ".disk-analyzer" / "agents.json"
AGENTS_LOG = Path.home() / ".disk-analyzer" / "agents.log"


def _log(msg: str):
    """Append a line to the agents log. Best-effort: logging is a side
    observation of an operation, not a precondition for it, so any I/O
    failure here (e.g. agents.log left root-owned by a previous
    `sudo make web` run) is swallowed and reported as a warning instead of
    crashing the caller. Programming errors (TypeError, etc.) still raise
    normally -- only OSError (PermissionError, disk full, missing dir, ...)
    is treated as best-effort.
    """
    try:
        AGENTS_LOG.parent.mkdir(parents=True, exist_ok=True)
        timestamp = datetime.now().isoformat()
        with open(AGENTS_LOG, 'a') as f:
            f.write(f"[{timestamp}] {msg}\n")
    except OSError as e:
        print(f"Warning: could not write to agents log {AGENTS_LOG}: {e}")


# What an agent may run: only what comes back by itself. An agent never
# carries a command of its own -- it names ids of the engine's quick-cleanup
# rules (`disk_analyzer_core.limpiezas_rapidas`), whose commands are built by
# `analyzer/comandos.py` and filtered by the deletion gate
# (`protection.puede_borrarse`). The scheduler only ever simulates, but a run
# on demand happens behind a single confirmation, so nothing that has to be
# downloaded again or is gone for good belongs here.
CONSECUENCIAS_AGENTES = ('regenera',)

AGENT_DEFINITIONS = {
    "cache_cleaner": {
        "name": "Limpiador de cachés",
        "description": "Vacía las cachés de apps y herramientas que se regeneran solas",
        "interval_hours": 168,  # weekly
        # Every 'regenera' rule of the menu's "caches" row except the logs,
        # which have their own agent. The Hugging Face and Puppeteer rules
        # sit in that row too, but they have to be downloaded again.
        "reglas": ["caches_de_apps", "homebrew", "vscode", "npm", "npx",
                   "cache_uv", "cache_precommit", "cache_act"],
    },
    "docker_pruner": {
        "name": "Caché de build de Docker",
        "description": "Vacía la caché de build de Docker; nunca imágenes, contenedores ni volúmenes",
        "interval_hours": 24,
        "reglas": ["docker_build"],
    },
    "log_rotator": {
        "name": "Logs",
        "description": "Vacía ~/Library/Logs; las apps escriben logs nuevos al usarse",
        "interval_hours": 168,
        "reglas": ["logs"],
    },
    "downloads_watcher": {
        "name": "Vigía de Descargas",
        "description": "Señala descargas con más de 30 días",
        "interval_hours": 24,
        "reglas": [],  # report only: old downloads are the user's to review
    },
    "node_scout": {
        "name": "Explorador de node_modules",
        "description": "Señala node_modules de proyectos inactivos hace más de 3 meses",
        "interval_hours": 168,
        "reglas": [],  # report only: the Projects view handles node_modules
    },
}


def _reglas_de(agent_id: str) -> List[str]:
    """The rule ids an agent may run, refusing any definition that could run
    something the engine did not build.

    Raises ValueError for an unknown agent, a definition with `commands`, or
    rules that are not a list of ids the engine marks as 'regenera'. A raw
    command in place of an id is not a known id, so it fails here too.
    """
    if agent_id not in AGENT_DEFINITIONS:
        raise ValueError(f"Unknown agent: {agent_id}")
    defn = AGENT_DEFINITIONS[agent_id]
    if "commands" in defn:
        raise ValueError(f"Agent {agent_id} carries its own commands; it must name engine rules")
    reglas = defn.get("reglas")
    if not isinstance(reglas, (list, tuple)) or not all(isinstance(r, str) for r in reglas):
        raise ValueError(f"Agent {agent_id}: 'reglas' must be a list of rule ids")
    malas = [r for r in reglas if CONSECUENCIAS.get(r) not in CONSECUENCIAS_AGENTES]
    if malas:
        raise ValueError(f"Agent {agent_id}: not engine rules that come back by themselves: {malas}")
    return list(reglas)


# Fail at import, not at the first run, if a definition is wrong.
for _agent_id in AGENT_DEFINITIONS:
    _reglas_de(_agent_id)


def _ejecutable(regla: Dict) -> bool:
    """Whether a rule the engine returned may run unattended-ish from here.
    The engine already filters these; checked again because this is the last
    step before a shell."""
    comando = (regla.get("command") or "").strip()
    return (regla.get("consecuencia") in CONSECUENCIAS_AGENTES
            and not regla.get("requiere_admin")
            and bool(comando) and not comando.startswith("#"))


def _resolver(agent_id: str) -> Tuple[List[Dict], List[str]]:
    """What the engine offers right now for this agent's rule ids.

    Returns (rules to run, in the engine's order; ids that run nothing). An
    id is in the second list when the engine does not offer it now (nothing
    to clean, tool missing) or offers it in a form an agent may not run.
    """
    ids = _reglas_de(agent_id)
    if not ids:
        return [], []
    motor = DiskAnalyzerCore(str(Path.home())).limpieza_rapida()
    reglas = [r for r in motor if r.get("id") in ids and _ejecutable(r)]
    presentes = {r["id"] for r in reglas}
    return reglas, [i for i in ids if i not in presentes]


def _mensaje(ids: List[str], reglas: List[Dict], ausentes: List[str]) -> Optional[str]:
    if not ids:
        return "Este agente solo informa: no tiene reglas que borren nada."
    if not reglas:
        return "Ninguna de sus reglas tiene ahora nada que limpiar: no se ejecuta nada."
    if ausentes:
        return f"Sin nada que limpiar ahora, no se ejecutan: {', '.join(ausentes)}."
    return None


class AgentsManager:
    def __init__(self):
        self.agents_state: Dict = self._load_state()
        self._task: Optional[asyncio.Task] = None
        # Throttling bookkeeping for the scheduler's dry-run log line (see
        # start_scheduler()). Intentionally NOT persisted to AGENTS_FILE and
        # NOT the same field as agents_state[...]["last_run"] -- it only
        # controls log noise and must reset naturally on restart, whereas
        # last_run must stay unset forever for the permanent-dry-run policy
        # to keep working.
        self._last_dry_run_notice: Dict[str, datetime] = {}

    def _load_state(self) -> Dict:
        try:
            if AGENTS_FILE.exists():
                with open(AGENTS_FILE) as f:
                    return json.load(f)
        except Exception:
            pass
        return {}

    def _save_state(self) -> bool:
        """Persist agents state to disk. Unlike _log(), a failure here is
        consequential (an agent run's bookkeeping would silently vanish), so
        it must not be pretended-successful. It still must not crash the
        caller mid-operation (e.g. after a real cleanup already ran) --
        instead it is caught, warned about, and reported back via the
        return value so callers can surface it to the user.
        Returns True on success, False if the state could not be written.
        """
        try:
            AGENTS_FILE.parent.mkdir(parents=True, exist_ok=True)
            with open(AGENTS_FILE, 'w') as f:
                json.dump(self.agents_state, f, indent=2)
            return True
        except OSError as e:
            print(f"Warning: could not save agents state to {AGENTS_FILE}: {e}")
            return False

    def get_agents(self) -> list:
        """Return all agents with their status."""
        result = []
        for agent_id, defn in AGENT_DEFINITIONS.items():
            state = self.agents_state.get(agent_id, {})
            result.append({
                "id": agent_id,
                "name": defn["name"],
                "description": defn["description"],
                "interval_hours": defn["interval_hours"],
                # Ids and what running them costs; titles and commands only
                # exist once the engine has measured (see run_agent).
                "reglas": [{"id": r, "consecuencia": CONSECUENCIAS[r]}
                           for r in _reglas_de(agent_id)],
                "enabled": state.get("enabled", False),
                "last_run": state.get("last_run"),
                "last_freed": state.get("last_freed", 0),
                "total_freed": state.get("total_freed", 0),
                "run_count": state.get("run_count", 0),
            })
        return result

    def toggle_agent(self, agent_id: str, enabled: bool) -> dict:
        """Enable or disable an agent. Returns whether the change was
        actually persisted, so callers (the API endpoint) can tell the
        difference between "saved" and "lives only in memory until the next
        write or process restart" -- consistent with run_agent()'s
        state_saved/warning fields."""
        if agent_id not in AGENT_DEFINITIONS:
            raise ValueError(f"Unknown agent: {agent_id}")
        if agent_id not in self.agents_state:
            self.agents_state[agent_id] = {}
        self.agents_state[agent_id]["enabled"] = enabled
        state_saved = self._save_state()
        _log(f"Agent {agent_id} {'enabled' if enabled else 'disabled'}")
        return {"state_saved": state_saved}

    def run_agent(self, agent_id: str, dry_run: bool = True) -> dict:
        """Run an agent. dry_run=True (default) reports what WOULD run without
        executing anything -- no subprocess is invoked. Pass dry_run=False to
        actually execute the agent's rules.

        Either way the commands are the ones the engine gives right now for
        the agent's rule ids (`DiskAnalyzerCore.limpieza_rapida`), already
        filtered by the deletion gate. A rule the engine does not offer runs
        nothing and is listed in `ausentes`."""
        ids = _reglas_de(agent_id)
        reglas, ausentes = _resolver(agent_id)
        comandos = [r["command"] for r in reglas]
        resumen = [{"id": r["id"], "titulo": r.get("titulo", r["id"]),
                    "descripcion": r.get("descripcion", ""),
                    "consecuencia": r["consecuencia"], "space": r.get("space", 0)}
                   for r in reglas]
        mensaje = _mensaje(ids, reglas, ausentes)
        base = {
            "agent_id": agent_id,
            "would_run": comandos,
            "reglas": resumen,
            "ausentes": ausentes,
            "mensaje": mensaje,
        }

        if dry_run:
            _log(f"[dry-run] agent {agent_id}: would run rules {[r['id'] for r in reglas]}"
                 + (f", absent {ausentes}" if ausentes else ""))
            return {**base, "dry_run": True, "freed": 0, "results": []}

        if not reglas:
            _log(f"Agent {agent_id}: nothing to run ({mensaje})")
            return {**base, "dry_run": False, "freed": 0, "results": []}

        usage_before = shutil.disk_usage("/").used

        results = []
        for regla in reglas:
            cmd = regla["command"]
            try:
                result = subprocess.run(
                    cmd, shell=True, capture_output=True, text=True, timeout=120
                )
                results.append({
                    "regla": regla["id"],
                    "command": cmd,
                    "success": result.returncode == 0,
                    "output": result.stdout[:500] if result.stdout else "",
                    "error": result.stderr[:500] if result.stderr else "",
                })
            except subprocess.TimeoutExpired:
                results.append({"regla": regla["id"], "command": cmd,
                                "success": False, "error": "Timeout"})
            except Exception as e:
                results.append({"regla": regla["id"], "command": cmd,
                                "success": False, "error": str(e)})

        usage_after = shutil.disk_usage("/").used
        freed = max(0, usage_before - usage_after)

        # Update state
        if agent_id not in self.agents_state:
            self.agents_state[agent_id] = {}
        state = self.agents_state[agent_id]
        state["last_run"] = datetime.now().isoformat()
        state["last_freed"] = freed
        state["total_freed"] = state.get("total_freed", 0) + freed
        state["run_count"] = state.get("run_count", 0) + 1
        state_saved = self._save_state()

        _log(f"Agent {agent_id} ran: freed {freed} bytes, {len(results)} commands")

        response = {
            **base,
            "dry_run": False,
            "freed": freed,
            "results": results,
            "state_saved": state_saved,
        }
        if not state_saved:
            # Surface the persistence failure -- the cleanup itself already
            # ran, but its bookkeeping (last_run/total_freed/run_count) was
            # NOT recorded and may be lost.
            response["warning"] = (
                "La limpieza se ejecutó, pero no se pudo guardar el estado del "
                "agente (revisa permisos de ~/.disk-analyzer)."
            )
        return response

    async def start_scheduler(self):
        """Start the background scheduler loop."""
        _log("Agent scheduler started")
        while True:
            await asyncio.sleep(3600)  # Check every hour
            for agent_id, defn in AGENT_DEFINITIONS.items():
                state = self.agents_state.get(agent_id, {})
                if not state.get("enabled"):
                    continue
                last_run = state.get("last_run")
                if last_run:
                    elapsed = (datetime.now() - datetime.fromisoformat(last_run)).total_seconds() / 3600
                    if elapsed < defn["interval_hours"]:
                        continue
                # Time to run.
                # Design decision (Phase 2): the scheduler stays in permanent
                # dry-run -- it only logs what it would delete. Unattended
                # real deletion is a product decision deferred to a later
                # phase; users can trigger a real run on demand via
                # POST /api/agents/{id}/run?confirm=true.
                #
                # Throttling: dry-run intentionally never sets last_run (see
                # comment above), so the "time to run" branch above would
                # otherwise trip on *every* hourly tick forever once an agent
                # is enabled -- writing an identical "[dry-run] ..." line to
                # agents.log 24x/day (and drowning /api/digest's log tail in
                # noise), in a tool whose whole point is flagging runaway
                # disk usage. `_last_dry_run_notice` is separate, in-memory,
                # log-only throttling state: it limits the notice to once per
                # the agent's own interval_hours, without touching
                # `last_run`/agents_state (which must stay as-is for the
                # permanent-dry-run policy above and for persistence).
                last_notice = self._last_dry_run_notice.get(agent_id)
                if last_notice:
                    since_notice = (datetime.now() - last_notice).total_seconds() / 3600
                    if since_notice < defn["interval_hours"]:
                        continue
                self._last_dry_run_notice[agent_id] = datetime.now()
                _log(f"Scheduler running agent (dry-run): {agent_id}")
                try:
                    # The simulation now asks the engine to measure the
                    # caches, which takes seconds: off the event loop.
                    await asyncio.to_thread(self.run_agent, agent_id, dry_run=True)
                except Exception as e:
                    _log(f"Scheduler error for {agent_id}: {e}")

    def start(self):
        """Start scheduler as an asyncio task."""
        loop = asyncio.get_event_loop()
        self._task = loop.create_task(self.start_scheduler())

    def stop(self):
        """Stop the scheduler."""
        if self._task:
            self._task.cancel()
