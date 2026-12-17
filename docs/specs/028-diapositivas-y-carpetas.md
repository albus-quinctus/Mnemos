# 028 · Diapositivas, carpetas y archivos grandes

- Estado: hecha (núcleo y Tauri fusionados el 7 dic, capturas aprobadas el 8 dic, interfaz fusionada en #223–#228; probada en Linux el 16 dic; falta el botón de diapositivas en un recuerdo)
- Fase: F4

## Qué y por qué
Quiero **ver mis fotos como un pase de diapositivas** a pantalla completa,
desde el visor, un álbum, una etiqueta o un recuerdo, sin tener que pulsar la
flecha en cada foto. Quiero **ver la biblioteca por carpetas**, tanto como
está guardada en el disco (`Originales/AAAA/MM`) como con las carpetas de
donde la importé (`DCIM/100CANON`, `Takeout/Google Fotos/Vacaciones 2019`),
porque a veces me acuerdo de dónde estaba una foto y no de cuándo la hice. Y
quiero saber **qué archivos ocupan más** en el disco, con una colección
«Archivos grandes» en Explorar.

Nada de esto toca los originales: el pase solo los lee, las carpetas salen de
las rutas que ya están en la base y de lo que se anota al importar, y la
colección es una consulta.

## Comportamiento

### Pase de diapositivas
- **Dónde se empieza.** Botón «Diapositivas» (icono ▶ con marco) en:
  - el visor: empieza en la foto abierta y sigue por la vista o la búsqueda
    de donde se abrió, en el mismo orden;
  - la cabecera de un álbum, de una etiqueta, de un recuerdo de Explorar y de
    una carpeta: empieza por la primera foto.
  - Atajo `F5` en el visor y en esas vistas.
- **Qué fotos.** Las mismas tarjetas que enseña la vista, en su orden: una por
  pila (la portada), sin la Papelera y, como en cada vista, con o sin
  archivadas. Los **vídeos se saltan** (ver «Decisiones pendientes»). Si la
  vista no tiene ninguna foto, el botón sale desactivado con el aviso «No hay
  fotos para el pase».
- **Pantalla.** Siempre a pantalla completa (la misma de F11, spec 013), fondo
  negro, la foto ajustada sin recortar, con su edición a la vista (spec 009)
  y la orientación corregida. Entre una foto y la siguiente, fundido de
  0,6 s. Mientras se ve la foto, la siguiente se carga de antemano para que
  no haya espera.
- **Controles.** Al mover el ratón aparece durante 3 s una barra abajo con:
  anterior, pausa/seguir, siguiente, velocidad (3, 5 o 10 s por foto),
  «Orden aleatorio» y salir, más «12 / 340» con la posición. Teclado:
  `Espacio` pausa o sigue, `←`/`→` anterior y siguiente (y reinician el
  tiempo), `Esc` sale. El cursor se oculta con la barra.
- **Al final** vuelve a empezar (en bucle). En orden aleatorio cada foto sale
  una vez por vuelta.
- **Al salir** se vuelve a donde se estaba; si se empezó en el visor, el visor
  queda abierto en la última foto que se vio.
- La velocidad y el orden aleatorio se recuerdan en la configuración de la
  aplicación (`configuracion.json`, como el tema), no en la biblioteca.
  Por defecto: 5 s, en orden.
- Mientras dura el pase, el salvapantallas y la suspensión de la pantalla no
  se activan, si el sistema lo permite (en Linux con Wayland puede no
  funcionar: no es un error).

### Vista de carpetas
- **Entrada «Carpetas»** en la barra lateral, debajo de Álbumes. Arriba, dos
  pestañas:
  - **Biblioteca**: las carpetas de `Originales/` tal y como están en el disco
    (`2024` → `07`). El nombre de un mes se enseña con su nombre («07 ·
    julio») si la carpeta es un número de 01 a 12 dentro de un año.
  - **Origen**: una tarjeta por importación, con el nombre de la carpeta que
    se importó y la fecha («DCIM · 14 nov 2026 · 412 fotos»), y dentro, sus
    subcarpetas tal y como estaban en el origen.
- **Navegación.** Una ruta de migas arriba («Biblioteca › 2024 › 07») y, en
  cada carpeta, primero sus subcarpetas como tarjetas (portada, nombre y
  número de fotos, contando las de las subcarpetas) y después la cuadrícula
  de las fotos que están **directamente** en esa carpeta, con la misma
  cuadrícula, selección, visor y menús de siempre.
- **Qué fotos cuentan.** Como en Álbumes y Etiquetas: archivadas o no (las
  archivadas con la caja de la búsqueda), nunca la Papelera, y una tarjeta por
  pila con la portada (spec 023). Una carpeta sin fotos fuera de la Papelera
  no sale.
- **Orden.** Subcarpetas por nombre, con números en orden natural (`2` antes
  que `10`), de la más reciente a la más antigua cuando todas son años o meses.
  Las fotos, por fecha como en el resto de vistas.
- **Origen de las fotos de antes.** Las fotos importadas antes de esta versión
  no tienen carpeta de origen guardada: no salen en Origen, y la pestaña lo
  dice en una línea («Las fotos importadas antes del 0.x no tienen carpeta de
  origen»). No se intenta adivinar.
- **Importación.** Cada importación se anota: el **nombre** de la carpeta
  elegida (no su ruta completa, que es de otro equipo: regla 2 de
  CLAUDE.md), la fecha y cuántas fotos copió. Cada foto copiada guarda su
  carpeta dentro del origen, relativa a la carpeta elegida. Las fotos que no
  se copian porque ya estaban (duplicadas o en la Papelera) conservan su
  origen anterior.
- **Detalles** (spec 011) añade una línea «Carpeta de origen: DCIM/100CANON
  (importada el 14 nov 2026)» cuando se sabe; al pulsarla abre esa carpeta.

### Colección «Archivos grandes»
- Nueva tarjeta en la fila «Colecciones» de Explorar, la última. Su portada es
  el archivo más grande y su texto «N archivos · 23,4 GB».
- **Qué archivos.** Fotos y vídeos de **10 MB o más** (`size_bytes` del
  original), sin archivadas ni Papelera, como las otras colecciones. Aquí
  **no se aplica la regla de pilas**: cada archivo sale por separado, porque lo
  que interesa es lo que ocupa cada uno.
- **Orden.** Del más grande al más pequeño. En vez de cabeceras de día, la
  cuadrícula va por tramos: «1 GB o más», «100 MB a 1 GB», «10 a 100 MB»;
  cada tramo empieza en una fila nueva.
  Cada miniatura lleva el tamaño abajo a la derecha («2,3 GB»).
- Lo demás es igual que en cualquier colección: seleccionar, archivar, enviar
  a la Papelera, exportar. Al enviar a la Papelera no se libera espacio hasta
  vaciarla (ya lo dice la spec 015).

## Datos

### Migración 0023 (`0023_carpetas.sql`)
```sql
-- Carpetas de Originales/: una fila por carpeta con fotos. Se mantiene sola
-- con disparadores al dar de alta una foto o cambiar su rel_path.
CREATE TABLE folders (
    id    INTEGER PRIMARY KEY,
    path  TEXT NOT NULL UNIQUE          -- 'Originales/2024/07', sin '/' final
);
ALTER TABLE photos ADD COLUMN folder_id INTEGER REFERENCES folders (id);

-- Importaciones (desde esta versión).
CREATE TABLE imports (
    id           INTEGER PRIMARY KEY,
    source_name  TEXT    NOT NULL,      -- último componente de la carpeta elegida
    started_at   INTEGER NOT NULL,
    copied       INTEGER NOT NULL DEFAULT 0
);
-- Carpetas dentro de cada origen, relativas a la carpeta elegida ('' = la raíz).
CREATE TABLE source_folders (
    id         INTEGER PRIMARY KEY,
    import_id  INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    path       TEXT    NOT NULL,
    UNIQUE (import_id, path)
);
ALTER TABLE photos ADD COLUMN source_folder_id INTEGER REFERENCES source_folders (id);
-- Índices completos: uno parcial sobre trashed_at confunde al planificador
-- en Favoritos y Papelera.
CREATE INDEX photos_folder ON photos (folder_id);
CREATE INDEX photos_source_folder ON photos (source_folder_id);
CREATE INDEX photos_size ON photos (size_bytes DESC, id DESC);
```
La migración rellena `folders` y `photos.folder_id` de las fotos que ya hay a
partir de `rel_path`. Si otra spec fusiona antes una migración con este
número, esta pasa al siguiente libre (se avisa al gestor).

### Núcleo (`mnemos-core`)
- `folders.rs`:
  - `folder_tree(FolderKind::Biblioteca | Origen) -> Vec<FolderNode>`: el árbol
    completo en una llamada (con miles de fotos son unas pocas decenas de
    carpetas). `FolderNode { name, path, folder: Option<i64>, photos,
    photos_total, cover, cover_edit_version, children }`; en Origen el primer
    nivel son las importaciones (`import: Option<ImportInfo>`).
  - `View::Folder(i64)` y `View::SourceFolder(i64)` en `timeline.rs`, con la
    condición de Álbumes (archivadas sí, Papelera no, regla de pilas).
  - `PhotoDetails.source_folder: Option<SourceFolderInfo>`.
- `import.rs`: crea la fila de `imports` al empezar, anota
  `source_folder_id` en cada foto copiada y `copied` al terminar (también si
  se cancela).
- `collections.rs`: `Collection::Large` (`"grandes"`, umbral
  `LARGE_FILE_BYTES = 10 * 1024 * 1024`), sin regla de pilas, ordenada por
  `size_bytes`. `Filter` gana un campo `sections` (`Fecha` o `Tamano`): con
  `Tamano`, `month` y `day` de `GridPhoto` son el tramo (`"t3"`, `"t2"`,
  `"t1"`) y `view_months` devuelve los tramos con su número de fotos.
  `GridPhoto.size_bytes` nuevo. `CollectionCard.total_bytes: Option<u64>`.
- `slideshow.rs`: `slides(view) -> Vec<Slide>` y `search_slides(query)`,
  con `Slide { id, edit_version }`, en el orden de la vista, sin vídeos, como
  mucho 100 000. Una sola consulta: el pase no pide páginas.

### Tauri
- `arbol_carpetas(tipo)`, `diapositivas(vista)`, `diapositivas_busqueda(consulta)`.
- `configuracion.json`: `diapositivas: { segundos: 3 | 5 | 10, aleatorio: bool }`
  con `guardar_diapositivas`.
- Evitar el salvapantallas durante el pase: `keepawake` u otra crate
  permisiva si pasa `cargo deny`; si no hay ninguna, se deja fuera.

### Interfaz
- `lib/diapositivas/`: `Diapositivas.svelte` (pantalla, fundido, barra,
  teclado, precarga) y `estado.svelte.ts` (lista, posición, temporizador,
  aleatorio). Probado con temporizadores falsos.
- `lib/carpetas/`: `Carpetas.svelte` (pestañas, migas, tarjetas y cuadrícula).
- Explorar: tarjeta «Archivos grandes»; cuadrícula: cabeceras por tramo y
  etiqueta de tamaño.

## Casos límite
- **Disco desconectado durante el pase**: la foto que falla se salta; si
  fallan 3 seguidas, el pase se para con el aviso de biblioteca no disponible
  de siempre.
- **Foto sin vista previa** (formato no compatible, RAW sin miniatura): sale el
  marcador «Sin vista previa» con el nombre durante el tiempo normal.
- **Una sola foto**: el pase la enseña fija; siguiente y anterior no hacen
  nada.
- **La vista cambia durante el pase** (otra ventana, importación): el pase
  sigue con la lista que tenía; una foto enviada a la Papelera mientras tanto
  se salta.
- **Nombres de carpeta** con tildes, espacios, emojis o `\` de Windows: las
  rutas se guardan con `/` y como texto UTF-8 (`RelPath`); un nombre que no
  es UTF-8 válido se guarda con `to_string_lossy`.
- **Importar la raíz de un disco** (`E:\` o `/media/usb`): el nombre de la
  importación es la etiqueta o el último componente; si no hay ninguno, «Disco».
- **Mover fotos de mes** (spec de organización, `organize.rs`): el disparador
  actualiza `folder_id` con el nuevo `rel_path`; una carpeta que se queda sin
  fotos deja de salir (la fila se queda, no molesta).
- **Archivos de más de 4 GB**: `size_bytes` es `INTEGER` de 64 bits; el
  formato del tamaño va hasta TB.

## Criterios de aceptación
- [ ] El pase se puede empezar desde el visor, un álbum, una etiqueta, un
      recuerdo y una carpeta, con `F5` y con el botón.
- [ ] Pausa, anterior, siguiente, velocidad, aleatorio y `Esc` funcionan; la
      velocidad y el aleatorio se recuerdan al reiniciar la app.
- [ ] Al salir del pase empezado en el visor, el visor queda en la última foto.
- [x] Carpetas › Biblioteca enseña `Originales/AAAA/MM` con recuentos que
      coinciden con las fotos fuera de la Papelera (pruebas
      `arbol_de_biblioteca_con_anos_y_meses` y
      `recuentos_sin_papelera_y_con_pilas` en
      `crates/mnemos-core/src/folders.rs`).
- [x] Una importación nueva sale en Carpetas › Origen con sus subcarpetas y
      Detalles enseña la carpeta de origen (pruebas
      `anota_la_importacion_y_la_carpeta_de_origen_de_cada_foto` en
      `crates/mnemos-core/src/import.rs` y `arbol_de_origen` en
      `crates/mnemos-core/src/folders.rs`).
- [x] «Archivos grandes» enseña solo archivos de 10 MB o más, del mayor al
      menor, con su tamaño, por tramos (pruebas `grandes_desde_10_mib_justos`,
      `grandes_paginan_por_tamano_e_id_sin_repetir_ni_saltar` y
      `grandes_van_por_tramos_de_tamano` en
      `crates/mnemos-core/src/collections.rs`).
- [x] `slides` y `folder_tree` tardan menos de 100 ms con 10 000 fotos
      (medidas `rendimiento_diapositivas` y `rendimiento_carpetas` en
      `docs/rendimiento.md`).
- [x] Los originales no se modifican (prueba automática en
      `tests/originales_intactos.rs`: importar, ver carpetas, pase; prueba
      `carpetas_grandes_y_diapositivas_no_tocan_los_originales` en
      `crates/mnemos-core/tests/originales_intactos.rs`).

## Fuera de alcance
- Música, transiciones a elegir, efecto Ken Burns.
- Reproducir vídeos dentro del pase (hasta que los vídeos funcionen bien en
  Sway; spec 019).
- Crear, renombrar o mover carpetas desde la app: la vista de carpetas es solo
  para mirar (mover originales lo prohíbe la regla 1).
- Guardar la ruta completa del origen o volver a importar desde él.
- Carpeta de origen para las fotos importadas antes de esta spec.
- Elegir el umbral de «Archivos grandes» en Ajustes.

## Decisiones de Paulo (8 dic)
1. **Vídeos en el pase**: se saltan.
2. **Umbral de «Archivos grandes»**: 10 MB.
3. **Orden aleatorio**: sí.
4. **Tramos de «Archivos grandes»**: cada tramo empieza en una fila nueva.
5. Capturas del diseño `028-*` aprobadas.

## Coordinación con otras specs
- 025, 026 y 027 se construyen a la vez: 026 y 027 también tocan
  `explore.rs`, `collections.rs` y `timeline.rs`. Quien fusione después trae
  `develop` y resuelve.
- Migración 0023, indicada por el gestor.

## Tareas (≤1 h cada una)
1. [x] Capturas del diseño (pase con barra, carpetas Biblioteca y Origen con
       migas, «Archivos grandes» en Explorar y su cuadrícula por tramos), claro
       y oscuro, para aprobar.
2. [x] `mnemos-core`: migración 0023 con disparadores y relleno de
       `folders`; pruebas de la migración.
3. [x] `mnemos-core`: `import.rs` anota la importación y la carpeta de origen
       de cada foto; `PhotoDetails.source_folder`.
4. [x] `mnemos-core`: `folders.rs` (`folder_tree`, orden natural) y
       `View::Folder`/`View::SourceFolder`.
5. [x] `mnemos-core`: `Collection::Large`, secciones por tramo en `Filter`,
       `GridPhoto.size_bytes`, `CollectionCard.total_bytes`.
6. [x] `mnemos-core`: `slideshow.rs` (`slides`, `search_slides`) y prueba de
       rendimiento con 10 000 fotos.
7. [x] Tauri: comandos, configuración del pase y tipos TypeScript.
8. [x] Interfaz: pantalla del pase (estado, temporizador, precarga, teclado).
9. [x] Interfaz: botones «Diapositivas» y `F5` en visor, álbum, etiqueta,
       recuerdo y carpeta.
10. [x] Interfaz: Carpetas (barra lateral, pestañas, migas, tarjetas,
        cuadrícula) y línea en Detalles.
11. [x] Interfaz: tarjeta «Archivos grandes» y cuadrícula por tramos.
12. [x] `tests/originales_intactos.rs` y sección en `docs/arquitectura.md`.
        (Hecha en #227: prueba
        `carpetas_grandes_y_diapositivas_no_tocan_los_originales` y sección
        «Carpetas, importaciones y archivos grandes (spec 028)».)
13. [x] Probarlo en la app real con la biblioteca del disco (Paulo, 16 dic).
