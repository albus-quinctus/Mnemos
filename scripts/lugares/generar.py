#!/usr/bin/env python3
"""Genera los datos de lugares de MNEMOS a partir de las fuentes fijadas.

Uso:
    python3 scripts/lugares/generar.py [--ciudades DIR] [--paises FICHERO]

Sin argumentos descarga los paquetes npm con versión fijada. Con --ciudades se
usa un directorio ya extraído de `cities.json` (con cities.json y admin1.json)
y con --paises el `langs/es.json` de `i18n-iso-countries`.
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

CITIES_VERSION = "1.1.67"
COUNTRIES_VERSION = "7.14.0"
REGISTRY = "https://registry.npmjs.org"
RAIZ = Path(__file__).resolve().parents[2]
SALIDA = RAIZ / "crates" / "mnemos-core" / "data"

# Códigos que i18n-iso-countries no trae en español.
NOMBRES_A_MANO = {"XK": "Kosovo"}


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
    ap.add_argument("--ciudades", help="directorio con cities.json y admin1.json")
    ap.add_argument("--paises", help="ruta de langs/es.json de i18n-iso-countries")
    a = ap.parse_args()

    if a.ciudades:
        d = Path(a.ciudades)
        ciudades_json = (d / "cities.json").read_bytes()
        admin1_json = (d / "admin1.json").read_bytes()
    else:
        f = descargar_paquete("cities.json", CITIES_VERSION)
        ciudades_json, admin1_json = f["cities.json"], f["admin1.json"]
    if a.paises:
        paises_json = Path(a.paises).read_bytes()
    else:
        paises_json = descargar_paquete("i18n-iso-countries", COUNTRIES_VERSION)["langs/es.json"]

    ciudades = json.loads(ciudades_json)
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
        filas.add((nombre, lat, lon, pais, region))
    filas = sorted(filas)

    SALIDA.mkdir(parents=True, exist_ok=True)
    texto = "".join(f"{n}\t{la:.4f}\t{lo:.4f}\t{p}\t{r}\n" for n, la, lo, p, r in filas)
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
