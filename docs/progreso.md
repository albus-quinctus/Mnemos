# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (7 dic 2026)
- **F0** cerrada el 2026-10-25 (PR #2).
- **F1** (0.1 alfa) con todas sus specs fusionadas (001 a 005). Falta su criterio de salida: 10 000 fotos reales fluidas desde el HDD, medidas dentro de Tauri (`docs/rendimiento.md`), y publicar la 0.1 alfa.
- **F2 y F3**: fusionadas las specs 006 a 021 (selección, Takeout, exportar, editor, duplicados exactos, Detalles y fecha a mano, acceso directo, Ajustes y F11, álbumes, papelera, etiquetas, exportar varias, aviso de ediciones compartidas, vídeos, copiar y descargar, Explorar fase A).
- **Cimientos e Immich (022, 023, 024)**: núcleo, Tauri e interfaz fusionados en `develop` (PR #147 a #183). Solo falta la prueba de Paulo con la biblioteca real.

## Plan en curso: cimientos y funciones inspiradas en Immich
Orden acordado el 23 nov. Las migraciones se aplican por posición, no por número: el orden en `MIGRATIONS` es 0001…0016, 0019, 0018, 0017.

| Spec | Contenido | Migración | Estado |
|---|---|---|---|
| 022 | Cimientos: copias de la base, restaurar, hora local de captura, comprobar biblioteca | 0016, 0017 | Hecha salvo la prueba de Paulo (tarea 15). Incluye `mnemos copias`, `mnemos restaurar` y `mnemos verificar`, y en Ajustes la sección «Biblioteca» (copias, restaurar, comprobar, vista «Con problemas») y la pantalla de base dañada |
| 023 | Pilas (RAW+JPEG, ráfagas, «-editado») | 0018 | Hecha salvo la prueba de Paulo (tarea 13): insignia, selección, visor, vista de la pila, «Usar como portada», marca en Duplicados |
| 024 | Filtros de búsqueda (y lectura de XMP) | 0019 | Hecha salvo la prueba de Paulo (tarea 11). **Sin estrellas**: Paulo decidió el 6 dic no tener valoración con estrellas y se quitó también del núcleo (#176). Las columnas `rating` y `rating_source` de la 0019 se quedan en la base sin usar. Panel de filtros, cámara y objetivo, recarga de las vistas al leer los metadatos |
| 025 | Live Photos y fotos con movimiento | 0020 | Espera la prueba de vídeos en Sway |
| 026 | Lugares sin conexión (Explorar fase B) y cola de trabajos | — | F4, después |
| 027 | Duplicados parecidos | — | F4, después |
| 028 | Diapositivas, carpetas y archivos grandes | — | F4, después |

**Siguiente paso:** que Paulo pruebe 022, 023 y 024 con el disco real y la interfaz contra las capturas (no se pudo abrir la app de escritorio para compararlas). Después, la prueba de vídeos en Sway decide si hace falta una spec de `ffmpeg` antes de la 025.

Decisiones de Paulo: 7 copias diarias de la base (23 nov); las acciones sobre una pila afectan a toda la pila (salvo dentro de ella); «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; sin valoración con estrellas (6 dic).

## Pruebas de Paulo pendientes (app real, HDD)
- Vídeos en Sway (spec 019, tarea 13): #135 (registro del error, `MNEMOS_REGISTRO_VIDEO=1`) y #136 (abrir con el programa del sistema) fusionados el 24 nov sin probar. Su resultado decide si hace falta una spec de `ffmpeg` antes de la 025.
- Explorar (spec 021, tarea 9).
- 10 000 fotos reales (cierre de F1).
- 022 (tarea 15), 023 (tarea 13) y 024 (tarea 11) con la biblioteca del disco: copias, restaurar y comprobar; pilas; filtros. Comparar la interfaz con las capturas de `capturas/`.
- Copiar y descargar en Sway (spec 020, tarea 8).
- F11 y tema oscuro en Sway (013), exportar varias (017), editor (009), aviso de ediciones compartidas (018), papelera (015), etiquetas y álbumes (016, 014), acceso directo en Linux y Windows (012), metadatos del Takeout (007), versión portátil en Windows y macOS (005), AppImage con doble clic en Sway.

## Pendientes / ideas aparcadas
- `mnemos verificar` no atiende `Ctrl+C` por su cuenta (no hay crate de señales sin red): la vuelta se guarda foto a foto y se retoma al relanzar. Añadir el manejo de la señal cuando se pueda.
- Vaciar la Papelera a los 30 días actúa por foto (`Alcance::Foto`), no por pila.
- Crear `tests/fixtures/` con imágenes de ejemplo sin datos personales.
- Decidir qué hacer con las fotos desaparecidas (hoy solo se cuentan).
- Revelado de RAW (F3); hoy solo se usa la vista previa incrustada.
- HEIC y AVIF (tarea 14 de la spec 002, decisión 004).
- Caché en disco de vistas grandes para el visor, si la precarga se queda corta (puede entrar en la 022 si la prueba de 10 000 fotos lo pide).
- Medir las miniaturas JPEG con fotos reales del HDD (`medir_miniaturas`).
- Probar el extractor de vistas previas con RAW reales de cada marca (ARW, PEF, SRW, ORF antiguos).
- Pasar a SvelteKit 3: el aviso GHSA-3r8g-jcqq-3p5j (solo servidor, la app es estática) se omite en `pnpm audit` hasta entonces (PR #138, fusionado). Quedan además fallos leves de `@sveltejs/kit` y `cookie` que solo afectan al servidor.
- Revisar e instalar las skills de `docs/skills.md`.
- Después de la 1.0: mapa sin conexión, panorámicas 360°, modo solo lectura, etiquetas jerárquicas, aprendizaje automático local, prueba en Android.
