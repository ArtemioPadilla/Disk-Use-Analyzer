"""Reads the history the menu-bar app records (`historial.sqlite`).

The app writes the file (`desktop/src-tauri/src/historial.rs`, schema in
`historial.sql`); this side only ever reads it. The connection is opened with
`mode=ro` and `query_only`, so nothing here can change or create the file.

Data model, as the writer leaves it:

- `serie`: one row per bucket of (metrica, volumen). A bucket holds the min,
  max, sum and count of the samples taken in it, so its mean is `suma / n`.
  Buckets are 60 s wide; once older than 48 h they are merged into 600 s ones.
- `evento`: timestamped events, `tipo` 'limpieza' (a measured cleanup, with
  the bytes it freed) or 'aviso'.

Where there are no buckets the Mac was asleep (or the app closed). That is a
gap, never a zero: `leer_serie` returns explicit `v: None` markers so a chart
breaks the line instead of drawing a ramp across the night.

Standard library only.
"""
from __future__ import annotations

import sqlite3
import time
from contextlib import closing
from pathlib import Path
from typing import Dict, List, Literal, Optional, Tuple, TypedDict, Union, get_args

Metrica = Literal[
    "libre", "purgable", "swap", "lectura", "escritura", "memoria", "presion", "cpu",
    # Battery charge (%), CPU temperature (°C), network rates (bytes/s). A Mac
    # without a battery has no 'bateria' rows at all: an empty series.
    "bateria", "temperatura", "bajada", "subida",
]
Rango = Literal["24h", "7d", "30d"]

# Closed list, same as `Metrica` in historial.rs: a typo must not read as an
# empty series.
METRICAS: Tuple[str, ...] = get_args(Metrica)
RANGOS: Tuple[str, ...] = get_args(Rango)

ANCHO_FINO = 60
ANCHO_GRUESO = 600

# (length of the range in seconds, bucket width to read it with)
_RANGOS: Dict[str, Tuple[int, int]] = {
    "24h": (24 * 3600, ANCHO_FINO),
    "7d": (7 * 86400, ANCHO_GRUESO),
    "30d": (30 * 86400, ANCHO_GRUESO),
}

# Two neighbours further apart than this many bucket widths get a gap marker
# between them. One or two missing buckets (a busy minute, a write that came
# late) are bridged; anything longer is a real absence.
HUECO_EN_CUBOS = 3


class Punto(TypedDict):
    t: int
    v: Optional[float]
    min: Optional[float]
    max: Optional[float]


class Limpieza(TypedDict):
    t: int
    bytes: Optional[int]


class Serie(TypedDict):
    metrica: str
    rango: str
    ancho: int
    puntos: List[Punto]
    limpiezas: List[Limpieza]


def abrir(ruta: Union[str, Path]) -> sqlite3.Connection:
    """Opens the history read-only. Raises `sqlite3.OperationalError` if the
    file does not exist: `mode=ro` never creates it."""
    # as_uri() percent-encodes the path, so a '?' or '#' in a folder name
    # cannot be read as part of the URI's query.
    uri = Path(ruta).expanduser().resolve().as_uri() + "?mode=ro"
    con = sqlite3.connect(uri, uri=True, timeout=1.0)
    # Belt and braces: even if the file were opened writable, refuse writes.
    con.execute("PRAGMA query_only = ON")
    return con


def ancho_de(rango: str) -> int:
    """Bucket width used to read `rango`."""
    _validar_rango(rango)
    return _RANGOS[rango][1]


def _validar_metrica(metrica: str) -> None:
    if metrica not in METRICAS:
        raise ValueError(f"métrica desconocida: {metrica!r}")


def _validar_rango(rango: str) -> None:
    if rango not in _RANGOS:
        raise ValueError(f"rango desconocido: {rango!r}")


def _filas(
    con: sqlite3.Connection, metrica: str, volumen: str, ancho: int, desde: int, hasta: int,
) -> List[Tuple[int, float, float, float, int]]:
    """(cubo, minimo, maximo, suma, n) of the buckets in [desde, hasta]."""
    if ancho == ANCHO_FINO:
        sql = """
            SELECT cubo, minimo, maximo, suma, n FROM serie
            WHERE metrica = :m AND volumen = :v AND ancho = :fino
              AND cubo >= :desde AND cubo <= :hasta AND n > 0
            ORDER BY cubo
        """
    else:
        # Coarse buckets only exist for what is older than 48 h; the recent
        # part is still in 60 s buckets. Fold those into 600 s on the fly so
        # the last two days are not missing from a 7- or 30-day chart. Min,
        # max, sum and n all combine exactly, as in the writer's compaction.
        sql = """
            SELECT cubo, min(minimo), max(maximo), sum(suma), sum(n) FROM (
                SELECT cubo, minimo, maximo, suma, n FROM serie
                WHERE metrica = :m AND volumen = :v AND ancho = :grueso
                  AND cubo >= :desde AND cubo <= :hasta AND n > 0
                UNION ALL
                SELECT (cubo / :grueso) * :grueso, minimo, maximo, suma, n FROM serie
                WHERE metrica = :m AND volumen = :v AND ancho = :fino
                  AND cubo >= :desde AND cubo <= :hasta AND n > 0
            )
            GROUP BY cubo
            ORDER BY cubo
        """
    params = {
        "m": metrica, "v": volumen, "desde": desde, "hasta": hasta,
        "fino": ANCHO_FINO, "grueso": ANCHO_GRUESO,
    }
    return con.execute(sql, params).fetchall()


def con_huecos(puntos: List[Punto], ancho: int) -> List[Punto]:
    """Inserts `{t, v: None}` wherever two neighbours are more than
    `HUECO_EN_CUBOS` buckets apart, at the first missing bucket."""
    fuera: List[Punto] = []
    for p in puntos:
        if fuera and p["t"] - fuera[-1]["t"] > HUECO_EN_CUBOS * ancho:
            fuera.append({"t": fuera[-1]["t"] + ancho, "v": None, "min": None, "max": None})
        fuera.append(p)
    return fuera


def leer_limpiezas(con: sqlite3.Connection, desde: int, hasta: int) -> List[Limpieza]:
    """The measured cleanups in [desde, hasta], oldest first."""
    filas = con.execute(
        "SELECT ts, bytes FROM evento WHERE tipo = 'limpieza' AND ts >= ? AND ts <= ? ORDER BY ts",
        (desde, hasta),
    ).fetchall()
    return [{"t": int(ts), "bytes": None if b is None else int(b)} for ts, b in filas]


def leer_serie(
    con: sqlite3.Connection,
    metrica: str,
    rango: str = "24h",
    volumen: str = "",
    ahora: Optional[int] = None,
) -> Serie:
    """The series of `metrica` over the last `rango`, with gaps marked, plus
    the cleanups in that window. Raises ValueError on an unknown metric or
    range."""
    _validar_metrica(metrica)
    _validar_rango(rango)
    duracion, ancho = _RANGOS[rango]
    hasta = int(time.time()) if ahora is None else int(ahora)
    # Aligned to the bucket width, so the first coarse bucket built from fine
    # ones is not cut in half by the start of the window.
    desde = (hasta - duracion) // ancho * ancho

    puntos: List[Punto] = []
    for cubo, minimo, maximo, suma, n in _filas(con, metrica, volumen, ancho, desde, hasta):
        if not n or suma is None:
            continue
        puntos.append({
            "t": int(cubo),
            "v": float(suma) / int(n),
            "min": None if minimo is None else float(minimo),
            "max": None if maximo is None else float(maximo),
        })

    return {
        "metrica": metrica,
        "rango": rango,
        "ancho": ancho,
        "puntos": con_huecos(puntos, ancho),
        "limpiezas": leer_limpiezas(con, desde, hasta),
    }


def serie_de_fichero(
    ruta: Union[str, Path],
    metrica: str,
    rango: str = "24h",
    volumen: str = "",
    ahora: Optional[int] = None,
) -> Serie:
    """`leer_serie` on a file: opens it read-only and closes it afterwards."""
    _validar_metrica(metrica)
    _validar_rango(rango)
    with closing(abrir(ruta)) as con:
        return leer_serie(con, metrica, rango, volumen, ahora)
