# Datos y componentes de terceros

## Lista de ciudades (GeoNames)
Los lugares sin conexión usan datos de [GeoNames](https://www.geonames.org/)
(ciudades con más de 1000 habitantes), con licencia
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), obtenidos a través
del paquete npm `cities.json` (1.1.67). Se han redondeado las coordenadas y
resuelto la región; el proceso está en `scripts/lugares/generar.py`.

## Nombres de países
Los nombres de países en español proceden del paquete npm
[`i18n-iso-countries`](https://github.com/michaelwittig/node-i18n-iso-countries)
(7.14.0), con licencia MIT.
