#!/usr/bin/env python3
"""
Disk Analyzer Web API
FastAPI-based web interface for disk analysis
"""

import os
import sys
import uuid
import asyncio
import json
import math
import re
import shutil
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Dict, List, Literal, Optional, Any, Union
from concurrent.futures import ThreadPoolExecutor
import threading

import secrets
import sqlite3

from fastapi import FastAPI, WebSocket, WebSocketDisconnect, HTTPException, BackgroundTasks, Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.staticfiles import StaticFiles
from fastapi.responses import FileResponse, JSONResponse, Response
from starlette.responses import JSONResponse as _StarletteJSONResponse
from pydantic import BaseModel, ConfigDict, Field, ValidationError
import uvicorn

# Import our core analyzer
from disk_analyzer_core import DiskAnalyzerCore, MB, GB, IS_MACOS, IS_WINDOWS
from analyzer.protection import is_protected_path, puede_borrarse
from analyzer import historial
from analyzer import textos
from pty_manager import PTYManager
from agents_manager import AgentsManager
from persona_detector import detect_personas, generate_persona_recommendations

# Create FastAPI app
app = FastAPI(
    title="Disk Analyzer API",
    description="Web API for cross-platform disk space analysis",
    version="1.0.0"
)

# --- Auth configuration (read at module import so the uvicorn reload worker sees it) ---
NO_AUTH = os.environ.get("DISK_ANALYZER_NO_AUTH") == "1"
AUTH_TOKEN = None if NO_AUTH else os.environ.get("DISK_ANALYZER_TOKEN")


def _token_is_valid(provided: str | None) -> bool:
    if NO_AUTH:
        return True
    if not AUTH_TOKEN or not provided:
        return False
    # secrets.compare_digest() raises TypeError on `str` arguments containing
    # non-ASCII characters. Starlette decodes request headers as latin-1, so
    # a hostile "X-Auth-Token" header (or WS "token" query param) containing
    # non-ASCII bytes reaches this function as a `str` that trips that
    # restriction -- an unauthenticated crash on the very function whose job
    # is rejecting hostile input. Comparing as bytes sidesteps the ASCII-only
    # restriction entirely and still runs in constant time.
    try:
        return secrets.compare_digest(
            provided.encode("utf-8", "surrogateescape"),
            AUTH_TOKEN.encode("utf-8", "surrogateescape"),
        )
    except TypeError:
        return False


def require_token(request: Request) -> None:
    """Reusable validation for the HTTP auth gate (WS variant is Task 2)."""
    if NO_AUTH:
        return
    provided = request.headers.get("X-Auth-Token")
    if not _token_is_valid(provided):
        raise HTTPException(status_code=401, detail="Token inválido o ausente")


@app.middleware("http")
async def auth_middleware(request: Request, call_next):
    """Require a valid token for /api/* routes; static/SPA routes stay open."""
    if request.url.path.startswith("/api/"):
        try:
            require_token(request)
        except HTTPException as exc:
            return _StarletteJSONResponse(
                {"detail": exc.detail}, status_code=exc.status_code
            )
    return await call_next(request)


# CORS: only the Astro dev server needs cross-origin access (make web-dev).
# In production the frontend is served same-origin from web/dist/.
# Registered AFTER auth_middleware so it becomes the OUTERMOST layer (Starlette
# executes middleware in reverse registration order) — this way CORS headers
# are attached even to 401 responses short-circuited by the auth gate, which
# the dev browser needs to be able to read the rejection at all.
app.add_middleware(
    CORSMiddleware,
    allow_origins=["http://localhost:3000", "http://127.0.0.1:3000"],
    allow_credentials=False,
    allow_methods=["GET", "POST", "PUT", "DELETE"],
    allow_headers=["X-Auth-Token", "Content-Type"],
)

# Global storage for analysis sessions
analysis_sessions: Dict[str, Dict] = {}
websocket_connections: Dict[str, List[WebSocket]] = {}
executor = ThreadPoolExecutor(max_workers=4)

# Terminal management
pty_manager = PTYManager(max_sessions=3, idle_timeout=600)

# Handle to the idle-terminal reaper task (set at startup; kept for testability)
_idle_reaper_task = None

# Background agents
agents_manager = AgentsManager()

# Session persistence
SESSIONS_FILE = Path("sessions_metadata.json")
RESULTS_DIR = Path.home() / ".disk-analyzer" / "results"
try:
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
except OSError as e:
    # ~/.disk-analyzer can be root-owned (e.g. left behind by a previous
    # `sudo make web` run) while results/ doesn't exist yet under it -- mkdir()
    # then raises PermissionError at *import time*, which crashes the server
    # before it can bind a socket (and crash-loops the uvicorn --reload
    # worker). save_analysis_results()/load_analysis_results() already
    # degrade gracefully (best-effort try/except) when RESULTS_DIR isn't
    # writable, so it's safe to just warn here and let the server boot
    # without result persistence.
    print(f"Warning: No se pudo crear {RESULTS_DIR}: {e}. Los resultados de análisis no se guardarán en disco.")
MAX_STORED_RESULTS = 10

def save_session_metadata():
    """Save session metadata to disk"""
    try:
        metadata = []
        for session_id, session in analysis_sessions.items():
            # Only save basic metadata, not results
            meta_entry = {
                "id": session_id,
                "status": session["status"],
                "paths": session["paths"],
                "started_at": session["started_at"],
                "completed_at": session.get("completed_at"),
                "error": session.get("error")
            }
            if session.get("disk_used") is not None:
                meta_entry["disk_used"] = session["disk_used"]
            if session.get("disk_total") is not None:
                meta_entry["disk_total"] = session["disk_total"]
            metadata.append(meta_entry)
        
        with open(SESSIONS_FILE, "w") as f:
            json.dump(metadata, f)
    except Exception as e:
        print(f"Error saving session metadata: {e}")

def load_session_metadata():
    """Load session metadata from disk"""
    try:
        if SESSIONS_FILE.exists():
            with open(SESSIONS_FILE, "r") as f:
                metadata = json.load(f)

            for session_meta in metadata:
                session_id = session_meta["id"]
                status = session_meta["status"]
                # A restored "running" session has no in-flight task backing
                # it after a server restart, so it would hang forever.
                if status == "running":
                    status = "interrupted"
                # Restore session without results
                analysis_sessions[session_id] = {
                    "id": session_id,
                    "status": status,
                    "progress": 100 if status == "completed" else 0,
                    "current_path": "",
                    "paths": session_meta["paths"],
                    "started_at": session_meta["started_at"],
                    "completed_at": session_meta.get("completed_at"),
                    "results": None,  # Results loaded on demand
                    "error": session_meta.get("error"),
                    "disk_used": session_meta.get("disk_used"),
                    "disk_total": session_meta.get("disk_total")
                }
    except Exception as e:
        print(f"Error loading session metadata: {e}")


def save_analysis_results(session_id: str, results: list):
    """Save full analysis results to disk."""
    try:
        result_file = RESULTS_DIR / f"{session_id}.json"
        with open(result_file, 'w') as f:
            json.dump(results, f)
        # Prune old results
        result_files = sorted(RESULTS_DIR.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        for old_file in result_files[MAX_STORED_RESULTS:]:
            old_file.unlink()
    except Exception as e:
        print(f"Warning: Could not save results for {session_id}: {e}")


def load_analysis_results(session_id: str) -> list | None:
    """Load analysis results from disk."""
    try:
        result_file = RESULTS_DIR / f"{session_id}.json"
        if result_file.exists():
            with open(result_file, 'r') as f:
                return json.load(f)
    except Exception as e:
        print(f"Warning: Could not load results for {session_id}: {e}")
    return None

# Pydantic models for API
class AnalysisRequest(BaseModel):
    paths: List[str] = Field(..., description="Paths to analyze")
    min_size_mb: float = Field(10, description="Minimum file size in MB")
    categories: Dict[str, bool] = Field(
        default_factory=lambda: {
            "cache": True,
            "development": True,
            "docker": True,
            "media": True,
            "downloads": True,
            "temp": True
        }
    )

class AnalysisResponse(BaseModel):
    id: str
    status: str
    message: str

class CleanupRequest(BaseModel):
    paths: List[str] = []
    categories: List[str] = []  # empty list means "all categories"
    dry_run: bool = True

class TerminalCreateRequest(BaseModel):
    command: Optional[str] = None

class TerminalResizeRequest(BaseModel):
    cols: int
    rows: int

class DeleteFileRequest(BaseModel):
    path: str = Field(..., description="Path of the file to delete")

# Serve new Astro frontend from web/dist/ if it exists, else fall back to static/
astro_dist = Path(__file__).parent / "web" / "dist"
static_dir = Path(__file__).parent / "static"

if astro_dist.exists():
    app.mount("/static", StaticFiles(directory=str(static_dir)), name="legacy_static")
    # Mount Astro's built assets (CSS, JS, etc.)
    astro_assets = astro_dist / "_astro"
    if astro_assets.exists():
        app.mount("/_astro", StaticFiles(directory=str(astro_assets)), name="astro_assets")
else:
    if not static_dir.exists():
        static_dir.mkdir(exist_ok=True)
    app.mount("/static", StaticFiles(directory=str(static_dir)), name="static")

@app.get("/", include_in_schema=False)
async def serve_root():
    """Serve the Astro index or legacy index."""
    astro_index = Path(__file__).parent / "web" / "dist" / "index.html"
    if astro_index.is_file():
        return FileResponse(str(astro_index))
    return FileResponse(str(Path(__file__).parent / "static" / "index.html"))

@app.get("/api/system/info")
async def get_system_info():
    """Get system information"""
    import platform
    import shutil
    
    # Get disk usage for root
    if platform.system() == "Windows":
        usage = shutil.disk_usage("C:\\")
    else:
        usage = shutil.disk_usage("/")
    
    return {
        "platform": platform.system(),
        "platform_version": platform.version(),
        "python_version": platform.python_version(),
        "hostname": platform.node(),
        "disk_usage": {
            "total": usage.total,
            "used": usage.used,
            "free": usage.free,
            "percent": (usage.used / usage.total * 100) if usage.total > 0 else 0
        },
        "default_min_size_mb": getattr(app.state, 'default_min_size_mb', 10),
    }

@app.get("/api/system/drives")
async def get_drives():
    """Get available drives/mount points"""
    analyzer = DiskAnalyzerCore(".")
    drives = analyzer.get_all_drives()
    
    # Add common directories
    common_paths = []
    home = Path.home()
    
    for name, path in [
        ("Home", str(home)),
        ("Downloads", str(home / "Downloads")),
        ("Documents", str(home / "Documents")),
        ("Desktop", str(home / "Desktop") if (home / "Desktop").exists() else None),
    ]:
        if path and Path(path).exists():
            common_paths.append({
                "name": name,
                "path": path,
                "type": "directory"
            })
    
    return {
        "drives": drives,
        "common_paths": common_paths,
        "platform": analyzer.system
    }

@app.post("/api/analysis/start")
async def start_analysis(
    request: AnalysisRequest
) -> AnalysisResponse:
    """Start a new disk analysis"""
    # Generate unique session ID
    session_id = str(uuid.uuid4())
    
    print(f"Starting analysis session: {session_id}")
    print(f"Paths to analyze: {request.paths}")
    
    # Initialize session
    analysis_sessions[session_id] = {
        "id": session_id,
        "status": "running",
        "progress": 0,
        "current_path": "",
        "paths": request.paths,
        "started_at": datetime.now().isoformat(),
        "results": None,
        "error": None
    }
    
    # Save session metadata
    save_session_metadata()
    
    # Start analysis using asyncio.create_task
    task = asyncio.create_task(
        run_analysis(
            session_id,
            request.paths,
            request.min_size_mb,
            request.categories
        )
    )
    
    # Store task reference (optional, for cancellation support)
    analysis_sessions[session_id]["task"] = task
    
    print(f"Analysis task created for session: {session_id}")
    
    return AnalysisResponse(
        id=session_id,
        status="started",
        message=f"Analysis started for {len(request.paths)} path(s)"
    )

async def run_analysis(
    session_id: str,
    paths: List[str],
    min_size_mb: float,
    categories: Dict[str, bool]
):
    """Run analysis in background thread"""
    print(f"run_analysis started for session: {session_id}")
    
    try:
        # Send initial progress update
        await notify_progress(session_id, {
            "type": "progress",
            "session_id": session_id,
            "current_path": "Initializing analysis...",
            "overall_progress": 0,
            "path_index": 0,
            "total_paths": len(paths)
        })
        
        all_results = []
        total_paths = len(paths)
        
        print(f"Starting to analyze {total_paths} paths")
        
        for idx, path in enumerate(paths):
            print(f"Analyzing path {idx + 1}/{total_paths}: {path}")
            
            # Update session progress
            analysis_sessions[session_id]["current_path"] = path
            analysis_sessions[session_id]["progress"] = (idx / total_paths) * 100
            
            # Notify WebSocket clients
            await notify_progress(session_id, {
                "type": "progress",
                "session_id": session_id,
                "current_path": path,
                "overall_progress": (idx / total_paths) * 100,
                "path_index": idx + 1,
                "total_paths": total_paths
            })
            
            # Small delay to ensure WebSocket message is sent
            await asyncio.sleep(0.1)
            
            # Create a queue for progress updates from the sync context
            import queue
            progress_queue = queue.Queue()
            
            # Create analyzer with progress callback that uses the queue
            def progress_callback(info):
                progress_queue.put(info)
            
            analyzer = DiskAnalyzerCore(
                path,
                min_size_mb=min_size_mb,
                progress_callback=progress_callback
            )
            
            # Start a task to process progress updates concurrently
            async def process_progress_updates():
                while True:
                    try:
                        # Process updates in batches
                        batch = []
                        for _ in range(5):  # Process up to 5 updates at a time
                            try:
                                info = progress_queue.get_nowait()
                                batch.append(info)
                            except queue.Empty:
                                break
                        
                        if batch:
                            for info in batch:
                                await notify_progress(session_id, {
                                    "type": "file_progress",
                                    "session_id": session_id,
                                    **info
                                })
                            # Small delay between batches
                            await asyncio.sleep(0.05)
                        else:
                            # No updates, wait a bit
                            await asyncio.sleep(0.1)
                    except Exception as e:
                        print(f"Error processing progress updates: {e}")
                        break
            
            # Start progress update task BEFORE running analysis
            progress_task = asyncio.create_task(process_progress_updates())
            
            # Run analysis in executor
            loop = asyncio.get_event_loop()
            
            # Run the blocking analysis in a thread
            def run_blocking_analysis():
                try:
                    print(f"Starting blocking analysis for: {path}")
                    # Run each phase separately to allow progress updates
                    
                    # Phase 1: Directory scan
                    progress_queue.put({
                        'message': 'Starting directory scan...',
                        'phase': 'disk_scan',
                        'percent': 5,
                        'is_phase_update': True
                    })
                    analyzer.disk_usage = analyzer.get_disk_usage()
                    
                    # Set progress to 10% after disk usage
                    progress_queue.put({
                        'message': 'Scanning directories...',
                        'phase': 'disk_scan',
                        'percent': 10,
                        'is_phase_update': True
                    })
                    
                    total_size = analyzer.scan_directory(analyzer.start_path)
                    analyzer.directory_sizes[str(analyzer.start_path)] = total_size
                    
                    # Phase 2: Cache locations
                    progress_queue.put({
                        'message': 'Searching for cache locations...',
                        'phase': 'cache_scan',
                        'percent': 70,
                        'is_phase_update': True
                    })
                    analyzer.find_cache_locations()
                    
                    # Phase 3: Docker analysis
                    progress_queue.put({
                        'message': 'Analyzing Docker resources...',
                        'phase': 'docker_analysis',
                        'percent': 90,
                        'is_phase_update': True
                    })
                    analyzer.analyze_docker()
                    
                    progress_queue.put({
                        'message': 'Analysis complete!',
                        'phase': 'completed',
                        'percent': 100,
                        'is_phase_update': True
                    })
                    
                    return {
                        'total_size': total_size,
                        'files_scanned': analyzer.total_scanned,
                        'errors': len(analyzer.errors)
                    }
                except Exception as e:
                    print(f"Analysis error for {path}: {str(e)}")
                    import traceback
                    traceback.print_exc()
                    return False
            
            print(f"Submitting analysis to executor for: {path}")
            result = await loop.run_in_executor(
                executor,
                run_blocking_analysis
            )
            print(f"Executor returned result for {path}: {result}")
            
            # Cancel progress task AFTER analysis completes
            progress_task.cancel()
            try:
                await progress_task
            except asyncio.CancelledError:
                pass
            
            # Process any remaining updates
            while not progress_queue.empty():
                try:
                    info = progress_queue.get_nowait()
                    await notify_progress(session_id, {
                        "type": "file_progress",
                        "session_id": session_id,
                        **info
                    })
                except queue.Empty:
                    break
            
            if result:
                report = analyzer.generate_report()
                all_results.append({
                    "path": path,
                    "report": report,
                    "summary": {
                        "total_size": report["summary"]["total_size"],
                        "files_scanned": report["summary"]["files_scanned"],
                        "large_files": len(report["large_files"]),
                        "cache_size": report["summary"]["cache_size"],
                        "recoverable": report["summary"]["recoverable_space"],
                        "docker_space": report["summary"].get("docker_space", 0),
                        "docker_reclaimable": report["summary"].get("docker_reclaimable", 0)
                    }
                })
        
        # Update session with results
        analysis_sessions[session_id]["status"] = "completed"
        analysis_sessions[session_id]["progress"] = 100
        analysis_sessions[session_id]["results"] = all_results
        analysis_sessions[session_id]["completed_at"] = datetime.now().isoformat()

        # Store disk usage snapshot for trend tracking
        try:
            usage = shutil.disk_usage("/")
            analysis_sessions[session_id]["disk_used"] = usage.used
            analysis_sessions[session_id]["disk_total"] = usage.total
        except Exception:
            pass

        # Save session metadata and full results to disk
        save_session_metadata()
        save_analysis_results(session_id, all_results)
        
        # Notify completion
        await notify_progress(session_id, {
            "type": "completed",
            "session_id": session_id,
            "results_summary": {
                "paths_analyzed": len(all_results),
                "total_files": sum(r["summary"]["files_scanned"] for r in all_results),
                "total_size": sum(r["summary"]["total_size"] for r in all_results)
            }
        })
        
    except Exception as e:
        print(f"Analysis error: {str(e)}")
        import traceback
        traceback.print_exc()
        
        analysis_sessions[session_id]["status"] = "error"
        analysis_sessions[session_id]["error"] = str(e)
        
        # Save session metadata
        save_session_metadata()
        
        await notify_progress(session_id, {
            "type": "error",
            "session_id": session_id,
            "error": str(e)
        })

@app.get("/api/analysis/{session_id}/progress")
async def get_analysis_progress(session_id: str):
    """Get analysis progress"""
    if session_id not in analysis_sessions:
        raise HTTPException(status_code=404, detail="Session not found")
    
    session = analysis_sessions[session_id]
    return {
        "id": session_id,
        "status": session["status"],
        "progress": session["progress"],
        "current_path": session["current_path"],
        "started_at": session["started_at"],
        "completed_at": session.get("completed_at")
    }

@app.post("/api/analysis/{session_id}/cancel")
async def cancel_analysis(session_id: str):
    """Cancel a running analysis."""
    if session_id not in analysis_sessions:
        raise HTTPException(status_code=404, detail="Session not found")

    session = analysis_sessions[session_id]
    if session["status"] != "running":
        raise HTTPException(status_code=400, detail="Analysis is not running")

    # Cancel the asyncio task
    task = session.get("task")
    if task:
        task.cancel()

    session["status"] = "cancelled"
    session["completed_at"] = datetime.now().isoformat()
    save_session_metadata()

    # Notify WebSocket clients
    await notify_progress(session_id, {
        "type": "cancelled",
        "session_id": session_id,
        "message": "Analysis cancelled by user"
    })

    return {"status": "cancelled"}

def resultados_en(results: Any, idioma: str) -> Any:
    """The results with each recommendation's title (`type`) in `idioma`.

    The engine writes its reports in Spanish, and they are stored that way;
    the browser's language only changes the titles it gets back, by rule id.
    Ids, commands, sizes and the stored report are never touched. A rule
    without a translated title, and every description, stay as written.
    """
    if textos.normalizar(idioma) == textos.POR_DEFECTO or not isinstance(results, list):
        return results
    salida = []
    for r in results:
        informe = r.get("report") if isinstance(r, dict) else None
        recs = informe.get("recommendations") if isinstance(informe, dict) else None
        if not isinstance(recs, list):
            salida.append(r)
            continue
        traducidas = [
            {**x, "type": textos.titulo_regla(x.get("id"), idioma, x.get("type", ""))}
            if isinstance(x, dict) else x
            for x in recs
        ]
        salida.append({**r, "report": {**informe, "recommendations": traducidas}})
    return salida


def idioma_de(request: Request) -> str:
    """The browser's language, from the Accept-Language the frontend sends."""
    return textos.idioma_de_cabecera(request.headers.get("accept-language"))


@app.get("/api/analysis/{session_id}/results")
async def get_analysis_results(session_id: str, request: Request):
    """Get analysis results"""
    if session_id not in analysis_sessions:
        raise HTTPException(status_code=404, detail="Session not found")
    
    session = analysis_sessions[session_id]
    if session["status"] != "completed":
        raise HTTPException(status_code=400, detail="Analysis not completed")
    
    # Try loading results from disk if not in memory
    if not session.get("results"):
        session["results"] = load_analysis_results(session_id)
    if not session.get("results"):
        raise HTTPException(
            status_code=410,
            detail="Session results no longer available. Please run a new analysis."
        )
    
    return {
        "id": session_id,
        "status": session["status"],
        "results": resultados_en(session["results"], idioma_de(request)),
        "started_at": session["started_at"],
        "completed_at": session["completed_at"]
    }

@app.get("/api/sessions")
async def get_sessions():
    """Get list of analysis sessions"""
    sessions_list = []
    for session_id, session in analysis_sessions.items():
        session_entry = {
            "id": session_id,
            "status": session["status"],
            "paths": session["paths"],
            "started_at": session["started_at"],
            "completed_at": session.get("completed_at"),
            "progress": session["progress"],
        }
        if session.get("disk_used") is not None:
            session_entry["disk_used"] = session["disk_used"]
        if session.get("disk_total") is not None:
            session_entry["disk_total"] = session["disk_total"]
        sessions_list.append(session_entry)
    
    # Sort by start time, newest first
    sessions_list.sort(key=lambda x: x["started_at"], reverse=True)
    
    return {"sessions": sessions_list[:20]}  # Return last 20 sessions

@app.get("/api/digest")
async def get_digest():
    """Generate a weekly digest from session history."""
    from datetime import timedelta

    now = datetime.now()
    week_ago = now - timedelta(days=7)

    # Get all sessions
    all_sessions = list(analysis_sessions.values())

    # Recent sessions (this week)
    recent = [s for s in all_sessions
              if s.get("completed_at") and datetime.fromisoformat(s["completed_at"]) > week_ago]

    # Find oldest and newest with disk data
    with_disk = [s for s in all_sessions if s.get("disk_used")]
    with_disk.sort(key=lambda s: s.get("started_at", ""))

    disk_growth = 0
    if len(with_disk) >= 2:
        disk_growth = (with_disk[-1].get("disk_used", 0) - with_disk[0].get("disk_used", 0))

    # Current disk state
    usage = shutil.disk_usage("/")
    days_until_full = 0
    if disk_growth > 0 and len(with_disk) >= 2:
        first_date = datetime.fromisoformat(with_disk[0]["started_at"])
        last_date = datetime.fromisoformat(with_disk[-1]["started_at"])
        days_span = max((last_date - first_date).days, 1)
        daily_growth = disk_growth / days_span
        if daily_growth > 0:
            days_until_full = int(usage.free / daily_growth)

    # Agent activity
    agents_log: list[str] = []
    log_path = Path.home() / ".disk-analyzer" / "agents.log"
    if log_path.exists():
        try:
            lines = log_path.read_text().strip().split('\n')[-20:]  # Last 20 lines
            agents_log = [l for l in lines if l.strip()]
        except Exception:
            pass

    return {
        "generated_at": now.isoformat(),
        "period": {"start": week_ago.isoformat(), "end": now.isoformat()},
        "scans_this_week": len(recent),
        "total_scans": len(all_sessions),
        "disk": {
            "used": usage.used,
            "total": usage.total,
            "free": usage.free,
            "percent": round((usage.used / usage.total) * 100, 1) if usage.total > 0 else 0,
        },
        "growth": {
            "bytes": disk_growth,
            "direction": "up" if disk_growth > 0 else "down" if disk_growth < 0 else "stable",
            "days_until_full": days_until_full if days_until_full > 0 else None,
        },
        "agents_log": agents_log[-10:],
    }

@app.get("/api/proyectos")
async def get_proyectos():
    """What development projects can rebuild. Read-only: it deletes nothing."""
    from analyzer.proyectos import inventario
    return {"proyectos": await asyncio.to_thread(inventario)}


# The menu-bar app records the history and passes its path with
# `--historial`. Kept in an env var, like the auth settings, so the uvicorn
# reload worker (a fresh process re-importing this module) sees it too.
HISTORIAL_ENV = "DISK_ANALYZER_HISTORIAL"
SIN_HISTORIAL = "El historial lo graba la app de la barra"


@app.get("/api/monitor/series")
def get_monitor_series(
    metrica: historial.Metrica,
    rango: historial.Rango = "24h",
    volumen: str = "",
):
    """A recorded series (free space, swap, I/O…) over 24 h, 7 d or 30 d.

    Read-only: the file is opened with `mode=ro` and `query_only`. `metrica`
    and `rango` are closed lists, so FastAPI answers 422 to anything else.
    Gaps (the Mac asleep) come as `v: null`, never as zeros.
    """
    ruta = os.environ.get(HISTORIAL_ENV)
    if not ruta:
        raise HTTPException(status_code=404, detail=SIN_HISTORIAL)
    if not Path(ruta).is_file():
        # The app creates the file when it starts recording; until then there
        # is nothing to show, and `mode=ro` must not create it.
        raise HTTPException(status_code=404, detail="Todavía no hay historial grabado")
    try:
        return historial.serie_de_fichero(ruta, metrica, rango, volumen)
    except sqlite3.Error:
        raise HTTPException(status_code=503, detail="No se pudo leer el historial")


@app.get("/api/analysis/latest")
async def get_latest_results(request: Request):
    """Get the most recent completed analysis results."""
    # Check in-memory first
    completed = [s for s in analysis_sessions.values() if s.get("status") == "completed" and s.get("results")]
    if completed:
        latest = max(completed, key=lambda s: s.get("completed_at", s.get("started_at", "")))
        return {"id": latest["id"], "status": latest["status"],
                "results": resultados_en(latest["results"], idioma_de(request))}

    # Try loading from disk
    result_files = sorted(RESULTS_DIR.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
    if result_files:
        sid = result_files[0].stem
        results = load_analysis_results(sid)
        if results:
            return {"id": sid, "status": "completed",
                    "results": resultados_en(results, idioma_de(request))}

    raise HTTPException(status_code=404, detail="No completed analysis found")

@app.websocket("/ws/{session_id}")
async def websocket_endpoint(websocket: WebSocket, session_id: str):
    """WebSocket for real-time progress updates"""
    if not _token_is_valid(websocket.query_params.get("token")):
        await websocket.close(code=1008)
        return
    await websocket.accept()
    
    # Add to connection pool
    if session_id not in websocket_connections:
        websocket_connections[session_id] = []
    websocket_connections[session_id].append(websocket)
    
    try:
        # Send initial status (filter out non-serializable fields)
        if session_id in analysis_sessions:
            session_data = analysis_sessions[session_id].copy()
            # Remove non-serializable fields
            session_data.pop('task', None)
            
            await websocket.send_json({
                "type": "status",
                "session": session_data
            })
        
        # Keep connection alive
        while True:
            data = await websocket.receive_text()
            # Echo back or handle commands
            if data == "ping":
                await websocket.send_text("pong")
                
    except WebSocketDisconnect:
        # Remove from connection pool
        if session_id in websocket_connections:
            websocket_connections[session_id].remove(websocket)
            if not websocket_connections[session_id]:
                del websocket_connections[session_id]

async def notify_progress(session_id: str, message: Dict):
    """Notify all WebSocket clients about progress"""
    if session_id in websocket_connections:
        disconnected = []
        for websocket in websocket_connections[session_id]:
            try:
                await websocket.send_json(message)
                # Force flush by sending a small keepalive message
                # This helps prevent buffering in some network configurations
                await asyncio.sleep(0.001)  # Tiny delay to ensure message is sent
            except:
                disconnected.append(websocket)
        
        # Clean up disconnected clients
        for ws in disconnected:
            websocket_connections[session_id].remove(ws)

def _scan_cleanup_actions(paths: List[str], categories: List[str]) -> tuple:
    """Synchronous cache-location scan used by preview_cleanup.

    find_cache_locations() recursively sizes directories and can take seconds,
    so this is run via asyncio.to_thread instead of inline in the async handler.
    """
    cleanup_actions = []
    total_size = 0
    wanted = {c.lower() for c in categories}

    for path in paths:
        analyzer = DiskAnalyzerCore(path)
        # Quick scan for cache locations only
        analyzer.find_cache_locations()

        for cache_loc in analyzer.cache_locations:
            if wanted and cache_loc['type'].lower() not in wanted:
                continue
            cleanup_actions.append({
                "path": cache_loc['path'],
                "size": cache_loc['size'],
                "type": cache_loc['type'],
                "action": "delete"
            })
            total_size += cache_loc['size']

    return cleanup_actions, total_size


def _perform_cleanup_deletes(actions: list) -> tuple:
    """Synchronous delete loop used by execute_cleanup.

    unlink()/shutil.rmtree() on large directories can block for a while, so
    this is run via asyncio.to_thread instead of inline in the async handler.
    """
    deleted: list[dict] = []
    errors: list[dict] = []
    freed_size = 0

    for action in actions:
        target = Path(action["path"]).resolve()
        # is_protected_path is an OS blacklist -- it says nothing about user
        # data (~/Downloads, ~/Documents, iCloud Drive, ... all come back
        # False from it, i.e. "deletable"). The gate that answers the actual
        # question here -- is it SAFE to delete this without a human looking
        # -- is analyzer.protection.puede_borrarse, the same one
        # analyzer/comandos.py installs in front of every generated shell
        # command. This endpoint deletes directly via shutil.rmtree/unlink,
        # bypassing comandos.py entirely, so it needs its own call to the
        # gate. Verified against the real home: of 10 targets, two that
        # puede_borrarse explicitly forbids (~/Downloads,
        # ~/Library/Developer/CoreSimulator/Devices) were deleted anyway
        # under the old is_protected_path-only filter.
        if not puede_borrarse(str(target)):
            errors.append({"path": str(target), "error": "Ruta protegida del sistema"})
            continue
        try:
            if target.is_file():
                size = target.stat().st_size
                target.unlink()
                deleted.append({"path": str(target), "size": size})
                freed_size += size
            elif target.is_dir():
                size = action.get("size", 0)
                shutil.rmtree(str(target))
                deleted.append({"path": str(target), "size": size})
                freed_size += size
        except Exception as e:
            errors.append({"path": str(target), "error": str(e)})

    return deleted, errors, freed_size


@app.post("/api/cleanup/preview")
async def preview_cleanup(request: CleanupRequest):
    """Preview cleanup actions"""
    # Scanning cache locations is blocking (recursive directory sizing) and
    # can take seconds; offload to a worker thread to keep the event loop responsive.
    cleanup_actions, total_size = await asyncio.to_thread(
        _scan_cleanup_actions, request.paths, request.categories
    )

    return {
        "actions": cleanup_actions,
        "total_size": total_size,
        "dry_run": request.dry_run
    }

@app.post("/api/cleanup/execute")
async def execute_cleanup(request: CleanupRequest):
    """Execute cleanup actions"""
    if request.dry_run:
        # Answer in the real run's shape (nothing deleted, nothing freed, and
        # the paths the deletion gate would refuse), keeping the preview's
        # fields alongside, so a dry run predicts the real one.
        preview = await preview_cleanup(request)
        rechazadas = [
            {"path": str(Path(a["path"]).resolve()), "error": "Ruta protegida del sistema"}
            for a in preview.get("actions", [])
            if not puede_borrarse(str(Path(a["path"]).resolve()))
        ]
        return {**preview, "deleted": [], "errors": rechazadas, "freed_size": 0, "dry_run": True}

    # Safety: always preview first so callers see what would be deleted
    preview = await preview_cleanup(
        CleanupRequest(paths=request.paths, categories=request.categories, dry_run=True)
    )

    # Deleting files/dirs (unlink/rmtree) is blocking and can take a while for
    # large directories; offload to a worker thread to keep the event loop responsive.
    deleted, errors, freed_size = await asyncio.to_thread(
        _perform_cleanup_deletes, preview.get("actions", [])
    )

    return {
        "deleted": deleted,
        "errors": errors,
        "freed_size": freed_size,
        "dry_run": False
    }

@app.get("/api/export/{session_id}/{format}")
async def export_results(session_id: str, format: str):
    """Export results in various formats"""
    if session_id not in analysis_sessions:
        raise HTTPException(status_code=404, detail="Session not found")
    
    session = analysis_sessions[session_id]
    if session["status"] != "completed":
        raise HTTPException(status_code=400, detail="Analysis not completed")
    
    if format == "json":
        return JSONResponse(
            content=session["results"],
            headers={
                "Content-Disposition": f"attachment; filename=disk_analysis_{session_id}.json"
            }
        )
    elif format == "csv":
        # Generate CSV
        import csv
        import io

        output = io.StringIO()
        writer = csv.writer(output)
        writer.writerow(["Path", "Size", "Type", "Age (days)", "Is Cache"])

        for result in session["results"]:
            for file in result["report"]["large_files"][:100]:  # Top 100 files
                writer.writerow([
                    file["path"],
                    file["size"],
                    file["extension"],
                    file["age_days"],
                    file["is_cache"]
                ])

        return Response(
            content=output.getvalue(),
            media_type="text/csv",
            headers={
                "Content-Disposition": f"attachment; filename=disk_analysis_{session_id}.csv"
            }
        )
    elif format == "html":
        # Generate standalone HTML report
        try:
            from disk_analyzer import DiskAnalyzer
            analyzer = DiskAnalyzer(str(Path.home()))
            merged_report = session["results"][0]["report"] if session["results"] else {}
            html_content = analyzer.generate_html_report(merged_report)
            return Response(
                content=html_content,
                media_type="text/html",
                headers={
                    "Content-Disposition": f'attachment; filename="disk_report_{session_id}.html"'
                },
            )
        except Exception as e:
            raise HTTPException(status_code=500, detail=f"Report generation failed: {str(e)}")
    else:
        raise HTTPException(status_code=400, detail="Unsupported format")

@app.delete("/api/files/delete")
async def delete_file(request: DeleteFileRequest):
    """Delete a file from the filesystem"""
    try:
        file_path = Path(request.path)
        
        # Security validations
        # 1. Check if path is absolute
        if not file_path.is_absolute():
            raise HTTPException(status_code=400, detail="Path must be absolute")
        
        # 2. Resolve path to prevent directory traversal
        try:
            resolved_path = file_path.resolve(strict=True)
        except (OSError, RuntimeError):
            raise HTTPException(status_code=404, detail="File not found")
        
        # 3. Check if file exists and is a file (not directory)
        if not resolved_path.exists():
            raise HTTPException(status_code=404, detail="File not found")
        
        if not resolved_path.is_file():
            raise HTTPException(status_code=400, detail="Path is not a file")
        
        # 4. Prevent deletion of system files using shared protection logic
        path_str = str(resolved_path)
        if is_protected_path(path_str):
            raise HTTPException(
                status_code=403,
                detail="Cannot delete system files"
            )
        
        # Get file size before deletion
        file_size = resolved_path.stat().st_size
        
        # Attempt to delete the file
        try:
            if IS_MACOS:
                # Move to trash on macOS
                import subprocess
                result = subprocess.run(
                    ['osascript', '-e', f'tell application "Finder" to delete POSIX file "{str(resolved_path)}"'],
                    capture_output=True,
                    text=True
                )
                if result.returncode != 0:
                    # Fallback to permanent deletion
                    resolved_path.unlink()
            elif IS_WINDOWS:
                # Use Windows recycle bin
                import ctypes
                from ctypes import wintypes
                # Move to recycle bin using SHFileOperation
                # For now, just delete permanently
                resolved_path.unlink()
            else:
                # Linux: move to trash if available
                trash_dir = Path.home() / '.local/share/Trash/files'
                if trash_dir.exists():
                    import shutil
                    trash_dest = trash_dir / resolved_path.name
                    # Add timestamp if file exists in trash
                    if trash_dest.exists():
                        timestamp = datetime.now().strftime('%Y%m%d_%H%M%S')
                        trash_dest = trash_dir / f"{resolved_path.stem}_{timestamp}{resolved_path.suffix}"
                    shutil.move(str(resolved_path), str(trash_dest))
                else:
                    # No trash, delete permanently
                    resolved_path.unlink()
            
            return {
                "success": True,
                "message": f"File deleted successfully",
                "path": str(resolved_path),
                "size": file_size
            }
            
        except PermissionError:
            raise HTTPException(
                status_code=403,
                detail="Permission denied. Cannot delete this file."
            )
        except Exception as e:
            raise HTTPException(
                status_code=500,
                detail=f"Failed to delete file: {str(e)}"
            )
            
    except HTTPException:
        raise
    except Exception as e:
        raise HTTPException(
            status_code=500,
            detail=f"An error occurred: {str(e)}"
        )

# ─── Terminal Endpoints ───────────────────────────────────────────────────────

@app.post("/api/terminal/create")
async def create_terminal(request: TerminalCreateRequest):
    """Spawn a new PTY session."""
    try:
        # create_session may reap dead sessions (blocking); offload from the
        # event loop. to_thread propagates exceptions, so the handlers below
        # still map ValueError -> 400 and RuntimeError -> 429.
        pty_id = await asyncio.to_thread(
            pty_manager.create_session, command=request.command
        )
        session = pty_manager.sessions[pty_id]
        return {"pty_id": pty_id, "created_at": session.created_at}
    except RuntimeError as e:
        raise HTTPException(status_code=429, detail=str(e))
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))


@app.get("/api/terminal/sessions")
async def list_terminals():
    """List active terminal sessions."""
    # list_sessions may reap dead sessions (blocking); offload from the loop.
    return await asyncio.to_thread(pty_manager.list_sessions)


@app.post("/api/terminal/{pty_id}/resize")
async def resize_terminal(pty_id: str, request: TerminalResizeRequest):
    """Resize a terminal session."""
    try:
        pty_manager.resize(pty_id, request.cols, request.rows)
        return {"status": "ok"}
    except KeyError:
        raise HTTPException(status_code=404, detail=f"No session: {pty_id}")


@app.delete("/api/terminal/{pty_id}")
async def kill_terminal(pty_id: str):
    """Kill a terminal session."""
    try:
        # kill_session reaps the child and can block up to ~2s; run it in a
        # worker thread so the event loop keeps serving other requests.
        await asyncio.to_thread(pty_manager.kill_session, pty_id)
        return {"status": "killed"}
    except KeyError:
        raise HTTPException(status_code=404, detail=f"No session: {pty_id}")


@app.websocket("/ws/terminal/{pty_id}")
async def terminal_websocket(websocket: WebSocket, pty_id: str):
    """Bidirectional WebSocket: stdin from browser -> PTY, stdout from PTY -> browser."""
    if not _token_is_valid(websocket.query_params.get("token")):
        await websocket.close(code=1008)
        return
    if pty_id not in pty_manager.sessions:
        await websocket.close(code=4004, reason="No such session")
        return

    await websocket.accept()
    session = pty_manager.sessions[pty_id]

    async def send_output():
        """Read PTY output and send to browser."""
        while session.alive:
            data = session.read_output_bytes()
            if data:
                await websocket.send_bytes(data)
            else:
                await asyncio.sleep(0.05)
        exit_code = session.get_exit_code()
        try:
            await websocket.send_json({"type": "exit", "code": exit_code or 0})
        except Exception:
            pass

    output_task = asyncio.create_task(send_output())

    try:
        while True:
            data = await websocket.receive()
            if "text" in data:
                session.write_input(data["text"])
            elif "bytes" in data:
                session.write_input_bytes(data["bytes"])
    except WebSocketDisconnect:
        pass
    finally:
        output_task.cancel()


# ── Background Agents API ──────────────────────────────────────────────

@app.get("/api/agents")
async def list_agents():
    return agents_manager.get_agents()

@app.post("/api/agents/{agent_id}/toggle")
async def toggle_agent(agent_id: str, enabled: bool = True):
    try:
        result = agents_manager.toggle_agent(agent_id, enabled)
        response = {
            "status": "ok",
            "agent_id": agent_id,
            "enabled": enabled,
            "state_saved": result["state_saved"],
        }
        if not result["state_saved"]:
            # The toggle took effect in memory but the change did not reach
            # disk -- it will silently revert on the next restart. Surface
            # that instead of pretending the change is durable.
            response["warning"] = (
                "El cambio se aplicó, pero no se pudo guardar el estado del "
                "agente (revisa permisos de ~/.disk-analyzer)."
            )
        return response
    except ValueError as e:
        raise HTTPException(status_code=404, detail=str(e))

@app.post("/api/agents/{agent_id}/run")
async def run_agent(agent_id: str, confirm: bool = False):
    """Run an agent. Without confirm=true this is a dry-run (nothing is deleted)."""
    try:
        result = await asyncio.to_thread(
            agents_manager.run_agent, agent_id, not confirm
        )
        return result
    except ValueError as e:
        raise HTTPException(status_code=404, detail=str(e))


async def _idle_terminal_reaper():
    """Periodically kill PTY sessions idle beyond the configured timeout."""
    while True:
        await asyncio.sleep(60)
        try:
            # cleanup_idle kills/reaps sessions and can block up to ~2s each;
            # offload to a worker thread to keep the event loop responsive.
            await asyncio.to_thread(pty_manager.cleanup_idle)
        except Exception as e:
            print(f"Warning: idle terminal reaper error: {e}")


@app.on_event("startup")
async def startup_event():
    """Initialize the application"""
    global _idle_reaper_task
    # Create static directory structure for legacy frontend
    if not static_dir.exists():
        static_dir.mkdir(exist_ok=True)
    for subdir in ["css", "js", "img"]:
        (static_dir / subdir).mkdir(exist_ok=True)

    # Load previous session metadata
    load_session_metadata()

    # Load results for completed sessions
    for sid, session in analysis_sessions.items():
        if session.get("status") == "completed" and not session.get("results"):
            results = load_analysis_results(sid)
            if results:
                session["results"] = results
                print(f"  Loaded cached results for session {sid}")

    # Start background agents scheduler
    agents_manager.start()

    print("✅ Web server started successfully")
    if astro_dist.exists():
        print(f"📁 Astro frontend served from: {astro_dist}")
    else:
        print(f"📁 Legacy frontend served from: {static_dir}")
    print(f"🔍 API endpoints available at /api/*")
    print(f"📊 Loaded {len(analysis_sessions)} previous sessions")

    # Start the periodic reaper that kills idle terminal sessions
    _idle_reaper_task = asyncio.create_task(_idle_terminal_reaper())

@app.on_event("shutdown")
async def shutdown_event():
    """Cleanup on shutdown"""
    # Close all WebSocket connections
    for session_id, connections in websocket_connections.items():
        for ws in connections:
            try:
                await ws.close()
            except:
                pass

    # Stop background agents
    agents_manager.stop()

    # Cancel the idle terminal reaper background task
    if _idle_reaper_task is not None:
        _idle_reaper_task.cancel()

    # Cleanup PTY sessions (blocking reap — offload from the event loop)
    await asyncio.to_thread(pty_manager.cleanup_all)

    # Shutdown executor
    executor.shutdown(wait=True)

def get_local_ip():
    """Get local IP address for network access"""
    import socket
    try:
        # Create a socket to determine the local IP
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.connect(("8.8.8.8", 80))
        ip = s.getsockname()[0]
        s.close()
        return ip
    except:
        return "localhost"

@app.get("/api/persona")
async def get_persona():
    """Detect user persona from the most recent analysis."""
    # Find most recent completed session with results
    completed = [s for s in analysis_sessions.values()
                 if s.get("status") == "completed" and s.get("results")]
    if not completed:
        # Try loading from disk
        result_files = sorted(RESULTS_DIR.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        if result_files:
            results = load_analysis_results(result_files[0].stem)
            if results and len(results) > 0:
                report = results[0].get("report", {})
                profile = detect_personas(
                    report.get("large_files", []),
                    report.get("top_directories", []),
                    report.get("cache_locations", []),
                )
                persona_recs = generate_persona_recommendations(
                    profile["primary"]["id"],
                    report.get("large_files", []),
                    report.get("top_directories", []),
                    report.get("cache_locations", []),
                )
                return {"profile": profile, "recommendations": persona_recs}
        raise HTTPException(status_code=404, detail="No analysis results available")

    latest = max(completed, key=lambda s: s.get("completed_at", s.get("started_at", "")))
    report = latest["results"][0].get("report", {}) if latest["results"] else {}

    profile = detect_personas(
        report.get("large_files", []),
        report.get("top_directories", []),
        report.get("cache_locations", []),
    )
    persona_recs = generate_persona_recommendations(
        profile["primary"]["id"],
        report.get("large_files", []),
        report.get("top_directories", []),
        report.get("cache_locations", []),
    )
    return {"profile": profile, "recommendations": persona_recs}


# --- Alert rules of the menu-bar app (B4) -----------------------------------
#
# The menu-bar app starts this server with `--config-bandeja <its config dir>`
# and rereads `reglas.json` there when its mtime changes. This block lets the
# /settings page read and replace that file. The schema mirrors
# `desktop/src-tauri/src/reglas.rs` field for field: closed enums, unknown
# fields rejected (a rule with an "accion" is refused whole), the same value
# checks as `reglas::validar`. Rules only warn: nothing here names a command, a
# path or a cleanup rule, and the only file ever written is REGLAS_FICHERO
# inside CONFIG_BANDEJA.

CONFIG_BANDEJA: Optional[str] = os.environ.get("DISK_ANALYZER_CONFIG_BANDEJA") or None
REGLAS_FICHERO = "reglas.json"
REGLAS_VERSION = 1
REGLAS_MAX = 50
REGLAS_MAX_ID = 64
REGLAS_MAX_VOLUMEN = 256
REGLAS_MAX_DURANTE_S = 86_400
REGLAS_MAX_MINUTOS = 1_440
_REGLA_ID = re.compile(r"[A-Za-z0-9_-]+")

# Same list as `reglas::por_defecto()`; tests pin both against
# desktop/src-tauri/src/reglas-por-defecto.json. Kept inline because the
# bundled server ships without the desktop/ tree.
REGLAS_POR_DEFECTO: Dict[str, Any] = {
    "version": 1,
    "reglas": [
        {"id": "libre-bajo", "metrica": "libre_gb_menor_que", "volumen": None,
         "umbral": 20.0, "histeresis": 2.0, "durante_s": 0, "tipo": "notificacion",
         "critica": False, "activa": True},
        {"id": "libre-critico", "metrica": "libre_gb_menor_que", "volumen": None,
         "umbral": 5.0, "histeresis": 2.0, "durante_s": 0, "tipo": "notificacion",
         "critica": True, "activa": True},
        {"id": "crecimiento-brusco", "metrica": {"crecimiento": {"minutos": 10}},
         "volumen": None, "umbral": 5.0, "histeresis": 4.0, "durante_s": 0,
         "tipo": "notificacion", "critica": False, "activa": True},
        # Low battery, off until the user turns it on (macOS warns by itself).
        {"id": "bateria-baja", "metrica": "bateria_pct_menor_que", "volumen": None,
         "umbral": 20.0, "histeresis": 5.0, "durante_s": 0, "tipo": "notificacion",
         "critica": False, "activa": False},
        {"id": "bateria-critica", "metrica": "bateria_pct_menor_que", "volumen": None,
         "umbral": 10.0, "histeresis": 5.0, "durante_s": 0, "tipo": "notificacion",
         "critica": True, "activa": False},
    ],
}


class _ReglasEstricto(BaseModel):
    # strict: no "20" for 20, no true for 1 -- as serde does.
    model_config = ConfigDict(extra="forbid", strict=True)


class _Minutos(_ReglasEstricto):
    minutos: int


class _MetricaCrecimiento(_ReglasEstricto):
    crecimiento: _Minutos


MetricaSimple = Literal[
    "libre_gb_menor_que", "usado_pct_mayor_que", "swap_gb_mayor_que",
    "presion_al_menos", "salud_disco", "lleno_en_dias_menor_que",
    "bateria_pct_menor_que",
]


class ReglaAviso(_ReglasEstricto):
    id: str
    metrica: Union[MetricaSimple, _MetricaCrecimiento]
    volumen: Optional[str] = None
    umbral: float
    histeresis: float
    durante_s: int
    tipo: Literal["notificacion", "dialogo"]
    critica: bool
    activa: bool


class FicheroReglas(_ReglasEstricto):
    version: int
    reglas: List[ReglaAviso]


class ReglasInvalidas(ValueError):
    """The text is not a rules file this version accepts."""


class ReglasVersionFutura(ValueError):
    """Written by a newer app: not read, not overwritten."""


def _validar_valores(reglas: List[ReglaAviso]) -> None:
    """Mirror of `reglas::validar`: what the schema alone cannot check."""
    if len(reglas) > REGLAS_MAX:
        raise ReglasInvalidas(f"Como mucho {REGLAS_MAX} reglas.")
    vistos = set()
    for r in reglas:
        if not (_REGLA_ID.fullmatch(r.id) and len(r.id) <= REGLAS_MAX_ID):
            raise ReglasInvalidas(
                f"Id no válido: «{r.id}». Usa letras, números, «-» o «_».")
        if r.id in vistos:
            raise ReglasInvalidas(f"Id repetido: «{r.id}».")
        vistos.add(r.id)
        if not (math.isfinite(r.umbral) and math.isfinite(r.histeresis)) or r.histeresis < 0:
            raise ReglasInvalidas(f"«{r.id}»: umbral o histéresis no válidos.")
        if not 0 <= r.durante_s <= REGLAS_MAX_DURANTE_S:
            raise ReglasInvalidas(
                f"«{r.id}»: la duración va de 0 a {REGLAS_MAX_DURANTE_S} s.")
        if r.tipo == "dialogo" and not r.critica:
            raise ReglasInvalidas(
                f"«{r.id}»: solo una regla crítica puede abrir un diálogo.")
        if r.volumen is not None:
            if r.metrica not in ("libre_gb_menor_que", "usado_pct_mayor_que"):
                raise ReglasInvalidas(f"«{r.id}»: esta métrica no va por volumen.")
            if not r.volumen or len(r.volumen.encode("utf-8")) > REGLAS_MAX_VOLUMEN:
                raise ReglasInvalidas(f"«{r.id}»: volumen no válido.")
        m = r.metrica
        if isinstance(m, _MetricaCrecimiento):
            ok = r.umbral > 0 and 1 <= m.crecimiento.minutos <= REGLAS_MAX_MINUTOS
        elif m in ("libre_gb_menor_que", "swap_gb_mayor_que"):
            ok = r.umbral >= 0
        elif m in ("usado_pct_mayor_que", "bateria_pct_menor_que"):
            ok = 0 <= r.umbral <= 100
        elif m == "presion_al_menos":
            ok = r.umbral in (1.0, 2.0)
        elif m == "lleno_en_dias_menor_que":
            ok = r.umbral > 0
        else:  # salud_disco: no threshold
            ok = True
        if not ok:
            raise ReglasInvalidas(f"«{r.id}»: umbral fuera de rango para esta métrica.")


def _rechazar_constante(nombre: str):
    # NaN and Infinity are not JSON, and serde_json refuses them.
    raise ReglasInvalidas(f"Valor no válido en JSON: {nombre}")


def validar_reglas(datos: Any) -> Dict[str, Any]:
    """Validates a parsed rules file; returns it normalized as the app writes it.

    Raises ReglasVersionFutura or ReglasInvalidas. Strict like the Rust side:
    anything off rejects the whole file, never a part of it.
    """
    if not isinstance(datos, dict):
        raise ReglasInvalidas("Se esperaba un objeto con «version» y «reglas».")
    version = datos.get("version")
    if not isinstance(version, int) or isinstance(version, bool):
        raise ReglasInvalidas("Falta «version».")
    if version > REGLAS_VERSION:
        raise ReglasVersionFutura(
            "Las reglas son de una versión más nueva de la app.")
    if version != REGLAS_VERSION:
        raise ReglasInvalidas(f"Versión {version} desconocida.")
    try:
        fichero = FicheroReglas.model_validate(datos)
    except ValidationError as e:
        primero = e.errors()[0]
        donde = ".".join(str(p) for p in primero.get("loc", ()))
        raise ReglasInvalidas(f"Esquema no válido en «{donde}»: {primero.get('msg')}") from None
    _validar_valores(fichero.reglas)
    return fichero.model_dump(mode="json")


def _ruta_reglas() -> Path:
    """The one file these endpoints touch. 404 when the server was not started
    by the menu-bar app: there are no app rules to edit then."""
    if not CONFIG_BANDEJA:
        raise HTTPException(status_code=404, detail="Sin app de la barra")
    return Path(CONFIG_BANDEJA) / REGLAS_FICHERO


def _leer_reglas(ruta: Path) -> Dict[str, Any]:
    """What the app is using: the file, or the defaults and why."""
    try:
        texto = ruta.read_text(encoding="utf-8")
    except FileNotFoundError:
        return {**REGLAS_POR_DEFECTO, "estado": "ausente", "detalle": None}
    except (OSError, UnicodeDecodeError) as e:
        return {**REGLAS_POR_DEFECTO, "estado": "corrupto", "detalle": str(e)}
    try:
        datos = json.loads(texto, parse_constant=_rechazar_constante)
        return {**validar_reglas(datos), "estado": "valido", "detalle": None}
    except ReglasVersionFutura as e:
        return {**REGLAS_POR_DEFECTO, "estado": "version_futura", "detalle": str(e)}
    except (ValueError, ReglasInvalidas) as e:
        return {**REGLAS_POR_DEFECTO, "estado": "corrupto", "detalle": str(e)}


def _escribir_atomico(ruta: Path, datos: Dict[str, Any]) -> None:
    """Temp file in the same directory, synced, then renamed over the old one:
    the app never reads a half-written file. `os.replace` replaces a symlink
    at `ruta` instead of following it."""
    ruta.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=str(ruta.parent), prefix=".reglas.", suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(datos, f, ensure_ascii=False, indent=2)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, ruta)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


@app.get("/api/bandeja/reglas")
async def get_reglas_bandeja():
    return _leer_reglas(_ruta_reglas())


@app.put("/api/bandeja/reglas")
async def put_reglas_bandeja(request: Request):
    ruta = _ruta_reglas()
    cuerpo = await request.body()
    try:
        datos = json.loads(cuerpo, parse_constant=_rechazar_constante)
        limpio = validar_reglas(datos)
    except ReglasVersionFutura as e:
        raise HTTPException(status_code=422, detail=str(e))
    except ReglasInvalidas as e:
        raise HTTPException(status_code=422, detail=str(e))
    except ValueError:
        raise HTTPException(status_code=422, detail="El cuerpo no es JSON.")
    if _leer_reglas(ruta)["estado"] == "version_futura":
        # A newer app wrote it; this one must not downgrade it.
        raise HTTPException(
            status_code=409,
            detail="Las reglas son de una versión más nueva de la app: actualízala para editarlas.",
        )
    try:
        _escribir_atomico(ruta, limpio)
    except OSError as e:
        raise HTTPException(status_code=500, detail=f"No se pudieron guardar: {e}")
    return {**limpio, "estado": "valido", "detalle": None}


@app.get("/{path:path}")
async def serve_astro(path: str):
    """Serve Astro frontend pages. API routes take priority (registered first).

    SECURITY: `path` comes straight from the URL. A normal FastAPI TestClient
    (httpx) normalizes ".." out of URLs before they reach the app, but a raw
    ASGI request (or a real uvicorn socket) does not -- `path` can legitimately
    be "../../../../etc/passwd". `Path.is_file()` happily resolves ".." at the
    OS level, so without the containment check below this endpoint is an
    unauthenticated arbitrary file read. Every candidate is resolved and must
    stay inside `astro_dist` before being served; unmatched/out-of-bounds
    paths fall through to the normal SPA-fallback (index.html), same as any
    other unknown route.
    """
    if not astro_dist.exists():
        return FileResponse(str(Path(__file__).parent / "static" / "index.html"))

    base = astro_dist.resolve()

    # Belt-and-braces: reject any path containing a ".." segment outright,
    # in addition to the resolve()+containment check on each candidate below.
    if ".." not in Path(path).parts:
        for candidate in [
            astro_dist / path / "index.html",
            astro_dist / f"{path}.html",
            astro_dist / path,
        ]:
            try:
                resolved = candidate.resolve()
            except OSError:
                continue
            if resolved.is_relative_to(base) and resolved.is_file():
                return FileResponse(str(resolved))

    index = astro_dist / "index.html"
    if index.is_file():
        return FileResponse(str(index))
    return FileResponse(str(Path(__file__).parent / "static" / "index.html"))


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description="Disk Analyzer Web Server")
    parser.add_argument("--min-size", type=float, default=10,
                        help="Default minimum file size in MB (default: 10, use 0 for all files)")
    parser.add_argument("--port", type=int, default=8000, help="Server port (default: 8000)")
    parser.add_argument("--no-auth", action="store_true",
                        help="Disable token auth (only on a fully trusted, isolated network)")
    # The default stays 0.0.0.0 so `make web` keeps working from other devices
    # on the LAN, which is a documented feature. The menu-bar app passes
    # 127.0.0.1 instead: it starts this server on a single click, and the web
    # UI includes a terminal running with the user's privileges, so exposing
    # it to the whole network without the user ever asking would be a nasty
    # surprise.
    parser.add_argument("--host", default="0.0.0.0",
                        help="Interface to bind (default: 0.0.0.0, the whole LAN; "
                             "use 127.0.0.1 to keep it on this machine only)")
    parser.add_argument("--historial", metavar="RUTA", default=None,
                        help="historial.sqlite recorded by the menu-bar app; "
                             "enables /api/monitor/series (read-only)")
    # The menu-bar app passes its own config directory, so /settings can edit
    # the app's alert rules (`reglas.json` there, and only that file). Without
    # it, /api/bandeja/reglas answers 404.
    parser.add_argument("--config-bandeja", default=None, metavar="DIR",
                        help="Config directory of the menu-bar app (enables /api/bandeja/reglas)")
    args = parser.parse_args()

    app.state.default_min_size_mb = args.min_size

    # Via the environment, like auth, so the reload worker sees it.
    if args.historial:
        os.environ[HISTORIAL_ENV] = str(Path(args.historial).expanduser().resolve())
    else:
        os.environ.pop(HISTORIAL_ENV, None)
    # Through the environment, like the auth settings: the uvicorn reload
    # worker re-imports this module and reads it from there.
    if args.config_bandeja:
        os.environ["DISK_ANALYZER_CONFIG_BANDEJA"] = os.path.abspath(args.config_bandeja)
    else:
        os.environ.pop("DISK_ANALYZER_CONFIG_BANDEJA", None)

    # Propagate auth config via env vars so the uvicorn reload worker (a fresh
    # process that re-imports the module) sees the same token/flag.
    if args.no_auth:
        os.environ["DISK_ANALYZER_NO_AUTH"] = "1"
        token = None
    else:
        os.environ["DISK_ANALYZER_NO_AUTH"] = "0"
        token = os.environ.get("DISK_ANALYZER_TOKEN") or secrets.token_urlsafe(32)
        os.environ["DISK_ANALYZER_TOKEN"] = token

    print("\n" + "="*60)
    print("🌐 Disk Analyzer Web Server")
    print("="*60)
    local_ip = get_local_ip()
    print(f"\n⚙️  Default min file size: {args.min_size} MB")
    if args.no_auth:
        print("\n⚠️  Auth DESHABILITADA (--no-auth): cualquiera en tu red puede")
        print("    leer/borrar archivos y abrir una terminal. Úsalo solo en una red aislada.")
        suffix = ""
    else:
        print("\n🔑 Auth activada. Abre el enlace con token (no lo compartas):")
        suffix = f"/?token={token}"
    print(f"\n📍 Accede a la interfaz web en:")
    print(f"   Local:   http://localhost:{args.port}{suffix}")
    # Only when actually reachable from the LAN: bound to loopback, that URL
    # would be a lie, and the user would waste time trying it from a phone.
    if local_ip != "localhost" and args.host not in ("127.0.0.1", "localhost", "::1"):
        print(f"   Network: http://{local_ip}:{args.port}{suffix}")
    print(f"\nℹ️  Presiona Ctrl+C para detener el servidor")
    print("="*60 + "\n")

    uvicorn.run(
        "disk_analyzer_web:app",
        host=args.host,
        port=args.port,
        reload=True,
        log_level="info",
        ws_ping_interval=20,
        ws_ping_timeout=20,
        ws_max_size=16777216
    )