"""E1.4: los comandos del informe HTML pasan por el mismo camino que el resto.

Antes cada comando del informe se armaba a mano:

- `delete_cmd` escapaba la ruta por su cuenta y solo miraba
  `is_protected_path`: daba `rm -f` para cualquier fichero del usuario.
- El script de duplicados escapaba en JavaScript, dentro de un f-string de
  Python: `'\\\\''` llegaba al navegador como `'\\''`, que JavaScript lee como
  tres comillas. `l'été` rompía el comando y `x' ; rm -rf victima ; '` lo
  ejecutaba. Además borraba por un hash parcial (primeros y últimos 8 KB).
- Los comandos por categoría borraban sin verja (`find ... -delete`,
  `rm -rf` de cualquier `node_modules`, `sudo rm -rf /var/log/*.log`).
- El botón "Copiar comandos seguros" metía un JSON con comillas dobles en un
  atributo entre comillas dobles: el atributo se cerraba en la primera.
"""
import json
import os
import re
import shlex
import subprocess
import tempfile
from html.parser import HTMLParser
from pathlib import Path
from unittest.mock import patch

import pytest

from analyzer import comandos
from disk_analyzer import DiskAnalyzer, MB, _json_en_script
from disk_analyzer_core import DiskAnalyzerCore

CASA = os.path.expanduser('~')
CACHES = os.path.join(CASA, 'Library/Caches')


@pytest.fixture
def caja():
    """Sandbox inside a cache the deletion gate knows."""
    os.makedirs(CACHES, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHES) as d:
        yield Path(d)


def _informe(large_files=(), duplicates=(), recommendations=()):
    return {
        'summary': {'total_size': 1024, 'files_scanned': 2, 'large_files_count': len(large_files),
                    'recoverable_space': 0, 'cache_size': 0},
        'large_files': list(large_files), 'top_directories': [], 'cache_locations': [],
        'recommendations': list(recommendations), 'top_file_types': [], 'docker': None,
        'disk_usage': None, 'duplicates': list(duplicates),
    }


def _fichero(ruta):
    return {'path': str(ruta), 'size': 20 * MB, 'age_days': 5,
            'extension': Path(ruta).suffix, 'is_cache': True}


class _Inputs(HTMLParser):
    def __init__(self):
        super().__init__()
        self.casillas = []
        self.botones = {}

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == 'input' and 'file-checkbox' in (a.get('class') or ''):
            self.casillas.append(a)
        if tag == 'button' and a.get('id'):
            self.botones[a['id']] = a


def _parsear(html):
    p = _Inputs()
    p.feed(html)
    return p


def _ejecutar_script(script, cwd):
    return subprocess.run(['bash', '-c', script], input='s\n', text=True, cwd=cwd,
                          capture_output=True)


# -- delete_cmd --

def test_delete_cmd_pasa_por_la_verja_y_escapa_la_ruta(caja):
    en_cache = caja / "l'été &quot; \"raro\".bin"
    del_usuario = Path(CASA) / 'Documents' / 'informe.pdf'
    html = DiskAnalyzer('.').generate_html_report(
        _informe([_fichero(en_cache), _fichero(del_usuario)]))
    casillas = {c['data-id']: c for c in _parsear(html).casillas}

    # The attribute, once the browser decodes it, is the command itself.
    cmd = casillas['0']['data-cmd']
    assert shlex.split(cmd) == ['rm', '-f', str(en_cache)]
    assert cmd == comandos.borrar_fichero(str(en_cache))

    # The user's own file gets no `rm`: the gate leaves it to the Finder.
    assert casillas['1']['data-cmd'] == ''
    assert 'disabled' in casillas['1']


def test_el_comando_del_informe_borra_ese_fichero_y_nada_mas(caja):
    objetivo = caja / "x' ; rm -rf victima ; touch pwned '"
    objetivo.write_text('x')
    (caja / 'victima').mkdir()
    html = DiskAnalyzer('.').generate_html_report(_informe([_fichero(objetivo)]))
    cmd = _parsear(html).casillas[0]['data-cmd']
    subprocess.run(['/bin/sh', '-c', cmd], cwd=caja, check=True)
    assert not objetivo.exists()
    assert (caja / 'victima').is_dir()
    assert not (caja / 'pwned').exists()


def test_print_report_no_sugiere_rm_fuera_de_la_verja(capsys):
    """`is_cache` adivina por subcadena: 'catalog.zip' contiene 'log'."""
    falso_cache = os.path.join(CASA, 'Documents', 'catalog.zip')
    DiskAnalyzer('.').print_report(_informe([_fichero(falso_cache)]))
    assert not [l for l in capsys.readouterr().out.splitlines() if l.strip().startswith('rm ')]


# -- duplicados --

def _duplicados(*grupos):
    return [{'hash': 'h', 'size': 4 * MB, 'files': [str(f) for f in g], 'wasted': 4 * MB}
            for g in grupos]


def test_el_script_de_duplicados_funciona_con_apostrofos_y_no_ejecuta_nombres(caja):
    contenido = os.urandom(64 * 1024)
    grupos = []
    for nombre in ("l'été.bin", "x' ; rm -rf victima ; touch pwned ; '"):
        a, b = caja / 'a', caja / 'b'
        a.mkdir(exist_ok=True)
        b.mkdir(exist_ok=True)
        (a / nombre).write_bytes(contenido)
        (b / nombre).write_bytes(contenido)
        grupos.append((a / nombre, b / nombre))
    (caja / 'victima').mkdir()

    script = DiskAnalyzer('.')._script_duplicados(_duplicados(*grupos))
    r = _ejecutar_script(script, caja)
    assert r.returncode == 0, r.stderr

    for conservar, copia in grupos:
        assert conservar.exists(), f"borró la copia que había que conservar: {conservar}"
        assert not copia.exists(), f"no borró el duplicado: {copia}"
    assert (caja / 'victima').is_dir()
    assert not (caja / 'pwned').exists()


def test_el_script_de_duplicados_no_borra_lo_que_solo_coincide_en_el_hash_parcial(caja):
    """Mismo tamaño, mismos primeros y últimos 8 KB, distinto por dentro: el
    escaneo los da por duplicados; `cmp` los separa antes de borrar."""
    cabeza, cola = b'H' * 8192, b'T' * 8192
    conservar = caja / 'disco1.img'
    distinto = caja / 'disco2.img'
    conservar.write_bytes(cabeza + b'A' * 100_000 + cola)
    distinto.write_bytes(cabeza + b'B' * 100_000 + cola)

    script = DiskAnalyzer('.')._script_duplicados(_duplicados((conservar, distinto)))
    _ejecutar_script(script, caja)
    assert distinto.exists(), "borró un fichero distinto del que se conserva"


def test_el_script_de_duplicados_no_borra_si_la_copia_conservada_ya_no_esta(caja):
    conservar, copia = caja / 'a.bin', caja / 'b.bin'
    copia.write_bytes(b'x' * 1000)
    script = DiskAnalyzer('.')._script_duplicados(_duplicados((conservar, copia)))
    _ejecutar_script(script, caja)
    assert copia.exists(), "borró la única copia que quedaba"


def test_el_informe_lleva_el_script_que_genera_el_motor(caja):
    raro = caja / 'a<' / 'script>' / 'x.bin'
    dups = _duplicados((caja / "l'été.bin", raro))
    html = DiskAnalyzer('.').generate_html_report(_informe(duplicates=dups))
    m = re.search(r'const duplicatesScript = (.*);\n', html)
    assert m, "el informe no lleva el script de duplicados"
    assert json.loads(m.group(1)) == DiskAnalyzer('.')._script_duplicados(dups)
    # A path holding `</script>` cannot close the page's script.
    assert '</script>/x.bin' not in html
    assert '<script>/x.bin' not in html


def test_json_en_script_no_cierra_el_script():
    datos = {'ruta': '/a</script><img src=x onerror=alert(1)>/b & c'}
    salida = _json_en_script(datos)
    assert '<' not in salida and '>' not in salida and '&' not in salida
    assert json.loads(salida) == datos


def test_el_javascript_del_informe_es_valido(caja, tmp_path):
    """Lo editado vive dentro de un f-string de Python: una llave de más y el
    script entero deja de funcionar sin que nada en Python lo note."""
    node = subprocess.run(['which', 'node'], capture_output=True, text=True).stdout.strip()
    if not node:
        pytest.skip('requiere node')
    html = DiskAnalyzer('.').generate_html_report(_informe(
        [_fichero(caja / "l'été.bin")], _duplicados((caja / 'a', caja / "b'c"))))
    scripts = re.findall(r'<script>(.*?)</script>', html, re.S)
    assert scripts
    for i, js in enumerate(scripts):
        f = tmp_path / f's{i}.js'
        f.write_text(js)
        r = subprocess.run([node, '--check', str(f)], capture_output=True, text=True)
        assert r.returncode == 0, r.stderr


# -- "Copiar comandos seguros" y el plan --

def test_copiar_comandos_seguros_lleva_el_comando_entero():
    cmd = comandos.borrar_contenido([CACHES])
    recs = [
        {'id': 'caches_de_apps', 'tier': 2, 'priority': 'Moderado', 'type': 'Cachés',
         'description': 'd', 'space': 600 * MB, 'efecto': 'borra', 'consecuencia': 'regenera',
         'command': cmd},
        {'id': 'docker', 'tier': 2, 'priority': 'Moderado', 'type': 'Docker',
         'description': 'd', 'space': 600 * MB, 'efecto': 'irreversible',
         'consecuencia': 'redescarga', 'command': 'docker system prune -a -f'},
        {'id': 'descargas_antiguas', 'tier': 2, 'priority': 'Moderado', 'type': 'Descargas',
         'description': 'd', 'space': 600 * MB, 'efecto': 'solo_lista',
         'consecuencia': 'solo_lista', 'command': 'find ~/Downloads -ls'},
    ]
    boton = _parsear(DiskAnalyzer('.').generate_html_report(_informe(recommendations=recs))
                     ).botones['copyAllSafeBtn']
    m = re.search(r'var cmds = (".*?");', boton['onclick'], re.S)
    assert m, "el atributo onclick llegó cortado"
    assert json.loads(m.group(1)) == cmd, "solo lo que se regenera, y entero"


def test_el_plan_muestra_el_comando_tal_cual():
    cmd = comandos.borrar_contenido([os.path.join(CACHES, 'a<b>&c')])
    recs = [{'id': 'caches_de_apps', 'tier': 2, 'priority': 'Moderado', 'type': 'Cachés',
             'description': '<i>d</i>', 'space': 600 * MB, 'efecto': 'borra',
             'consecuencia': 'regenera', 'command': cmd}]
    html = DiskAnalyzer('.').generate_html_report(_informe(recommendations=recs))
    assert '<i>d</i>' not in html
    assert 'a<b>&c' not in html


# -- comandos por categoría --

def test_los_comandos_de_desarrollo_solo_listan():
    a = DiskAnalyzer('.')
    a.is_windows = False
    for c in a._generate_category_cleanup_commands('Desarrollo', []):
        assert '-delete' not in c['command'] and 'rm ' not in c['command'], c


def test_los_comandos_de_library_salen_de_comandos_py():
    a = DiskAnalyzer('.')
    a.is_windows, a.is_macos = False, True
    salida = a._generate_category_cleanup_commands('Library', [])
    for c in salida:
        assert 'sudo' not in c['command'] and '/var/log' not in c['command']
        assert '/*' not in c['command']
    esperados = {comandos.borrar_contenido([os.path.join(CASA, 'Library/Caches')]),
                 comandos.borrar_contenido([os.path.join(CASA, 'Library/Logs')])}
    assert {c['command'] for c in salida} == esperados


def test_en_linux_no_vacia_todo_cache():
    a = DiskAnalyzer('.')
    a.is_windows, a.is_macos = False, False
    for c in a._generate_category_cleanup_commands('Library', []):
        assert 'rm ' not in c['command'], c


# -- deuda menor --

def test_los_snapshots_de_time_machine_se_escapan():
    a = DiskAnalyzer('.')
    a.is_macos = True
    salida = subprocess.CompletedProcess(
        [], 0, stdout='com.apple.TimeMachine.2024-01-01-000000.local\ncom.apple.x; touch pwned\n')
    with patch('disk_analyzer.subprocess.run', return_value=salida):
        recs = {r['id']: r for r in a.detect_smart_recommendations()}
    for parte in recs['time_machine_snapshots']['command'].split(' && '):
        assert shlex.split(parte)[:3] == ['sudo', 'tmutil', 'deletelocalsnapshots']
        assert len(shlex.split(parte)) == 4, parte


def test_el_borrado_muerto_de_descargas_ya_no_existe():
    assert not hasattr(DiskAnalyzerCore, '_get_cleanup_command_for_downloads')
