# Progreso

> Lo primero que se lee en cada sesión. Mantener corto: estado, siguiente paso y pendientes. El detalle de cada funcionalidad está en su spec (`docs/specs/`).

## Estado (4 dic 2026)
- **F0** cerrada el 2026-10-25 (PR #2).
- **F1** (0.1 alfa) con todas sus specs fusionadas (001 a 005). Falta su criterio de salida: 10 000 fotos reales fluidas desde el HDD, medidas dentro de Tauri (`docs/rendimiento.md`), y publicar la 0.1 alfa.
- **F2 y F3**: fusionadas las specs 006 a 021 (selección, Takeout, exportar, editor, duplicados exactos, Detalles y fecha a mano, acceso directo, Ajustes y F11, álbumes, papelera, etiquetas, exportar varias, aviso de ediciones compartidas, vídeos, copiar y descargar, Explorar fase A). Las migraciones 0016 a 0020 están reservadas (tabla de abajo).

## Plan en curso: cimientos y funciones inspiradas en Immich
Orden acordado el 23 nov. Los números de migración están reservados para que las specs puedan avanzar en paralelo.

| Spec | Contenido | Migración | Estado |
|---|---|---|---|
| 022 | Cimientos: copias de la base, restaurar, hora local de captura, comprobar biblioteca | 0016, 0017 | En curso. Hechos el núcleo y la CLI de 1–10 y la 14: hora local, copias y retención, base dañada, restaurar (`mnemos copias` y `mnemos restaurar`), 0017 y `verify`, `mnemos verificar`, originales intactos. Falta la interfaz (pantalla de base dañada de la 6, 12–13), que espera las capturas de la 11, y la prueba de Paulo (15) |
| 023 | Pilas (RAW+JPEG, ráfagas, «-editado») | 0018 | En curso. Hechas 2–7 y 12 en el núcleo: agrupación, regla de pilas en vistas y búsqueda, vista de la pila y recuentos, alcance de las acciones, salir de la pila, copia apilada, originales intactos. La 8 (Tauri) está en #167 y #173, abiertos para Paulo. Falta la interfaz (9–11), que espera las capturas de la 1, y la prueba de Paulo (13) |
| 024 | Filtros de búsqueda y estrellas (XMP de solo lectura) | 0019 | En curso. Hechas 2–5, 8 y 10 en el núcleo. La parte de Tauri de 6 y 9 está en #160 y #163, abiertos para Paulo. La interfaz (6, 7, 9) espera las capturas de la 1, y luego la prueba de Paulo (11) |
| 025 | Live Photos y fotos con movimiento | 0020 | Espera la prueba de vídeos en Sway |
| 026 | Lugares sin conexión (Explorar fase B) y cola de trabajos | — | F4, después |
| 027 | Duplicados parecidos | — | F4, después |
| 028 | Diapositivas, carpetas y archivos grandes | — | F4, después |

Sesión del 4 dic: fusionados en `develop` #155, #157, #158, #159, #161, #162, #164, #165, #166, #168, #169, #170, #171, #172 y #174. Quedan abiertos para Paulo los de Tauri (#160, #163, #167, #173) y este de documentación. Las migraciones se aplican por posición, no por número: hoy el orden en `MIGRATIONS` es 0001…0016, 0019, 0018, 0017.

**Siguiente paso:** revisar y fusionar #160, #163, #167 y #173 (en ese orden: #163 va encima de #160 y #173 encima de #167), aprobar las capturas y empezar la interfaz de 022, 023 y 024.

Decisiones de Paulo (23 nov): 7 copias diarias de la base; las acciones sobre una pila afectan a toda la pila; «Guardar como copia» apila la copia con su original; las palabras clave del XMP se importan como etiquetas; estrellas en las miniaturas.

## Capturas esperando la aprobación de Paulo
Están en la carpeta del proyecto (`capturas/`), en claro y oscuro:
- 022, tarea 11 (`022-*.png`): copias, restaurar, comprobar, base dañada.
- 023, tarea 1 (`023-*.png`, prototipo en la rama `feature/023-capturas`): insignia, visor, vista de la pila, avisos.
- 024, tarea 1 (`024-*.png`): estrellas en el visor, selección, filtros, cámara, pastillas, vacío.

## Pruebas de Paulo pendientes (app real, HDD)
- Vídeos en Sway (spec 019, tarea 13): #135 (registro del error, `MNEMOS_REGISTRO_VIDEO=1`) y #136 (abrir con el programa del sistema) fusionados el 24 nov sin probar. Su resultado decide si hace falta una spec de `ffmpeg` antes de la 025.
- Explorar (spec 021, tarea 9).
- 10 000 fotos reales (cierre de F1).
- 022 (tarea 15), 023 (tarea 13) y 024 (tarea 11) con la biblioteca del disco, cuando tengan interfaz.
- Copiar y descargar en Sway (spec 020, tarea 8).
- F11 y tema oscuro en Sway (013), exportar varias (017), editor (009), aviso de ediciones compartidas (018), papelera (015), etiquetas y álbumes (016, 014), acceso directo en Linux y Windows (012), metadatos del Takeout (007), versión portátil en Windows y macOS (005), AppImage con doble clic en Sway.

## Pendientes / ideas aparcadas
- `mnemos verificar` no atiende `Ctrl+C` por su cuenta (no hay crate de señales sin red): la vuelta se guarda foto a foto y se retoma al relanzar. Añadir el manejo de la señal cuando se pueda.
- Comando `valorar` con argumento `alcance` (spec 023): espera a que se fusione #160.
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
