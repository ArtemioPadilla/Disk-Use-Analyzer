"""Único sitio donde se construyen comandos de borrado.

Antes cada sitio armaba su propia f-string. Eso produjo dos fallos que llegaron
a producción y se reprodujeron:

- Una carpeta llamada `x' ; rm -rf victim ; touch pwned '` cerraba las comillas
  de la plantilla y ejecutaba comandos arbitrarios. La ruta la aporta el escaneo
  del disco, así que basta con descomprimir un zip con un nombre hostil.
- El glob iba DENTRO de las comillas (`rm -rf 'dir/*'`), así que el shell no lo
  expandía: `rm -f` salía 0 sin borrar nada, y la interfaz acreditaba el ahorro
  al ver ese 0.

`shlex.quote` es biblioteca estándar, así que esto no rompe la promesa de que el
motor no tiene dependencias.
"""
import os
import shlex
from typing import List

from analyzer.protection import is_protected_path, puede_borrarse

# Rutas que jamás pueden ser el objetivo de un comando generado, por muy
# protegida que esté la lógica que llama aquí. Es la última red, no la primera.
_PROHIBIDAS = {"/", "//", "/.", ""}


def escapar(path: str) -> str:
    """Deja una ruta lista para incrustarse en una línea de shell."""
    return shlex.quote(path)


def _utiles(paths: List[str]) -> List[str]:
    """Limpia la lista y descarta lo que `puede_borrarse` rechace.

    `protection.puede_borrarse` existía desde antes pero nadie fuera de sus
    propios tests la llamaba: una verja de seguridad construida y no
    instalada. Este es el paso obligado de todo comando de borrado que
    genera el motor -- para esquivarla habría que evitar `comandos.py` por
    completo, y ese es justo el módulo que toda regla de generate_recommendations
    y detect_smart_recommendations ya usa para construir sus 'rm -rf'.
    """
    limpias = []
    for p in paths:
        # Expanded here, before the gate, because the quoted path below is
        # never expanded by the shell: what the gate approves is what runs.
        p = os.path.expanduser(p or "")
        p = p.rstrip("/") if p.rstrip("/") else p
        # normpath, so '///', '/..' or '/tmp/..' are caught as the '/' they are.
        if not p.strip() or os.path.normpath(p.strip()) in _PROHIBIDAS:
            continue
        if not puede_borrarse(p):
            continue
        limpias.append(p)
    return limpias


def borrar_contenido(paths: List[str]) -> str:
    """Borra lo que hay DENTRO de cada ruta, dejando el directorio en pie.

    `find -mindepth 1 -maxdepth 1` en vez del glob `ruta/*`, por tres motivos:
    el glob no expande los ocultos (`.env` sobrevivía a vaciar la papelera); si
    la ruta es un enlace simbólico, `enlace/*` vacía el destino y `find` sin
    `-L` no lo sigue; y no hay glob que se pueda quedar dentro de las comillas
    y no borrar nada.

    Las rutas se encadenan con `;` y el comando acaba en `true`: dentro de
    `~/Library/Caches` siempre hay carpetas de sistema que el usuario no puede
    vaciar, y con `&&` la primera abortaba el resto y el comando salía con 1
    tras haber liberado gigas. Quien ejecuta esto acredita el espacio midiendo
    el disco antes y después, nunca por el código de salida.
    """
    limpias = _utiles(paths)
    if not limpias:
        return ""
    pasos = [f"find {escapar(p)} -mindepth 1 -maxdepth 1 -exec rm -rf {{}} +"
             for p in limpias]
    return " ; ".join(pasos + ["true"])


def borrar_rutas(paths: List[str]) -> str:
    """Borra cada ruta entera, el directorio incluido."""
    limpias = _utiles(paths)
    if not limpias:
        return ""
    return " && ".join(f"rm -rf {escapar(p)}" for p in limpias)


def borrar_fichero(path: str) -> str:
    """`rm -f` of one file, or "" when the gate refuses it.

    For the HTML report's file table and the CLI's printed suggestions. A file
    the user picks there is usually their own (Downloads, Movies), and the gate
    refuses it: deleting the user's own files belongs in the Finder's trash,
    not in a permanent `rm` script.
    """
    limpias = _utiles([path])
    return f"rm -f {escapar(limpias[0])}" if limpias else ""


def borrar_duplicado(conservar: str, copia: str) -> str:
    """Deletes `copia` only if, when it runs, `conservar` is still a regular
    file -- not a link, not the same file -- with exactly the same bytes.

    Duplicates are the user's own files, so `puede_borrarse` would refuse
    them all; what makes this safe instead is that the content survives in
    `conservar`, and that is checked at run time with `cmp`. The scan finds
    duplicates by size and a partial hash (the first and last 8 KB): two disk
    images of the same size can match there and still differ inside. And the
    files may have changed between the scan and the moment someone runs the
    script. System paths are refused all the same.
    """
    rutas = []
    for p in (conservar, copia):
        p = os.path.expanduser(p or "")
        if (not os.path.isabs(p) or p.rstrip("/") in _PROHIBIDAS
                or is_protected_path(p)):
            return ""
        rutas.append(p)
    if os.path.normpath(rutas[0]) == os.path.normpath(rutas[1]):
        return ""
    c, d = escapar(rutas[0]), escapar(rutas[1])
    return f"[ -f {c} ] && [ ! -L {c} ] && ! [ {c} -ef {d} ] && cmp -s {c} {d} && rm -f {d}"
