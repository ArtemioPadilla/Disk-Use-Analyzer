"""Huecos de la verja que quedaban abiertos (ROADMAP E1.1 y deuda menor de E2).

Cada test fija una ruta concreta que `puede_borrarse` aprobaba sin que nada
vivo la necesitara:

- El eje por nombre (`es_artefacto`) se aplicaba en cualquier parte del disco:
  `/Volumes/Ext/x/node_modules` salía borrable, y con él los `node_modules`
  globales de npm (`/usr/local/lib`, `/opt/homebrew/lib`, `~/.nvm`), que no
  regenera ningún `npm install` de un proyecto. Lo único vivo que lo necesita
  es el inventario de proyectos, que solo recorre carpetas del home.
- El `return True` final aprobaba lo que no estuviera en ninguna lista:
  `/Network`, `/cores`, `/nix`.
- Una ruta con `~` sin expandir pasaba la verja (que la expandía), pero el
  comando la entrecomilla y el shell no expande `~` entre comillas: se borraba
  `./~/...` relativo al directorio de trabajo.
"""
import os
import subprocess
import tempfile
from pathlib import Path

import pytest

from analyzer.comandos import borrar_contenido, borrar_rutas
from analyzer.protection import puede_borrarse

CASA = os.path.expanduser("~")


@pytest.mark.parametrize("ruta", [
    "/Volumes/Ext/x/node_modules",
    "/Volumes/Backup Time Machine/proyecto/node_modules",
    "/usr/local/lib/node_modules",                       # npm global (Intel)
    "/opt/homebrew/lib/node_modules",                    # npm global (Apple Silicon)
    os.path.join(CASA, ".nvm/versions/node/v20.0.0/lib/node_modules"),
    os.path.join(CASA, ".vscode/extensions/ext.algo-1.0/node_modules"),
    os.path.join(CASA, "Library/Application Support/App/runtime/node_modules"),
    "/Network/Servers/x/node_modules",
])
def test_node_modules_fuera_de_las_carpetas_de_proyectos_no_se_borra(ruta):
    assert not puede_borrarse(ruta), f"{ruta} salió borrable solo por llamarse node_modules"


@pytest.mark.parametrize("relativa", [
    "Documents/repos/x/node_modules",
    "Developer/algun-proyecto/node_modules",
    "Desktop/prueba/web/node_modules",
])
def test_node_modules_de_un_proyecto_del_home_sigue_borrandose(relativa):
    """Lo que el inventario de proyectos ofrece no se rompe al cerrar el hueco."""
    assert puede_borrarse(os.path.join(CASA, relativa))


@pytest.mark.parametrize("ruta", [
    "/Network",
    "/Network/Servers/servidor/compartido",
    "/cores",
    "/cores/core.1234",
    "/nix",
    "/nix/store/abc-paquete",
])
def test_lo_que_no_esta_en_ninguna_lista_no_se_borra(ruta):
    """La verja es una lista blanca: lo que no reconoce, no se borra."""
    assert not puede_borrarse(ruta), f"{ruta} salió borrable por el return final"


@pytest.mark.parametrize("ruta", [
    "~/Library/Caches",
    "~/Library/Caches/com.algo",
    "~/.npm/_npx",
    "~",
])
def test_la_verja_no_aprueba_una_ruta_con_tilde_sin_expandir(ruta):
    """Lo que aprueba la verja tiene que ser lo mismo que borra quien la
    consulta: `shutil.rmtree('~/x')` y `rm -rf '~/x'` no expanden la tilde."""
    assert not puede_borrarse(ruta)


def test_comandos_expande_la_tilde_antes_de_consultar_la_verja():
    """`comandos.py` acepta `~` pero emite la ruta ya expandida: la que se
    consultó es la que se entrecomilla."""
    cmd = borrar_contenido(["~/Library/Caches"])
    assert cmd, "comandos.py descartó una caché conocida escrita con ~"
    assert "~" not in cmd
    assert os.path.join(CASA, "Library/Caches") in cmd
    assert "~" not in borrar_rutas(["~/.npm/_npx"])


def test_una_ruta_con_tilde_no_borra_una_carpeta_relativa_al_cwd():
    """El caso que el fallo producía: en un cwd con una carpeta llamada `~`, el
    comando borraba su contenido en vez del de la caché del home."""
    os.makedirs(os.path.join(CASA, "Library/Caches"), exist_ok=True)
    with tempfile.TemporaryDirectory() as cwd, \
            tempfile.TemporaryDirectory(dir=os.path.join(CASA, "Library/Caches")) as cache:
        nombre = os.path.basename(cache)
        senuelo = Path(cwd, "~", "Library", "Caches", nombre)
        senuelo.mkdir(parents=True)
        (senuelo / "no_borrar").write_text("x")
        Path(cache, "borrar").write_text("x")

        cmd = borrar_contenido([f"~/Library/Caches/{nombre}"])
        subprocess.run(["/bin/sh", "-c", cmd], cwd=cwd, check=True)

        assert (senuelo / "no_borrar").exists(), "borró una carpeta relativa al cwd"
        assert not Path(cache, "borrar").exists(), "no borró la caché del home"
