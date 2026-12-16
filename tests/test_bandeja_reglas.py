"""GET/PUT /api/bandeja/reglas: the menu-bar app's alert rules (B4).

The schema mirrors desktop/src-tauri/src/reglas.rs; both sides are pinned to
the same fixture, desktop/src-tauri/src/reglas-por-defecto.json. The module
globals (CONFIG_BANDEJA, NO_AUTH, AUTH_TOKEN) are patched per test, as
tests/conftest.py does, instead of reloading the module.
"""
import asyncio
import copy
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

RAIZ = Path(__file__).parent.parent
sys.path.insert(0, str(RAIZ))

import disk_analyzer_web as web  # noqa: E402

FIXTURE = RAIZ / "desktop" / "src-tauri" / "src" / "reglas-por-defecto.json"
URL = "/api/bandeja/reglas"


@pytest.fixture
def dir_bandeja(tmp_path, monkeypatch):
    d = tmp_path / "config"
    d.mkdir()
    monkeypatch.setattr(web, "CONFIG_BANDEJA", str(d))
    return d


@pytest.fixture
def client():
    return TestClient(web.app)


def reglas_validas():
    datos = json.loads(FIXTURE.read_text(encoding="utf-8"))
    datos["reglas"].append({
        "id": "externo-lleno", "metrica": "libre_gb_menor_que", "volumen": "UUID-1",
        "umbral": 50, "histeresis": 5, "durante_s": 120, "tipo": "dialogo",
        "critica": True, "activa": True,
    })
    datos["reglas"].append({
        "id": "crece", "metrica": {"crecimiento": {"minutos": 10}},
        "umbral": 5.0, "histeresis": 1.0, "durante_s": 0, "tipo": "notificacion",
        "critica": False, "activa": False,
    })
    return datos


# --- Shared fixture -----------------------------------------------------------

def test_el_validador_acepta_el_fixture_y_es_el_de_por_defecto():
    datos = json.loads(FIXTURE.read_text(encoding="utf-8"))
    assert web.validar_reglas(datos) == datos
    assert web.REGLAS_POR_DEFECTO == datos


def test_las_reglas_de_bateria_vienen_apagadas_a_los_umbrales_de_macos():
    datos = json.loads(FIXTURE.read_text(encoding="utf-8"))
    bateria = [r for r in datos["reglas"] if r["metrica"] == "bateria_pct_menor_que"]
    assert [(r["umbral"], r["critica"], r["activa"]) for r in bateria] == [
        (20.0, False, False), (10.0, True, False)]
    # Turned on, they are still valid.
    for r in bateria:
        r["activa"] = True
    assert web.validar_reglas(datos) == datos


def test_una_regla_no_tiene_campo_de_comando_ruta_ni_limpieza():
    campos = set(web.ReglaAviso.model_fields)
    assert campos == {"id", "metrica", "volumen", "umbral", "histeresis",
                      "durante_s", "tipo", "critica", "activa"}
    for campo in campos:
        for prohibida in ("accion", "comando", "command", "ruta", "path", "limpi", "script"):
            assert prohibida not in campo


# --- Without the app ------------------------------------------------------------

def test_sin_config_bandeja_es_404(client, monkeypatch):
    monkeypatch.setattr(web, "CONFIG_BANDEJA", None)
    assert client.get(URL).status_code == 404
    assert client.put(URL, json=reglas_validas()).status_code == 404


def test_el_flag_llega_al_modulo_por_el_entorno(tmp_path):
    ayuda = subprocess.run(
        [sys.executable, str(RAIZ / "disk_analyzer_web.py"), "--help"],
        capture_output=True, text=True, timeout=60, cwd=RAIZ,
    )
    assert "--config-bandeja" in ayuda.stdout
    entorno = {**os.environ, "DISK_ANALYZER_CONFIG_BANDEJA": str(tmp_path),
               "HOME": str(tmp_path)}
    leido = subprocess.run(
        [sys.executable, "-c", "import disk_analyzer_web as w; print(w.CONFIG_BANDEJA)"],
        capture_output=True, text=True, timeout=60, cwd=RAIZ, env=entorno,
    )
    assert leido.stdout.strip().splitlines()[-1] == str(tmp_path)


# --- Auth -----------------------------------------------------------------------

def test_detras_del_token(client, dir_bandeja, monkeypatch):
    monkeypatch.setattr(web, "NO_AUTH", False)
    monkeypatch.setattr(web, "AUTH_TOKEN", "tok-reglas")
    assert client.get(URL).status_code == 401
    assert client.put(URL, json=reglas_validas()).status_code == 401
    assert not (dir_bandeja / web.REGLAS_FICHERO).exists()
    assert client.get(URL, headers={"X-Auth-Token": "otro"}).status_code == 401
    assert client.get(URL, headers={"X-Auth-Token": "tok-reglas"}).status_code == 200
    r = client.put(URL, json=reglas_validas(), headers={"X-Auth-Token": "tok-reglas"})
    assert r.status_code == 200


# --- GET ------------------------------------------------------------------------

def test_sin_fichero_da_las_de_siempre(client, dir_bandeja):
    r = client.get(URL)
    assert r.status_code == 200
    cuerpo = r.json()
    assert cuerpo["estado"] == "ausente"
    assert cuerpo["reglas"] == web.REGLAS_POR_DEFECTO["reglas"]
    assert not list(dir_bandeja.iterdir()), "leer no crea nada"


@pytest.mark.parametrize("texto", ["{", "[]", '{"version": 1}', "NaN",
                                   '{"version": 1, "reglas": [{"id": "x"}]}'])
def test_un_fichero_corrupto_da_las_de_siempre_y_lo_dice(client, dir_bandeja, texto):
    (dir_bandeja / web.REGLAS_FICHERO).write_text(texto)
    cuerpo = client.get(URL).json()
    assert cuerpo["estado"] == "corrupto"
    assert cuerpo["reglas"] == web.REGLAS_POR_DEFECTO["reglas"]
    assert cuerpo["detalle"]


# --- PUT ------------------------------------------------------------------------

def test_put_escribe_de_forma_atomica_y_se_relee(client, dir_bandeja):
    r = client.put(URL, json=reglas_validas())
    assert r.status_code == 200, r.text
    assert r.json()["estado"] == "valido"
    assert sorted(p.name for p in dir_bandeja.iterdir()) == [web.REGLAS_FICHERO], \
        "ningún temporal se queda atrás"
    escrito = json.loads((dir_bandeja / web.REGLAS_FICHERO).read_text(encoding="utf-8"))
    assert escrito["version"] == 1
    n = len(web.REGLAS_POR_DEFECTO["reglas"])
    externo = escrito["reglas"][n]
    assert externo["umbral"] == 50.0 and isinstance(externo["umbral"], float)
    assert escrito["reglas"][n + 1]["volumen"] is None, "se normaliza como lo escribe Rust"
    leido = client.get(URL).json()
    assert leido["estado"] == "valido"
    assert leido["reglas"] == escrito["reglas"]


def test_put_usa_un_temporal_y_rename(client, dir_bandeja, monkeypatch):
    llamadas = []
    real = os.replace

    def espia(origen, destino):
        llamadas.append((Path(origen), Path(destino)))
        return real(origen, destino)

    monkeypatch.setattr(web.os, "replace", espia)
    assert client.put(URL, json=reglas_validas()).status_code == 200
    [(origen, destino)] = llamadas
    assert origen.parent == dir_bandeja and origen.name != web.REGLAS_FICHERO
    assert destino == dir_bandeja / web.REGLAS_FICHERO


def _con(cambio):
    datos = copy.deepcopy(reglas_validas())
    cambio(datos)
    return datos


def _poner(regla, campo, valor):
    def f(d):
        d["reglas"][regla][campo] = valor
    return f


INVALIDOS = {
    "accion en una regla": _poner(0, "accion", "rm -rf ~"),
    "accion arriba": lambda d: d.__setitem__("accion", "limpiar"),
    "comando en la métrica": _poner(3, "metrica", {"crecimiento": {"minutos": 10, "comando": "x"}}),
    "métrica desconocida": _poner(0, "metrica", "borrar_caches"),
    "tipo desconocido": _poner(0, "tipo", "ejecutar"),
    "diálogo no crítico": _poner(0, "tipo", "dialogo"),
    "id repetido": _poner(1, "id", "libre-bajo"),
    "id con barra": _poner(0, "id", "../reglas"),
    "umbral en texto": _poner(0, "umbral", "20"),
    "duración booleana": _poner(0, "durante_s", True),
    "duración negativa": _poner(0, "durante_s", -1),
    "duración enorme": _poner(0, "durante_s", 86_401),
    "duración decimal": _poner(0, "durante_s", 1.5),
    "histéresis negativa": _poner(0, "histeresis", -0.5),
    "falta un campo": lambda d: d["reglas"][0].pop("activa"),
    "volumen en swap": lambda d: d["reglas"][0].update(metrica="swap_gb_mayor_que", volumen="x"),
    "volumen vacío": _poner(0, "volumen", ""),
    "porcentaje 150": lambda d: d["reglas"][0].update(metrica="usado_pct_mayor_que", umbral=150),
    "presión 3": lambda d: d["reglas"][0].update(metrica="presion_al_menos", umbral=3),
    "batería 150": lambda d: d["reglas"][0].update(metrica="bateria_pct_menor_que", umbral=150),
    "batería negativa": lambda d: d["reglas"][0].update(metrica="bateria_pct_menor_que", umbral=-1),
    "volumen en batería": lambda d: d["reglas"][0].update(
        metrica="bateria_pct_menor_que", volumen="UUID-1"),
    "ventana 0": _poner(3, "metrica", {"crecimiento": {"minutos": 0}}),
    "versión 0": lambda d: d.__setitem__("version", 0),
    "sin versión": lambda d: d.pop("version"),
    "demasiadas": lambda d: d.__setitem__("reglas", [
        {**d["reglas"][0], "id": f"r{i}"} for i in range(51)]),
}


@pytest.mark.parametrize("nombre", list(INVALIDOS))
def test_put_rechaza_entero_lo_invalido(client, dir_bandeja, nombre):
    client.put(URL, json=reglas_validas())
    antes = (dir_bandeja / web.REGLAS_FICHERO).read_bytes()
    r = client.put(URL, json=_con(INVALIDOS[nombre]))
    assert r.status_code == 422, (nombre, r.text)
    assert (dir_bandeja / web.REGLAS_FICHERO).read_bytes() == antes, "ni una parte"
    assert sorted(p.name for p in dir_bandeja.iterdir()) == [web.REGLAS_FICHERO]


@pytest.mark.parametrize("cuerpo", [b"{", b"no es json",
                                    b'{"version": 1, "reglas": [], "x": NaN}'])
def test_put_rechaza_lo_que_no_es_json(client, dir_bandeja, cuerpo):
    r = client.put(URL, content=cuerpo, headers={"Content-Type": "application/json"})
    assert r.status_code == 422
    assert not (dir_bandeja / web.REGLAS_FICHERO).exists()


def test_una_version_futura_se_rechaza_y_no_se_pisa(client, dir_bandeja):
    futura = {**reglas_validas(), "version": 2}
    assert client.put(URL, json=futura).status_code == 422
    assert not (dir_bandeja / web.REGLAS_FICHERO).exists()

    texto = '{"version": 2, "reglas": [{"algo_nuevo": 1}]}'
    (dir_bandeja / web.REGLAS_FICHERO).write_text(texto)
    cuerpo = client.get(URL).json()
    assert cuerpo["estado"] == "version_futura"
    assert cuerpo["reglas"] == web.REGLAS_POR_DEFECTO["reglas"]
    r = client.put(URL, json=reglas_validas())
    assert r.status_code == 409
    assert (dir_bandeja / web.REGLAS_FICHERO).read_text() == texto


def test_una_lista_vacia_es_valida(client, dir_bandeja):
    r = client.put(URL, json={"version": 1, "reglas": []})
    assert r.status_code == 200
    assert client.get(URL).json()["reglas"] == []


# --- Path traversal -------------------------------------------------------------

def test_solo_escribe_reglas_json_en_ese_directorio(client, dir_bandeja):
    fuera = dir_bandeja.parent
    antes = sorted(p.name for p in fuera.iterdir())
    for url in (URL + "?fichero=../../evil.json", URL + "?ruta=/tmp/evil.json"):
        assert client.put(url, json=reglas_validas()).status_code == 200
    assert sorted(p.name for p in fuera.iterdir()) == antes
    assert sorted(p.name for p in dir_bandeja.iterdir()) == [web.REGLAS_FICHERO]


def test_un_enlace_en_su_lugar_no_se_sigue(client, dir_bandeja):
    victima = dir_bandeja.parent / "victima.txt"
    victima.write_text("intacto")
    (dir_bandeja / web.REGLAS_FICHERO).symlink_to(victima)
    assert client.put(URL, json=reglas_validas()).status_code == 200
    assert victima.read_text() == "intacto"
    assert not (dir_bandeja / web.REGLAS_FICHERO).is_symlink()


async def _peticion_cruda(app, metodo: str, ruta: str, cuerpo: bytes):
    """Straight into the ASGI app, with the path unnormalized (the test client
    would clean the `..` out before it reached the server)."""
    scope = {
        "type": "http", "method": metodo, "path": ruta, "raw_path": ruta.encode(),
        "query_string": b"", "http_version": "1.1", "scheme": "http",
        "headers": [(b"content-type", b"application/json"),
                    (b"content-length", str(len(cuerpo)).encode())],
        "server": ("testserver", 80), "client": ("testclient", 123), "root_path": "",
    }
    enviado = False
    estado = {}

    async def receive():
        nonlocal enviado
        if not enviado:
            enviado = True
            return {"type": "http.request", "body": cuerpo, "more_body": False}
        await asyncio.sleep(3600)

    async def send(msg):
        if msg["type"] == "http.response.start":
            estado["status"] = msg["status"]

    await app(scope, receive, send)
    return estado.get("status")


def test_una_ruta_con_puntos_no_escribe_fuera(dir_bandeja):
    cuerpo = json.dumps(reglas_validas()).encode()
    fuera = dir_bandeja.parent
    antes = sorted(p.name for p in fuera.iterdir())
    for ruta in ("/api/bandeja/reglas/../../evil", "/api/bandeja/../bandeja/reglas/..%2f..%2fevil",
                 "/api/bandeja/reglas/..%2F..%2Fevil.json"):
        estado = asyncio.run(_peticion_cruda(web.app, "PUT", ruta, cuerpo))
        assert estado in (404, 405), (ruta, estado)
    assert sorted(p.name for p in fuera.iterdir()) == antes
    assert not list(dir_bandeja.iterdir())
