# 002 · Miniaturas, cuadrícula y visor

- Estado: hecha (salvo la tarea 14, aplazada)
- Fase: F1

## Qué y por qué
Quiero ver mis fotos en la aplicación: recorrer toda la biblioteca en una cuadrícula fluida, abrir cualquier foto a pantalla completa e importar carpetas nuevas sin usar la terminal. Todo debe ir ligero desde un disco duro externo con 10 000 fotos o más, y aceptar fotos de cualquier dispositivo: móviles, cámaras y RAW.

## Enfoques considerados
- **Elegido: miniaturas pequeñas en disco y visor sin caché intermedia.** Solo se guarda una miniatura por foto. El visor muestra la miniatura ampliada al instante, carga encima el original o su vista previa y precarga en memoria la foto anterior y la siguiente. Ocupa unos 250 MB por cada 10 000 fotos.
- Descartado: guardar además una vista de 2048 px por foto. El visor siempre sería instantáneo, pero ocuparía unos 3 GB por cada 10 000 fotos y alargaría la primera indexación. Si el visor se queda corto, se puede añadir más adelante como caché en disco con un límite de tamaño.
- Descartado: revelar los RAW. Es lento y pesado; encaja con la edición de F3. Para ver los RAW basta con la vista previa en JPEG que trae el propio archivo.

## Comportamiento

### Formatos
- El índice reconoce, además de los formatos actuales (JPEG, PNG, WebP, GIF, BMP, TIFF, HEIC, HEIF y AVIF), los RAW más comunes: `dng`, `cr2`, `cr3`, `nef`, `nrw`, `arw`, `raf`, `orf`, `rw2`, `pef` y `srw`.
- **JPEG, PNG, WebP, GIF, BMP y TIFF** se decodifican con Rust puro, sin librerías en C.
- **RAW y DNG**: la miniatura y el visor usan la vista previa en JPEG incrustada en el archivo. No se revela el RAW. Si un RAW no trae vista previa, se muestra un marcador "Sin vista previa" con el nombre del archivo.
- **HEIC, HEIF y AVIF** necesitan `libheif`, una librería en C. Antes de añadirla hay que registrar la decisión 004, que cubre la licencia, el empaquetado portátil en los tres sistemas y las alternativas. Mientras tanto, estas fotos se muestran con el marcador "Sin vista previa".
- La librería para leer las vistas previas de los RAW se elige en esa misma decisión 004. Debe ser de Rust puro o, como mínimo, no depender de código en C.
- **Comprobar un RAW sin la aplicación:** `mnemos vista-previa <raw> <destino.jpg>` guarda entera, tal cual y sin girar, la vista previa que usan la miniatura y el visor, e imprime su formato, su tamaño en píxeles y la orientación con que se muestra. Con una carpeta (`mnemos vista-previa <carpeta> <carpeta-salida>`) guarda la de cada RAW de esa carpeta, sin subcarpetas, como `<nombre del RAW>.jpg`; un RAW que falla no para los demás. El RAW solo se lee. El destino se crea nuevo: si ya existe no se toca, y nunca se escribe dentro de una biblioteca (una carpeta con `.mnemos/mnemos.db` en la ruta real). Un archivo que no es RAW o que no trae vista previa da error.

### Orientación
- Al indexar se lee la etiqueta de orientación EXIF. Es la única lectura de EXIF de esta spec; el resto llega en F2.
- Si el EXIF está dañado, se conserva la orientación si llegó entera (decisión 010). Las fotos indexadas antes con orientación 1 se releen una sola vez al abrir la biblioteca o al indexar (clave `orientacion_exif_tolerante` de `library_meta`); las que cambian pierden su miniatura y su huella perceptual, que se rehacen ya giradas. Las editadas y las que no están en el disco se quedan como estaban.
- En la misma lectura, una sola vez (clave `fecha_camara_exif_tolerante`), se rellena lo que el EXIF dañado hizo perder y sigue vacío: la fecha de captura si `taken_at` es NULL (con fecha a mano, solo la automática de reserva), la cámara y el objetivo si no hay cámara, y las coordenadas si no hay, que devuelven la foto a la cola de lugares (spec 026) para su lugar y su búsqueda. La hora local y el día salen igual que al indexar, y las fotos sueltas que reciben fecha o cámara vuelven a pasar por la agrupación automática de pilas (spec 023); las que el usuario apiló o desapiló no se tocan. Nunca se pisa un valor que ya está. Si faltan las dos partes, cada original se abre una sola vez.
- La miniatura se guarda ya girada. Las dimensiones que usa la cuadrícula son las de la foto ya girada, para que una foto vertical de móvil no salga tumbada.

### Miniaturas
- Cada miniatura es un JPEG de 360 px de alto con el ancho proporcional, con un tope de 1080 px de ancho para las panorámicas, y calidad 80. Ocupa unos 25 KB.
- Se guardan en `.mnemos/miniaturas/v1/<2 primeros caracteres de la huella>/<huella>.jpg`. Al ir por la huella BLAKE3, dos copias iguales comparten miniatura, y renombrar o mover una foto no obliga a regenerarla. La carpeta `v1` permite regenerarlas todas si cambia el tamaño o la calidad.
- Para crear una miniatura nunca se decodifica la foto completa si se puede evitar: de un JPEG se decodifica una versión reducida y de un RAW solo se extrae su vista previa.
- Se generan en segundo plano después de importar o indexar, y también cuando falta alguna al abrir la biblioteca. Las fotos que hay en pantalla van primero.
- Se trabaja con pocos hilos, 2 por defecto, porque en un HDD leer muchos archivos a la vez es más lento que leerlos en orden.
- Una miniatura se escribe primero en `.mnemos/tmp/` y luego se mueve a su sitio, así que mientras la app funciona nadie ve una a medias. No se lleva al disco con `fsync`: es caché, y en un HDD exFAT costaba 39 ms por miniatura, casi la mitad del tiempo (decisión de Paulo, 31 dic 2026). Tras un corte de luz puede quedar alguna vacía o cortada: al servirla (o al calcular Parecidas) se comprueba que empieza y acaba como un JPEG; si no, se borra y se vuelve a generar.
- Si una foto no se puede decodificar, se anota el error y se muestra el marcador. No se reintenta en cada arranque, solo cuando cambia el archivo.

### Servir imágenes a la interfaz
- La interfaz pide las imágenes con un protocolo propio de Tauri, por ejemplo `mnemos://miniatura/<id>` y `mnemos://foto/<id>`, usando el **id de la foto, nunca una ruta**. El núcleo traduce el id a su ruta relativa. Así la interfaz no puede pedir ningún archivo fuera de la biblioteca.
- `mnemos://foto/<id>` entrega el original si el motor web lo puede mostrar (JPEG, PNG, WebP, GIF y BMP). En los demás casos, como TIFF en Windows, RAW o HEIC, entrega un JPEG generado en memoria a partir de la vista previa o del original, con el lado mayor ajustado a la pantalla. Ese JPEG no se guarda en disco.
- La CSP se actualiza para permitir solo ese protocolo en `img-src`.

### Cuadrícula (estilo Galería, decisión 003)
- Cuadrícula justificada: filas de altura parecida, cada foto con su proporción y sin recortes.
- Como en Google Fotos: agrupada por día, de lo más reciente a lo más antiguo, con un título pequeño encima de cada día ("Lun, 26 oct"; con el año si no es el actual). Los días con pocas fotos comparten fila. Hasta que llegue la fecha EXIF en F2 se usa la fecha de modificación.
- Filas de unos 150 px de alto y huecos finos entre fotos.
- Barra a la derecha, en lugar de la del sistema, con los años y un punto por mes. Al pasar el ratón muestra el mes y con un clic o arrastrando salta a él.
- Virtualizada: solo están en el DOM las filas visibles y un margen. Las fotos se piden al núcleo por páginas, nunca todas a la vez.
- Mientras una miniatura no está lista se ve un hueco con el color de fondo y las dimensiones correctas, así que la cuadrícula no salta al cargar.
- Menú lateral, barra superior y tokens de color claro y oscuro según la decisión 003. Las entradas del menú que aún no existen (Explorar, Álbumes, Etiquetas, Favoritos y Papelera) se ven desactivadas.
- La búsqueda queda fuera de esta spec.

### Visor (estilo Cuarto oscuro, decisión 003)
- Se abre con clic o con Intro sobre una foto y se cierra con Esc.
- Al abrir, muestra al instante la miniatura ampliada y la sustituye por la imagen completa en cuanto termina de cargar.
- Flechas izquierda y derecha para pasar de foto. La anterior y la siguiente se precargan en memoria. La caché del visor guarda como mucho 5 imágenes completas.
- Tira de miniaturas abajo y panel lateral de detalles, que se abre y se cierra con la tecla `i`. El panel muestra la ruta relativa, las dimensiones, el tamaño del archivo, la fecha de modificación y el formato. El EXIF, las etiquetas y las versiones llegan en F2 y F3.
- Una foto desaparecida del disco se muestra con su miniatura, si existe, y el aviso "El archivo no está en el disco".

### Abrir biblioteca e importar desde la aplicación
- Al arrancar, la aplicación abre la última biblioteca usada. Si no existe, ofrece abrir una biblioteca o crear una nueva, eligiendo la carpeta con el diálogo del sistema (plugin `dialog`).
- La ruta de la última biblioteca se guarda en la configuración de la aplicación, no en la base de datos, porque es absoluta y depende de cada equipo. Si la aplicación arranca desde el disco externo, se ofrece la biblioteca que está junto al ejecutable.
- Botón "Importar": elige una carpeta de origen con el diálogo y ejecuta la importación de la spec 001 en segundo plano.
- Mientras importa se ve el progreso: fotos revisadas sobre el total, copiadas, duplicadas y errores. La aplicación se puede seguir usando.
- La importación se puede cancelar. Lo ya copiado se queda y lo que estaba a medias se descarta de `.mnemos/tmp/`, como en la spec 001.
- Al terminar se muestra el resumen, las fotos nuevas aparecen en la cuadrícula y sus miniaturas se generan.

## Casos límite
- Disco desconectado a mitad de importación o de generación de miniaturas: la operación se detiene con un error claro, sin miniaturas a medias. Al volver a conectarlo, se reanuda lo que falte.
- Foto vertical de móvil con orientación EXIF: la miniatura y el visor la muestran derecha.
- RAW sin vista previa, archivo corrupto o formato todavía sin soporte: marcador "Sin vista previa" y error anotado una sola vez.
- Panorámica muy ancha o foto muy estrecha: el tope de 1080 px y la cuadrícula justificada evitan filas absurdas.
- 10 000 fotos o más: el desplazamiento sigue fluido y la memoria no crece con el tamaño de la biblioteca.
- Dos fotos idénticas en rutas distintas: comparten miniatura.
- Rutas con caracteres especiales en Windows, macOS y Linux: la interfaz solo maneja ids, nunca rutas.
- Petición al protocolo con un id que no existe: respuesta 404, sin tocar el sistema de archivos.

## Criterios de aceptación
- [x] Indexar una carpeta de prueba con JPEG, PNG, TIFF y DNG genera una miniatura para cada uno en `.mnemos/miniaturas/v1/`, de 360 px de alto. Pruebas: `genera_miniaturas_de_cada_formato` y `la_miniatura_de_un_raw_sale_de_su_vista_previa` en `mnemos-imaging`, y `genera_las_que_faltan_una_sola_vez` en `mnemos-core`.
- [x] Una foto de prueba con orientación EXIF 6 genera una miniatura vertical. Pruebas: `aplica_la_orientacion` y `la_miniatura_de_un_raw_sale_de_su_vista_previa`.
- [x] Generar las miniaturas dos veces seguidas no vuelve a escribir ninguna. Prueba: `genera_las_que_faltan_una_sola_vez`.
- [x] Un archivo corrupto no detiene la generación y queda anotado como error. Prueba: `un_fallo_se_anota_y_no_se_repite_hasta_que_cambia_el_archivo`.
- [x] El protocolo `mnemos://` rechaza ids inexistentes y nunca sirve archivos fuera de la biblioteca (prueba automática). Pruebas: `solo_acepta_ids_numericos` en la aplicación y `busca_una_foto_por_id` en `mnemos-core`.
- [x] La cuadrícula mantiene 60 fps al desplazarse por 10 000 fotos en un equipo de gama media. Se mide con una biblioteca sintética generada en las pruebas, nunca con una biblioteca real.
- [x] El visor muestra una imagen en menos de 100 ms al abrir una foto y al pasar a la siguiente. Medido en Chromium; falta confirmarlo dentro de Tauri (`docs/rendimiento.md`).
- [x] Importar desde la aplicación muestra el progreso, se puede cancelar y no deja nada en `.mnemos/tmp/`. Prueba: `informa_del_avance_y_se_para_al_cancelar`; el panel se comprobó con capturas.
- [x] Los originales no se modifican: ni el contenido ni la fecha cambian al generar miniaturas ni al verlos (prueba automática). Pruebas: `no_modifica_los_originales` en `mnemos-core` y `no_modifica_el_original` en `mnemos-imaging` y en la aplicación.
- [x] `mnemos vista-previa` guarda la vista previa de un RAW sin tocarlo, no pisa un archivo que exista, no escribe dentro de una biblioteca (tampoco a través de un enlace) y rechaza lo que no es RAW. Pruebas: `mnemos-cli/tests/vista_previa.rs`.

## Fuera de alcance
- Revelado de RAW: F3.
- Miniaturas de HEIC, HEIF y AVIF hasta que se acepte la decisión 004.
- Lectura de EXIF aparte de la orientación, y fecha de captura: F2.
- Búsqueda, álbumes, etiquetas, favoritos y papelera.
- Vídeo.
- Caché en disco de vistas grandes para el visor.
- Qué hacer con las fotos desaparecidas.

## Tareas (≤1 h cada una)
1. [x] Decisión 004: librerías para las vistas previas RAW y para HEIC/AVIF, con licencia y empaquetado.
2. [x] Extensiones RAW en `mnemos-imaging` y lectura de la orientación EXIF al indexar (migración 0002).
3. [x] Miniaturas de JPEG, PNG, WebP, GIF, BMP y TIFF con orientación en `mnemos-imaging`.
4. [x] Miniaturas de RAW a partir de la vista previa incrustada.
5. [x] Cola de miniaturas en segundo plano en `mnemos-core`, con prioridad, hilos limitados y escritura vía `.mnemos/tmp/`.
6. [x] Protocolo `mnemos://` en la aplicación, con conversión en memoria para los formatos que el motor web no muestra, y la nueva CSP.
7. [x] Consulta paginada de fotos, con el recuento por mes, en `mnemos-core` y su comando de Tauri.
8. [x] Tokens de color, fuentes empaquetadas y estructura de la Galería: menú lateral y barra superior.
9. [x] Cuadrícula justificada y virtualizada.
10. [x] Visor: apertura con la miniatura, carga del original, flechas, precarga y tira de miniaturas.
11. [x] Panel de detalles del visor.
12. [x] Abrir o crear una biblioteca con el diálogo y recordar la última.
13. [x] Importar desde la aplicación con progreso y cancelación.
14. [ ] Miniaturas de HEIC y AVIF, si la decisión 004 se acepta. **Aplazada** (2026-10-26): la prueba de `libheif` pasó, pero de momento no se incorpora; los resultados están en la decisión 004.
15. [x] Prueba con 10 000 fotos sintéticas y medición de tiempos (`docs/rendimiento.md`).
16. [x] `mnemos vista-previa`: guardar la vista previa de un RAW, o de los de una carpeta, para comprobarla sin la aplicación.
