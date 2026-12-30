# 031 · Copias de visionado de vídeos en Windows

- Estado: borrador
- Fase: F3

## Qué y por qué
En Windows, MNEMOS no reproduce los vídeos HEVC (H.265) del móvil: el visor
dice «Este vídeo no se puede reproducir en este equipo» y solo ofrece «Abrir
con otra aplicación» (prueba de Paulo, 30 dic). Quiero que se vean dentro de
MNEMOS en cualquier Windows, sin instalar nada aparte, como ya pasa en Linux.

La causa: en Windows la interfaz la dibuja WebView2, el motor de Edge que trae
el sistema. WebView2 solo decodifica HEVC con una GPU que lo admita **y** la
extensión «Extensiones de vídeo HEVC» de la Microsoft Store, y no deja que una
aplicación le añada códecs. En Linux sí se pudo porque WebKitGTK usa GStreamer,
que la AppImage lleva dentro (spec 019); macOS reproduce HEVC de serie.

**Elegido por Paulo el 30 dic:** llevar un `ffmpeg` reducido dentro de la
versión de Windows y, cuando el motor web no pueda con un vídeo, hacer una
**copia de visionado** en H.264 que sí entiende. Es el camino B que la spec 019
dejó para «si la prueba con los vídeos reales lo pide». Ver la decisión 014.

**Por confirmar antes de la tarea 2:** que los vídeos que fallan en Windows
sean HEVC y que los H.264 (WhatsApp) sí se reproducen. Si también fallan los
H.264, la causa es otra (el servidor local de la decisión 013) y esta spec se
para.

## Comportamiento
- **Cuándo.** Solo en Windows y solo cuando el `<video>` del visor falla con
  `MEDIA_ERR_SRC_NOT_SUPPORTED` o `MEDIA_ERR_DECODE`. Un vídeo que WebView2
  reproduce no se convierte nunca.
- **Si ya hay copia**, el visor la reproduce directamente, sin aviso. Se
  comprueba antes de cargar el original, así que la segunda vez es inmediata.
- **Si no hay copia**, en el sitio del vídeo, sobre la miniatura apagada:
  «Preparando el vídeo para este equipo… 34 %», con una barra y el botón
  «Cancelar». Al terminar empieza a reproducirse solo. Debajo sigue «Abrir con
  otra aplicación».
- **Al pasar a otro elemento o cerrar el visor** la preparación se cancela y
  se borra lo hecho. Solo hay una preparación a la vez.
- **Si no se puede** (ffmpeg falta, el archivo está dañado, códec que ni
  ffmpeg conoce, disco lleno): el aviso de siempre, «Este vídeo no se puede
  reproducir en este equipo», con el motivo en pequeño y «Abrir con otra
  aplicación».
- **La copia** es un MP4 H.264 + AAC, como mucho de 1920 px por el lado largo
  (no se agranda), con el giro ya aplicado, los mismos fotogramas por segundo
  (tope 60), audio estéreo y `faststart` para que empiece a verse enseguida.
  Es para mirar, no para guardar: el original sigue siendo el que se exporta,
  copia, comprueba y abre con otra aplicación.
- **Dónde.** En la biblioteca, `.mnemos/visionado/v1/<ab>/<huella>.mp4`, por
  huella como las miniaturas. Viaja con el disco: preparado en un Windows, se
  ve al momento en otro. Se escribe en `.mnemos/tmp/` y se mueve a su sitio al
  terminar; al abrir la biblioteca se borran las copias a medias de `tmp/`.
- **Miniaturas.** En Windows, si la interfaz no puede sacar la miniatura de un
  vídeo (el mismo problema de códec), el núcleo la saca con ffmpeg (un
  fotograma, sin convertir el vídeo) y la guarda como cualquier miniatura.
- **Ajustes (spec 013)**, sección nueva «Vídeos», solo en Windows: «Copias de
  visionado: 23 vídeos, 1,2 GB» y el botón «Borrar copias», con confirmación.
  Se rehacen solas cuando haga falta.
- **Papelera (spec 015).** Eliminar para siempre un vídeo borra también su
  copia de visionado (es de `.mnemos/`, no un original).
- **Detalles (spec 011).** Si se está viendo la copia, una línea más:
  «Reproduciendo una copia de visionado (1080p)».
- **Lo demás no cambia:** Linux y macOS siguen como hoy, sin ffmpeg; duplicados,
  exportar, Comprobar y fotos con movimiento usan el original.

## Casos límite
- Disco desconectado a mitad de la preparación: ffmpeg falla, se borra lo de
  `tmp/` si se puede y el visor dice «El archivo no está disponible», como con
  un original que falta.
- Disco lleno: se para, se borra la copia a medias y el motivo es «No queda
  sitio en el disco».
- Vídeo de varios GB o de una hora: la barra avanza por el tiempo convertido;
  se puede cancelar en cualquier momento.
- Vídeo dañado o truncado: si ffmpeg saca algo reproducible se usa; si no,
  el aviso de siempre.
- Dos ventanas o dos equipos con la misma biblioteca a la vez no se dan
  (spec 005), pero por si acaso el nombre en `tmp/` es único y el `rename`
  final no pisa una copia completa.
- Rutas con caracteres especiales o en la raíz de una unidad (`E:\`): ffmpeg
  recibe la ruta como argumento, sin pasar por la consola.
- Windows N (sin Media Feature Pack): WebView2 no reproduce ni H.264. Fuera de
  alcance; el aviso de siempre.
- `ffmpeg.exe` borrado o bloqueado por un antivirus: el aviso de siempre con
  «Falta el componente de vídeo de MNEMOS».

## Criterios de aceptación
- [ ] En Windows, un HEVC 4K del móvil que hoy da el aviso se prepara y se
      reproduce dentro de MNEMOS, con sonido, giro correcto y saltos en la barra.
- [ ] La segunda vez (y en otro Windows con el mismo disco) se reproduce sin
      preparar.
- [ ] Un vídeo que WebView2 ya reproduce no se convierte.
- [ ] Cancelar o salir del visor no deja archivos en `.mnemos/visionado/` ni
      en `.mnemos/tmp/`.
- [ ] Los vídeos HEVC tienen miniatura en Windows.
- [ ] El zip de Windows crece como mucho 25 MB; se mide y se anota.
- [ ] Linux y macOS no cambian (ni tamaño ni comportamiento).
- [ ] Los originales no se modifican (prueba automática, `originales_intactos`).

## Fuera de alcance
- Preparar todos los vídeos de golpe o al importar (se puede añadir después a
  Ajustes si la espera molesta).
- Reproducir mientras se convierte.
- ffmpeg en Linux y macOS.
- Editar o recortar vídeos.

## Tareas (≤1 h cada una)
1. [ ] CI: compilar en `portatil.yml` un `ffmpeg.exe` reducido y fijo (ver
       decisión 014), guardarlo en caché y comprobar que arranca; medir el tamaño.
2. [ ] Empaquetado: `ffmpeg.exe` junto a `mnemos.exe` en el zip y como
       `externalBin`; `AVISOS.txt` con su licencia, versión, opciones de
       compilación y dónde está el código fuente.
3. [ ] Núcleo: módulo `visionado` con la ruta por huella, limpieza de `tmp/`
       al abrir, tamaño total y borrado; pruebas con `tests/fixtures/`.
4. [ ] Escritorio: comando `preparar_visionado(id)` que lanza ffmpeg sin
       consola (`CREATE_NO_WINDOW`), lee el progreso (`-progress pipe:1`),
       emite eventos, cancela matando el proceso y mueve el resultado.
5. [ ] Escritorio: el servidor local (decisión 013) sirve
       `…/visionado/<id>` con las mismas reglas que `…/video/<id>`.
6. [ ] Interfaz: el visor pide la copia si existe, y si el vídeo falla muestra
       la preparación con barra y «Cancelar»; cancelar al salir.
7. [ ] Miniaturas de vídeo con ffmpeg cuando la interfaz no puede (Windows).
8. [ ] Ajustes «Vídeos» (tamaño y «Borrar copias») y borrado de la copia al
       eliminar para siempre.
9. [ ] Detalles: línea «Reproduciendo una copia de visionado».
10. [ ] `originales_intactos` con preparar, cancelar y borrar copias; docs
       (`arquitectura.md`, `progreso.md`).
11. [ ] Capturas de diseño (preparando, error, Ajustes) para el OK de Paulo.
12. [ ] Prueba de Paulo en Windows con los vídeos HEVC reales.
