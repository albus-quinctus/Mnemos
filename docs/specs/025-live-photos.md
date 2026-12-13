# 025 · Live Photos y fotos con movimiento

- Estado: en curso
- Fase: F2 (0.5 beta)

## Qué y por qué
Muchas de mis fotos de móvil llevan unos segundos de movimiento: las Live
Photos del iPhone (una foto y un vídeo corto aparte) y las fotos con
movimiento de Google Pixel y Samsung (el vídeo va dentro del mismo JPEG). Hoy
MNEMOS enseña la foto y, en el caso del iPhone, además un vídeo suelto de
3 s que ensucia la cuadrícula. Quiero verlas como **una sola foto** que se
mueve cuando lo pido, como en Google Fotos, sin perder ni el vídeo ni la
foto.

Nada de esto toca los originales (regla 1 de CLAUDE.md): emparejar es solo
base de datos, y el clip incrustado se lee del JPEG sin crear archivos en la
biblioteca.

## Qué formatos hay

| Origen | Cómo llega | Ejemplo |
|---|---|---|
| iPhone (Live Photo), copiado del teléfono | foto + vídeo aparte, mismo nombre | `IMG_1234.HEIC` + `IMG_1234.MOV` |
| iPhone, desde Google Takeout | foto + vídeo aparte, mismo nombre | `IMG_1234.HEIC` + `IMG_1234.MP4` |
| Pixel (Motion Photo), del teléfono | vídeo dentro del JPEG | `PXL_20230205_164128403.MP.jpg` |
| Pixel, desde Google Takeout | el JPEG y además un `.MP` aparte (MP4 sin extensión conocida) | `PXL_….MP.jpg` + `PXL_….MP` |
| Pixel antiguos (MicroVideo) | vídeo dentro del JPEG | `MVIMG_20190312_123456.jpg` |
| Samsung (foto en movimiento) | vídeo dentro del JPEG o del HEIC | `20230101_120000.jpg` |

Referencias: el formato abierto *Motion Photo 1.0* de Android
(<https://developer.android.com/media/platform/motion-photo-format>), el
remolque SEF de Samsung y el identificador de contenido de Apple. No se copia
código de otros proyectos.

## Comportamiento

### Dos tipos de foto con movimiento
- **Incrustada**: el vídeo está al final del propio archivo de la foto (Pixel,
  Samsung). MNEMOS guarda dónde empieza y cuánto ocupa, y lo sirve desde ahí.
- **Emparejada** (Live Photo): la foto y su vídeo son dos archivos de la
  biblioteca. El vídeo se queda en la biblioteca como siempre, pero deja de
  salir solo: va **con su foto**.

Si una foto tiene las dos cosas (el `.MP.jpg` de Takeout con su `.MP`), se
emparejan igual: para reproducir se usa el clip incrustado, que ya está en el
mismo archivo, y al exportar se copia el archivo `.MP` emparejado.

### Detectar el clip incrustado
Se hace al importar (el archivo ya se está leyendo), con `mnemos index` y una
vez, en segundo plano, al abrir una biblioteca con fotos sin examinar (las de
antes de esta spec). Solo se miran JPEG y HEIC. Cada foto se examina una sola
vez (`live_auto_at`), como en las pilas.

En este orden:
1. **XMP de Motion Photo 1.0**: `Camera:MotionPhoto = 1` y en
   `Container:Directory` un elemento con `Item:Semantic = MotionPhoto` y su
   `Item:Length`. El vídeo son los últimos `Length` bytes del archivo. Se lee
   también `Camera:MotionPhotoPresentationTimestampUs` (el instante del vídeo
   que coincide con la foto), si está.
2. **XMP antiguo (MicroVideo)**: `MicroVideo = 1` y `MicroVideoOffset` (bytes
   desde el final), con prefijo `Camera:` o `GCamera:`. El formato nuevo dice
   que se ignore, pero los `MVIMG_` de 2018–2020 solo traen esto.
3. **HEIC**: una caja `mpvd` al nivel superior, la última del archivo; el
   vídeo es su contenido.
4. **Remolque de Samsung (SEF)**: el archivo acaba en `SEFT`; su directorio
   tiene una entrada `MotionPhoto_Data` con la posición del vídeo.

Un clip solo vale si en su posición hay un contenedor ISO (`ftyp` en los bytes
4 a 8), cabe en el archivo y ocupa al menos 1 KB. Si no (por ejemplo, la marca
del XMP se quedó después de que una app quitara el vídeo), la foto queda como
foto normal. Nunca se pide al motor web que reproduzca nada para decidir.

### Emparejar foto y vídeo (Live Photos)
Al importar, con `mnemos index` y en la misma pasada de segundo plano. Las
reglas, en este orden:
1. **Identificador de Apple**: la foto trae `ContentIdentifier` en las notas
   del fabricante de Apple (EXIF) y el vídeo trae
   `com.apple.quicktime.content.identifier` en sus metadatos, y son iguales.
   Vale en cualquier carpeta de `Originales/`.
2. **Nombre y hora**: misma carpeta de `Originales/`, mismo nombre sin
   extensión sin distinguir mayúsculas (`IMG_1234.HEIC` con `IMG_1234.MOV`),
   o el nombre de la foto sin la última extensión igual al nombre entero del
   vídeo (`PXL_x.MP.jpg` con `PXL_x.MP`). Además, si los dos tienen fecha de
   captura, con 3 s o menos de diferencia, y el vídeo dura 10 s o menos (si se
   sabe su duración). Así un `IMG_0001.MOV` de un minuto no se pega a un
   `IMG_0001.JPG` de otro día.

Nunca se emparejan:
- una foto con dos vídeos (se queda con el primero que cumpla, el de la
  regla 1 si lo hay);
- archivos con ` (1)` de `free_name` (spec 001) con el que no lo tiene: se
  prefiere no emparejar a emparejar mal;
- uno archivado con uno sin archivar, ni nada de la Papelera;
- fotos o vídeos que el usuario separó (`live_manual`).

Un vídeo importado más tarde se empareja con su foto si cumple una regla, y al
revés.

### Formato `.MP`
Los `.MP` de Takeout son MP4. Se importan como vídeo si llevan `ftyp` en los
bytes 4 a 8; si no, se saltan como hoy. Así no se pierden aunque no tengan
pareja.

### Dónde sale el vídeo emparejado
- En **ninguna vista**: ni Fotos, Archivo, Papelera, Favoritos, álbumes,
  etiquetas, Explorar (tampoco en «Vídeos»), recuerdos ni la búsqueda. Solo
  sale su foto. Los recuentos y la barra de meses no lo cuentan.
- **Duplicados** (spec 010) sigue comparando archivo a archivo; una copia que
  es el vídeo de una Live Photo lleva la marca «Vídeo de una Live Photo».

### Cuadrícula
- Una foto con movimiento lleva una insignia pequeña (icono de movimiento,
  sin texto). Si además está en una pila (spec 023), la de la pila manda en la
  esquina y la de movimiento va al lado.
- No se reproduce nada en la cuadrícula.

### Visor
- Botón **Movimiento** (icono) en la barra superior de una foto con
  movimiento. Pulsarlo reproduce el clip una vez, sin sonido por defecto, en
  el sitio de la foto, y vuelve a la foto al acabar. Mantener pulsado el ratón
  sobre la foto lo reproduce mientras se mantiene. Tecla `Espacio`.
- Si hay instante de la foto (`MotionPhotoPresentationTimestampUs`), al
  acabar el clip se vuelve a la foto, no al último fotograma.
- Si el motor web no puede reproducir el clip (ver spec 019 en Sway), el
  botón enseña «No se puede reproducir» y ofrece **Abrir con otra
  aplicación**: el clip se escribe en la carpeta temporal del sistema (nunca en
  la biblioteca) y se abre con la aplicación del sistema.
- Detalles: una línea «Foto con movimiento · 1,5 s» (incrustada) o
  «Live Photo · IMG_1234.MOV · 2,8 s» (emparejada), y **Separar** en el menú
  de esa línea.

### Separar
- **Emparejada**: el vídeo vuelve a ser un vídeo suelto en la cuadrícula. Las
  dos filas quedan con `live_manual = 1` y no se vuelven a emparejar solas.
- **Incrustada**: la foto deja de enseñarse con movimiento
  (`live_manual = 1`); el archivo no cambia.
- Con aviso y «Deshacer».

### Acciones
El vídeo emparejado **acompaña a su foto** en lo que la cambia de sitio:

| Acción | Qué pasa con el vídeo emparejado |
|---|---|
| Archivar / desarchivar | Igual que la foto |
| Enviar a la Papelera / restaurar | Igual que la foto; deshacer también |
| Eliminar para siempre (y vaciado de 30 días) | Se borra con la foto: la confirmación cuenta los dos archivos |
| Favorita, álbum, etiqueta | Solo la foto (el vídeo no se ve en ninguna vista) |
| Exportar (spec 008 y 017) | Ver abajo |
| Pila (spec 023) | El vídeo no entra en la pila; sigue a su foto |
| Editar, fecha a mano, Copiar, Descargar | Solo la foto |

### Exportar
- El menú de exportar (una foto, spec 008, y varias, spec 017) gana la
  casilla **Incluir el movimiento**, marcada por defecto y recordada mientras
  la app está abierta. Solo sale si alguna foto a exportar tiene movimiento.
- Marcada: la foto se exporta como siempre y, junto a ella, el vídeo:
  - emparejada: el archivo del vídeo, con su nombre;
  - incrustada: el clip como archivo nuevo `<nombre de la foto>.mp4` (o
    `.mov` si su contenedor es QuickTime), en la carpeta de destino.
- Desmarcada: solo la foto. Una foto incrustada se exporta tal cual (con el
  clip dentro, porque es el original); con edición (spec 009) sale sin clip,
  como cualquier foto editada.

### Explorar
- Colección nueva **Con movimiento**: las fotos con movimiento (incrustadas y
  emparejadas), por fecha.

## Datos

### Migración 0020
```sql
-- Live Photos y fotos con movimiento (spec 025). Solo cambia la base de
-- datos: ningún archivo se mueve, se renombra ni se escribe.

-- En la fila de un vídeo: la foto con la que va. Las vistas lo esconden con
-- `live_photo_id IS NULL`.
ALTER TABLE photos ADD COLUMN live_photo_id INTEGER
    REFERENCES photos (id) ON DELETE SET NULL;
-- En la fila de una foto con el vídeo incrustado: dónde empieza (bytes desde
-- el principio del archivo) y cuánto ocupa.
ALTER TABLE photos ADD COLUMN motion_offset INTEGER;
ALTER TABLE photos ADD COLUMN motion_length INTEGER;
-- Instante del clip que coincide con la foto, en microsegundos. NULL: no se
-- sabe.
ALTER TABLE photos ADD COLUMN motion_frame_us INTEGER;
-- Identificador de contenido de Apple, en la foto y en el vídeo.
ALTER TABLE photos ADD COLUMN live_content_id TEXT;
-- Cuándo la miró la detección (segundos Unix). NULL: pendiente.
ALTER TABLE photos ADD COLUMN live_auto_at INTEGER;
-- 1 si el usuario separó la foto de su movimiento: no se vuelve a unir sola.
ALTER TABLE photos ADD COLUMN live_manual INTEGER NOT NULL DEFAULT 0
    CHECK (live_manual IN (0, 1));

CREATE INDEX photos_live ON photos (live_photo_id)
    WHERE live_photo_id IS NOT NULL;
CREATE INDEX photos_live_content ON photos (live_content_id)
    WHERE live_content_id IS NOT NULL;
```
- Se añade al final de la lista de `crates/mnemos-core/src/db.rs`.
- Las bibliotecas que ya existen quedan con todo pendiente
  (`live_auto_at IS NULL`) y se examinan la primera vez que se abren o con
  `mnemos index`.
- Los vídeos ya importados no tienen `live_content_id`: la pasada pendiente
  lo lee de los vídeos de 10 s o menos.

### Lectura (`crates/mnemos-imaging/src/motion.rs`)
- `motion_clip(path) -> Option<MotionClip { offset, length, frame_us, mime }>`
  con las cuatro reglas de detección y la comprobación de `ftyp`. Lee el XMP
  de la cabecera (reusa el lector de la spec 024), los últimos bytes y, si
  hace falta, el directorio SEF; nunca el archivo entero.
- `video_info_at(path, offset, length)`: los datos de la spec 019 (duración,
  medidas, giro, códecs) de un clip incrustado, leyendo solo su `moov`.
- `apple_content_id(path)`: de las notas del fabricante de Apple en fotos JPEG
  y HEIC, y de las claves `mdta` en MOV y MP4.
- `mp` pasa a la lista de contenedores ISO de `video.rs`, solo si el archivo
  lleva `ftyp`.

### Núcleo (`crates/mnemos-core/src/live.rs`)
- `live_pending()`: detecta clips y empareja las filas con
  `live_auto_at IS NULL`, buscando pareja también entre las ya examinadas, y
  marca `live_auto_at`. Lo llaman la importación (al final, en una
  transacción, antes de la agrupación de pilas), `index()` y la app al abrir
  la biblioteca si quedan pendientes. Por lotes, para poder parar si se
  desconecta el disco.
- `unlink_live(photo_id) -> Undo` y `restore_live(Undo)`.
- `Filter` gana `live_photo_id IS NULL` en todas las vistas y la búsqueda
  (en `covers()` y `cards()` de `timeline.rs`, en las colecciones y en los
  recuentos). `GridPhoto` gana `live: Option<LiveBadge { kind, video_id }>`
  (`kind`: `"incrustada"` o `"emparejada"`).
- `resolver` (spec 023) gana el compañero: archivar, desarchivar, papelera,
  restaurar y eliminar para siempre añaden los vídeos emparejados de las fotos
  que tocan, después de expandir las pilas. Favoritos, álbumes y etiquetas no.
- Exportar recibe `incluir_movimiento`; el clip incrustado se copia por
  trozos del original al destino con el mismo `copy` seguro de la spec 008.
- `Collection::Motion` (`"movimiento"`).
- Rendimiento: con 10 000 fotos, la primera página y los meses de cada vista
  siguen por debajo de 100 ms, y `live_pending` sobre una biblioteca de
  10 000 fotos ya examinadas por las pilas tarda menos de 2 s sin contar la
  lectura del disco. Medidas en `docs/rendimiento.md`.

### Tauri
- Protocolo `mnemos://localhost/movimiento/<id>`: los bytes del clip
  incrustado, con `Range` (206) y CORS como los vídeos de la spec 019; el
  vídeo emparejado se sigue pidiendo por `video/<id>`.
- Comandos `separar_movimiento`, `deshacer_movimiento`, `datos_movimiento`
  (duración y códecs para Detalles) y `abrir_movimiento_fuera`; las acciones
  por lotes no cambian de firma (el compañero lo añade el núcleo);
  `exportar` y `exportar_varias` ganan `incluir_movimiento`.
- Pasada pendiente al abrir la biblioteca, en segundo plano, antes de la de
  pilas (el mismo orden que al importar); al acabar avisa con el evento
  `movimiento`.

## Casos límite
- **Disco desconectado** durante la detección o el emparejado: lo no hecho se
  queda con `live_auto_at IS NULL` y se retoma. Durante una acción: todo en
  una transacción. Durante la reproducción: el visor enseña el error de
  siempre.
- **Clip incrustado roto o truncado** (descarga a medias, app que quitó el
  vídeo y dejó el XMP): no pasa la comprobación de `ftyp` y tamaño; la foto
  queda normal.
- **Foto editada** (spec 009): el visor reproduce el clip sin la edición (el
  clip es del original) y vuelve a la foto editada.
- **Vídeo emparejado que falta en el disco**: la foto sale normal con su
  insignia; al reproducir, «No se encuentra el vídeo».
- **Una de las dos se borra sola** (desde Duplicados, que actúa archivo a
  archivo): si se borra el vídeo, la foto deja de tener compañero; si se borra
  la foto, `ON DELETE SET NULL` deja el vídeo suelto y vuelve a salir en la
  cuadrícula, con `live_manual = 1`.
- **Pareja repartida** entre dos meses (`Originales/2023/01` y `/02`, una foto
  a las 23:59:59): la regla 2 no la junta; la regla 1 sí si hay
  identificador.
- **Fechas a mano** (spec 011) en la foto: no cambian el emparejado ya hecho.
- **Archivos enormes**: la detección lee como mucho el XMP de la cabecera
  (4 MB, spec 024) y los últimos 64 KB.
- **Rutas con caracteres especiales** en Windows, macOS y Linux: los nombres
  se comparan como texto Unicode de la ruta relativa en UTF-8 (regla 2); la
  interfaz solo maneja ids.

## Criterios de aceptación
- [x] Un JPEG Motion Photo 1.0, un `MVIMG` con MicroVideo, un HEIC con `mpvd`
      y un JPEG de Samsung con remolque SEF dan su clip con la posición
      exacta; un JPEG con la marca pero sin vídeo no (pruebas en
      `mnemos-imaging` con archivos construidos en la prueba:
      `lee_un_motion_photo_de_pixel`, `lee_un_microvideo_antiguo`,
      `lee_la_caja_mpvd_de_un_heic`, `lee_el_remolque_sef_de_samsung` y
      `marca_sin_video_es_none` en `crates/mnemos-imaging/src/motion.rs`).
- [x] `IMG_1234.HEIC` + `IMG_1234.MOV`, `IMG_1234.JPG` + `IMG_1234.MP4` y
      `PXL_x.MP.jpg` + `PXL_x.MP` se emparejan; un vídeo de 60 s o con fecha
      lejana no; dos archivos con el mismo identificador de Apple en carpetas
      distintas sí (pruebas en el núcleo: `empareja_heic_con_mov_por_el_nombre`,
      `empareja_jpg_con_mp4_sin_distinguir_mayusculas`,
      `empareja_los_mp_de_pixel`, `no_empareja_un_video_largo_ni_fechas_lejanas`
      y `el_identificador_de_apple_empareja_en_cualquier_carpeta` en
      `crates/mnemos-core/src/live.rs`).
- [x] El vídeo emparejado no sale en ninguna vista ni recuento y sigue a su
      foto al archivar, tirar, restaurar y eliminar para siempre, con deshacer
      (pruebas en el núcleo: `el_video_emparejado_no_sale_en_ninguna_vista`,
      `archivar_y_desarchivar_se_llevan_el_video` y
      `papelera_y_restaurar_se_llevan_el_video_y_deshacer_tambien` en
      `crates/mnemos-core/src/live.rs`, y
      `eliminar_para_siempre_se_lleva_el_video_de_la_live_photo` y
      `el_vaciado_de_30_dias_se_lleva_el_video_de_la_live_photo` en
      `crates/mnemos-core/src/trash.rs`).
- [x] Separar y volver a examinar no vuelve a emparejar (prueba
      `separar_y_deshacer_una_live_photo` en `crates/mnemos-core/src/live.rs`).
- [x] El protocolo sirve el clip incrustado por trozos con `Range` (pruebas
      `sirve_el_trozo_del_clip_que_se_pide`, `el_clip_nunca_se_sale_de_su_ventana`
      y `un_clip_grande_sale_por_trozos_y_quicktime_con_su_tipo` en
      `apps/desktop/src-tauri/src/media.rs`).
- [x] Exportar con «Incluir el movimiento» deja la foto y su vídeo (o el clip
      como `.mp4`); sin la casilla, solo la foto (pruebas
      `exportar_una_live_photo_con_y_sin_su_video`,
      `exportar_una_foto_con_movimiento_saca_el_clip_aparte` y
      `exportar_varias_con_y_sin_el_movimiento` en
      `crates/mnemos-core/src/live.rs`).
- [x] Rendimiento con 10 000 fotos en `docs/rendimiento.md` (medida
      `rendimiento_movimiento`).
- [ ] Paulo aprueba las capturas del diseño antes de programar la interfaz.
- [x] Los originales no se modifican, mueven ni renombran al detectar,
      emparejar, separar, reproducir ni exportar (prueba automática
      `las_fotos_con_movimiento_no_tocan_los_originales` en
      `crates/mnemos-core/tests/originales_intactos.rs`).

## Fuera de alcance
- Reproducir el movimiento en la cuadrícula al pasar el ratón.
- Crear fotos con movimiento, quitar el vídeo de un archivo o cambiar el
  fotograma de la foto (escribiría en el original).
- Convertir el clip a otro formato o estabilizarlo (necesitaría ffmpeg).
- Filtro «Con movimiento» en el panel de filtros (spec 024): de momento, la
  colección de Explorar.
- Descargar y Copiar (spec 020) con el vídeo: solo la foto.
- Emparejar entre carpetas distintas sin identificador de Apple.

## Coordinación con otras specs
- **019 (vídeos)**: reproducción y «Abrir con otra aplicación». Si en Sway no
  se reproduce, el arreglo es de la 019 y esta spec lo hereda.
- **023 (pilas)**: el vídeo emparejado nunca entra en una pila y sigue a su
  foto. La agrupación automática ya salta los vídeos. `live_pending` va antes
  que la agrupación para que un `.MP` no cuente como vídeo suelto.
- **024 (filtros)**: «Tipo: vídeo» no enseña los vídeos emparejados (los
  esconde el mismo `Filter`).
- **026–028**: no tocan las mismas columnas. Las colecciones de Explorar
  ganan una tarjeta; si otra spec añade otra a la vez, el segundo PR ajusta el
  orden.
- **Migración**: 0020 reservada.

## Tareas (≤1 h cada una)
1. [ ] Capturas del diseño (insignia en la cuadrícula, botón Movimiento y
       reproducción en el visor, «No se puede reproducir», línea en Detalles
       con Separar, casilla de exportar, colección en Explorar), en claro y
       oscuro (`capturas/025-*.png`), para que Paulo las apruebe.
2. [x] `mnemos-imaging`: `motion.rs` con las cuatro reglas de detección y la
       comprobación del clip; `video_info_at`; pruebas con archivos
       construidos en la prueba. (Hecha en #194)
3. [x] `mnemos-imaging`: `apple_content_id` (notas de Apple en JPEG/HEIC,
       claves `mdta` en MOV/MP4) y `.mp` como contenedor ISO; pruebas.
       (Hecha en #195)
4. [x] `mnemos-core`: migración 0020, `live_pending` con la detección del
       clip, llamado desde la importación e `index()`; importar `.MP`;
       `GridPhoto.live`; pruebas. (Hecha en #204)
5. [x] `mnemos-core`: emparejado (reglas 1 y 2), `live_photo_id IS NULL` en
       todas las vistas, búsqueda, colecciones y recuentos, colección «Con
       movimiento»; `unlink_live` con deshacer; pruebas y medidas.
       (Hecha en #210)
6. [x] `mnemos-core`: el compañero en `resolver` (archivo, papelera,
       restaurar, eliminar para siempre, vaciado) y en exportar con
       `incluir_movimiento`; pruebas de cada fila de la tabla.
       (Hecha en #211)
7. [x] Tauri: protocolo `movimiento/<id>` con `Range`, comandos, pasada
       pendiente al abrir, `incluir_movimiento`; pruebas. (Hecha en #212)
8. [x] Interfaz: insignia en la cuadrícula, botón y reproducción en el visor
       (ratón y `Espacio`), «No se puede reproducir»; pruebas. (Hecha en #219:
       la cuadrícula se recarga con el evento `movimiento`.)
9. [x] Interfaz: línea en Detalles con Separar y deshacer, casilla en
       exportar, colección en Explorar; pruebas. (Hecha en #220: en la
       selección, la casilla sale si alguna foto cargada en la cuadrícula
       tiene movimiento.)
10. [x] `tests/originales_intactos.rs` y sección «Fotos con movimiento» en
        `docs/arquitectura.md`. (Motion Photo importado y Live Photo
        indexada: detectar, separar, archivar, Papelera y exportar con el
        movimiento no tocan ningún original)
11. [ ] Probarlo en la app real con el Takeout del disco (Paulo): `mnemos
        index` dice cuántas fotos con movimiento y Live Photos encontró.
