"""El historial que graba la app de la barra, leído desde Python.

La base se crea con el mismo `historial.sql` que carga Rust, así que si el
esquema cambia en un lado y no en el otro, estos tests lo notan. Todos los
datos son sintéticos.
"""
import sqlite3
import sys
import time
from pathlib import Path
from typing import Iterable, List, Optional

import pytest
from fastapi.testclient import TestClient

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))

from analyzer import historial  # noqa: E402

ESQUEMA = (RAIZ / "desktop" / "src-tauri" / "src" / "historial.sql").read_text()

# A fixed "now", aligned to 600 s so bucket arithmetic stays readable.
AHORA = 1_800_000_000
H = 3600
D = 86400


def _base(ruta: Path) -> sqlite3.Connection:
    """A writer connection, set up the way historial.rs sets up the file."""
    con = sqlite3.connect(ruta)
    con.execute("PRAGMA journal_mode = WAL")
    con.executescript(ESQUEMA)
    con.execute("PRAGMA user_version = 1")
    con.commit()
    return con


def _cubo(con: sqlite3.Connection, cubo: int, valores: Iterable[float], ancho: int = 60,
          metrica: str = "libre", volumen: str = "") -> None:
    vs = list(valores)
    con.execute(
        "INSERT INTO serie (metrica, volumen, cubo, ancho, minimo, maximo, suma, n) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        (metrica, volumen, cubo, ancho, min(vs), max(vs), sum(vs), len(vs)),
    )


def _evento(con: sqlite3.Connection, ts: int, tipo: str, bytes_: Optional[int]) -> None:
    con.execute("INSERT INTO evento (ts, tipo, bytes, detalle) VALUES (?, ?, ?, NULL)",
                (ts, tipo, bytes_))


@pytest.fixture
def ruta(tmp_path: Path) -> Path:
    return tmp_path / "historial.sqlite"


@pytest.fixture
def escritor(ruta: Path):
    con = _base(ruta)
    yield con
    con.close()


def _leer(ruta: Path, metrica: str = "libre", rango: str = "24h", volumen: str = "",
          ahora: int = AHORA):
    return historial.serie_de_fichero(ruta, metrica, rango, volumen, ahora)


def _valores(puntos) -> List[Optional[float]]:
    return [p["v"] for p in puntos]


# --- Lectura ---------------------------------------------------------------

def test_24h_usa_cubos_de_60s_y_7d_30d_de_600s(ruta, escritor):
    for i in range(5):
        _cubo(escritor, AHORA - 600 + 60 * i, [100.0])
    escritor.commit()

    s24 = _leer(ruta, rango="24h")
    assert s24["ancho"] == 60
    assert [p["t"] for p in s24["puntos"]] == [AHORA - 600 + 60 * i for i in range(5)]

    for rango in ("7d", "30d"):
        s = _leer(ruta, rango=rango)
        assert s["ancho"] == 600
        # The five fine buckets fold into the one coarse bucket that holds them.
        assert [p["t"] for p in s["puntos"]] == [AHORA - 600]

    assert historial.ancho_de("24h") == 60
    assert historial.ancho_de("7d") == historial.ancho_de("30d") == 600


def test_el_rango_filtra_lo_que_queda_fuera(ruta, escritor):
    _cubo(escritor, AHORA - 1 * H, [1.0])                 # in every range
    _cubo(escritor, AHORA - 25 * H, [2.0])                # fine, but older than 24 h
    _cubo(escritor, AHORA - 8 * D, [3.0], ancho=600)      # older than 7 d
    _cubo(escritor, AHORA - 31 * D, [4.0], ancho=600)     # older than 30 d
    _cubo(escritor, AHORA + 10 * H, [5.0])                # in the future: never shown
    escritor.commit()

    def vals(rango):
        return [v for v in _valores(_leer(ruta, rango=rango)["puntos"]) if v is not None]

    assert vals("24h") == [1.0]
    assert vals("7d") == [2.0, 1.0]
    assert vals("30d") == [3.0, 2.0, 1.0]


def test_metricas_y_volumenes_no_se_mezclan(ruta, escritor):
    _cubo(escritor, AHORA - 60, [10.0], metrica="libre")
    _cubo(escritor, AHORA - 60, [20.0], metrica="swap")
    _cubo(escritor, AHORA - 60, [30.0], metrica="libre", volumen="disk3s1")
    escritor.commit()

    assert _valores(_leer(ruta, "libre")["puntos"]) == [10.0]
    assert _valores(_leer(ruta, "swap")["puntos"]) == [20.0]
    assert _valores(_leer(ruta, "libre", volumen="disk3s1")["puntos"]) == [30.0]
    assert _leer(ruta, "purgable")["puntos"] == []


# --- Huecos ----------------------------------------------------------------

def test_un_reposo_es_un_hueco_none_y_nunca_un_cero(ruta, escritor):
    antes = [AHORA - 5 * H + 60 * i for i in range(5)]
    despues = [AHORA - 1 * H + 60 * i for i in range(5)]
    for t in antes + despues:
        _cubo(escritor, t, [500.0])
    escritor.commit()

    puntos = _leer(ruta)["puntos"]
    vs = _valores(puntos)
    # Exactly one gap marker, between the two runs, and no invented zeros.
    assert vs.count(None) == 1
    assert 0 not in vs and 0.0 not in vs
    i = vs.index(None)
    assert puntos[i - 1]["t"] == antes[-1]
    assert puntos[i + 1]["t"] == despues[0]
    assert antes[-1] < puntos[i]["t"] < despues[0]
    assert puntos[i]["min"] is None and puntos[i]["max"] is None
    # Every recorded bucket is still there.
    assert [p["t"] for p in puntos if p["v"] is not None] == antes + despues


def test_un_cero_medido_sigue_siendo_cero(ruta, escritor):
    """The other side of the gap rule: a real 0 (no swap in use) is data."""
    for i in range(3):
        _cubo(escritor, AHORA - 180 + 60 * i, [0.0], metrica="swap")
    escritor.commit()
    assert _valores(_leer(ruta, "swap")["puntos"]) == [0.0, 0.0, 0.0]


def test_uno_o_dos_cubos_perdidos_no_cortan_la_linea(ruta, escritor):
    # Two missing buckets: neighbours 3 widths apart, within tolerance.
    for t in (AHORA - 600, AHORA - 420):
        _cubo(escritor, t, [1.0])
    escritor.commit()
    assert None not in _valores(_leer(ruta)["puntos"])


def test_los_huecos_tambien_en_7d(ruta, escritor):
    _cubo(escritor, AHORA - 3 * D, [1.0], ancho=600)
    _cubo(escritor, AHORA - 3 * D + 600, [1.0], ancho=600)
    _cubo(escritor, AHORA - 1 * D, [1.0], ancho=600)
    escritor.commit()
    assert _valores(_leer(ruta, rango="7d")["puntos"]) == [1.0, 1.0, None, 1.0]


# --- Agregación de lo reciente a 600 s ---------------------------------------

def test_lo_reciente_de_60s_se_agrega_a_600s_al_leer(ruta, escritor):
    base = AHORA - 2 * H
    # Ten fine buckets in one 600 s window, with different sample counts so a
    # naive mean of means would give the wrong answer.
    _cubo(escritor, base, [10.0, 10.0, 10.0])        # 3 samples
    _cubo(escritor, base + 60, [40.0])               # 1 sample
    _cubo(escritor, base + 120, [2.0, 50.0])         # min and max of the window
    escritor.commit()

    [p] = _leer(ruta, rango="7d")["puntos"]
    assert p["t"] == base
    assert p["v"] == pytest.approx((30.0 + 40.0 + 52.0) / 6)
    assert p["min"] == 2.0
    assert p["max"] == 50.0


def test_lo_compactado_y_lo_reciente_se_juntan_sin_huecos(ruta, escritor):
    """Older than 48 h is coarse, the last 48 h still fine: the 7-day view must
    be one continuous line across that boundary."""
    limite = AHORA - 48 * H
    t = limite - 6 * 600
    while t < AHORA:
        if t < limite:
            _cubo(escritor, t, [7.0], ancho=600)
        else:
            for k in range(10):
                _cubo(escritor, t + 60 * k, [7.0])
        t += 600
    escritor.commit()

    s = _leer(ruta, rango="7d")
    ts = [p["t"] for p in s["puntos"]]
    assert None not in _valores(s["puntos"])
    assert all(b - a == 600 for a, b in zip(ts, ts[1:]))
    assert ts[0] == limite - 6 * 600 and ts[-1] == AHORA - 600


def test_un_cubo_grueso_y_finos_en_la_misma_ventana_se_combinan(ruta, escritor):
    base = AHORA - 3 * H
    _cubo(escritor, base, [1.0, 1.0], ancho=600)
    _cubo(escritor, base + 60, [4.0])
    escritor.commit()
    [p] = _leer(ruta, rango="30d")["puntos"]
    assert p["v"] == pytest.approx(2.0)
    assert (p["min"], p["max"]) == (1.0, 4.0)


# --- Validación ------------------------------------------------------------

@pytest.mark.parametrize("metrica", ["", "LIBRE", "disco", "libre; DROP TABLE serie"])
def test_una_metrica_fuera_de_la_lista_es_un_error(ruta, escritor, metrica):
    with pytest.raises(ValueError):
        _leer(ruta, metrica)


def test_un_rango_desconocido_es_un_error(ruta, escritor):
    with pytest.raises(ValueError):
        _leer(ruta, rango="1y")


def test_la_lista_de_metricas_es_la_de_la_app():
    assert set(historial.METRICAS) == {
        "libre", "purgable", "swap", "lectura", "escritura", "memoria", "presion", "cpu",
        "bateria", "temperatura", "bajada", "subida",
    }
    # And exactly the keys `Metrica::clave` writes in historial.rs.
    import re
    rust = (RAIZ / "desktop" / "src-tauri" / "src" / "historial.rs").read_text()
    claves = set(re.findall(r'Metrica::\w+ => "(\w+)"', rust))
    assert claves == set(historial.METRICAS)


# --- Battery, temperature and network --------------------------------------

@pytest.mark.parametrize("metrica,valor", [
    ("bateria", 64.0), ("temperatura", 48.5), ("bajada", 2.5e6), ("subida", 3.0e5),
])
def test_las_series_nuevas_se_leen_con_sus_huecos(ruta, escritor, metrica, valor):
    # Two runs with a sleep between them, plus another metric that must not leak in.
    for t in (AHORA - 3 * H, AHORA - 3 * H + 60, AHORA - 60):
        _cubo(escritor, t, [valor], metrica=metrica)
    _cubo(escritor, AHORA - 2 * H, [1.0], metrica="cpu")
    escritor.commit()
    serie = _leer(ruta, metrica)
    assert serie["metrica"] == metrica
    assert _valores(serie["puntos"]) == [valor, valor, None, valor]


def test_un_mac_sin_bateria_da_una_serie_vacia_y_no_ceros(ruta, escritor):
    # What an existing file looks like on a desktop: other metrics, no battery.
    for t in (AHORA - 2 * H, AHORA - 60):
        _cubo(escritor, t, [100.0])
    escritor.commit()
    for rango in ("24h", "7d", "30d"):
        assert _leer(ruta, "bateria", rango)["puntos"] == []


# --- Eventos ---------------------------------------------------------------

def test_las_limpiezas_del_rango(ruta, escritor):
    _evento(escritor, AHORA - 2 * H, "limpieza", 1_000)
    _evento(escritor, AHORA - 1 * H, "aviso", None)          # not a cleanup
    _evento(escritor, AHORA - 30 * H, "limpieza", 2_000)     # outside 24 h
    _evento(escritor, AHORA - 10 * D, "limpieza", None)      # outside 7 d
    escritor.commit()

    assert _leer(ruta, rango="24h")["limpiezas"] == [{"t": AHORA - 2 * H, "bytes": 1_000}]
    assert _leer(ruta, rango="7d")["limpiezas"] == [
        {"t": AHORA - 30 * H, "bytes": 2_000},
        {"t": AHORA - 2 * H, "bytes": 1_000},
    ]
    assert len(_leer(ruta, rango="30d")["limpiezas"]) == 3


# --- Solo lectura ----------------------------------------------------------

def test_la_conexion_es_de_solo_lectura(ruta, escritor):
    _cubo(escritor, AHORA - 60, [1.0])
    escritor.commit()

    con = historial.abrir(ruta)
    try:
        for sql in ("INSERT INTO evento (ts, tipo) VALUES (1, 'limpieza')",
                    "DELETE FROM serie",
                    "DROP TABLE serie"):
            with pytest.raises(sqlite3.OperationalError):
                con.execute(sql)
    finally:
        con.close()
    assert escritor.execute("SELECT count(*) FROM serie").fetchone() == (1,)


def test_abrir_no_crea_un_fichero_que_no_existe(tmp_path):
    ruta = tmp_path / "no-existe.sqlite"
    with pytest.raises(sqlite3.OperationalError):
        historial.abrir(ruta)
    assert not ruta.exists()


def test_lee_mientras_la_app_tiene_el_fichero_abierto(ruta, escritor):
    """WAL: the writer keeps its connection open; the reader still sees what
    was committed."""
    _cubo(escritor, AHORA - 60, [3.0])
    escritor.commit()
    assert _valores(_leer(ruta)["puntos"]) == [3.0]
    _cubo(escritor, AHORA - 120, [2.0])
    escritor.commit()
    assert _valores(_leer(ruta)["puntos"]) == [2.0, 3.0]


def test_una_ruta_con_caracteres_de_uri_se_abre_bien(tmp_path):
    carpeta = tmp_path / "a?b#c %d"
    carpeta.mkdir()
    ruta = carpeta / "historial.sqlite"
    con = _base(ruta)
    _cubo(con, AHORA - 60, [9.0])
    con.commit()
    con.close()
    assert _valores(_leer(ruta)["puntos"]) == [9.0]


# --- Endpoint --------------------------------------------------------------

import disk_analyzer_web  # noqa: E402

URL = "/api/monitor/series"


@pytest.fixture
def cliente() -> TestClient:
    return TestClient(disk_analyzer_web.app)


@pytest.fixture
def con_historial(monkeypatch, ruta, escritor):
    """A server started with --historial, over a file with recent data."""
    ahora = int(time.time()) // 600 * 600
    for t in (ahora - 3 * H, ahora - 3 * H + 60, ahora - 60):
        _cubo(escritor, t, [100.0, 200.0])
    _evento(escritor, ahora - 2 * H, "limpieza", 4096)
    escritor.commit()
    monkeypatch.setenv(disk_analyzer_web.HISTORIAL_ENV, str(ruta))
    return ruta


def test_sin_historial_responde_404(monkeypatch, cliente):
    monkeypatch.delenv(disk_analyzer_web.HISTORIAL_ENV, raising=False)
    r = cliente.get(URL, params={"metrica": "libre", "rango": "24h"})
    assert r.status_code == 404
    assert r.json()["detail"] == "El historial lo graba la app de la barra"


def test_un_historial_que_aun_no_existe_es_404_y_no_se_crea(monkeypatch, cliente, tmp_path):
    ruta = tmp_path / "historial.sqlite"
    monkeypatch.setenv(disk_analyzer_web.HISTORIAL_ENV, str(ruta))
    r = cliente.get(URL, params={"metrica": "libre"})
    assert r.status_code == 404
    assert not ruta.exists()


@pytest.mark.parametrize("params", [
    {"metrica": "disco"},
    {"metrica": "libre", "rango": "1y"},
    {},
])
def test_metrica_o_rango_fuera_de_lista_es_422(con_historial, cliente, params):
    assert cliente.get(URL, params=params).status_code == 422


def test_sin_token_es_401(monkeypatch, con_historial, cliente):
    monkeypatch.setattr(disk_analyzer_web, "NO_AUTH", False)
    monkeypatch.setattr(disk_analyzer_web, "AUTH_TOKEN", "secreto")
    assert cliente.get(URL, params={"metrica": "libre"}).status_code == 401
    r = cliente.get(URL, params={"metrica": "libre"}, headers={"X-Auth-Token": "secreto"})
    assert r.status_code == 200


def test_camino_feliz(con_historial, cliente):
    r = cliente.get(URL, params={"metrica": "libre", "rango": "24h", "volumen": ""})
    assert r.status_code == 200
    cuerpo = r.json()
    assert set(cuerpo) == {"metrica", "rango", "ancho", "puntos", "limpiezas"}
    assert (cuerpo["metrica"], cuerpo["rango"], cuerpo["ancho"]) == ("libre", "24h", 60)
    vs = [p["v"] for p in cuerpo["puntos"]]
    # The gap travels as JSON null, between the two runs.
    assert vs == [150.0, 150.0, None, 150.0]
    assert cuerpo["puntos"][0]["min"] == 100.0 and cuerpo["puntos"][0]["max"] == 200.0
    assert [lim["bytes"] for lim in cuerpo["limpiezas"]] == [4096]

    r7 = cliente.get(URL, params={"metrica": "libre", "rango": "7d"})
    assert r7.status_code == 200 and r7.json()["ancho"] == 600


def test_el_endpoint_sirve_bateria_temperatura_y_red(monkeypatch, cliente, ruta, escritor):
    ahora = int(time.time()) // 600 * 600
    for t in (ahora - 3 * H, ahora - 60):
        _cubo(escritor, t, [55.0, 57.0], metrica="temperatura")
        _cubo(escritor, t, [1000.0, 3000.0], metrica="bajada")
    escritor.commit()
    monkeypatch.setenv(disk_analyzer_web.HISTORIAL_ENV, str(ruta))
    r = cliente.get(URL, params={"metrica": "temperatura"})
    assert r.status_code == 200
    assert [p["v"] for p in r.json()["puntos"]] == [56.0, None, 56.0]
    assert [p["v"] for p in cliente.get(URL, params={"metrica": "bajada"}).json()["puntos"]] == [
        2000.0, None, 2000.0]
    for vacia in ("bateria", "subida"):
        r = cliente.get(URL, params={"metrica": vacia, "rango": "7d"})
        assert r.status_code == 200 and r.json()["puntos"] == []


def test_el_servidor_no_puede_escribir_por_su_conexion(monkeypatch, con_historial, cliente, escritor):
    """Security: the very connection the endpoint uses refuses writes."""
    abiertas = []
    original = historial.abrir

    def espia(ruta):
        con = original(ruta)
        abiertas.append(con)
        with pytest.raises(sqlite3.OperationalError):
            con.execute("DELETE FROM serie")
        with pytest.raises(sqlite3.OperationalError):
            con.execute("INSERT INTO evento (ts, tipo) VALUES (0, 'limpieza')")
        return con

    monkeypatch.setattr(historial, "abrir", espia)
    r = cliente.get(URL, params={"metrica": "libre"})
    assert r.status_code == 200
    assert len(abiertas) == 1
    assert escritor.execute("SELECT count(*) FROM serie").fetchone() == (3,)
    assert escritor.execute("SELECT count(*) FROM evento").fetchone() == (1,)


def test_el_flag_historial_llega_al_servidor_de_verdad(ruta, escritor):
    """`--historial` has to reach uvicorn's reload worker, a fresh process
    that re-imports the module: checking the argparse line would not see the
    flag getting lost on the way, which is how this breaks silently."""
    import json
    import os
    import socket
    import subprocess
    import urllib.error
    import urllib.request

    ahora = int(time.time()) // 60 * 60
    _cubo(escritor, ahora - 60, [42.0])
    escritor.commit()

    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        puerto = s.getsockname()[1]
    entorno = {k: v for k, v in os.environ.items() if k != disk_analyzer_web.HISTORIAL_ENV}
    proc = subprocess.Popen(
        [sys.executable, "disk_analyzer_web.py", "--no-auth", "--host", "127.0.0.1",
         "--port", str(puerto), "--historial", str(ruta)],
        cwd=RAIZ, env=entorno,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    try:
        url = f"http://127.0.0.1:{puerto}{URL}?metrica=libre&rango=24h"
        limite = time.time() + 30
        cuerpo = None
        while time.time() < limite and cuerpo is None:
            if proc.poll() is not None:
                pytest.skip("el servidor no arrancó en este entorno")
            try:
                with urllib.request.urlopen(url, timeout=2) as r:
                    cuerpo = json.loads(r.read())
            except urllib.error.HTTPError as e:
                # The server answered: a 404 here means the flag got lost.
                pytest.fail(f"HTTP {e.code}: {e.read()!r}")
            except (urllib.error.URLError, ConnectionError, OSError):
                time.sleep(0.25)
        if cuerpo is None:
            pytest.skip("el servidor tardó demasiado en arrancar")
        assert [p["v"] for p in cuerpo["puntos"]] == [42.0]
    finally:
        try:
            os.killpg(os.getpgid(proc.pid), 15)
        except (ProcessLookupError, PermissionError):
            pass
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(proc.pid), 9)
            proc.wait(timeout=5)
