# Datos y componentes de terceros

## Lista de ciudades (GeoNames)
Los lugares sin conexión usan datos de [GeoNames](https://www.geonames.org/)
(ciudades con más de 1000 habitantes), con licencia
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), obtenidos a través
de los paquetes npm `all-the-cities` (3.1.0, ciudades) y `cities.json` (1.1.67,
nombres de regiones). Se han quitado los barrios y los lugares abandonados, y
redondeado las coordenadas y los habitantes; el proceso está en
`scripts/lugares/generar.py`.

## Nombres de países
Los nombres de países en español proceden del paquete npm
[`i18n-iso-countries`](https://github.com/michaelwittig/node-i18n-iso-countries)
(7.14.0), con licencia MIT.

## FFmpeg y x264 (versión de Windows)
- Qué: `ffmpeg.exe` reducido junto a `MNEMOS.exe` en el zip portátil, para las copias de visionado y las miniaturas de los vídeos que WebView2 no reproduce (spec 031, decisión 014).
- Origen: FFmpeg (https://github.com/FFmpeg/FFmpeg) y x264 (https://code.videolan.org/videolan/x264), fijados por commit en `empaquetado/ffmpeg-windows.sh`, sin cambios en su código.
- Licencia: GNU GPL 2 o posterior (FFmpeg con `--enable-gpl --enable-libx264`), compatible con la GPL-3.0-or-later de MNEMOS. El zip lleva en `AVISOS.txt` la versión, los commits y las opciones de compilación.
- Subir de versión: cambiar etiqueta y commit en el script; Dependabot no lo ve.
