"""Protected-path detection, shared by the CLI, core engine and web backend."""

import os
from pathlib import Path

from analyzer.constants import (
    PROTECTED_PATH_PREFIXES, PROTECTED_APP_MARKERS, PROTECTED_FILENAMES,
    PROTECTED_ROOT_DIRS, RUTAS_DE_DATOS_DE_USUARIO,
)


def is_protected_path(file_path: str) -> bool:
    """Determina si un archivo es del sistema y no debe borrarse"""
    # APFS no distingue mayúsculas de minúsculas por defecto (sí las
    # conserva): '/bin' y '/BIN' son el mismo directorio. Las cuatro
    # comprobaciones de abajo se hacen sobre la forma en minúsculas para que
    # cambiar la caja no sea una manera de esquivarlas -- normalizar solo
    # amplía lo protegido, nunca lo reduce.
    ruta_cf = file_path.lower()

    # `startswith('/System/Library/')` no cubre '/System/Library' a secas, así
    # que el directorio en sí quedaba desprotegido y solo lo estaba su contenido.
    for prefix in PROTECTED_PATH_PREFIXES:
        prefix_cf = prefix.lower()
        if ruta_cf.startswith(prefix_cf) or ruta_cf == prefix_cf.rstrip('/'):
            return True
    parts = Path(ruta_cf).parts
    if len(parts) >= 2 and '/' + parts[1] in PROTECTED_ROOT_DIRS:
        return True
    if '/contents/' in ruta_cf and any(m.lower() in ruta_cf for m in PROTECTED_APP_MARKERS):
        return True
    if Path(ruta_cf).name in PROTECTED_FILENAMES:
        return True
    return False


def _normalizar(file_path: str):
    """Exige ruta absoluta y resuelve enlaces simbólicos.

    Devuelve `None` si `file_path` no es una ruta absoluta utilizable (vacía,
    solo espacios, relativa, o con una `~` sin expandir). Se rechaza la ruta relativa ANTES de
    `abspath()`: `abspath()` siempre devuelve algo absoluto anclado al cwd de
    quien llama, así que comprobarlo después sería código muerto que solo
    "funciona" si el cwd cae, por accidente, bajo un prefijo ya prohibido.

    Se resuelven enlaces simbólicos (no solo '..' léxico) porque
    `borrar_contenido` ejecuta `rm -rf <ruta>/*`, y ese glob SÍ atraviesa un
    enlace dentro de un directorio permitido hacia dondequiera que apunte. De
    paso, en macOS esto normaliza /var, /tmp y /etc a su ubicación real bajo
    /private.

    Compartida por `puede_borrarse` y `_coincide_con_permitidas` para que
    ambas apliquen exactamente la misma normalización.
    """
    if not file_path or not file_path.strip():
        return None
    # No `expanduser` here: whoever asks deletes the path as given, and
    # neither `shutil.rmtree('~/x')` nor `rm -rf '~/x'` (quoted, as
    # `comandos.py` writes it) expands the tilde -- both delete `./~/x`
    # under the caller's cwd. A path with an unexpanded `~` is relative, so it
    # is refused like any other; `comandos.py` expands it before asking.
    if not os.path.isabs(file_path):
        return None
    ruta = os.path.realpath(os.path.normpath(os.path.abspath(file_path)))
    if ruta == '/':
        return None
    return ruta


def _coincide_con_permitidas(file_path: str) -> bool:
    """Si `file_path` cae dentro de una de las cachés conocidas y seguras de
    borrar.

    Aislada de `puede_borrarse` a propósito, para poder testear la
    coincidencia en sí. `puede_borrarse` también devuelve `True` por el eje
    de artefactos (`es_artefacto`), y hasta la ronda 3 lo devolvía además por
    un `return True` final -- un test que solo mira el resultado de
    `puede_borrarse` no distingue "es una caché conocida" de "pasó por otro
    camino".
    """
    ruta = _normalizar(file_path)
    if ruta is None:
        return False
    ruta_cf = ruta.lower()

    permitidas = [
        os.path.realpath(os.path.expanduser('~/Library/Caches')),
        os.path.realpath(os.path.expanduser('~/Library/Logs')),
        os.path.realpath(os.path.expanduser('~/.cache')),
        os.path.realpath(os.path.expanduser('~/.npm')),
        os.path.realpath(os.path.expanduser('~/Library/Developer/Xcode/DerivedData')),
        os.path.realpath(os.path.expanduser('~/Library/Application Support/Code/Cache')),
        os.path.realpath(os.path.expanduser('~/Library/Application Support/Code/CachedData')),
        # NOTA: ~/Library/Containers/com.docker.docker/Data estuvo aquí y se
        # quitó (revisión final, ola de saneamiento). Buscado: ninguna regla
        # de generate_recommendations ni de detect_smart_recommendations
        # genera un comando de borrado contra esta ruta -- la limpieza de
        # Docker siempre pasa por `docker system prune`/`docker volume`/
        # `docker image`, nunca por un rm -rf directo sobre este directorio.
        # find_cache_locations() sí lo escanea (está en CACHE_DIRS, clasifica
        # como cache_types.DOCKER) y por eso puede llegar como 'action' al
        # endpoint web de limpieza con una categoría "Docker" elegida a mano
        # -- ese es el único camino real hacia _perform_cleanup_deletes que
        # podía tocarlo, y es justo el que este fix (Task 2) empieza a pasar
        # por puede_borrarse. Bajo esa ruta viven los volúmenes con NOMBRE de
        # Docker -- bases de datos y otros datos persistentes del usuario,
        # no una caché regenerable -- así que estar en esta whitelist era un
        # borrado silencioso de datos de usuario esperando un disparador. Si
        # se necesita una regla real de "liberar espacio de Docker por
        # tamaño de disco" en el futuro, debe ir por `docker system prune`
        # como las demás, no reabrir esta entrada.
        #
        # El usuario ya decidió tirar esto -- vaciar la papelera es la regla
        # de nivel 1 de generate_recommendations() (id 'papelera').
        os.path.realpath(os.path.expanduser('~/.Trash')),
        # Igual que DerivedData arriba: una ruta con nombre fijo bajo
        # Library/Developer/Xcode, no una clasificación por `type`. No es lo
        # mismo que el bug de cache_types.XCODE que confundía DerivedData con
        # Archives por type -- aquí es detect_smart_recommendations()
        # (id 'xcode_archives_antiguos') apuntando a esta ruta exacta, con su
        # propio umbral de tamaño (>1GB) y descripción honesta sobre qué
        # implica borrarlo.
        os.path.realpath(os.path.expanduser('~/Library/Developer/Xcode/Archives')),
        # What Simulator rebuilds by itself (dyld caches per runtime). The
        # `simuladores` rule used to delete it with its own `rm -rf`, outside
        # the gate; now it goes through `comandos.py` like every other rule.
        # Only `Caches`: `CoreSimulator/Devices` holds the installed
        # simulators and stays forbidden.
        os.path.realpath(os.path.expanduser('~/Library/Developer/CoreSimulator/Caches')),
    ]
    return any(ruta_cf == p.lower() or ruta_cf.startswith(p.lower() + '/') for p in permitidas)


def es_artefacto(file_path: str) -> bool:
    """Si una carpeta es lo que un proyecto reconstruye por sí solo.

    Decisión de producto (épica E7): `node_modules` basta con el nombre, porque
    nadie llama así a otra cosa. Los demás nombres son demasiado corrientes
    --una carpeta `target` puede ser de cualquiera-- y exigen la evidencia que
    los delata como artefacto. `dist` y `build` quedan fuera a propósito: no hay
    evidencia que los distinga de datos del usuario. Un symlink nunca cuenta.
    """
    ruta = Path(file_path)
    if ruta.is_symlink():
        return False
    if ruta.name == 'node_modules':
        return True
    if not ruta.is_dir():
        return False
    if ruta.name in ('.venv', 'venv'):
        return (ruta / 'pyvenv.cfg').is_file()
    if ruta.name == 'target':
        return (ruta.parent / 'Cargo.toml').is_file()
    if ruta.name == '.next':
        return (ruta.parent / 'package.json').is_file()
    return False


def _en_carpetas_de_proyectos(ruta: str) -> bool:
    """Where the artifact axis of the gate applies: inside the home, outside
    `~/Library` and the hidden folders at its top level.

    The only live use of that axis is the projects inventory
    (`analyzer/proyectos.py`), which walks folders of the home and enters
    neither `Library` nor hidden folders. Anywhere else a `node_modules` is not
    something a project's `npm install` rebuilds: npm's global packages
    (`/usr/local/lib`, `/opt/homebrew/lib`, `~/.nvm`), an editor extension's
    dependencies (`~/.vscode/extensions`), an app's runtime under `~/Library`,
    or a backup on an external disk (`/Volumes/...`).

    `ruta` comes already normalized by `_normalizar` (absolute, real).
    """
    casa = os.path.realpath(os.path.expanduser('~'))
    if not ruta.lower().startswith(casa.lower() + '/'):
        return False
    primera = ruta[len(casa) + 1:].split('/', 1)[0]
    return primera.lower() != 'library' and not primera.startswith('.')


def puede_borrarse(file_path: str) -> bool:
    """Si una ruta puede ser objetivo de un borrado automático.

    Distinta de `is_protected_path`, que solo dice "esto es del sistema
    operativo". Aquí la pregunta es la contraria y más estricta: ¿es seguro que
    una herramienta borre esto sin que un humano lo mire? Ante la duda, no.

    Se normaliza antes de comparar porque
    `~/Library/Caches/../../Documents` es `~/Documents` disfrazado.
    """
    ruta = _normalizar(file_path)
    if ruta is None:
        return False

    # APFS no distingue mayúsculas de minúsculas por defecto (sí las
    # conserva): '/Volumes/x' y '/volumes/x' son el mismo directorio. Sin
    # normalizar la caja aquí, cambiar la caja de una ruta prohibida basta
    # para colarla hasta el final de la función.
    ruta_cf = ruta.lower()

    if is_protected_path(ruta):
        return False

    # Segundo eje de la verja: por NOMBRE, no por ubicación. `_coincide_con_permitidas`
    # es una whitelist de rutas fijas -- pero estos artefactos viven en rutas
    # arbitrarias del usuario (cualquier proyecto, en cualquier parte), así que
    # no hay una ubicación fija que añadir ahí. Ver `es_artefacto`: solo se
    # consideran seguros si `is_protected_path` ya los ha dejado pasar (arriba),
    # y solo donde viven los proyectos: ver `_en_carpetas_de_proyectos`.
    if _en_carpetas_de_proyectos(ruta) and es_artefacto(ruta):
        return True

    for cruda in RUTAS_DE_DATOS_DE_USUARIO:
        prohibida = os.path.realpath(os.path.expanduser(cruda))
        # La ruta prohibida en sí, y todo lo que cuelga de ella salvo que una
        # regla más específica lo permita (ver abajo).
        if ruta_cf == prohibida.lower():
            return False

    # Dentro de una zona prohibida solo se salvan las cachés conocidas: eso es
    # lo que convierte esto en whitelist y no en otra lista negra.
    if _coincide_con_permitidas(ruta):
        return True

    for cruda in RUTAS_DE_DATOS_DE_USUARIO:
        prohibida = os.path.realpath(os.path.expanduser(cruda))
        if ruta_cf.startswith(prohibida.lower() + '/'):
            return False

    # A whitelist ends in "no". What reaches here is in no list at all --
    # `/Network`, `/cores`, `/nix`, a Linux `/home` or `/mnt` -- and nothing
    # the engine offers lives there.
    return False
