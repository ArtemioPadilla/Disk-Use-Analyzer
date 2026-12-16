"""The engine's texts in Spanish and English (B11d).

Only labels change with the language. Ids, commands and what a rule deletes
must come out the same in both, and Spanish must stay what it always was.
"""
import os
import string
import subprocess
import sys
from pathlib import Path

import pytest

from analyzer import textos
from analyzer.archivos import GRUPOS, agrupar
from disk_analyzer_core import CONSECUENCIAS, limpiezas_rapidas

RAIZ = Path(__file__).resolve().parent.parent
MB = 1024 * 1024


@pytest.fixture(autouse=True)
def _vuelve_al_espanol():
    yield
    textos.usar('es')


def _campos(plantilla: str):
    return sorted(c for _, c, _, _ in string.Formatter().parse(plantilla) if c)


def test_las_mismas_claves_en_los_dos_idiomas():
    assert set(textos.TEXTOS) == set(textos.IDIOMAS)
    assert set(textos.TEXTOS['en']) == set(textos.TEXTOS['es'])


def test_cada_texto_lleva_los_mismos_huecos_en_los_dos_idiomas():
    for clave, es in textos.TEXTOS['es'].items():
        en = textos.TEXTOS['en'][clave]
        assert en.strip(), clave
        assert _campos(en) == _campos(es), clave
        assert en.count('%(prog)s') == es.count('%(prog)s'), clave


def test_toda_regla_tiene_titulo_en_los_dos_idiomas():
    for id_ in CONSECUENCIAS:
        assert f'regla.{id_}' in textos.TEXTOS['es'], id_
        assert textos.titulo_regla(id_, 'en'), id_


def test_toda_consecuencia_tiene_su_etiqueta():
    for c in set(CONSECUENCIAS.values()):
        assert textos.t(f'consecuencia.{c}', 'es')
        assert textos.t(f'consecuencia.{c}', 'en')


def test_todo_grupo_de_archivos_tiene_titulo():
    for nombre, _ in GRUPOS:
        assert textos.t(f'grupo.{nombre}', 'en'), nombre


def test_el_titulo_en_espanol_es_el_que_el_motor_siempre_escribio():
    # The rule's own `type`, written where the rule is built: what the web and
    # the menu showed before there was a dictionary.
    fuente = (RAIZ / 'disk_analyzer_core.py').read_text(encoding='utf-8')
    for id_ in CONSECUENCIAS:
        titulo = textos.titulo_regla(id_, 'es')
        assert f"'{titulo}'" in fuente or id_ in ('logs', 'papelera'), id_
    from analyzer import cache_types
    assert textos.titulo_regla('logs', 'es') == cache_types.LOGS
    assert textos.titulo_regla('papelera', 'es') == cache_types.TRASH


@pytest.mark.parametrize('etiqueta, idioma', [
    ('es_ES.UTF-8', 'es'), ('es_MX', 'es'), ('es', 'es'), ('ES-es', 'es'),
    ('en_US.UTF-8', 'en'), ('en', 'en'), ('fr_FR.UTF-8', 'en'), ('de', 'en'),
    ('C', 'es'), ('C.UTF-8', 'es'), ('POSIX', 'es'), ('', 'es'), (None, 'es'),
])
def test_normalizar(etiqueta, idioma):
    assert textos.normalizar(etiqueta) == idioma


def test_el_entorno_sigue_el_orden_de_posix():
    assert textos.idioma_de_entorno({'LANG': 'en_US.UTF-8'}) == 'en'
    assert textos.idioma_de_entorno({'LANG': 'en_US.UTF-8', 'LC_ALL': 'es_ES.UTF-8'}) == 'es'
    assert textos.idioma_de_entorno({'LANG': 'es_ES', 'LC_MESSAGES': 'en_GB'}) == 'en'
    assert textos.idioma_de_entorno({'LC_ALL': '', 'LANG': 'en_GB'}) == 'en'
    assert textos.idioma_de_entorno({}) == 'es'


def test_la_cabecera_del_navegador():
    assert textos.idioma_de_cabecera('en-US,en;q=0.9,es;q=0.8') == 'en'
    assert textos.idioma_de_cabecera('es-ES,es;q=0.9') == 'es'
    assert textos.idioma_de_cabecera(None) == 'es'


def _rec(id_: str, **extra):
    r = {'id': id_, 'type': f'tipo {id_}', 'description': 'd', 'space': 5 * MB,
         'command': f'echo {id_}', 'efecto': 'borra', 'consecuencia': CONSECUENCIAS[id_]}
    r.update(extra)
    return r


def test_la_limpieza_rapida_en_ingles_solo_cambia_los_titulos():
    recs = [_rec(i) for i in CONSECUENCIAS]
    textos.usar('es')
    es = limpiezas_rapidas(recs)
    textos.usar('en')
    en = limpiezas_rapidas(recs)
    assert [{k: v for k, v in r.items() if k != 'titulo'} for r in en] == \
        [{k: v for k, v in r.items() if k != 'titulo'} for r in es]
    por_id = {r['id']: r['titulo'] for r in en}
    assert por_id['papelera'] == 'Trash'
    assert por_id['caches_de_apps'] == 'App caches'
    assert {r['id']: r['titulo'] for r in es}['papelera'] == 'Papelera'


def test_una_regla_sin_titulo_conocido_conserva_el_suyo():
    assert textos.titulo_regla('no_existe', 'en', 'Lo suyo') == 'Lo suyo'


def test_los_grupos_de_archivos_cambian_de_titulo_pero_no_de_id():
    archivos = [{'path': '/Users/x/Movies/a.mp4', 'extension': '.mp4', 'size': 3 * MB}]
    textos.usar('en')
    fila = agrupar(archivos)[0]
    assert fila['id'] == 'grupo:Videos'
    assert fila['titulo'] == 'Videos (1)'
    assert fila['motivo'] == 'chosen one by one'


def _cli(*args, entorno=None):
    env = {k: v for k, v in os.environ.items() if k not in ('LANG', 'LC_ALL', 'LC_MESSAGES')}
    env.update(entorno or {})
    return subprocess.run([sys.executable, str(RAIZ / 'disk_analyzer.py'), *args],
                          cwd=RAIZ, env=env, capture_output=True, text=True, timeout=60)


def test_la_cli_respeta_lang_y_el_flag_manda():
    assert 'Ruta a analizar' in _cli('--help').stdout
    assert 'Path to analyze' in _cli('--help', entorno={'LANG': 'en_US.UTF-8'}).stdout
    assert 'Ruta a analizar' in _cli('--help', entorno={'LANG': 'es_ES.UTF-8'}).stdout
    assert 'Ruta a analizar' in _cli('--idioma', 'es', '--help', entorno={'LANG': 'en_US.UTF-8'}).stdout
    assert 'Path to analyze' in _cli('--idioma', 'en', '--help').stdout


def test_la_cli_rechaza_un_idioma_que_no_conoce():
    proc = _cli('--idioma', 'fr', '--help')
    assert proc.returncode != 0


def _sesion_con_reglas():
    return {
        'id': 's1', 'status': 'completed',
        'started_at': '2026-01-01T00:00:00', 'completed_at': '2026-01-01T00:00:01',
        'results': [{'path': '/fake', 'report': {
            'summary': {'files_scanned': 1},
            'recommendations': [
                {'id': 'papelera', 'type': 'Papelera', 'description': 'd', 'command': 'c'},
                {'id': 'regla_sin_titulo', 'type': 'La suya', 'description': 'd', 'command': 'c'},
            ]}}],
    }


@pytest.mark.parametrize('ruta', ['/api/analysis/latest', '/api/analysis/s1/results'])
def test_la_web_devuelve_los_titulos_en_el_idioma_del_navegador(monkeypatch, ruta):
    from fastapi.testclient import TestClient
    import disk_analyzer_web
    sesion = _sesion_con_reglas()
    monkeypatch.setattr(disk_analyzer_web, 'analysis_sessions', {'s1': sesion})
    cliente = TestClient(disk_analyzer_web.app)

    en = cliente.get(ruta, headers={'Accept-Language': 'en-US,en;q=0.9'}).json()
    recs = en['results'][0]['report']['recommendations']
    assert [r['type'] for r in recs] == ['Trash', 'La suya']
    assert [r['command'] for r in recs] == ['c', 'c']
    assert en['results'][0]['report']['summary'] == {'files_scanned': 1}

    es = cliente.get(ruta, headers={'Accept-Language': 'es-ES'}).json()
    assert es['results'][0]['report']['recommendations'][0]['type'] == 'Papelera'
    # The stored report is never rewritten.
    assert sesion['results'][0]['report']['recommendations'][0]['type'] == 'Papelera'
