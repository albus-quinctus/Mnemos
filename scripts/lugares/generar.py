#!/usr/bin/env python3
"""Genera los datos de lugares de MNEMOS a partir de las fuentes fijadas.

Uso:
    python3 scripts/lugares/generar.py [--ciudades DIR] [--paises FICHERO]

Sin argumentos descarga los paquetes npm con versión fijada. Con --ciudades se
usa el `cities.pbf` ya extraído de `all-the-cities`, con --regiones el
`admin1.json` de `cities.json` y con --paises el `langs/es.json` de
`i18n-iso-countries`.

Las ciudades salen de `all-the-cities` porque trae el tipo de lugar de
GeoNames: así se quitan los barrios (PPLX) y los lugares abandonados,
destruidos o históricos, y una foto del centro de Roma queda en «Rome» y no en
uno de sus barrios.
No se ejecuta al compilar; la salida es determinista.
"""
import argparse
import gzip
import io
import json
import math
import sys
import tarfile
import urllib.request
from pathlib import Path

CITIES_VERSION = "3.1.0"
REGIONS_VERSION = "1.1.67"
COUNTRIES_VERSION = "7.14.0"
REGISTRY = "https://registry.npmjs.org"
RAIZ = Path(__file__).resolve().parents[2]
SALIDA = RAIZ / "crates" / "mnemos-core" / "data"

# Códigos que i18n-iso-countries no trae en español.
NOMBRES_A_MANO = {"XK": "Kosovo"}

# Tipos de GeoNames que no son una ciudad donde hacer fotos: barrios,
# abandonados, destruidos e históricos.
TIPOS_FUERA = {"PPLX", "PPLQ", "PPLW", "PPLH"}


def _varint(b, p):
    r = s = 0
    while True:
        x = b[p]
        p += 1
        r |= (x & 0x7F) << s
        s += 7
        if x < 0x80:
            return r, p


def _zigzag(n):
    return (n >> 1) ^ -(n & 1)


def leer_pbf(datos):
    """Lee `cities.pbf` de all-the-cities: mensajes con longitud delante y
    coordenadas en deltas de 1e-5 grados (como su index.js)."""
    p, lon, lat = 0, 0, 0
    while p < len(datos):
        largo, p = _varint(datos, p)
        fin, c = p + largo, {}
        while p < fin:
            clave, p = _varint(datos, p)
            campo, tipo = clave >> 3, clave & 7
            if tipo == 2:
                n, p = _varint(datos, p)
                c[campo] = datos[p : p + n].decode("utf-8")
                p += n
            else:
                v, p = _varint(datos, p)
                if campo == 10:
                    lon += _zigzag(v)
                    c["lon"] = lon / 1e5
                elif campo == 11:
                    lat += _zigzag(v)
                    c["lat"] = lat / 1e5
                else:
                    c[campo] = v
        yield {
            "name": c.get(2, ""),
            "country": c.get(3, ""),
            "feature": c.get(7, ""),
            "admin1": c.get(8, ""),
            "lat": c.get("lat"),
            "lng": c.get("lon"),
            "population": c.get(9, 0),
        }


def descargar_paquete(nombre, version):
    url = f"{REGISTRY}/{nombre}/-/{nombre}-{version}.tgz"
    with urllib.request.urlopen(url, timeout=120) as r:
        datos = r.read()
    ficheros = {}
    with tarfile.open(fileobj=io.BytesIO(datos), mode="r:gz") as t:
        for m in t.getmembers():
            if m.isfile():
                ficheros[m.name.split("/", 1)[1]] = t.extractfile(m).read()
    return ficheros


def limpiar(texto):
    return " ".join(str(texto).replace("\t", " ").replace("\r", " ").replace("\n", " ").split())


def coordenada(valor, maximo):
    try:
        x = float(valor)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(x) or abs(x) > maximo:
        return None
    return round(x, 4)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ciudades", help="ruta de cities.pbf de all-the-cities")
    ap.add_argument("--regiones", help="ruta de admin1.json de cities.json")
    ap.add_argument("--paises", help="ruta de langs/es.json de i18n-iso-countries")
    a = ap.parse_args()

    if a.ciudades:
        ciudades_pbf = Path(a.ciudades).read_bytes()
    else:
        ciudades_pbf = descargar_paquete("all-the-cities", CITIES_VERSION)["cities.pbf"]
    if a.regiones:
        admin1_json = Path(a.regiones).read_bytes()
    else:
        admin1_json = descargar_paquete("cities.json", REGIONS_VERSION)["admin1.json"]
    if a.paises:
        paises_json = Path(a.paises).read_bytes()
    else:
        paises_json = descargar_paquete("i18n-iso-countries", COUNTRIES_VERSION)["langs/es.json"]

    ciudades = [c for c in leer_pbf(ciudades_pbf) if c["feature"] not in TIPOS_FUERA]
    regiones = {r["code"]: limpiar(r["name"]) for r in json.loads(admin1_json)}

    filas = set()
    for c in ciudades:
        lat = coordenada(c.get("lat"), 90)
        lon = coordenada(c.get("lng"), 180)
        nombre = limpiar(c.get("name", ""))
        pais = limpiar(c.get("country", "")).upper()
        if lat is None or lon is None or not nombre or len(pais) != 2:
            continue
        region = regiones.get(f"{pais}.{c.get('admin1', '')}", "")
        # Dos cifras significativas bastan para dar ventaja a las grandes y
        # comprimen mejor.
        pob = int(c.get("population") or 0)
        if pob >= 100:
            e = 10 ** (len(str(pob)) - 2)
            pob = round(pob / e) * e
        filas.add((nombre, lat, lon, pais, region, pob))
    filas = sorted(filas)

    SALIDA.mkdir(parents=True, exist_ok=True)
    texto = "".join(f"{n}\t{la:.4f}\t{lo:.4f}\t{p}\t{r}\t{h}\n" for n, la, lo, p, r, h in filas)
    with open(SALIDA / "lugares.tsv.gz", "wb") as crudo:
        with gzip.GzipFile(filename="", mode="wb", fileobj=crudo, compresslevel=9, mtime=0) as gz:
            gz.write(texto.encode("utf-8"))

    es = json.loads(paises_json)["countries"]
    paises = {}
    for codigo, nombre in es.items():
        n = nombre[0] if isinstance(nombre, list) else nombre
        paises[codigo.upper()] = limpiar(n)
    usados = sorted({f[3] for f in filas})
    for codigo in usados:
        if codigo not in paises:
            if codigo in NOMBRES_A_MANO:
                paises[codigo] = NOMBRES_A_MANO[codigo]
                print(f"aviso: {codigo} sin nombre en la fuente; se usa «{paises[codigo]}»", file=sys.stderr)
            else:
                paises[codigo] = codigo
                print(f"aviso: {codigo} sin nombre en español; se usa el código", file=sys.stderr)
    with open(SALIDA / "paises-es.tsv", "w", encoding="utf-8", newline="\n") as f:
        for codigo in sorted(paises):
            f.write(f"{codigo}\t{paises[codigo]}\n")
    print(f"{len(filas)} ciudades, {len(paises)} países")


if __name__ == "__main__":
    main()
