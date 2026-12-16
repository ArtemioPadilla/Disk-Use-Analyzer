# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Active Work: Roadmap

**Before starting work, read `docs/ROADMAP.md`** — epics, stories with acceptance
criteria, the recommended order, and the decisions still open. It links every
implementation plan (the planning documents are in Spanish).

- `docs/ROADMAP.md` — what exists, what is missing, in which order and why
- `docs/superpowers/plans/README.md` — detail of the phased improvement plan, and how to execute a plan
- `docs/superpowers/plans/2026-07-15-registro-ejecucion.md` — what was actually implemented, with commits and deviations

Current state: the improvement plan (phases 1–5), the menu-bar app's slice A and
the cleanup hardening plan are all merged to `main`, and so is phase 0 (repo
hygiene). **Nothing in the web UI deletes on one click.** Every cleanup button
(`ReverseView`, `QuickActions`, `DockerPanel`) only calls `pedirLimpieza()`
(`web/src/lib/limpieza.ts`), which opens the review sheet `RevisarLimpieza`; the
Cleanup page is that same component inline. It is the only component allowed to
call `run()` on the `useCleanupRunner` hook (a test in
`RevisarLimpieza.test.tsx` fails otherwise). The sheet groups actions by what the
user loses — the backend's `consecuencia` per rule (`CONSECUENCIAS` in
`disk_analyzer_core.py`): `regenera` / `redescarga` / `permanente`, plus
`solo_lista` for rules that only show a list and are never offered as cleanup.
Only `regenera` is pre-selected. A report without `efecto` (made before the
deletion gate) offers nothing to run. The runner credits savings by measuring
free disk space before and after — `rm -f` returns 0 whether it deleted
everything or nothing — and every "freed" figure shows that measurement, never
the estimate: if the measurement fails or times out the result is "sin medir"
(`space: null`), and the runner never even receives the estimate. `solo_lista`
rules link to `/files` filtered (`enlaceRevision`), and every "recoverable" total
in the web comes from `recuperable()` in `lib/limpieza.ts`; the engine's
`cache_size`/`recoverable_space` come from `cifras_de_lo_ofrecido()`, the same
criterion. Auth
is on by default: the server prints a link with a one-time token
(`http://localhost:8000/?token=...`) on startup, the frontend stores it in
`sessionStorage` and strips it from the URL, and a new token is minted on every
restart — reopen the printed link after restarting the server. Use `--no-auth`
to disable this on an isolated network.

## Safety invariant: the deletion gate

`analyzer/protection.py::puede_borrarse` is the whitelist that decides what an
automatic deletion may touch. It is **stricter and different** from
`is_protected_path`, which only says "this belongs to the OS".

Every path that reaches a deletion must pass it. It is installed at the four
places that delete:

- `analyzer/comandos.py` — `borrar_contenido`/`borrar_rutas` drop paths that
  fail the gate, so every generated shell command is filtered. Never build a
  deletion command by interpolating a path yourself; that is how a folder named
  `x' ; rm -rf victim ; '` came to execute arbitrary commands.
- `disk_analyzer.py::clean_cache` — bulk permanent deletion from the CLI.
- `disk_analyzer_web.py::_perform_cleanup_deletes` — bulk deletion from the API.
- `agents_manager.py::run_agent` — the background agents. An agent carries no
  command of its own: it names rule ids (`reglas`) of the engine's quick cleanup,
  and runs only the commands `DiskAnalyzerCore.limpieza_rapida()` gives for them
  right now: path deletions built and filtered by `analyzer/comandos.py`, or the
  engine's fixed tool commands (`brew cleanup`, `npm cache clean`, `docker builder
  prune`). Only `regenera` rules, never one that needs a password; a definition
  with `commands`, or an id that is not a `regenera` rule, raises before anything
  runs.

`/api/files/delete` deliberately still uses `is_protected_path`: it is a
single file the user picked, and on macOS it moves to the Finder trash. The HTML
report's duplicates script is the other exception: it deletes the user's own
files without `puede_borrarse`, each line guarded by `comandos.borrar_duplicado`
(a `cmp` against the kept copy when the script runs). The report's other `rm`
commands (`delete_cmd`, the CLI's suggestions) go through `comandos.borrar_fichero`
and the gate, so they only exist for files inside a known cache.

The gate is a whitelist that ends in "no". It refuses a path with an unexpanded
`~`; `comandos.py` expands `~` before asking, so what the gate approves is what
runs.

The gate has a second axis for what projects rebuild, which lives in arbitrary
folders: `protection.py::es_artefacto`, which only counts inside the home's
project folders (not `~/Library`, not hidden top-level folders): where the
Projects inventory looks. There `node_modules` passes by name alone. The
others need evidence beside the name: `target` needs a `Cargo.toml`, `.next` a
`package.json`, `.venv`/`venv` a `pyvenv.cfg` inside. `dist` and `build` stay out on
purpose, because nothing tells them from the user's data. There is one exception to
the gate, a fixed command for `/Library/Developer/CoreSimulator/Caches` that runs with
macOS's administrator dialog; the app checks it against its own closed list
(`CON_ADMIN` in `liberar.rs`) before asking for a password.

Git worktrees never go through a path deletion: only `git worktree remove` without
`--force`, after checking again that the commit is merged.

**Two rules that exist because breaking them cost real data:**

1. **No cleanup rule filters by `cache_types` alone — always scope by path too.**
   A rule filtered by `type == XCODE` and shipped deleting the user's
   `.xcarchive` files (signed builds and dSYMs, which never regenerate) with a
   description that read "they regenerate when you build".
2. **`cache_types.classify()` must never see the username.** It matches
   substrings, so a user named `logan` had `~/Downloads` classified as system
   logs — and `make clean-cache` deleted it permanently.

## Public repo: no measured data

Nothing measured on a real machine goes in issues, PRs, commits, comments or docs:
no sizes, no project, app or file names, not even as "on a real machine, N GB".

## Build and Test Commands

```bash
# Verify installation and dependencies
make check

# Run standard disk analysis
make analyze

# Quick analysis (files > 50MB only)
make quick

# Full analysis with HTML report generation
make full

# Generate HTML report
make report

# Test cleanup (ALWAYS use dry-run first)
make clean-preview

# Test on a specific small directory
make custom path=./test min_size=1

# Web interface
make install-web    # Install Python + Node dependencies, build frontend
make web            # Start server (auto-builds frontend if needed)
make web-dev        # Dev mode with hot-reload
make web-build      # Just build the Astro frontend

# Backend tests
python -m pytest tests/ -v

# Frontend tests
cd web && npm test
```

## Project Overview

This is a **macOS Disk Usage Analyzer** - a powerful standalone Python tool for analyzing disk usage on macOS systems with advanced visualization capabilities, smart cleanup recommendations, and special support for Docker resources. The tool generates beautiful interactive HTML reports with tabbed navigation and category-specific analysis.

## Repository Structure

```
├── disk_analyzer.py        # Main CLI tool (~2,600 lines, no dependencies)
├── disk_analyzer_core.py   # Core analysis logic (shared module)
├── disk_analyzer_gui.py    # GUI interface (CustomTkinter)
├── disk_analyzer_web.py    # Web interface (FastAPI backend + serves Astro frontend)
├── pty_manager.py          # PTY session manager for web terminal feature
├── Makefile                # User-friendly command interface
├── Makefile.cross-platform # Cross-platform Makefile variant
├── requirements.txt        # GUI dependencies
├── requirements-web.txt    # Web interface dependencies
├── web/                    # Astro + React frontend (new)
│   ├── astro.config.mjs    # Astro config with React integration
│   ├── package.json        # Node.js dependencies
│   ├── src/
│   │   ├── layouts/        # MainLayout.astro, global CSS
│   │   ├── pages/          # index, files, cleanup, export, history, monitor, projects, digest, settings
│   │   ├── components/     # React islands (StatsCards, FileTable, FloatingTerminal, etc.)
│   │   ├── hooks/          # useCleanupRunner (only RevisarLimpieza calls run), useTerminal
│   │   └── lib/            # api.ts, events.ts, format.ts, categories.ts, limpieza.ts
│   └── dist/               # Built static files (served by FastAPI)
├── desktop/                # macOS menu-bar app (Tauri 2 + Rust)
│   └── src-tauri/src/      # lib.rs, muestreo.rs, panel.rs, reglas.rs… (see Menu-bar app)
├── tests/                  # Backend tests (PTY manager + terminal API)
├── static/                 # Legacy web static assets (fallback)
├── docs/                   # Documentation
│   ├── FAQ.md              # Frequently Asked Questions
│   ├── examples/           # Usage examples
│   └── superpowers/plans/  # Phased improvement plan (start at README.md)
└── utils/                  # Helper scripts
```

## Code Style and Conventions

- **Language**: User-facing CLI/GUI messages are in Spanish; code comments and documentation in English
- **Type Hints**: Use Python type hints for all function signatures
- **No External Dependencies**: Core CLI (`disk_analyzer.py`) uses only Python standard library
- **Single Class Design**: Main logic is in the `DiskAnalyzer` class
- **Safety First**: All destructive operations require confirmation and support dry-run mode

## Key Commands

### Development and Testing
```bash
# Check dependencies and verify installation
make check

# Run standard disk analysis
make analyze

# Quick analysis (files > 50MB)
make quick

# Full analysis with HTML report
make full

# Generate HTML report (runs full analysis)
make report
```

### Cleanup Operations
```bash
# Preview what can be cleaned (dry-run mode - ALWAYS use first)
make clean-preview

# Clean system cache
make clean-cache

# Clean Docker resources
make clean-docker

# Clean everything (cache + Docker)
make clean-all
```

### Custom Analysis
```bash
# Analyze specific path
make custom path=/path/to/analyze min_size=100

# Analyze common directories
make apps        # /Applications
make downloads   # ~/Downloads
make dev         # ~/Developer
make documents   # ~/Documents
```

## Architecture

The project has three interfaces: CLI, GUI, and Web.

### CLI (no dependencies)
- **`disk_analyzer.py`** (2,644 lines) - Standalone analysis + HTML report generation
- **`Makefile`** - User-friendly command interface

### Web Interface (Astro + React + FastAPI)
- **`disk_analyzer_web.py`** - FastAPI backend: REST API, WebSocket progress streaming, terminal PTY endpoints, serves the Astro build from `web/dist/`
- **`analyzer/historial.py`** - reads the menu-bar app's `historial.sqlite` read-only (`mode=ro` + `query_only`) for `GET /api/monitor/series?metrica=&rango=24h|7d|30d&volumen=`. Metrics: disk, memory and CPU, plus battery, CPU temperature and network down/up (recorded once a minute while history is on, only what was measured). Enabled only with `--historial <ruta>` (the app passes it); without it the endpoint answers 404. Missing buckets are sleep: they come back as `v: null` gap markers, never zeros, and the `/monitor` page keeps them as gaps
- **`disk_analyzer_core.py`** - Shared analysis engine used by the web backend
- **`pty_manager.py`** - Manages pseudo-terminal sessions for the floating terminal feature (spawns shells via `pty.openpty()`, streams I/O over WebSocket)
- **`web/`** - Astro 4 + React 18 frontend with islands architecture:
  - Static Astro pages for layout/navigation (Sidebar, TopBar)
  - React islands for interactive components (charts, file table, terminal)
  - `@xterm/xterm` for the floating terminal emulator
  - `plotly.js` for treemap/donut charts
  - `@tanstack/react-virtual` for virtual-scrolling the file table
- **Build:** `cd web && npm run build` → static files in `web/dist/` → served by FastAPI
- **Dev mode:** `make web-dev` runs Astro dev server (port 3000) with Vite proxy to FastAPI (port 8000)
- **Auth:** on by default. All `/api/*` routes require the `X-Auth-Token` header; both WebSockets require `?token=`. CORS is restricted to the dev origins (`localhost:3000`, `127.0.0.1:3000`), not `*`. A fresh token is generated on each server start and printed as part of the access URL; the frontend reads it from the URL once, stores it in `sessionStorage`, and strips it from the address bar. `--no-auth` disables all of it for an isolated network. Caveats: the WebSocket token travels in the query string over plain `ws://` (browsers can't set WS headers) and can land in the `uvicorn` access log; the PTY terminal's dangerous-command blocklist only checks the initial command, not what you type interactively afterward; `/docs` and `/openapi.json` are not behind auth. Background agents (`agents_manager.py`) are simulate-by-default — `POST /api/agents/{id}/run` only executes with `?confirm=true`, and the scheduler stays permanently dry-run.

### Menu-bar app (Tauri 2 + Rust)

- **`desktop/src-tauri/src/`** — a macOS status-bar app showing live disk usage,
  with a webview panel anchored to the icon (left click) and the native menu (right click):
  - Tray and menu: `lib.rs` (tray, menu, the consumer thread that handles every
    reading), `anillo.rs` (draws the live ring), `barra.rs` (the status item's own
    button: VoiceOver label, two-line title), `plantilla.rs` (the label template:
    `$libre`, `$lectura`, `$cpu%`…), `item_actividad.rs` (optional second item with
    disk rates), `menu_nativo.rs` (what Tauri's menu API cannot do: bold titles,
    readable info rows, aligned figures, category dots and the cleanup's progress
    bar, written on the `NSMenu`; call `aplicar` after changing any menu text),
    `ajustes.rs` (prefs, export/import), `dialogo.rs` (an `NSAlert` with a text field),
    `primera_vez.rs` (first-run welcome, Ajustes › Secciones)
  - Readings: `muestreo.rs` (the `Lector` trait and the scheduler: each reader
    runs at its own interval, faster only while something shows it — see
    `Demanda`), `disk.rs`, `estado.rs` (ok/aviso/critico), `categorias.rs` (splits
    used space into categories without triggering TCC prompts), `memoria.rs` (swap
    and the app holding it), `volumenes.rs` + `volumenes_app.rs` (every mounted
    volume, its submenu), `actividad.rs` (read/write rates per physical disk),
    `procesos.rs` (who reads and writes, per app), `ram.rs`, `cpu.rs`, `smart.rs`
    (NVMe health), `desglose.rs` (what "Sistema y otros" is made of; read-only),
    `bateria.rs` (charge, time left and health of the battery; `None` on a desktop;
    read every minute with the panel closed only while a battery rule is on or history records),
    `bluetooth.rs` (device batteries from the IORegistry; headphones through
    `system_profiler` only with Ajustes › Sistema › "Incluir auriculares", off by
    default), `ioreg.rs` (registry properties as plain values, for pure parsing),
    `red.rs` (network rates per interface, the primary interface, its addresses and
    router), `latencia.rs` (unprivileged ICMP echo to the router), `red_apps.rs`
    (`nettop`, per app, only while the Red tab is open), `red_opciones.rs` +
    `red_menu.rs` (public IP and Wi-Fi name: Ajustes › Red, off by default, because
    one calls an outside service and the other asks for Location permission),
    `sensores.rs` (S5: temperatures grouped as CPU/cores/GPU/chip/SSD/battery and
    fans; Sistema tab, `$temp`), `gpu.rs` (S6: GPU use per accelerator, and on Apple
    Silicon GPU and Neural Engine watts; CPU tab, `$gpu%`). Private APIs, all looked
    up at run time with `dlopen`/`dlsym` so a missing symbol means "no reading", never
    a launch failure, and only on Apple Silicon: `IOHIDEventSystemClientCreate`,
    `…SetMatching`, `…CopyServices`, `IOHIDServiceClientCopyProperty`,
    `IOHIDServiceClientCopyEvent`, `IOHIDEventGetFloatValue` (IOKit) and
    `IOReportCopyChannelsInGroup`, `IOReportCreateSubscription`,
    `IOReportCreateSamples`, `IOReportChannelGet{Group,ChannelName,UnitLabel}`,
    `IOReportSimpleGetIntegerValue` (`/usr/lib/libIOReport.dylib`). The SMC
    (`AppleSMC` user client, both architectures) is undocumented but reached through
    public IOKit calls, and only ever read: `sensores::Orden` has no write variant.
  - Memory of the past: `historial.rs` + `historial.sql` (SQLite, written by one
    thread; the web's `/monitor` reads it read-only), `prediccion.rs` ("se llena en…")
  - Alerts: `reglas.rs` (the alert rules, `reglas.json` in the app's config dir;
    the battery metric only holds while discharging, and its default rules are off;
    edited at `/settings#avisos`; defaults in `reglas-por-defecto.json`, which the
    Python and web tests pin too), `crecimiento.rs` (who wrote the most when free
    space falls fast), `avisos.rs` (disk-health notifications), `notificar.rs`
    (`UNUserNotificationCenter`, and what a click opens)
  - Cleanup and the engine: `analisis.rs` (runs the Python engine as a child
    process), `liberar.rs` (the category submenus and "Liberar lo seguro": lists what
    `disk_analyzer.py --limpieza-rapida` offers, confirms with a native dialog, runs
    it, notifies the measured savings — it never builds a deletion command itself),
    `seguro.rs` (E4.6: the check boxes of "Liberar lo seguro"'s dialog, built in
    `dialogo.rs`, and the rule ids left unchecked, kept in `ajustes.rs`; pure),
    `progreso.rs` (the status lines during a scan), `servidor.rs` (the bundled web
    server), `monitor.rs` (Activity Monitor on a given tab), `actualizar.rs`
    (updates: Ajustes › Actualizaciones, the panel's footer)
  - The panel: `panel.rs` (the window), `estado_panel.rs` (`EstadoPanel`, all it
    receives), `vista.rs` (what the menu offers right now), `iconos.rs` (app icons by
    opaque id). Frontend in `web/src/panel/`, built to `web/dist-panel/`.
- **Panel rules.** The webview never gets a path or a command, and never sends
  one back. `EstadoPanel` carries names, figures and opaque tokens
  (`vista::opaco` of a menu id); a token the panel sends is resolved by
  `vista::resolver` against the ids the menu offers *right now* (`Vista::poner_grupo`),
  and an action not offered there does not run. `estado_panel::rutas_o_comandos`, run in its tests, scans
  every string of `EstadoPanel` for anything that reads as a path or a command.
  Something not measured is `null`, never `0`; gaps in a series (the Mac slept)
  stay gaps.
- **Language.** Every text the app shows goes through `textos.rs`: `t("…")` and
  `tf("… {} …", &[…])`, keyed by the Spanish text, with the English in the one
  `EN` table. The language comes from the Mac's first preferred language ("es…"
  is Spanish, anything else English), set once at the start of `setup` before any
  menu is built. Menu ids never change with it (`Categoria::id_menu`). A test scans
  every `src/*.rs` and fails if a literal passed to `t`/`tf` has no English entry
  or the `{}` counts differ; texts kept in tables are checked by their module's
  own test. Decimals go through `textos::decimal` (comma in Spanish, point in
  English). Logs, ids, file names and the engine's own texts stay untranslated.
- **Build:** `cd desktop && npm run tauri build -- --bundles app`
- **Tests:** `cargo test --manifest-path desktop/src-tauri/Cargo.toml` (also run by `make test`)
- **Bundled engine:** the `.app` ships its own trimmed CPython
  (python-build-standalone), a copy of the analysis engine, and the whole web
  server (FastAPI/uvicorn plus the built Astro frontend), so it needs neither
  this repo nor a system Python. Those ~77 MB are **not in git** — run
  `./desktop/tools/preparar-motor.sh` before `npm run tauri build`, or the
  `.app` builds without an engine.
- **"Abrir analizador completo" starts that bundled server** and opens the
  browser on it, passing `--host 127.0.0.1`: the web UI includes a terminal
  running with the user's privileges, so a menu click must not publish it to
  the LAN. `disk_analyzer_web.py` still defaults to `0.0.0.0` — that is the
  documented `make web` behaviour and tests pin both halves.
- **Two things that will surprise you:** the app falls back to
  `venv-web/bin/python` when no bundled engine is found, which means a broken
  packaging looks fine on a dev machine — check with
  `ps -ax -o command | grep disk_analyzer.py` which interpreter actually runs.
  And it is **not notarized**, so Gatekeeper blocks a double click
  (right-click → Open). Without the self-signed "Disk Analyzer Dev"
  certificate in the keychain, `empaquetar-release.sh` signs ad hoc and the
  Full Disk Access grant breaks on every rebuild; with it, the grant survives.
  Both have runbook entries: `docs/runbooks/app-bandeja.md`, which also covers
  Intel builds (`--arch x86_64`), releases and the Homebrew cask.
- **Updates** (`actualizar.rs`, `tauri-plugin-updater`): off unless
  `tauri.conf.json` carries the public key and the app runs from a `.app`; off
  means it never contacts GitHub. It only checks; installing always asks
  first. `createUpdaterArtifacts` lives in `tauri.actualizador.conf.json`, used
  only when the signing key is set, so a plain `tauri build` keeps working.
- `analisis.rs` uses POSIX process groups and signals, so it **only compiles on Unix**.

### GUI (CustomTkinter, legacy)
- **`disk_analyzer_gui.py`** - Desktop GUI using CustomTkinter

### Key Components in disk_analyzer.py

1. **DiskAnalyzer class** - Main analysis engine with methods for:
   - `analyze_directory()` - Recursive directory scanning using real disk blocks
   - `analyze_docker()` - Docker resource analysis with improved parsing
   - `generate_html_report()` - Interactive report with tabbed navigation
   - `clean_cache()`, `clean_docker()` - Cleanup functionality
   - `_prepare_sankey_data_by_category()` - Multi-category Sankey visualization
   - `_get_category_details()` - Category-specific file analysis
   - `_generate_category_cleanup_commands()` - Smart cleanup suggestions

2. **Advanced Visualization Features**:
   - **Tabbed Sankey Diagrams**: Separate views for each category (Development, Docker, Library, etc.)
   - **Enhanced Disk Usage Bar**: Segmented bar showing category breakdown with icons
   - **Category-Specific Analysis**: Detailed file lists, cleanup commands per category
   - **Interactive Elements**: Hover effects, smooth transitions, lazy loading

3. **Report Generation**:
   - Embeds Chart.js and Plotly.js for rich visualizations
   - Responsive design with modern UI
   - Offline viewing capability
   - Export to JSON for further processing

4. **Safety Features**:
   - Always requires confirmation before deletion
   - Supports dry-run mode for all cleanup operations
   - Never deletes critical system files
   - Risk levels for cleanup commands (Low/Medium/High)

## Important Notes

- **Language**: Documentation and user-facing messages are in Spanish
- **Platform**: macOS-specific (uses macOS paths and commands)
- **Python Version**: Requires Python 3.6+ with type hints
- **No pip install needed**: Core CLI uses only standard library modules
- **Docker**: Optional dependency for Docker analysis features
- **Permissions (sudo)**: Scanning `~/` works without sudo — you own your home directory. Scanning `/` or `/Library` requires `sudo` for full visibility; without it, restricted directories are skipped and the report shows a "Sin permisos (sudo)" gap. Use `sudo make full path=/` or `sudo make web` for complete system scans. **Warning**: `sudo make web` gives the floating terminal root access — only use on a trusted LAN. Token auth (see above) gates who can reach that terminal and the agents endpoints at all, but anyone holding the printed token has full access to both, so treat the token link itself as root-equivalent on that LAN.

## Testing Changes

When modifying the code:
1. Always test with dry-run first: `make clean-preview`
2. Test analysis on a small directory first: `make custom path=./test min_size=1`
3. Verify HTML report generation: `make report`
4. Check that all Makefile commands still work after changes

When modifying the web interface:
1. Run backend tests: `python -m pytest tests/ -v`
2. Run frontend tests: `cd web && npm test`
3. Build the frontend: `cd web && npm run build`
4. Verify FastAPI serves all pages: start server and check `/`, `/files`, `/cleanup`, `/export`, `/history`, `/monitor`
5. Test terminal: click "Terminal" button, verify shell spawns and accepts input
6. If you add a cleanup button, call `pedirLimpieza()` (`web/src/lib/limpieza.ts`) — never `useCleanupRunner().run` or `api.createTerminal` directly. The review sheet is the only thing that runs cleanup; the runner behind it measures the savings a command actually produced and serializes commands through the one visible PTY

## Known Issues & Limitations

- **Template String Escaping**: When embedding JavaScript template literals in Python f-strings, Plotly template syntax like `%{label}` must be escaped as `%{{label}}` to avoid Python format string errors.
- **Empty Reports**: The `--quick` flag was removed from the Makefile's `report` command as it would skip analysis and generate empty reports. Always run analysis before generating reports.
- **Duplicate Methods**: Be careful not to create duplicate method definitions. If a method appears incomplete due to a docstring error, verify the method structure before adding code.
- **Large Directory Timeouts**: Full home directory analysis may timeout on systems with >500k files. Use `make quick` or analyze specific directories instead.
- **Category Detection**: Some directories may be miscategorized. The algorithm uses path patterns which may not always be accurate.

## Recent Features & Fixes

### New Features (2025)

- **Tabbed Sankey Navigation**: Multiple Sankey diagrams with tabs for different categories:
  - Vista General (Overview) - Complete directory analysis
  - Desarrollo - Development files (.continue, repos, node_modules)
  - Docker - Docker-specific resources
  - Library - System libraries and caches
  - Documents - User documents
  - Otros - Uncategorized large directories
  
- **Enhanced Disk Usage Bar**: Segmented visualization showing:
  - Category breakdown with colors matching the main UI
  - Hover effects and tooltips
  - Icons for each category
  - Responsive legend with usage details

- **Category-Specific Analysis**: Each tab now shows:
  - Smart cleanup commands with risk levels
  - Top files in that category
  - File type distribution
  - Estimated recoverable space

- **Performance Optimizations**:
  - Lite mode for directories with >100k files
  - Lazy loading for Sankey diagrams
  - Limited directory depth to prevent timeouts

### Hosted Web UI (2026)

- **Astro + React Frontend**: Modern web UI with pages for Dashboard, File Browser, Cleanup, Export, History, Monitor (the menu-bar app's recorded history), Projects and Digest, using Astro's island architecture with React for interactive components
- **Floating Terminal**: xterm.js-based terminal overlay that connects via WebSocket to server-side PTY sessions. Users can run cleanup commands directly from the browser.
- **PTY Manager**: Backend module (`pty_manager.py`) that spawns pseudo-terminal sessions with safety limits (blocked dangerous commands, max 3 concurrent sessions, idle timeout, command logging)
- **Background Task Execution**: Analysis runs in background with real-time progress via WebSocket. Cleanup commands execute in the floating terminal while users continue browsing.
- **Virtual-Scroll File Browser**: File table using `@tanstack/react-virtual` for efficient rendering of 100k+ files with search, sort, and bulk delete
- **Review before cleanup**: every cleanup opens one review sheet, grouped by consequence (comes back by itself / download again / gone for good), with measured results per item
- **Session History**: Past analysis sessions persisted and reloadable
- **Export Options**: Standalone HTML report, JSON, and CSV export from the web UI
- **Dark Mode**: System-aware theme toggle with localStorage persistence
- **LAN Access**: Server binds to `0.0.0.0:8000`, accessible from any device on the network

### Bug Fixes (2026)

- **APFS Double-Counting**: Skip firmlink mirrors (`/System/Volumes/Data`, `/VM`, `/Preboot`, etc.) that caused 2x inflated totals when scanning `/`
- **Category Double-Counting**: Disk usage bar uses direct children of start_path with container expansion, preventing nested directory inflation
- **Protected Path System**: System files, app internals (`.app/Contents/`, `.AppBundle/`), swap, sleepimage are marked with 🔒 Sistema badge and disabled checkboxes. Uses `startswith()` prefix matching (not substring) to avoid false positives
- **Sankey Flow Conservation**: Residual "otros" nodes ensure inflow==outflow at every node; explicit x/y positioning eliminates line crossings
- **System Volume Accounting**: Uses `diskutil apfs list` to precisely measure VM, Preboot, Recovery, System volumes. Remaining gap labeled "Sin permisos (sudo)" with actionable hint
- **Disk Bar 100% Cap**: `segment_width = min(percent, remaining)` prevents CSS overflow
- **macOS `du` Compatibility**: `du -sk` (POSIX) instead of `du -sb` (GNU-only), which was silently returning 0 for all cache locations
- **`clean_cache` Dry-Run**: Now accumulates sizes correctly instead of always reporting "0 B"
- **Select All / Delete Script**: `toggleAll` skips disabled checkboxes; `generateScript` skips empty commands
- **Docker Double-Count in Bar**: Only adds Docker stats if not already covered by directory scan
- **CLI Directory Paths**: Fixed `.replace(str(self.start_path), '.')` replacing all `/` with `.` when scanning `/`
- **Sudo Hint**: Only shown when scanning root-level paths with real permission errors (not for `~/Documents`)
- **Actionable Recommendations**: Detects Homebrew caches, Simulator caches with specific cleanup commands (`brew cleanup --prune=all`, `xcrun simctl delete unavailable`)

### Older Bug Fixes

- **Sankey Diagram Missing**: Fixed by removing a duplicate `generate_html_report` method that was overriding the correct implementation with Sankey support.
- **Disk Space Calculation**: Fixed major issue where analysis reported much more space than actually used:
  - Now uses `st_blocks * 512` to get real disk usage instead of logical file size
  - Excludes Docker.raw sparse files
  - Doesn't follow symbolic links to avoid counting files multiple times
- **APFS Disk Usage**: Fixed calculation to use `total - available` instead of reading used directly from df, as APFS reports purgeable space incorrectly
- **Docker Size Parsing**: Fixed parsing of Docker sizes with 'kB' units and improved error handling