# 026 · Lugares sin conexión

- Estado: en curso (falta la prueba en la app real)
- Fase: F4
- Explorar fase B (spec 021), primera parte: lugares. Cámaras y selfies
  quedan para otra spec; el mapa, para después de la 1.0.

## Qué y por qué
Quiero ver mis fotos por el lugar donde las hice («Oviedo», «Roma») sin que
MNEMOS se conecte a ningún servicio: una fila «Lugares» en Explorar, la ciudad
en el panel Detalles y poder buscar «Asturias» o «Italia».

Para no depender de Internet, la app lleva dentro una lista de ciudades de
GeoNames y asigna a cada foto con coordenadas la ciudad más cercana. Es un
cálculo que puede tardar en una biblioteca grande y que se corta si se
desenchufa el disco, así que esta spec añade también una **cola de trabajos
pendientes por foto** que se retoma donde se quedó. La reutilizarán la spec 027
(huella de duplicados parecidos) y las siguientes.

## Comportamiento

### Coordenadas de cada foto
- Hoy solo se guardan las del `.json` de Takeout (spec 007). Ahora también se
  guardan las del **EXIF** de la foto (`GPSLatitude`/`GPSLongitude`, la misma
  función `camera_info` que ya usa el panel Detalles) y las del contenedor de
  los **vídeos** (spec 019).
- Las de Takeout ganan: las del archivo solo se ponen si la foto no tenía.
- `(0, 0)` y las coordenadas fuera de rango se ignoran, como hoy.
- Solo se leen los archivos; nada se escribe en ellos.

### Lista de ciudades
- Ciudades de GeoNames con más de 1000 habitantes (unas 130 000), con país,
  región y habitantes, sin barrios (tipo `PPLX`) ni lugares abandonados o
  históricos. Licencia **CC BY 4.0**,
  compatible con GPL; se cita en Ajustes y en `docs/terceros.md`.
- Va dentro de la app, comprimida (unos 2,5 MB): funciona sin conexión y no
  ocupa sitio en la biblioteca.
- Los **países** se muestran en español («España», «Italia», «Reino Unido»),
  con una tabla de códigos ISO 3166 → nombre (de `i18n-iso-countries`, MIT).
  Las **ciudades** y **regiones** van con el nombre de GeoNames (normalmente el
  local: «Oviedo», «Asturias», «Roma», «Lazio»). Los nombres en español de
  ciudades y regiones quedan fuera de esta spec.
- Un script (`scripts/lugares/generar.py`) rehace el archivo de datos desde
  las fuentes; no se ejecuta al compilar.

### Asignar lugar
- Lugar de una foto: la ciudad de la lista más cercana a sus coordenadas
  (distancia sobre la esfera), dando ventaja a las grandes: la distancia se
  divide por un peso que sube con los habitantes (1 hasta 1000, 2 con 10 000,
  3 con 100 000, unos 4,4 con dos millones). Así una foto del centro de Roma
  queda en «Rome» y no en el Vaticano, cuyo punto está más cerca, y una foto
  de Lugones sigue siendo de Lugones y no de Oviedo. Si la más cercana está a más de **50 km**
  (mar abierto, desierto), la foto se queda sin lugar pero conserva sus
  coordenadas.
- En la biblioteca solo se guardan los lugares que tienen alguna foto
  (tabla `places` con nombre, región, país y coordenadas). Así los nombres no
  cambian aunque una versión nueva de MNEMOS traiga otra lista.
- Las fotos sin coordenadas no tienen lugar. No se pueden poner a mano en
  esta spec.

### Cola de trabajos pendientes
- Tabla `photo_jobs`: una fila por foto y paso (`'lugar'` en esta spec), con
  intentos, último error y fecha. Una foto nueva entra en la cola al
  importarse o indexarse (un disparador de SQLite, sin tocar el importador).
  La migración mete en la cola todas las fotos que ya hay.
- Un trabajo se quita de la cola cuando termina bien. Si falla (archivo
  ilegible), cuenta un intento; a los 3 intentos se marca como fallido y no se
  reintenta solo.
- Si falta la carpeta de la biblioteca (disco desenchufado), la tanda se
  para sin contar intentos: la próxima vez sigue donde se quedó.
- La app procesa la cola en segundo plano al abrir la biblioteca y después de
  cada importación, por tandas pequeñas, sin bloquear la interfaz. Se para al
  cerrar la biblioteca o la app.
- Línea de órdenes: `mnemos lugares <biblioteca>` procesa la cola con
  progreso y resumen (útil para probar con 10 000 fotos).

### Explorar: fila «Lugares»
- Va después de «Colecciones» y antes de «Tus etiquetas». Tarjetas cuadradas
  como las de Colecciones: portada, nombre de la ciudad y debajo, en gris,
  «Asturias, España · 128».
- Los 12 lugares con más fotos, de más a menos; después una tarjeta «Ver
  todos» si hay más.
- Portada: la favorita más reciente del lugar; si no hay, la más reciente.
- Sin archivadas ni Papelera, como el resto de Explorar. Una pila (spec 023)
  cuenta como una.
- Mientras la cola de lugares tenga trabajo, debajo del título de la fila sale
  en gris «Buscando lugares… 1 200 de 10 000». Si no hay ningún lugar todavía,
  la fila no se muestra (salvo ese aviso).

### Todos los lugares y un lugar abierto
- «Ver todos» abre una pantalla con los lugares agrupados por país (países por
  número de fotos, y dentro, ciudades de más a menos), con cabecera
  «Explorar» para volver, como una colección.
- Abrir un lugar enseña sus fotos en la cuadrícula de siempre (selección,
  visor, `Esc`), con el título «Oviedo» y debajo «Asturias, España».
  Nueva vista del núcleo: `View::Place(id)`.

### Detalles y búsqueda
- Panel Detalles (spec 011): fila «Lugar» con «Oviedo, Asturias, España».
  Al pulsarla se abre ese lugar.
- Buscar encuentra también por ciudad, región y país, sin distinguir
  mayúsculas ni tildes («asturias», «espana»). El índice de búsqueda gana una
  columna `place`.

### Ajustes
- En la sección «Acerca de» (o al final de Ajustes): «Datos de lugares:
  GeoNames (geonames.org), licencia CC BY 4.0».

## Casos límite
- Disco desenchufado a mitad: la tanda se para; las fotos ya hechas quedan
  guardadas y el resto sigue en la cola.
- Foto con coordenadas inválidas o archivo ilegible: sin lugar; el trabajo
  cuenta un intento.
- Fronteras y costas: puede salir la ciudad del país vecino si está más cerca.
  Es lo esperado con este método.
- Una foto que vuelve de la Papelera conserva su lugar.
- Una foto que se quita de la biblioteca borra sus trabajos (en cascada).
- Biblioteca abierta con una versión antigua de MNEMOS: la tabla nueva y la
  columna nueva no le estorban (solo añaden).

## Criterios de aceptación
- [x] Las fotos con GPS en el EXIF y los vídeos con ubicación tienen
      coordenadas y lugar tras procesar la cola (pruebas
      `el_gps_del_exif_da_coordenadas_lugar_y_busqueda` y
      `el_video_con_ubicacion_tiene_lugar` en `crates/mnemos-core/src/places.rs`).
- [x] La cola se retoma tras cerrar la app a mitad, y no repite lo hecho
      (pruebas `cancelar_a_mitad_deja_el_resto_y_otra_ejecucion_sigue_sin_repetir`
      en `crates/mnemos-core/src/jobs.rs` y `cancelada_no_cierra_con_final` en
      `apps/desktop/src-tauri/src/lugares.rs`).
- [ ] Fila «Lugares» en Explorar, «Ver todos», lugar abierto, «Lugar» en
      Detalles y búsqueda por ciudad, región y país.
- [ ] Con 10 000 fotos, procesar la cola no bloquea la interfaz y `explore`
      sigue por debajo de 100 ms (medida en `docs/rendimiento.md`).
- [x] Sin ninguna conexión de red en todo el proceso (pruebas
      `el_nucleo_no_enlaza_ningun_cliente_de_red` y
      `el_codigo_de_la_pasada_de_lugares_no_usa_la_red` en
      `crates/mnemos-core/tests/lugares_sin_red.rs`: ningún cliente de red en
      `Cargo.lock` para `mnemos-core` y `mnemos-cli`, y nada de `std::net` en
      el código de la pasada).
- [x] Los originales no se modifican (prueba automática).

## Fuera de alcance
- Mapa (bloque 4 del plan, después de la 1.0).
- Poner o corregir el lugar a mano.
- Nombres de ciudades y regiones en español.
- Cámaras y selfies en Explorar (otra spec de la fase B).
- Recalcular los lugares cuando cambie la lista de ciudades.

## Diseño técnico
- **Datos**: `crates/mnemos-core/data/lugares.tsv.gz` (nombre, latitud y
  longitud con 4 decimales, país, región, habitantes con dos cifras), sacado
  de los paquetes npm `all-the-cities` (ciudades, tipo y habitantes) y
  `cities.json` (nombres de regiones), los dos derivados de GeoNames, y `paises-es.tsv`, incluidos con
  `include_bytes!`. Se descomprimen con `flate2` (MIT o Apache-2.0, ya en el
  árbol de dependencias) la primera vez que hacen falta.
- **Búsqueda del más cercano**: en memoria, rejilla de 1° × 1° y búsqueda en
  las celdas vecinas con distancia haversine. Sin dependencias nuevas y sin
  ocupar la base de la biblioteca (un R*Tree con 130 000 ciudades añadiría
  unos 15 MB a cada biblioteca).
- **Migración 0021** (`0021_lugares.sql`): tabla `places`, columna
  `photos.place_id` (`ON DELETE SET NULL`) con índice, tabla `photo_jobs`
  (`photo_id` con `ON DELETE CASCADE`, `step`, `attempts`, `last_error`,
  `queued_at`, `failed`) con disparador al insertar en `photos`, cola inicial
  con todas las fotos, y `photo_search` rehecha con la columna `place`.
- Módulos nuevos: `geodata.rs` (lista y más cercano), `jobs.rs` (cola),
  `places.rs` (paso `'lugar'`, lista de lugares, fila de Explorar).
- Tauri: `src-tauri/src/lugares.rs` con el hilo de la cola, el evento
  `trabajos` (`{paso, hechos, total}`) y los comandos `lugares`,
  `estado_trabajos`; `Vista` gana `{ lugar: id }`.

## Tareas (≤1 h cada una)
1. [x] Datos: script `scripts/lugares/generar.py`, `lugares.tsv.gz`,
       `paises-es.tsv`, `docs/terceros.md`; `geodata.rs` con la carga y el
       más cercano; pruebas (Oviedo, Gijón, frontera, mar abierto, polos y
       antimeridiano).
2. [x] Migración 0021 y pruebas de migración (cola inicial, disparador,
       cascada, búsqueda reconstruida).
3. [x] `jobs.rs`: tomar una tanda, terminar, fallar con intentos, parar si
       falta la biblioteca, cancelar y progreso; pruebas.
4. [x] Paso `'lugar'`: coordenadas del EXIF y de vídeos si faltan, lugar más
       cercano, `places`, columna `place` del índice; pruebas.
5. [x] `View::Place`, lista de lugares con recuento y portada, fila
       `places` en `explore` y lugar de una foto para Detalles; pruebas.
6. [x] `mnemos lugares <biblioteca>` en la línea de órdenes.
7. [x] Tauri: hilo de la cola al abrir y tras importar, evento `trabajos`,
       comandos y tipos en `biblioteca.ts`.
8. [x] Capturas del diseño (fila Lugares con y sin aviso, Todos los lugares,
       lugar abierto, Detalles, Ajustes) en claro y oscuro, aprobadas por Paulo el 8 dic (`capturas/026-*.png`).
9. [x] Interfaz: fila Lugares, Todos los lugares y lugar abierto.
10. [x] Interfaz: «Lugar» en Detalles y cita de GeoNames en Ajustes.
11. [x] Prueba de originales intactos, sección en `docs/arquitectura.md` y
        medida con 10 000 fotos en `docs/rendimiento.md`.
