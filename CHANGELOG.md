# Registro de cambios

Los cambios notables de MNEMOS se anotan aquí. El formato sigue
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones,
[Versionado Semántico](https://semver.org/lang/es/). Cada apartado remite a su
spec en `docs/specs/`. Cómo se publica una versión: `docs/guias/publicar-una-version.md`.

## [Sin publicar]

Lo que hay hoy en `develop` y saldrá como **0.1.0 alfa**. Primera versión:
todo es nuevo. Los originales nunca se modifican, mueven ni borran (salvo al
vaciar la Papelera), y todo funciona sin conexión y sin cuentas.

### Añadido

- **001 · Importar e indexar.** Copia las fotos a la biblioteca comprobando
  cada copia, sin tocar la carpeta de origen; detecta las que ya estaban.
- **002 · Miniaturas, cuadrícula y visor.** Cuadrícula fluida por días y visor
  a pantalla completa; acepta fotos de móviles, cámaras y la vista previa de RAW.
- **003 · Búsqueda básica.** Buscar por nombre de archivo, carpeta o fecha.
- **004 · Fecha de captura.** Las fotos se ordenan por el día en que se
  hicieron, también las de Google Takeout.
- **005 · Versión portátil.** Un zip que se descomprime en la raíz del disco y
  se abre con doble clic en Windows, macOS y Linux, sin instalar nada.
- **006 · Selección, favoritos y archivo.** Selección múltiple, Favoritos,
  Archivo para apartar fotos sin borrarlas y título para cada día.
- **007 · Metadatos de Google Takeout.** Conserva descripciones, lugar,
  favoritas, archivadas y álbumes de Google Fotos.
- **008 · Exportar una foto.** Sacar una foto del visor, tal cual o más pequeña.
- **009 · Editor no destructivo.** Recortar y girar; la edición se guarda
  aparte y siempre se puede volver al original.
- **010 · Duplicados exactos.** Muestra las fotos repetidas byte a byte; no
  borra nada.
- **011 · Panel de información y fecha a mano.** Cámara y ajustes en
  Detalles; corregir la fecha de una foto.
- **012 · Acceso directo en el equipo.** «Añadir a este equipo» pone MNEMOS en
  el menú de aplicaciones.
- **013 · Ajustes y pantalla completa.** Tema claro u oscuro y `F11`.
- **014 · Álbumes.** Crear álbumes, añadirles fotos y abrirlos, incluidos los del Takeout.
- **015 · Papelera.** Las fotos borradas se recuperan durante 30 días; también
  se pueden eliminar para siempre al momento.
- **016 · Etiquetas.** Poner palabras a las fotos y buscarlas por ellas.
- **017 · Exportar varias fotos a la vez.** Exportar toda una selección.
- **018 · Aviso de ediciones compartidas.** Avisa al editar una foto que tiene
  copias idénticas y deja elegir.
- **019 · Vídeos.** Los vídeos entran en la biblioteca, se ven en la cuadrícula
  y se reproducen en el visor (lo que reproduzca el sistema).
- **020 · Copiar, descargar y «Guardar como».** Copiar al portapapeles, bajar a
  Descargas o guardar donde se elija.
- **021 · Explorar.** Recuerdos de estas fechas en otros años y colecciones
  (vídeos, capturas, panorámicas, lo último importado…).
- **022 · Cimientos de conservación.** Copias diarias de la base de datos y
  restaurar; hora local de captura; comprobar que ningún original se ha dañado.
- **023 · Pilas.** RAW+JPEG, ráfagas y versiones editadas se ven como una sola
  tarjeta.
- **024 · Filtros de búsqueda.** Combinar texto con filtros (tipo, cámara,
  fechas, favoritas, álbum…) y leer descripción y palabras clave de XMP. Sin
  valoración con estrellas: se descartó el 6 dic.
- **025 · Live Photos y fotos con movimiento.** La foto y su vídeo corto se ven
  como una sola foto que se mueve cuando se pide.
- **026 · Lugares sin conexión.** Ciudad de cada foto con coordenadas, fila
  «Lugares» en Explorar y búsqueda por lugar, sin Internet.
- **027 · Duplicados parecidos.** Agrupa fotos casi iguales para decidir qué
  hacer con ellas.
- **028 · Diapositivas, carpetas y archivos grandes.** Pase de diapositivas
  (`F5`), vista por carpetas de la biblioteca y de origen, y colección
  «Archivos grandes».

### Seguridad

- Vaciar la Papelera, las miniaturas y las ediciones comprueban la huella de
  cada foto antes de construir una ruta: una base de datos manipulada ya no
  puede borrar ni escribir archivos fuera de la biblioteca (S-02, #232).
- En Windows, «Abrir con otra aplicación» ya no pasa por `cmd`: un nombre de
  archivo con `&` o `|` no puede ejecutar órdenes (S-01, #233).
- Dependencias al día, con arreglos de seguridad en el lector EXIF
  (`kamadak-exif`) y en SvelteKit (#234).
- Revisión completa en `docs/seguridad/2026-12-revision-0.5.md`.

### Pendiente y problemas conocidos

- **Sin probar todavía en el equipo real** (disco y app de escritorio del
  dueño): 005 (Windows y macOS), 007, 008, 009, 012 (Linux y Windows), 013,
  014, 015, 016, 017, 018, 019 (vídeos en Sway), 020, 021, 022, 023, 024, 025
  y 028. Las pruebas automáticas sí pasan.
- **Criterio de salida de la 0.1:** 10 000 fotos reales fluidas desde el HDD
  externo, aún sin medir.
- HEIC y AVIF aplazados (decisión 004): no tienen miniatura.
- Los RAW solo muestran su vista previa incrustada; no hay revelado.
- Los vídeos dependen de lo que reproduzca el sistema; llevar `ffmpeg` dentro
  se decidirá tras la prueba real.
- La app no está firmada: Windows y macOS avisarán al abrirla la primera vez.
- `mnemos verificar` no atiende `Ctrl+C` (retoma donde lo dejó al relanzarlo).
- Las fotos que desaparecen del disco solo se cuentan.

[Sin publicar]: https://github.com/albus-quinctus/Mnemos/commits/develop
