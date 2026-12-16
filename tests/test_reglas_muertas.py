"""E1.1: las dos reglas que nunca podían dispararse ya no existen.

`node_modules_huerfano` buscaba carpetas `node_modules` en `directory_sizes` y
`git_pack_files` ficheros bajo `.git/objects/pack` en `large_files`. Las dos
cosas están en `IGNORE_PATTERNS`, así que el escáner nunca las registra: sobre
un disco real ninguna de las dos reglas salía nunca. Lo que un proyecto
reconstruye lo ofrece el inventario de proyectos (`analyzer/proyectos.py`).
"""
import os
from pathlib import Path

from disk_analyzer import DiskAnalyzer, MB
from disk_analyzer_core import DiskAnalyzerCore


def test_el_escaner_no_ve_node_modules_ni_git_objects(tmp_path):
    """Por qué eran reglas muertas: un escaneo real no las alimenta."""
    nm = tmp_path / 'proyecto' / 'node_modules' / 'dep'
    nm.mkdir(parents=True)
    (nm / 'grande.bin').write_bytes(b'x' * (2 * MB))
    pack = tmp_path / 'repo' / '.git' / 'objects' / 'pack'
    pack.mkdir(parents=True)
    (pack / 'pack-1.pack').write_bytes(b'x' * (2 * MB))

    for clase in (DiskAnalyzer, DiskAnalyzerCore):
        a = clase(str(tmp_path), 1)
        a.scan_directory(tmp_path)
        assert not any('node_modules' in d for d in a.directory_sizes)
        assert not any('.git/objects' in f['path'] for f in a.large_files)


def test_las_reglas_muertas_no_se_generan_ni_con_el_estado_que_esperaban():
    """Aunque alguien rellene a mano el estado que buscaban, no vuelven."""
    home = str(Path.home())
    cli = DiskAnalyzer('.')
    cli.directory_sizes[os.path.join(home, 'Documents/repos/viejo/node_modules')] = 300 * MB
    cli.large_files.append({
        'path': os.path.join(home, 'Documents/repos/viejo/.git/objects/pack/pack-a.pack'),
        'size': 300 * MB, 'age_days': 5, 'extension': '.pack', 'is_cache': False,
    })
    ids = {r.get('id') for r in cli.detect_smart_recommendations()}
    assert 'node_modules_huerfano' not in ids
    assert 'git_pack_files' not in ids
