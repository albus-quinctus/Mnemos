# Datos de lugares

`generar.py` rehace `crates/mnemos-core/data/lugares.tsv.gz` y
`crates/mnemos-core/data/paises-es.tsv`. No se ejecuta al compilar.

| Fuente | Versión | Licencia |
|---|---|---|
| paquete npm `cities.json` (derivado de GeoNames `cities1000`) | 1.1.67 | CC BY 4.0 |
| paquete npm `i18n-iso-countries` (`langs/es.json`) | 7.14.0 | MIT |

Uso: `python3 scripts/lugares/generar.py` (descarga las fuentes) o con
`--ciudades <directorio> --paises <es.json>` para usar copias locales.
La salida es determinista (orden estable, gzip con fecha 0).

Formato de `lugares.tsv.gz`: `nombre`, `latitud`, `longitud`, `país ISO 3166-1
alfa-2` y `región`, separados por tabuladores. Formato de `paises-es.tsv`:
`ISO2` y nombre en español. Atribución en `docs/terceros.md`.
