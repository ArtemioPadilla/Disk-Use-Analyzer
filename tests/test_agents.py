"""Tests for agents safety (dry-run + confirmation)."""
import asyncio
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent.parent))

import agents_manager as agents_manager_module
from agents_manager import AgentsManager, AGENT_DEFINITIONS


import disk_analyzer_core
from disk_analyzer_core import CONSECUENCIAS


class _Completed:
    returncode = 0
    stdout = ""
    stderr = ""


def _fake_completed():
    return _Completed()


def _regla(id_, consecuencia="regenera", command=None, **extra):
    """One entry as `limpiezas_rapidas()` returns it."""
    return {
        "id": id_, "titulo": f"Titulo {id_}", "descripcion": "",
        "space": 1, "consecuencia": consecuencia, "categoria": "caches",
        "requiere_admin": False,
        "command": command if command is not None else f"echo {id_}",
        **extra,
    }


# What the fake engine offers by default: one rule for every agent that has
# rules, plus one no agent asks for.
MOTOR_FALSO = [
    _regla("caches_de_apps"),
    _regla("npm"),
    _regla("docker_build"),
    _regla("logs"),
    _regla("papelera", consecuencia="permanente"),
]


def _fake_motor(monkeypatch, reglas=None):
    """Replace the engine's quick cleanup with a fixed list. Tests must never
    measure the real machine, and `subprocess.run` is patched globally by
    most of them, which would break the real engine's own calls."""
    reglas = MOTOR_FALSO if reglas is None else reglas
    llamadas = []

    def falso(self):
        llamadas.append(self)
        return [dict(r) for r in reglas]

    monkeypatch.setattr(disk_analyzer_core.DiskAnalyzerCore, "limpieza_rapida", falso)
    return llamadas


def _make_manager(tmp_path, monkeypatch, reglas=None):
    # Never let the manager touch the real home directory during tests.
    monkeypatch.setattr(agents_manager_module, "AGENTS_FILE", tmp_path / "agents.json")
    monkeypatch.setattr(agents_manager_module, "AGENTS_LOG", tmp_path / "agents.log")
    _fake_motor(monkeypatch, reglas)
    return AgentsManager()


def _esperados(agent_id, reglas=None):
    """The engine's commands for this agent's rule ids, in the engine's order."""
    reglas = MOTOR_FALSO if reglas is None else reglas
    ids = set(AGENT_DEFINITIONS[agent_id]["reglas"])
    return [r["command"] for r in reglas if r["id"] in ids]


def _recoger(monkeypatch):
    called = []
    monkeypatch.setattr(
        agents_manager_module.subprocess, "run",
        lambda *a, **k: called.append(a[0] if a else k.get("args")) or _fake_completed(),
    )
    return called


class TestDefinitionsHaveNoCommands:
    """The agents used to carry their own shell commands (`rm -rf
    ~/Library/Caches/*`, `rm -rf /tmp/*`, `docker system prune -f`, `find
    ... -delete`) and none of them went through the deletion gate. Now they
    only name rule ids of the engine."""

    @pytest.mark.parametrize("agent_id", list(AGENT_DEFINITIONS))
    def test_no_definition_carries_a_command(self, agent_id):
        defn = AGENT_DEFINITIONS[agent_id]
        assert "commands" not in defn
        texto = repr(defn)
        for prohibido in ("rm ", "-delete", "prune"):
            assert prohibido not in texto, f"{agent_id} contiene {prohibido!r}"

    @pytest.mark.parametrize("agent_id", list(AGENT_DEFINITIONS))
    def test_every_rule_id_is_a_known_engine_rule_that_comes_back(self, agent_id):
        reglas = AGENT_DEFINITIONS[agent_id]["reglas"]
        assert isinstance(reglas, (list, tuple))
        for id_ in reglas:
            assert CONSECUENCIAS.get(id_) == "regenera", id_
            # Otherwise limpiezas_rapidas() never returns it and the agent
            # would silently never run anything.
            assert id_ in disk_analyzer_core.CATEGORIAS_RAPIDAS, id_

    def test_report_only_agents_have_no_rules(self):
        assert AGENT_DEFINITIONS["downloads_watcher"]["reglas"] == []
        assert AGENT_DEFINITIONS["node_scout"]["reglas"] == []


class TestRulesComeFromTheEngine:
    def test_would_run_is_exactly_the_engines_commands_for_its_ids(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        for agent_id in AGENT_DEFINITIONS:
            result = mgr.run_agent(agent_id, dry_run=True)
            assert result["would_run"] == _esperados(agent_id), agent_id
        assert called == []

    def test_the_real_run_executes_the_same_commands_as_the_simulation(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        simulado = mgr.run_agent("cache_cleaner", dry_run=True)["would_run"]
        mgr.run_agent("cache_cleaner", dry_run=False)
        assert simulado and called == simulado

    def test_dry_run_names_title_and_consequence(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        result = mgr.run_agent("docker_pruner", dry_run=True)
        assert [(r["id"], r["titulo"], r["consecuencia"]) for r in result["reglas"]] == [
            ("docker_build", "Titulo docker_build", "regenera")]

    def test_a_rule_the_engine_does_not_offer_runs_nothing_and_says_so(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch, reglas=[_regla("npm")])
        called = _recoger(monkeypatch)

        simulado = mgr.run_agent("log_rotator", dry_run=True)
        assert simulado["would_run"] == []
        assert simulado["ausentes"] == ["logs"]
        assert simulado["mensaje"]

        real = mgr.run_agent("log_rotator", dry_run=False)
        assert called == []
        assert real["results"] == []
        assert real["ausentes"] == ["logs"]
        assert real["mensaje"]

    def test_present_rules_run_and_absent_ones_are_listed(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch, reglas=[_regla("npm")])
        called = _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner", dry_run=False)
        assert called == ["echo npm"]
        assert "npm" not in result["ausentes"]
        assert "caches_de_apps" in result["ausentes"]

    def test_report_only_agent_never_asks_the_engine(self, tmp_path, monkeypatch):
        monkeypatch.setattr(agents_manager_module, "AGENTS_FILE", tmp_path / "agents.json")
        monkeypatch.setattr(agents_manager_module, "AGENTS_LOG", tmp_path / "agents.log")
        llamadas = _fake_motor(monkeypatch)
        called = _recoger(monkeypatch)
        result = AgentsManager().run_agent("downloads_watcher", dry_run=False)
        assert llamadas == [] and called == []
        assert result["would_run"] == [] and result["mensaje"]

    def test_rules_needing_a_password_or_without_command_never_run(self, tmp_path, monkeypatch):
        reglas = [_regla("caches_de_apps", requiere_admin=True), _regla("npm", command="  "),
                  _regla("vscode", command="# solo un comentario")]
        mgr = _make_manager(tmp_path, monkeypatch, reglas=reglas)
        called = _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner", dry_run=False)
        assert called == [] and result["would_run"] == []


class TestDockerPrunerOnlyRegenerates:
    """`docker system prune -f` deleted stopped containers, which the menu's
    Docker rule never touches. The agent now only runs the build cache."""

    def test_definition_only_names_rules_that_come_back(self):
        for id_ in AGENT_DEFINITIONS["docker_pruner"]["reglas"]:
            assert CONSECUENCIAS[id_] == "regenera"
        assert "docker_imagenes" not in AGENT_DEFINITIONS["docker_pruner"]["reglas"]
        assert "docker" not in AGENT_DEFINITIONS["docker_pruner"]["reglas"]

    def test_never_yields_a_rule_that_does_not_regenerate(self, tmp_path, monkeypatch):
        # Even if the engine one day labelled its build-cache rule otherwise,
        # or offered images under the same id, the agent must not run it.
        reglas = [_regla("docker_build", consecuencia="redescarga"),
                  _regla("docker_imagenes", consecuencia="redescarga"),
                  _regla("docker", consecuencia="redescarga")]
        mgr = _make_manager(tmp_path, monkeypatch, reglas=reglas)
        called = _recoger(monkeypatch)
        for dry_run in (True, False):
            result = mgr.run_agent("docker_pruner", dry_run=dry_run)
            assert result["would_run"] == []
            assert all(r["consecuencia"] == "regenera" for r in result["reglas"])
        assert called == []

    def test_with_the_real_consequences_every_yielded_rule_regenerates(self, tmp_path, monkeypatch):
        reglas = [_regla(id_, consecuencia=c) for id_, c in CONSECUENCIAS.items()]
        mgr = _make_manager(tmp_path, monkeypatch, reglas=reglas)
        result = mgr.run_agent("docker_pruner", dry_run=True)
        assert result["reglas"]
        assert all(r["consecuencia"] == "regenera" for r in result["reglas"])


class TestRawCommandsAreRejected:
    """Mutation guard: if anyone puts a command back into an agent, running it
    must fail before anything executes."""

    def test_a_commands_key_is_rejected(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        monkeypatch.setitem(AGENT_DEFINITIONS, "malo", {
            "name": "x", "description": "x", "interval_hours": 1,
            "reglas": [], "commands": ["rm -rf ~/victima"]})
        for dry_run in (True, False):
            with pytest.raises(ValueError):
                mgr.run_agent("malo", dry_run=dry_run)
        assert called == []

    @pytest.mark.parametrize("reglas", [
        "rm -rf ~/victima",            # a string instead of a list of ids
        ["rm -rf ~/victima"],          # a command where an id goes
        ["docker_imagenes"],           # a real rule that does not come back
        ["papelera"],                  # a real rule that is gone for good
    ])
    def test_rules_that_are_not_regenerating_engine_ids_are_rejected(self, tmp_path, monkeypatch, reglas):
        mgr = _make_manager(tmp_path, monkeypatch, reglas=MOTOR_FALSO + [
            _regla("rm -rf ~/victima", command="rm -rf ~/victima")])
        called = _recoger(monkeypatch)
        monkeypatch.setitem(AGENT_DEFINITIONS, "malo", {
            "name": "x", "description": "x", "interval_hours": 1, "reglas": reglas})
        for dry_run in (True, False):
            with pytest.raises(ValueError):
                mgr.run_agent("malo", dry_run=dry_run)
        assert called == []

    def test_a_command_as_agent_id_is_rejected(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        with pytest.raises(ValueError):
            mgr.run_agent("rm -rf ~/victima", dry_run=False)
        assert called == []


class TestGetAgents:
    def test_lists_rules_with_their_consequence_and_no_commands(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        agentes = {a["id"]: a for a in mgr.get_agents()}
        assert agentes["docker_pruner"]["reglas"] == [
            {"id": "docker_build", "consecuencia": "regenera"}]
        assert agentes["node_scout"]["reglas"] == []
        assert all("commands" not in a for a in agentes.values())


class TestRunAgentDryRun:
    def test_dry_run_does_not_execute(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        calls = _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner", dry_run=True)
        assert result["dry_run"] is True
        assert calls == [], "dry-run must not call subprocess.run"
        assert result["would_run"] == _esperados("cache_cleaner")
        assert result["freed"] == 0

    def test_default_is_dry_run(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner")  # no dry_run arg
        assert result["dry_run"] is True
        assert called == []

    def test_real_run_executes(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner", dry_run=False)
        assert result["dry_run"] is False
        assert called == _esperados("cache_cleaner")
        assert [r["regla"] for r in result["results"]] == ["caches_de_apps", "npm"]

    def test_real_run_preserves_state_bookkeeping(self, tmp_path, monkeypatch):
        """The pre-existing last_run/last_freed/total_freed/run_count bookkeeping
        must survive the dry_run refactor exactly as it worked before."""
        mgr = _make_manager(tmp_path, monkeypatch)
        _recoger(monkeypatch)
        result = mgr.run_agent("cache_cleaner", dry_run=False)
        state = mgr.agents_state["cache_cleaner"]
        assert state["run_count"] == 1
        assert "last_run" in state
        assert state["last_freed"] == result["freed"]
        assert state["total_freed"] == result["freed"]

        # A second real run should accumulate, not reset, total_freed/run_count.
        mgr.run_agent("cache_cleaner", dry_run=False)
        state = mgr.agents_state["cache_cleaner"]
        assert state["run_count"] == 2

    def test_unknown_agent_raises(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        try:
            mgr.run_agent("does_not_exist", dry_run=True)
            assert False, "expected ValueError"
        except ValueError:
            pass


class TestLogFailureDoesNotCrash:
    """Regression tests for the smoke-test bug: a leftover root-owned
    agents.log (e.g. from a previous `sudo make web`) makes _log() raise
    PermissionError on append. That must never bubble out of run_agent() --
    logging is best-effort, not a precondition for the operation it records.
    """

    def _break_log_open(self, monkeypatch):
        """Simulate the log file being unwritable (e.g. owned by root)."""
        real_open = open

        def _boom(path, *a, **k):
            if str(path) == str(agents_manager_module.AGENTS_LOG):
                raise PermissionError(13, "Permission denied", str(path))
            return real_open(path, *a, **k)

        monkeypatch.setattr(agents_manager_module, "open", _boom, raising=False)

    def test_dry_run_survives_log_permission_error(self, tmp_path, monkeypatch, capsys):
        mgr = _make_manager(tmp_path, monkeypatch)
        self._break_log_open(monkeypatch)

        result = mgr.run_agent("cache_cleaner", dry_run=True)

        assert result["dry_run"] is True
        assert result["would_run"] == _esperados("cache_cleaner")
        assert result["freed"] == 0
        # The failure should not be silent: a warning is printed.
        captured = capsys.readouterr()
        assert "Warning" in (captured.out + captured.err)

    def test_real_run_survives_log_permission_error(self, tmp_path, monkeypatch, capsys):
        mgr = _make_manager(tmp_path, monkeypatch)
        # Critical: never let a real destructive command execute in tests.
        called = _recoger(monkeypatch)
        self._break_log_open(monkeypatch)

        result = mgr.run_agent("cache_cleaner", dry_run=False)

        assert called == _esperados("cache_cleaner")
        assert result["dry_run"] is False
        assert "freed" in result
        captured = capsys.readouterr()
        assert "Warning" in (captured.out + captured.err)

    def test_log_permission_error_does_not_propagate_directly(self, tmp_path, monkeypatch):
        """Calling _log() directly with a broken file must not raise."""
        mgr = _make_manager(tmp_path, monkeypatch)
        self._break_log_open(monkeypatch)
        # Should not raise.
        agents_manager_module._log("this should not crash")

    def test_log_reraises_non_io_errors(self, tmp_path, monkeypatch):
        """Programming errors (e.g. TypeError) must not be silently swallowed --
        only I/O failures are best-effort."""
        mgr = _make_manager(tmp_path, monkeypatch)

        def _boom_typeerror(*a, **k):
            raise TypeError("boom")

        monkeypatch.setattr(agents_manager_module, "open", _boom_typeerror, raising=False)
        try:
            agents_manager_module._log("whatever")
            assert False, "expected TypeError to propagate"
        except TypeError:
            pass


class TestSaveStateFailureDoesNotCrash:
    """If ~/.disk-analyzer/agents.json can't be written (e.g. root-owned from
    a previous sudo run), the operation that triggered the save must still
    complete -- but unlike logging, losing state is consequential, so the
    failure must be surfaced rather than pretended-successful.
    """

    def _break_state_open(self, monkeypatch):
        real_open = open

        def _boom(path, *a, **k):
            if str(path) == str(agents_manager_module.AGENTS_FILE):
                raise PermissionError(13, "Permission denied", str(path))
            return real_open(path, *a, **k)

        monkeypatch.setattr(agents_manager_module, "open", _boom, raising=False)

    def test_toggle_agent_survives_save_state_permission_error(self, tmp_path, monkeypatch, capsys):
        mgr = _make_manager(tmp_path, monkeypatch)
        self._break_state_open(monkeypatch)

        # Must not raise.
        mgr.toggle_agent("cache_cleaner", True)

        captured = capsys.readouterr()
        assert "Warning" in (captured.out + captured.err)

    def test_toggle_agent_reports_persistence_failure(self, tmp_path, monkeypatch):
        """toggle_agent() must not silently pretend the change was saved when
        _save_state() fails -- the in-memory flip happened but would vanish
        on restart, and callers need to know that."""
        mgr = _make_manager(tmp_path, monkeypatch)
        self._break_state_open(monkeypatch)

        result = mgr.toggle_agent("cache_cleaner", True)

        assert result["state_saved"] is False
        # The in-memory toggle still took effect even though persistence failed.
        assert mgr.agents_state["cache_cleaner"]["enabled"] is True

    def test_toggle_agent_reports_persistence_success(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        result = mgr.toggle_agent("cache_cleaner", True)
        assert result["state_saved"] is True

    def test_real_run_survives_save_state_permission_error(self, tmp_path, monkeypatch, capsys):
        mgr = _make_manager(tmp_path, monkeypatch)
        called = _recoger(monkeypatch)
        self._break_state_open(monkeypatch)

        result = mgr.run_agent("cache_cleaner", dry_run=False)

        assert called == _esperados("cache_cleaner")
        # The run itself still completes and reports its result...
        assert result["dry_run"] is False
        assert "freed" in result
        # ...but the persistence failure must be surfaced, not hidden.
        assert result.get("state_saved") is False
        assert "warning" in result
        captured = capsys.readouterr()
        assert "Warning" in (captured.out + captured.err)

    def test_save_state_returns_false_on_failure(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        self._break_state_open(monkeypatch)
        assert mgr._save_state() is False

    def test_save_state_returns_true_on_success(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        assert mgr._save_state() is True


def _drive_scheduler_iterations(mgr, iterations, monkeypatch):
    """Run start_scheduler()'s infinite `while True: await sleep(); ...` loop
    for exactly `iterations` passes over the agent list, then break out via
    CancelledError -- same pattern test_terminal_api.py uses for the idle
    reaper's identical infinite-loop shape."""
    calls = {"sleep": 0}

    async def fake_sleep(_seconds):
        calls["sleep"] += 1
        if calls["sleep"] > iterations:
            raise asyncio.CancelledError()

    monkeypatch.setattr(agents_manager_module.asyncio, "sleep", fake_sleep)

    with pytest.raises(asyncio.CancelledError):
        asyncio.run(mgr.start_scheduler())


class TestSchedulerDryRunGuarantee:
    """Pins the most security-relevant line in this file: the unattended
    scheduler must NEVER execute a real (dry_run=False) agent command.
    Today, deleting `dry_run=True` from start_scheduler()'s
    `self.run_agent(agent_id, dry_run=True)` call breaks no test -- this
    closes that gap."""

    def test_scheduler_only_ever_calls_run_agent_with_dry_run_true(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        mgr.agents_state["cache_cleaner"] = {"enabled": True}

        calls = []

        def fake_run_agent(agent_id, dry_run=True):
            calls.append((agent_id, dry_run))
            return {"agent_id": agent_id, "dry_run": dry_run}

        monkeypatch.setattr(mgr, "run_agent", fake_run_agent)

        _drive_scheduler_iterations(mgr, iterations=1, monkeypatch=monkeypatch)

        assert calls, "expected the scheduler to call run_agent for an enabled agent"
        assert all(dry_run is True for _, dry_run in calls), (
            f"scheduler must only ever run agents in dry-run mode, got: {calls}"
        )


class TestSchedulerDryRunThrottling:
    """Regression test: an enabled agent used to get a fresh '[dry-run] ...'
    log line on every single hourly tick forever (dry-run never sets
    last_run, so the interval gate never trips) -- unbounded growth of
    agents.log and pure noise in /api/digest's log tail."""

    def test_repeated_ticks_do_not_call_run_agent_every_hour(self, tmp_path, monkeypatch):
        mgr = _make_manager(tmp_path, monkeypatch)
        mgr.agents_state["cache_cleaner"] = {"enabled": True}

        calls = []
        monkeypatch.setattr(
            mgr, "run_agent",
            lambda agent_id, dry_run=True: calls.append((agent_id, dry_run)) or {},
        )

        # cache_cleaner's interval_hours is 168 (weekly); drive 5 hourly
        # ticks. Without throttling this would call run_agent 5 times.
        _drive_scheduler_iterations(mgr, iterations=5, monkeypatch=monkeypatch)

        assert len(calls) == 1, (
            f"expected exactly one dry-run notice within the throttle window, got {calls}"
        )
