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

A 17 de diciembre de 2026 (`develop` en `8d7449c`). Los hallazgos de abajo son el registro de la revisión del 8 de diciembre y no se reescriben; aquí se sigue su arreglo. Todos los PR citados están fusionados en `develop`.

| Id | Estado | Notas |
|---|---|---|
| S-01 | Arreglado (#233) | Sin `cmd`: `explorer` con la ruta entre comillas y `raw_arg`. Desde #244 las pruebas de `mnemos-desktop` se ejecutan en la CI de Windows. Falta probarlo en un Windows real. |
| S-02 | Arreglado (#232) | Huella validada antes de construir rutas. Tratar como dañada una base con huellas no válidas entró con S-08 (#239). |
| S-03, S-05 | Arreglado (#240, #254) | Solo archivos normales, sin seguir enlaces y con tope: 1 MiB el JSON de Takeout y las recetas, 512 MiB las imágenes (no RAW), 16 MiB las miniaturas guardadas. #254 cubre lo que #240 dejó fuera: `.mnemos/comprobacion.json` con tope de 64 KiB y `open_regular` en la huella, la comprobación, el lugar, la importación, la exportación, el servidor de vídeos, los clips y los lectores de `mnemos-imaging`. |
| S-04 | Arreglado (#241) | Si MNEMOS añade la extensión, escribe con un nombre libre en vez de reemplazar. |
| S-06 | Arreglado (#242, #271) | Carpeta temporal propia, de nombre aleatorio y con permisos 0700. #271 la vuelve a crear si un limpiador la borra y rechaza un enlace u otra carpeta puestos en su sitio. |
| S-07 | Sin cambios de fondo (informativo) | #270 pasa a `explorer` el argumento `/select,"<ruta>"` con `raw_arg` (el «por revisar» de la tabla anterior) y lanza `xdg-open` sin el entorno de la AppImage. Las rutas de los diálogos siguen volviendo del webview como texto: queda fuera de la 0.1. |
| S-08 | Arreglado (#239, #262) | `trusted_schema = OFF`, modo defensivo y base dañada si hay huellas no válidas, también al restaurar. #262 exige además el esquema exacto de las migraciones al abrir, al listar copias y al restaurar (sin disparadores, vistas ni tablas ajenos) y rechaza las copias de versión 0. Efecto secundario: una base con `sqlite_stat1` (tras un `ANALYZE` hecho fuera de MNEMOS) se trataba como dañada; arreglado en #292, que acepta las tablas internas `sqlite_*`. |
| S-09 | Arreglado (#243) | `Access-Control-Allow-Origin` solo con el origen de la app. Desde #277 los vídeos salen del servidor local y la cabecera se mantiene. Miniaturas de vídeo comprobadas en Linux con la AppImage del CI (116 rehechas, sin negras); falta en Windows y macOS. |
| S-10 | Arreglado (#243, #265) | Nombres reservados de Windows saneados al exportar y caracteres de control escapados en la CLI. #265 escapa también los bidireccionales (U+202A–U+202E, U+2066–U+2069), las marcas de dirección, U+200B y U+FEFF, y corta la huella por caracteres en `duplicados`. |

### Después de la revisión: servidor local de vídeos

La decisión 013 (#277) añadió un servidor HTTP en `127.0.0.1` para los vídeos, que no existía al hacer la revisión. Se revisó el 16 de diciembre y se endureció en #289 y #290:

| Punto | Estado | Notas |
|---|---|---|
| Conexiones, cabeceras lentas, líneas vacías, `accept` en bucle | Arreglado (#289) | Guarda que descuenta la conexión aunque el hilo entre en pánico, 10 s para una cabecera entera, como mucho 2 líneas vacías, 15 s de espera entre peticiones y pausa de 50 ms si `accept` falla. |
| `parse_range`: `Bytes=` en mayúsculas y final que desborda `u64` | Hecho en #289 | La unidad se compara sin mayúsculas; un final o sufijo demasiado grande vale como «hasta el final» y un inicio así sigue dando 416. |
| CSP `base-uri 'none'; form-action 'none'` | Hecho en #289 | |
| Navegación y clave del servidor | Hecho en #289 | `on_navigation` solo deja la propia interfaz (`tauri://localhost`, `http(s)://tauri.localhost`, el servidor de desarrollo en depuración y `about:blank`). En Tauri 2.13 `initialization_script` solo va al marco principal, así que los iframes no reciben la clave. |
| `appimage-libva.sh` | Hecho en #289 | Exige exactamente un argumento y para si la compresión o el tamaño de bloque salen vacíos. |
| `XDG_RUNTIME_DIR/mnemos` | Arreglado (#289, #290) | La carpeta del enlace a los plugins de GStreamer tiene que ser una carpeta de verdad, del usuario y privada; #290 le pone 0700 si la creó una versión anterior con 775, y si no sirve usa `mnemos-gst`. |
| Vídeo pausado más de 60 s sin `Range` y atasco al final de un vídeo grande | Arreglado (#293, #295) | #293 ya no corta por el plazo de escritura mientras el cliente siga conectado (tope de 12 h). El «atasco» era que, con el vídeo terminado, saltar lo dejaba en pausa: #295 hace que siga solo. Probado en Linux el 17 dic con pausas de 2 y 5 min y un vídeo de 2,3 GB. Es un fallo de funcionamiento, no de seguridad, pero toca el mismo plazo. |

### Fuera de la 0.1

- **Pruebas en Windows y macOS reales:** S-01, «Mostrar en la carpeta» (#270), la miniatura de vídeo con la cabecera `Origin` (S-09) y el servidor local de vídeos (#277). La CI de Windows ejecuta las pruebas automáticas, pero nadie lo ha probado en un equipo.
- **S-07:** abrir los diálogos desde Rust y no aceptar rutas del webview. Informativo: no se conoce forma de meter código en el webview.
- **Lo que esta revisión dejó fuera de alcance:** fuzzing de los analizadores de RAW, MP4, SEF y XMP; fallos propios de las bibliotecas de decodificación, del motor web y de Tauri (la auditoría de dependencias sigue en la CI con `cargo deny` y `pnpm audit`); y una revisión de la cadena de empaquetado (`empaquetado/`, `scripts/`), más allá de lo que tocó #289.
- **Binarios sin firmar:** los de Windows y macOS de la 0.1 alfa no llevan firma de código, así que SmartScreen y Gatekeeper avisarán al abrirlos.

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
