# Revisión de seguridad antes de la 0.5

- **Fecha:** 8 de diciembre de 2026
- **Commit revisado:** `22a2d47` (`develop`)
- **Tipo:** revisión de código de solo lectura. Este documento no cambia código; los arreglos van en PR aparte.

## Alcance

- Comandos IPC de Tauri (`#[tauri::command]` en `apps/desktop/src-tauri/src/`), `capabilities/default.json` y `tauri.conf.json` (CSP, protocolos, permisos de plugins).
- Protocolo `mnemos://` (miniatura, foto, original, vídeo y movimiento con `Range`).
- Rutas: `..`, enlaces simbólicos, rutas absolutas por IPC o desde la base, nombres construidos con datos externos (EXIF, XMP, Takeout, huellas).
- SQL dinámico y FTS5 `MATCH`.
- Exportar, «Guardar como…», descargar y copiar.
- Copias de la base: `mnemos restaurar`, Ajustes y pantalla de base dañada.
- De paso: JSON de Takeout y recetas, tamaños sin límite, `unsafe`, `std::process::Command`, apertura con el programa del sistema.

## Método

1. Lectura del código real de `apps/desktop/src-tauri`, `crates/mnemos-core`, `crates/mnemos-imaging`, `crates/mnemos-cli` y de la interfaz en lo que toca a HTML dinámico y llamadas IPC.
2. Para cada sospecha, trazado del dato desde la entrada (archivo de la biblioteca, Takeout, base, IPC) hasta el sumidero (sistema de archivos, proceso, SQL).
3. Confirmación con pruebas locales en carpetas temporales, que no se suben: S-02 (borrado fuera de la biblioteca), S-03 (importación bloqueada) y S-04 (reemplazo sin preguntar). S-01 se ha comprobado por análisis: no había un Windows a mano (ver su sección).
4. Se descartan los falsos positivos (ver «Lo que está bien»).

## Criterio de gravedad

MNEMOS es local y no tiene red. Se consideran atacantes realistas: **un archivo malicioso en la biblioteca o en un Takeout** (nombres, contenido o metadatos que alguien prepara y el usuario importa o recibe en un disco), **una biblioteca ajena** (el disco portátil de otra persona, con su `.mnemos/`) y **contenido web que llegue al webview**. Un usuario local con acceso a la misma máquina queda en segundo plano.

| Gravedad | Criterio |
|---|---|
| Crítica | Ejecución de código o pérdida de originales sin ninguna interacción, a partir de un archivo corriente. |
| Alta | Ejecución de código, o borrado o sobrescritura de archivos del usuario, con una interacción normal (abrir una biblioteca, pulsar un botón habitual) o con condiciones plausibles. |
| Media | Lectura o escritura fuera de lo previsto con condiciones exigentes, o una denegación de servicio que no se arregla sola. |
| Baja | Denegación de servicio recuperable, pérdida de datos por un descuido sin atacante, o un ataque que necesita a otro usuario local. |
| Informativa | Sin impacto demostrable hoy; endurecimiento o defensa en profundidad. |

## Resumen

| Id | Gravedad | Título | Dónde |
|---|---|---|---|
| S-01 | Alta | Inyección de órdenes en Windows al abrir un vídeo con otra aplicación (`cmd /C start`) | `apps/desktop/src-tauri/src/videos.rs:97` |
| S-02 | Alta | La huella de la base se usa sin validar para construir rutas: borrado y escritura fuera de la biblioteca | `crates/mnemos-core/src/trash.rs:421`, `thumbnails.rs:86`, `edits.rs:35` |
| S-03 | Baja | El `.json` de Takeout se lee sin límite si no es un archivo normal (FIFO, enlace a `/dev/zero`) | `crates/mnemos-core/src/takeout.rs:136` |
| S-04 | Baja | «Guardar como…» reemplaza sin preguntar otro archivo al añadir la extensión | `crates/mnemos-core/src/export.rs:221` |
| S-05 | Baja | Originales y recetas se leen enteros en memoria sin tope de tamaño | `crates/mnemos-imaging/src/thumbnail.rs:262` |
| S-06 | Baja | Carpeta temporal compartida y predecible para los clips de movimiento | `apps/desktop/src-tauri/src/movimiento.rs:155` |
| S-07 | Informativa | Los comandos IPC aceptan rutas absolutas cualesquiera del webview | `apps/desktop/src-tauri/src/copiar.rs:176` y otros |
| S-08 | Informativa | La base se abre sin modo defensivo y sin comprobar sus datos | `crates/mnemos-core/src/db.rs:69` |
| S-09 | Informativa | `Access-Control-Allow-Origin: *` en las respuestas de vídeo | `apps/desktop/src-tauri/src/media.rs:254` |
| S-10 | Informativa | Nombres de archivo sin sanear al exportar a Windows y al imprimirlos en la terminal | `crates/mnemos-core/src/export.rs:378`, `crates/mnemos-cli/src/main.rs` |

## Estado

A 9 de diciembre de 2026. Los hallazgos de abajo son el registro de la revisión y no se reescriben; aquí se sigue su arreglo. «PR por abrir»: la rama está subida y su PR aún no se ha abierto.

| Id | Estado | Notas |
|---|---|---|
| S-01 | Arreglado en `develop` (PR #233, `fix/seguridad-abrir-con-windows`) | Falta probarlo en un Windows real. La rama `ci/pruebas-escritorio-windows` (PR por abrir) ejecuta las pruebas de `mnemos-desktop` en la CI de Windows. |
| S-02 | Arreglado en `develop` (PR #232, `fix/seguridad-huella-rutas`) | Tratar como dañada una base con huellas no válidas va con S-08. |
| S-03, S-05 | Arreglo en `fix/seguridad-limites-de-lectura` (PR por abrir) | Solo se leen archivos normales, sin seguir enlaces, y con tope: 1 MiB el JSON de Takeout y las recetas, 512 MiB las imágenes (no RAW) y 16 MiB las miniaturas guardadas. Fuera: `verify.rs` lee `.mnemos/comprobacion.json` sin tope; las demás aperturas de originales siguen con `File::open` (solo un riesgo si alguien cambia un original por un FIFO después de indexarlo). |
| S-04 | Arreglo en `fix/seguridad-guardar-como` (PR por abrir) | Si MNEMOS añade la extensión, escribe con un nombre libre en vez de reemplazar. |
| S-06 | Arreglo en `fix/seguridad-temporal-movimiento` (PR por abrir) | Carpeta temporal propia, de nombre aleatorio y con permisos 0700. |
| S-07 | Sin cambios | Informativo: no se ha visto un uso real. Por revisar: `orden_mostrar` (`copiar.rs`) pasa `/select,<ruta>` a `explorer` con `.arg()` y no con `raw_arg` como S-01. No pasa por `cmd`, pero una coma o unas comillas en el nombre podrían confundir a `explorer`. |
| S-08 | Arreglo en `fix/seguridad-base-de-fiar` (PR por abrir) | `trusted_schema = OFF`, modo defensivo y base dañada si hay huellas no válidas, también al restaurar. Fuera: al restaurar no se exigen las tablas propias ni se rechazan disparadores o vistas ajenos a las migraciones (con `trusted_schema = OFF` y el modo defensivo el riesgo baja). |
| S-09, S-10 | Arreglo en `fix/seguridad-nombres-y-cabeceras` (PR por abrir) | Falta comprobar a mano en Linux, macOS y Windows que la miniatura de vídeo se sigue generando (cabecera `Origin` de cada motor web). Fuera: la CLI no escapa los caracteres de formato Unicode (p. ej. U+202E); `print_duplicates` corta la huella por bytes (12 primeros) y entraría en pánico con una huella no ASCII (con S-08 ya no se abre una base así). |

## Hallazgos

### S-01 · Inyección de órdenes en Windows al abrir un vídeo con otra aplicación

- **Gravedad:** alta.
- **Dónde:** `apps/desktop/src-tauri/src/videos.rs:97-102` (`orden_abrir`), llamado desde `videos.rs:41` (`abrir_con_otra_aplicacion`) y `movimiento.rs:166` (`abrir_movimiento_fuera`, vídeo emparejado).
- **Descripción:** en Windows se ejecuta `cmd /C start "" <ruta>`. `std::process::Command` solo pone comillas a un argumento si lleva espacios o tabuladores, y no escapa los metacaracteres de `cmd.exe` cuando el programa es `cmd` (el escapado especial de Rust es solo para `.bat`/`.cmd`). La ruta sale del nombre del archivo en la biblioteca, que la importación conserva tal cual (`import.rs:250`, `free_name`). Un nombre sin espacios con `&`, `^`, `%` o paréntesis (legales en Windows) rompe la línea de órdenes.
- **Escenario:** un Takeout o una carpeta compartida trae `x&calc&.mp4` con contenido que el motor web no reproduce. La biblioteca está en `E:\MNEMOS` (la carpeta por defecto del modo portátil, sin espacios). Al abrir el vídeo, el visor ofrece «Abrir con otra aplicación»; al pulsarlo, `cmd` ejecuta `start "" E:\MNEMOS\Originales\2026\12\x`, luego `calc` y luego `.mp4`. Se ejecuta cualquier programa que esté en el `PATH` o en la carpeta de trabajo. Lo mismo con el vídeo emparejado de una foto con movimiento. Si la ruta de la biblioteca lleva un espacio, Rust la entrecomilla entera y el ataque no funciona; no se ha podido probar en Windows, la conclusión sale de las reglas de entrecomillado de la biblioteca estándar.
- **Recomendación:** no pasar por `cmd`. Abrir con `ShellExecuteW` (por ejemplo con el plugin oficial `tauri-plugin-opener` desde Rust, decisión de dependencia aparte) o, sin dependencias, con `explorer.exe` y la ruta entre comillas con `raw_arg` (las comillas no pueden aparecer en un nombre de Windows). Probarlo en Windows en CI.

### S-02 · La huella de la base se usa sin validar para construir rutas

- **Gravedad:** alta.
- **Dónde:** `crates/mnemos-core/src/thumbnails.rs:86-92` (`thumbnail_rel_path_for`) y `crates/mnemos-core/src/edits.rs:35-38` (`recipe_rel_path`) concatenan `content_hash` sin comprobarlo. Sumideros: `trash.rs:421-443` (`remove_hash_files`, borra), `thumbnails.rs:218` y `:297` (`write_thumbnail`, crea), `edits.rs:389` (`write_recipe`, sobrescribe), `edits.rs:413` (`set_aside`, renombra), `edits.rs:323` (`remove_stale_thumbnails`), `edits.rs:373` y `media.rs:103` (leen).
- **Descripción:** `rel_path` siempre pasa por `RelPath::new`, que rechaza `..` y rutas absolutas, pero `content_hash` se lee de la base y se usa tal cual. MNEMOS solo escribe huellas BLAKE3 en hexadecimal, pero la base viaja con la biblioteca (`.mnemos/mnemos.db` y `.mnemos/copias/`) y la app la abre y actúa sobre ella sin más comprobación.
- **Escenario:** alguien prepara una biblioteca en un disco (o una copia en `.mnemos/copias/` que se restaura) con una foto en la Papelera desde hace más de 30 días y `content_hash = '../../../victima'`. Al abrirla, el vaciado automático (`papelera.rs:174`, sin preguntar) llama a `remove_hash_files`, que borra `<raíz>/../victima.json` y `<raíz>/../victima.jpg`. Con más `..` alcanza cualquier `.jpg` o `.json` que el usuario pueda borrar, y con `../../Originales/…` borra un original sin las comprobaciones de `delete_original` (regla 1). Confirmado con una prueba local: los dos archivos ajenos desaparecen y el informe dice `deleted: [1]`. En Windows `..` se resuelve sin que existan las carpetas intermedias; en Linux y macOS basta con que exista `.mnemos/miniaturas/v1/`, que existe en cualquier biblioteca con miniaturas. La misma huella hace que la cola cree miniaturas `.jpg` donde no hay archivo, que editar sobrescriba un `.json` ajeno y que el protocolo sirva al webview un `.jpg` de fuera.
- **Recomendación:** un único punto de control: tipo `ContentHash` (64 caracteres `0-9a-f`) o comprobación en `thumbnail_rel_path_for` y `recipe_rel_path` que devuelva `None` si no cumple; quien recibe `None` actúa como si no hubiera miniatura ni receta y nunca borra. Además, al abrir, tratar como base dañada una con huellas inválidas (ver S-08).

### S-03 · El `.json` de Takeout se lee sin límite si no es un archivo normal

- **Gravedad:** baja.
- **Dónde:** `crates/mnemos-core/src/takeout.rs:136-141` (`read_json`), usado en `takeout.rs:66` y `:202`.
- **Descripción:** el límite de 1 MiB se comprueba con `fs::metadata` (que sigue enlaces) y después se hace `fs::read`. Un FIFO, un dispositivo o un archivo de `/proc` dicen medir 0 bytes. Los `.json` se eligen por nombre, sin mirar el tipo de archivo.
- **Escenario:** un Takeout en `.tgz` o `.zip` con `foto.jpg.supplemental-metadata.json` como enlace a `/dev/zero`: la importación lee sin fin y agota la memoria (con `panic = "abort"`, la app muere). Con un FIFO, la importación se queda bloqueada para siempre; confirmado con una prueba local (bloqueada tras 5 s). Se arregla quitando el archivo del origen.
- **Recomendación:** abrir el archivo, comprobar con `File::metadata` que es un archivo normal y leer con `take(MAX_JSON + 1)`, como ya hace `xmp.rs:68-78`. Mejor aún, `symlink_metadata` y saltar enlaces, igual que el recorrido de la importación.

### S-04 · «Guardar como…» reemplaza sin preguntar otro archivo al añadir la extensión

- **Gravedad:** baja (pérdida de datos sin atacante).
- **Dónde:** `crates/mnemos-core/src/export.rs:221-235` y `:250-260` (`with_extension`); el diálogo de `Visor.svelte:705` no lleva filtros.
- **Descripción:** el diálogo pregunta por sobrescribir la ruta que el usuario escribe, pero MNEMOS guarda en otra si falta la extensión, y la reemplaza con `rename`.
- **Escenario:** en una carpeta con `vacaciones.png`, el usuario guarda como «vacaciones». El diálogo no pregunta (no existe «vacaciones») y MNEMOS reemplaza `vacaciones.png`. Confirmado con una prueba local. Igual con una foto editada que sale en PNG si se elige `x.jpg`: se reemplaza `x.jpg.png`.
- **Recomendación:** si la ruta cambia al añadir la extensión, crear sin reemplazar (`create_new` y nombre libre, como `write_new`) o devolver un error para que la interfaz pregunte; o pasar los filtros al diálogo para que lo haga el sistema.

### S-05 · Originales y recetas se leen enteros en memoria sin tope

- **Gravedad:** baja.
- **Dónde:** `crates/mnemos-imaging/src/thumbnail.rs:262` (`decode`), `apps/desktop/src-tauri/src/media.rs:126` (foto y original servidos tal cual), `crates/mnemos-core/src/edits.rs:374` (recetas).
- **Descripción:** los límites de decodificación (`MAX_DECODE_ALLOC`) protegen los píxeles, pero antes se lee el archivo entero con `fs::read`.
- **Escenario:** un archivo de varios GB con cabecera JPEG en un Takeout: cada hilo de la cola de miniaturas (4) lo carga entero, y abrirlo en el visor lo vuelve a cargar; la app se queda sin memoria al abrir la biblioteca, cada vez. Se arregla quitando el archivo.
- **Recomendación:** tope de tamaño por formato antes de leer (por ejemplo 512 MiB para imágenes, 1 MiB para recetas); por encima, `Unsupported` y que la miniatura falle como cualquier otra.

### S-06 · Carpeta temporal compartida y predecible para los clips de movimiento

- **Gravedad:** baja (necesita otro usuario local en Linux).
- **Dónde:** `apps/desktop/src-tauri/src/movimiento.rs:155` y `:198-213` (`escribir_clip`).
- **Descripción:** el clip se escribe en `std::env::temp_dir()/mnemos-movimiento/`, que en Linux es `/tmp`, compartido. `create_dir_all` acepta una carpeta ya creada por otro usuario y `File::create` sigue enlaces.
- **Escenario:** otro usuario crea `/tmp/mnemos-movimiento/` y deja enlaces `.<id>.<pid>.part` hacia archivos de la víctima; al abrir un clip, MNEMOS los trunca y escribe en ellos. También puede cambiar el clip antes de que lo abra el reproductor.
- **Recomendación:** usar la carpeta de caché de la app (`app_cache_dir`, o la del disco en modo portátil), o crear el temporal con `create_new` y un nombre aleatorio dentro de una carpeta propia con permisos 0700.

### S-07 · Los comandos IPC aceptan rutas absolutas cualesquiera del webview

- **Gravedad:** informativa.
- **Dónde:** `abrir_biblioteca` y `crear_biblioteca` (`lib.rs:62`, `:97`), `exportar` (`lib.rs:485`), `importar` (`lib.rs:602`), `exportacion::exportar_varias` (`exportacion.rs:106`), `copiar::guardar_como` (`copiar.rs:157`), `copiar::mostrar_en_carpeta` (`copiar.rs:176`), `copias::copias` y `restaurar_copia` (`copias.rs:48`).
- **Descripción:** las rutas que devuelven los diálogos vuelven a Rust como texto y se usan sin comprobar. No se ha encontrado forma de meter código en el webview (ver «Lo que está bien»), así que hoy no es explotable. Si algún día lo fuera, `guardar_como` sobrescribiría cualquier archivo y, en macOS, `mostrar_en_carpeta` con una carpeta `.app` la ejecutaría (`open <carpeta>`).
- **Recomendación:** abrir los diálogos desde Rust y guardar la ruta elegida en el estado, o al menos limitar `mostrar_en_carpeta` a archivos creados por MNEMOS en esta sesión.

### S-08 · La base se abre sin modo defensivo y sin comprobar sus datos

- **Gravedad:** informativa (es la causa de fondo de S-02).
- **Dónde:** `crates/mnemos-core/src/db.rs:69` (`open`), `backups.rs:453` (`restore_staged`).
- **Descripción:** la base de una biblioteca ajena o de una copia es un archivo no confiable. Se comprueba `quick_check` y la versión de esquema, pero no `PRAGMA trusted_schema = OFF` ni `SQLITE_DBCONFIG_DEFENSIVE`, ni que sea una base de MNEMOS (una base vacía con versión 0 se restaura y se migra). Los disparadores o vistas que traiga se ejecutan con las consultas de la app; dentro de SQLite no hay funciones peligrosas activadas, pero pueden fabricar valores como los de S-02.
- **Recomendación:** activar `trusted_schema = OFF` y el modo defensivo al abrir; al restaurar, exigir las tablas propias y rechazar disparadores o vistas que no estén en las migraciones.

### S-09 · `Access-Control-Allow-Origin: *` en las respuestas de vídeo

- **Gravedad:** informativa.
- **Dónde:** `apps/desktop/src-tauri/src/media.rs:254`.
- **Descripción:** hace falta para pintar un fotograma en un `<canvas>`, pero abre los vídeos a cualquier origen. Ninguna página externa llega hoy a `mnemos://`.
- **Recomendación:** devolver solo el origen de la app (`tauri://localhost` / `http://tauri.localhost`).

### S-10 · Nombres de archivo sin sanear al exportar a Windows y en la terminal

- **Gravedad:** informativa.
- **Dónde:** `crates/mnemos-core/src/export.rs:378` (`write_new`), salida de `crates/mnemos-cli/src/main.rs`.
- **Descripción:** una biblioteca llenada desde Linux puede tener nombres reservados en Windows (`CON.jpg`, `aux.mp4`, nombres con punto o espacio final); al exportarlos en Windows el resultado depende de la versión del sistema. La CLI imprime nombres y rutas tal cual: un nombre con secuencias de escape ANSI puede alterar la terminal. No hay escritura fuera del destino: `/` y `..` no pueden llegar en un nombre porque salen de `RelPath`.
- **Recomendación:** al exportar en Windows, añadir `_` a los nombres reservados y quitar puntos y espacios finales; en la CLI, mostrar los caracteres de control escapados.

## Lo que está bien

- **Protocolo `mnemos://`:** solo acepta ids numéricos (`media.rs:48`); la ruta sale de la base y pasa por `RelPath::new`, que rechaza `..`, rutas absolutas y unidades de Windows. MIME de imágenes por firma y `X-Content-Type-Options: nosniff` en todas las respuestas.
- **`Range`:** parseo estricto de dígitos, aritmética con `checked_*`, rangos invertidos o fuera del archivo dan 416, el trozo nunca pasa de 4 MiB y el clip incrustado nunca lee fuera de su ventana.
- **Webview:** CSP sin `unsafe-eval` ni scripts en línea; ningún `{@html}`, `innerHTML` ni enlace con datos de la biblioteca; capacidades mínimas (`core:default`, abrir y guardar del diálogo); portapapeles solo desde Rust; sin plugins `shell`, `fs` ni `opener`; sin opciones `dangerous*`.
- **SQL:** todo parametrizado; los `format!` solo insertan constantes; FTS5 recibe frases entre comillas con las comillas dobladas.
- **Exportar y descargar:** `create_new` (no pisa ni sigue un enlace en el destino), destino dentro de la biblioteca rechazado tras `canonicalize`, verificación BLAKE3. «Guardar como…» escribe a un temporal y renombra: reemplaza un enlace, no su destino.
- **Importar e indexar:** no siguen enlaces simbólicos, el origen se canonicaliza y no puede estar dentro de la biblioteca, los nombres repetidos no se pisan.
- **Borrar originales:** solo `delete_original` (`trash.rs:389`), con `symlink_metadata`, `canonicalize` dentro de la raíz y tamaño y fecha iguales a los de la base.
- **Restaurar copias:** nombre validado (sin `/`, `\` ni `..`), solo archivos normales, `quick_check` y versión de esquema; la base actual siempre se guarda antes (o se aparta tal cual si está dañada).
- **Otros:** `unsafe_code = "forbid"` en el workspace; límites en XMP (4 MiB), JSON de Takeout (1 MiB según `metadata`, ver S-03), cajas MP4, vistas previas RAW (64 MiB), SEF y decodificación de imágenes (512 MiB); PowerShell recibe el script por la entrada estándar y las rutas en variables de entorno; el `Exec` del `.desktop` se escapa; `xdg-open` y `open` reciben la ruta como un solo argumento; la miniatura de vídeo que manda la interfaz se valida en tamaño y dimensiones.

## Fuera de alcance

- Auditoría de dependencias (`cargo deny`, `pnpm audit`: van en CI) y fallos propios de las bibliotecas de decodificación (`image`, `jpeg-decoder`, `kamadak-exif`), del motor web o de Tauri.
- Fuzzing de los analizadores de RAW, MP4, SEF y XMP: el repaso a mano no encontró índices sin comprobar, pero no sustituye al fuzzing.
- Atacante con acceso físico al disco o a la cuenta del usuario, y la cadena de empaquetado y firma (`empaquetado/`, `scripts/`).
- Pruebas en Windows y macOS: S-01 queda sin reproducir en una máquina real.
