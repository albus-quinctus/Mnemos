# Registro de cambios

Los cambios notables de MNEMOS se anotan aquí. El formato sigue
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones,
[Versionado Semántico](https://semver.org/lang/es/). Cada apartado remite a su
spec en `docs/specs/`. Cómo se publica una versión: `docs/guias/publicar-una-version.md`.

## [Sin publicar]

## [0.1.0-alfa] - 2026-12-22

Primera versión, **alfa**: todo es nuevo. Los originales nunca se modifican,
mueven ni borran (salvo al vaciar la Papelera), y todo funciona sin conexión y
sin cuentas.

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
- **029 · Fotos desaparecidas.** Si una carpeta se mueve a mano dentro del
  disco, sus fotos se reubican sin perder favoritos, álbumes ni pilas; las que
  ya no están se pueden olvidar sin borrar ningún archivo.
- **030 · Registro de tiempos.** Con `MNEMOS_REGISTRO_TIEMPOS=1` la app anota
  cuánto tarda en abrir, pintar la cuadrícula y abrir el visor.
- Las fotos con el EXIF dañado conservan las etiquetas que se pueden leer
  (fecha, cámara).
- En la terminal, `mnemos verificar` atiende `Ctrl+C` y `mnemos vista-previa`
  guarda la vista previa JPEG de un RAW.

### Arreglado (diciembre, tras las pruebas en el equipo real)

- **Vídeos en Linux.** El reproductor de WebKit no leía `mnemos://`: los
  vídeos se sirven ahora con un servidor local en `127.0.0.1` en los tres
  sistemas, con clave por sesión y solo para la propia app (#277, #289). Ya no
  se guardan miniaturas de vídeo negras (#278).
- **Arranque de vídeo más rápido en la AppImage.** El registro de GStreamer se
  conserva entre sesiones (#280, #282) y su carpeta de enlaces queda privada
  (#290).
- **HEVC 4K por hardware.** La AppImage usa VA-API cuando el sistema lo tiene
  y vuelve a software si no; `MNEMOS_SIN_ACELERACION_VIDEO=1` lo desactiva
  (#283).
- Un vídeo en pausa varios minutos ya no se corta (#293), y al saltar en un
  vídeo terminado sigue reproduciendo solo; si se había pausado a mano, se
  queda en pausa (#295).
- **Vídeos grandes que se quedaban parados tras saltar en Linux.** El
  reproductor de Ubuntu 22.04 que llevaba la AppImage (GStreamer 1.20) dejaba
  el vídeo sin datos tras un salto. La AppImage se monta ahora en Ubuntu 24.04
  (GStreamer 1.24, WebKitGTK 2.52): 24 de 24 saltos bien en un vídeo de
  2,3 GB. Además, el visor reabre solo en el mismo punto un vídeo que se queda
  parado más de 4 s (#299, #300).
- **Miniaturas de vídeo con decodificación por hardware en Linux.** Con
  VA-API, las miniaturas de los vídeos recién importados salían con ruido gris
  o en verde liso. Ahora la AppImage fija `WEBKIT_GST_DISABLE_GL_SINK=1` (los
  vídeos siguen por hardware) y un fotograma liso no se guarda como miniatura
  (#308).
- **Windows: «Añadir a este equipo» y «Mostrar en la carpeta».** El botón
  para crear los accesos directos no aparecía, y «Mostrar en la carpeta»
  después de exportar a la raíz de una unidad (`E:\`) abría Documentos
  (#310).
- El visor enseña la edición al volver a abrir la foto en la misma sesión
  (#285).
- Detalles de la interfaz: miniatura de la tira tras editar, filtro de fechas
  vacío (#286, #288), archivar una foto ya archivada, botón «Exportar» con la
  ventana a media pantalla, diálogos ocultos en pantalla completa y `Ctrl+A`
  en la cuadrícula (#286).
- Una base de datos con las tablas de estadísticas de `ANALYZE` ya no se toma
  por dañada (#292).
- Importar una carpeta que está en el disco junto a `Originales/`, como el
  Takeout, ya no se rechaza (#276).

### Cambiado

- Exportar y «Guardar como» pueden escribir dentro del disco de la
  biblioteca, salvo en `Originales/` y `.mnemos/`, que se rechazan con un
  aviso claro (#294).

### Seguridad

- Vaciar la Papelera, las miniaturas y las ediciones comprueban la huella de
  cada foto antes de construir una ruta: una base de datos manipulada ya no
  puede borrar ni escribir archivos fuera de la biblioteca (S-02, #232).
- En Windows, «Abrir con otra aplicación» ya no pasa por `cmd`: un nombre de
  archivo con `&` o `|` no puede ejecutar órdenes (S-01, #233).
- Dependencias al día, con arreglos de seguridad en el lector EXIF
  (`kamadak-exif`) y en SvelteKit (#234).
- Servidor de vídeos, arranque en Linux y empaquetado endurecidos: CSP más
  estricta y navegación limitada a la propia app (#289).
- Auditoría de dependencias de la versión (`cargo deny check` y `pnpm audit`,
  17 dic): sin avisos de seguridad, licencias ni orígenes; solo crates
  repetidas en distintas versiones, que se dejan como aviso.
- Revisión completa y lo que queda fuera de la 0.1 en
  `docs/seguridad/2026-12-revision-0.5.md` (#291).

### Pendiente y problemas conocidos

- **Windows** se ha probado a mano en un MiniPC con Windows 11: importar,
  cuadrícula, visor, vídeos, copiar, exportar, «Mostrar en la carpeta», los
  accesos directos y el tema. Lo probado está en
  `docs/guias/lista-de-pruebas.md`.
- **macOS: solo compilado, sin probar en un equipo real.** El CI lo compila y
  pasa las pruebas automáticas, pero nadie lo ha abierto aún. Si tienes un
  Mac, descomprime el zip en la raíz de un disco de prueba (nunca con tu
  biblioteca real) y cuéntanos qué pasa.
- **Linux** se ha probado a mano en un ThinkPad T480 (Debian Trixie + Sway,
  WebKitGTK 2.54 en el sistema; la AppImage lleva la 2.52 de Ubuntu 24.04)
  con el disco externo del dueño (exFAT). Lo probado está en
  `docs/guias/lista-de-pruebas.md`, también la AppImage del CI, el acceso
  directo en el menú de aplicaciones (012) y las diapositivas de un recuerdo.
  Falta: Live Photos de un móvil real (025 solo se probó con una pareja hecha
  a mano).
- **La AppImage de Linux necesita glibc 2.39 o posterior** (Ubuntu 24.04,
  Debian 13, Fedora 40 o más nuevos): no arranca en Ubuntu 22.04, Debian 12
  ni Linux Mint 21. Si la necesitas en uno de esos, cuéntanoslo.
- **Criterio de salida de la 0.1 (F1):** medido con una réplica de 10 000
  fotos reales (1 363 originales del dueño copiadas en 8 vueltas, 11 GB) en el
  HDD externo:

  | Medida | En frío (disco recién enchufado) | Con caché templada |
  |---|---|---|
  | Abrir la biblioteca | 3 866 ms | 138 ms |
  | Primera página de la cuadrícula | 10 ms | 14 ms |
  | Primera cuadrícula pintada, desde la apertura | 1 727 ms | 384 ms |
  | Visor, primera foto (6,2–6,6 MB) | 296 ms | 75 ms (6 ms las siguientes) |
  | Buscar entre las 10 000 y Explorar | < 0,5 s | < 0,3 s y < 0,5 s |
  | Memoria (app + motor web) | 240 + 430 MB | 230–250 + 400–620 MB, estable |

  Desplazarse a ritmo normal va sin trabas (en frío, 2 de 15 capturas con
  huecos aún por llenar); muy rápido deja celdas vacías un momento. Indexar
  las 10 000 tardó 5 min 26 s y sus miniaturas 19 min 24 s, sin fallos. Los
  fps no se pudieron medir (`WEBKIT_SHOW_FPS` no pinta nada en ese
  WebKitGTK).
- HEIC y AVIF aplazados (decisión 004): no tienen miniatura.
- Los RAW solo muestran su vista previa incrustada; no hay revelado.
- Los vídeos usan lo que reproduzca el sistema. En Linux, la AppImage lleva
  dentro GStreamer con las bibliotecas de FFmpeg (libav) de Ubuntu 24.04; no se
  lleva el programa `ffmpeg`.
- La app no está firmada: Windows y macOS avisarán al abrirla la primera vez.
- Detalles que se arreglarán en la 0.1.1: una vez abierta una biblioteca no
  hay forma visible de abrir otra; en el primer arranque la bienvenida no
  propone la carpeta `MNEMOS/` junto al ejecutable; el clic derecho en la
  cuadrícula enseña el menú del motor web, en inglés; «Volver al original»
  solo está en el panel de versiones del visor; un clic simple en el icono de
  movimiento de una Live Photo no la reproduce (sí manteniéndolo pulsado);
  una pareja separada no se puede volver a unir; en Windows, al arrancar con
  el tema oscuro se ve un destello blanco, y `Esc` no cierra el visor después
  de pulsar la barra de un vídeo. Además: en el filtro de fechas, al escribir
  una fecha a mano las partes no avanzan solas; `Ctrl+A` dentro del buscador
  no selecciona su texto; en Windows, «Mostrar en la carpeta» abre la carpeta
  correcta pero a veces no marca la foto; una vez, al exportar con movimiento,
  salió «Error de entrada/salida (os error 2)» y no se ha podido repetir; las
  miniaturas de vídeo con ruido guardadas con una versión de desarrollo
  anterior no se rehacen solas.
- El aviso de Windows SmartScreen no se ha podido comprobar con un zip bajado
  desde el navegador: si sale, sigue los pasos de «Descargar y usar».

[Sin publicar]: https://github.com/albus-quinctus/Mnemos/compare/v0.1.0-alfa...develop
[0.1.0-alfa]: https://github.com/albus-quinctus/Mnemos/releases/tag/v0.1.0-alfa
