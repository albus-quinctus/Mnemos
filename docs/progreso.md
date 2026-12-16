# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (16 dic 2026)
- **F0** cerrada el 2026-10-25. **F1** (0.1 alfa): specs 001–005 fusionadas; falta su criterio de salida (10 000 fotos reales fluidas desde el HDD, `docs/rendimiento.md`) y publicar la 0.1 alfa (`docs/guias/publicar-una-version.md`).
- **F2 y F3**: specs 006–021 fusionadas. **022–028** implementadas en `develop`; faltan las pruebas de Paulo. **029** (fotos desaparecidas) y **030** (registro de tiempos) van en los PR de esta tanda.
- `develop` en `376f6f0` va 961 commits por delante de `main` (`gh api repos/albus-quinctus/mnemos/compare/main...develop --jq .ahead_by`; `main` = commit inicial). Sin etiquetas; versión 0.0.1. CI: rust, frontend, cargo-deny y build en ubuntu-22.04 y macos-latest en verde; **build (windows-latest) falla**: `edits::tests::una_receta_de_mas_de_1_mib_no_se_lee`, sin espacio en el disco del ejecutor (error 112); lo arregla #253.
- Seguridad: S-01 a S-10 fusionadas (S-07, informativo). Los restos de la revisión van en PR nuevos: lecturas restantes, restaurar exige el esquema, `raw_arg` en «Mostrar en la carpeta», carpeta del clip, bidi y huella en la CLI. Ver `docs/seguridad/2026-12-revision-0.5.md`, «Estado».

## Pruebas del 15–16 dic en el equipo real
Detalle y puntos en `docs/guias/lista-de-pruebas.md`. Portátil T480 (Debian Trixie + Sway), disco FOTOS (exFAT) con la biblioteca en la raíz.
- **Bien:** importar el Takeout con la biblioteca en la raíz (#276), copias y comprobar, carpeta movida a mano, papelera con la CLI, parecidas, lugares, copiar/descargar/guardar como, pilas, álbumes y etiquetas, exportar, diapositivas, carpetas, `F11` y tema oscuro. Originales intactos (1 518 archivos, 10 099 126 982 bytes).
- **Arreglado:** vídeos en la AppImage de Linux (#277, servidor local), miniaturas negras (#278), registro de GStreamer (#280, #282), HEVC 4K por hardware (#283), foto editada que se ve sin editar (#285) y detalles de la interfaz (#286).
- **Falta:** una AppImage del CI con todo junto (`portatil.yml` en `develop`), no probada aún en el equipo; Live Photos y aviso de edición compartida (K4), que no se pueden probar con esta biblioteca; cierre de F1 con 10 000 fotos reales (hoy 1 518); Windows y macOS.
- **Decisiones de Paulo sin tomar:** exportar dentro del disco con la biblioteca en la raíz (`FOTOS/Exportadas/`), `MNEMOS.sh` nuevo y publicar la 0.1 alfa.

## Cimientos y funciones inspiradas en Immich
Las migraciones se aplican por posición: en `MIGRATIONS`, 0001…0016, 0019, 0018, 0017, 0021, 0020, 0022, 0023.

| Spec | Contenido | Migración | Estado |
|---|---|---|---|
| 022 | Cimientos: copias de la base, restaurar, hora local, comprobar biblioteca | 0016, 0017 | Hecha salvo la prueba de Paulo (tarea 15) |
| 023 | Pilas (RAW+JPEG, ráfagas, «-editado») | 0018 | Hecha salvo la prueba de Paulo (tarea 13) |
| 024 | Filtros de búsqueda y lectura de XMP, sin estrellas (#176) | 0019 | Hecha salvo la prueba de Paulo (tarea 11) |
| 025 | Live Photos y fotos con movimiento | 0020 | Tareas 2–10 hechas; capturas (1) del 8 dic por aprobar; falta la prueba de Paulo (11) |
| 026 | Lugares sin conexión (Explorar fase B) y cola de trabajos | 0021 | Hecha salvo la prueba de Paulo |
| 027 | Duplicados parecidos | 0022 | Hecha salvo la prueba de Paulo |
| 028 | Diapositivas, carpetas y archivos grandes | 0023 | Tareas 1–12 hechas (12 en #227); falta la prueba de Paulo (13) |

## Sesión del 12–13 dic
- #239–#252 fusionados el 12 dic (#252: `serde` retirado de crates.io y `rustix`).
- Decisiones 005–012 aceptadas el 9 dic; cada una entra en un PR de esta tanda: 005 Ctrl+C (13), 006 deny (16), 007 Rust 1.94 con Tauri 2.13 (15), 008 abrir en Windows (17; «Abrir» ya cumplía desde S-01), 009 SvelteKit 3 (20 y 21), 010 EXIF tolerante (2), 011 Papelera por pila (10), 012 fotos desaparecidas (4). La 004 sigue aplazada.
- PR en orden de fusión: #253 `test/archivos-grandes-windows`, #254 `fix/seguridad-lecturas-restantes`, #255 `feat/exif-tolerante`, #256 `feat/exif-rellena-vacios`, #257 `feat/fotos-desaparecidas` (029), #258 `docs/casillas-rendimiento`, #259 `test/criterios-sin-prueba`, #260 `feat/registro-tiempos` (030), #261 `docs/guia-registro-tiempos`, #262 `fix/seguridad-restaurar-esquema`, #263 `fix/papelera-plazo-por-pila`, #264 `fix/deshacer-desarchivar-fecha`.
- Siguen: #265 `fix/cli-bidi-y-huellas`, #266 `feat/cli-ctrl-c`, #267 `feat/cli-vista-previa-raw`, #268 `chore/actualiza-tauri-2-13`, #269 `chore/deny-sin-mantener`, #270 `fix/windows-mostrar-en-carpeta`, #271 `fix/movimiento-carpeta-borrada`, #272 `refactor/tokens-editor-etiquetas`, #273 `chore/sveltekit-3`, #274 `refactor/alias-lib` y #275 `docs/progreso-13-dic` (este). Varias van encadenadas: cada PR dice tras cuál se fusiona. La 21 es la última de código: con ella `$lib` deja de compilar; lo que entre después con `$lib` hay que pasarlo a `#lib/…` con extensión.

**Siguiente paso:** que Paulo fusione en ese orden y haga las pruebas en el equipo real con la guía `docs/guias/medir-en-el-equipo-real.md` (ahora con `MNEMOS_REGISTRO_TIEMPOS=1`, `mnemos vista-previa` y la copia de prueba). Después, publicar la 0.1 alfa.

Decisiones de Paulo: 7 copias diarias de la base (23 nov); las acciones sobre una pila afectan a toda la pila (salvo dentro de ella); «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; sin valoración con estrellas (6 dic).

## Pruebas de Paulo pendientes (app real, HDD)
- Vídeos por el servidor local (decisión 013, `fix/videos-servidor-local`) en Linux, Windows y macOS: reproducir en el visor, miniatura, clip de una foto con movimiento.
- Vídeos en Sway (019, tarea 13: #135 y #136, sin probar) y copiar y descargar en Sway (020, tarea 8). Decide si hace falta una spec de `ffmpeg`.
- 10 000 fotos reales (cierre de F1); Explorar (021, tarea 9); 022 (15), 023 (13), 024 (11), 025 (11), 026, 027 y 028 (13) con la biblioteca del disco, comparando con `capturas/`.
- Espera del primer vídeo de cada sesión en la AppImage (registro de GStreamer propio, `perf/registro-gstreamer-appimage`): medir con la guía, «Primer vídeo de la sesión».
- Miniaturas negras de vídeo en Linux: WebKitGTK no descodifica un `<video>` que no está en la página; el generador ahora lo pone en ella (1 px) y no guarda un fotograma todo negro (cuenta como fallo y se reintenta). Probado en el equipo de Paulo; falta la AppImage de CI (WebKit de Ubuntu 22.04).
- Vídeos HEVC 4K por hardware en la AppImage (`fix/videos-hevc-aceleracion-hardware`): con la AppImage del CI, reproducir los 6 HEVC 4K del Takeout sin tirones ni audio descuadrado, con `MNEMOS_REGISTRO_VIDEO=1`; y comprobar que con `MNEMOS_SIN_ACELERACION_VIDEO=1` vuelven a ir por software.
- Miniatura de vídeo en Linux, macOS y Windows tras #243 (cabecera `Origin`; se ve con `MNEMOS_REGISTRO_VIDEO=1`) y las medidas de la guía (#248).
- F11 y tema oscuro (013), exportar varias (017), editor (009), ediciones compartidas (018), papelera (015), etiquetas y álbumes (016, 014), acceso directo (012), Takeout (007), portátil en Windows y macOS (005), AppImage en Sway.
- Registro de tiempos (030); «Mostrar en la carpeta» en Windows real (también en la raíz de una unidad); fotos desaparecidas (029: filtro «Faltan / Dañadas», `mnemos olvidar`); relectura del EXIF con el HDD en frío.

## Pendientes / ideas aparcadas
- Interfaz: ~60 colores fijos de sombras, velos y blanco sobre foto. Unificarlos en tokens (`--sombra-menu`, `--sombra-dialogo`, `--velo`, `--sobre-foto`) cambia un poco el aspecto: decisión de diseño. Importaciones relativas sin extensión tras `#lib`.
- Pruebas de componentes (028: empezar el pase desde cada sitio, `Esc`, volver a la última foto; 026: fila Lugares): necesitan un DOM en vitest (`happy-dom` o `jsdom` + `@testing-library/svelte`), dependencias nuevas a decidir. Sigue pendiente la decisión de producto sobre los rendimientos sin marcar (capturas, 60 fps).
- Base y archivos: una base con `sqlite_stat1` (por un `ANALYZE` a mano) se trata como dañada; `open_current` no comprueba el esquema; `comprobacion.json.part` se escribe con `fs::write` (un FIFO ahí bloquearía); ventana entre comprobar y crear la carpeta del clip (sin `openat` en std).
- Windows y CI: Ctrl+C sin prueba automática en Windows; la prueba de la cola necesita permiso de enlaces simbólicos; el trabajo de Windows tarda ~22 min (alternativa: solo `-p mnemos-desktop`, o el núcleo solo en `develop`).
- Biblioteca: TIFF multicapa (haría falta decodificar por partes); las recetas y miniaturas de fotos olvidadas se conservan a propósito; las filas duplicadas antiguas no se fusionan. La rama `docs/guia-medir-equipo-real` quedó recreada en GitHub y se puede borrar.
- Revelado de RAW (F3; hoy, vista previa incrustada). HEIC y AVIF (spec 002, tarea 14; decisión 004, aplazada). Caché en disco de vistas grandes si la precarga se queda corta.
- Revisar e instalar las skills de `docs/skills.md`.
- Después de la 1.0: mapa sin conexión, panorámicas 360°, solo lectura, etiquetas jerárquicas, aprendizaje automático local, Android.
