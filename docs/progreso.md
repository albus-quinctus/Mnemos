# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (8 dic 2026)
- **F0** cerrada el 2026-10-25. **F1** (0.1 alfa): specs 001–005 fusionadas; falta su criterio de salida (10 000 fotos reales fluidas desde el HDD, `docs/rendimiento.md`) y publicar la 0.1 alfa (guía en la rama `docs/preparar-0-1`).
- **F2 y F3**: specs 006–021 fusionadas. **022–028** implementadas en `develop`; faltan las pruebas de Paulo.
- `develop` va 888 commits por delante de `main` (`git rev-list --count origin/main..origin/develop`; `main` = commit inicial). Sin etiquetas; versión 0.0.1.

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

## Sesión del 8 dic
- Fusionados (`develop` en `49f1195`, CI en verde): #231 `docs/estado-8-dic` (specs 025–028 al día), #230 `docs/seguridad-revision-0-5` (revisión previa a la 0.5: 2 altas, 4 bajas, 4 informativas), #229 `test/fixtures-basicos` (PNG, orientación 6, tildes y emoji, EXIF roto).
- Ramas sin PR (por abrir, en orden de fusión; las tres primeras, de `22a2d47`, entran sin conflictos): `fix/seguridad-huella-rutas` (S-02, huella sin validar en rutas de miniaturas, recetas y Papelera), `fix/seguridad-abrir-con-windows` (S-01, `cmd /C start` → `explorer`), `chore/actualiza-dependencias` (parches y menores; arregla avisos de `kamadak-exif`, `@sveltejs/kit` y `adapter-static`), `test/rendimiento-025-028` (10 000 fotos, dentro de objetivo), `docs/preparar-0-1` (CHANGELOG y guía), `docs/005-senal-ctrl-c` (decisión 005 propuesta). Las dos últimas, quizá sin terminar.

**Siguiente paso:** que Paulo revise y fusione esas ramas en orden, apruebe las capturas de la 025 y haga las pruebas con el disco real (022–028 y 10 000 fotos para cerrar la F1). Después, publicar la 0.1 alfa con la guía.

Decisiones de Paulo: 7 copias diarias de la base (23 nov); las acciones sobre una pila afectan a toda la pila (salvo dentro de ella); «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; sin valoración con estrellas (6 dic).

## Pruebas de Paulo pendientes (app real, HDD)
- Vídeos en Sway (019, tarea 13: #135 y #136, sin probar) y copiar y descargar en Sway (020, tarea 8). Decide si hace falta una spec de `ffmpeg`.
- 10 000 fotos reales (cierre de F1); Explorar (021, tarea 9); 022 (15), 023 (13), 024 (11), 025 (11), 026, 027 y 028 (13) con la biblioteca del disco, comparando con `capturas/`.
- F11 y tema oscuro (013), exportar varias (017), editor (009), ediciones compartidas (018), papelera (015), etiquetas y álbumes (016, 014), acceso directo (012), Takeout (007), portátil en Windows y macOS (005), AppImage en Sway.

## Pendientes / ideas aparcadas
- `mnemos verificar` no atiende `Ctrl+C` (retoma al relanzar): ver la decisión 005 (propuesta).
- Seguridad: S-03 a S-10 sin arreglar (`docs/seguridad/2026-12-revision-0.5.md`); endurecer la base (`trusted_schema=OFF`, dañada si hay huellas no válidas).
- La CI de Windows no ejecuta las pruebas de `mnemos-desktop`.
- Visor en tema claro: «Incluir el movimiento» usa el acento del tema claro sobre el menú oscuro.
- Con un EXIF dañado se descarta todo, también la orientación ya leída.
- `deny.toml`: RUSTSEC-2024-0370 ya no aparece en cargo-deny 0.22 (¿`unmaintained = "all"` o quitarla?). Tauri 2.13 pide `rust-version` 1.92+ (hoy 1.90).
- La spec 027 aún dice que la tarea 7 espera aprobar capturas (aprobadas el 8 dic).
- Papelera a los 30 días por foto (`Alcance::Foto`), no por pila. Fotos desaparecidas: decidir qué hacer (hoy solo se cuentan). Revelado de RAW (F3; hoy, vista previa incrustada). HEIC y AVIF (spec 002, tarea 14; decisión 004).
- Caché en disco de vistas grandes si la precarga se queda corta. Medir miniaturas JPEG (`medir_miniaturas`) y vistas previas RAW (ARW, PEF, SRW, ORF) con fotos reales.
- SvelteKit 3: GHSA-3r8g-jcqq-3p5j (solo servidor) se omite en `pnpm audit` hasta entonces (#138).
- Revisar e instalar las skills de `docs/skills.md`.
- Después de la 1.0: mapa sin conexión, panorámicas 360°, solo lectura, etiquetas jerárquicas, aprendizaje automático local, Android.
