# Datos de lugares

`generar.py` rehace `crates/mnemos-core/data/lugares.tsv.gz` y
`crates/mnemos-core/data/paises-es.tsv`. No se ejecuta al compilar.

| Fuente | Versión | Licencia |
|---|---|---|
| paquete npm `all-the-cities` (`cities.pbf`, derivado de GeoNames `cities1000`): ciudades, tipo y habitantes | 3.1.0 | datos CC BY 4.0 (GeoNames), código MIT |
| paquete npm `cities.json` (`admin1.json`): nombres de las regiones | 1.1.67 | CC BY 4.0 |
| paquete npm `i18n-iso-countries` (`langs/es.json`) | 7.14.0 | MIT |

Uso: `python3 scripts/lugares/generar.py` (descarga las fuentes) o con
`--ciudades <cities.pbf> --regiones <admin1.json> --paises <es.json>` para usar copias locales.
La salida es determinista (orden estable, gzip con fecha 0).

Formato de `lugares.tsv.gz`: `nombre`, `latitud`, `longitud`, `país ISO 3166-1
alfa-2`, `región` y `habitantes` (redondeados a dos cifras), separados por tabuladores. Formato de `paises-es.tsv`:
`ISO2` y nombre en español. Atribución en `docs/terceros.md`.

Se descartan los barrios (`PPLX`) y los lugares abandonados, destruidos o
históricos (`PPLQ`, `PPLW`, `PPLH`).
