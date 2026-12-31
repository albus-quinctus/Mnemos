//! Protocolo `mnemos://` (spec 002): sirve miniaturas y fotos a la interfaz.
//!
//! La interfaz pide las imágenes por el id de la foto, nunca por una ruta:
//! `mnemos://localhost/miniatura/<id>`, `mnemos://localhost/foto/<id>` y
//! `mnemos://localhost/original/<id>`, la foto sin la edición, que es sobre la
//! que trabaja el editor (en
//! Windows, `http://mnemos.localhost/...`). El núcleo traduce el id a su ruta
//! relativa, así que no se puede pedir ningún archivo fuera de la biblioteca.
//!
//! Si la foto está editada (spec 009), las dos imágenes salen con la receta
//! aplicada: la miniatura editada que guarda la cola y la foto generada en
//! memoria. La versión va en la ETag, para que el navegador no reutilice la
//! imagen de antes de editar.
//!
//! Los vídeos (spec 019) se piden con `mnemos://localhost/video/<id>` y se
//! sirven **por trozos** (`Range`, respuesta 206): WebKit y AVFoundation no
//! reproducen ni dejan saltar sin eso, y un vídeo de varios GB no cabe en
//! memoria. Desde la decisión 013 la interfaz los pide al servidor local
//! (`servidor_medios.rs`), que responde con estas mismas funciones; por
//! `mnemos://` quedan de respaldo.
//!
//! El clip incrustado de una foto con movimiento (spec 025) se pide con
//! `mnemos://localhost/movimiento/<id>` y se sirve igual, por trozos, pero
//! solo con los bytes del clip dentro del archivo de la foto: los rangos
//! cuentan desde el principio del clip y nunca se lee fuera de él.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use mnemos_core::PhotoMedia;
use mnemos_core::thumbnails::thumbnail_rel_path_for;
use tauri::http::{Response, StatusCode, header};

/// Qué imagen se pide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Thumbnail,
    Photo,
    /// La foto sin la receta de edición, para el editor (spec 009).
    Original,
    /// El vídeo tal cual, por trozos (spec 019).
    Video,
    /// El clip incrustado de una foto con movimiento, por trozos (spec 025).
    Motion,
    /// La copia de visionado de un vídeo (spec 031). Se sirve como un vídeo
    /// más: ver `visionado::como_video`.
    Viewing,
}

/// Lee `/miniatura/<id>` o `/foto/<id>`. La barra puede llegar codificada
/// (`%2F`), como la genera `convertFileSrc`.
pub fn parse(path: &str) -> Option<(Kind, i64)> {
    let path = path
        .trim_start_matches('/')
        .replace("%2F", "/")
        .replace("%2f", "/");
    let (kind, id) = path.split_once('/')?;
    let kind = match kind {
        "miniatura" => Kind::Thumbnail,
        "foto" => Kind::Photo,
        "original" => Kind::Original,
        "video" => Kind::Video,
        "movimiento" => Kind::Motion,
        "visionado" => Kind::Viewing,
        _ => return None,
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((kind, id.parse().ok()?))
}

/// Respuesta para una foto ya localizada en la biblioteca de `root`.
pub fn respond(
    root: &Path,
    kind: Kind,
    media: &PhotoMedia,
    if_none_match: Option<&str>,
) -> Response<Vec<u8>> {
    // La huella identifica el contenido, y la versión la edición: si no
    // cambian, el navegador reutiliza lo que ya tiene.
    let edit = if kind == Kind::Original {
        None
    } else {
        media.edit
    };
    let version = edit.map(|e| e.version);
    let etag = media.content_hash.as_deref().map(|h| {
        let prefix = match kind {
            Kind::Thumbnail => "m",
            Kind::Photo => "f",
            Kind::Original => "o",
            Kind::Video | Kind::Motion | Kind::Viewing => "v",
        };
        match version {
            Some(v) => format!("\"{prefix}-e{v}-{h}\""),
            None => format!("\"{prefix}-{h}\""),
        }
    });
    if etag.is_some() && etag.as_deref() == if_none_match {
        return build(StatusCode::NOT_MODIFIED, None, etag, Vec::new());
    }
    match kind {
        Kind::Thumbnail => {
            // Sin huella, o con una que no es válida, no hay miniatura.
            let Some(rel) = media
                .content_hash
                .as_deref()
                .and_then(|hash| thumbnail_rel_path_for(hash, version))
            else {
                return status(StatusCode::NOT_FOUND);
            };
            match mnemos_imaging::read_regular_limited(
                &root.join(rel),
                mnemos_imaging::MAX_THUMBNAIL_FILE,
            ) {
                Ok(jpeg) => build(StatusCode::OK, Some("image/jpeg"), etag, jpeg),
                // Aún no generada: la interfaz muestra el hueco.
                Err(_) => status(StatusCode::NOT_FOUND),
            }
        }
        // Se atienden con `respond_video` y `respond_clip`, que necesitan la
        // cabecera `Range`.
        Kind::Video => respond_video(&media.rel_path.to_path(root), None),
        Kind::Motion | Kind::Viewing => status(StatusCode::NOT_FOUND),
        Kind::Photo | Kind::Original => {
            let path = media.rel_path.to_path(root);
            if let Some(edit) = edit {
                return match mnemos_imaging::display_image_edited(
                    &path,
                    media.orientation,
                    &edit.geometry,
                ) {
                    Ok(img) => build(StatusCode::OK, Some("image/jpeg"), etag, img.jpeg),
                    Err(err) => display_error(&err),
                };
            }
            match mnemos_imaging::web_mime(&path) {
                // Se lee entera: una de más de 512 MiB no se sirve.
                Ok(Some(mime)) => {
                    match mnemos_imaging::read_regular_limited(
                        &path,
                        mnemos_imaging::MAX_IMAGE_FILE,
                    ) {
                        Ok(bytes) => build(StatusCode::OK, Some(mime), etag, bytes),
                        Err(err) if mnemos_imaging::is_too_large(&err) => {
                            status(StatusCode::UNSUPPORTED_MEDIA_TYPE)
                        }
                        Err(_) => status(StatusCode::NOT_FOUND),
                    }
                }
                Ok(None) => match mnemos_imaging::display_image(&path, media.orientation) {
                    Ok(img) => build(StatusCode::OK, Some("image/jpeg"), etag, img.jpeg),
                    Err(err) => display_error(&err),
                },
                // El archivo no está en el disco.
                Err(_) => status(StatusCode::NOT_FOUND),
            }
        }
    }
}

/// Mayor trozo de vídeo que se devuelve de una vez. El motor web pide el
/// siguiente cuando lo necesita.
pub const VIDEO_CHUNK: u64 = 4 << 20;

/// Un vídeo, o el clip de una foto con movimiento, abierto para servirlo:
/// los `total` bytes de `file` que empiezan en `base`.
pub struct Window {
    file: File,
    mime: &'static str,
    base: u64,
    total: u64,
}

/// Abre el vídeo de `path`, o da el código de error.
pub fn video_window(path: &Path) -> Result<Window, StatusCode> {
    let Some(mime) = video_mime(path) else {
        return Err(StatusCode::NOT_FOUND);
    };
    // Solo un archivo normal: un FIFO dejaría la respuesta esperando.
    let Ok(file) = mnemos_imaging::open_regular(path) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let Ok(total) = file.metadata().map(|m| m.len()) else {
        return Err(StatusCode::NOT_FOUND);
    };
    Ok(Window {
        file,
        mime,
        base: 0,
        total,
    })
}

/// Abre el clip incrustado de una foto con movimiento (spec 025): los
/// `length` bytes que empiezan en `offset` dentro del archivo `path`, como si
/// fueran un vídeo aparte.
pub fn clip_window(path: &Path, offset: u64, length: u64) -> Result<Window, StatusCode> {
    let Ok(mut file) = mnemos_imaging::open_regular(path) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let Ok(size) = file.metadata().map(|m| m.len()) else {
        return Err(StatusCode::NOT_FOUND);
    };
    // El archivo ha cambiado desde que se examinó: el clip ya no cabe.
    if length == 0 || offset.checked_add(length).is_none_or(|end| end > size) {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut head = [0u8; 12];
    let quicktime = length >= 12
        && file.seek(SeekFrom::Start(offset)).is_ok()
        && file.read_exact(&mut head).is_ok()
        && &head[4..8] == b"ftyp"
        && &head[8..12] == b"qt  ";
    let mime = if quicktime {
        "video/quicktime"
    } else {
        "video/mp4"
    };
    Ok(Window {
        file,
        mime,
        base: offset,
        total: length,
    })
}

/// Responde a la petición de un vídeo con el trozo que pide `range`
/// (`bytes=inicio-fin`, `bytes=inicio-` o `bytes=-últimos`). Sin `Range`, un
/// vídeo pequeño sale entero y uno grande, su primer trozo.
pub fn respond_video(path: &Path, range: Option<&str>) -> Response<Vec<u8>> {
    video_window(path).map_or_else(status, |w| respond_window(w, range))
}

/// Como [`respond_video`], para el clip incrustado de una foto con
/// movimiento (spec 025). Los rangos cuentan desde el principio del clip.
pub fn respond_clip(
    path: &Path,
    offset: u64,
    length: u64,
    range: Option<&str>,
) -> Response<Vec<u8>> {
    clip_window(path, offset, length).map_or_else(status, |w| respond_window(w, range))
}

/// Lo que hay que enviar después de la cabecera: `len` bytes de `file` desde
/// `from`. El servidor local (decisión 013) los copia a la conexión por
/// partes, sin tenerlos enteros en memoria.
pub struct Stream {
    pub file: File,
    pub from: u64,
    pub len: u64,
}

/// Para el servidor local: la cabecera de la respuesta, con
/// `Content-Length`, y lo que hay que enviar detrás. A diferencia de
/// `respond_window`, **no corta en trozos de 4 MiB**: por HTTP, GStreamer
/// pide el vídeo sin `Range` o con `bytes=N-` y espera recibirlo hasta el
/// final; un 206 más corto lo deja parado en el primer segundo.
///
/// Sin `Range`, 200 con la ventana entera. Con un rango válido, 206 con
/// exactamente ese rango. Con uno imposible, 416.
pub fn stream_window(window: Window, range: Option<&str>) -> (Response<Vec<u8>>, Option<Stream>) {
    let Window {
        file,
        mime,
        base,
        total,
    } = window;
    let (code, start, len) = match range.map(|r| parse_range(r, total)) {
        None => (StatusCode::OK, 0, total),
        Some(Some((start, end))) => (StatusCode::PARTIAL_CONTENT, start, end + 1 - start),
        Some(None) => {
            let response = video_response(StatusCode::RANGE_NOT_SATISFIABLE, mime)
                .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                .header(header::CONTENT_LENGTH, 0)
                .body(Vec::new())
                .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR));
            return (response, None);
        }
    };
    let Some(from) = base.checked_add(start) else {
        return (status(StatusCode::RANGE_NOT_SATISFIABLE), None);
    };
    let mut response = video_response(code, mime);
    if code == StatusCode::PARTIAL_CONTENT {
        response = response.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{total}", start + len - 1),
        );
    }
    let response = response
        .header(header::CONTENT_LENGTH, len)
        .body(Vec::new())
        .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR));
    let stream = (len > 0).then_some(Stream { file, from, len });
    (response, stream)
}

/// Sirve el trozo que pide `range` de los `total` bytes de `file` que
/// empiezan en `base`. Sin `Range`, una ventana pequeña sale entera y una
/// grande, su primer trozo. Nunca lee fuera de la ventana.
fn respond_window(window: Window, range: Option<&str>) -> Response<Vec<u8>> {
    let Window {
        mut file,
        mime,
        base,
        total,
    } = window;
    let wanted = match range {
        Some(range) => match parse_range(range, total) {
            Some(r) => Some(r),
            None => {
                return video_response(StatusCode::RANGE_NOT_SATISFIABLE, mime)
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .body(Vec::new())
                    .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR));
            }
        },
        None if total <= VIDEO_CHUNK => None,
        None => Some((0, VIDEO_CHUNK - 1)),
    };
    let (start, end) = wanted.unwrap_or((0, total.saturating_sub(1)));
    let end = end.min(start + VIDEO_CHUNK - 1);
    let Ok(len) = usize::try_from(end + 1 - start) else {
        return status(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let mut body = vec![0u8; if total == 0 { 0 } else { len }];
    let Some(from) = base.checked_add(start) else {
        return status(StatusCode::RANGE_NOT_SATISFIABLE);
    };
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_exact(&mut body).is_err() {
        // El disco se ha quitado o el archivo ha cambiado a mitad.
        return status(StatusCode::NOT_FOUND);
    }
    let response = if wanted.is_some() {
        video_response(StatusCode::PARTIAL_CONTENT, mime).header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total}"),
        )
    } else {
        video_response(StatusCode::OK, mime)
    };
    response
        .header(header::CONTENT_LENGTH, body.len())
        .body(body)
        .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
}

fn video_response(code: StatusCode, mime: &str) -> tauri::http::response::Builder {
    Response::builder()
        .status(code)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("X-Content-Type-Options", "nosniff")
}

/// Orígenes de la interfaz de la app: `tauri://localhost` en Linux y macOS,
/// `http(s)://tauri.localhost` en Windows.
const APP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

/// El valor de `Access-Control-Allow-Origin` para una petición con la
/// cabecera `Origin` `origin`: el mismo origen si es el de la app, o el del
/// servidor de desarrollo `dev_origin` (solo se pasa en las compilaciones de
/// depuración); para cualquier otro, ninguno.
pub fn allowed_origin<'a>(origin: Option<&'a str>, dev_origin: Option<&str>) -> Option<&'a str> {
    origin.filter(|o| APP_ORIGINS.contains(o) || Some(*o) == dev_origin)
}

/// Si la ventana puede ir a `url`: solo a la propia interfaz (o al servidor
/// de desarrollo `dev_origin`). Así ninguna página ajena llega a cargarse en
/// la ventana con los guiones iniciales, que llevan la clave del servidor
/// local de vídeos (decisión 013).
pub fn allowed_navigation(url: &tauri::Url, dev_origin: Option<&str>) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let origin = match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    };
    APP_ORIGINS.contains(&origin.as_str()) || Some(origin.as_str()) == dev_origin
}

/// Abre la respuesta de un vídeo al origen de la app, para que la interfaz
/// pueda pintar un fotograma en un `<canvas>` y guardarlo como miniatura
/// (spec 019). A cualquier otro origen no se le pone la cabecera, y el
/// navegador no le deja leer el vídeo.
pub fn allow_origin(
    response: &mut Response<Vec<u8>>,
    origin: Option<&str>,
    dev_origin: Option<&str>,
) {
    let value =
        allowed_origin(origin, dev_origin).and_then(|o| header::HeaderValue::from_str(o).ok());
    let headers = response.headers_mut();
    headers.insert(header::VARY, header::HeaderValue::from_static("origin"));
    match value {
        Some(value) => headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value),
        None => headers.remove(header::ACCESS_CONTROL_ALLOW_ORIGIN),
    };
}

/// Tipo MIME de un vídeo según su extensión, o `None` si no es un vídeo.
fn video_mime(path: &Path) -> Option<&'static str> {
    if !mnemos_imaging::is_video(path) {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" | "mp" => "video/mp4",
        "mov" => "video/quicktime",
        "3gp" => "video/3gpp",
        "3g2" => "video/3gpp2",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mts" | "m2ts" => "video/mp2t",
        "wmv" => "video/x-ms-wmv",
        _ => "application/octet-stream",
    })
}

/// Primer intervalo de `bytes=…` dentro de un archivo de `total` bytes, con el
/// final incluido. `None` si no se puede servir (416).
///
/// La unidad no distingue mayúsculas (RFC 9110 §14.1). Un final o un sufijo
/// demasiado grandes para un `u64` valen como «hasta el final», igual que
/// uno que pasa del tamaño del archivo.
fn parse_range(range: &str, total: u64) -> Option<(u64, u64)> {
    let range = range.trim();
    let unidad = range.get(..6)?;
    if !unidad.eq_ignore_ascii_case("bytes=") {
        return None;
    }
    let spec = &range[6..];
    // Varios intervalos: basta con el primero; el motor web pedirá el resto.
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    let num = |s: &str| -> Option<u64> {
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    // Solo cifras, pero quizá más de las que caben: se queda en `u64::MAX`.
    let hasta = |s: &str| -> Option<u64> {
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse().unwrap_or(u64::MAX))
    };
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => {
            let n = hasta(suffix)?.min(total);
            (total.checked_sub(n)?, total.checked_sub(1)?)
        }
        (start, "") => (num(start)?, total.checked_sub(1)?),
        (start, end) => (num(start)?, hasta(end)?.min(total.checked_sub(1)?)),
    };
    (start <= end && start < total).then_some((start, end))
}

/// Respuesta cuando no se puede generar la foto del visor.
fn display_error(err: &mnemos_imaging::ThumbnailError) -> Response<Vec<u8>> {
    match err {
        mnemos_imaging::ThumbnailError::Io(_) => status(StatusCode::NOT_FOUND),
        // HEIC sin soporte, RAW sin vista previa o imagen dañada.
        _ => status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
    }
}

pub fn status(code: StatusCode) -> Response<Vec<u8>> {
    build(code, None, None, Vec::new())
}

fn build(
    code: StatusCode,
    content_type: Option<&str>,
    etag: Option<String>,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    let mut response = Response::builder()
        .status(code)
        .header(header::CACHE_CONTROL, "no-cache")
        .header("X-Content-Type-Options", "nosniff");
    if let Some(content_type) = content_type {
        response = response.header(header::CONTENT_TYPE, content_type);
    }
    if let Some(etag) = etag {
        response = response.header(header::ETAG, etag);
    }
    response.body(body).unwrap_or_else(|_| {
        let mut fallback = Response::new(Vec::new());
        *fallback.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        fallback
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mnemos_core::Library;

    use super::*;

    #[test]
    fn solo_acepta_ids_numericos() {
        assert_eq!(parse("/miniatura/42"), Some((Kind::Thumbnail, 42)));
        assert_eq!(parse("/foto/7"), Some((Kind::Photo, 7)));
        assert_eq!(parse("/foto%2F7"), Some((Kind::Photo, 7)));
        assert_eq!(parse("/original/7"), Some((Kind::Original, 7)));
        assert_eq!(parse("/video/3"), Some((Kind::Video, 3)));
        assert_eq!(parse("/movimiento/5"), Some((Kind::Motion, 5)));
        assert_eq!(parse("/movimiento%2F5"), Some((Kind::Motion, 5)));
        assert_eq!(parse("/visionado/8"), Some((Kind::Viewing, 8)));
        for bad in [
            "/",
            "/foto/",
            "/foto/-1",
            "/foto/1/2",
            "/foto/../../etc/passwd",
            "/foto/1.jpg",
            "/Originales/a.jpg",
            "/miniatura/99999999999999999999",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    fn library_with(name: &str, format: image::ImageFormat) -> (tempfile::TempDir, Library, i64) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let path = dir.path().join("Originales").join(name);
        image::RgbImage::from_pixel(3000, 2000, image::Rgb([10, 20, 30]))
            .save_with_format(&path, format)
            .unwrap();
        lib.index().unwrap();
        let id = lib
            .connection()
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        (dir, lib, id)
    }

    #[test]
    fn sirve_el_original_si_el_motor_web_lo_entiende() {
        let (dir, lib, id) = library_with("a.jpg", image::ImageFormat::Jpeg);
        let media = lib.photo_media(id).unwrap().unwrap();
        let response = respond(dir.path(), Kind::Photo, &media, None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        let original = fs::read(dir.path().join("Originales/a.jpg")).unwrap();
        assert_eq!(response.body(), &original);

        // Con la misma huella, el navegador reutiliza lo que tiene.
        let etag = response.headers()[header::ETAG]
            .to_str()
            .unwrap()
            .to_owned();
        let again = respond(dir.path(), Kind::Photo, &media, Some(&etag));
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
        assert!(again.body().is_empty());
    }

    /// Hace que `path` mida `len` bytes sin ocupar disco, como archivo
    /// disperso. Lo crea si no existe y conserva lo que ya tenga.
    ///
    /// En Unix basta con alargarlo: lo que no se escribe no ocupa disco. En
    /// Windows, NTFS reserva de verdad todo el tamaño (64 GiB llenan el disco de
    /// la CI) salvo que antes se marque el archivo como disperso con
    /// `fsutil sparse setflag`. Si `fsutil` falla o no existe, el archivo mide
    /// `tope + 1`: lo justo para pasar del tope, que es lo que se comprueba (por
    /// los metadatos, sin leerlo).
    fn archivo_disperso(path: &Path, len: u64, tope: u64) {
        // Se crea y se cierra antes de llamar a `fsutil`, que lo abre por su cuenta.
        drop(
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)
                .unwrap(),
        );
        let len = if cfg!(windows) && !marca_dispersa(path) {
            tope + 1
        } else {
            len
        };
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_len(len)
            .unwrap();
    }

    /// Marca `path` como disperso en NTFS. Indica si se ha podido.
    fn marca_dispersa(path: &Path) -> bool {
        std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// S-05: un original de más de 512 MiB no se carga en memoria para
    /// servirlo, ni tal cual ni convertido.
    #[test]
    fn no_sirve_un_original_por_encima_del_tope() {
        for (nombre, formato) in [
            ("a.jpg", image::ImageFormat::Jpeg),
            ("a.tiff", image::ImageFormat::Tiff),
        ] {
            let (dir, lib, id) = library_with(nombre, formato);
            // Disperso: crece sin escribir datos ni ocupar disco.
            archivo_disperso(
                &dir.path().join("Originales").join(nombre),
                mnemos_imaging::MAX_IMAGE_FILE + 1,
                mnemos_imaging::MAX_IMAGE_FILE,
            );
            let media = lib.photo_media(id).unwrap().unwrap();
            for kind in [Kind::Photo, Kind::Original] {
                let response = respond(dir.path(), kind, &media, None);
                assert_eq!(
                    response.status(),
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "{nombre}"
                );
                assert!(response.body().is_empty());
            }
        }
    }

    #[test]
    fn convierte_en_memoria_lo_que_el_motor_web_no_muestra() {
        let (dir, lib, id) = library_with("a.tiff", image::ImageFormat::Tiff);
        let media = lib.photo_media(id).unwrap().unwrap();
        let response = respond(dir.path(), Kind::Photo, &media, None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        let img = image::load_from_memory(response.body()).unwrap();
        assert_eq!((img.width(), img.height()), (2560, 1707));
        // No se guarda nada en disco.
        assert_eq!(
            fs::read_dir(dir.path().join(".mnemos/tmp"))
                .map(|d| d.count())
                .unwrap_or(0),
            0
        );
    }

    #[test]
    fn la_miniatura_da_404_hasta_que_existe() {
        let (dir, lib, id) = library_with("a.png", image::ImageFormat::Png);
        let media = lib.photo_media(id).unwrap().unwrap();
        assert_eq!(
            respond(dir.path(), Kind::Thumbnail, &media, None).status(),
            StatusCode::NOT_FOUND
        );
        lib.generate_thumbnails().unwrap();
        let response = respond(dir.path(), Kind::Thumbnail, &media, None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    }

    /// S-02: la huella viene de la base, que no es de fiar. Con una
    /// manipulada no se sirve un `.jpg` de fuera de `.mnemos/miniaturas/`.
    #[test]
    fn una_huella_manipulada_no_sirve_archivos_de_fuera() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lib");
        std::fs::create_dir_all(&root).unwrap();
        let mut lib = Library::create(&root).unwrap();
        image::RgbImage::new(10, 10)
            .save_with_format(root.join("Originales/a.png"), image::ImageFormat::Png)
            .unwrap();
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        fs::write(tmp.path().join("victima.jpg"), b"ajeno").unwrap();
        let id = lib
            .connection()
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        let mut media = lib.photo_media(id).unwrap().unwrap();
        media.content_hash = Some("../../../victima".into());
        assert_eq!(
            respond(&root, Kind::Thumbnail, &media, None).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn una_foto_que_no_esta_en_el_disco_da_404() {
        let (dir, lib, id) = library_with("a.png", image::ImageFormat::Png);
        let media = lib.photo_media(id).unwrap().unwrap();
        fs::remove_file(dir.path().join("Originales/a.png")).unwrap();
        assert_eq!(
            respond(dir.path(), Kind::Photo, &media, None).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn no_modifica_el_original() {
        let (dir, lib, id) = library_with("a.tiff", image::ImageFormat::Tiff);
        let path = dir.path().join("Originales/a.tiff");
        let before = fs::read(&path).unwrap();
        let mtime = fs::metadata(&path).unwrap().modified().unwrap();
        let media = lib.photo_media(id).unwrap().unwrap();
        respond(dir.path(), Kind::Photo, &media, None);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    }

    #[test]
    fn una_foto_editada_sale_con_la_receta_y_otra_etag() {
        let (dir, mut lib, id) = library_with("a.jpg", image::ImageFormat::Jpeg);
        let before = respond(
            dir.path(),
            Kind::Photo,
            &lib.photo_media(id).unwrap().unwrap(),
            None,
        );
        let old_etag = before.headers()[header::ETAG].to_str().unwrap().to_owned();
        lib.generate_thumbnails().unwrap();

        let giro = mnemos_imaging::recipe::Geometry {
            rotate: 90,
            ..Default::default()
        };
        lib.save_edit(id, giro).unwrap();
        let media = lib.photo_media(id).unwrap().unwrap();

        // La etiqueta de antes ya no vale: el navegador no reutiliza la foto.
        let response = respond(dir.path(), Kind::Photo, &media, Some(&old_etag));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        let etag = response.headers()[header::ETAG]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(etag.starts_with("\"f-e1-"), "{etag}");
        let img = image::load_from_memory(response.body()).unwrap();
        assert_eq!((img.width(), img.height()), (1707, 2560));
        let again = respond(dir.path(), Kind::Photo, &media, Some(&etag));
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);

        // La miniatura editada da 404 hasta que la genera la cola.
        assert_eq!(
            respond(dir.path(), Kind::Thumbnail, &media, None).status(),
            StatusCode::NOT_FOUND
        );
        lib.generate_thumbnails().unwrap();
        let thumb = respond(dir.path(), Kind::Thumbnail, &media, None);
        assert_eq!(thumb.status(), StatusCode::OK);
        let img = image::load_from_memory(thumb.body()).unwrap();
        assert!(img.height() > img.width());

        // Al volver al original vuelve su miniatura.
        lib.set_edit_version(id, None).unwrap();
        let media = lib.photo_media(id).unwrap().unwrap();
        let thumb = respond(dir.path(), Kind::Thumbnail, &media, None);
        let img = image::load_from_memory(thumb.body()).unwrap();
        assert!(img.width() > img.height());
        let photo = respond(dir.path(), Kind::Photo, &media, Some(&old_etag));
        assert_eq!(photo.status(), StatusCode::NOT_MODIFIED);
    }

    #[test]
    fn el_editor_recibe_la_foto_sin_editar() {
        let (dir, mut lib, id) = library_with("a.jpg", image::ImageFormat::Jpeg);
        let giro = mnemos_imaging::recipe::Geometry {
            rotate: 90,
            ..Default::default()
        };
        lib.save_edit(id, giro).unwrap();
        let media = lib.photo_media(id).unwrap().unwrap();
        let response = respond(dir.path(), Kind::Original, &media, None);
        assert_eq!(response.status(), StatusCode::OK);
        let original = fs::read(dir.path().join("Originales/a.jpg")).unwrap();
        assert_eq!(response.body(), &original);
        let etag = response.headers()[header::ETAG].to_str().unwrap();
        assert!(etag.starts_with("\"o-"), "{etag}");
    }

    fn video_file(bytes: usize) -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("VID_0001.mp4");
        let data: Vec<u8> = (0..bytes).map(|i| (i % 251) as u8).collect();
        fs::write(&path, &data).unwrap();
        (dir, path, data)
    }

    fn header_of(r: &Response<Vec<u8>>, name: header::HeaderName) -> String {
        r.headers()[name].to_str().unwrap().to_owned()
    }

    #[test]
    fn sirve_el_trozo_de_video_que_se_pide() {
        let (_dir, path, data) = video_file(10_000);
        let r = respond_video(&path, Some("bytes=100-199"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body(), &data[100..200]);
        assert_eq!(header_of(&r, header::CONTENT_RANGE), "bytes 100-199/10000");
        assert_eq!(header_of(&r, header::CONTENT_TYPE), "video/mp4");
        assert_eq!(header_of(&r, header::ACCEPT_RANGES), "bytes");
        // El origen permitido lo pone `serve` según la petición
        // ([`allow_origin`]): el vídeo no sale abierto a cualquiera.
        assert!(
            r.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );

        // Desde un punto hasta el final y los últimos bytes.
        let r = respond_video(&path, Some("bytes=9990-"));
        assert_eq!(r.body(), &data[9990..]);
        assert_eq!(
            header_of(&r, header::CONTENT_RANGE),
            "bytes 9990-9999/10000"
        );
        let r = respond_video(&path, Some("bytes=-10"));
        assert_eq!(r.body(), &data[9990..]);
        // Un final de más se recorta al tamaño del archivo.
        let r = respond_video(&path, Some("bytes=0-99999"));
        assert_eq!(r.body(), &data);
        // Sin Range, un vídeo pequeño sale entero.
        let r = respond_video(&path, None);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.body(), &data);
    }

    #[test]
    fn nunca_lee_mas_de_un_trozo() {
        let (_dir, path, _) = video_file(VIDEO_CHUNK as usize + 1000);
        let r = respond_video(&path, Some("bytes=0-"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body().len() as u64, VIDEO_CHUNK);
        let total = VIDEO_CHUNK + 1000;
        assert_eq!(
            header_of(&r, header::CONTENT_RANGE),
            format!("bytes 0-{}/{total}", VIDEO_CHUNK - 1)
        );
        // Sin Range, uno grande sale por trozos igual.
        let r = respond_video(&path, None);
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body().len() as u64, VIDEO_CHUNK);
    }

    #[test]
    fn la_ventana_solo_navega_por_la_interfaz() {
        let url = |u: &str| tauri::Url::parse(u).unwrap();
        let dev = Some("http://localhost:1420");
        for bien in [
            "tauri://localhost",
            "tauri://localhost/index.html#/fotos",
            "http://tauri.localhost/",
            "https://tauri.localhost/albumes",
            "about:blank",
        ] {
            assert!(allowed_navigation(&url(bien), None), "{bien}");
        }
        assert!(allowed_navigation(&url("http://localhost:1420/x"), dev));
        for mal in [
            "https://ejemplo.com/",
            "http://127.0.0.1:8080/",
            "tauri://localhost.ejemplo.com/",
            "http://tauri.localhost.ejemplo.com/",
            "http://tauri.localhost:8080/",
            "file:///etc/passwd",
            "mnemos://localhost/original/1",
            "http://localhost:1420/x",
            "http://localhost:1421/x",
        ] {
            let dev_ok = mal != "http://localhost:1420/x";
            assert!(
                !allowed_navigation(&url(mal), if dev_ok { dev } else { None }),
                "{mal}"
            );
        }
    }

    #[test]
    fn la_unidad_del_rango_no_distingue_mayusculas() {
        assert_eq!(parse_range("Bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("BYTES=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("bytesx0-9", 100), None);
        assert_eq!(parse_range("byte", 100), None);
        assert_eq!(parse_range("ñytes=0-9", 100), None);
    }

    #[test]
    fn un_final_que_no_cabe_en_u64_llega_hasta_el_final() {
        let enorme = "99999999999999999999999999";
        assert_eq!(
            parse_range(&format!("bytes=10-{enorme}"), 100),
            Some((10, 99))
        );
        assert_eq!(parse_range(&format!("bytes=-{enorme}"), 100), Some((0, 99)));
        // Un inicio así sí es imposible.
        assert_eq!(parse_range(&format!("bytes={enorme}-"), 100), None);
        assert_eq!(parse_range("bytes=10-1x", 100), None);
    }

    #[test]
    fn un_rango_al_reves_es_imposible() {
        assert_eq!(parse_range("bytes=5-3", 100), None);
        assert_eq!(parse_range("bytes=5-5", 100), Some((5, 5)));
    }

    #[test]
    fn rechaza_rangos_imposibles() {
        let (_dir, path, _) = video_file(1000);
        for bad in [
            "bytes=1000-",
            "bytes=500-100",
            "bytes=abc",
            "items=0-1",
            "bytes=-0",
        ] {
            let r = respond_video(&path, Some(bad));
            assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE, "{bad}");
            assert_eq!(header_of(&r, header::CONTENT_RANGE), "bytes */1000");
        }
    }

    #[test]
    fn solo_sirve_videos_que_estan_en_el_disco() {
        let (dir, path, _) = video_file(10);
        let foto = dir.path().join("a.jpg");
        fs::write(&foto, b"x").unwrap();
        assert_eq!(respond_video(&foto, None).status(), StatusCode::NOT_FOUND);
        fs::remove_file(&path).unwrap();
        assert_eq!(respond_video(&path, None).status(), StatusCode::NOT_FOUND);
    }

    /// Foto falsa: 1000 bytes de «foto», el clip de `clip` bytes y 500 bytes
    /// detrás que no son del clip.
    fn motion_file(
        clip: usize,
        brand: &[u8; 4],
    ) -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PXL_1.MP.jpg");
        let mut data = vec![0xAAu8; 1000];
        let mut video: Vec<u8> = (0..clip).map(|i| (i % 251) as u8).collect();
        video[4..8].copy_from_slice(b"ftyp");
        video[8..12].copy_from_slice(brand);
        data.extend(&video);
        data.extend(vec![0xBBu8; 500]);
        fs::write(&path, &data).unwrap();
        (dir, path, video)
    }

    #[test]
    fn sirve_el_trozo_del_clip_que_se_pide() {
        let (_dir, path, clip) = motion_file(10_000, b"mp42");
        let r = respond_clip(&path, 1000, 10_000, Some("bytes=100-199"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body(), &clip[100..200]);
        assert_eq!(header_of(&r, header::CONTENT_RANGE), "bytes 100-199/10000");
        assert_eq!(header_of(&r, header::CONTENT_TYPE), "video/mp4");
        assert_eq!(header_of(&r, header::ACCEPT_RANGES), "bytes");
        // El origen permitido lo pone `serve` según la petición
        // ([`allow_origin`]): el vídeo no sale abierto a cualquiera.
        assert!(
            r.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
        // Los últimos bytes son los del clip, no los de detrás.
        let r = respond_clip(&path, 1000, 10_000, Some("bytes=-10"));
        assert_eq!(r.body(), &clip[9990..]);
        assert_eq!(
            header_of(&r, header::CONTENT_RANGE),
            "bytes 9990-9999/10000"
        );
        let r = respond_clip(&path, 1000, 10_000, Some("bytes=0-99999"));
        assert_eq!(r.body(), &clip);
        // Sin Range, el clip entero.
        let r = respond_clip(&path, 1000, 10_000, None);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.body(), &clip);
    }

    #[test]
    fn el_clip_nunca_se_sale_de_su_ventana() {
        let (_dir, path, _) = motion_file(1000, b"mp42");
        for bad in ["bytes=1000-", "bytes=1200-1300", "bytes=500-100"] {
            let r = respond_clip(&path, 1000, 1000, Some(bad));
            assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE, "{bad}");
            assert_eq!(header_of(&r, header::CONTENT_RANGE), "bytes */1000");
        }
        // Un clip que ya no cabe en el archivo (cambió fuera de la app).
        let r = respond_clip(&path, 1000, 5000, None);
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            respond_clip(&path, 1000, 0, None).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            respond_clip(&path, u64::MAX, 10, None).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn un_clip_grande_sale_por_trozos_y_quicktime_con_su_tipo() {
        let (_dir, path, clip) = motion_file(VIDEO_CHUNK as usize + 10, b"qt  ");
        let total = VIDEO_CHUNK + 10;
        let r = respond_clip(&path, 1000, total, None);
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body().len() as u64, VIDEO_CHUNK);
        assert_eq!(header_of(&r, header::CONTENT_TYPE), "video/quicktime");
        let r = respond_clip(&path, 1000, total, Some(&format!("bytes={VIDEO_CHUNK}-")));
        assert_eq!(r.body(), &clip[VIDEO_CHUNK as usize..]);
    }

    #[test]
    fn solo_el_origen_de_la_app_puede_leer_los_videos() {
        let dev = Some("http://localhost:1420");
        for app in APP_ORIGINS {
            assert_eq!(allowed_origin(Some(app), None), Some(app));
            assert_eq!(allowed_origin(Some(app), dev), Some(app));
        }
        // El servidor de desarrollo, solo si se pasa (compilación de depuración).
        assert_eq!(allowed_origin(dev, dev), dev);
        assert_eq!(allowed_origin(dev, None), None);
        for other in [
            "https://example.com",
            "null",
            "",
            "*",
            "tauri://localhost.example.com",
            "http://tauri.localhost:8080",
            "http://localhost:1421",
            "TAURI://LOCALHOST",
        ] {
            assert_eq!(allowed_origin(Some(other), dev), None, "{other}");
        }
        assert_eq!(allowed_origin(None, dev), None);
    }

    #[test]
    fn la_respuesta_del_video_lleva_el_origen_de_la_app_y_vary() {
        let (_dir, path, _) = video_file(100);
        let mut r = respond_video(&path, Some("bytes=0-9"));
        allow_origin(&mut r, Some("http://tauri.localhost"), None);
        assert_eq!(
            header_of(&r, header::ACCESS_CONTROL_ALLOW_ORIGIN),
            "http://tauri.localhost"
        );
        assert_eq!(header_of(&r, header::VARY), "origin");

        let mut r = respond_video(&path, Some("bytes=0-9"));
        allow_origin(&mut r, Some("https://example.com"), None);
        assert!(
            r.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
        assert_eq!(header_of(&r, header::VARY), "origin");

        // Sin `Origin` (el `<video>` sin `crossorigin`), tampoco.
        let mut r = respond_video(&path, None);
        allow_origin(&mut r, None, None);
        assert!(
            r.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
        assert_eq!(r.status(), StatusCode::OK);
    }
}
