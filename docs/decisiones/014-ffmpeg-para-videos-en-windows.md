# 014 · ffmpeg dentro de la versión de Windows para las copias de visionado

- Fecha: 2026-12-30
- Estado: aceptada (30 dic 2026)

## Contexto
WebView2, el motor web de MNEMOS en Windows, no reproduce HEVC salvo con GPU
compatible y la extensión HEVC de la Microsoft Store, y no admite códecs que
traiga la aplicación (spec 031). En Linux el problema se resolvió con GStreamer
dentro de la AppImage (spec 019); en macOS no existe. La spec 019 dejó abierta
la opción de llevar ffmpeg (camino B) si las pruebas reales lo pedían. Paulo lo
eligió el 30 dic tras comparar estas opciones.

## Decisión
- Un **`ffmpeg.exe` propio, reducido y estático**, solo en la versión de
  Windows, compilado en el CI (`portatil.yml`) a partir de una versión fija del
  código fuente de FFmpeg, con su suma comprobada, y guardado en la caché del CI.
- Solo lo necesario: los demuxers de los formatos de la spec 019 (`mov`/`mp4`,
  `matroska`/`webm`, `avi`, `mpegts`, `asf`, `3gp`), sus decodificadores
  (HEVC, H.264, MPEG-4, VP8/9, AV1 si cabe, MPEG-2, WMV, y AAC, MP3, AMR, Opus),
  los filtros de escala y giro, el muxer `mp4`, el codificador AAC nativo y el
  de H.264, y el protocolo `file`. **Sin red** (`--disable-network`), sin
  dispositivos y sin `ffplay`/`ffprobe`.
- **Codificador H.264:** `h264_mf` (Media Foundation de Windows, que usa la GPU
  cuando la hay y cuya licencia de patentes cubre Windows) y, si no está o
  falla, `libx264` con `-preset veryfast`. La decodificación, con
  `-hwaccel d3d11va` cuando funcione y por software si no. En la tarea 1 se
  mide si `libx264` compensa sus ~3 MB; sin él la compilación puede ser LGPL.
- ffmpeg se lanza como **programa aparte** (`std::process::Command`, sin
  consola, sin shell), no enlazado: si se cuelga o un archivo dañado lo hace
  fallar, MNEMOS sigue en pie y lo mata al cancelar o al salir.
- Las copias van en `.mnemos/visionado/v1/` dentro de la biblioteca, por huella.

## Alternativas consideradas
- **Pedir la extensión HEVC de Microsoft.** Sin coste en la app, pero hay que
  instalarla en cada equipo donde se enchufe el disco (va contra la idea de
  portátil), necesita la Store y no funciona sin GPU con HEVC.
- **Reproductor propio con libmpv** (`tauri-plugin-libmpv`). Reproduce todo,
  pero pinta en una capa nativa detrás de la página con la ventana
  transparente (frágil en Wayland/Sway), añade 30–60 MB, en Linux y macOS
  depende del libmpv del sistema y obliga a rehacer controles, miniaturas y
  fotos con movimiento.
- **ffmpeg compilado a WebAssembly.** Decodificar 4K por software dentro de la
  página es demasiado lento.
- **ffmpeg completo ya compilado** (los paquetes habituales de Windows).
  Sin trabajo de CI, pero 80–130 MB y cientos de formatos y protocolos que no
  hacen falta y amplían lo que un archivo malicioso puede atacar.
- **VP9/WebM en vez de H.264.** Libre de regalías y WebView2 lo decodifica
  siempre, pero convertir es varias veces más lento. Queda como respaldo si
  H.264 diera problemas (por ejemplo, en Windows N).
- **Convertir al importar.** Ocupa disco y tiempo con vídeos que quizá nunca
  se miren; y en Linux y macOS no hace falta.

## Consecuencias
- El zip de Windows crece (estimación 10–25 MB; se mide en la tarea 1) y el CI
  de Windows tarda más la primera vez (luego tira de caché).
- **Licencia:** FFmpeg es LGPL 2.1+, o GPL si lleva `libx264`; las dos encajan
  con la GPL-3.0-or-later de MNEMOS. `AVISOS.txt` dirá la versión, las opciones
  de compilación y dónde está el código fuente, y el script de compilación
  vive en `empaquetado/`.
- **Patentes:** decodificar HEVC y codificar H.264 por software están cubiertos
  por patentes (por eso Microsoft cobra la extensión). Para un programa libre y
  gratuito el riesgo práctico es bajo (VLC, mpv o Kodi hacen lo mismo), pero no
  es cero. Usar `h264_mf` reduce la parte de codificar.
- La primera vez que se abre un vídeo HEVC hay una espera (se mide en la prueba
  real) y la biblioteca ocupa más (unos 45 MB por minuto a 1080p, a 6 Mbit/s), con «Borrar
  copias» en Ajustes.
- ffmpeg lee archivos que pueden venir de cualquier sitio: por eso va reducido,
  sin red, como proceso aparte y con versión fija que Dependabot no ve; hay que
  subirla a mano cuando FFmpeg publique arreglos de seguridad (anotado en
  `docs/progreso.md`).
