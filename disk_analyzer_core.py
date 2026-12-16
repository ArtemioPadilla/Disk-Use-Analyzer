#!/usr/bin/env python3
"""
Core disk analysis functionality
Separated from CLI for use in GUI and other interfaces
"""

import os
import sys
import json
import time
import subprocess
import platform
import shutil
import stat as stat_module
from pathlib import Path
from datetime import datetime
from collections import defaultdict
from typing import Dict, List, Tuple, Optional, Callable

from analyzer.constants import (
    KB, MB, GB, SYSTEM, IS_WINDOWS, IS_MACOS, IS_LINUX,
    CACHE_DIRS, LARGE_FILE_EXTENSIONS, IGNORE_PATTERNS, MACOS_APFS_SKIP_DIRS,
)
from analyzer import protection
from analyzer import cache_types
from analyzer import measurement
from analyzer import comandos
from analyzer import textos


def descartar_recomendaciones_sin_comando(recomendaciones: List[Dict]) -> List[Dict]:
    """Descarta recomendaciones cuyo 'command' quedó vacío (o solo espacios).

    Una recomendación con command vacío promete un espacio que no se puede
    liberar: el botón que la ejecuta no hace nada. Esto pasa cuando
    comandos.borrar_contenido/borrar_rutas descartan TODAS las rutas de una
    regla porque ninguna pasa protection.puede_borrarse -- por ejemplo, si
    una regla nueva apunta a una ubicación que protection.py todavía no
    reconoce como segura (así se descubrió esta clase de fallo: Task 7,
    con 'papelera' y 'xcode_archives_antiguos' antes de ampliar la
    whitelist). Es una red de seguridad genérica: si la verja bloquea otra
    ruta mañana, la recomendación desaparece por ausencia en vez de quedar
    como un botón muerto que nadie nota.

    Las recomendaciones 'solo_lista' llevan un comando real de inspección
    (un `find`, un `du`, o un comentario de shell) como 'command', nunca la
    cadena vacía, así que sobreviven: el filtro es literalmente sobre la
    cadena vacía, no sobre qué tipo de comando es.

    Usada por DiskAnalyzerCore.generate_recommendations() y por
    DiskAnalyzer.generate_recommendations() (disk_analyzer.py), que la
    reaplica después de anexar detect_smart_recommendations().
    """
    return [r for r in recomendaciones if (r.get('command') or '').strip()]


# What the user loses by running each rule, the question a cleanup screen has
# to answer before anything is deleted. `efecto` says what the command does
# (deletes files, calls a tool, only lists); this says what it costs:
#
# - 'regenera': comes back by itself (caches, logs, build products); at most
#   the next launch or build is slower.
# - 'redescarga': has to be downloaded again when needed (Docker images).
# - 'permanente': gone for good (the Trash).
# - 'solo_lista': deletes nothing; shows a list for the user to review.
#
# Keyed by rule id, not by type or description, so a reworded rule cannot
# silently change what the UI promises. A rule missing here fails loudly.
CONSECUENCIAS: Dict[str, str] = {
    'logs': 'regenera',
    'homebrew': 'regenera',
    'vscode': 'regenera',
    'npm': 'regenera',
    'npx': 'regenera',
    'papelera': 'permanente',
    'simuladores': 'regenera',
    # Simulators whose runtime is gone: `simctl delete unavailable` removes
    # them with their apps and data, and nothing brings them back (they would
    # boot again if the runtime were reinstalled). Never pre-selected.
    'simuladores_no_disponibles': 'permanente',
    'descargas_antiguas': 'solo_lista',
    'docker': 'redescarga',
    'docker_build': 'regenera',
    'docker_imagenes': 'redescarga',
    'simuladores_sistema': 'regenera',
    'cache_huggingface': 'redescarga',
    'cache_puppeteer': 'redescarga',
    'cache_uv': 'regenera',
    'cache_precommit': 'regenera',
    'cache_act': 'regenera',
    'caches_de_apps': 'regenera',
    'cache_general': 'solo_lista',
    'xcode_deriveddata': 'regenera',
    'runtimes_simuladores': 'solo_lista',
    'archivos_gigantes': 'solo_lista',
    'maquinas_virtuales': 'solo_lista',
}

# What the menu-bar app may offer from its own menu, still behind a native
# confirmation. 'redescarga' only reaches it through the two narrow Docker
# rules: `CATEGORIAS_RAPIDAS` is the list of what the menu can show.
CONSECUENCIAS_RAPIDAS = ('regenera', 'redescarga', 'permanente')

# Which row of the menu each rule goes under: the same parts as the tray ring.
# A rule the menu may offer and is missing here fails loudly.
CATEGORIAS_RAPIDAS: Dict[str, str] = {
    'logs': 'caches',
    'homebrew': 'caches',
    'vscode': 'caches',
    'npm': 'caches',
    'npx': 'caches',
    'caches_de_apps': 'caches',
    'docker_build': 'docker',
    'docker_imagenes': 'docker',
    'simuladores_sistema': 'resto',
    'cache_huggingface': 'caches',
    'cache_puppeteer': 'caches',
    'cache_uv': 'caches',
    'cache_precommit': 'caches',
    'cache_act': 'caches',
    'papelera': 'tuyo',
    'simuladores': 'resto',
    'simuladores_no_disponibles': 'resto',
    'xcode_deriveddata': 'resto',
}

# What each tool leaves in ~/.cache: (rule, title, folder, own command). Named
# folders only: ~/.cache as a whole mixes tools, and Hugging Face keeps the
# user's login token beside its models, which is why the rule targets `hub`.
# None as a command means emptying the folder through the deletion gate.
CACHES_DE_HERRAMIENTAS = (
    ('cache_huggingface', 'Modelos de Hugging Face', '~/.cache/huggingface/hub', None),
    ('cache_puppeteer', 'Navegadores de Puppeteer', '~/.cache/puppeteer', None),
    ('cache_uv', 'Cache de uv', '~/.cache/uv', 'uv cache clean'),
    ('cache_precommit', 'Cache de pre-commit', '~/.cache/pre-commit', None),
    ('cache_act', 'Cache de act', '~/.cache/act', None),
)

# Outside the user's reach, so it runs with macOS's administrator dialog. A fixed
# command and no path from anywhere else: the deletion gate rightly rejects
# /Library, and this is the exception, one known folder that Simulator rebuilds.
# The menu-bar app checks it against its own copy before asking for a password.
CACHE_SIMULADORES_SISTEMA = '/Library/Developer/CoreSimulator/Caches'
COMANDO_SIMULADORES_SISTEMA = (
    f'find {CACHE_SIMULADORES_SISTEMA} -mindepth 1 -maxdepth 1 -exec rm -rf {{}} +')

# The user's own simulator caches, which Simulator rebuilds, and where the
# installed simulators live. The `simuladores` rule empties the first through
# the deletion gate; of the second it only removes, through `simctl`, the
# simulators whose runtime is gone.
CACHE_SIMULADORES_USUARIO = '~/Library/Developer/CoreSimulator/Caches'
DISPOSITIVOS_SIMULADOR = '~/Library/Developer/CoreSimulator/Devices'


def simuladores_no_disponibles(base: str = DISPOSITIVOS_SIMULADOR) -> List[str]:
    """The folders `xcrun simctl delete unavailable` removes: simulators whose
    runtime is no longer installed, so they cannot boot.

    Empty when `xcrun` is missing or does not answer, and the rule then leaves
    that command out. The folder is built from the device's id under `base`,
    never taken from `simctl`'s output, and only an existing real folder counts.
    """
    if shutil.which('xcrun') is None:
        return []
    try:
        r = subprocess.run(['xcrun', 'simctl', 'list', 'devices', 'unavailable', '--json'],
                           capture_output=True, text=True, timeout=30)
        datos = json.loads(r.stdout) if r.returncode == 0 else {}
    except (OSError, subprocess.SubprocessError, ValueError):
        return []
    raiz = os.path.realpath(os.path.expanduser(base))
    carpetas = []
    for dispositivos in (datos.get('devices') or {}).values():
        for d in dispositivos or []:
            udid = str(d.get('udid') or '')
            if d.get('isAvailable', True) or not udid or udid in ('.', '..') or '/' in udid:
                continue
            carpeta = os.path.join(raiz, udid)
            if os.path.isdir(carpeta) and not os.path.islink(carpeta) and carpeta not in carpetas:
                carpetas.append(carpeta)
    return carpetas


# Cache dirs that only feed rules the menu never offers (lists, Docker), or
# that are protected anyway. Skipping them is what makes the quick mode take
# seconds: measuring Docker's disk image or ~/Downloads alone can take longer
# than everything else together.
_NO_RAPIDOS = ('Downloads', 'Archives', 'CoreSimulator', '/private/var/folders',
               'docker', '~/.cache')


def se_ofrece(r: Dict) -> bool:
    """Whether a recommendation is offered as a cleanup, as the web's review
    sheet decides it (`planDe` in web/src/lib/limpieza.ts): it declares what it
    does, it is not a list to review, and its command is a real command, not
    empty and not a shell comment."""
    comando = (r.get('command') or '').strip()
    return (bool(r.get('efecto'))
            and r.get('efecto') != 'solo_lista'
            and r.get('consecuencia') != 'solo_lista'
            and bool(comando) and not comando.startswith('#'))


def cifras_de_lo_ofrecido(recomendaciones: List[Dict]) -> Dict[str, int]:
    """The headline figures, summed only over what is offered.

    `recoverable_space` is what every offered cleanup promises together;
    `cache_size` the part that comes back by itself ('regenera'). They used to
    add up every known cache folder -- ~/Downloads, Docker's data, macOS's
    /private/var/folders, installed simulators -- plus every large file older
    than six months: folders no rule offers to clean, and the user's own
    files. Two rules with the same command count once, as the review sheet
    shows them once.
    """
    vistos = set()
    recuperable = cache = 0
    for r in recomendaciones:
        if not se_ofrece(r) or r['command'] in vistos:
            continue
        vistos.add(r['command'])
        recuperable += r.get('space') or 0
        if r.get('consecuencia') == 'regenera':
            cache += r.get('space') or 0
    return {'recoverable_space': recuperable, 'cache_size': cache}


def limpiezas_rapidas(recomendaciones: List[Dict]) -> List[Dict]:
    """The recommendations the menu-bar app can run, in menu order.

    Whatever comes back here reaches a menu item, so the filter is strict:
    only the rules with a place in the menu, never a 'solo_lista' one, and
    never a command that is empty or a shell comment. What comes back by itself
    goes first, largest first; the Trash goes last because it cannot be undone.

    Titles come in the process's language (`analyzer.textos`); the ids, the
    commands and the order never depend on it.
    """
    elegidas = [
        r for r in recomendaciones
        if r.get('consecuencia') in CONSECUENCIAS_RAPIDAS
        and r.get('id') in CATEGORIAS_RAPIDAS
        and se_ofrece(r)
    ]
    elegidas.sort(key=lambda r: (CONSECUENCIAS_RAPIDAS.index(r['consecuencia']), -r['space']))
    return [{'id': r['id'], 'titulo': textos.titulo_regla(r['id'], alternativa=r['type']),
             'descripcion': r['description'],
             'space': r['space'], 'consecuencia': r['consecuencia'],
             'categoria': CATEGORIAS_RAPIDAS[r['id']],
             'requiere_admin': r.get('requiere_admin', False),
             'command': r['command']} for r in elegidas]


def volumenes_montados(base: str = '/Volumes') -> List[str]:
    """'/' and every mount point directly under `base`.

    On macOS the boot volume also shows up in /Volumes as a symlink to '/';
    links are skipped so it is not listed twice. A folder in /Volumes that
    is not a mount point (left behind by an unclean unmount) is skipped too.
    """
    rutas = ['/']
    try:
        nombres = sorted(os.listdir(base))
    except OSError:
        return rutas
    for nombre in nombres:
        ruta = os.path.join(base, nombre)
        if os.path.islink(ruta) or not os.path.ismount(ruta):
            continue
        rutas.append(ruta)
    return rutas


class DiskAnalyzerCore:
    """Core disk analysis functionality with progress callback support"""
    
    def __init__(self, start_path: str, min_size_mb: float = 10, 
                 progress_callback: Optional[Callable] = None):
        self.start_path = Path(start_path).expanduser()
        # Floor at 1 MB, matching disk_analyzer.DiskAnalyzer -- a min_size
        # of 0 would treat every file as "large" and also produces a
        # nonsensical 'find ... -size +0M' filter in the Descargas Antiguas
        # command (matches everything, defeating the point of the filter).
        self.min_size = max(min_size_mb, 1) * MB
        self.total_scanned = 0
        self.errors = []
        self.cache_locations = []
        self.large_files = []
        self.directory_sizes = defaultdict(int)
        self.file_type_stats = defaultdict(lambda: {'count': 0, 'size': 0})
        self.docker_stats = None
        self.disk_usage = None
        self.system = SYSTEM
        self.is_windows = IS_WINDOWS
        self.is_macos = IS_MACOS
        self.is_linux = IS_LINUX
        self.progress_callback = progress_callback
        self._cancel_flag = False
        
    def cancel_analysis(self):
        """Cancel the ongoing analysis"""
        self._cancel_flag = True
        
    def _update_progress(self, message: str, percent: float = None, 
                        current_file: str = None, phase: str = None):
        """Update progress through callback if provided"""
        if self.progress_callback and not self._cancel_flag:
            self.progress_callback({
                'message': message,
                'percent': percent,
                'current_file': current_file,
                'files_scanned': self.total_scanned,
                'large_files_found': len(self.large_files),
                'errors': len(self.errors),
                'phase': phase or 'disk_scan'
            })
    
    def format_size(self, size: int) -> str:
        """Formatea el tamaño en formato legible"""
        for unit in ['B', 'KB', 'MB', 'GB', 'TB']:
            if size < 1024.0:
                return f"{size:.2f} {unit}"
            size /= 1024.0
        return f"{size:.2f} PB"
    
    def get_file_age(self, path: Path) -> int:
        """Obtiene la edad del archivo en días"""
        try:
            mtime = path.stat().st_mtime
            age = (time.time() - mtime) / (24 * 3600)
            return int(age)
        except:
            return -1
    
    def is_cache_or_temp(self, path: Path) -> bool:
        """Determina si es un archivo de cache o temporal"""
        path_str = str(path).lower()
        cache_indicators = ['cache', 'temp', 'tmp', 'log', 'crash', 'diagnostic']
        return any(indicator in path_str for indicator in cache_indicators)
    
    def should_ignore(self, path: Path) -> bool:
        """Determina si el path debe ser ignorado"""
        path_str = str(path)
        if self.is_windows:
            if path.name in ['pagefile.sys', 'hiberfil.sys', 'swapfile.sys']:
                return True
        if self.is_macos:
            if path_str in MACOS_APFS_SKIP_DIRS:
                return True
        return any(pattern in path_str for pattern in IGNORE_PATTERNS)

    def is_protected_path(self, file_path: str) -> bool:
        """Delegates to the shared implementation (kept for callers)."""
        return protection.is_protected_path(file_path)
    
    def get_home_dir(self) -> Path:
        """Obtiene el directorio home según el sistema"""
        return Path.home()
    
    def get_all_drives(self) -> List[Dict[str, any]]:
        """Obtiene todas las unidades disponibles con información"""
        drives = []
        if self.is_windows:
            import string
            for letter in string.ascii_uppercase:
                drive = f"{letter}:\\"
                if os.path.exists(drive):
                    try:
                        usage = shutil.disk_usage(drive)
                        drives.append({
                            'path': drive,
                            'letter': letter,
                            'total': usage.total,
                            'used': usage.used,
                            'free': usage.free,
                            'percent': (usage.used / usage.total * 100) if usage.total > 0 else 0
                        })
                    except:
                        pass
        else:
            # The root, plus every volume mounted under /Volumes (external
            # disks, disk images, network shares), as the Finder shows them.
            for ruta in volumenes_montados():
                try:
                    usage = shutil.disk_usage(ruta)
                except OSError:
                    continue
                drives.append({
                    'path': ruta,
                    'letter': '/' if ruta == '/' else os.path.basename(ruta),
                    'total': usage.total,
                    'used': usage.used,
                    'free': usage.free,
                    'percent': (usage.used / usage.total * 100) if usage.total > 0 else 0
                })
        return drives
    
    def get_temp_dirs(self) -> List[Path]:
        """Obtiene directorios temporales según el sistema"""
        temp_dirs = []
        if self.is_windows:
            temp_dirs.extend([
                Path(os.environ.get('TEMP', '')),
                Path(os.environ.get('TMP', '')),
                Path('C:/Windows/Temp'),
            ])
        elif self.is_macos:
            temp_dirs.extend([
                Path('/tmp'),
                Path('/var/tmp'),
                Path('/private/var/folders'),
            ])
        else:  # Linux
            temp_dirs.extend([
                Path('/tmp'),
                Path('/var/tmp'),
            ])
        return [d for d in temp_dirs if d and d.exists()]
    
    def scan_directory(self, directory: Path, depth: int = 0, max_depth: int = None) -> int:
        """Escanea un directorio y retorna su tamaño total"""
        if self._cancel_flag:
            return 0
            
        total_size = 0
        
        try:
            items = list(directory.iterdir())
            total_items = len(items)
            
            # Always update progress with current directory
            self._update_progress(
                f"Scanning: {str(directory)}",
                None,  # No percentage during scan
                current_file=str(directory)
            )
            
            for idx, item in enumerate(items):
                if self._cancel_flag:
                    break
                    
                if self.should_ignore(item):
                    continue
                
                # Update progress more frequently
                if idx % 5 == 0 or depth <= 3 or total_items < 50:  # Update every 5 items, for top directories, or small dirs
                    self._update_progress(
                        f"Scanning: {directory.name}",
                        None,  # Don't send percentage during directory scan
                        str(item)
                    )
                    
                try:
                    # lstat() nunca sigue symlinks (a diferencia de is_file()/stat()
                    # sin argumentos), y no depende del kwarg follow_symlinks= que
                    # solo existe en pathlib desde Python 3.13.
                    item_stat = item.lstat()
                    if stat_module.S_ISREG(item_stat.st_mode):
                        # Usar st_blocks * 512 para obtener el espacio real en disco
                        size = item_stat.st_blocks * 512 if hasattr(item_stat, 'st_blocks') else item_stat.st_size
                        total_size += size
                        self.total_scanned += 1

                        # Registrar archivos grandes
                        if size >= self.min_size:
                            file_info = {
                                'path': str(item),
                                'size': size,
                                'age_days': self.get_file_age(item),
                                'extension': item.suffix.lower(),
                                'is_cache': self.is_cache_or_temp(item)
                            }
                            self.large_files.append(file_info)

                        # Estadísticas por tipo de archivo
                        ext = item.suffix.lower() or 'sin_extension'
                        self.file_type_stats[ext]['count'] += 1
                        self.file_type_stats[ext]['size'] += size

                    elif stat_module.S_ISDIR(item_stat.st_mode):
                        # No seguir enlaces simbólicos a directorios: lstat() ya
                        # reporta el enlace en sí (no el destino), así que un
                        # symlink a directorio nunca cumple S_ISDIR aquí.
                        if max_depth is None or depth < max_depth:
                            dir_size = self.scan_directory(item, depth + 1, max_depth)
                            total_size += dir_size
                            self.directory_sizes[str(item)] = dir_size

                except PermissionError:
                    self.errors.append(f"Sin permisos: {item}")
                except Exception as e:
                    self.errors.append(f"Error en {item}: {str(e)}")
                    
        except PermissionError:
            self.errors.append(f"Sin permisos para leer: {directory}")
        except Exception as e:
            self.errors.append(f"Error escaneando {directory}: {str(e)}")
            
        return total_size
    
    def limpieza_rapida(self) -> List[Dict]:
        """Measure only the known caches and return what the menu can run.

        No disk scan: the rules that need one (Homebrew downloads, simulator
        files) simply don't fire, which is the safe direction to be wrong in.
        """
        rapidos = [d for d in CACHE_DIRS if not any(x in d for x in _NO_RAPIDOS)]
        self.find_cache_locations(rapidos)
        return limpiezas_rapidas(self.generate_recommendations()
                                 + self._reglas_de_herramientas()
                                 + self._reglas_con_admin()
                                 + self._reglas_docker_rapidas())

    def _reglas_con_admin(self) -> List[Dict]:
        """What needs a password. Measuring does not: the folder is readable."""
        ruta = Path(CACHE_SIMULADORES_SISTEMA)
        if not ruta.is_dir() or ruta.is_symlink():
            return []
        tam = self.get_directory_size(ruta)
        if tam <= 100 * MB:
            return []
        return [{'id': 'simuladores_sistema', 'type': 'Cachés de simuladores',
                 'description': CACHE_SIMULADORES_SISTEMA, 'space': tam,
                 'efecto': 'borra', 'requiere_admin': True,
                 'consecuencia': CONSECUENCIAS['simuladores_sistema'],
                 'command': COMANDO_SIMULADORES_SISTEMA}]

    def _reglas_de_herramientas(self) -> List[Dict]:
        """One rule per tool in ~/.cache. Skipped when its own command is not
        installed: offering it would only fail."""
        reglas = []
        for id_, titulo, carpeta, propio in CACHES_DE_HERRAMIENTAS:
            ruta = Path(carpeta).expanduser()
            if not ruta.is_dir() or ruta.is_symlink():
                continue
            if propio and shutil.which(propio.split()[0]) is None:
                continue
            tam = self.get_directory_size(ruta)
            if tam <= 50 * MB:
                continue
            reglas.append({'id': id_, 'type': titulo, 'description': str(carpeta),
                           'space': tam, 'efecto': 'irreversible' if propio else 'borra',
                           'consecuencia': CONSECUENCIAS[id_],
                           'command': propio or comandos.borrar_contenido([str(ruta)])})
        return reglas

    def _reglas_docker_rapidas(self) -> List[Dict]:
        """What the menu offers for Docker, in two parts that do not overlap.

        Not the web's `docker` rule: `docker system prune -a` mixes what comes
        back by itself with what has to be downloaded again, and its figure
        counts volumes it does not delete. Neither command here ever touches a
        volume: they hold the containers' data, which does not come back.
        """
        stats = self.analyze_docker()
        if not stats.get('available'):
            return []
        construccion = stats['build_cache'].get('reclaimable', 0)
        imagenes = (stats['images'].get('reclaimable', 0)
                    + stats['containers'].get('reclaimable', 0))
        reglas = []
        if construccion > 100 * MB:
            reglas.append({
                'id': 'docker_build', 'type': 'Caché de build',
                'description': 'Capas intermedias de docker build',
                'space': construccion, 'efecto': 'irreversible',
                'consecuencia': CONSECUENCIAS['docker_build'],
                'command': 'docker builder prune -a -f'})
        if imagenes > 100 * MB:
            reglas.append({
                'id': 'docker_imagenes', 'type': 'Imágenes sin usar',
                'description': 'Imágenes sin usar y contenedores parados',
                'space': imagenes, 'efecto': 'irreversible',
                'consecuencia': CONSECUENCIAS['docker_imagenes'],
                'command': 'docker container prune -f && docker image prune -a -f'})
        return reglas

    def find_cache_locations(self, cache_dirs: Optional[List[str]] = None):
        """Busca ubicaciones de cache conocidas"""
        self._update_progress("Searching for cache locations...", 70, phase="cache_scan")

        cache_dirs = CACHE_DIRS if cache_dirs is None else cache_dirs
        total_cache_dirs = len(cache_dirs)
        for idx, cache_dir in enumerate(cache_dirs):
            if self._cancel_flag:
                break
                
            # Only update percentage at major milestones
            if idx % 5 == 0 or idx == total_cache_dirs - 1:
                percent = 70 + (idx / total_cache_dirs * 20) if total_cache_dirs else 70
            else:
                percent = None
                
            self._update_progress(
                f"Checking cache: {cache_dir}", 
                percent,
                current_file=cache_dir,
                phase="cache_scan"
            )
            
            path = Path(cache_dir).expanduser()
            if path.exists():
                try:
                    self._update_progress(
                        f"Calculating size of: {path.name}",
                        None,  # No percentage during size calculation
                        current_file=str(path),
                        phase="cache_scan"
                    )
                    size = self.get_directory_size(path)
                    if size > MB:  # Solo reportar si es mayor a 1MB (igual que el CLI)
                        cache_type = self.categorize_cache(path)
                        self.cache_locations.append({
                            'path': str(path),
                            'size': size,
                            'type': cache_type
                        })
                        self._update_progress(
                            f"Found {cache_type}: {self.format_size(size)}",
                            None,  # No percentage for individual finds
                            current_file=str(path),
                            phase="cache_scan"
                        )
                except:
                    pass
    
    def get_directory_size(self, directory: Path) -> int:
        """Calcula el tamaño de un directorio (delega en analyzer.measurement,
        la misma implementación que usa el CLI)."""
        return measurement.get_directory_size(directory)
    
    def categorize_cache(self, path: Path) -> str:
        """Categoriza el tipo de cache. Delega en el clasificador compartido
        (analyzer.cache_types) para que CLI, web y GUI usen las mismas
        etiquetas."""
        return cache_types.classify(path)
    
    def get_disk_usage(self, path: Optional[str] = None) -> Dict:
        """Obtiene el uso total del disco de forma multiplataforma"""
        try:
            if path is None:
                path = str(self.start_path)
            
            if self.is_windows:
                # En Windows, usar shutil.disk_usage
                usage = shutil.disk_usage(path)
                return {
                    'total': usage.total,
                    'used': usage.used,
                    'available': usage.free,
                    'percent': (usage.used / usage.total * 100) if usage.total > 0 else 0
                }
            else:
                # En Unix-like, usar df
                result = subprocess.run(['df', '-k', path], capture_output=True, text=True)
                if result.returncode == 0:
                    lines = result.stdout.strip().split('\n')
                    if len(lines) > 1:
                        parts = lines[1].split()
                        if len(parts) >= 4:
                            # df -k returns values in 1K blocks
                            total = int(parts[1]) * 1024
                            available = int(parts[3]) * 1024
                            # Calculate used as total - available for accurate APFS reporting
                            used = total - available
                            return {
                                'total': total,
                                'used': used,
                                'available': available,
                                'percent': (used / total * 100) if total > 0 else 0
                            }
        except Exception as e:
            self.errors.append(f"Error obteniendo uso del disco: {str(e)}")
        return {'total': 0, 'used': 0, 'available': 0, 'percent': 0}
    
    def analyze_docker(self):
        """Analiza el uso de espacio de Docker"""
        self._update_progress("Checking Docker availability...", 90, phase="docker_analysis")
        
        docker_stats = {
            'available': False,
            'images': {'count': 0, 'size': 0, 'unused': 0},
            'containers': {'count': 0, 'size': 0, 'stopped': 0},
            'volumes': {'count': 0, 'size': 0, 'unused': 0},
            'build_cache': {'size': 0},
            'total_size': 0,
            'reclaimable': 0
        }
        
        try:
            # Verificar si Docker está instalado
            docker_cmd = 'docker'
            if self.is_windows:
                # En Windows, Docker puede estar en diferentes ubicaciones
                if shutil.which('docker') is None:
                    # Intentar con Docker Desktop
                    docker_desktop_path = 'C:\\Program Files\\Docker\\Docker\\resources\\bin\\docker.exe'
                    if os.path.exists(docker_desktop_path):
                        docker_cmd = docker_desktop_path
                    else:
                        self._update_progress("Docker not found", 95, phase="docker_analysis")
                        return docker_stats
            
            self._update_progress("Connecting to Docker daemon...", 91, phase="docker_analysis")
            result = subprocess.run([docker_cmd, 'version'], capture_output=True, text=True, timeout=20)
            if result.returncode != 0:
                self._update_progress("Docker daemon not running", 95, phase="docker_analysis")
                return docker_stats
                
            docker_stats['available'] = True
            self._update_progress("Docker connected, analyzing resources...", 92, phase="docker_analysis")
            
            # Obtener información del sistema Docker
            self._update_progress("Analyzing Docker resources...", 93, phase="docker_analysis")
            result = subprocess.run([docker_cmd, 'system', 'df'], capture_output=True, text=True, timeout=20)
            if result.returncode == 0:
                lines = result.stdout.strip().split('\n')
                for line in lines[1:]:  # Skip header
                    parts = line.split()
                    if parts and parts[0] == 'Images':
                        docker_stats['images']['size'] = self.parse_docker_size(parts[3])
                        docker_stats['images']['reclaimable'] = self.parse_docker_size(parts[4])
                        self._update_progress(
                            f"Docker images: {parts[3]} (reclaimable: {parts[4]})",
                            None,  # No percentage for individual items
                            phase="docker_analysis"
                        )
                    elif parts and parts[0] == 'Containers':
                        docker_stats['containers']['size'] = self.parse_docker_size(parts[3])
                        docker_stats['containers']['reclaimable'] = self.parse_docker_size(parts[4])
                        self._update_progress(
                            f"Docker containers: {parts[3]} (reclaimable: {parts[4]})",
                            None,  # No percentage for individual items
                            phase="docker_analysis"
                        )
                    elif parts and parts[0] == 'Local' and parts[1] == 'Volumes':
                        docker_stats['volumes']['size'] = self.parse_docker_size(parts[4])
                        docker_stats['volumes']['reclaimable'] = self.parse_docker_size(parts[5])
                        self._update_progress(
                            f"Docker volumes: {parts[4]} (reclaimable: {parts[5]})",
                            None,  # No percentage for individual items
                            phase="docker_analysis"
                        )
                    elif parts and parts[0] == 'Build' and parts[1] == 'Cache':
                        docker_stats['build_cache']['size'] = self.parse_docker_size(parts[3])
                        docker_stats['build_cache']['reclaimable'] = self.parse_docker_size(parts[4])
                        self._update_progress(
                            f"Docker build cache: {parts[3]} (reclaimable: {parts[4]})",
                            None,  # No percentage for individual items
                            phase="docker_analysis"
                        )
            
            # Calcular totales
            docker_stats['total_size'] = (
                docker_stats['images']['size'] +
                docker_stats['containers']['size'] +
                docker_stats['volumes']['size'] +
                docker_stats['build_cache']['size']
            )
            
            docker_stats['reclaimable'] = (
                docker_stats['images'].get('reclaimable', 0) +
                docker_stats['containers'].get('reclaimable', 0) +
                docker_stats['volumes'].get('reclaimable', 0) +
                docker_stats['build_cache'].get('reclaimable', 0)
            )
            
            self._update_progress(
                f"Docker total: {self.format_size(docker_stats['total_size'])} (reclaimable: {self.format_size(docker_stats['reclaimable'])})",
                95,  # Final Docker percentage
                phase="docker_analysis"
            )
            
        except Exception as e:
            self.errors.append(f"Error analizando Docker: {e}")
            
        self.docker_stats = docker_stats
        return docker_stats
    
    def parse_docker_size(self, size_str: str) -> int:
        """Parse docker size strings like '1.5GB', '2.796kB', '500MB (45%)' to bytes"""
        import re
        try:
            clean = size_str.strip().split('(')[0].strip()
            match = re.match(r'([\d.]+)\s*([KMGTk]?B)', clean)
            if not match:
                return 0
            value = float(match.group(1))
            unit = match.group(2).upper()
            multipliers = {'B': 1, 'KB': KB, 'MB': MB, 'GB': GB, 'TB': GB * 1024}
            return int(value * multipliers.get(unit, 1))
        except (ValueError, AttributeError):
            return 0
    
    def analyze(self) -> Dict:
        """Ejecuta el análisis completo con soporte para callbacks"""
        self._cancel_flag = False
        start_time = time.time()
        
        # Obtener uso del disco
        self._update_progress("Getting disk usage...", 0)
        self.disk_usage = self.get_disk_usage()
        
        # Escanear directorio principal
        self._update_progress("Starting directory scan...", 5)
        total_size = self.scan_directory(self.start_path)
        self.directory_sizes[str(self.start_path)] = total_size
        
        if self._cancel_flag:
            return None
        
        # Buscar ubicaciones de cache
        self._update_progress("Finding cache locations...", 70)
        self.find_cache_locations()
        
        if self._cancel_flag:
            return None
        
        # Analizar Docker
        self._update_progress("Analyzing Docker...", 90)
        self.analyze_docker()
        
        elapsed_time = time.time() - start_time
        
        self._update_progress("Analysis complete!", 100)
        
        return {
            'total_size': total_size,
            'elapsed_time': elapsed_time,
            'files_scanned': self.total_scanned,
            'errors': len(self.errors)
        }
    
    def generate_report(self) -> Dict:
        """Genera un reporte completo del análisis"""
        # Ordenar archivos grandes por tamaño
        self.large_files.sort(key=lambda x: x['size'], reverse=True)
        
        # Headline figures: only what a cleanup is offered for (Docker's
        # reclaimable space comes in through the 'docker' rule when offered).
        # Old large files stay a figure of their own: they are the user's.
        recommendations = self.generate_recommendations()
        cifras = cifras_de_lo_ofrecido(recommendations)
        cache_size = cifras['cache_size']
        recoverable_space = cifras['recoverable_space']
        old_files_size = sum(
            f['size'] for f in self.large_files
            if f['age_days'] > 180
        )

        # Top directorios por tamaño
        top_dirs = sorted(
            self.directory_sizes.items(), 
            key=lambda x: x[1], 
            reverse=True
        )[:20]
        
        # Top extensiones por tamaño
        top_extensions = sorted(
            self.file_type_stats.items(),
            key=lambda x: x[1]['size'],
            reverse=True
        )[:10]
        
        return {
            'summary': {
                'total_size': self.directory_sizes.get(str(self.start_path), 0),
                'files_scanned': self.total_scanned,
                'large_files_count': len(self.large_files),
                'cache_size': cache_size,
                'old_files_size': old_files_size,
                'recoverable_space': recoverable_space,
                'errors_count': len(self.errors),
                'disk_usage': self.disk_usage,
                'docker_space': self.docker_stats['total_size'] if self.docker_stats else 0,
                'docker_reclaimable': self.docker_stats['reclaimable'] if self.docker_stats else 0
            },
            'large_files': [
                {**f, 'is_protected': self.is_protected_path(f['path'])}
                for f in self.large_files[:100]
            ],
            'cache_locations': self.cache_locations,
            'top_directories': top_dirs,
            'file_types': top_extensions,
            'recommendations': recommendations,
            'docker': self.docker_stats,
            'errors': self.errors[:50]  # Primeros 50 errores
        }
    
    def generate_recommendations(self) -> List[Dict]:
        """Genera recomendaciones agrupadas por nivel de agresividad (4 tiers).

        This is the single source of these tiered rules. It used to be
        duplicated in disk_analyzer.py (CLI + menu-bar app), and the two
        copies had already drifted -- the web UI and the menu-bar app could
        recommend different things for the same disk. disk_analyzer.py now
        delegates here; its own detect_smart_recommendations() (advanced
        pattern-based detections: stale conda envs, Time Machine snapshots,
        etc.) stays CLI-only and is appended on top of what this returns.

        Every recommendation carries a stable 'id' slug so callers (and
        future per-rule config) don't have to match on the Spanish display
        'type' string, which can change and already differed between the
        two former copies.
        """
        recommendations = []

        # TIER 1: Seguro
        #
        # The four rules below (logs, vscode, npm, papelera) are scoped by
        # path as well as by `type`, matching the norm the app-caches rule
        # (further down) and xcode_deriveddata already follow: never filter
        # cache_locations by `type` alone. This is the same root cause as
        # cache_types.classify() matching a username substring (Task 1 of
        # this cleanup pass, see analyzer/cache_types.py) -- classify() is
        # fixed now, but these four rules relied on it being right with no
        # second check of their own. Before that fix, a home directory
        # containing 'code' (e.g. '/Users/nicode') made classify() label
        # ~/Library/Caches as VSCODE instead of GENERAL: the 21 GB there
        # would then be picked up by this tier-1 'vscode' rule (unreviewed,
        # described as "se regenera automáticamente") instead of the tier-2
        # 'caches_de_apps' rule that's actually scoped to 'Library/Caches'.
        # Scoping these four by path too means a future classify() bug can't
        # repeat that escalation on its own.
        log_locs = [l for l in self.cache_locations
                    if l['type'] == cache_types.LOGS and 'Library/Logs' in l['path']]
        if log_locs and sum(l['size'] for l in log_locs) > 10 * MB:
            recommendations.append({'id': 'logs', 'tier': 1, 'priority': 'Seguro', 'type': cache_types.LOGS,
                'description': f'{self.format_size(sum(l["size"] for l in log_locs))} en logs',
                'space': sum(l['size'] for l in log_locs),
                'command': comandos.borrar_contenido([l['path'] for l in log_locs]),
                'efecto': 'borra'})

        brew_files = [f for f in self.large_files if 'Homebrew/downloads' in f['path']]
        if brew_files:
            size = sum(f['size'] for f in brew_files)
            recommendations.append({'id': 'homebrew', 'tier': 1, 'priority': 'Seguro', 'type': 'Cache de Homebrew',
                'description': f'{len(brew_files)} descargas ({self.format_size(size)})',
                'space': size, 'command': 'brew cleanup --prune=all',
                'efecto': 'irreversible'})

        vscode_locs = [l for l in self.cache_locations
                       if l['type'] == cache_types.VSCODE
                       and ('Application Support/Code' in l['path'] or 'AppData/Roaming/Code' in l['path'])]
        if vscode_locs and sum(l['size'] for l in vscode_locs) > 10 * MB:
            recommendations.append({'id': 'vscode', 'tier': 1, 'priority': 'Seguro', 'type': 'Cache de VS Code',
                'description': f'{self.format_size(sum(l["size"] for l in vscode_locs))} en cache',
                'space': sum(l['size'] for l in vscode_locs),
                'command': comandos.borrar_contenido([l['path'] for l in vscode_locs]),
                'efecto': 'borra'})

        # `npm cache clean` only empties _cacache. Measuring all of ~/.npm here
        # promised space the command could not free, and the menu offered it
        # again after every cleanup.
        npm_locs = [l for l in self.cache_locations
                    if l['type'] == cache_types.NPM and '/.npm' in l['path']
                    and '/_npx' not in l['path']]
        if npm_locs and sum(l['size'] for l in npm_locs) > 50 * MB:
            recommendations.append({'id': 'npm', 'tier': 1, 'priority': 'Seguro', 'type': 'Cache de npm',
                'description': f'{self.format_size(sum(l["size"] for l in npm_locs))} en cache de npm (se regenera con npm install)',
                'space': sum(l['size'] for l in npm_locs), 'command': 'npm cache clean --force',
                'efecto': 'irreversible'})

        npx_locs = [l for l in self.cache_locations
                    if l['type'] == cache_types.NPM and '/.npm/_npx' in l['path']]
        if sum(l['size'] for l in npx_locs) > 50 * MB:
            recommendations.append({'id': 'npx', 'tier': 1, 'priority': 'Seguro', 'type': 'Paquetes de npx',
                'description': f'{self.format_size(sum(l["size"] for l in npx_locs))} de paquetes descargados por npx (npx los baja de nuevo)',
                'space': sum(l['size'] for l in npx_locs),
                'command': comandos.borrar_contenido([l['path'] for l in npx_locs]),
                'efecto': 'borra'})

        # La papelera: espacio que el usuario ya decidió tirar. Nivel 1 sin
        # discusión, y además es lo único que hace que "mover a la papelera"
        # libere algo de verdad en el mismo volumen.
        papelera = [l for l in self.cache_locations
                    if l['type'] == cache_types.TRASH
                    and ('.Trash' in l['path'] or 'RECYCLE.BIN' in l['path']
                         or '.local/share/Trash' in l['path'])]
        if papelera and sum(l['size'] for l in papelera) > 100 * MB:
            total = sum(l['size'] for l in papelera)
            recommendations.append({'id': 'papelera', 'tier': 1, 'priority': 'Seguro', 'type': cache_types.TRASH,
                'description': f'{self.format_size(total)} ya en la papelera',
                'space': total, 'efecto': 'borra',
                'command': comandos.borrar_contenido([l['path'] for l in papelera])})

        # TIER 2: Moderado
        # Two rules, because they lose different things. `simuladores` empties
        # CoreSimulator/Caches (measured as its own cache location), which
        # Simulator rebuilds. `simuladores_no_disponibles` runs `simctl delete
        # unavailable`: those simulators go with their data, for good, so it is
        # 'permanente' and never pre-selected nor run by a background agent.
        # Each promises only what its own command removes (it used to add up
        # every large file under CoreSimulator, installed simulators included).
        # `simctl` is only asked when the scan saw CoreSimulator at all, so a
        # quick measure never runs it.
        caches_sim = str(Path(CACHE_SIMULADORES_USUARIO).expanduser())
        sim_caches = [l for l in self.cache_locations if l['path'] == caches_sim]
        vio_simuladores = sim_caches or any(
            '/CoreSimulator/' in x['path'] for x in self.cache_locations + self.large_files)
        no_disponibles = simuladores_no_disponibles() if vio_simuladores else []
        vaciar = comandos.borrar_contenido([caches_sim]) if sim_caches else ''
        espacio_caches = sum(l['size'] for l in sim_caches) if vaciar else 0
        espacio_no_disp = sum(self.get_directory_size(Path(d)) for d in no_disponibles)
        if vaciar and espacio_caches > 100 * MB:
            recommendations.append({'id': 'simuladores', 'tier': 2, 'priority': 'Moderado', 'type': 'Cache de Simuladores',
                'description': f'{self.format_size(espacio_caches)} en cachés de simuladores',
                'space': espacio_caches,
                'command': vaciar,
                'efecto': 'borra'})
        if no_disponibles and espacio_no_disp > 100 * MB:
            recommendations.append({'id': 'simuladores_no_disponibles', 'tier': 2, 'priority': 'Moderado',
                'type': 'Simuladores no disponibles',
                'description': f'{len(no_disponibles)} simuladores cuyo runtime ya no está instalado; '
                               'se borran con sus apps y sus datos',
                'space': espacio_no_disp,
                'command': 'xcrun simctl delete unavailable',
                'efecto': 'irreversible'})

        old_downloads = [f for f in self.large_files if '/Downloads/' in f['path'] and f['age_days'] > 30]
        if old_downloads:
            size = sum(f['size'] for f in old_downloads)
            # Fold in the user's configured min_size (self.min_size, in bytes,
            # set in __init__ with a 10 MB default) so the diagnostic only
            # lists files worth reviewing -- without this, "old downloads"
            # includes every tiny file older than 30 days, which is a
            # longer and less useful list than what the CLI used to show.
            min_size_mb = int(self.min_size / MB)
            recommendations.append({'id': 'descargas_antiguas', 'tier': 2, 'priority': 'Moderado', 'type': 'Descargas Antiguas',
                'description': f'{len(old_downloads)} archivos en Downloads con más de 30 días ({self.format_size(size)})',
                'space': size, 'command': f'find ~/Downloads -mtime +30 -size +{min_size_mb}M -type f -ls',
                'efecto': 'solo_lista'})

        if self.docker_stats and self.docker_stats['available'] and self.docker_stats['reclaimable'] > 100 * MB:
            recommendations.append({'id': 'docker', 'tier': 2, 'priority': 'Moderado', 'type': 'Docker',
                'description': f'{self.format_size(self.docker_stats["reclaimable"])} recuperable de {self.format_size(self.docker_stats.get("total_size", 0))} total',
                'space': self.docker_stats['reclaimable'], 'command': 'docker system prune -a -f',
                'efecto': 'irreversible'})

        # Cachés de aplicaciones: pueden ocupar mucho y ninguna regla las miraba. Nivel 2 y no 1 porque algunas apps guardan
        # ahí cosas que tardan en regenerarse (índices, miniaturas).
        #
        # IMPORTANT: cache_types.GENERAL también agrupa
        # ~/Library/Developer/CoreSimulator/Devices (simuladores instalados,
        # no una caché regenerable) y /private/var/folders (gestionado por
        # macOS -- ver protection.py y test_puede_borrarse.py). Filtrar solo
        # por type aquí arrastraría ambos a un 'efecto: borra' que no les
        # corresponde -- el mismo defecto que ya se coló una vez con
        # cache_types.XCODE y DerivedData/Archives (ver el comentario en
        # xcode_deriveddata más abajo). Por eso esta regla acota también por
        # ruta, a 'Library/Caches' explícitamente.
        app_caches = [l for l in self.cache_locations
                      if l['type'] == cache_types.GENERAL
                      and 'Library/Caches' in l['path']]
        if app_caches and sum(l['size'] for l in app_caches) > 500 * MB:
            total = sum(l['size'] for l in app_caches)
            recommendations.append({
                'id': 'caches_de_apps', 'tier': 2, 'priority': 'Moderado',
                'type': 'Cachés de aplicaciones',
                'description': f'{self.format_size(total)} en ~/Library/Caches',
                'space': total, 'efecto': 'borra',
                'command': comandos.borrar_contenido(
                    [l['path'] for l in app_caches])})

        # TIER 3: Agresivo
        cache_general = [l for l in self.cache_locations if l['type'] == cache_types.GENERAL and '/.cache' in l['path']]
        if cache_general and sum(l['size'] for l in cache_general) > 100 * MB:
            recommendations.append({'id': 'cache_general', 'tier': 3, 'priority': 'Agresivo', 'type': 'Cache General (~/.cache)',
                'description': f'{self.format_size(sum(l["size"] for l in cache_general))} en ~/.cache (modelos ML, pip, etc. — se re-descargan)',
                'space': sum(l['size'] for l in cache_general),
                'command': 'du -sh ~/.cache/*/ | sort -hr | head -20',
                'efecto': 'solo_lista'})

        # Moved here from the CLI-only copy of this method (it existed only
        # there, so it would have silently disappeared for web users -- and
        # from the menu-bar app too, once the CLI stopped duplicating it).
        #
        # IMPORTANT: cache_types.XCODE covers BOTH
        # ~/Library/Developer/Xcode/DerivedData AND .../Xcode/Archives
        # (classify() matches on the substring 'xcode' anywhere in the path,
        # see analyzer/cache_types.py). Archives hold signed builds and
        # dSYMs needed to symbolicate crashes from already-shipped versions
        # -- they do NOT regenerate on build, unlike DerivedData. Filtering
        # cache_locations by type alone here would silently fold Archives
        # into an 'efecto: borra' rule described as "se regeneran al
        # compilar", which is false and irreversible for real archived
        # builds. detect_smart_recommendations() already has an honest,
        # size-gated rule for Archives ('Xcode Archives Antiguos', id
        # 'xcode_archives_antiguos'), so this rule stays scoped to
        # DerivedData only -- widening it to Archives would also
        # double-count recoverable space against that other rule.
        xcode_locs = [l for l in self.cache_locations
                      if l['type'] == cache_types.XCODE and 'DerivedData' in l['path']]
        if xcode_locs and sum(l['size'] for l in xcode_locs) > 100 * MB:
            recommendations.append({'id': 'xcode_deriveddata', 'tier': 3, 'priority': 'Agresivo', 'type': 'Xcode DerivedData',
                'description': f'{self.format_size(sum(l["size"] for l in xcode_locs))} en datos de compilación (se regeneran al compilar)',
                'space': sum(l['size'] for l in xcode_locs),
                'command': comandos.borrar_contenido([l['path'] for l in xcode_locs]),
                'efecto': 'borra'})

        # Moved here from the CLI-only copy (see comment above).
        sim_runtimes = [f for f in self.large_files
                        if 'iOSSimulatorRuntime' in f['path'] or 'SimRuntime' in f['path']]
        if sim_runtimes and sum(f['size'] for f in sim_runtimes) > GB:
            recommendations.append({'id': 'runtimes_simuladores', 'tier': 3, 'priority': 'Agresivo', 'type': 'Runtimes de Simuladores',
                'description': f'{self.format_size(sum(f["size"] for f in sim_runtimes))} en runtimes de iOS Simulator (eliminar desde Xcode > Settings > Platforms)',
                'space': sum(f['size'] for f in sim_runtimes),
                'command': 'xcrun simctl runtime list',
                'efecto': 'solo_lista'})

        # TIER 4: Máximo
        huge = [f for f in self.large_files if f['size'] > GB and not self.is_protected_path(f['path'])]
        if huge:
            recommendations.append({'id': 'archivos_gigantes', 'tier': 4, 'priority': 'Máximo', 'type': 'Archivos Gigantes',
                'description': f'{len(huge)} archivos > 1GB ({self.format_size(sum(f["size"] for f in huge))})',
                'space': sum(f['size'] for f in huge), 'command': '# Revisa la lista de archivos grandes',
                'efecto': 'solo_lista'})

        # Moved here from the CLI-only copy (see comment above).
        vm_files = [f for f in self.large_files
                    if any(ext in f['extension'] for ext in ['.vmdk', '.vdi', '.qcow2'])]
        if vm_files:
            recommendations.append({'id': 'maquinas_virtuales', 'tier': 4, 'priority': 'Máximo', 'type': 'Máquinas Virtuales',
                'description': f'{len(vm_files)} archivos de VMs ({self.format_size(sum(f["size"] for f in vm_files))})',
                'space': sum(f['size'] for f in vm_files),
                'command': 'find / -name "*.vmdk" -o -name "*.vdi" -o -name "*.qcow2" 2>/dev/null | head -20',
                'efecto': 'solo_lista'})

        recommendations = descartar_recomendaciones_sin_comando(recommendations)
        for r in recommendations:
            r['consecuencia'] = CONSECUENCIAS[r['id']]
        return sorted(recommendations, key=lambda x: (x['tier'], -x['space']))
