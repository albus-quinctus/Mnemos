# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (22 dic 2026)
- **0.1 alfa: candidato `351bef2` aprobado en Linux y en Windows** (ola de pruebas del 18–22 dic). `develop` en `351bef2`, con el número **0.1.0** (#296), el arreglo de miniaturas de vídeo (#308) y dos arreglos de Windows (#310); la etiqueta será **`v0.1.0-alfa`** (decisión de Paulo, 16 dic). CI en verde en los tres sistemas. «Versión portátil» (ejecución 50935491683): ejecutables de Linux y Windows, pero sin zip completo porque el macOS se canceló dos veces por falta de ejecutor; `empaquetado/` no cambia desde `4a543d6`, cuyo zip completo se revisó (ejecución 50316277567). `main` sigue en el commit inicial. Los `macos-latest` cancelados de estos días fueron por falta de ejecutor de GitHub, no por el código.
- **F0** cerrada el 2026-10-25. **F1**: specs 001–005 fusionadas; criterio de salida medido con una **réplica de 10 000 fotos reales** en el HDD (abajo). **F2 y F3**: specs 006–030 fusionadas y probadas en el equipo real salvo lo que dice «Falta».
- Seguridad: revisión de diciembre cerrada para la 0.1 (#289, estado en `docs/seguridad/2026-12-revision-0.5.md`, #291). Auditoría de dependencias limpia (17 dic: `cargo deny check` y `pnpm audit`).

## Camino a la 0.1 alfa (16–21 dic)
- **Fusionado:** #290 (permisos de la carpeta de GStreamer), #291 (estado de seguridad), #292 (bases con `sqlite_stat1`), #293 (vídeo pausado más de 1 min ya no se corta), #294 (exportar y «Guardar como» dentro del disco FOTOS salvo `Originales/` y `.mnemos/`), #295 (al saltar en un vídeo terminado sigue reproduciendo; era el «atasco en 3:02»), #296 (número 0.1.0), #297–#307 (CHANGELOG, AppImage montada en Ubuntu 24.04, vigilante del visor, zip de la 0.1), #308 (miniaturas de vídeo con VA-API), #310 («Añadir a este equipo» y «Mostrar en la carpeta» en la raíz de una unidad, en Windows).
- **Probado en el T480** (Debian Trixie + Sway, disco FOTOS exFAT con la biblioteca en la raíz): registro de GStreamer reutilizado y carpeta en 700; pausas de 2 y 5 min; aviso de edición compartida (K4); Live Photos F1–F4 con una pareja hecha a mano; #294 y #295.
- **10 000 fotos (cierre de F1):** `FOTOS/prueba-10k`, 10 000 JPEG reales replicados (8 vueltas de 1 363, con huella distinta). Indexar 5 min 26 s; miniaturas 19 min 24 s; abrir 138 ms; primera cuadrícula pintada 384 ms; visor 75 ms; buscar < 0,3 s; Explorar < 0,5 s; memoria estable (~250 MB + 400–620 MB de WebKit); desplazamiento sin trabas a ritmo normal. Con el disco recién enchufado (en frío): abrir 3,9 s, primera cuadrícula 1,7 s después, visor 0,3 s; luego igual de fluido. Los fps no se pueden medir: `WEBKIT_SHOW_FPS` no pinta nada en ese WebKitGTK.
- **Decisiones de Paulo (16 dic):** exportar dentro de FOTOS sí; `MNEMOS.sh` nuevo al instalar la 0.1; F1 con réplica; alfa con Windows y macOS solo compilados, dicho en las notas; nombre `v0.1.0-alfa`; Live Photos con pareja hecha a mano (las reales, si las pasa).
- **Ola del candidato (18–22 dic).** Primer candidato `6c9681e`: en el T480, todo bien salvo las miniaturas de los vídeos recién importados, que con decodificación por hardware (VA-API) salían con ruido gris o en verde liso. Decisión de Paulo (18 dic): arreglarlo antes de etiquetar. Se arregló en #308: con VA-API se fija `WEBKIT_GST_DISABLE_GL_SINK=1` y un fotograma liso no se guarda como miniatura. El reensayo del candidato `4a543d6` en el T480 (21 dic) salió sin ningún fallo: las 6 miniaturas de vídeo bien con y sin aceleración, 24 de 24 saltos sin atasco en el vídeo de 2,3 GB con y sin aceleración, HEVC 4K por hardware a velocidad normal y `Originales` idéntico antes y después (1 518 archivos). En Windows 11 (MiniPC, 22 dic) todo fue bien salvo dos fallos: «Añadir a este equipo» no aparecía (PowerShell no ejecutaba el último bloque del script leído por la entrada estándar) y «Mostrar en la carpeta» tras exportar a la raíz de una unidad abría Documentos (`explorer "E:\\"`). Decisión de Paulo (22 dic): arreglarlo antes de etiquetar (#310). El reensayo de W8 y W9 con el candidato `351bef2` salió bien. Detalle en `docs/guias/lista-de-pruebas.md`.
- **Falta:** fusionar `develop` en `main`, etiquetar y publicar (solo Paulo); instalar la 0.1 en FOTOS, rehacer el acceso directo y limpiar el portátil y `prueba-10k`.
- **Arreglado para la 0.1.1:** la cuadrícula ya no se desliza hacia los lados. El botón invisible «Añadir título» de un día estrecho pegado al borde derecho sobresalía y abría un desplazamiento lateral (Linux y Windows, 30 dic); ahora cada título de día se queda dentro de su sitio.
- **Arreglado para la 0.1.1:** los comandos que piden meses, páginas de fotos y títulos de día, y el que prioriza miniaturas, ya no corren en el hilo principal (en Linux es el que pinta la ventana). Falta comprobar en el T480 si desaparece el blanco de 0,5–1 s tras un salto largo.
- **Conocido (para la 0.1.1):**
  - Una vez abierta una biblioteca, no hay forma visible de abrir otra (solo desde la pantalla de biblioteca dañada).
  - En el primer arranque desde un zip nuevo sale la bienvenida («Abrir / Crear biblioteca…») y no se propone `MNEMOS/` junto al ejecutable; `LEEME.txt` habla de `MNEMOS/` como si ya existiera.
  - El clic derecho en la cuadrícula enseña el menú nativo de WebKit, en inglés (en el visor sale el de MNEMOS).
  - «Volver al original» solo está en el panel de versiones del visor y cuesta encontrarlo.
  - Live Photos: un clic simple en el icono de movimiento no la reproduce (sí manteniendo pulsado o con `Espacio`), y una pareja separada no se puede volver a unir.
  - Con dos copias de MNEMOS en el mismo equipo, el acceso directo apunta a la última que se abrió (es como lo pide la spec 012).
  - El registro de vídeo no dice si se decodifica por hardware o por software.
  - Filtro de fechas: al escribir una fecha a mano, las partes no avanzan solas. `Ctrl+A` dentro del buscador no selecciona su texto. Las carpetas de año no tienen botón de diapositivas (solo las de mes).
  - Una vez, al exportar con movimiento, salió «Error de entrada/salida (os error 2)»; no se ha podido repetir.
  - Las miniaturas de vídeo con ruido que se guardaron con una versión anterior a #308 no se rehacen solas.
  - Windows: al arrancar con el tema oscuro, la ventana se ve blanca unas décimas de segundo.
  - Windows: un vídeo que MNEMOS no puede reproducir se abre en el reproductor del sistema; Paulo pregunta (30 dic) si conviene llevar un reproductor propio en Linux y Windows. Sin decidir.
  - `Esc` no cierra el visor después de pulsar la barra de un vídeo: el foco se queda en los controles del vídeo.
  - Windows: SmartScreen no se ha podido comprobar con un zip bajado desde el navegador (los zips de las pruebas no llevaban la marca de Internet).
  - Windows: «Mostrar en la carpeta» abre la carpeta correcta, pero a veces no marca la foto si el Explorador aún no tenía esa carpeta abierta (pasa igual con `explorer /select` a mano).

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

Decisiones de Paulo: 7 copias diarias de la base (23 nov); las acciones sobre una pila afectan a toda la pila (salvo dentro de ella); «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; sin valoración con estrellas (6 dic).

## En estudio
- **Spec 031, copias de visionado en Windows** (30 dic): WebView2 no reproduce HEVC sin la extensión de Microsoft; un ffmpeg reducido en la versión de Windows convierte a H.264 bajo demanda (decisión 014). Tareas 1–10 hechas: #349 (ffmpeg en el CI), #351 (zip), #352 (núcleo y servidor), #353 (visor), #354 (miniaturas y Ajustes) y el PR de documentación. Capturas `capturas/031-*` aprobadas por Paulo (30 dic). Falta: que el CI pruebe `ffmpeg.exe` en Windows (aún no ha corrido) y la prueba de Paulo con los HEVC reales (tarea 12). Sin confirmar que los que fallaban en Windows eran HEVC.
- **Rendimiento medido con flame graphs** (31 dic): `perf` + `inferno` en el núcleo y el perfilador de Chromium en la interfaz, con 2 000 JPEG sintéticos de 12–24 MP y un núcleo simulado de 10 000 fotos. Ranking: miniaturas (83 % decodificar JPEG, solo 2 hilos), visor de una foto editada (620 ms, 63 % redimensionar), importar (lo manda el disco), desplazamiento rápido de la cuadrícula, indexar (leer para la huella; no se toca). PR con banco antes/después: #357 (miniaturas con un hilo por núcleo y lectura por turnos: cola 1,8×, `mnemos miniaturas` 3,8×), #358 (`fast_image_resize`: visor de editada 2,4×, exportar 2,3×), #359 (cuadrícula sin copias del conjunto de cargadas: JS al desplazar −29 %). Descartado: leer una sola vez al importar (nueva igual, repetida un 40 % más lenta), otro decodificador JPEG, huella parcial. Medido en el T480 (31 dic, 500 JPEG del disco FOTOS, caché vaciada): 0.1 alfa 54,5 s → #357/#358 43,9 s; con 8 hilos igual: manda el disco, y el `fsync` de cada miniatura costaba 39 ms. #361 las escribe sin `fsync` y borra al leerla una que esté a medias (decisión de Paulo): 16,3 s, 3,3× frente a la 0.1. Falta: el arranque de la AppImage.
- **10 000 miniaturas en el T480** (31 dic, `prueba-10k`): 707 s frente a 1 164 s de la 0.1 (1,65×, no 3,3×). Causa medida: el disco. FOTOS va por **USB 2.0** (480 Mbit/s); solo leer los 10 000 originales con la caché vaciada cuesta 576 s (19 MB/s) y la app lee a ~17 MB/s, un 85–90 % de eso; con los originales en caché tarda 150 s. La curva «lenta y luego rápida» es el tamaño de las fotos (las primeras 5 000 de la cola son de 1,9 MB y las últimas de 0,3 MB), no el orden ni otros pasos. La cola va ahora por ruta (casi en orden de disco): 721 → 693 s (−3,9 %). Lo que cambiaría mucho: una caja USB 3 o leer menos bytes (estudiar la vista previa del EXIF).
- **Prueba completa de la interfaz en el T480** (31 dic, por AT-SPI y la rueda de Sway): desplazar rápido, visor, foto editada, exportar, vídeos y todas las vistas bien. Arreglado: tras un salto largo, las miniaturas de encima de la vista se generaban antes que las visibles (5–9 s de espera). Menores sin arreglar: el registro cuenta «10005 hechas» con 10 000 (`Jobs::push` reencola trabajos en curso); el menú contextual de WebKit y los controles del vídeo salen en inglés; la búsqueda devuelve vídeos archivados; en el editor la X y «Cancelar» se llaman igual para el lector de pantalla; tras un salto largo la cuadrícula queda en blanco 0,5–1 s.

## Sin probar en equipo real
- Windows y macOS (el zip compila en el CI; falta alguien con esos sistemas).
- Live Photos y fotos con movimiento reales (Pixel, Samsung, iPhone); el botón de diapositivas de un recuerdo; acceso directo (012) en Linux y Windows; `MNEMOS_SIN_ACELERACION_VIDEO=1` con la AppImage del CI.

## Pendientes / ideas aparcadas
- Interfaz: ~60 colores fijos de sombras, velos y blanco sobre foto. Unificarlos en tokens (`--sombra-menu`, `--sombra-dialogo`, `--velo`, `--sobre-foto`) cambia un poco el aspecto: decisión de diseño. Importaciones relativas sin extensión tras `#lib`.
- Pruebas de componentes (028: empezar el pase desde cada sitio, `Esc`, volver a la última foto; 026: fila Lugares): necesitan un DOM en vitest (`happy-dom` o `jsdom` + `@testing-library/svelte`), dependencias nuevas a decidir. Sigue pendiente la decisión de producto sobre los rendimientos sin marcar (capturas, 60 fps).
- Base y archivos: `open_current` no comprueba el esquema; `comprobacion.json.part` se escribe con `fs::write` (un FIFO ahí bloquearía); ventana entre comprobar y crear la carpeta del clip (sin `openat` en std).
- Windows y CI: Ctrl+C sin prueba automática en Windows; la prueba de la cola necesita permiso de enlaces simbólicos; el trabajo de Windows tarda ~22 min (alternativa: solo `-p mnemos-desktop`, o el núcleo solo en `develop`).
- Biblioteca: TIFF multicapa (haría falta decodificar por partes); las recetas y miniaturas de fotos olvidadas se conservan a propósito; las filas duplicadas antiguas no se fusionan. La rama `docs/guia-medir-equipo-real` quedó recreada en GitHub y se puede borrar.
- Revelado de RAW (F3; hoy, vista previa incrustada). HEIC y AVIF (spec 002, tarea 14; decisión 004, aplazada). Caché en disco de vistas grandes si la precarga se queda corta.
- Revisar e instalar las skills de `docs/skills.md`.
- Después de la 1.0: mapa sin conexión, panorámicas 360°, solo lectura, etiquetas jerárquicas, aprendizaje automático local, Android.
