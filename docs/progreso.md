# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (9 dic 2026)
- **F0** cerrada el 2026-10-25. **F1** (0.1 alfa): specs 001–005 fusionadas; falta su criterio de salida (10 000 fotos reales fluidas desde el HDD, `docs/rendimiento.md`) y publicar la 0.1 alfa (`docs/guias/publicar-una-version.md`).
- **F2 y F3**: specs 006–021 fusionadas. **022–028** implementadas en `develop`; faltan las pruebas de Paulo.
- `develop` en `45ceaf7` (CI en verde) va 909 commits por delante de `main` (`gh api repos/albus-quinctus/mnemos/compare/main...develop --jq .ahead_by`; `main` = commit inicial). Sin etiquetas; versión 0.0.1.
- Seguridad: S-01 y S-02 fusionadas; S-03 a S-10 en los PR del 9 dic; S-07 queda como informativo (sin uso real). Ver `docs/seguridad/2026-12-revision-0.5.md`, «Estado».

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

## Sesión del 9 dic
- Sesión del 8 dic: #232–#238 fusionados.
- PR abiertos, en orden de fusión (cada uno después del anterior): #239 `fix/seguridad-base-de-fiar` (S-08), #240 `fix/seguridad-limites-de-lectura` (S-03, S-05), #241 `fix/seguridad-guardar-como` (S-04), #242 `fix/seguridad-temporal-movimiento` (S-06), #243 `fix/seguridad-nombres-y-cabeceras` (S-09, S-10), #244 `ci/pruebas-escritorio-windows`, #245 `docs/seguridad-estado`, #246 `docs/decisiones-dependencias` (006–009), #247 `docs/decisiones-producto` (010–012), #248 `docs/guia-medir-equipo-real`, #249 `fix/visor-casilla-tema-claro`, #250 `docs/estado-027` y #251 (este progreso).
- Las 12 ramas fusionadas juntas pasan en local fmt, clippy, 819 pruebas de Rust y 341 de la interfaz, `pnpm check` y build. No faltaba ninguna medida sintética: todas las cifras de las specs tienen su prueba.

**Siguiente paso:** que Paulo revise y fusione #239–#251 en orden (la primera CI de #244 es la primera ejecución real de las pruebas en Windows), responda a las decisiones 005 (propuesta) y 006–012, apruebe las capturas de la 025 y haga las pruebas en el equipo real con la guía `docs/guias/medir-en-el-equipo-real.md` (#248; incluye las 10 000 fotos del cierre de la F1). Después, publicar la 0.1 alfa.

Decisiones de Paulo: 7 copias diarias de la base (23 nov); las acciones sobre una pila afectan a toda la pila (salvo dentro de ella); «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; sin valoración con estrellas (6 dic).

## Pruebas de Paulo pendientes (app real, HDD)
- Vídeos en Sway (019, tarea 13: #135 y #136, sin probar) y copiar y descargar en Sway (020, tarea 8). Decide si hace falta una spec de `ffmpeg`.
- 10 000 fotos reales (cierre de F1); Explorar (021, tarea 9); 022 (15), 023 (13), 024 (11), 025 (11), 026, 027 y 028 (13) con la biblioteca del disco, comparando con `capturas/`.
- Miniatura de vídeo en Linux, macOS y Windows tras #243 (cabecera `Origin`; se ve con `MNEMOS_REGISTRO_VIDEO=1`) y las medidas de la guía (#248).
- F11 y tema oscuro (013), exportar varias (017), editor (009), ediciones compartidas (018), papelera (015), etiquetas y álbumes (016, 014), acceso directo (012), Takeout (007), portátil en Windows y macOS (005), AppImage en Sway.

## Pendientes / ideas aparcadas
- `mnemos verificar` no atiende `Ctrl+C` (retoma al relanzar): ver la decisión 005 (propuesta).
- Seguridad: lo de la revisión 0.5 está en los PR (`docs/seguridad/2026-12-revision-0.5.md`, «Estado»). Resto: `orden_mostrar` (`copiar.rs`) pasa `explorer /select,` con `.arg()`, no con `raw_arg`; `verify.rs` lee `.mnemos/comprobacion.json` sin tope; al restaurar no se exigen las tablas propias ni se rechazan disparadores o vistas ajenos; la CLI no escapa U+202E y corta la huella por bytes en `print_duplicates`; `rustix` 1.1.5 tiene RUSTSEC-2026-0486 (unsound; `cargo update -p rustix`).
- Decisiones 006–012 (propuestas, #246, #247): deny.toml, rust-version 1.94, abrir en Windows, SvelteKit 3, EXIF tolerante, Papelera por pila, fotos desaparecidas.
- Papelera: deshacer un «Restaurar» reinicia el plazo de 30 días. Specs: casillas de rendimiento sin marcar en 022–028 (ya medidas); la 014 no tiene fila en `docs/rendimiento.md`; la 027 tiene tres criterios sin marcar.
- Interfaz: `Editor.svelte` y `EtiquetasFoto.svelte` usan colores escritos a mano en lugar de los tokens `--visor-*`. Herramientas: falta una orden que guarde la vista previa RAW entera y un registro de tiempos en la app; el clip de movimiento falla si un limpiador de `/tmp` borra su carpeta con la app abierta.
- Revelado de RAW (F3; hoy, vista previa incrustada). HEIC y AVIF (spec 002, tarea 14; decisión 004, aplazada). Caché en disco de vistas grandes si la precarga se queda corta.
- Revisar e instalar las skills de `docs/skills.md`.
- Después de la 1.0: mapa sin conexión, panorámicas 360°, solo lectura, etiquetas jerárquicas, aprendizaje automático local, Android.
