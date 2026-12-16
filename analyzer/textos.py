"""The engine's user-facing texts, in Spanish and English.

These are the words that reach the menu-bar app's menu and panel through the
engine's JSON (rule titles of the quick cleanup, the reasons a row cannot be
cleaned, group names) and the CLI's own help. Spanish is the reference: its
texts are the ones the engine always wrote, so nothing changes for a caller
that does not ask for English.

Only labels live here. What a rule deletes, and the ids that name it, are
decided elsewhere and never depend on the language.

The language is chosen once per process: `usar()` from the CLI's `--idioma`,
or from the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`) when the flag is
absent. `t()` reads it at call time, so module constants that must stay
Spanish for their callers (tests, the web) are not affected.
"""
import os
from typing import Mapping, Optional

IDIOMAS = ('es', 'en')
POR_DEFECTO = 'es'

TEXTOS = {
    'es': {
        # Rule titles, by rule id (`CONSECUENCIAS` in disk_analyzer_core).
        'regla.logs': 'Logs del Sistema',
        'regla.homebrew': 'Cache de Homebrew',
        'regla.vscode': 'Cache de VS Code',
        'regla.npm': 'Cache de npm',
        'regla.npx': 'Paquetes de npx',
        'regla.papelera': 'Papelera',
        'regla.simuladores': 'Cache de Simuladores',
        'regla.simuladores_no_disponibles': 'Simuladores no disponibles',
        'regla.descargas_antiguas': 'Descargas Antiguas',
        'regla.docker': 'Docker',
        'regla.docker_build': 'Caché de build',
        'regla.docker_imagenes': 'Imágenes sin usar',
        'regla.simuladores_sistema': 'Cachés de simuladores',
        'regla.cache_huggingface': 'Modelos de Hugging Face',
        'regla.cache_puppeteer': 'Navegadores de Puppeteer',
        'regla.cache_uv': 'Cache de uv',
        'regla.cache_precommit': 'Cache de pre-commit',
        'regla.cache_act': 'Cache de act',
        'regla.caches_de_apps': 'Cachés de aplicaciones',
        'regla.cache_general': 'Cache General (~/.cache)',
        'regla.xcode_deriveddata': 'Xcode DerivedData',
        'regla.runtimes_simuladores': 'Runtimes de Simuladores',
        'regla.archivos_gigantes': 'Archivos Gigantes',
        'regla.maquinas_virtuales': 'Máquinas Virtuales',

        # What the user loses, by consequence (see CONSECUENCIAS).
        'consecuencia.regenera': 'vuelve solo',
        'consecuencia.redescarga': 'hay que volver a descargarlo',
        'consecuencia.permanente': 'se pierde para siempre',
        'consecuencia.solo_lista': 'solo muestra una lista',

        # Why a row is listed but not offered.
        'motivo.solo_informa': 'solo informa',
        'motivo.contenedor_en_uso': 'la usa un contenedor',
        'motivo.volumen_docker': 'guarda datos: no se toca',
        'motivo.uno_por_uno': 'se eligen uno por uno',
        'motivo.worktree_sin_carpeta': 'su carpeta no está: podría haberse movido o estar en otro disco',
        'motivo.worktree_sin_estado': 'git no pudo leer su estado',
        'motivo.worktree_cambios': 'tiene cambios sin commit',
        'motivo.worktree_sin_rama_principal': 'no se sabe cuál es la rama principal',
        'motivo.worktree_sin_mergear': 'la rama no está mergeada',
        'motivo.worktree_sin_comprobar_uso': 'no se pudo comprobar si hay algo trabajando dentro',
        'motivo.worktree_en_uso': 'hay un proceso trabajando dentro',
        'motivo.worktree_sin_ignorados': 'git no pudo leer sus archivos ignorados',
        'motivo.worktree_ignorados': 'tiene archivos ignorados que no se reconstruyen',
        'motivo.worktree_bloqueado': 'está bloqueado',

        # Fixed row titles.
        'ambiente.paquetes_conda': 'Paquetes de conda',
        'ambiente.entorno_conda': 'Entorno conda {nombre}',
        'ambiente.globales_npm': 'Paquetes globales de npm',
        'worktree.sin_rama': '(sin rama)',

        # Groups of large files (`GRUPOS` in analyzer/archivos).
        'grupo.Videos': 'Videos',
        'grupo.Imágenes de disco': 'Imágenes de disco',
        'grupo.Instaladores': 'Instaladores',
        'grupo.Datos y modelos': 'Datos y modelos',
        'grupo.Comprimidos': 'Comprimidos',

        # The CLI.
        'cli.descripcion': 'Analizador de uso de disco multiplataforma con soporte para Docker',
        'cli.ejemplos': (
            'Ejemplos de uso:\n'
            '  %(prog)s ~/                    # Analizar directorio home\n'
            '  %(prog)s C:\\                   # Analizar unidad C: en Windows\n'
            '  %(prog)s --all-drives          # Analizar todas las unidades (Windows)\n'
            '  %(prog)s /Applications         # Analizar aplicaciones\n'
            '  %(prog)s ~/ --min-size 50      # Solo archivos > 50MB\n'
            '  %(prog)s ~/ --export report    # Exportar a report.json\n'
            '  %(prog)s ~/ --clean-cache      # Limpiar cache (con confirmación)\n'
            '  %(prog)s ~/ --clean-docker     # Limpiar Docker\n'
            '  %(prog)s ~/ --clean-all        # Limpiar cache y Docker\n'),
        'cli.path': 'Ruta a analizar (default: directorio actual)',
        'cli.all_drives': 'Analizar todas las unidades disponibles (solo Windows)',
        'cli.min_size': 'Tamaño mínimo de archivo a reportar en MB (default: 10)',
        'cli.export': 'Exportar reporte a archivo JSON',
        'cli.clean_cache': 'Limpiar archivos de cache encontrados',
        'cli.clean_docker': 'Limpiar recursos de Docker no utilizados',
        'cli.clean_all': 'Limpiar cache y Docker',
        'cli.dry_run': 'Simular limpieza sin borrar archivos',
        'cli.html': 'Generar reporte HTML interactivo',
        'cli.quick': 'Solo generar reporte sin análisis completo',
        'cli.proyectos': 'Listar en JSON lo que los proyectos pueden reconstruir',
        'cli.ambientes': 'Listar en JSON los ambientes de Python y Node',
        'cli.docker_detalle': 'Listar en JSON las imágenes y volúmenes de Docker',
        'cli.apps': 'Listar en JSON las apps con el tamaño de sus datos',
        'cli.archivos': 'Listar en JSON los archivos grandes del último análisis, por grupos',
        'cli.guardar_resultado': 'Dejar el análisis donde el analizador web lo encuentra',
        'cli.worktrees': 'Listar en JSON los worktrees de git y su estado',
        'cli.informe': 'Dejar además el informe HTML en este archivo',
        'cli.progreso': 'Escribir el progreso del análisis en FICHERO (JSON, cada segundo)',
        'cli.limpieza_rapida': ('Medir solo las cachés conocidas e imprimir en JSON lo que se '
                                'puede liberar sin revisión (lo usa la app de la barra)'),
        'cli.idioma': 'Idioma de los textos: es o en (por defecto, el de LANG)',
        'cli.solo_windows': '❗ La opción --all-drives solo está disponible en Windows',
        'cli.ruta_no_existe': "❌ Error: La ruta '{ruta}' no existe",
        'cli.tiempo': '⏱️  Tiempo de análisis: {segundos:.2f} segundos',
        'cli.reporte_rapido': '📄 Generando reporte rápido...',
        'cli.no_se_guardo_resultado': 'No se pudo guardar el resultado: {error}',
        'cli.no_se_guardo_informe': 'No se pudo guardar el informe: {error}',
    },
    'en': {
        'regla.logs': 'System logs',
        'regla.homebrew': 'Homebrew cache',
        'regla.vscode': 'VS Code cache',
        'regla.npm': 'npm cache',
        'regla.npx': 'npx packages',
        'regla.papelera': 'Trash',
        'regla.simuladores': 'Simulator cache',
        'regla.simuladores_no_disponibles': 'Unavailable simulators',
        'regla.descargas_antiguas': 'Old downloads',
        'regla.docker': 'Docker',
        'regla.docker_build': 'Build cache',
        'regla.docker_imagenes': 'Unused images',
        'regla.simuladores_sistema': 'Simulator caches',
        'regla.cache_huggingface': 'Hugging Face models',
        'regla.cache_puppeteer': 'Puppeteer browsers',
        'regla.cache_uv': 'uv cache',
        'regla.cache_precommit': 'pre-commit cache',
        'regla.cache_act': 'act cache',
        'regla.caches_de_apps': 'App caches',
        'regla.cache_general': 'General cache (~/.cache)',
        'regla.xcode_deriveddata': 'Xcode DerivedData',
        'regla.runtimes_simuladores': 'Simulator runtimes',
        'regla.archivos_gigantes': 'Huge files',
        'regla.maquinas_virtuales': 'Virtual machines',

        'consecuencia.regenera': 'comes back by itself',
        'consecuencia.redescarga': 'has to be downloaded again',
        'consecuencia.permanente': 'gone for good',
        'consecuencia.solo_lista': 'only shows a list',

        'motivo.solo_informa': 'for information only',
        'motivo.contenedor_en_uso': 'a container uses it',
        'motivo.volumen_docker': 'holds data: left alone',
        'motivo.uno_por_uno': 'chosen one by one',
        'motivo.worktree_sin_carpeta': 'its folder is missing: it may have moved or be on another disk',
        'motivo.worktree_sin_estado': 'git could not read its status',
        'motivo.worktree_cambios': 'has uncommitted changes',
        'motivo.worktree_sin_rama_principal': 'the main branch is unknown',
        'motivo.worktree_sin_mergear': 'the branch is not merged',
        'motivo.worktree_sin_comprobar_uso': 'could not check whether something is working inside',
        'motivo.worktree_en_uso': 'a process is working inside',
        'motivo.worktree_sin_ignorados': 'git could not read its ignored files',
        'motivo.worktree_ignorados': 'has ignored files that are not rebuilt',
        'motivo.worktree_bloqueado': 'it is locked',

        'ambiente.paquetes_conda': 'conda packages',
        'ambiente.entorno_conda': 'conda environment {nombre}',
        'ambiente.globales_npm': 'Global npm packages',
        'worktree.sin_rama': '(no branch)',

        'grupo.Videos': 'Videos',
        'grupo.Imágenes de disco': 'Disk images',
        'grupo.Instaladores': 'Installers',
        'grupo.Datos y modelos': 'Data and models',
        'grupo.Comprimidos': 'Archives',

        'cli.descripcion': 'Cross-platform disk usage analyzer with Docker support',
        'cli.ejemplos': (
            'Examples:\n'
            '  %(prog)s ~/                    # Analyze the home folder\n'
            '  %(prog)s C:\\                   # Analyze drive C: on Windows\n'
            '  %(prog)s --all-drives          # Analyze every drive (Windows)\n'
            '  %(prog)s /Applications         # Analyze applications\n'
            '  %(prog)s ~/ --min-size 50      # Only files > 50MB\n'
            '  %(prog)s ~/ --export report    # Export to report.json\n'
            '  %(prog)s ~/ --clean-cache      # Clean caches (asks first)\n'
            '  %(prog)s ~/ --clean-docker     # Clean Docker\n'
            '  %(prog)s ~/ --clean-all        # Clean caches and Docker\n'),
        'cli.path': 'Path to analyze (default: current folder)',
        'cli.all_drives': 'Analyze every available drive (Windows only)',
        'cli.min_size': 'Smallest file size to report, in MB (default: 10)',
        'cli.export': 'Export the report to a JSON file',
        'cli.clean_cache': 'Clean the cache files found',
        'cli.clean_docker': 'Clean unused Docker resources',
        'cli.clean_all': 'Clean caches and Docker',
        'cli.dry_run': 'Simulate the cleanup without deleting files',
        'cli.html': 'Generate an interactive HTML report',
        'cli.quick': 'Only generate the report, without a full analysis',
        'cli.proyectos': 'List in JSON what projects can rebuild',
        'cli.ambientes': 'List in JSON the Python and Node environments',
        'cli.docker_detalle': 'List in JSON the Docker images and volumes',
        'cli.apps': 'List in JSON the apps with the size of their data',
        'cli.archivos': 'List in JSON the large files of the last analysis, by group',
        'cli.guardar_resultado': 'Leave the analysis where the web analyzer finds it',
        'cli.worktrees': 'List in JSON the git worktrees and their state',
        'cli.informe': 'Also write the HTML report to this file',
        'cli.progreso': 'Write the analysis progress to FILE (JSON, every second)',
        'cli.limpieza_rapida': ('Measure only the known caches and print in JSON what can be '
                                'freed without review (used by the menu-bar app)'),
        'cli.idioma': 'Language of the texts: es or en (default: from LANG)',
        'cli.solo_windows': '❗ The --all-drives option is only available on Windows',
        'cli.ruta_no_existe': "❌ Error: The path '{ruta}' does not exist",
        'cli.tiempo': '⏱️  Analysis time: {segundos:.2f} seconds',
        'cli.reporte_rapido': '📄 Generating a quick report...',
        'cli.no_se_guardo_resultado': 'Could not save the result: {error}',
        'cli.no_se_guardo_informe': 'Could not save the report: {error}',
    },
}

_actual = POR_DEFECTO


def normalizar(idioma: Optional[str]) -> str:
    """A language tag as one of IDIOMAS: 'es…' is Spanish, any other real
    language English. Nothing, 'C' or 'POSIX' (no language chosen) is the
    default, Spanish, as the engine always wrote."""
    etiqueta = (idioma or '').strip().lower()
    if not etiqueta or etiqueta in ('c', 'posix') or etiqueta.startswith(('c.', 'posix.')):
        return POR_DEFECTO
    return 'es' if etiqueta.startswith('es') else 'en'


def idioma_de_entorno(entorno: Optional[Mapping[str, str]] = None) -> str:
    """The language of the environment, as POSIX ranks it: LC_ALL, then
    LC_MESSAGES, then LANG; the first one set decides."""
    entorno = os.environ if entorno is None else entorno
    for variable in ('LC_ALL', 'LC_MESSAGES', 'LANG'):
        valor = entorno.get(variable)
        if valor:
            return normalizar(valor)
    return POR_DEFECTO


def idioma_de_cabecera(cabecera: Optional[str]) -> str:
    """The first language of an HTTP Accept-Language header; without one,
    the default."""
    primero = (cabecera or '').split(',')[0].split(';')[0]
    return normalizar(primero)


def usar(idioma: Optional[str]) -> str:
    """Sets the language of this process; returns it normalised."""
    global _actual
    _actual = normalizar(idioma)
    return _actual


def actual() -> str:
    return _actual


def t(clave: str, idioma: Optional[str] = None, **valores) -> str:
    """The text for `clave` in `idioma` (by default the process's). A key
    missing in English falls back to Spanish; one missing in both raises."""
    tabla = TEXTOS[normalizar(idioma) if idioma else _actual]
    texto = tabla.get(clave)
    if texto is None:
        texto = TEXTOS[POR_DEFECTO][clave]
    return texto.format(**valores) if valores else texto


def titulo_regla(id_regla: Optional[str], idioma: Optional[str] = None,
                 alternativa: str = '') -> str:
    """A rule's title by its id; a rule without one keeps `alternativa`."""
    clave = f'regla.{id_regla}'
    if clave not in TEXTOS[POR_DEFECTO]:
        return alternativa
    return t(clave, idioma)
