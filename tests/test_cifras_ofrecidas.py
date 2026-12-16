"""E1.2 y E1.3: las cifras prometen solo lo que se puede liberar.

- La cifra de cabecera (`cache_size`, y con ella `recoverable_space`) sumaba
  todas las carpetas de caché conocidas: ~/Downloads, los datos de Docker,
  /private/var/folders y los simuladores instalados, que ninguna regla ofrece
  limpiar, más todo fichero grande de más de seis meses (del usuario).
- `simuladores` prometía todo lo que hubiera bajo CoreSimulator, simuladores
  instalados incluidos, y su comando solo vacía CoreSimulator/Caches y quita
  los simuladores no disponibles.

Estado sintético: nada de esto depende de las cachés de la máquina.
"""
import json
import os
import subprocess
from unittest.mock import patch

import pytest

import disk_analyzer_core
from disk_analyzer import DiskAnalyzer
from disk_analyzer_core import (
    DiskAnalyzerCore, GB, MB, cifras_de_lo_ofrecido, simuladores_no_disponibles,
)
from analyzer.protection import puede_borrarse

CASA = os.path.expanduser('~')


def _estado(obj, docker_reclaimable=50 * MB):
    """Lo que inflaba la cifra, más dos cachés que sí se ofrecen."""
    obj.cache_locations = [
        # Se ofrecen: caches_de_apps (> 500 MB) y logs (> 10 MB).
        {'path': f'{CASA}/Library/Caches', 'size': 1 * GB, 'type': 'Cache General'},
        {'path': f'{CASA}/Library/Logs', 'size': 50 * MB, 'type': 'Logs del Sistema'},
        # No las limpia ninguna regla.
        {'path': f'{CASA}/Downloads', 'size': 5 * GB, 'type': 'Descargas'},
        {'path': f'{CASA}/.docker', 'size': 3 * GB, 'type': 'Docker'},
        {'path': f'{CASA}/Library/Containers/com.docker.docker/Data', 'size': 20 * GB, 'type': 'Docker'},
        {'path': '/private/var/folders', 'size': 2 * GB, 'type': 'Temporales'},
        {'path': f'{CASA}/Library/Developer/CoreSimulator/Devices', 'size': 10 * GB,
         'type': 'Cache General'},
    ]
    obj.large_files = [
        # Del usuario y viejo: no es caché ni se ofrece limpiarlo.
        {'path': f'{CASA}/Documents/proyecto/video.mov', 'size': 4 * GB, 'age_days': 400,
         'extension': '.mov', 'is_cache': False},
    ]
    obj.docker_stats = {'available': True, 'reclaimable': docker_reclaimable,
                        'total_size': 30 * GB}
    obj.disk_usage = None


@pytest.fixture(autouse=True)
def _sin_simctl():
    with patch.object(disk_analyzer_core, 'simuladores_no_disponibles', return_value=[]):
        yield


def test_la_cifra_de_cabecera_del_motor_suma_solo_lo_ofrecido():
    core = DiskAnalyzerCore('.')
    _estado(core)
    resumen = core.generate_report()['summary']
    assert resumen['cache_size'] == 1 * GB + 50 * MB
    assert resumen['recoverable_space'] == 1 * GB + 50 * MB
    # Los ficheros viejos del usuario siguen como dato propio, aparte.
    assert resumen['old_files_size'] == 4 * GB


def test_docker_cuenta_solo_cuando_su_regla_se_ofrece_y_no_como_cache():
    core = DiskAnalyzerCore('.')
    _estado(core, docker_reclaimable=2 * GB)
    resumen = core.generate_report()['summary']
    assert resumen['recoverable_space'] == 1 * GB + 50 * MB + 2 * GB
    assert resumen['cache_size'] == 1 * GB + 50 * MB, "Docker se redescarga: no es caché"


def test_la_cli_da_las_mismas_cifras_que_el_motor():
    """La app de bandeja deja el informe de la CLI para la web
    (`--guardar-resultado`): sin `cache_size` la web mostraba 0."""
    core = DiskAnalyzerCore('.')
    _estado(core)
    cli = DiskAnalyzer('.')
    _estado(cli)
    with patch.object(DiskAnalyzer, 'detect_smart_recommendations', return_value=[]):
        de_cli = cli.generate_report()['summary']
    de_core = core.generate_report()['summary']
    assert de_cli['cache_size'] == de_core['cache_size'] == 1 * GB + 50 * MB
    assert de_cli['recoverable_space'] == de_core['recoverable_space']


def test_solo_cuenta_lo_que_la_hoja_de_revision_ofreceria():
    """Mismo criterio que `planDe` en web/src/lib/limpieza.ts."""
    recs = [
        {'id': 'a', 'space': 100, 'efecto': 'borra', 'consecuencia': 'regenera', 'command': 'cmd a'},
        {'id': 'b', 'space': 200, 'efecto': 'irreversible', 'consecuencia': 'redescarga', 'command': 'cmd b'},
        {'id': 'c', 'space': 400, 'efecto': 'borra', 'consecuencia': 'permanente', 'command': 'cmd c'},
        # Nada de esto se ofrece:
        {'id': 'd', 'space': 1000, 'efecto': 'solo_lista', 'consecuencia': 'solo_lista', 'command': 'find x -ls'},
        {'id': 'e', 'space': 2000, 'efecto': 'borra', 'consecuencia': 'regenera', 'command': '# revisa'},
        {'id': 'f', 'space': 4000, 'efecto': 'borra', 'consecuencia': 'regenera', 'command': ''},
        {'id': 'g', 'space': 8000, 'consecuencia': 'regenera', 'command': 'sin efecto'},
        # El mismo comando dos veces se ofrece una vez.
        {'id': 'h', 'space': 100, 'efecto': 'borra', 'consecuencia': 'regenera', 'command': 'cmd a'},
    ]
    assert cifras_de_lo_ofrecido(recs) == {'recoverable_space': 700, 'cache_size': 100}


# -- E1.3: simuladores --

def _con_simuladores(obj, caches=300 * MB):
    obj.cache_locations = [
        {'path': f'{CASA}/Library/Developer/CoreSimulator/Caches', 'size': caches,
         'type': 'Cache General'},
        {'path': f'{CASA}/Library/Developer/CoreSimulator/Devices', 'size': 40 * GB,
         'type': 'Cache General'},
    ]
    obj.large_files = [
        {'path': f'{CASA}/Library/Developer/CoreSimulator/Devices/ABCD/data/app.bin',
         'size': 5 * GB, 'age_days': 3, 'extension': '.bin', 'is_cache': False},
    ]
    obj.docker_stats = None
    return {r['id']: r for r in obj.generate_recommendations()}


def test_simuladores_promete_solo_su_cache_y_no_los_instalados():
    regla = _con_simuladores(DiskAnalyzerCore('.'))['simuladores']
    assert regla['space'] == 300 * MB
    assert 'Devices' not in regla['command']
    assert 'simctl' not in regla['command'], "sin simuladores no disponibles no hace falta simctl"
    caches = f'{CASA}/Library/Developer/CoreSimulator/Caches'
    assert regla['command'].startswith('find ') and caches in regla['command']
    assert regla['efecto'] == 'borra'


def _con_no_disponibles(tmp_path, tamano, caches=200 * MB):
    no_disponible = tmp_path / 'DEAD-BEEF'
    no_disponible.mkdir()
    medir = DiskAnalyzerCore.get_directory_size

    def falso(self, d):
        return tamano if str(d) == str(no_disponible) else medir(self, d)

    with patch.object(disk_analyzer_core, 'simuladores_no_disponibles',
                      return_value=[str(no_disponible)]), \
            patch.object(DiskAnalyzerCore, 'get_directory_size', falso):
        return _con_simuladores(DiskAnalyzerCore('.'), caches=caches)


def test_los_simuladores_no_disponibles_son_su_propia_regla_y_no_vuelven(tmp_path):
    """`simctl delete unavailable` removes simulators with their apps and data:
    they do not come back by themselves. Folded into the cache rule they were
    'regenera' -- pre-selected, and runnable by a background agent."""
    reglas = _con_no_disponibles(tmp_path, 2 * GB)
    cache = reglas['simuladores']
    assert cache['space'] == 200 * MB
    assert 'simctl' not in cache['command']
    assert cache['consecuencia'] == 'regenera'
    sin = reglas['simuladores_no_disponibles']
    assert sin['command'] == 'xcrun simctl delete unavailable'
    assert sin['space'] == 2 * GB
    assert sin['efecto'] == 'irreversible'
    assert sin['consecuencia'] == 'permanente'
    assert 'datos' in sin['description']


def test_los_simuladores_no_disponibles_nunca_los_corre_un_agente(tmp_path):
    from disk_analyzer_core import limpiezas_rapidas
    rapidas = {r['id']: r for r in limpiezas_rapidas(list(_con_no_disponibles(tmp_path, 2 * GB).values()))}
    assert rapidas['simuladores_no_disponibles']['consecuencia'] == 'permanente'
    assert rapidas['simuladores']['consecuencia'] == 'regenera'


def test_pocos_simuladores_no_disponibles_no_se_ofrecen(tmp_path):
    assert 'simuladores_no_disponibles' not in _con_no_disponibles(tmp_path, 2 * MB)


def test_simuladores_no_se_ofrece_si_su_cache_es_pequena():
    assert 'simuladores' not in _con_simuladores(DiskAnalyzerCore('.'), caches=20 * MB)


def test_la_cache_de_simuladores_pasa_la_verja_y_los_instalados_no():
    assert puede_borrarse(f'{CASA}/Library/Developer/CoreSimulator/Caches')
    assert puede_borrarse(f'{CASA}/Library/Developer/CoreSimulator/Caches/dyld/x')
    assert not puede_borrarse(f'{CASA}/Library/Developer/CoreSimulator/Devices')
    assert not puede_borrarse(f'{CASA}/Library/Developer/CoreSimulator')


def test_simuladores_no_disponibles_lee_simctl_sin_fiarse_de_sus_rutas(tmp_path):
    (tmp_path / 'AAAA').mkdir()
    (tmp_path / 'BBBB').mkdir()
    (tmp_path / 'enlace').symlink_to(tmp_path / 'AAAA')
    salida = {'devices': {'runtime-viejo': [
        {'udid': 'AAAA', 'isAvailable': False},
        {'udid': 'BBBB', 'isAvailable': True},            # disponible: no se toca
        {'udid': 'CCCC', 'isAvailable': False},           # sin carpeta
        {'udid': '../../Documents', 'isAvailable': False},
        {'udid': 'enlace', 'isAvailable': False},          # un enlace nunca cuenta
        {'isAvailable': False},
    ]}}
    respuesta = subprocess.CompletedProcess([], 0, stdout=json.dumps(salida), stderr='')
    with patch('disk_analyzer_core.shutil.which', return_value='/usr/bin/xcrun'), \
            patch('disk_analyzer_core.subprocess.run', return_value=respuesta):
        assert simuladores_no_disponibles(str(tmp_path)) == [str(tmp_path / 'AAAA')]


def test_simuladores_no_disponibles_sin_xcrun_no_llama_a_nada():
    with patch('disk_analyzer_core.shutil.which', return_value=None), \
            patch('disk_analyzer_core.subprocess.run') as run:
        assert simuladores_no_disponibles() == []
    run.assert_not_called()
