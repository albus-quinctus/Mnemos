# Medir en el equipo real

Todas las cifras de `docs/rendimiento.md` salen de un contenedor con disco
rápido y bibliotecas sintéticas. Para cerrar la F1 falta su criterio de salida
(`docs/roadmap.md`): **10 000 fotos reales fluidas desde el HDD externo**. Esta
guía junta todo lo que hay que medir en el equipo de Paulo, con el disco `FOTOS`
en `/media/lilith/FOTOS` y la biblioteca en `/media/lilith/FOTOS/MNEMOS`.

Orden recomendado: preparar (0), pruebas sintéticas (1), miniaturas y RAW
reales (2 y 3), la app con la biblioteca del disco (4) y pegar la tabla (5).

## Qué escribe cada paso

MNEMOS nunca modifica, mueve ni borra un original (regla 1). Ninguno de estos
pasos escribe en `Originales/`:

| Paso | Lee | Escribe |
|---|---|---|
| Compilar (`cargo`, `pnpm`) | el repositorio | `CARGO_TARGET_DIR` y `node_modules/`, en el disco interno |
| 1. Pruebas sintéticas | nada del disco externo | una carpeta temporal del disco interno (`TMPDIR`), que se borra al acabar |
| 2 y 3. `medir_miniaturas` | las fotos de una carpeta | nada, o las miniaturas en la carpeta de salida que le des (en el disco interno) |
| 4. App y `mnemos` | la biblioteca | solo `.mnemos/` de la biblioteca (base, miniaturas, copias diarias) |

Lo único que la app borra son fotos de la Papelera: al abrir la biblioteca elimina
para siempre las fotos que llevan más de 30 días en ella (spec 015). Antes de
abrirla, mira qué hay en la Papelera (paso 4).

Lo más seguro es medir sobre una copia entera de la biblioteca en otro HDD
parecido. Si no la hay, con la app cerrada, guarda antes una copia de `.mnemos/`
en el disco interno (base, miniaturas y copias). Con ella se puede volver atrás
de cualquier cosa de esta guía:

```bash
rsync -a /media/lilith/FOTOS/MNEMOS/.mnemos/ ~/copia-mnemos-antes-de-medir/
```

Los pasos 2 y 3 solo leen, así que se pueden hacer con el disco montado en solo
lectura (comprueba antes con `lsblk -f` cuál es la partición). La app y
`mnemos` necesitan escribir en `.mnemos/`: con el disco en solo lectura la app
se niega a abrir la biblioteca. Para el paso 4 vuelve a montarlo normal.

```bash
udisksctl unmount -b /dev/sdX1 && udisksctl mount -b /dev/sdX1 -o ro
```

## 0. Preparar

Todo desde la carpeta del repositorio, en el disco interno y en `develop` al
día. La compilación va fuera del disco externo; repite el `export` en cada
terminal nueva:

```bash
export CARGO_TARGET_DIR="$HOME/mnemos-target"
```

```bash
cargo build --release -p mnemos-cli
```

Datos del equipo para la tabla:

```bash
lscpu | grep 'Model name'; nproc; free -h; uname -r; lsblk -o NAME,MODEL,TRAN,FSTYPE,SIZE
```

Para medir con la caché fría (como al enchufar el disco), vacía la caché del
sistema justo antes de cada medida del HDD (o desenchufa y vuelve a enchufar el
disco):

```bash
sync && echo 3 | sudo tee /proc/sys/vm/drop_caches
```

## 1. Pruebas sintéticas del núcleo

Crean una biblioteca de 10 000 fotos en una carpeta temporal, nunca tocan el
disco externo y fallan si una medida pasa de su objetivo. Miden la CPU y SQLite
del equipo, no el HDD. Lánzalas de una en una, con el equipo en reposo; la
primera compila unos minutos.

La carpeta temporal sale de `TMPDIR` (por defecto `/tmp`). En Debian 13 `/tmp`
está en memoria (compruébalo con `findmnt /tmp`); para medir en el disco
interno, crea `~/mnemos-tmp` y antepón `TMPDIR=~/mnemos-tmp` a cada orden. La
más grande (`rendimiento`) ocupa unos cientos de MB mientras dura.

Ninguna lee variables de entorno salvo `rendimiento.rs`: `MNEMOS_FOTOS=50000`
cambia el número de fotos de sus dos pruebas (10 000 por defecto).

Apertura con `quick_check` (spec 022):

```bash
cargo test --release -p mnemos-core --test rendimiento_apertura -- --ignored --nocapture abrir_con_10_000_fotos
```

Comprobar 10 000 archivos (spec 022):

```bash
cargo test --release -p mnemos-core --test rendimiento_comprobar -- --ignored --nocapture comprobar_10_000_archivos
```

Lugares sin conexión (spec 026):

```bash
cargo test --release -p mnemos-core --test rendimiento_lugares -- --ignored --nocapture lugares_con_10_000_fotos
```

Duplicados parecidos (spec 027):

```bash
cargo test --release -p mnemos-core --test rendimiento_parecidas -- --ignored --nocapture parecidas_con_10_000_huellas
```

Live Photos y fotos con movimiento (spec 025):

```bash
cargo test --release -p mnemos-core --test rendimiento_movimiento -- --ignored --nocapture movimiento_con_10_000_fotos
```

Árbol de carpetas (spec 028):

```bash
cargo test --release -p mnemos-core --test rendimiento_carpetas -- --ignored --nocapture arbol_de_carpetas_con_10_000_fotos
```

Diapositivas (spec 028):

```bash
cargo test --release -p mnemos-core --test rendimiento_diapositivas -- --ignored --nocapture diapositivas_con_10_000_fotos
```

Etiquetas (spec 016):

```bash
cargo test --release -p mnemos-core --test rendimiento_etiquetas -- --ignored --nocapture etiquetas_con_10_000_fotos
```

Explorar (spec 021):

```bash
cargo test --release -p mnemos-core --test rendimiento_explorar -- --ignored --nocapture explorar_con_10_000_fotos
```

Filtros de la búsqueda (spec 024):

```bash
cargo test --release -p mnemos-core --test rendimiento_filtros -- --ignored --nocapture filtros_con_10_000_fotos
```

Pilas (spec 023):

```bash
cargo test --release -p mnemos-core --test rendimiento_pilas -- --ignored --nocapture pilas_con_10_000_fotos
```

Indexar, miniaturas, cuadrícula, búsqueda, favoritos y Papelera (specs 002,
003, 006 y 015; crea JPEG de verdad y tarda un par de minutos):

```bash
cargo test --release -p mnemos-core --test rendimiento -- --ignored --nocapture biblioteca_de_10000_fotos
```

Duplicados exactos (spec 010):

```bash
cargo test --release -p mnemos-core --test rendimiento -- --ignored --nocapture duplicados_en_10000_fotos
```

10 000 huellas parecidas, la medida de la spec 027:

```bash
cargo test --release -p mnemos-core --lib -- --ignored --nocapture diez_mil_huellas_en_menos_de_un_segundo
```

Primera carga de la lista de ciudades (spec 026):

```bash
cargo test --release -p mnemos-core --lib -- --ignored --nocapture mide_la_primera_carga
```

## 2. Miniaturas con fotos reales

`medir_miniaturas` genera la miniatura de cada foto de **una** carpeta (no
entra en subcarpetas) y saca la mediana y el mínimo de varias repeticiones.
Solo lee las fotos. Con un tercer argumento guarda cada miniatura como
`<nombre>.miniatura.jpg` en esa carpeta: dale una del disco interno.

La primera pasada de cada foto no se cronometra, así que la cifra es decodificar
y reducir con tu CPU, no la lectura del HDD (eso se ve en el paso 4).

Elige una carpeta con fotos de cámara de 12 a 24 MP y otra de móvil:

```bash
cargo run --release -p mnemos-imaging --example medir_miniaturas -- /media/lilith/FOTOS/MNEMOS/Originales/2024/05 5 /tmp/mnemos-miniaturas
```

Anota la «suma de medianas» dividida entre el número de fotos y la más lenta.
Mira unas cuantas miniaturas de `/tmp/mnemos-miniaturas`: bien giradas y sin
defectos.

## 3. Vistas previas RAW de cada marca

MNEMOS no revela los RAW: enseña el JPEG que la cámara guarda dentro
(`crates/mnemos-imaging/src/raw.rs`). Reconoce DNG, CR2, CR3, NEF, NRW, ARW,
RAF, ORF, RW2, PEF y SRW. `medir_miniaturas` pasa por ese extractor, así que
sirve también para probarlo.

Busca un RAW de cada tipo en la biblioteca (solo lee; tarda un rato):

```bash
for ext in dng cr2 cr3 nef nrw arw raf orf rw2 pef srw; do find /media/lilith/FOTOS/MNEMOS/Originales -type f -iname "*.$ext" -print -quit; done
```

Copia uno de cada marca a una carpeta del disco interno (`cp` solo lee el
original):

```bash
mkdir -p ~/mnemos-raw && cp -n "/media/lilith/FOTOS/MNEMOS/Originales/<ruta del RAW>" ~/mnemos-raw/
```

```bash
cargo run --release -p mnemos-imaging --example medir_miniaturas -- ~/mnemos-raw 3 /tmp/mnemos-raw-miniaturas
```

Cada RAW debe salir con su tamaño y sin `error:`. Abre las miniaturas: bien
giradas (sobre todo ORF y CR3, que guardan la orientación aparte). Para ver la
vista previa a tamaño completo, abre esos RAW en el visor de la app (paso 4):
**falta una orden** que guarde la vista previa entera sin abrir la app.

## 4. Las 10 000 fotos en la app

### Compilar

```bash
cd apps/desktop && pnpm install --frozen-lockfile && pnpm tauri build
```

La AppImage queda en `$CARGO_TARGET_DIR/release/bundle/appimage/`. También vale
la del zip portátil de Actions. Ejecútala **desde el disco interno** y sin un
`mnemos-portatil.json` al lado: así los ajustes van a `~/.config` y no se
escribe nada en el disco salvo `.mnemos/`. (Desde el disco, en modo portátil,
crea además `.mnemos-portatil/` en la raíz del disco.)

Comprueba que la biblioteca tiene unas 10 000 fotos o más:

```bash
"$CARGO_TARGET_DIR/release/mnemos" info /media/lilith/FOTOS/MNEMOS
```

Y mira la Papelera: lo que lleve más de 30 días se eliminará al abrir la app.
Si hay algo que quieras conservar, no sigas y avisa:

```bash
"$CARGO_TARGET_DIR/release/mnemos" papelera /media/lilith/FOTOS/MNEMOS
```

### Medir

La app no tiene registro de tiempos (`MNEMOS_REGISTRO_VIDEO` solo informa de
los vídeos): se mide con cronómetro. Lánzala desde una terminal para ver los
avisos. `WEBKIT_SHOW_FPS=1` pinta los fotogramas por segundo en una esquina, si
tu WebKitGTK lo admite:

```bash
WEBKIT_SHOW_FPS=1 "$CARGO_TARGET_DIR"/release/bundle/appimage/*.AppImage
```

Con la caché fría (paso 0), observa:

1. **Primera cuadrícula:** desde que lanzas la app (abre la última biblioteca)
   o pulsas «Abrir biblioteca…» hasta ver la cuadrícula con miniaturas.
2. **Desplazamiento:** arrastra la barra de arriba abajo y desplázate seguido
   unos segundos. ¿Se traba? ¿Cuánto tardan en llenarse las celdas vacías?
3. **Visor:** abre una foto de cámara y un RAW. ¿Cuánto tarda en verse nítida?
   Pasa a la siguiente con las flechas.
4. **Memoria** después de recorrerlo todo (no debe crecer con la biblioteca):

```bash
ps -C mnemos-desktop,WebKitWebProcess -o rss=,comm=
```

### Miniaturas de la cola (opcional)

Si todas las fotos tienen ya miniatura, la cola no hace nada. Para medirla con
fotos reales desde el HDD, con la app cerrada, aparta las miniaturas dentro de
`.mnemos/` (no toca nada más) y abre la app: las vuelve a generar con 2 hilos,
primero las que se ven.

```bash
mv /media/lilith/FOTOS/MNEMOS/.mnemos/miniaturas /media/lilith/FOTOS/MNEMOS/.mnemos/miniaturas-antes
```

Cuenta las generadas cada minuto mientras la app trabaja:

```bash
watch -n 60 'find /media/lilith/FOTOS/MNEMOS/.mnemos/miniaturas -type f | wc -l'
```

Cuando acabe y todo se vea bien, `miniaturas-antes` se puede borrar.

### Con `mnemos`, sobre la biblioteca real

Volver a indexar sin cambios (lee las carpetas y las fechas de los archivos):

```bash
time "$CARGO_TARGET_DIR/release/mnemos" index /media/lilith/FOTOS/MNEMOS
```

Comprobar la biblioteca (lee todos los originales: tarda; si se corta,
continúa al relanzar):

```bash
time "$CARGO_TARGET_DIR/release/mnemos" verificar /media/lilith/FOTOS/MNEMOS
```

## 5. Resultados

Copia esto al final de `docs/rendimiento.md` y rellénalo. «—» es que no hay
objetivo; entre paréntesis, la cifra del contenedor para comparar.

```markdown
## Resultados en el equipo real (AAAA-MM-DD)
Equipo: <CPU>, <núcleos> núcleos, <RAM> GB. Sistema: <Debian y versión>, núcleo <uname -r>, Sway, WebKitGTK <versión>. Disco: <modelo>, <USB 2.0 o 3.0>, exFAT. Biblioteca: <n.º> fotos, <GB>, <n.º> RAW.

### Núcleo, pruebas sintéticas (TMPDIR en <memoria o disco interno>)
| Paso | Tiempo | Objetivo |
|---|---|---|
| Abrir la biblioteca con `quick_check` (`rendimiento_apertura`) | | menos de 200 ms |
| Comprobar 10 000 archivos, primera vuelta (`rendimiento_comprobar`) | | — (1,23 s) |
| `run_place_jobs` sobre 10 000 fotos (`rendimiento_lugares`) | | — (2,2 s) |
| `explore()` con lugares (`rendimiento_lugares`) | | menos de 100 ms |
| `similar_summary` y primera página, distancia 8 (`rendimiento_parecidas`) | | menos de 1 s |
| Vista más lenta (`rendimiento_movimiento`) | | menos de 100 ms |
| `live_pending` (`rendimiento_movimiento`) | | menos de 2 s |
| `folder_tree` de la biblioteca (`rendimiento_carpetas`) | | menos de 100 ms |
| `slides` más lenta (`rendimiento_diapositivas`) | | menos de 100 ms |
| Poner una etiqueta a 10 000 (`rendimiento_etiquetas`) | | menos de 300 ms |
| Listar 500 etiquetas (`rendimiento_etiquetas`) | | menos de 50 ms |
| `explore` completo (`rendimiento_explorar`) | | menos de 100 ms |
| Peor filtro (`rendimiento_filtros`) | | menos de 100 ms |
| Peor vista con pilas (`rendimiento_pilas`) | | menos de 100 ms |
| `auto_stack_pending` (`rendimiento_pilas`) | | menos de 2 s |
| Indexar 10 000 fotos (`rendimiento`) | | — (0,52 s) |
| Generar las miniaturas (`rendimiento`) | | — (100 s) |
| Página más lenta de la cuadrícula (`rendimiento`) | | menos de 100 ms |
| Búsqueda más lenta (`rendimiento`) | | menos de 100 ms |
| Duplicados exactos, primera página (`rendimiento`) | | menos de 100 ms |
| 10 000 huellas parecidas (`similar.rs`) | | menos de 1 s |
| Primera carga de las ciudades (`geodata.rs`) | | — (0,12 s) |

### Fotos reales (`medir_miniaturas`)
| Medida | Resultado | Objetivo |
|---|---|---|
| Miniatura de cámara, <MP> MP (mediana por foto) | | — (24 MP: 132–382 ms) |
| Miniatura de móvil, <MP> MP (mediana por foto) | | — (12 MP: 66 ms) |
| Vista previa RAW: <marcas que funcionan> | | todas sin error |
| Vista previa RAW: <marcas que fallan> | | — |

### App con la biblioteca del HDD, caché fría
| Medida | Resultado | Objetivo |
|---|---|---|
| Hasta la primera cuadrícula con miniaturas | | — |
| Desplazamiento continuo | | 60 fps, sin tirones |
| Celdas vacías al saltar a otra zona | | — |
| Abrir el visor hasta ver la foto nítida (JPEG) | | menos de 100 ms |
| Abrir el visor hasta ver la foto nítida (RAW) | | menos de 100 ms |
| Pasar a la siguiente foto | | menos de 100 ms |
| Memoria tras recorrer toda la biblioteca | | no crece con la biblioteca |
| Miniaturas de la cola (por minuto) | | — (unos 10 ms por foto con 2 hilos) |
| `mnemos index` sin cambios | | — (30 ms) |
| `mnemos verificar` | | — |
```

Si algo no va fluido, anota qué se ve (celdas en blanco, tirones, visor
borroso) y en qué zona de la biblioteca: con eso se decide si hace falta la
caché de vistas grandes que espera en `docs/progreso.md`.
