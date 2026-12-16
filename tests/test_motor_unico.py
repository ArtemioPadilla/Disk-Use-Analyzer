"""La CLI y la web tienen que ver las mismas recomendaciones.

Antes había dos copias: una en `disk_analyzer_core.py`, que usa la web, y otra
en `disk_analyzer.py`, que usan la CLI y la app de bandeja. Desde la fusión, la
CLI delega en el motor compartido; lo que puede divergir ahora es la
delegación (qué estado del escaneo le pasa al motor y qué hace con lo que
devuelve), y eso es lo que fijan los tests de paridad de abajo.

Además, ninguna recomendación tiene identificador estable: `type` es una cadena
de display en español y ya difiere entre copias ('Cache de Simuladores' contra
'Cache de Simuladores iOS'). Sin `id` no se puede configurar nada.

Los IDs que produce `DiskAnalyzerCore.generate_recommendations()` están en
`IDS_ESPERADOS`, y un test comprueba que son todos los que declara su código.

Ronda de arreglo 1: `_preparar` original dejaba `large_files = []` y no
poblaba `docker_stats`/`cache_locations` con nada realista, así que la
"comparación completa" solo se verificó a mano en un script desechable que
nunca quedó en el repositorio -- exactamente el hueco que este fixture
cierra. El estado sintético de `_estado_sintetico()` dispara todas las reglas
a la vez, así que la comparación deja de ser vacua en una máquina/runner sin
cachés reales. (Decía disparar las 12 de entonces mientras el motor ya tenía
`caches_de_apps`, `papelera` y luego `npx`: ninguna de las tres entraba.)
"""
import inspect
import re
import os
import sys
from unittest.mock import patch

sys.path.insert(0, '.')
from analyzer import cache_types
from disk_analyzer import DiskAnalyzer, MB, GB
from disk_analyzer_core import DiskAnalyzerCore

IDS_ESPERADOS = {
    'logs', 'homebrew', 'vscode', 'npm', 'npx', 'papelera', 'simuladores',
    'simuladores_no_disponibles',
    'descargas_antiguas', 'docker', 'caches_de_apps', 'cache_general',
    'xcode_deriveddata', 'runtimes_simuladores', 'archivos_gigantes',
    'maquinas_virtuales',
}

# Not the default (10 MB), so a delegation that forgets to pass it shows up
# as a different 'descargas_antiguas' command.
MIN_SIZE_MB = 77


def _ids_de_las_reglas_del_motor():
    """Every rule id `generate_recommendations()` can emit, read from its code.

    So a rule added to the engine without a case in `_estado_sintetico()`
    fails here instead of going untested by every parity check below.
    """
    fuente = inspect.getsource(DiskAnalyzerCore.generate_recommendations)
    return set(re.findall(r"'id': '([a-z_]+)'", fuente))


def _estado_sintetico(home=None):
    """Estado sintético diseñado para disparar todas las reglas de nivel a la
    vez, sin depender de qué cachés existan de verdad en la máquina que
    corre el test. Devuelve (cache_locations, large_files, docker_stats).

    `home` por defecto es el $HOME real de quien corre el test, no un
    '/Users/prueba' sintético: desde que generate_recommendations() descarta
    toda recomendación con 'command' vacío (Task 7, ronda de arreglo 1), un
    home sintético cae bajo '/Users' (RUTAS_DE_DATOS_DE_USUARIO), su comando
    sale vacío por la verja de protection.puede_borrarse, y la recomendación
    entera desaparece -- exactamente lo que este fixture necesita evitar
    para poder seguir dependiendo de todas las reglas presentes a la vez. Sigue
    aceptando un `home` explícito para quien quiera aislarse del $HOME real
    a propósito."""
    if home is None:
        home = os.path.expanduser('~')
    cache_locations = [
        {'path': f'{home}/Library/Logs', 'size': 50 * MB, 'type': 'Logs del Sistema'},
        {'path': f'{home}/Library/Application Support/Code/Cache', 'size': 50 * MB, 'type': 'VS Code Cache'},
        {'path': f'{home}/.npm', 'size': 200 * MB, 'type': 'NPM Cache'},
        {'path': f'{home}/.npm/_npx', 'size': 100 * MB, 'type': cache_types.NPM},
        {'path': f'{home}/.Trash', 'size': 300 * MB, 'type': cache_types.TRASH},
        {'path': f'{home}/Library/Caches', 'size': 1 * GB, 'type': cache_types.GENERAL},
        {'path': f'{home}/.cache/huggingface', 'size': 500 * MB, 'type': 'Cache General'},
        {'path': f'{home}/Library/Developer/Xcode/DerivedData', 'size': 500 * MB, 'type': 'Xcode Cache'},
        # Deliberadamente también incluye Archives, clasificado igual (XCODE)
        # que DerivedData -- ver test_xcode_deriveddata_no_incluye_archives.
        {'path': f'{home}/Library/Developer/Xcode/Archives', 'size': 2 * GB, 'type': 'Xcode Cache'},
        # What the `simuladores` rule empties (round 3, E1.3): it no longer
        # fires from the large files under CoreSimulator/Devices below.
        {'path': f'{home}/Library/Developer/CoreSimulator/Caches', 'size': 300 * MB, 'type': 'Cache General'},
    ]
    large_files = [
        {'path': f'{home}/Library/Caches/Homebrew/downloads/foo.tar.gz', 'size': 300 * MB,
         'extension': '.gz', 'age_days': 5},
        {'path': f'{home}/Library/Developer/CoreSimulator/Devices/ABCD/data/foo.bin', 'size': 400 * MB,
         'extension': '.bin', 'age_days': 5},
        {'path': f'{home}/Downloads/old_installer.dmg', 'size': 700 * MB,
         'extension': '.dmg', 'age_days': 60},
        {'path': f'{home}/Library/Developer/CoreSimulator/Profiles/Runtimes/'
                  'iOSSimulatorRuntime.simruntime/big.dat',
         'size': 2 * GB, 'extension': '.dat', 'age_days': 5},
        {'path': '/tmp/huge_video_file.mov', 'size': int(1.5 * GB), 'extension': '.mov', 'age_days': 5},
        {'path': f'{home}/VMs/ubuntu.vmdk', 'size': 3 * GB, 'extension': '.vmdk', 'age_days': 5},
    ]
    docker_stats = {'available': True, 'reclaimable': 500 * MB, 'total_size': 800 * MB}
    return cache_locations, large_files, docker_stats


# One simulator whose runtime is gone, as `simctl` would report it, so the
# fixture also fires `simuladores_no_disponibles` on a machine without Xcode.
NO_DISPONIBLE = os.path.expanduser('~/Library/Developer/CoreSimulator/Devices/DEAD-BEEF')


def _preparar(obj, cache_locations, large_files=None, docker_stats=None):
    obj.cache_locations = list(cache_locations)
    obj.large_files = list(large_files) if large_files is not None else []
    obj.docker_stats = docker_stats
    medir = DiskAnalyzerCore.get_directory_size

    def tamano(self, d):
        return 600 * MB if str(d) == NO_DISPONIBLE else medir(self, d)

    with patch('disk_analyzer_core.simuladores_no_disponibles', return_value=[NO_DISPONIBLE]), \
            patch.object(DiskAnalyzerCore, 'get_directory_size', tamano):
        return obj.generate_recommendations()


def test_las_dos_interfaces_recomiendan_lo_mismo():
    """Estado sintético que dispara todas las reglas, no un escaneo del disco
    real: así la aserción es la misma en cualquier máquina, tenga o no
    cachés reales.

    Desde la fusión las dos clases corren el mismo código, así que comparar
    solo id, nivel y comando era casi una tautología: pasaba aunque la CLI no
    le pasara al motor su `min_size`, o aunque retocara lo que el motor
    devuelve. Ahora se compara la recomendación entera, con un `min_size`
    distinto del de por defecto.

    detect_smart_recommendations() se neutraliza aquí a propósito: es una
    fuente CLI-only, deliberadamente distinta entre interfaces (ver
    docstring del módulo y tests/test_efecto_recomendaciones.py), así que
    compararla junto a las reglas compartidas mezclaría dos contratos
    distintos. Que la delegación siga llamándola de verdad está cubierto
    por test_la_delegacion_preserva_detect_smart_recommendations más abajo.
    """
    locs, files, docker = _estado_sintetico()

    del_core = _preparar(DiskAnalyzerCore('.', min_size_mb=MIN_SIZE_MB), locs, files, docker)
    with patch.object(DiskAnalyzer, 'detect_smart_recommendations', return_value=[]):
        del_cli = _preparar(DiskAnalyzer('.', min_size_mb=MIN_SIZE_MB), locs, files, docker)

    assert {r['id'] for r in del_core} == IDS_ESPERADOS, sorted(r['id'] for r in del_core)
    assert del_cli == del_core


def test_la_cli_no_tiene_reglas_propias():
    """El contrato compartido: las reglas por niveles de la CLI son las del
    motor, calculadas sobre el escaneo de la propia CLI.

    Se sustituye el motor por uno que devuelve una recomendación centinela y
    apunta con qué estado lo llamaron. Si la CLI volviera a tener una copia
    de las reglas, la centinela no saldría; si dejara de pasar parte de su
    escaneo, el motor lo vería distinto.
    """
    llamadas = []
    centinela = {'id': 'centinela', 'tier': 1, 'space': 1, 'command': 'true'}

    def motor_falso(self):
        llamadas.append(self)
        return [dict(centinela)]

    locs, files, docker = _estado_sintetico()
    cli = DiskAnalyzer('.', min_size_mb=MIN_SIZE_MB)
    cli.cache_locations = locs
    cli.large_files = files
    cli.docker_stats = docker
    with patch.object(DiskAnalyzerCore, 'generate_recommendations', motor_falso), \
            patch.object(DiskAnalyzer, 'detect_smart_recommendations', return_value=[]):
        recs = cli.generate_recommendations()

    assert recs == [centinela]
    assert len(llamadas) == 1, "la CLI tiene que preguntar al motor una sola vez"
    motor = llamadas[0]
    assert motor.cache_locations == locs
    assert motor.large_files == files
    assert motor.docker_stats == docker
    assert motor.min_size == cli.min_size == MIN_SIZE_MB * MB


def test_la_delegacion_preserva_detect_smart_recommendations():
    """Trampa 1 del task original: la delegación tiene que seguir llamando
    a detect_smart_recommendations() y anexar su salida, no solo devolver
    lo que presta el core. Si un refactor futuro "simplifica" la delegación
    a un simple `return prestado.generate_recommendations()`, esta prueba
    lo atrapa."""
    cli = DiskAnalyzer('.')
    cli.cache_locations = []
    cli.large_files = []
    cli.docker_stats = None
    # Homebrew and Anaconda Python, both over 100 MB: the one smart rule that
    # fires from directory_sizes alone (the orphan node_modules rule that used
    # to be the probe here was removed in round 3, E1.1).
    cli.directory_sizes['/opt/homebrew/lib/python3.11'] = 150 * MB
    cli.directory_sizes['/opt/anaconda3/lib/python3.11'] = 150 * MB

    recs = cli.generate_recommendations()
    tipos = [r['type'] for r in recs]
    assert 'Multiples Instalaciones Python' in tipos, (
        "detect_smart_recommendations() ya no se refleja en "
        "generate_recommendations(): la delegación perdió la trampa 1"
    )


def test_los_ids_son_estables_y_no_son_texto_de_interfaz():
    locs, files, docker = _estado_sintetico()
    core = DiskAnalyzerCore('.')
    for r in _preparar(core, locs, files, docker):
        ident = r.get('id', '')
        assert ident, f"{r.get('type')} no tiene id"
        assert ident.islower() and ' ' not in ident, (
            f"{ident!r} parece texto de interfaz, no un identificador"
        )
        assert ident.isascii(), f"{ident!r} no es ascii: no sirve como clave"


def test_los_ids_no_se_repiten():
    locs, files, docker = _estado_sintetico()
    core = DiskAnalyzerCore('.')
    ids = [r['id'] for r in _preparar(core, locs, files, docker)]
    assert len(ids) == len(set(ids)), f"ids duplicados: {ids}"


def test_todas_las_reglas_disparan_con_el_estado_sintetico():
    """Fija la cobertura: si una regla deja de disparar (o una nueva no
    declara su id), este test lo nota aunque la máquina que lo corre no
    tenga ni un solo caché real -- a diferencia de los tests anteriores a
    esta ronda, que dependían del disco real y podían pasar vacíamente."""
    locs, files, docker = _estado_sintetico()
    core = DiskAnalyzerCore('.')
    recs = _preparar(core, locs, files, docker)
    assert len(recs) == len(IDS_ESPERADOS), (
        f"se esperaban {len(IDS_ESPERADOS)} recomendaciones, hubo {len(recs)}: "
        f"{[r['id'] for r in recs]}")
    assert {r['id'] for r in recs} == IDS_ESPERADOS


def test_el_estado_sintetico_cubre_todas_las_reglas_del_motor():
    """`IDS_ESPERADOS` no puede quedarse atrás del motor: antes decía "las
    12 reglas" cuando el motor ya tenía 14, y las que faltaban (justo
    `caches_de_apps` y `papelera`, las que borran) no las cubría ningún test
    de paridad."""
    assert _ids_de_las_reglas_del_motor() == IDS_ESPERADOS


def _un_download_viejo():
    return [{'path': '/Users/x/Downloads/old.zip', 'size': 5 * MB,
              'age_days': 45, 'extension': '.zip'}]


def test_descargas_antiguas_respeta_min_size_en_el_core():
    """La regla del core tiene que reflejar self.min_size en el comando, no
    un umbral fijo -- si no, 'Descargas Antiguas' lista hasta los ficheros
    minúsculos, algo mucho menos útil que lo que mostraba la CLI antes de
    la fusión."""
    core = DiskAnalyzerCore('.', min_size_mb=42)
    core.cache_locations = []
    core.docker_stats = None
    core.large_files = _un_download_viejo()
    recs = {r['id']: r for r in core.generate_recommendations()}
    assert 'descargas_antiguas' in recs
    assert '+42M' in recs['descargas_antiguas']['command'], recs['descargas_antiguas']['command']


def test_la_cli_propaga_min_size_al_core_prestado():
    """Regresión: la delegación de disk_analyzer.py olvidaba pasar
    min_size al DiskAnalyzerCore prestado, así que 'Descargas Antiguas'
    dejaba de filtrar por tamaño para la CLI (y para la web, que comparte
    la misma regla) sin que ningún test lo anclara."""
    cli = DiskAnalyzer('.', min_size_mb=77)
    cli.cache_locations = []
    cli.docker_stats = None
    cli.large_files = _un_download_viejo()
    recs = {r['id']: r for r in cli.generate_recommendations()}
    assert 'descargas_antiguas' in recs
    assert '+77M' in recs['descargas_antiguas']['command'], recs['descargas_antiguas']['command']


def test_min_size_cero_no_diverge_entre_cli_y_core():
    """disk_analyzer.DiskAnalyzer siempre puso un piso de 1 MB
    (`max(min_size_mb, 1)`); DiskAnalyzerCore no lo tenía, así que con
    min_size_mb=0 la web generaba '-size +0M' (un filtro que no filtra
    nada) mientras la CLI generaba '-size +1M'. Ambas clases tienen que
    coincidir ahora que comparten la misma regla."""
    core = DiskAnalyzerCore('.', min_size_mb=0)
    core.cache_locations = []
    core.docker_stats = None
    core.large_files = _un_download_viejo()

    cli = DiskAnalyzer('.', min_size_mb=0)
    cli.cache_locations = []
    cli.docker_stats = None
    cli.large_files = _un_download_viejo()
    with patch.object(DiskAnalyzer, 'detect_smart_recommendations', return_value=[]):
        cli_recs = {r['id']: r for r in cli.generate_recommendations()}

    core_recs = {r['id']: r for r in core.generate_recommendations()}

    assert '+1M' in core_recs['descargas_antiguas']['command'], core_recs['descargas_antiguas']['command']
    assert core_recs['descargas_antiguas']['command'] == cli_recs['descargas_antiguas']['command']


def test_xcode_deriveddata_no_incluye_archives():
    """CRÍTICO: cache_types.XCODE clasifica tanto DerivedData como Archives
    (classify() solo mira si 'xcode' aparece en la ruta). Al mover esta
    regla al core, filtrar por type=XCODE a secas metía los .xcarchive --
    builds firmadas y dSYMs de versiones ya publicadas, irreversibles -- en
    un comando 'rm -rf' descrito como "se regeneran al compilar". Este test
    fija que el comando solo toca DerivedData.

    Usa el $HOME real (no '/Users/prueba' como el resto del fixture): desde
    que comandos.py instala la verja de protection.puede_borrarse (Task 7),
    esta genera comandos reales para rutas dentro del HOME real -- un HOME
    sintético cae bajo '/Users' (RUTAS_DE_DATOS_DE_USUARIO) y el comando
    saldría vacío, lo que volvería vacuas las dos aserciones de contenido de
    abajo."""
    home = os.path.expanduser('~')
    core = DiskAnalyzerCore('.')
    core.cache_locations = [
        {'path': f'{home}/Library/Developer/Xcode/DerivedData', 'size': 500 * MB, 'type': 'Xcode Cache'},
        {'path': f'{home}/Library/Developer/Xcode/Archives', 'size': 5 * GB, 'type': 'Xcode Cache'},
    ]
    core.large_files = []
    core.docker_stats = None

    recs = {r['id']: r for r in core.generate_recommendations()}
    assert 'xcode_deriveddata' in recs
    comando = recs['xcode_deriveddata']['command']
    assert 'DerivedData' in comando
    assert 'Archives' not in comando, (
        f"el comando de xcode_deriveddata no debe tocar Archives: {comando!r}"
    )
    # El espacio reportado tampoco debe incluir los Archives (5 GB de la
    # fixture): si el filtro se ampliara otra vez, este assert también lo
    # atraparía aunque alguien reescribiera el comando a mano.
    assert recs['xcode_deriveddata']['space'] == 500 * MB
