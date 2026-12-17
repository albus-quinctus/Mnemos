# 029 · Fotos desaparecidas: reubicar y olvidar

- Estado: hecha (implementa la decisión 012, aceptada el 9 dic 2026; núcleo, CLI e interfaz fusionados en `develop`; probada en Linux; falta aprobar las capturas)
- Fase: F2

## Qué y por qué
Si muevo o renombro una carpeta dentro de `Originales/` con el explorador de
archivos, quiero que MNEMOS se dé cuenta y no pierda lo que colgaba de esas
fotos (favoritos, álbumes, etiquetas, fecha a mano, pila). Hoy la fila vieja
se queda como desaparecida, la ruta nueva entra como foto nueva y las dos
salen en Duplicados. Y si una foto ya no está de verdad, quiero poder quitarla
de la biblioteca sin pasar por la Papelera, que trata como borrado definitivo
lo que solo es olvidar una fila y se lleva la receta.

Una foto desaparecida es una fila de `photos` cuyo archivo no está en su ruta.
Nada de esta spec borra, mueve ni renombra un archivo (regla 1): solo cambian
filas, con rutas relativas (regla 2). Sin migración: usa `content_hash`,
`size_bytes` y `verify_problem`, que ya existen.

## Comportamiento

### 1. Reubicar por huella, solo cuando la pareja es única
- **Pareja única:** una desaparecida y un archivo sin fila con la misma huella
  BLAKE3 y el mismo tamaño, esa huella una sola vez entre las desaparecidas y
  una sola vez entre los archivos sin fila, y **ninguna otra fila** de la base
  con esa huella (una copia exacta que sigue en su sitio, archivada o en la
  Papelera también hace dudar de cuál se movió).
- Con pareja, la fila vieja pasa a la ruta nueva (`rel_path`, `modified_at`
  del archivo nuevo, `verify_problem` a `NULL`) y conserva su id y todo lo que
  cuelga de él: favorito, archivo, Papelera, álbumes, etiquetas, fecha a mano,
  descripción, pila, Live Photo y receta (que va por huella). La entrada de
  búsqueda (`photo_search.rel_path`) se pone al día y la carpeta (spec 028) la
  rehace el disparador de `rel_path`.
- **Con cualquier duda no se hace nada**: la desaparecida sigue como está y el
  archivo entra como foto nueva. Se prefiere no reubicar a reubicar mal (como
  las pilas de la spec 023).
- **Al indexar** (`Library::index`): los archivos sin fila se leen (huella,
  cabecera, fecha) durante el recorrido, pero se registran al terminarlo,
  cuando ya se sabe qué filas faltan. Así la fila nueva de una foto movida
  **no llega a crearse**: no hay nada que fusionar ni que mover de una fila a
  otra, y nunca salen como duplicados. Se eligió evitarla y no fundirla
  después porque una fila recién creada ya tiene entrada de búsqueda, trabajo
  de lugar en cola y quizá pila automática, y deshacer todo eso es más frágil
  que no crearla. `IndexReport::relocated` cuenta las reubicadas; `missing` ya
  no las cuenta.
- **Al comprobar** (`Library::verify`, spec 022): al terminar una vuelta
  completa, entre los archivos que sobran se leen solo los que son foto o
  vídeo y tienen el tamaño de alguna marcada como «falta». Con pareja única,
  justo antes se mira que la ruta vieja sigue sin archivo, se reubica y queda
  comprobada (`verified_at`), porque su huella se acaba de leer y cuadra. Sale
  de «que faltan» y de «que sobran». `VerifyReport::relocated` lista cada una
  (id, ruta vieja y nueva). Una vuelta cancelada no reubica nada.
- Informes: `mnemos index` añade «Reubicadas: N»; `mnemos verificar`, «N fotos
  estaban en otra ruta y se han reubicado:» con cada «vieja -> nueva» (20 como
  mucho); Ajustes, bajo el resultado de la comprobación, «2 fotos reubicadas:
  estaban en otra carpeta de Originales/» (evento `comprobacion` con
  `reubicadas`).

### 2. Olvidar, a mano y con confirmación
- `Library::forget_missing(ids)` quita de la base las fotos `ids` cuyo archivo
  no está, en **una transacción**, con lo mismo que «Eliminar para siempre»
  (spec 015, función compartida `delete_photo_row`): la entrada de búsqueda,
  su vídeo emparejado queda suelto y marcado a mano, su pila se rehace (sin
  portada borrada ni pila de una sola foto), y álbumes, etiquetas y trabajos
  pendientes se van en cascada. Solo esas fotos, no su pila entera.
- **Exige el disco conectado** (`check_disk`, como la Papelera) y **vuelve a
  mirar cada archivo justo antes**: si está (o no se puede saber, o la ruta de
  la base no es válida), no se olvida y sale en `ForgetReport::kept` con el
  motivo. Si `Originales/` no está al empezar o al terminar de mirar, da un
  error y no olvida nada.
- **Conserva la receta y las miniaturas** de `.mnemos/`: si el archivo vuelve
  (de una copia de seguridad) y se importa, la edición reaparece. No toca
  ningún archivo, tampoco `thumbnail_failures`.
- Sin vaciado automático: nada se olvida solo.
- `Library::missing_photos()` lista las fotos (también archivadas y en la
  Papelera) cuyo archivo no está ahora, mirando el disco; con el disco
  desconectado da error en vez de listarlas todas.
- **Línea de órdenes:** `mnemos olvidar <biblioteca> [--confirmar]` lista las
  que no están (20 como mucho) y pregunta «¿Olvidar 3 fotos que no están en el
  disco? Se quitan de la biblioteca con sus álbumes y etiquetas. No se borra
  ningún archivo. Escribe «sí» para seguir:». Con `--confirmar` no pregunta,
  como `papelera vaciar` y `restaurar`. Código 1 si alguna no se olvidó.
- **Interfaz:** en «Con problemas», con fotos que faltan seleccionadas, la
  barra de selección enseña «Olvidar» (en rojo, como «Eliminar para siempre»).
  Abre el diálogo de confirmación de la Papelera con «¿Olvidar 3 fotos que no
  están en el disco?», «Se quitan de la biblioteca con sus álbumes y
  etiquetas. No se borra ningún archivo.» y el foco en «Cancelar». Se mandan
  las seleccionadas con la marca «falta» (en el filtro «Faltan», también las
  que aún no están cargadas). Al terminar, aviso «3 fotos olvidadas» y, si
  alguna no, por qué. Comando Tauri `olvidar_desaparecidas`.

### 3. Filtro «Faltan / Dañadas» en «Con problemas»
- La cabecera de «Con problemas» lleva un selector «Todas · Faltan · Dañadas»
  con el estilo del «Tipo» del panel de filtros de la búsqueda (spec 024).
  Cambiarlo quita la selección, como cambiar de vista.
- Cada filtro es una vista propia del núcleo: `Collection::Missing`
  (`{"coleccion":"faltan"}`) y `Collection::Damaged`
  (`{"coleccion":"danadas"}`), con la misma condición que `con_problemas`
  (sin Papelera, con archivadas) y un solo tipo de problema. Así la
  cuadrícula, la barra de meses y el recuento siguen paginando en la base. No
  están en `Collection::ALL`: no son tarjetas de Explorar ni colecciones
  nuevas para el usuario.
- Vacíos propios: «No falta ningún archivo» y «No hay archivos dañados».

## Casos límite
- **Dos copias exactas** movidas, una movida y otra nueva igual, o una
  movida mientras su copia sigue en su sitio: no se reubica (pruebas en
  `index.rs` y `verify.rs`).
- **Disco desconectado:** al indexar no se recorre nada y todas parecerían
  desaparecidas, pero sin archivos nuevos no hay parejas. Al comprobar, la
  vuelta se cancela (spec 022) y no se reubica. Olvidar da error y no cambia
  nada (núcleo y CLI).
- **Archivo copiado en vez de movido** (fecha nueva): la fila toma la fecha de
  modificación del archivo nuevo. Si la foto no tenía fecha de captura, su
  fecha en la línea de tiempo pasa a ser esa, igual que si se reindexara.
- **El archivo vuelve antes de confirmar:** el núcleo lo ve y no la olvida.
- **Foto en la Papelera o archivada:** se reubica igual (sigue en la Papelera
  o archivada) y se puede olvidar.
- **Rutas con caracteres especiales:** las rutas nuevas son `RelPath`, como
  las del indexado.
- **Bibliotecas indexadas antes de esta spec** donde la foto movida ya tiene
  dos filas: no se funden (la fila nueva puede tener ya datos propios). Se
  quedan como hoy; «Olvidar» quita la vieja.

## Criterios de aceptación
- [x] Mover un archivo a mano dentro de la biblioteca y reindexar: la fila
      conserva el id, el favorito, la fecha a mano, los álbumes y las
      etiquetas, y no queda ningún duplicado.
- [x] Lo mismo al terminar «Comprobar biblioteca» sin reindexar.
- [x] Con dos candidatas de la misma huella no se reubica.
- [x] «Olvidar» con el archivo presente se niega; con el archivo ausente
      borra la fila y sus relaciones, y `.mnemos/` (receta y miniaturas) y los
      originales quedan intactos (`originales_intactos.rs`);
      `solo_la_papelera_borra.rs` sigue en verde.
- [x] Con el disco desconectado, olvidar no hace nada (núcleo y CLI).
- [x] Filtro «Faltan / Dañadas» en el núcleo y la interfaz.
- [x] 10 000 fotos: reubicar al indexar y al comprobar, listar y olvidar
      medidos en `docs/rendimiento.md`.
- [ ] Capturas del botón «Olvidar», su diálogo y el filtro, en claro y oscuro,
      aprobadas por Paulo.

## Fuera de alcance
- Reubicar con candidatas ambiguas (la más parecida por nombre o fecha).
- Fundir las filas duplicadas que dejaron versiones anteriores.
- Limpiar recetas y miniaturas huérfanas de fotos olvidadas (otra tarea).
- Reubicar archivos movidos fuera de `Originales/` o a otro disco.
- Deshacer «Olvidar» (lleva confirmación).

## Tareas (≤1 h cada una)
1. [x] Núcleo: emparejar por huella y tamaño (`missing.rs`) y reubicar al
       indexar sin crear la fila nueva; pruebas de movida y de ambigüedad.
2. [x] Núcleo: reubicar al terminar la comprobación; `VerifyReport::relocated`,
       CLI y aviso en Ajustes.
3. [x] Núcleo: `missing_photos` y `forget_missing` con `delete_photo_row`
       compartida con la Papelera; caso en `originales_intactos.rs`.
4. [x] CLI `mnemos olvidar` con confirmación o `--confirmar`.
5. [x] Interfaz: «Olvidar» en «Con problemas» con el diálogo de confirmación.
6. [x] Filtro «Faltan / Dañadas» (núcleo e interfaz).
7. [x] Medida con 10 000 fotos (`rendimiento_reubicar.rs`).
8. [ ] Capturas para aprobar y prueba de Paulo con el disco real (mover una
       carpeta en `MNEMOS/Originales`, reindexar, comprobar y olvidar).
