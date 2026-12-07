# Arquitectura

> Borrador. Las decisiones firmes se registran en `docs/decisiones/`.

## Capas
| Capa | Ubicación | Responsabilidad |
|---|---|---|
| Interfaz | `apps/desktop/src` (Svelte 5) | Cuadrícula, visor, álbumes, editor |
| Puente | `apps/desktop/src-tauri` | Comandos Tauri, permisos mínimos |
| Núcleo | `crates/mnemos-core` | Biblioteca, base de datos, indexado, búsqueda |
| Imagen | `crates/mnemos-imaging` | Miniaturas, EXIF, aplicación de recetas de edición |
| CLI | `crates/mnemos-cli` | Reindexar, verificar integridad, exportar |

## Formato de la biblioteca en el disco
```
DISCO/
├── MNEMOS-windows.exe, MNEMOS-macos.app, MNEMOS-linux.AppImage
└── Biblioteca/
    ├── Originales/AAAA/MM/...        (nunca se modifican)
    └── .mnemos/
        ├── mnemos.db                 (SQLite, rutas relativas)
        ├── miniaturas/v1/<ab>/       (<huella>.jpg y, editadas, <huella>-e<versión>.jpg)
        ├── ediciones/<ab>/           (<huella>.json: receta con versiones)
        ├── copias/
        └── tmp/                      (copias a medias durante la importación)
```

## Reglas
- Solo rutas relativas a `Biblioteca/`.
- Edición no destructiva: la imagen editada se genera a partir del original y la receta.
- Sistema de archivos del disco: exFAT (spec 005; guía en `docs/guias/pasar-el-disco-a-exfat.md`).

## Edición no destructiva (spec 009)
- **Receta:** una por contenido, en `.mnemos/ediciones/<2 primeros>/<huella>.json`. Guarda todas las versiones (giro, volteo y recorte en fracciones) y cuál se ve (`current`; `null` es el original). Se escribe en `.mnemos/tmp/` y se mueve a su sitio, así que un corte deja la anterior. La receta en disco manda: `photos.edit_version` es solo una caché que el indexado recalcula, por eso una biblioteca copiada o con la base borrada conserva sus ediciones.
- **Orden de la geometría:** orientación EXIF, giro (horario), volteo horizontal y recorte (fracciones de la imagen ya girada y volteada). `mnemos-imaging::recipe` lo aplica igual a la miniatura, al visor y a las copias. Exportar (spec 008) aún saca la foto sin editar.
- **Dónde se ve:** la cola de miniaturas genera la editada (`-e<versión>`); el protocolo `mnemos://foto/<id>` aplica la receta en memoria (ETag con la versión) y `mnemos://original/<id>` da la foto sin editar para el editor. La cuadrícula recibe `edit_version` y el tamaño editado de cada foto.
- **Interfaz:** estado puro del editor en `lib/editor/editor.ts`, editor en `lib/editor/Editor.svelte` y sección «Ediciones» en el panel de detalles del visor.
- **Guardar como copia:** único caso en que se escribe en `Originales/`, y siempre un archivo nuevo `nombre (N).ext` junto al original; nunca se sobrescribe ni se borra nada.
- **Prueba de punta a punta:** `crates/mnemos-core/tests/ediciones_originales_intactos.rs` comprueba huella BLAKE3 y fecha de modificación de cada original tras editar, cambiar de versión, volver al original, copiar, generar miniaturas y reindexar, y que las ediciones sobreviven a mover la biblioteca.

## Papelera (spec 015)
- **Enviar a la Papelera** solo pone la fecha en `photos.trashed_at`; el archivo no se mueve. Restaurar la quita. Todas las vistas, la búsqueda, la selección, Duplicados, álbumes y etiquetas filtran `trashed_at IS NULL`; la vista Papelera (`View::Trash`) ordena por la fecha de envío.
- **Eliminar para siempre** es la única excepción a la regla 1. Solo `trash::delete_original` borra originales, y solo los llama `delete_permanently`, a mano (diálogo de confirmación con el foco en Cancelar) o desde el vaciado automático. Salvaguardas: la foto tiene que estar en la Papelera; archivo normal dentro de la biblioteca, sin seguir enlaces; tamaño y fecha iguales a los de la base; si `Originales/` deja de estar (disco desconectado), se para. Después se borran la fila, su búsqueda, sus álbumes y etiquetas, y la receta y las miniaturas si ninguna otra foto comparte la huella.
- **Vaciado automático:** al abrir la biblioteca y cada hora se elimina lo que lleva 30 días o más. La última apertura se guarda en `library_meta` y nunca retrocede; si el reloj va más de 60 días por delante, no se borra nada hasta que el usuario lo confirme.
- **Segundo plano:** los comandos Tauri que borran usan su propia conexión, uno a la vez, y avisan con eventos `papelera`. Interfaz en `lib/papelera/`.
- **Pruebas:** `tests/solo_la_papelera_borra.rs` falla si otro código del núcleo borra o mueve archivos, y `tests/originales_intactos.rs` comprueba que enviar y restaurar no tocan nada y que eliminar o vaciar borra solo los originales de la Papelera.

## Etiquetas (spec 016)
- **Datos:** `tags(id, name UNIQUE COLLATE NOCASE)` y `photo_tags(photo_id, tag_id)`; la migración 0013 añade el índice por etiqueta. Las etiquetas solo viven en `.mnemos/mnemos.db`: nunca se escriben en los archivos de imagen.
- **Búsqueda:** la columna `tags` de `photo_search` guarda los nombres de las etiquetas de cada foto. Cada cambio (poner, quitar, renombrar, unir, borrar) la rehace para las fotos afectadas dentro de la misma transacción (`refresh_search`).
- **Núcleo:** `tags.rs`. Poner y quitar a varias fotos devuelven las que cambian, para «Deshacer». `View::Tag(id)` (`{"etiqueta": id}`) incluye las archivadas y deja fuera la Papelera. «Guardar como copia» copia las etiquetas (`copy_tags`).
- **Interfaz:** `lib/etiquetas/`: pantalla Etiquetas, cabecera de una etiqueta, «Etiquetar» en la barra de selección y la sección del panel Detalles del visor (tecla `T`).
- **Pruebas:** `tests/originales_intactos.rs` comprueba que ninguna acción de etiquetas toca los originales y que borrar una etiqueta no quita fotos.

## Vídeos (spec 019)
- **Datos:** los vídeos viven en `photos` como las fotos, con `media_kind = 'video'` y `duration_ms` (migración 0015). Favoritos, archivo, álbumes, etiquetas, papelera, duplicados y búsqueda no distinguen. El giro del vídeo se guarda como la orientación EXIF equivalente (90° = 6, 180° = 3, 270° = 8) con el ancho y el alto sin girar, así la cuadrícula lo trata igual que una foto de móvil.
- **Lector:** `mnemos_imaging::video_info` lee solo `moov` de los contenedores ISO (MP4, M4V, MOV, 3GP) en Rust puro: duración, tamaño, giro, fecha (`com.apple.quicktime.creationdate` o `mvhd`), fps, códecs, marca, modelo y ubicación. WebM, MKV, AVI, MTS y WMV se importan sin esos datos. La fecha del contenedor es la fuente `video`, con el peso del EXIF.
- **Reproducir:** `mnemos://localhost/video/<id>` sirve el original por trozos de 4 MB (`Range`, 206) con `Access-Control-Allow-Origin: *`; la CSP permite `media-src mnemos:`. El visor usa el `<video>` del motor web: lo que el sistema no sabe descodificar no se reproduce, y se ofrece «Abrir con otra aplicación» (`xdg-open`, `open` o `start`). La AppImage lleva GStreamer con `gst-libav` (`bundleMediaFramework`) y el CI de `portatil.yml` comprueba que está.
- **Miniaturas:** las saca la interfaz (`lib/miniaturas-video/generador.ts`: `<video>` oculto, segundo 1, `<canvas>` de 360 px, JPEG) y el núcleo las guarda con `save_video_thumbnail` en la misma carpeta que las de las fotos. La cola del núcleo se salta los vídeos. Un fallo no se anota: se reintenta en la siguiente sesión, que puede ser en otro equipo con otros códecs. La CLI no hace miniaturas de vídeo.
- **Exportar:** solo en tamaño original, copiado por trozos y verificado con BLAKE3; el reducido da `VideoNotReducible`.
- **Pruebas:** `crates/mnemos-imaging/src/video.rs` con `tests/fixtures/video-*.{mp4,mov}`, importación en `import.rs`, protocolo en `src-tauri/src/media.rs` y `tests/originales_intactos.rs` (importar, miniatura, organizar y exportar vídeos no toca sus originales).

## Explorar (spec 021, fase A)
- **Sin datos nuevos:** Explorar no tiene tablas ni migración. Todo sale de `photos`, `tags` y `photo_tags` con consultas de solo lectura, y nada se guarda.
- **Colecciones:** `collections.rs` define `Collection` (`videos`, `capturas`, `panoramicas`, `editadas`, `raw`, `recientes`) y su filtro SQL. `View::Collection` (`{"coleccion": …}`) usa ese filtro, así meses, páginas, selección y «Seleccionar todo» funcionan igual que en cualquier vista. Las capturas se reconocen por el nombre del archivo (`SCREENSHOT_PATTERNS`, una sola lista), las panorámicas por una proporción de 2:1 o más, las editadas por `edit_version` y los RAW por `mnemos_imaging::RAW_EXTENSIONS`. «Añadidas recientemente» ordena por `imported_at`, y entonces `GridPhoto::date` es la fecha de importación, como en la Papelera.
- **Recuerdos:** `View::Range { desde, hasta }` (`{"rango": …}`) enseña las fotos con `taken_at` en `[desde, hasta)`; las que no tienen fecha de captura no entran. `explore(hoy)` calcula en SQLite, en hora local, la semana de hoy (±3 días) en cada año anterior, con portada favorita si la hay.
- **Fuera siempre:** archivadas y Papelera no cuentan en ninguna colección ni recuerdo.
- **Puente e interfaz:** el comando `explorar` (`src-tauri/src/explorar.rs`) llama a `explore` con la hora del equipo. La pantalla vive en `lib/explorar/`; abrir una tarjeta guarda la vista en `navegacion.explorar` y reutiliza la cuadrícula. Se recalcula al entrar y tras cada cambio de la biblioteca.
- **Pruebas:** `collections.rs` y `explore.rs` (fin de año, 29 de febrero, zonas horarias), `tests/rendimiento_explorar.rs` (menos de 100 ms con 10 000 fotos) y `tests/originales_intactos.rs` (Explorar, sus colecciones y recuerdos no tocan los originales).

## Filtros y estrellas (spec 024)
- **Sin estrellas (2026-12-06):** Paulo decidió quitar la valoración con estrellas, en la interfaz y en el núcleo. Ya no existen `set_rating`, `restore_ratings`, `PreviousRating`, el campo `rating` ni el filtro de valoración mínima, y XMP y EXIF no se leen para eso. Favoritos se mantiene. Las columnas `rating` y `rating_source` y el índice `photos_rating` de la migración 0019 se quedan en la base sin usar: no se crea otra migración para borrarlas.
- **Datos:** la migración 0019 añade a `photos` `camera`, `lens` y `metadata_at` (más `rating` y `rating_source`, sin usar), con los índices de cámara y de fotos pendientes de leer. Lo leído solo vive en `.mnemos/mnemos.db`: nunca se escribe en los archivos.
- **Lectura:** `mnemos_imaging::xmp` lee descripción y palabras clave del XMP incrustado o de un `.xmp` suelto con `quick-xml`, sin resolver DTD ni entidades propias y con un límite de tamaño (`XMP_MAX_BYTES`, 4 MiB). `metadata.rs` lo lee una sola vez por foto (`metadata_at`); al importar, el `.xmp` junto al origen gana al incrustado y no se copia a la biblioteca. Reindexar rellena las fotos antiguas (`read_pending_metadata`). En la descripción gana la de Takeout.
- **Filtros:** `filters.rs` define `SearchFilters` (tipo, cámara, objetivo, fechas, favoritas, álbum y etiqueta) como condiciones SQL con parámetros dentro de la búsqueda, así meses, páginas y «Seleccionar todo» los respetan. `filter_options` da las cámaras, objetivos, álbumes y etiquetas del panel. Sin índices nuevos.
- **Nunca se escribe XMP (regla 1):** ni se modifica un original ni se crea un `.xmp`. Pruebas: `metadata.rs` (importar con `.xmp`, reindexar una sola vez), `filters.rs` y `tests/originales_intactos.rs` (leer XMP y filtrar dejan intactos los originales y no crean ningún `.xmp`).

## Cimientos de conservación (spec 022)
- **Hora local:** la migración 0016 añade `taken_local` (hora de pared de la captura en segundos, leída como si fuera UTC) y `taken_offset` (desfase en minutos, o `NULL`). La cuadrícula, los días, los meses y la búsqueda por fecha agrupan con `strftime(..., 'unixepoch')` sin `'localtime'`, así una foto sale el mismo día con cualquier zona del equipo. `mnemos index` afina las fotos antiguas (`taken_local_pending`).
- **Copias:** `backups.rs` guarda en `.mnemos/copias/` una copia diaria al abrir (`daily_backup`, que llaman la CLI y la aplicación), otra antes de migrar (`mnemos-…-antes-vN.db`) y otra antes de restaurar. Cada una se escribe en `.mnemos/tmp/`, se comprueba con `PRAGMA quick_check` y se pone en su sitio con `rename`. La retención cuenta por nombre, no por fecha del archivo: 7 diarias, 3 de antes de migrar y 3 de antes de restaurar (`prune_backups`, que solo mira archivos con nombre de copia dentro de `copias/`).
- **Base dañada:** `db::open` ejecuta `quick_check` antes de migrar o escribir; si falla devuelve `Error::DatabaseDamaged` y la CLI sale con el código 3.
- **Restaurar:** `restore_backup` trabaja con una copia puesta en `tmp/`. Con la base sana guarda antes una copia «antes de restaurar» y vuelca la elegida con la API `restore` de SQLite. Con la base dañada la guarda tal cual como `mnemos-…-danada.db` (con sus `-journal`, `-wal` y `-shm`) y pone la copia con un `rename`. Después abre la base y aplica las migraciones que falten. No toca los originales.
- **Comprobar:** la migración 0017 añade `verified_at` y `verify_problem` (`danada` o `falta`). Va al final de `MIGRATIONS` porque las migraciones se aplican por posición, no por número: la 0017 se fusionó después de la 0018 y la 0019. `verify` recalcula la huella BLAKE3 de cada original, se puede cancelar y retomar con la vuelta guardada en `.mnemos/comprobacion.json`, y devuelve tres listas: dañados, que faltan y que sobran (archivos de `Originales/` fuera de la base, solo en una vuelta completa). Solo lee: no borra, mueve ni repara nada.
- **Pruebas:** `backups.rs` (nombres, retención, copias a medias, restaurar sana y dañada), `db.rs` (base dañada al abrir), `verify.rs`, `tests/rendimiento_comprobar.rs` y `tests/originales_intactos.rs` (comprobar, y copiar, restaurar y reabrir dejan intactos los originales y, en `.mnemos/`, todo salvo la base, `copias/` y `tmp/`).

## Pilas (spec 023)
- **Datos:** la migración 0018 crea `stacks(id, cover_id, kind, created_at)` (`raw_jpeg`, `editada`, `rafaga`, `manual`) y añade a `photos` `stack_id`, `stack_hidden`, `stack_auto_at` (cuándo la miró la agrupación automática) y `stack_manual` (el usuario la sacó de una pila o desapiló la suya), con el índice parcial `photos_stack`. Una pila solo existe en `.mnemos/mnemos.db`: apilar, desapilar o cambiar la portada nunca abre, mueve, renombra ni borra un archivo.
- **Agrupación automática:** `auto_stack.rs`, `auto_stack_pending`, que llaman la importación e `index()`, examina cada foto una sola vez y aplica en orden: 1) RAW + foto que no es RAW con el mismo nombre en la misma carpeta y menos de 2 s de diferencia (portada, la que no es RAW); 2) `-editada`, `-editado` o `-edited` y su original (portada, la editada); 3) ráfaga por `BURST` en el nombre; 4) ráfaga por la cámara, con números de archivo seguidos y 0 o 1 s entre fotos. Nunca apila vídeos, fotos que el usuario sacó de una pila, archivadas con no archivadas ni fotos de la Papelera.
- **Invariantes:** `stacks.rs` las deja cumplidas en la misma transacción de cada operación: una pila tiene al menos 2 fotos, su portada (`cover_id`) es una de ellas, `stack_hidden` vale 1 justo en las apiladas que no son la portada y todas sus fotos están en el mismo sitio (todas archivadas o todas sin archivar, ninguna en la Papelera).
- **Vistas y búsqueda:** una tarjeta por pila. Fotos, Archivo y Papelera usan `Filter::covers` (`stack_hidden = 0`); las vistas que filtran por una condición (álbumes, etiquetas, búsqueda, colecciones, recuerdos y recuentos del panel de filtros) usan `Filter::cards`, que enseña la portada si cumple cualquier miembro (`+id IN (SELECT coalesce(cover_id, id) …)`; el `+` mantiene el índice de la vista). `View::Stack(id)` (`{"pila": id}`) enseña las fotos de una pila, la portada primero.
- **Acciones:** `Alcance` (`Pila`, por defecto, o `Foto`) elige sobre qué fotos actúan favoritos, archivo, Papelera, álbumes, etiquetas, valoración y exportar (`resolver`, `expand_stacks`, `*_in`). Con `Foto`, archivar, desarchivar, tirar o restaurar una foto la saca de su pila (queda con `stack_manual = 1`), salvo que la selección cubra la pila entera. `Movidas` guarda cómo estaban las pilas y `deshacer_movidas` las devuelve a ese estado.
- **Guardar como copia:** `save_edit_as_copy` apila la copia con su original en la misma transacción y la deja de portada: entra en la pila del original si la tiene (conserva su tipo) o forma una «Editada». No se apila si el original está archivado o en la Papelera.
- **Pruebas y medidas:** `stacks.rs`, `auto_stack.rs`, `organize.rs`, `trash.rs` y `copies.rs` con pruebas propias; `tests/rendimiento_pilas.rs` (10 000 fotos y 1 000 pilas, todo por debajo de 100 ms y la agrupación por debajo de 2 s, sin índices nuevos; ver `docs/rendimiento.md`) y `tests/originales_intactos.rs` (agrupar, apilar, desapilar, portada, copia, acciones con ambos alcances, deshacer y exportar dejan intactos los originales y no mueven ningún archivo; el único archivo nuevo es el de la copia).

## Duplicados parecidos (spec 027)
- **Datos:** la migración 0022 crea `perceptual_hashes(content_hash, dhash, flat, failed, computed_at)` y `similar_dismissed(hash_a, hash_b, dismissed_at)` (con `hash_a < hash_b`). Van por huella de contenido, como las miniaturas: las copias exactas comparten fila y una huella de contenido sin fila está pendiente, así que la tabla hace de cola. No cambia `photos`.
- **Huella:** `mnemos_imaging::perceptual_hash` es un dHash de 64 bits sobre la miniatura reducida a 9 × 8 en grises; si el contraste es menor de 8/255 la imagen es plana y no se compara. `similar.rs` (`compute_perceptual_hashes`) la calcula desde `.mnemos/miniaturas/v1/`, imagen a imagen, cancelable y retomable. Sin miniatura, la imagen espera; con la miniatura fallida (`thumbnail_failures`) o ilegible queda como fallida. Una foto editada sin miniatura del original se calcula en memoria leyendo el original, sin guardar nada. Solo fotos fuera de la Papelera; los vídeos no cuentan.
- **Grupos:** `similar_groups` une las huellas a 8 bits o menos (componentes conexas) con un índice por trozos: con distancia ≤ d y d + 1 trozos de la huella, al menos uno coincide, así que solo se comparan las que comparten algún trozo. Los grupos de más de 50 contenidos se cortan por cercanía al primero. Se ocultan los grupos con todas sus fotos en una misma pila y las parejas de `similar_dismissed`. Se recalcula en cada consulta (10 000 huellas en 44 ms en release), sin guardar los grupos.
- **Acciones:** «No son parecidas» (`dismiss_similar`, `restore_similar`) solo escribe en `similar_dismissed`. Enviar a la Papelera y Apilar usan sus propias funciones (specs 015 y 023).
- **Tauri y CLI:** `parecidas.rs` calcula en segundo plano con una conexión propia y eventos `parecidas`, como «Comprobar biblioteca». `mnemos parecidas [--distancia N]`.
- **Pruebas:** `similar.rs` (cálculo incremental, planas, dañadas, Papelera, recompresión, reducción y recorte leve, pilas, cortes, índice contra la comparación completa, «No son parecidas»), `mnemos-imaging/src/perceptual.rs`, `mnemos-cli/tests/parecidas.rs` y `tests/originales_intactos.rs` (calcular, buscar y descartar dejan intactos los originales y `.mnemos/` salvo la base).
