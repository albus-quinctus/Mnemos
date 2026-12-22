# Lista de pruebas en el equipo real (develop, 15 dic 2026)

Versión que se prueba: `develop` en `7ffd8aa` (último cambio: PR #276, importar con la biblioteca en la raíz del disco). No queda ningún PR abierto: todo lo de las specs 001–030 está fusionado. Lo que falta es tu prueba en el equipo real.

**Cómo guardar las capturas.** Nómbralas con el código del punto (por ejemplo `B3-takeout-resumen.png`) y guárdalas en `capturas/`. Si algo falla, anota además lo que diga la terminal (lanza siempre la app desde terminal, ver A2). Con una captura por punto basta salvo donde pido más.

Marca cada punto con ✅ (va bien), ⚠️ (va, pero algo raro) o ❌ (falla).

---

## A. Preparar (antes de nada)

- [ ] **A1. Bajar la AppImage de develop.** En [la ejecución «Versión portátil» de 7ffd8aa](https://github.com/albus-quinctus/mnemos/actions/runs/49172576784) descarga `ejecutable-Linux` (o `MNEMOS-portatil`, que trae Linux, Windows y macOS juntos). Cópiala a la raíz del disco como `MNEMOS-linux.AppImage` (sustituye la de noviembre) y dale permiso: `chmod +x`.
  *Captura:* ninguna; anota solo si la descarga y el `chmod` fueron bien.
- [ ] **A2. Lanzar siempre desde terminal**, con los dos registros puestos, y guardando la salida:
  ```bash
  cd /media/lilith/FOTOS
  MNEMOS_REGISTRO_TIEMPOS=1 MNEMOS_REGISTRO_VIDEO=1 ./MNEMOS-linux.AppImage 2>&1 | tee ~/mnemos-prueba-$(date +%F).txt
  ```
  *Resultado esperado:* la app abre en Sway sin cerrarse. *Captura:* la ventana recién abierta. Al final de la sesión, guarda el `.txt`.
- [ ] **A3. Copia de seguridad de `.mnemos/`** (con la app cerrada), por si algo sale mal:
  `rsync -a /media/lilith/FOTOS/.mnemos/ ~/copia-mnemos-antes-de-probar/`
- [ ] **A4. Mira la Papelera antes de abrir** la biblioteca vieja si la usas: al abrir, la app borra para siempre lo que lleva más de 30 días en ella.

> Nota: la guía `docs/guias/medir-en-el-equipo-real.md` todavía usa `/media/lilith/FOTOS/MNEMOS`. Ahora la biblioteca está en la raíz: cambia esas rutas por `/media/lilith/FOTOS`. Como no tienes `sudo`, en vez de vaciar la caché desenchufa y vuelve a enchufar el disco.

## B. Importar (biblioteca en la raíz del disco, PR #276)

- [ ] **B1. Importar el Takeout que está dentro del disco.** Importar → elegir la carpeta del Takeout dentro de `FOTOS/`.
  *Esperado:* ya **no** sale «está dentro de la biblioteca»; empieza a importar. *Captura:* `B1` el diálogo de importar en marcha (barra de progreso).
- [ ] **B2. Rechazo correcto.** Intenta importar `FOTOS/Originales` o `FOTOS/.mnemos`.
  *Esperado:* lo rechaza con un aviso claro. *Captura:* `B2` el aviso.
- [ ] **B3. Resumen al terminar.** *Esperado:* número de fotos y vídeos importados (en noviembre fueron 1 401 fotos y 146 vídeos), sin errores raros. *Captura:* `B3` el resumen.
- [ ] **B4. Metadatos del Takeout (spec 007).** Abre una foto que en Google tenga descripción y ubicación → panel Detalles (`i`).
  *Esperado:* descripción, fecha correcta y lugar. *Captura:* `B4` visor con Detalles abierto.
- [ ] **B5. Archivados.** Ve a Archivo. *Esperado:* el mismo número que Google (87, contando los 14 vídeos). *Captura:* `B5` cabecera de Archivo con el número.
- [ ] **B6. Álbumes del Takeout.** Ve a Álbumes. *Esperado:* los 13 álbumes, con sus fotos. *Captura:* `B6` la lista.
- [ ] **B7. Etiquetas desde XMP (spec 024).** Si alguna foto tenía palabras clave (Lightroom, digiKam, Windows), deben salir como etiquetas. *Captura:* `B7` si encuentras alguna.

## C. Fotos y cuadrícula

- [ ] **C1. Línea de tiempo fluida.** Desplázate rápido de arriba abajo, usa la barra de meses. *Esperado:* sin tirones ni huecos grises largos. *Captura:* `C1` la cuadrícula a mitad de desplazamiento.
- [ ] **C2. Hora local (spec 022).** Busca una foto hecha de noche (23:00–01:00). *Esperado:* sale en el día que marcaba la cámara, no en el siguiente. *Captura:* `C2` visor con Detalles mostrando la hora.
- [ ] **C3. Selección, favoritos y archivar (spec 006).** Selecciona varias, márcalas como favoritas, archívalas y deshaz. *Captura:* `C3` barra de selección.
- [ ] **C4. Título de un día.** Pon título a un día y comprueba que se queda al reabrir. *Captura:* `C4`.
- [ ] **C5. Búsqueda y filtros (spec 024).** Busca un texto y abre «Filtros»: tipo (solo vídeos), cámara, fechas, favoritos, álbum. *Esperado:* combina bien y responde al momento; como la búsqueda, incluye las archivadas (spec 024). No hay estrellas (las quitaste el 6 dic). *Captura:* `C5` panel de filtros con resultados.
- [ ] **C6. Fecha a mano (spec 011).** Cambia la fecha de una foto desde Detalles. *Esperado:* salta a su nuevo día. *Captura:* `C6`.

## D. Visor, copiar y guardar (spec 020)

- [ ] **D1. Copiar imagen** (`Ctrl+C` o menú «Copiar, descargar o exportar»). Pega en otra app (Telegram, LibreOffice, GIMP…). *Esperado:* se pega la foto. En noviembre esto fallaba. *Captura:* `D1` la foto pegada en la otra app.
- [ ] **D2. Descargar** (`Mayús+D`). *Esperado:* aparece en `~/Descargas` sin preguntar. *Captura:* `D2` el aviso de «descargada» y la carpeta.
- [ ] **D3. Guardar como…** (`Ctrl+Mayús+S`). Elige carpeta y nombre en el disco interno. *Esperado:* se guarda ahí. *Captura:* `D3` el diálogo y el aviso final.
- [ ] **D4. Guardar dentro del disco FOTOS.** *Esperado hoy:* lo rechaza, porque la biblioteca ocupa todo el disco. Decidir si está bien o si se quiere poder exportar a, por ejemplo, `FOTOS/Exportadas/` (es una decisión pendiente). *Captura:* `D4` el aviso.
- [ ] **D5. Clic derecho en la foto.** *Esperado:* menú propio de MNEMOS, no el del navegador. *Captura:* `D5`.
- [ ] **D6. «Mostrar en la carpeta».** *Esperado:* abre el gestor de archivos en la carpeta de la foto. *Captura:* `D6`.

## E. Vídeos (spec 019; #135, #136, #243)

- [ ] **E1. Miniaturas de vídeo.** *Esperado:* los vídeos tienen fotograma, no icono genérico. *Captura:* `E1` cuadrícula con vídeos.
- [ ] **E2. Reproducir en el visor (Sway).** Abre un vídeo del Takeout y dale a reproducir. *Esperado:* se ve y se oye. En noviembre no funcionaba. *Captura:* `E2` el vídeo reproduciéndose, y el `.txt` de la terminal (líneas de `MNEMOS_REGISTRO_VIDEO`).
- [ ] **E3. Si no se reproduce:** usa la opción de abrir fuera de MNEMOS que ofrezca el aviso (#136). *Esperado:* se abre en tu reproductor. *Captura:* `E3` el aviso «no se puede reproducir». Con esto decidimos si hace falta ffmpeg o GStreamer.

## F. Live Photos y fotos con movimiento (spec 025)

- [ ] **F1. Insignia de movimiento** arriba a la derecha en fotos de Pixel (`.MP.jpg`) o iPhone. *Esperado:* el vídeo de 3 s ya no sale suelto en la cuadrícula. *Captura:* `F1`.
- [ ] **F2. Reproducir el movimiento** desde el visor. *Captura:* `F2`.
- [ ] **F3. Separar** una pareja y comprobar que el vídeo vuelve a aparecer y no se vuelve a emparejar al reabrir. *Captura:* `F3`.
- [ ] **F4. Exportar con «Incluir el movimiento»** marcado. *Esperado:* en la carpeta salen la foto y su vídeo. *Captura:* `F4` la carpeta de destino.

## G. Pilas (spec 023)

- [ ] **G1. Pilas automáticas.** Busca RAW+JPEG, ráfagas o «-editado» del Takeout. *Esperado:* una tarjeta con número y etiqueta («RAW + JPEG», «Editada», «Ráfaga»). *Captura:* `G1`.
- [ ] **G2. Abrir la pila**, cambiar portada, **Desapilar** y **Apilar** a mano. *Captura:* `G2` dentro de la pila.
- [ ] **G3. Acciones sobre la pila** (archivar, favorito, Papelera) afectan a toda la pila. *Captura:* `G3` el aviso.

## H. Álbumes (014) y Etiquetas (016)

- [ ] **H1. Álbum nuevo**, añadir fotos desde la selección, quitar, renombrar y eliminar el álbum. *Captura:* `H1` dentro del álbum.
- [ ] **H2. Etiquetas:** crear, poner a varias fotos, filtrar, renombrar, unir dos y borrar una. *Captura:* `H2` la pantalla Etiquetas.

## I. Papelera (015)

- [ ] **I1. Enviar a la Papelera** varias fotos y una pila. *Esperado:* desaparecen de Fotos y salen en Papelera con los días que quedan. *Captura:* `I1`.
- [ ] **I2. Restaurar** una. *Esperado:* vuelve a su día con favoritos y álbumes. *Captura:* `I2`.
- [ ] **I3. Vaciar o borrar para siempre** solo con fotos de prueba (las copias del Takeout). *Esperado:* el original desaparece del disco, nada más. *Captura:* `I3` el diálogo de confirmación.

## J. Duplicados exactos (010) y parecidos (027)

- [ ] **J1. Duplicados → exactos.** *Esperado:* grupos de copias idénticas (el Takeout suele traer alguna). *Captura:* `J1`.
- [ ] **J2. Pestaña «Parecidas».** *Esperado:* fotos casi iguales (recompresiones de WhatsApp, ráfagas) lado a lado. *Captura:* `J2`.
- [ ] **J3. «No son parecidas»** quita el grupo y no vuelve al reabrir. **Enviar a la Papelera** desde Parecidas mueve solo esa foto. *Captura:* `J3`.

## K. Editor (009) y aviso de ediciones compartidas (018)

- [ ] **K1. Editar** una foto: recortar, girar, ajustes. Guardar. *Esperado:* la cuadrícula enseña la versión editada con el lápiz; el original intacto. *Captura:* `K1` editor y `K1b` la cuadrícula.
- [ ] **K2. Volver al original / descartar.** *Captura:* `K2`.
- [ ] **K3. Guardar como copia.** *Esperado:* la copia queda apilada con su original. *Captura:* `K3`.
- [ ] **K4. Aviso de duplicados (018).** Edita una foto que tenga una copia exacta. *Esperado:* aviso de que la edición se comparte con la otra copia. *Captura:* `K4` el aviso.

## L. Exportar (008) y exportar varias (017)

- [ ] **L1. Exportar una** foto editada a una carpeta del disco interno. *Captura:* `L1`.
- [ ] **L2. Exportar varias** desde la barra de selección (unas 50). *Esperado:* barra de progreso, resumen final; prueba también Cancelar a mitad. *Captura:* `L2` progreso y `L2b` resumen.

## M. Explorar (021) y Lugares (026)

- [ ] **M1. Explorar** en el menú lateral. *Esperado:* recuerdos «Hace N años», Vídeos, Capturas, Panorámicas, Recientes, Archivos grandes. *Captura:* `M1` la pantalla entera.
- [ ] **M2. Fila «Lugares».** Puede tardar al principio (cola de trabajos; la terminal dice cuántas fotos quedan). *Esperado:* ciudades del Takeout («Oviedo», etc.), «Ver todos», abrir un lugar. *Captura:* `M2`.
- [ ] **M3. Buscar un lugar** («Asturias», «Italia»). *Captura:* `M3`.
- [ ] **M4. Cola tras cerrar a medias.** Cierra la app mientras calcula lugares y vuelve a abrir. *Esperado:* sigue donde lo dejó. Guarda el `.txt`.

## N. Diapositivas, Carpetas y Archivos grandes (028)

- [ ] **N1. Diapositivas desde el visor** (`F5`). Prueba pausa, anterior, siguiente, velocidad, aleatorio y `Esc`. *Esperado:* al salir, el visor queda en la última foto; los vídeos se saltan. *Captura:* `N1` el pase con los controles visibles.
- [ ] **N2. Diapositivas desde un álbum, una etiqueta, un recuerdo y una carpeta.** *Captura:* `N2` el botón en una de las cabeceras.
- [ ] **N3. Carpetas → Biblioteca** (`Originales/AAAA/MM` con recuentos) y **Carpetas → Origen** (las carpetas del Takeout). *Captura:* `N3a` y `N3b`.
- [ ] **N4. Archivos grandes** (≥ 10 MB), de mayor a menor, cada tramo en fila nueva. *Captura:* `N4`.

## O. Copias de la base y comprobar (022), fotos desaparecidas (029)

- [ ] **O1. Ajustes → Copias de la base.** *Esperado:* hay al menos una copia de hoy. *Captura:* `O1`.
- [ ] **O2. Comprobar biblioteca.** *Esperado:* termina sin problemas (o lista dañadas, que faltan o que sobran). *Captura:* `O2` el resultado.
- [ ] **O3. Restaurar** una copia (tras A3). *Esperado:* guarda antes la base actual y la app sigue igual. *Captura:* `O3` el diálogo.
- [ ] **O4. Mover una carpeta a mano** dentro de `Originales/` (por ejemplo `2019/05` → `2019/05b`) con la app cerrada, abrirla y reindexar. *Esperado:* las fotos conservan favoritos, álbumes y etiquetas, y no salen en Duplicados. Después vuelve a dejarla como estaba. *Captura:* `O4`.
- [ ] **O5. Filtro «Faltan / Dañadas» y «Olvidar».** Borra (o saca del disco) una foto de prueba, comprueba la biblioteca, y usa «Olvidar». *Captura:* `O5` el diálogo de Olvidar.

## P. Ajustes, tema y pantalla completa (013)

- [ ] **P1. Tema Oscuro** en Ajustes, cierra y abre. *Esperado:* arranca en oscuro sin destello blanco. *Captura:* `P1`.
- [ ] **P2. `F11` en Sway.** *Esperado:* pantalla completa y vuelta con `F11`. `Esc` no sale de pantalla completa: cierra el visor, la búsqueda o un menú (spec 013). *Captura:* `P2`.

## Q. Acceso directo (012) y versión portátil (005)

- [ ] **Q1. Linux: «Crear acceso directo»** en el menú lateral. *Esperado:* aparece MNEMOS en el lanzador (wofi/fuzzel) y abre la app. Guía: `docs/guias/probar-el-acceso-directo.md`. *Captura:* `Q1`.
- [ ] **Q2. Windows** (si tienes un PC a mano): descomprime `MNEMOS-portatil` en la raíz del disco, abre `MNEMOS.exe` y crea el acceso directo. *Esperado:* se crean los dos `.lnk` y abren la app; «Mostrar en la carpeta» funciona, también en la raíz de la unidad. *Captura:* `Q2`.
- [ ] **Q3. macOS** (si hay equipo): igual que Q2. *Captura:* `Q3`.
- [ ] **Q4. `MNEMOS.sh`.** Decide si reemplazamos el viejo de la raíz por el nuevo del zip.

## R. Rendimiento y cierre de F1 (10 000 fotos)

Esto cierra la F1. Sigue `docs/guias/medir-en-el-equipo-real.md` (con la nota de A sobre las rutas).

- [ ] **R1. Biblioteca de 10 000 fotos reales** en el HDD (si no llegan con el Takeout, completa con otras). *Esperado:* abrir, desplazar, buscar y abrir el visor sin esperas largas. *Captura:* `R1` la cabecera de Fotos con el número total.
- [ ] **R2. Medidas de la guía** (sección 4): guarda `~/mnemos-tiempos.txt` con `MNEMOS_REGISTRO_TIEMPOS=1 WEBKIT_SHOW_FPS=1`.
- [ ] **R3. Con el disco en frío** (recién enchufado): primera apertura y primera pasada por la línea de tiempo. Anota los segundos aproximados.
- [ ] **R4. Memoria:** `ps -C mnemos-desktop,WebKitWebProcess -o rss=,comm=` tras 5 minutos de uso. Pégame la salida.
- [ ] **R5. Originales intactos.** Antes y después de todo, `find /media/lilith/FOTOS/Originales -type f | wc -l` y `du -sb /media/lilith/FOTOS/Originales`. *Esperado:* solo cambia por lo que hayas enviado a la Papelera y borrado tú.

## S. Después de las pruebas

- [ ] **S1.** Con todo lo anterior en ✅ o con sus fallos en un hilo de arreglo, actualizo `docs/progreso.md`.
- [ ] **S2. Publicar la 0.1 alfa:** cuando me digas, etiqueta `v0.1.0-alfa` y binarios de Windows y macOS (guía `docs/guias/publicar-una-version.md`). Requiere tu OK explícito porque toca `main`.
- [ ] **S3. Limpieza del disco** (pendiente de tu OK desde noviembre): borrar los 2 zips redundantes del Takeout (162 MB cada uno) y, tras confirmar los vídeos, la carpeta del Takeout.

## Resultados del 15 dic 2026

Prueba en el ThinkPad T480 (Debian Trixie + Sway), disco FOTOS (exFAT) con la biblioteca en la raíz, AppImage `dev-7ffd8aa`.

| Punto | Resultado |
|---|---|
| R5 | ✅ 1 518 archivos y 9,5 GB en `Originales`; 1 518 fotos en la base; 13 álbumes, 37 pilas, 43 lugares, 0 fallos de miniatura. |
| R3 | ⚠️ Biblioteca abierta en 0,9 s, pero la primera página de la cuadrícula sale a ~4 s (la consulta tarda 4 ms). Después se vio que el retraso aparece al usar el primer vídeo de cada sesión: GStreamer reescanea sus 244 plugins en cada arranque de la AppImage (3,7 s; 1,3 s con el escáner reutilizado). Arreglo en #280. |
| C1 | ✅ Visor: fotos nítidas en 8–15 ms. |
| E1, E2 | ❌ En la AppImage de Linux ningún vídeo se reproducía ni tenía miniatura nueva: el reproductor de WebKit no lee `mnemos://` (ni con `WEBKIT_GST_ALLOWED_URI_PROTOCOLS`, porque a GStreamer le falta el manejador). Arreglo en #277 (servidor local en `127.0.0.1`) y #278 (miniaturas negras). Probado con un binario local sobre WebKitGTK 2.54: los vídeos grandes (127–187 MiB) se reproducen enteros. **Falta probarlo con la AppImage del CI (WebKit de Ubuntu 22.04).** |
| E1 (miniaturas) | ❌ Con #277 salían miniaturas negras: WebKitGTK no descodifica un vídeo que no está en la página. Arreglo en #278. |
| D, F–Q | Sin probar todavía. |

## Resultados del 16 dic 2026

`develop` en `4f35f0a` (con #277, #278, #279 y #280). Núcleo probado con la CLI `mnemos` sobre una copia de la biblioteca, sin tocar el disco FOTOS, y los vídeos con la AppImage del CI (WebKit de Ubuntu 22.04).

| Punto | Resultado |
|---|---|
| A3 | ✅ Copia de `.mnemos/` hecha e idéntica. |
| R5 | ✅ Antes y después: 1 518 archivos y 10 099 126 982 bytes en `Originales`. |
| B1 | ✅ Importar el Takeout que está dentro de la biblioteca ya no se rechaza (0 copiadas, 1 855 repetidas). |
| B2 | ✅ Importar desde `Originales` o `.mnemos` se rechaza con aviso claro. |
| B3–B6 | ✅ Biblioteca nueva desde cero: 1 518 copiadas en 8 min 24 s y coincide con la real (87 archivadas, 14 de ellas vídeos; 13 álbumes; 37 pilas; 1 052 con GPS; 116 vídeos con duración). |
| O1–O3 | ✅ Copia diaria del 15 y del 16; comprobar da «todo en orden» (1 518 fotos, 27 s); restaurar guarda antes la base actual. |
| O4 | ✅ Carpeta movida a mano (133 fotos): reubicadas, con favoritos, álbumes y pilas intactos y sin duplicados. |
| O5, I3 | ✅ «Olvidar» pide confirmación y no borra archivos; vaciar la papelera borra solo esos archivos. |
| J1, J2 | ✅ Sin duplicados exactos; 64 grupos de parecidas (162 fotos). |
| M2, M4 | ✅ 43 lugares, 1 052 fotos con lugar; cortar con `Ctrl+C` y relanzar continúa. |
| E1 | ✅ AppImage del CI: las 116 miniaturas de vídeo se rehicieron en menos de 90 s, sin negras ni fallos. Los vídeos se sirven enteros por `127.0.0.1`, también los de 107–230 MB. |
| R3 | ⚠️ En #280 el registro de GStreamer no se reutilizaba: el `AppRun` deja `GST_PLUGIN_SYSTEM_PATH_1_0` con un `:` al final y el enlace estable apuntaba a una ruta inexistente. Corregido aparte. |
| E2 y el resto | Pendientes de pulsar en la ventana: reproducción en el visor, copiar y descargar, `F11`, tema, editor, diapositivas. |

## Resultados del 16 dic 2026 (tarde, en la ventana)

Prueba en el ThinkPad T480 (Debian Trixie + Sway) con clics simulados desde Sway, sobre una copia de la biblioteca en el disco interno; el disco FOTOS no se tocó. Vídeos con la AppImage de `develop` (`54cf94d`, con #283).

| Punto | Resultado |
|---|---|
| E2, vídeos | ✅ Los 10 vídeos más recientes se reproducen hasta el final a velocidad normal, también los 6 HEVC 4K, con decodificación por hardware (VA-API) y 0 avisos de búferes desechados. Con `MNEMOS_SIN_ACELERACION_VIDEO=1`, el H.264 va bien y el HEVC 4K vuelve a ir lento por software. |
| C1–C6 | ✅ Hora local, título del día (persiste al reiniciar), búsqueda y filtros, fecha a mano. |
| D1–D6 | ✅ Copiar, Descargar, Guardar como, rechazo dentro de la biblioteca, menú del clic derecho, mostrar en la carpeta. |
| G1–G3 | ✅ Pilas. |
| H1–H2 | ✅ Álbumes y etiquetas, incluido unir dos. |
| K2–K3 | ✅ Descartar, elegir versión y guardar como copia apilada. |
| L1–L2 | ✅ Exportar en tamaño original da archivos idénticos byte a byte con GPS y fecha; reducido, a 2048 px y sin ubicación; con 55 fotos hay progreso y Cancelar a mitad deja 23 archivos completos. |
| N1–N4 | ✅ Diapositivas, carpetas y archivos grandes. |
| P1, P2 | ✅ Sin destello blanco al arrancar en oscuro; `F11` entra y sale de pantalla completa. |
| K1 | ❌ Tras editar una foto, si se cierra el visor y se vuelve a abrir en la misma sesión se ve sin editar; tras reiniciar se ve bien. Causa probable: el visor pide `foto/<id>` sin la versión de la edición y WebKit reutiliza la imagen. El original no se toca. |
| Otros | ⚠️ La miniatura de la tira del visor sale rota tras guardar una edición o cambiar de versión; el filtro de fechas vacío enseña la fecha de hoy; archivar una foto ya archivada la vuelve a archivar en vez de sacarla; con la ventana a media pantalla el botón «Exportar» queda fuera; en pantalla completa el diálogo de elegir carpeta queda oculto; `Ctrl+A` en la cuadrícula selecciona el texto de la página y no las fotos. |
| No probado | F (no hay fotos con movimiento en la biblioteca), K4 (no hay copias exactas), el botón de diapositivas de un recuerdo, el punto «ajustes» de K1 (el brillo y el color van en otra spec) y la AppImage del CI de `54cf94d`. |

## Resultados del 16–17 dic 2026 (camino a la 0.1 alfa)

ThinkPad T480 (Debian Trixie + Sway), `develop` en `eadff40` y luego `f01fdb5`, AppImage montada en el portátil como la del CI. Lo que cambia datos, en una copia de la biblioteca en el disco interno; en FOTOS solo se creó `prueba-10k/`.

| Punto | Resultado |
|---|---|
| Registro de GStreamer (#290) | ✅ En el segundo arranque «Registry cache has not changed» y ningún escáner; `/run/user/<uid>/mnemos` pasa de 775 a 700. |
| Pausa larga (#293) | ✅ El vídeo de 2,3 GB sigue tras pausas de 2 y 5 min. |
| «Atasco en 3:02» (#295) | ✅ Era el vídeo terminado, que quedaba en pausa al saltar al medio. Ahora sigue solo (12 de 12); pausado a mano, se queda en pausa. En 4 de 12 tarda ~10 s en arrancar desde el HDD. |
| K4 | ✅ Con una copia exacta, el editor avisa de que la edición se comparte («Seguir editando / Guardar como copia aparte / Aplicar a las dos»). |
| F1–F4 | ✅ Con una pareja `IMG_9001.JPG` + `.MP4` hecha a mano: insignia y vídeo escondido, reproducir el movimiento, separar (no se vuelve a emparejar) y exportar con movimiento (archivos idénticos a los originales). |
| L, exportar dentro del disco (#294) | ✅ A `Exportadas/` funciona; a `Originales/` y `.mnemos/` se rechaza con aviso y sin escribir nada. |
| R1, R2, R4 | ✅ Réplica de 10 000 fotos reales en `FOTOS/prueba-10k` (11 GB): indexar 5 min 26 s, miniaturas 19 min 24 s, abrir 138 ms, primera cuadrícula pintada 384 ms, visor 75 ms, buscar < 0,3 s, Explorar < 0,5 s, memoria ~250 MB + 400–620 MB (WebKit) sin crecer. Desplazamiento sin trabas a ritmo normal; muy rápido deja celdas vacías un momento. fps no medibles (`WEBKIT_SHOW_FPS` no pinta nada). |
| R3 | ✅ En frío (disco recién enchufado, `prueba-10k`): abrir 3 866 ms, primera página 10 ms, primera cuadrícula pintada 1 727 ms desde la apertura, visor 296 ms; desplazamiento sin trabas (2 de 15 capturas con huecos aún por llenar); memoria 240 MB + 430 MB. |
| Sin probar | Windows y macOS; la AppImage del CI (se prueba con el zip del borrador de la versión); Live Photos reales; el botón de diapositivas de un recuerdo. |

## Resultados del 18–21 dic 2026 (candidatos a la 0.1 alfa)

ThinkPad T480 (Debian 13 + Sway), con el zip de «Versión portátil» descomprimido en el disco interno. La biblioteca real de FOTOS se abrió solo para mirar; lo que cambia datos se hizo en copias. Primer candidato `6c9681e` (18 dic); tras #308, reensayo del candidato `4a543d6` (21 dic) en lo que tocaba: miniaturas y vídeo.

| Punto | Resultado |
|---|---|
| R5 | ✅ Antes y después de cada tanda: 1 518 archivos y 10 099 126 982 bytes en `Originales`. |
| Zip | ✅ 8 elementos, `MNEMOS.sh` y la AppImage ejecutables, `LEEME.txt` con glibc 2.39. `sh MNEMOS.sh` abre la app; con un `getconf` falso que dice glibc 2.35, aviso en español, código 1 y la app no se abre. |
| Abrir, C1, C2, C5 | ✅ En frío, abrir 2,4 s y 1.ª cuadrícula 335 ms; en templado, 50–56 ms y 361–722 ms. Hora local bien. Los filtros combinan bien e incluyen las archivadas, como la búsqueda (spec 024). |
| M1, M3, N1–N4 | ✅ Explorar, 43 lugares, diapositivas desde el visor, álbum, etiqueta, recuerdo y carpeta; Carpetas y Archivos grandes. |
| D1, D2, #286, #288 | ✅ Copiar (PNG de 4160×3120), Descargar idéntica al original, `Ctrl+A`, barra a media pantalla, «Desarchivar», tira del visor tras editar, diálogo con `F11`, filtro de fechas vacío. |
| Ajustes, P1, P2 | ✅ «MNEMOS 0.1.0»; oscuro sin destello; `F11` entra y sale (`Esc` no, por la spec 013). |
| Vídeo | ✅ Vídeo de 2,3 GB: hasta el final, salto al medio y pausa de 2 min; 24 de 24 saltos sin atasco, con y sin aceleración, y el vigilante sin tener que actuar. HEVC 4K con `vah265dec` a velocidad normal; sin aceleración, ≈ 0,5–0,6× (esperado). |
| B1/B3 | ❌ en `6c9681e`: con VA-API, las miniaturas de vídeo nuevas salían con ruido gris (H.264) o en verde liso (HEVC 4K). ✅ en `4a543d6` (#308): las 6 miniaturas de vídeo con imagen real, con y sin aceleración, sin reabrir y sin ningún fallo. |
| F1–F4 | ✅ Insignia, reproducir manteniendo pulsado, separar sin que se vuelva a emparejar (el MP4 suelto ya con miniatura en `4a543d6`), exportar con movimiento. |
| K1–K3, I1–I3, J2, J3, L2, O1, O2, B7 | ✅ Editor (original intacto por `sha256`), Papelera, Parecidas, exportar 49 con Cancelar (43 completas), copias de la base, comprobar biblioteca. Sin XMP en las copias de prueba. |
| Q1 | ✅ `.desktop` válido y apuntando al `.AppImage`; abre desde el lanzador; «Quitar» lo borra. Abrir otra copia desde otra ruta lo redirige a esa (spec 012). |
| R1, R4 | ✅ `prueba-10k`: en frío 4 413 / 2 028 / 88 ms; en templado 117 / 403 / 89 ms (abrir / 1.ª cuadrícula / visor). Memoria 224 MB + 385 MB de WebKit. |
| Primer arranque | ✅ Sin biblioteca, sale la bienvenida («Abrir / Crear biblioteca…»), como dice la spec 005. |
| Windows | En el apartado siguiente. Lo que no bloquea va a «Conocido» en `docs/progreso.md`. |


## Resultados del 22 dic 2026 (Windows)

MiniPC con Windows 11 Home 26H2, con el zip de «Versión portátil» descomprimido en el disco del sistema (NTFS) y 20 fotos y 2 vídeos de prueba generados. La biblioteca real del disco FOTOS solo se leyó: 1 518 archivos y 10 099 126 982 bytes en `Originales`, antes y después. Primero el candidato `4a543d6` (guion W1–W11); tras #310, reensayo del candidato `351bef2` en W8, W9 y una prueba de humo. La raíz de una unidad se probó con una unidad virtual (`subst M:`).

| Punto | Resultado |
|---|---|
| W1, W2 | ✅ 8 elementos; la ventana sale en 0,23 s con la bienvenida (spec 005). SmartScreen no salió, pero el zip no llevaba la marca de Internet: queda sin comprobar. |
| W3, W4 | ✅ 20 fotos y 2 vídeos, 0 errores, copias idénticas por SHA-256; cuadrícula de 2015 a 2026 con miniaturas de vídeo reales. |
| W5, W6, W7 | ✅ Visor, Detalles y `orientacion-6` en vertical; vídeos con sonido, saltos en ≤ 1 s hasta el final; la foto se pega en Paint a 2400 × 1600. |
| W8 Mostrar en la carpeta | ❌ en `4a543d6`: tras exportar a `E:\` abría Documentos. ✅ en `351bef2` (#310): Descargas, raíz `M:\` con «Guardar como» y con «Exportar» (2 de 2) y subcarpeta. |
| W9 Añadir a este equipo | ❌ en `4a543d6`: el botón no aparecía. ✅ en `351bef2` (#310): aviso, los dos `.lnk` con destino y carpeta correctos, abre desde el Escritorio y desde Inicio, y «Quitar» los borra. |
| W10 | ✅ `F11` entra y sale (`Esc` no, por la spec 013). |
| W11 | ⚠️ Se recuerda el tema oscuro y pone «MNEMOS 0.1.0», pero hay un destello blanco al arrancar (4 de 4). A «Conocido». |
| Otros | ⚠️ `Esc` no cierra el visor tras pulsar la barra del vídeo. A «Conocido». |

---

### Orden sugerido para una tarde

A (10 min) → B (importar, lo más largo) → C, D, E (lo que fallaba en noviembre) → F a L → M a O → P, Q → R en otra sesión con calma.
