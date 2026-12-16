# 013 · Los vídeos se sirven con un servidor HTTP local

- Fecha: 2026-12-15
- Estado: aceptada (15 dic 2026)

## Contexto
La interfaz pide las miniaturas, las fotos y los vídeos por el protocolo propio `mnemos://` (spec 002, `media.rs`). Para los vídeos (spec 019) y los clips de las fotos con movimiento (spec 025) se sirve por trozos, con `Range` y respuesta 206.

En la AppImage de Linux **ningún vídeo se reproduce**, ni en el visor ni para sacar la miniatura: `MEDIA_ERR_SRC_NOT_SUPPORTED` (prueba real del 15 dic). No son los códecs: los decodificadores H.264 y H.265 van en la AppImage. WebKitGTK reproduce con GStreamer, que lee los medios por URI, y su elemento de origen solo acepta `http`, `https` y `blob`. Con `WEBKIT_GST_ALLOWED_URI_PROTOCOLS=mnemos` se pasa ese primer filtro, pero GStreamer no tiene ningún manejador para `mnemos:`. En Windows (WebView2) y macOS (WKWebView) el protocolo propio sí funciona.

Comprobado con el WebKitGTK 2.52 del contenedor de desarrollo: el mismo vídeo WebM servido desde un esquema propio da el error 4; servido desde `http://127.0.0.1` se reproduce y se puede pintar en un `<canvas>` con `crossOrigin = "anonymous"`.

## Decisión
Los vídeos y los clips se sirven desde un **servidor HTTP mínimo dentro de la app**, en los tres sistemas (elección de Paulo, 15 dic). Las imágenes siguen por `mnemos://`.

- `apps/desktop/src-tauri/src/servidor_medios.rs`, solo con la biblioteca estándar de Rust: un hilo que acepta conexiones y uno por conexión, con `keep-alive`.
- Escucha en `127.0.0.1`, en un puerto que elige el sistema en cada arranque.
- Cada arranque genera una **clave de 128 bits** con el generador del sistema (`getrandom`, que ya estaba en el árbol por `tempfile` y `uuid`) que va en la ruta: `http://127.0.0.1:<puerto>/<clave>/video/<id>` y `…/movimiento/<id>`. Sin la clave, 404. Se compara sin cortar en el primer byte distinto.
- La cabecera `Host` tiene que ser exactamente `127.0.0.1:<puerto>` (421 si no), contra el *DNS rebinding*.
- Solo `GET`, `HEAD` y `OPTIONS`; cualquier otro método, 405. Una petición con cuerpo, 400. Cabecera de más de 8 KiB, 431. Como mucho 64 conexiones a la vez y 60 s sin actividad.
- Solo ids, nunca rutas: el archivo lo localiza la biblioteca, igual que en `mnemos://`. La lectura de rangos, el 416 y el origen permitido para el `<canvas>` son los de `media.rs`, sin copiar código.
- **Sin el tope de 4 MiB de `mnemos://`.** GStreamer pide el vídeo sin `Range`, o con `bytes=N-` al saltar, y espera recibirlo hasta el final. Sin `Range` se responde 200 con el vídeo entero; con un rango, 206 con exactamente ese rango. El archivo se copia a la conexión por partes, sin tenerlo entero en memoria. (La primera versión cortaba en 4 MiB como `mnemos://`: en la prueba real del 15 dic los vídeos grandes se quedaban en el primer segundo.)
- La base `http://127.0.0.1:<puerto>/<clave>` llega a la interfaz con un guion inicial de la ventana (`window.__MNEMOS_MEDIOS__`); `media.ts` la usa en `videoUrl` y `movimientoUrl`. Si el servidor no arranca, se sigue pidiendo por `mnemos://`.
- CSP: `media-src` admite `http://127.0.0.1:*`. Nada más se abre: ni `img-src` ni `connect-src`.

## Alternativas consideradas
- **Solo en Linux.** Menos cambio en Windows y macOS, que hoy funcionan, pero dos caminos distintos que probar y mantener. Paulo prefirió uno solo.
- **Un elemento de origen de GStreamer para `mnemos:`.** Habría que escribirlo en C o con `gstreamer-rs`, registrarlo en el proceso de WebKit (que es otro) y empaquetarlo en la AppImage. Mucho más frágil.
- **`blob:` desde la interfaz.** Obliga a leer el vídeo entero en memoria de la página: no vale para vídeos de varios GB ni permite saltar sin descargarlo todo.
- **Un crate de servidor HTTP** (`tiny_http`, `hyper`). Más dependencias para lo que son unas 200 líneas con una sola ruta.

## Consecuencias
- Los vídeos deberían reproducirse en la AppImage de Linux. **Hay que probarlo en los tres sistemas en un equipo real**: en Windows y macOS cambia un camino que hoy funciona (WebView2 y WKWebView pidiendo a `127.0.0.1` desde `http://tauri.localhost` y `tauri://localhost`).
- Mientras la app está abierta hay un puerto TCP escuchando en `127.0.0.1`. Desde otra página o programa del mismo equipo no se puede leer nada sin la clave, que solo conoce la ventana de la app. Ningún cortafuegos debería preguntar: no escucha fuera del propio equipo.
- `mnemos://…/video/<id>` y `…/movimiento/<id>` se quedan como respaldo.
- Con `MNEMOS_REGISTRO_VIDEO=1`, la salida de errores dice en qué puerto arranca el servidor y cada petición de vídeo, como antes.
