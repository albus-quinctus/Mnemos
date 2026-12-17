# Rendimiento

Casi todas las mediciones de este documento se hicieron con bibliotecas sintéticas en un contenedor con disco rápido. La excepción es la primera sección: 10 000 fotos reales en el disco duro externo, que es el criterio de salida de la F1 y de la 0.1.0-alfa.

## Equipo real: 10 000 fotos desde el HDD (2026-12-17)
Criterio de salida de la F1 (`docs/roadmap.md`): **10 000 fotos reales fluidas desde el HDD externo**. Cumplido.

Equipo: ThinkPad T480 con Linux y Sway, disco duro USB en exFAT, AppImage de `develop` (`f01fdb5`, WebKitGTK). Biblioteca de prueba `FOTOS/prueba-10k`, fuera de la biblioteca real: 10 000 JPEG reales de móvil (1 363 originales copiados en 8 vueltas con la huella cambiada), 11 GB de fotos y 1,3 GB de `.mnemos/`. Tiempos tomados con el registro de la spec 030 (`MNEMOS_REGISTRO_TIEMPOS=1`) siguiendo `docs/guias/medir-en-el-equipo-real.md`. «En frío» es con el disco recién enchufado; «templado», con la caché del sistema ya llena.

| Medida | En frío | Templado |
|---|---|---|
| Abrir la biblioteca (incluye `quick_check`) | 3 866 ms | 138 ms |
| Primera página de la cuadrícula (500 fotos) | 10 ms | 14 ms (86 ms desde la apertura) |
| Primera cuadrícula pintada, desde la apertura | 1 727 ms | 384 ms |
| Visor, primera foto nítida (6,2–6,6 MB) | 296 ms | 75 ms; las siguientes, 6 ms |
| Buscar «WA0004» (191 resultados) | < 0,5 s | < 0,3 s |
| Explorar | < 0,5 s | < 0,5 s |
| Memoria (app + WebKitWebProcess) | 240 + 430 MB | 232–252 + 406–620 MB, sin crecer sin parar |

| Trabajo de una vez | Tiempo |
|---|---|
| Copiar la réplica al disco | 5 min 18 s |
| `mnemos index` (10 000 nuevas) | 5 min 26 s |
| `mnemos miniaturas` (un hilo) | 19 min 24 s, 0 fallidas |

- **Desplazamiento:** a ritmo normal (unos 25 pasos de rueda por segundo) va sin trabas; muy rápido (unos 100 por segundo) deja celdas vacías un momento; saltar con la barra de fechas llena la pantalla en menos de 1 s. En frío, 2 de 15 capturas tenían huecos aún por llenar.
- **Fotogramas por segundo:** no se pudieron medir; `WEBKIT_SHOW_FPS=1` no pinta nada en este WebKitGTK.
- **Abrir en frío** son casi 4 s porque el disco tiene que despertar y leer la base entera; después, todo va como en templado.
- Un vídeo de 2,3 GB en el HDD tarda a veces unos 10 s en arrancar tras saltar a otro punto (4 de 12 intentos); parece la espera del disco.
- Falta medirlo en Windows (WebView2) y macOS (WKWebView), y con fotos de cámara de 12 a 24 MP y RAW.

## Cómo repetirlas
- Núcleo: `cargo test --release -p mnemos-core --test rendimiento -- --ignored --nocapture`. `MNEMOS_FOTOS=50000` cambia el tamaño.
- Disposición de la cuadrícula: `pnpm test`. Las pruebas de 10 000 fotos están en `apps/desktop/src/lib/cuadricula/disposicion.test.ts` y corren siempre, con límites holgados.
- Cuadrícula y visor en el navegador: se sirve la interfaz con `pnpm build && pnpm preview` y Playwright simula la API de Tauri con 10 000 fotos. Mide los fotogramas durante 3 s de desplazamiento continuo y el tiempo hasta que el visor pinta la foto.
- En el equipo real, con la biblioteca del disco externo: guía `docs/guias/medir-en-el-equipo-real.md` (todas las órdenes y una tabla en blanco para los resultados).

## Resultados del 2026-10-26
Equipo: contenedor Linux con 4 núcleos Xeon a 2,1 GHz, disco SSD y Chromium sin pantalla. Las fotos son JPEG de 450 a 1024 px repartidas en tres años.

### Núcleo, 10 000 fotos
| Paso | Tiempo |
|---|---|
| Indexar | 0,52 s |
| Volver a indexar sin cambios | 30 ms |
| Generar las miniaturas (2 hilos) | 100 s, unos 10 ms por foto |
| Meses de la barra lateral | 7 ms |
| Recorrer toda la cuadrícula en páginas de 500 | 20 ms en total; la página más lenta, 1,6 ms |
| Detalles de una foto | 0,07 ms |
| Espacio de las miniaturas | 68 MB |

### Búsqueda en el núcleo, 10 000 fotos
Cada tiempo es lo que tarda la interfaz en tener los meses con resultados y la primera página de 500. El objetivo de la spec 003 es menos de 100 ms.

| Búsqueda | Fotos encontradas | Tiempo |
|---|---|---|
| `img` (todas) | 10 000 | 25 ms |
| `originales` (todas) | 10 000 | 24 ms |
| `img 2024` | 2762 | 15 ms |
| `marzo` (sin año, el más reciente) | 339 | 11 ms |
| `26/10` (sin año) | 4 | 10 ms |
| `2025` | 3983 | 6 ms |
| `005` | 1100 | 4 ms |
| `marzo 2025` | 338 | 1,2 ms |
| `img_05000` | 1 | 0,5 ms |
| `nada` | 0 | 0,3 ms |

Las palabras que casan con todas las fotos son el peor caso, porque se cuentan todas para la barra de meses.

### Favoritos y archivo en el núcleo, 10 000 fotos (2026-11-03)
Spec 006, tareas 2 a 4. Mismo equipo. El objetivo es menos de 1 s.

| Acción sobre las 10 000 fotos | Tiempo |
|---|---|
| Añadir a Favoritos | 35 ms |
| Archivar | 36 ms |

Con las 10 000 en Favoritos y archivadas (el peor caso para esas vistas), los meses y la primera página de 500 de Favoritos tardan 13 ms y los de Archivo 12 ms. La vista Fotos sigue en 7 ms para los meses y 1,5 ms la página más lenta. Para la selección (tarea 4), «seleccionar todo» tarda 0,8 ms y el rango de la primera foto a la última, 1,6 ms.

### Etiquetas en el núcleo, 10 000 fotos y 500 etiquetas (2026-11-12)
Spec 016, tarea 2. Solo filas en la base de datos (las etiquetas no abren archivos), en el contenedor de desarrollo y en modo release: `cargo test --release -p mnemos-core --test rendimiento_etiquetas -- --ignored --nocapture`. Falta medirlo en el HDD, donde cada transacción escribe en disco.

| Acción | Tiempo | Objetivo |
|---|---|---|
| Poner una etiqueta a las 10 000 | 75 ms | menos de 300 ms |
| Quitarla a las 10 000 | 103 ms | menos de 300 ms |
| Renombrar una etiqueta con 10 000 fotos | 119 ms | menos de 300 ms |
| Listar 500 etiquetas con recuento y portada | 36 ms | menos de 50 ms |
| Uso de las etiquetas en 10 000 seleccionadas | 25 ms | menos de 50 ms |
| Buscar el nombre de la etiqueta (10 000 resultados) | 11 ms | menos de 100 ms |

### Papelera en el núcleo, 10 000 fotos (2026-11-13)
Spec 015, tarea 3. Contenedor de desarrollo, en modo release. El objetivo es menos de 1 s.

| Acción sobre las 10 000 fotos | Tiempo |
|---|---|
| Enviar a la Papelera | 30 ms |
| Restaurar | 30 ms |

Con las 10 000 en la Papelera (su peor caso), los meses y la primera página de la vista Papelera tardan 4,7 ms.

### Explorar en el núcleo, 10 000 fotos (2026-11-16)
Spec 021, tarea 4. `explore` con 10 000 fotos repartidas en 15 años (capturas, RAW, vídeos, panorámicas, editadas, favoritas y archivadas) y 50 etiquetas. Contenedor de desarrollo, en modo release: `cargo test --release -p mnemos-core --test rendimiento_explorar -- --ignored --nocapture`. El objetivo es menos de 100 ms, sin índices nuevos.

| Consulta | Tiempo |
|---|---|
| `explore` completo (14 recuerdos, 6 colecciones, 10 etiquetas) | 31–58 ms |
| Capturas de pantalla (meses) | 10–22 ms |
| RAW (meses) | 11 ms |
| Las demás colecciones (meses) | 1–5 ms |

Las capturas eran lo más lento (89 ms): sacar el nombre del archivo en SQL es caro, así que antes se descartan las rutas que no contienen ningún patrón.

### Comprobación al abrir, 10 000 fotos (2026-11-24)
Spec 022, tarea 6. `Library::open` hace `PRAGMA quick_check` antes de migrar. Base de 4,4 MB con 10 000 fotos, 50 etiquetas y 20 álbumes. Contenedor de desarrollo, en modo release y con la base en la caché del sistema: `cargo test --release -p mnemos-core --test rendimiento_apertura -- --ignored --nocapture`. El objetivo es menos de 200 ms en el disco externo.

| Paso | Tiempo |
|---|---|
| `quick_check` | 7 ms |
| Abrir la biblioteca (con `quick_check`) | 8 ms |

En el HDD con la caché fría, abrir la biblioteca de 10 000 fotos (con `quick_check`) tardó 3 866 ms y templada 138 ms: ver «Equipo real» arriba.

### Interfaz, 10 000 fotos
| Medida | Resultado | Objetivo |
|---|---|---|
| Disponer toda la biblioteca (vitest) | unos 20 ms | — |
| Buscar lo visible en un fotograma (vitest) | menos de 0,05 ms | — |
| Desplazamiento continuo | 60 fps; el peor fotograma, 17 ms | 60 fps |
| Abrir el visor hasta pintar la foto | 71 ms | menos de 100 ms |
| Pasar a la siguiente foto | entre 29 y 34 ms | menos de 100 ms |
| Celdas en el DOM | unas 60, sin importar el tamaño de la biblioteca | — |

## Miniaturas de fotos grandes (2026-10-27)
Los JPEG y las vistas previas RAW se decodifican ya reducidos a 1/2, 1/4 o 1/8 en la IDCT (`jpeg-decoder`), al menor tamaño que cubre la miniatura. Fotos generadas con grano de sensor; mediana de 5 repeticiones por foto, un hilo, en el mismo contenedor.

| Foto | Antes | Después |
|---|---|---|
| 12 MP de móvil (4032 × 3024) | 195 ms | 66 ms |
| 24 MP, submuestreo 4:2:0 | 364 ms | 132 ms |
| 24 MP, 4:4:4 | 628 ms | 285 ms |
| 24 MP progresivo | 672 ms | 382 ms |
| 24 MP en gris | 157 ms | 89 ms |
| 50 MP | 670 ms | 200 ms |
| 6 MP en CMYK (sin reducción) | 186 ms | 186 ms |

La miniatura reducida y la completa difieren en unos 44 dB de PSNR: no se distinguen a simple vista. Para repetirlo con fotos reales: `cargo run --release -p mnemos-imaging --example medir_miniaturas -- <carpeta> [repeticiones] [carpeta_salida]`.

## Fotos editadas (spec 009, 2026-11-05)
Imagen del visor (lado mayor de 2560 px) y miniatura de una foto sintética de 24 MP (6000 × 4000) con la receta aplicada. Mediana de 5 repeticiones, un hilo, en el contenedor de 4 núcleos. Para repetirlo: `cargo run --release -p mnemos-imaging --example medir_ediciones -- [foto] [repeticiones]`.

| Edición | Visor, primera versión | Visor | Miniatura |
|---|---|---|---|
| Sin editar | 411 ms | 370 ms | 59 ms |
| Giro de 90° | 483 ms | 407 ms | 64 ms |
| Giro y recorte del 80 % | 877 ms | 616 ms | 54 ms |
| Recorte del 25 % | 147 ms | 134 ms | 61 ms |

- La orientación EXIF, el giro y el volteo se juntan en una sola transformación que se aplica después de recortar y reducir, sobre la imagen pequeña: girar no cuesta casi nada.
- Un recorte pequeño se decodifica a más resolución que la foto entera, porque tiene que cubrir el tamaño final. Con un recorte del 80 % el JPEG ya no se puede decodificar a la mitad y se lee entero.
- Casi todo el tiempo se va en el filtro de reducción de `image` (unos 200 ms para pasar de 3000 a 2560 px). Si hace falta bajar más, la opción es una librería de reducción con SIMD (como `fast_image_resize`), que sería una dependencia nueva a revisar.

## Pendiente
- Repetir el indexado y las miniaturas desde un HDD externo con fotos reales de cámara de 12 a 24 MP. Con fotos de móvil ya está medido («Equipo real»: 10 000 en 5 min 26 s y 19 min 24 s); las de cámara pesan más y tardarán más por foto.
- Medir el visor dentro de la aplicación Tauri en Windows (WebView2) y macOS (WKWebView). En Linux (WebKitGTK) ya está medido («Equipo real»).
- Medir la relectura única del EXIF (orientación, fecha y cámara; decisión 010) en un HDD externo frío.

## Duplicados exactos (spec 010, 2026-11-03)
`cargo test --release -p mnemos-core --test rendimiento duplicados -- --ignored --nocapture`. Filas insertadas directamente en la base de datos, una de cada diez con la huella repetida (1000 grupos). Mismo contenedor.

| Paso | Tiempo |
|---|---|
| Resumen y primera página de 50 grupos | 4,5 ms |
| Recorrer los 1000 grupos de 50 en 50 | 49 ms en total |

### Hora local de captura en el núcleo, 10 000 fotos (2026-11-24)
Spec 022, tareas 1 y 2: la línea de tiempo ordena y agrupa por `taken_local`
(migración 0016), sin `'localtime'` en cada fila.

| Paso | Antes | Ahora |
|---|---|---|
| Meses de la barra lateral | 7 ms | 2,5 ms |
| Recorrer toda la cuadrícula en páginas de 500 | 20 ms; página más lenta, 1,6 ms | 13 ms; página más lenta, 0,7 ms |
| Favoritos: meses y primera página | 13 ms | 3,0 ms |
| Papelera: meses y primera página | 4,7 ms | 3,9 ms |

### Filtros de la búsqueda en el núcleo, 10 000 fotos (2026-11-25)
Spec 024, tarea 8. 10 000 filas repartidas en 15 años, con 5 cámaras y 8 objetivos, vídeos, RAW, favoritas, 30 álbumes y 100 etiquetas. Contenedor de desarrollo, en modo release: `cargo test --release -p mnemos-core --test rendimiento_filtros -- --ignored --nocapture`. El objetivo es menos de 100 ms; no ha hecho falta ningún índice más que los de la migración 0019.

| Consulta (meses y primera página de 500) | Tiempo |
|---|---|
| Opciones del panel (`filter_options`) | 9–10 ms |
| Sin filtros ni texto (las 10 000) | 3,5 ms |
| Tipo RAW (por la extensión, como la colección de Explorar) | 14 ms |
| Tipo vídeos, cámara, cámara y objetivo, favoritas | 1–2 ms |
| Rango de un año, álbum, etiqueta | 0,5–2,5 ms |
| Texto «img» y solo fotos | 6 ms |
| Todos los filtros a la vez con texto | 7 ms |

### Comprobar la biblioteca, 10 000 archivos (2026-12-04)
Spec 022, tarea 9. 10 000 archivos de unos 2 KB de verdad en disco (20 MB), con 50 dañados, 50 que faltan y 50 que sobran. Contenedor de desarrollo, en modo release y con los archivos en la caché del sistema: `cargo test --release -p mnemos-core --test rendimiento_comprobar -- --ignored --nocapture`. Con archivos tan pequeños manda el coste por archivo (abrir, leer, escribir marcas en la base), no el ancho de banda; en el disco externo mandará la lectura.

| Paso | Tiempo |
|---|---|
| Primera vuelta: leer y comprobar los 10 000, y listar los que sobran | 1,23 s (123 µs por archivo) |
| Segunda vuelta desde cero (reescribe las marcas) | 0,83 s |

### Pilas en el núcleo, 10 000 fotos y 1 000 pilas (2026-12-04)
Spec 023, tarea 5. 10 000 filas con 1 000 pilas de 2 a 4 fotos (2 999 fotos apiladas, 8 001 tarjetas) repartidas por toda la línea de tiempo, 30 álbumes y 100 etiquetas, incluidos un álbum y una etiqueta de 1 000 fotos y otros de solo 5 fotos entre las más antiguas (con `+id`, esas vistas recorren el índice temporal hasta el final). Contenedor de desarrollo, en modo release, tres pasadas: `cargo test --release -p mnemos-core --test rendimiento_pilas -- --ignored --nocapture`. El objetivo es menos de 100 ms (2 s para la agrupación); no ha hecho falta ningún índice ni migración nueva.

| Consulta | Tiempo |
|---|---|
| Fotos: meses y primera página de 500 | 4–6 ms y 1 ms |
| Favoritos: meses y primera página | 3–6 ms y 2–3 ms |
| Álbum de 1 000 fotos: meses y primera página | 2–4 ms y 3–9 ms |
| Álbum de 5 fotos antiguas: meses y primera página | 1–2,5 ms y 1,5–2,5 ms |
| Etiqueta de 1 000 fotos: meses y primera página | 2–2,5 ms y 2–4 ms |
| Etiqueta de 5 fotos antiguas: meses y primera página | 1 ms y 1,5–2,5 ms |
| Vista de una pila (`View::Stack`): meses y página | 0,1 ms y 0,2–0,4 ms |
| Búsqueda «img» (8 001 tarjetas), meses y primera página | 18–23 ms |
| Búsqueda «img_050» y «2020» | 3–10 ms |
| Lista de álbumes y de etiquetas (recuento por tarjetas y portada) | 10–19 ms |
| Opciones del panel de filtros | 10–21 ms |
| Explorar (recuerdos y colecciones por tarjetas) | 40–81 ms |
| `auto_stack_pending` sobre las 10 000 fotos (1 000 parejas RAW + JPEG) | 69–119 ms |
| `auto_stack_pending` sin nada pendiente | 1–2 ms |

Explorar es lo más lento: con `Filter::cards()` en las colecciones pasó de 31–58 ms a unos 40–90 ms (`rendimiento_explorar`, que no tiene pilas), porque cada recuento y cada portada evalúan la subconsulta de tarjetas sobre toda la tabla. Sigue por debajo de 100 ms, pero es la medida con menos margen.


Con `live_photo_id IS NULL` en todas las vistas y la colección «Con movimiento» (spec 025, tarea 5, 2026-12-07, una pasada en release): `rendimiento_pilas` da 0,1–3,8 ms en meses y primera página de cada vista, 15 ms la búsqueda «img», 17–21 ms álbumes, etiquetas y filtros y 65 ms Explorar; `rendimiento_explorar`, 84 ms (la colección nueva, 4 ms). Todo sigue por debajo de 100 ms.

### Lugares sin conexión, 10 000 fotos (2026-12-07)
Spec 026, tarea 11. 10 000 fotos con coordenadas en la base (dos tercios por España y un tercio por toda Europa), que salen en 1 282 lugares distintos. Equipo: contenedor de CI de pruebas, en modo release: `cargo test --release -p mnemos-core --test rendimiento_lugares -- --ignored --nocapture`. Las coordenadas ya están en la base (como las de Takeout), así que el trabajo no abre ningún original: **falta repetirlo en el equipo real** y con el disco externo, donde leer el EXIF de cada foto sumará su coste.

| Paso | Tiempo |
|---|---|
| Cargar la lista de ciudades (primera vez, 130 378 ciudades) | 0,12 s |
| `run_place_jobs` sobre las 10 000 fotos (ciudad, `places`, índice de búsqueda y cola) | 2,2 s (unos 220 µs por foto, dos pasadas) |
| `places()` con 1 282 lugares | 14–19 ms |
| `explore()` con esos lugares (incluye recuerdos y colecciones) | 50–80 ms |
| Meses y primera página de la vista de un lugar (55 fotos) | 2,5 ms |
| Búsqueda por el nombre de un lugar, meses y primera página | 3,3 ms |

`explore()` (dos pasadas: 50 y 80 ms) sigue por debajo del objetivo de 100 ms de la spec 021, pero con poco margen en la pasada lenta.

### Live Photos y fotos con movimiento, 10 000 fotos (spec 025, 2026-12-08)
La nota de las pilas (`rendimiento_pilas` con `live_photo_id IS NULL`, 2026-12-07) no tenía ninguna foto emparejada ni `live_pending`. `rendimiento_movimiento` crea 10 000 fotos JPEG en carpetas de 200, 1 000 vídeos de Live Photo de 2,5 s (uno por cada diez fotos, mismo nombre, carpeta y fecha), 200 vídeos sueltos de 60 s, y todo ya examinado por las pilas y pendiente de la detección. Cada fila tiene un archivo pequeño de verdad en la carpeta temporal (copia de `tests/fixtures/fecha-exif.jpg` o `video-camara.mov`), recién escrito y en la caché del sistema: la medida no cuenta la lectura del disco. Después se marcan 500 fotos con clip incrustado, se hacen 300 pilas de 3 fotos, y un álbum y una etiqueta de 1 000 fotos (la mitad emparejadas).

Equipo: contenedor de desarrollo, 4 núcleos Intel Xeon a 2,1 GHz (`nproc` = 4), en modo release, dos pasadas con carga media de 1,5 a 1,7 (otros procesos compilando en la misma máquina): `cargo test --release -p mnemos-core --test rendimiento_movimiento -- --ignored --nocapture`. El objetivo es menos de 100 ms en meses y primera página de cada vista, y menos de 2 s para `live_pending`.

| Paso | Tiempo |
|---|---|
| `live_pending` sobre las 11 200 filas (1 000 parejas hechas) | 401–411 ms |
| `live_pending` otra vez, sin nada pendiente | 0,9–1,2 ms |
| Fotos (9 600 tarjetas): meses y primera página de 500 | 4,3–5,4 ms y 1,0–1,1 ms |
| Favoritos: meses y primera página | 2,4–2,8 ms y 2,2–2,5 ms |
| Álbum de 1 000 fotos: meses y primera página | 1,7–2,1 ms y 1,7–2,0 ms |
| Etiqueta de 1 000 fotos: meses y primera página | 1,6–1,9 ms y 1,8–1,9 ms |
| Colección «Con movimiento» (1 500 tarjetas): meses y primera página | 3,3–3,9 ms y 3,3–4,1 ms |
| Colección Vídeos (solo los 200 sueltos): meses y primera página | 2,3–2,6 ms y 3,3–4,0 ms |
| Búsqueda «img» (9 400 tarjetas), meses y primera página | 12–14 ms |
| Lista de álbumes y opciones del panel de filtros | 0,9–1,0 ms y 2,5–2,9 ms |
| Explorar (recuerdos y colecciones) | 49–57 ms |

Cumple: todas las vistas por debajo de 100 ms y `live_pending` en 0,4 s, frente a 2 s. En tres pasadas anteriores con carga de 2 a 2,9 `live_pending` llegó a 1,1–1,2 s (escribe la base en 56 transacciones y nota el disco compartido); lo demás no cambió. Las copias de los archivos de prueba no tienen clip incrustado ni identificador de Apple, así que las parejas salen todas por el nombre (regla 2) y no se mide la lectura de un clip de verdad.

### Duplicados parecidos, 10 000 huellas (spec 027, 2026-12-08)
`rendimiento_parecidas`: 10 000 fotos con su huella perceptual sintética en la base, sin abrir archivos ni calcular huellas. Una de cada ocho empieza una ráfaga de 2 a 5 parecidas (de 1 a 6 bits distintos de la primera) y las demás son huellas al azar; además, una de cada 50 es copia exacta de la anterior, 1 de cada 37 es un vídeo, 1 de cada 97 tiene la huella plana, 1 de cada 211 no se pudo calcular, 1 de cada 113 está en la Papelera y hay 100 parejas marcadas como «No son parecidas». Quedan 9 390 huellas que se comparan y, con la distancia 8, 906 grupos con 3 082 fotos.

Mismo equipo y mismas dos pasadas (carga de 1,5 a 1,7): `cargo test --release -p mnemos-core --test rendimiento_parecidas -- --ignored --nocapture`. El objetivo es menos de 1 s.

| Paso | Tiempo |
|---|---|
| `perceptual_status` | 6,5–6,8 ms |
| `similar_summary` con la distancia 8 | 41 ms |
| Primera página de 50 grupos con la distancia 8 | 37–38 ms |
| Recorrer los 906 grupos de 50 en 50 (19 páginas, cada una recalcula los grupos) | 703–717 ms en total |
| Primera página de 50 grupos con la distancia 16 (1 289 grupos, 4 907 fotos) | 246–253 ms |

Cumple, con mucho margen: el resumen y cada página tardan unos 40 ms, como los 44 ms que anota la spec (prueba `diez_mil_huellas_en_menos_de_un_segundo` de `similar.rs`, con huellas más sencillas). Con la distancia máxima (16) el índice por trozos compara bastante más y sube a unos 250 ms, todavía por debajo de 1 s.

### Carpetas y diapositivas, 10 000 fotos (spec 028, 2026-12-08)
Resultados de `rendimiento_carpetas` (15 años de `Originales/AAAA/MM`, 20 importaciones con 6 carpetas de origen cada una, pilas, archivadas y Papelera; se mide la segunda llamada) y `rendimiento_diapositivas` (500 pilas de 3 fotos y un álbum de 5 000). Mismo equipo y mismas dos pasadas (carga de 1,5 a 1,7):

```text
cargo test --release -p mnemos-core --test rendimiento_carpetas -- --ignored --nocapture
cargo test --release -p mnemos-core --test rendimiento_diapositivas -- --ignored --nocapture
```

El objetivo es menos de 100 ms.

| Paso | Tiempo |
|---|---|
| `folder_tree` de la biblioteca (9 897 tarjetas) | 10,7–11,7 ms |
| `folder_tree` de origen (20 importaciones, 7 422 tarjetas) | 8,4–9,2 ms |
| Primera página de la vista de una carpeta (52 fotos) | 2,7–2,9 ms |
| `slides` de Fotos (8 000 diapositivas) | 1,7–1,9 ms |
| `slides` del álbum de 5 000 fotos | 4,0–4,4 ms |
| `slides` de una pila | 0,1 ms |
| `search_slides` de la búsqueda «img» (8 000) | 6,2–6,4 ms |

Cumple: lo más lento, el árbol de la biblioteca, se queda en 12 ms. Con carga de 2 a 2,9 las cifras fueron las mismas salvo la búsqueda, que llegó a 12,5 ms una vez.

### Álbum de 10 000 fotos (spec 014, 2026-12-12)
Prueba `anade_y_quita_10000_fotos_en_menos_de_un_segundo` de `crates/mnemos-core/src/albums.rs`: 10 000 filas en la base, sin archivos, que se añaden a la vez a un álbum vacío, se abren (meses y primera página de 500, como la interfaz) y se quitan. Contenedor de desarrollo, 4 núcleos, en modo release, tres pasadas con carga media de 0,9: `cargo test --release -p mnemos-core --lib albums::tests::anade_y_quita_10000 -- --nocapture`. El objetivo de la spec es menos de 1 s.

| Paso | Tiempo |
|---|---|
| Añadir las 10 000 fotos (`add_to_album`, una transacción) | 47–48 ms |
| Abrir el álbum: meses y primera página de 500 | 10–10,5 ms |
| Quitar las 10 000 fotos (`remove_from_album`) | 40–41 ms |

Cumple, con mucho margen. La prueba corre también en `cargo test` normal (en depuración) con el mismo límite de 1 s para los tres pasos.

### Fotos desaparecidas: reubicar y olvidar, 10 000 fotos (spec 029, 2026-12-12)
`rendimiento_reubicar`: 10 000 PNG pequeños de verdad en disco, indexados. Se mueven a mano 1 000 a otra carpeta y se reindexa; se mueven otras 1 000 y se comprueba desde cero; se borran 100 y se listan y olvidan. Contenedor de desarrollo (4 núcleos), en modo release y con los archivos en la caché del sistema, tres pasadas:

```text
cargo test --release -p mnemos-core --test rendimiento_reubicar -- --ignored --nocapture
```

| Paso | Tiempo |
|---|---|
| Indexar las 10 000 por primera vez (referencia) | 2,07–2,12 s |
| Indexar sin cambios (referencia) | 32–37 ms |
| Indexar con 1 000 movidas: 1 000 reubicadas, ninguna fila nueva | 111–142 ms |
| Comprobar desde cero con 1 000 movidas: leer las 10 000 y reubicar 1 000 | 532–600 ms |
| `missing_photos` (mira en el disco las 10 000 rutas) | 14–21 ms |
| `forget_missing` de 100 (vuelve a mirar cada una y borra las filas) | 14–25 ms |

Cumple: reubicar al indexar solo cuesta leer la huella de los archivos nuevos, igual que antes al registrarlos como fotos nuevas, y emparejar por huella es un mapa en memoria más una consulta por el índice `photos_content_hash` por pareja. Al comprobar, solo se lee la huella de los que sobran con el tamaño de alguna que falta; la vuelta entera sigue dominada por leer las 10 000 (0,83 s en la medida de la spec 022). Listar y olvidar no leen ningún archivo, solo miran si existe.

### Relectura de la orientación, 10 000 fotos (decisión 010, 2026-12-12)
`rendimiento_orientacion`: 10 000 fotos JPEG con orientación 1 en la base, en carpetas de 200, cada una con un archivo pequeño de verdad y una miniatura en `.mnemos/miniaturas/`. Una de cada 20 es copia de `tests/fixtures/exif-roto.jpg` (se corrige a 6 y se borra su miniatura), otra de cada 20 de `fecha-exif.jpg` y el resto de `foto de año 🌅.jpg` (sin EXIF). Los archivos están recién escritos y en la caché del sistema: la medida no cuenta la lectura del disco.

Mismo contenedor de 4 núcleos, en modo release, tres pasadas con carga de 1,2 a 3,6:

```text
cargo test --release -p mnemos-core --test rendimiento_orientacion -- --ignored --nocapture
```

| Paso | Tiempo |
|---|---|
| `reread_orientations`: 10 000 leídas, 500 corregidas | 68–79 ms |
| `reread_orientations` otra vez (ya hecha) | 0,1 ms |

Ahora es la parte de la orientación de `reread_damaged_exif`; la prueba da por hecho el relleno de la fecha y la cámara (abajo) y sigue en 57–63 ms.

Se hace una sola vez por biblioteca, en segundo plano al abrirla y antes de buscar las miniaturas que faltan. Abre todas las fotos con orientación 1 y lee solo su cabecera: en un HDD externo frío lo que cuenta es abrir cada archivo, así que puede tardar bastante más (sin medir; va a la lista de «Pendiente»), y mientras tanto la cola de miniaturas espera.

### Relleno de la fecha y la cámara, 10 000 fotos (decisión 010, 2026-12-12)
`rendimiento_fecha_camara`: 10 000 fotos JPEG en la base como las dejó el lector estricto (metadatos leídos, orientación 1, sin cámara), en carpetas de 200, cada una con un archivo pequeño de verdad. Una de cada 20 es un JPEG con un EXIF dañado generado en la prueba (orientación 6, fecha, cámara y GPS) y sin fecha en la base: recibe fecha, cámara y coordenadas y vuelve a la cola de lugares. Otra de cada 20 es copia de `tests/fixtures/fecha-exif.jpg` con su fecha ya en la base, y el resto de `foto de año 🌅.jpg` (sin EXIF), sin fecha. Todas se leen porque les falta la cámara. Los archivos están recién escritos y en la caché del sistema: la medida no cuenta la lectura del disco.

Mismo contenedor de 4 núcleos, en modo release, seis pasadas con carga de 1,5 a 4:

```text
cargo test --release -p mnemos-core --test rendimiento_fecha_camara -- --ignored --nocapture
```

| Paso | Tiempo |
|---|---|
| `reread_damaged_exif`, solo el relleno (orientación ya hecha): 10 000 leídas, 500 con fecha, cámara y GPS | 86–95 ms |
| `reread_damaged_exif`, orientación y relleno a la vez: 10 000 leídas, 500 corregidas y rellenadas | 96–102 ms |
| `reread_damaged_exif` otra vez (ya hecha) | 0,1 ms |

Las dos partes juntas cuestan casi lo mismo que una sola: cada archivo se abre y su EXIF se interpreta una vez para la orientación, la fecha y la cámara (`mnemos_imaging::exif_summary`). En un HDD externo frío lo que cuenta es abrir cada archivo, así que tardará bastante más (sin medir; está en «Pendiente»). En una biblioteca real solo se abren las fotos sin fecha, sin cámara o (si falta esa parte) con orientación 1.
