# 027 · Duplicados parecidos

- Estado: en curso (falta la prueba en la app real)
- Fase: F4

## Qué y por qué
Además de las copias exactas (spec 010), tengo muchas fotos que son casi la
misma: la versión que me devolvió WhatsApp o Google Fotos recomprimida, una
copia más pequeña, un recorte leve o varias fotos seguidas de una ráfaga.
Quiero que MNEMOS me las enseñe juntas, lado a lado, para decidir yo si
envío alguna a la Papelera, si las apilo o si no son lo mismo.

MNEMOS solo las encuentra y las enseña. Nada se borra, se mueve ni se apila
sin que yo lo pida, y los originales no se tocan nunca (regla 1 de
CLAUDE.md).

## Comportamiento

### Huella perceptual
- Cada imagen tiene una **huella perceptual** de 64 bits (dHash): la
  miniatura en escala de grises reducida a 9 × 8 píxeles, y un bit por cada
  par de píxeles vecinos de la misma fila (1 si el de la izquierda es más
  claro). Dos fotos que se ven igual tienen huellas que se diferencian en
  pocos bits aunque cambien el tamaño, la compresión o el formato.
- Se calcula **desde la miniatura** del original (`.mnemos/miniaturas/v1/`),
  nunca desde el original, para no leer archivos grandes del disco. La
  miniatura ya respeta la orientación EXIF, así que una foto girada por EXIF
  y la misma sin girar se parecen.
- Va por la **huella de contenido** (`content_hash`), como las miniaturas:
  las copias exactas comparten huella perceptual y se calcula una sola vez.
- Se guarda en una tabla nueva (migración 0022) con la huella de contenido,
  los 64 bits, si la imagen es **plana** y cuándo se calculó.
- **Imágenes planas:** si la miniatura reducida casi no tiene contraste
  (diferencia entre el píxel más claro y el más oscuro menor de 8 sobre 255),
  su dHash es casi todo ceros y se parecería a cualquier otra foto lisa
  (cielos, fotos negras, capturas en blanco). Se marcan como planas y no
  entran en la búsqueda de parecidas.
- Se calcula **solo para fotos**: los vídeos quedan fuera (su miniatura es un
  fotograma y daría falsos parecidos). Las fotos en la Papelera tampoco se
  calculan ni se comparan.
- Las ediciones (spec 009) no cuentan: se compara el original, porque es lo
  que se conserva en el disco. Si una foto editada no tiene la miniatura del
  original (se editó antes de generarla), esa miniatura se hace en memoria
  leyendo el original y no se guarda.

### Cálculo
- El cálculo es incremental y se puede cancelar y retomar: las imágenes cuya
  huella de contenido no tiene fila en la tabla están pendientes. Lo hecho se
  guarda imagen a imagen.
- Si la miniatura todavía no existe, la imagen se salta y sigue pendiente.
  Si la miniatura ya falló al generarse, o existe pero no se puede leer, se
  apunta como fallida (sin bits) y no se
  vuelve a intentar hasta que cambie su huella de contenido.
- Se lanza al abrir la pestaña «Parecidas» y con `mnemos parecidas`. Va en
  segundo plano, con una conexión propia (como «Comprobar biblioteca»), avisa
  del progreso («Preparando la comparación: 1 234 de 10 000») y sigue aunque
  se cambie de vista. Solo hay una a la vez.
- Si la spec 026 deja una tabla general de trabajos pendientes, este cálculo
  podrá pasar a usarla; mientras, la propia tabla de huellas hace de cola.

### Grupos de parecidas
- Dos imágenes son **parecidas** si sus huellas se diferencian en **8 bits o
  menos** (distancia de Hamming). Un grupo es un conjunto de imágenes en el
  que **cada una se parece a todas las demás**: que A se parezca a B y B a C
  no junta A con C si están lejos. Se forman empezando por las parejas más
  parecidas y cada imagen está en un grupo como mucho.
- La búsqueda usa un índice por trozos de la huella: con distancia ≤ d y la
  huella partida en d + 1 trozos, al menos un trozo coincide, así que solo se
  comparan las huellas que comparten alguno. Con 10 000 fotos tarda menos de
  1 s (44 ms medidos) y no compara todas con todas.
- Para que la fila se pueda revisar, un grupo no pasa de 50 imágenes; las
  demás forman otros grupos.
- Cada grupo enseña sus **fotos** (todas las copias de cada huella de
  contenido, igual que en Duplicados), con id, ruta, medidas en píxeles,
  tamaño, fecha, formato, favorita, archivada, en pila y si sigue en el disco.
  Dentro del grupo van de **mayor a menor resolución** y, si empatan, de
  mayor a menor tamaño: la primera suele ser la mejor, pero el orden no es
  una recomendación y no se marca ninguna.
- Los grupos se ordenan por la fecha más reciente de sus fotos, como en
  Duplicados, y se paginan por cursor.
- **Se ocultan** los grupos ya resueltos: aquellos en que todas las fotos
  están en la misma pila (spec 023), y aquellos cuyas parejas se marcaron
  como «No son parecidas».
- Un grupo cuya única pareja son copias exactas (misma huella de contenido)
  no sale aquí: ya está en «Exactas».

### «No son parecidas»
- Marca como no parecidas todas las parejas del grupo y lo quita de la
  lista. Se guarda en otra tabla de la migración 0022 (las dos huellas de
  contenido, ordenadas) y sobrevive a reindexar.
- Se puede hacer con una selección del grupo: solo esas fotos salen del
  grupo, y las demás siguen juntas.
- Se puede deshacer justo después, como las demás acciones (barra con
  «Deshacer»).

### Interfaz
- La vista «Duplicados» tiene dos pestañas arriba: **Exactas** (lo de la
  spec 010, sin cambios) y **Parecidas**.
- «Parecidas» enseña arriba el progreso del cálculo mientras dura, y luego el
  resumen: «12 grupos con 31 fotos parecidas».
- Cada grupo es una fila con las fotos **lado a lado**, grandes (altura de
  la miniatura), y debajo de cada una: medidas («4032 × 3024»), tamaño,
  fecha, nombre y avisos (favorita, archivada, en pila, desaparecida).
- Cada foto tiene una casilla. Con fotos marcadas aparecen en la fila:
  **Enviar a la papelera** (spec 015, con su aviso y «Deshacer»; actúa solo
  sobre esa foto aunque esté en una pila, decidido por Paulo el 8 dic),
  **Apilar** (spec 023, apila las marcadas; con una sola marcada no aparece)
  y **No son parecidas**. Sin marcar nada, la fila ofrece «Apilar todas» y
  «No son parecidas».
- Al pulsar una foto se abre en el visor con las demás del grupo.
- Después de una acción el grupo se actualiza: si le queda una sola foto
  visible, desaparece.

### Línea de órdenes
`mnemos parecidas <biblioteca>` calcula las huellas pendientes (con
progreso) e imprime el resumen y cada grupo con sus rutas, medidas y
tamaños. `--distancia N` (0 a 16) cambia el umbral para probar. Sale con
código 0 haya o no parecidas.

## Casos límite
- Biblioteca sin parecidas: resumen a cero y el mensaje «No hay fotos
  parecidas».
- Miniaturas sin generar: la pestaña dice cuántas fotos esperan su miniatura
  («Faltan 200 miniaturas; se compararán cuando estén»).
- Disco desconectado a mitad del cálculo: se para, lo hecho queda guardado
  y sigue al volver a abrir la pestaña.
- Miniatura dañada o formato sin miniatura (HEIC sin soporte, RAW sin vista
  previa): fallida, no se compara, no rompe el cálculo.
- Foto recomprimida o redimensionada: parecida (distancia ≤ 2 en las
  pruebas).
- Recorte leve (menos del 10 % por lado): normalmente parecida; recortes
  mayores o fotos giradas 90° a mano no (fuera de alcance).
- Ráfagas: salen juntas si casi no cambia la escena; si la escena cambia
  mucho, no.
- Fotos lisas o casi negras: planas, no se comparan.
- Muchas fotos parecidas entre sí (cientos de capturas de pantalla de la
  misma app): grupos cortados en 50.
- Una foto que se edita en MNEMOS: su huella sigue siendo la del original.
- Una foto que cambia en el disco y se reindexa: nueva huella de contenido,
  se calcula de nuevo; la fila vieja queda huérfana y se borra al calcular.
- Fotos en la Papelera: no se comparan. Si se restauran, vuelven a contar.
- Rutas con caracteres especiales en Windows, macOS y Linux: la interfaz
  solo maneja ids; la ruta se muestra como texto.

## Criterios de aceptación
- [x] La misma imagen recomprimida en JPEG a calidad 50 y reducida a la
      mitad queda a distancia ≤ 2; dos fotos distintas de los fixtures a más
      de 16 (prueba automática, con imágenes generadas en la prueba:
      `la_recompresion_y_la_reduccion_casi_no_cambian_la_huella` y
      `fotos_distintas_quedan_lejos` en
      `crates/mnemos-imaging/src/perceptual.rs`).
- [x] Una imagen lisa sale como plana y no forma grupo (prueba automática:
      `una_imagen_lisa_es_plana` en `crates/mnemos-imaging/src/perceptual.rs` y
      `planas_fallidas_papelera_y_videos_no_cuentan` en
      `crates/mnemos-core/src/similar.rs`).
- [x] El cálculo es incremental: cancelado a medias, la segunda vuelta solo
      calcula lo que faltaba (prueba automática: `se_cancela_y_retoma_donde_lo_dejo`
      y `calcula_desde_la_miniatura_y_no_repite` en
      `crates/mnemos-core/src/similar.rs`).
- [x] Las copias exactas comparten una sola fila de huella y no forman grupo
      de parecidas por sí solas (prueba automática:
      `calcula_desde_la_miniatura_y_no_repite` y
      `las_copias_exactas_solas_no_forman_grupo` en
      `crates/mnemos-core/src/similar.rs`).
- [x] Recompresión, reducción y recorte leve de un fixture forman un grupo;
      una foto distinta queda fuera (prueba automática:
      `recompresion_reduccion_y_recorte_forman_un_grupo` en
      `crates/mnemos-core/src/similar.rs` y `un_recorte_leve_sigue_cerca` en
      `crates/mnemos-imaging/src/perceptual.rs`).
- [x] «No son parecidas» quita el grupo y sobrevive a reabrir la biblioteca;
      deshacer lo devuelve (prueba automática:
      `no_son_parecidas_quita_el_grupo_y_se_deshace` en
      `crates/mnemos-core/src/similar.rs`).
- [x] Un grupo con todas sus fotos en una pila no sale (prueba automática:
      `un_grupo_en_una_sola_pila_no_sale` en `crates/mnemos-core/src/similar.rs`).
- [x] Fotos en la Papelera y vídeos no se comparan (prueba automática:
      `planas_fallidas_papelera_y_videos_no_cuentan` y
      `imagenes_lisas_danadas_videos_y_papelera` en
      `crates/mnemos-core/src/similar.rs`).
- [x] Grupos con 10 000 huellas sintéticas en menos de 1 s (medida
      `rendimiento_parecidas` en `docs/rendimiento.md`).
- [x] Ni el cálculo ni la búsqueda ni la CLI modifican originales (prueba
      automática); solo escriben en las tablas nuevas (pruebas
      `las_parecidas_no_tocan_los_originales` en
      `crates/mnemos-core/tests/originales_intactos.rs` y
      `calcular_buscar_y_la_cli_solo_escriben_en_sus_tablas` en
      `crates/mnemos-cli/tests/parecidas.rs`).
- [x] Pestaña «Parecidas» aprobada por Paulo con capturas (8 dic).

## Fuera de alcance
- Elegir sola la mejor foto o borrar automáticamente.
- Huella de vídeos.
- Detectar fotos giradas 90° a mano, volteadas o con recortes grandes.
- Comparar con fotos fuera de la biblioteca al importar.
- Búsqueda por contenido o caras (aprendizaje automático, bloque 4).
- Ajustar el umbral desde la interfaz (solo con `--distancia` en la CLI).

## Tareas (≤1 h cada una)
1. [x] dHash de 64 bits y detección de imagen plana en `mnemos-imaging`, con
       pruebas de recompresión, reducción, recorte y fotos distintas.
2. [x] Migración 0022 (`perceptual_hashes`, `similar_dismissed`) y cálculo
       incremental en `mnemos-core` con cancelación y progreso.
3. [x] Búsqueda de grupos en `mnemos-core` (índice por trozos, enlace completo, tope de
       50, ocultar pilas y descartadas) con medición de 10 000 huellas.
4. [x] «No son parecidas» y su deshacer en `mnemos-core`.
5. [x] `mnemos parecidas <biblioteca>` en la CLI.
6. [x] Comandos de Tauri: `parecidas_calcular`, `parecidas_estado`,
       `parecidas_cancelar`, `parecidas_grupos`, `parecidas_descartar` y
       `parecidas_restaurar`, con eventos de progreso.
7. [x] Capturas del diseño de la pestaña, aprobadas por Paulo el 8 dic
       (`capturas/027-*.png`).
8. [x] Pestañas Exactas / Parecidas en Duplicados y la vista de grupos con
       sus acciones.
9. [x] Prueba de originales intactos y sección en `docs/arquitectura.md`.

## Estado
- Tareas 1–6 y 9 fusionadas en `develop`: #191, #193, #196, #201, #205,
  #206 y #207.
- Tarea 7: capturas en `capturas/027-*.png`, aprobadas por Paulo el 8 dic
  de 2026.
- Tarea 8: fusionada en #209.
- Rendimiento con 10 000 huellas en `docs/rendimiento.md`.
- Falta: probarlo en la app real con la biblioteca del disco (Paulo).
