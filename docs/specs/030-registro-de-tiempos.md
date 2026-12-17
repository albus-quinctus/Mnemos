# 030 · Registro de tiempos

- Estado: hecha (medida en un equipo real el 17 dic con 10 000 fotos: ver `docs/rendimiento.md`)
- Fase: F4

## Qué y por qué
Quiero medir cuánto tarda MNEMOS en mi equipo y con mi disco (arrancar, ver
la cuadrícula, ver una foto nítida, generar miniaturas) sin cronómetro, para
comparar antes y después de un cambio y anotarlo en `docs/rendimiento.md`.
Es un registro opcional, como `MNEMOS_REGISTRO_VIDEO`: solo se activa a mano,
solo escribe en la salida de errores de la terminal y no manda nada a ninguna
parte.

## Comportamiento
- Se activa con la variable de entorno `MNEMOS_REGISTRO_TIEMPOS` (con
  cualquier valor). Sin ella no se escribe nada, no arranca ningún hilo y la
  interfaz no llama al comando que anota los tiempos.
- Cada línea empieza por `MNEMOS tiempos`, lleva los milisegundos desde el
  arranque y dice qué ha pasado, en español:

  ```text
  MNEMOS tiempos     412 ms · biblioteca abierta (abrirla: 180 ms)
  MNEMOS tiempos     455 ms · primera página de la cuadrícula: 500 fotos en 9 ms (43 ms desde la apertura)
  MNEMOS tiempos     590 ms · relectura del EXIF: 10000 fotos en 95 ms
  MNEMOS tiempos     980 ms · primera cuadrícula con miniaturas pintadas: 24 miniaturas (568 ms desde la apertura)
  MNEMOS tiempos    1203 ms · miniaturas: 3012 por hacer (buscarlas: 760 ms)
  MNEMOS tiempos    7310 ms · visor: Originales/2024/07/IMG_0001.CR2 (RAW) nítida en 850 ms
  MNEMOS tiempos   61203 ms · miniaturas: 118 en el último minuto (118 hechas, 0 fallidas, 2894 por hacer)
  MNEMOS tiempos 1530000 ms · miniaturas: cola vacía, 3012 en 1529 s (118 por minuto)
  ```

- **Arranque**: cuando empieza `run()`. En Linux la app puede volver a
  ejecutarse con otro entorno (`entorno_linux`); se cuenta desde la segunda.
- **Biblioteca abierta**: al terminar «Abrir» (con la copia diaria de la
  base) o «Crear», con la cola de miniaturas ya en marcha.
- **Primera página de la cuadrícula**: la primera que sirven `fotos`,
  `vista_fotos` o `buscar_fotos` tras cada apertura.
- **Primera cuadrícula pintada**: la interfaz avisa con el comando
  `anotar_tiempo` cuando todas las celdas de la primera pantalla tienen su
  miniatura cargada (o no la pueden tener) y ha pasado un fotograma. El
  núcleo pone la hora, así todo se mide con el mismo reloj; solo se escribe
  la primera tras cada apertura.
- **Visor**: la interfaz mide desde que enseña una foto (al abrirla o al
  pasar a otra) hasta que carga la imagen completa, y lo manda con el id. El
  núcleo escribe la ruta **relativa a la biblioteca** y si es RAW. Las vecinas
  ya vienen precargadas: sus tiempos son casi cero. Los vídeos no se miden.
  Los caracteres de control y los de dirección del texto (U+202A–202E,
  U+2066–2069, U+200E/F, U+061C) de la ruta salen escapados (`\u{1b}`,
  `\u{202e}`): un nombre de archivo no puede manipular la terminal (como S-10
  en la CLI).
- **Relectura del EXIF** (decisión 010): la primera vez que se abre una
  biblioteca después de la versión que la trae, antes de buscar las
  miniaturas, cuántas fotos se han vuelto a leer y cuánto ha tardado. Solo
  cuando de verdad se hace: si ya estaba hecha o falla, no hay línea. Se mide
  aparte y el tiempo de «buscarlas» no la incluye.
- **Miniaturas de la cola**: cuántas quedan por hacer al abrir; cada minuto
  con trabajo, cuántas se han hecho en ese minuto y cuántas quedan por hacer
  (en cola o en curso); y al vaciarse la cola, el total y la media por minuto.
  «Cola vacía» es exacto: `ThumbnailQueue::unfinished` cuenta también los
  trabajos en curso, y uno deja de contar después de avisar de su evento.
- La interfaz pregunta una sola vez si el registro está activo (comando
  `registro_tiempos`) y guarda la respuesta.

## Casos límite
- Biblioteca vacía: no hay primera cuadrícula pintada; no se escribe nada.
- Todas las miniaturas hechas: «0 por hacer» y nada más de la cola.
- Relectura del EXIF ya hecha (cualquier apertura después de la primera):
  no hay línea de relectura.
- Se abre otra biblioteca: las primeras marcas vuelven a contar desde esa
  apertura; el recuento por minuto de la cola anterior se para.
- Disco desconectado: la cola se para (`Stopped`) y el recuento con ella.

## Criterios de aceptación
- [x] Sin `MNEMOS_REGISTRO_TIEMPOS` no se escribe nada ni arranca ningún
      hilo (prueba de activación en Rust).
- [x] Sin la variable, la interfaz no llama a `anotar_tiempo` (prueba en
      vitest).
- [x] Las líneas llevan milisegundos y la ruta relativa, nunca absoluta
      (pruebas del formato en Rust).
- [x] La ruta del visor sale con los caracteres de control y bidi escapados
      (prueba con ESC y con U+202E).
- [x] La relectura del EXIF tiene su propia línea, solo cuando se hace, y no
      cuenta en «buscarlas» (prueba del formato y del reloj en Tauri).
- [x] «Cola vacía» solo se escribe sin trabajos en cola ni en curso (prueba
      de `unfinished` en `mnemos-core` y de la vigilancia en Tauri).
- [x] Nada se escribe en la biblioteca, en otro archivo ni en la red.
- [x] Medido en un equipo real siguiendo `docs/guias/medir-en-el-equipo-real.md`
      (17 dic, ThinkPad T480 con disco duro USB y 10 000 fotos).
- [x] Los originales no se modifican: el registro solo lee la base.

## Fuera de alcance
- Guardar los tiempos en un archivo o enseñarlos en la interfaz.
- Medir fotogramas por segundo del desplazamiento (`WEBKIT_SHOW_FPS`).
- Medir la memoria (`ps`).

## Tareas (≤1 h cada una)
1. [x] Spec.
2. [x] Módulo `tiempos` en Tauri: activación, formato, marcas del núcleo y
       recuento de la cola, con pruebas.
3. [x] Interfaz: `tiempos.ts`, aviso de la cuadrícula y del visor, con pruebas.
