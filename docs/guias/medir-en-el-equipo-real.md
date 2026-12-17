# Medir en el equipo real

Casi todas las cifras de `docs/rendimiento.md` salen de un contenedor con disco
rápido y bibliotecas sintéticas. El criterio de salida de la F1
(`docs/roadmap.md`), **10 000 fotos reales fluidas desde el HDD externo**, se
midió el 17 de diciembre de 2026 con esta guía (resultados en
`docs/rendimiento.md`, «Equipo real»). Esta guía junta todo lo que hay que
medir en el equipo de Paulo, con el disco `FOTOS` en `/media/lilith/FOTOS` y la
biblioteca en la raíz del disco (`Originales/` y `.mnemos/` en
`/media/lilith/FOTOS`).

Orden recomendado: preparar (0), pruebas sintéticas (1), miniaturas y RAW
reales (2 y 3), la app con la biblioteca del disco (4), una copia de prueba
indexada desde cero (5) y pegar la tabla (6).

## Qué escribe cada paso

MNEMOS nunca modifica, mueve ni borra un original (regla 1). Ninguno de estos
pasos escribe en `Originales/`:

| Paso | Lee | Escribe |
|---|---|---|
| Compilar (`cargo`, `pnpm`) | el repositorio | `CARGO_TARGET_DIR` y `node_modules/`, en el disco interno |
| 1. Pruebas sintéticas | nada del disco externo | una carpeta temporal del disco interno (`TMPDIR`), que se borra al acabar |
| 2 y 3. `medir_miniaturas` | las fotos de una carpeta | nada, o las miniaturas en la carpeta de salida que le des (en el disco interno) |
| 4. App y `mnemos` | la biblioteca | solo `.mnemos/` de la biblioteca (base, miniaturas, copias diarias) |
| 5. Copia de prueba | una muestra de `Originales/` | una carpeta aparte, fuera de `Originales/` y `.mnemos/` de la biblioteca (la copia y su propio `.mnemos/`) |

Lo único que la app borra son fotos de la Papelera: al abrir la biblioteca elimina
para siempre las fotos que llevan más de 30 días en ella (spec 015). Antes de
abrirla, mira qué hay en la Papelera (paso 4).

Lo más seguro es medir sobre una copia entera de la biblioteca en otro HDD
parecido. Si no la hay, con la app cerrada, guarda antes una copia de `.mnemos/`
en el disco interno (base, miniaturas y copias). Con ella se puede volver atrás
de cualquier cosa de esta guía:

```bash
rsync -a /media/lilith/FOTOS/.mnemos/ ~/copia-mnemos-antes-de-medir/
```

Los pasos 2 y 3 solo leen, así que se pueden hacer con el disco montado en solo
lectura (comprueba antes con `lsblk -f` cuál es la partición). La app y
`mnemos` necesitan escribir en `.mnemos/`: con el disco en solo lectura la app
se niega a abrir la biblioteca. Para los pasos 4 y 5 vuelve a montarlo normal.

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
cargo run --release -p mnemos-imaging --example medir_miniaturas -- /media/lilith/FOTOS/Originales/2024/05 5 /tmp/mnemos-miniaturas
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
for ext in dng cr2 cr3 nef nrw arw raf orf rw2 pef srw; do find /media/lilith/FOTOS/Originales -type f -iname "*.$ext" -print -quit; done
```

Copia uno de cada marca a una carpeta del disco interno (`cp` solo lee el
original):

```bash
mkdir -p ~/mnemos-raw && cp -n "/media/lilith/FOTOS/Originales/<ruta del RAW>" ~/mnemos-raw/
```

```bash
cargo run --release -p mnemos-imaging --example medir_miniaturas -- ~/mnemos-raw 3 /tmp/mnemos-raw-miniaturas
```

Cada RAW debe salir con su tamaño y sin `error:`. Abre las miniaturas: bien
giradas (sobre todo ORF y CR3, que guardan la orientación aparte).

Para ver la vista previa a tamaño completo sin abrir la app:

```bash
cargo run --release -p mnemos-cli -- vista-previa ~/mnemos-raw /tmp/mnemos-raw-vistas
```

Guarda la de cada RAW como `<nombre>.jpg` (por ejemplo, `IMG_0001.CR3.jpg`) e
imprime su tamaño y orientación; el JPEG sale sin girar. Solo lee los RAW y
nunca pisa un archivo: para repetirla, borra antes `/tmp/mnemos-raw-vistas` o
usa otra carpeta. Con un solo RAW: `vista-previa <raw> <destino.jpg>`.

La orden llega con el PR de `feat/cli-vista-previa-raw`. Hasta que entre en
`develop`, abre esos RAW en el visor de la app (paso 4).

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
"$CARGO_TARGET_DIR/release/mnemos" info /media/lilith/FOTOS
```

Y mira la Papelera: lo que lleve más de 30 días se eliminará al abrir la app.
Si hay algo que quieras conservar, no sigas y avisa:

```bash
"$CARGO_TARGET_DIR/release/mnemos" papelera /media/lilith/FOTOS
```

### Medir

Lanza la app desde una terminal con `MNEMOS_REGISTRO_TIEMPOS=1`: escribe en la
terminal (no en la biblioteca ni en ningún archivo) cuánto tarda cada paso, en
milisegundos desde que arrancó. `WEBKIT_SHOW_FPS=1` pinta además los fotogramas
por segundo en una esquina, si tu WebKitGTK lo admite. Para guardar lo que
salga, añade `2>&1 | tee ~/mnemos-tiempos.txt`:

```bash
MNEMOS_REGISTRO_TIEMPOS=1 WEBKIT_SHOW_FPS=1 "$CARGO_TARGET_DIR"/release/bundle/appimage/*.AppImage 2>&1 | tee ~/mnemos-tiempos.txt
```

Salen líneas como estas:

```text
MNEMOS tiempos     412 ms · biblioteca abierta (abrirla: 180 ms)
MNEMOS tiempos     455 ms · primera página de la cuadrícula: 500 fotos en 9 ms (43 ms desde la apertura)
MNEMOS tiempos     590 ms · relectura del EXIF: 10000 fotos en 95 ms
MNEMOS tiempos     980 ms · primera cuadrícula con miniaturas pintadas: 24 miniaturas (568 ms desde la apertura)
MNEMOS tiempos    1203 ms · miniaturas: 3012 por hacer (buscarlas: 760 ms)
MNEMOS tiempos    7310 ms · visor: Originales/2024/07/IMG_0001.CR2 (RAW) nítida en 850 ms
```

La línea «relectura del EXIF» solo sale la vez que se hace esa relectura, una
por biblioteca (ver «Relectura de la orientación con el HDD frío», más abajo);
«buscarlas» no la cuenta.

Con la caché fría (paso 0), anota:

1. **Primera cuadrícula:** las líneas «biblioteca abierta», «primera página» y
   «primera cuadrícula con miniaturas pintadas». Si abres la biblioteca con
   «Abrir biblioteca…», mira los milisegundos «desde la apertura».
2. **Desplazamiento:** arrastra la barra de arriba abajo y desplázate seguido
   unos segundos. ¿Se traba? ¿Cuánto tardan en llenarse las celdas vacías?
   (esto no sale en el registro).
3. **Visor:** abre una foto de cámara y un RAW, y apunta sus líneas «visor: …
   nítida en N ms». La primera que abres es la que mide la carga; al pasar a
   la siguiente con las flechas ya está precargada y da casi cero.
4. **Memoria** después de recorrerlo todo (no debe crecer con la biblioteca):

```bash
ps -C mnemos-desktop,WebKitWebProcess -o rss=,comm=
```

### Primer vídeo de la sesión (solo AppImage)

La primera vez que se usa un vídeo en cada sesión (abrir uno o generar la
miniatura de uno nuevo), GStreamer carga su registro de plugins. La AppImage lo
guarda en `.mnemos-portatil/gstreamer/` en el disco (o en
`~/.cache/mnemos/gstreamer/` si no es portátil) y llega a los plugins por un
enlace de ruta fija en `$XDG_RUNTIME_DIR/mnemos/`, para que el registro siga
valiendo aunque la AppImage se monte en otra carpeta (ver
`entorno_linux.rs`). Para medirlo, abre un vídeo nada más arrancar y cuenta
los escáneres de plugins desde otra terminal:

```bash
ps -C gst-plugin-scanner --no-headers | wc -l
```

- **Primera ejecución de una versión nueva:** un solo escáner y una espera de
  ~1,3 s (antes: ~247 escáneres y ~3,7 s en cada sesión).
- **Siguientes:** ningún escáner y sin espera apreciable.
- `~/.cache/gstreamer-1.0/` no debe cambiar de fecha.

### Miniaturas de la cola (opcional)

Si todas las fotos tienen ya miniatura, la cola no hace nada. Para medirla con
fotos reales desde el HDD, con la app cerrada, aparta las miniaturas dentro de
`.mnemos/` (no toca nada más) y abre la app: las vuelve a generar con 2 hilos,
primero las que se ven.

```bash
mv /media/lilith/FOTOS/.mnemos/miniaturas /media/lilith/FOTOS/.mnemos/miniaturas-antes
```

Con `MNEMOS_REGISTRO_TIEMPOS=1`, la terminal dice cuántas hay por hacer al
abrir, cuántas se hacen cada minuto y, al acabar, el total y la media:

```text
MNEMOS tiempos   61203 ms · miniaturas: 118 en el último minuto (118 hechas, 0 fallidas, 2894 por hacer)
MNEMOS tiempos 1530000 ms · miniaturas: cola vacía, 3012 en 1529 s (118 por minuto)
```

Cuando acabe y todo se vea bien, `miniaturas-antes` se puede borrar.

### Con `mnemos`, sobre la biblioteca real

Volver a indexar sin cambios (lee las carpetas y las fechas de los archivos):

```bash
time "$CARGO_TARGET_DIR/release/mnemos" index /media/lilith/FOTOS
```

Comprobar la biblioteca (lee todos los originales: tarda; si se corta,
continúa al relanzar):

```bash
time "$CARGO_TARGET_DIR/release/mnemos" verificar /media/lilith/FOTOS
```

## 5. Indexar desde cero en una copia de prueba

`mnemos index` sobre la biblioteca real (paso 4) solo mide una pasada sin
cambios: las fotos ya están en la base. Para medir el indexado completo hace
falta una biblioteca nueva. El indexado completo lee cada foto entera (para su
huella) y su EXIF, y luego busca Live Photos y pilas.

**Nunca en la biblioteca real.** No borres ni apartes el `.mnemos/` de
la biblioteca real para esto: perderías álbumes, etiquetas, ediciones y la Papelera.

### Preparar la copia

La copia es una carpeta aparte con una muestra de fotos en `Originales/`.
Ponla en el mismo HDD, fuera de `Originales/` y `.mnemos/`, para medir la lectura del disco. Si
no cabe, ponla en el disco interno: entonces mide la CPU, no el HDD. Mira antes
el espacio libre y lo que ocupa la muestra:

```bash
df -h /media/lilith/FOTOS && du -sh /media/lilith/FOTOS/Originales/2024
```

Copia unas 10 000 fotos (por ejemplo, uno o dos años). `rsync` solo lee los
originales; `-a` conserva las fechas de los archivos:

```bash
mkdir -p /media/lilith/FOTOS/mnemos-prueba/Originales && rsync -a /media/lilith/FOTOS/Originales/2024 /media/lilith/FOTOS/mnemos-prueba/Originales/
```

Crea la biblioteca de prueba. `init` acepta una carpeta que ya tiene fotos:
solo crea `.mnemos/` al lado de `Originales/` y debe decir `Fotos: 0`.

```bash
"$CARGO_TARGET_DIR/release/mnemos" init /media/lilith/FOTOS/mnemos-prueba
```

### Medir

Vacía la caché del sistema (paso 0) justo antes de cada orden. Primero, el
indexado completo:

```bash
time "$CARGO_TARGET_DIR/release/mnemos" index /media/lilith/FOTOS/mnemos-prueba
```

Después, las miniaturas de toda la copia (en un solo hilo; la app usa 2):

```bash
time "$CARGO_TARGET_DIR/release/mnemos" miniaturas /media/lilith/FOTOS/mnemos-prueba
```

Anota:

- dónde está la copia (HDD o disco interno) y si la caché estaba fría;
- cuántas fotos (la línea «Nuevas») y cuántos GB (`du -sh` de la copia);
- el tiempo `real` de cada orden y las fotos por segundo;
- los errores, si los hay: cuántos y de qué tipo.

Para repetir desde cero, borra **solo el `.mnemos/` de la copia** y vuelve a
hacer `init`. Comprueba dos veces la ruta: es `mnemos-prueba`, no la raíz del disco.

```bash
rm -rf /media/lilith/FOTOS/mnemos-prueba/.mnemos
```

Cuando acabes, la copia entera se puede borrar igual
(`/media/lilith/FOTOS/mnemos-prueba`).

### Relectura de la orientación con el HDD frío

Llega con el PR de `feat/exif-tolerante` (decisión 010). Antes, un EXIF dañado
se descartaba entero y la foto se quedaba con orientación 1. Con ese PR,
MNEMOS relee **una sola vez** la orientación de todas las fotos que la tienen
a 1: al abrir la biblioteca en la app (en segundo plano; la cola de miniaturas
espera a que acabe) y al final de `mnemos index`. Al acabar guarda la marca
`orientacion_exif_tolerante` en `library_meta` y no lo vuelve a hacer.

Abre cada foto y lee solo su cabecera. En el contenedor, 10 000 fotos en caché
tardan 68–79 ms. En un HDD frío pesa abrir cada archivo: eso es lo que falta
medir. Se mide en la copia de prueba, donde se puede repetir.

Hasta que el PR entre en `develop`, compila `mnemos` desde esa rama:

```bash
git fetch origin && git switch --detach origin/feat/exif-tolerante && cargo build --release -p mnemos-cli
```

1. Indexa la copia con este `mnemos` (sección anterior). Si ya estaba
   indexada, un `index` más hace la pasada y pone la marca.
2. Medida de referencia, con la marca puesta: vacía la caché y lanza un
   `index` sin cambios.

   ```bash
   time "$CARGO_TARGET_DIR/release/mnemos" index /media/lilith/FOTOS/mnemos-prueba
   ```

3. Quita la marca **en la copia** para provocar la pasada otra vez (hace falta
   `sqlite3`: `sudo apt install sqlite3`). Nunca en el `.mnemos/mnemos.db` de la raíz del disco:

   ```bash
   sqlite3 /media/lilith/FOTOS/mnemos-prueba/.mnemos/mnemos.db "DELETE FROM library_meta WHERE key = 'orientacion_exif_tolerante'"
   ```

4. Vacía la caché y repite el mismo `index`. La diferencia con el punto 2 es
   lo que tarda la relectura. Se puede repetir desde el punto 3.

Cuántas fotos relee (las de orientación 1):

```bash
sqlite3 /media/lilith/FOTOS/mnemos-prueba/.mnemos/mnemos.db "SELECT count(*) FROM photos WHERE media_kind = 'foto' AND orientation = 1"
```

Cómo vaciar la caché del sistema en cada sistema:

- Linux: `sync && echo 3 | sudo tee /proc/sys/vm/drop_caches`
- macOS: `sync && sudo purge`
- Windows: no hay una orden sencilla; reinicia el equipo, o desconecta el
  disco y vuelve a conectarlo.

Anota las fotos releídas, el tiempo de referencia, el tiempo con la pasada y
la diferencia. Al acabar, vuelve a `develop` y recompila:

```bash
git switch develop && cargo build --release -p mnemos-cli
```

## 6. Resultados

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

### Copia de prueba (<HDD o disco interno>, caché fría)
| Medida | Resultado | Objetivo |
|---|---|---|
| Indexar desde cero, <n.º> fotos, <GB> (`mnemos index`) | | — (0,52 s, sintéticas) |
| Miniaturas de la copia, 1 hilo (`mnemos miniaturas`) | | — |
| `mnemos index` sin cambios, de referencia | | — |
| Relectura de la orientación, <n.º> fotos (diferencia) | | — (10 000 en caché: 68–79 ms) |
```

Si algo no va fluido, anota qué se ve (celdas en blanco, tirones, visor
borroso) y en qué zona de la biblioteca: con eso se decide si hace falta la
caché de vistas grandes que espera en `docs/progreso.md`.
