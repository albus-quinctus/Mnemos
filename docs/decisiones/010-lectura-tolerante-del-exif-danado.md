# 010 · Lectura tolerante del EXIF dañado

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
Todos los lectores de EXIF de `crates/mnemos-imaging` hacen lo mismo: `exif::Reader::new().read_from_container(r).ok()?`. Cualquier error de `kamadak-exif` (0.6.2 en `Cargo.lock`) devuelve `None` y se pierde el EXIF entero, también lo que ya se había leído bien. Son seis:

- `orientation_from_container` (`lib.rs`), `capture_time_from_container` (`capture.rs`) y `camera_info_from_container` (`camera.rs`): orientación, fecha de captura, cámara, objetivo y GPS al indexar.
- `tiff_packet` (`xmp.rs`, etiqueta 700 de los TIFF) y el identificador de Live Photo de `apple.rs`.
- `copied_exif` (`copy.rs`): el EXIF que lleva la copia de «Guardar como copia».

El fixture `tests/fixtures/exif-roto.jpg` tiene un IFD0 que anuncia tres entradas y solo trae una (`Orientation = 6`) y media. Hoy sale sin orientación, fecha ni cámara (`el_exif_roto_se_ignora_sin_romper_nada`), y la foto se ve tumbada. La orientación se guarda al indexar (`index.rs`, `unwrap_or(1)`) y solo se vuelve a leer si es `NULL`, así que una foto ya indexada con un EXIF así se queda con 1 aunque cambie el lector.

**Qué se recuperaría.** Con un programa aparte (no subido) sobre los fixtures, `Reader::continue_on_error(true)` devuelve `Error::PartialResult`. `distill_partial_result` saca de él el `Exif` con lo leído antes del corte y la lista de errores:

| Fixture | Hoy | Con `continue_on_error` |
|---|---|---|
| `exif-roto.jpg` | error `Truncated IFD`, nada | `Orientation = 6` y un error recuperable (`Truncated IFD`) |
| `orientacion-6.jpg`, `fecha-exif.jpg` | bien | igual, sin errores |

El analizador de `kamadak-exif` (`tiff.rs`) sigue con la entrada siguiente si una falla (valor fuera del bloque, puntero a un IFD roto). Si el IFD se corta, se queda con las entradas completas que ya leyó. Las comprobaciones de límites son las mismas: no lee fuera del segmento. Un contenedor ilegible (sin cabecera TIFF, JPEG cortado antes del APP1) sigue dando un error duro. En este fixture la fecha no se recuperaría de ningún modo: el puntero al ExifIFD está en la entrada cortada.

Condiciones: el original solo se abre para leer (regla 1). Sin `unsafe` (regla 5; `unsafe_code = "forbid"`). Sin dependencias nuevas.

## Decisión
Se propone **(a) conservar las etiquetas leídas antes del error** con la API que ya trae `kamadak-exif` 0.6.2:

- Una función `read_exif(reader) -> Option<exif::Exif>` en `mnemos-imaging` que activa `continue_on_error(true)` y acepta el `PartialResult` (`distill_partial_result`, descartando la lista de errores). La usan la orientación, la fecha, la cámara, el XMP de TIFF y el identificador de Apple.
- `copied_exif` sigue siendo estricto: a una copia nueva no se le pasa un EXIF a medias (hoy sale sin EXIF, y así sigue).
- Las validaciones de siempre filtran los valores: orientación de 1 a 8, fechas vacías, imposibles o anteriores a 1900 fuera (spec 004), y las de cámara y GPS.
- Las fotos ya indexadas: una pasada única que relea la orientación, la fecha y la cámara de las que tienen un EXIF que falló. Cómo se marcan sin migración nueva lo decide la spec.

## Alternativas consideradas
- **(b) Un analizador propio mínimo**, solo para la orientación y la fecha: recorrer el IFD0 y el ExifIFD a mano y quedarse con lo que esté entero. `raw.rs` ya tiene uno para los RAW (`tiff_scan`, que salta los IFD rotos) y se podría ampliar a los JPEG. Sin `unsafe`, pero es más código de lectura de binario que mantener y probar con archivos hostiles. Duplica lo que `kamadak-exif` ya hace, y la cámara y el GPS seguirían perdiéndose. Se descarta mientras (a) funcione. Es la salida si un caso real no lo cubre `continue_on_error`.
- **(c) Dejarlo así.** Es seguro y sencillo: un EXIF dañado no rompe nada. Pero la foto se ve tumbada y sin fecha cuando la información estaba en el archivo. Aceptable solo si los EXIF dañados resultan rarísimos en bibliotecas reales.

## Consecuencias
- Un EXIF cortado deja de borrar lo que sí se leyó: en el fixture, la foto sale en vertical.
- Ni dependencias nuevas ni `unsafe`, y el original solo se lee.
- Riesgo: un valor que queda dentro de los límites pero está mal se toma por bueno. Es el mismo riesgo que hoy con un EXIF dañado sin cortar, y las validaciones lo acotan.
- Si una actualización de `kamadak-exif` cambia esta API, la función única es el único sitio que tocar.
- Siguiente paso (otra tarea): la función y su uso, cambiar `el_exif_roto_se_ignora_sin_romper_nada` y la nota del README de fixtures (ahora la orientación 6 se conserva, sin fecha ni cámara), una prueba en `mnemos-core` de que la foto se indexa con orientación 6, y la pasada para las ya indexadas.
