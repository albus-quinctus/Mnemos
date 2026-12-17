# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (17 dic 2026)
- **0.1 alfa en preparación** (plan en curso: arreglos, pruebas en el equipo real y versión). `develop` en `20a1f67`, ya con el número **0.1.0** (#296); la etiqueta será **`v0.1.0-alfa`** (decisión de Paulo, 16 dic). `main` sigue en el commit inicial (1 160 commits por detrás). CI en verde en los tres sistemas; los `build (macos-latest)` cancelados de estos días fueron por falta de ejecutor de GitHub, no por el código.
- **F0** cerrada el 2026-10-25. **F1**: specs 001–005 fusionadas; criterio de salida medido con una **réplica de 10 000 fotos reales** en el HDD (abajo). **F2 y F3**: specs 006–030 fusionadas y probadas en el equipo real salvo lo que dice «Falta».
- Seguridad: revisión de diciembre cerrada para la 0.1 (#289, estado en `docs/seguridad/2026-12-revision-0.5.md`, #291). Auditoría de dependencias limpia (17 dic: `cargo deny check` y `pnpm audit`).

## Camino a la 0.1 alfa (16–17 dic)
- **Fusionado:** #290 (permisos de la carpeta de GStreamer), #291 (estado de seguridad), #292 (bases con `sqlite_stat1`), #293 (vídeo pausado más de 1 min ya no se corta), #294 (exportar y «Guardar como» dentro del disco FOTOS salvo `Originales/` y `.mnemos/`), #295 (al saltar en un vídeo terminado sigue reproduciendo; era el «atasco en 3:02»), #296 (número 0.1.0).
- **Probado en el T480** (Debian Trixie + Sway, disco FOTOS exFAT con la biblioteca en la raíz): registro de GStreamer reutilizado y carpeta en 700; pausas de 2 y 5 min; aviso de edición compartida (K4); Live Photos F1–F4 con una pareja hecha a mano; #294 y #295.
- **10 000 fotos (cierre de F1):** `FOTOS/prueba-10k`, 10 000 JPEG reales replicados (8 vueltas de 1 363, con huella distinta). Indexar 5 min 26 s; miniaturas 19 min 24 s; abrir 138 ms; primera cuadrícula pintada 384 ms; visor 75 ms; buscar < 0,3 s; Explorar < 0,5 s; memoria estable (~250 MB + 400–620 MB de WebKit); desplazamiento sin trabas a ritmo normal. Con el disco recién enchufado (en frío): abrir 3,9 s, primera cuadrícula 1,7 s después, visor 0,3 s; luego igual de fluido. Los fps no se pueden medir: `WEBKIT_SHOW_FPS` no pinta nada en ese WebKitGTK.
- **Decisiones de Paulo (16 dic):** exportar dentro de FOTOS sí; `MNEMOS.sh` nuevo al instalar la 0.1; F1 con réplica; alfa con Windows y macOS solo compilados, dicho en las notas; nombre `v0.1.0-alfa`; Live Photos con pareja hecha a mano (las reales, si las pasa).
- **Falta:** CHANGELOG (#297); fusionar `develop` en `main`, etiquetar y publicar (solo Paulo); probar la AppImage del CI con el zip del borrador; instalar la 0.1 en FOTOS y limpiar el portátil y `prueba-10k`.
- **Conocido:** el vídeo de 2,3 GB tarda a veces ~10 s en arrancar tras saltar al medio desde el HDD (4 de 12).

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
