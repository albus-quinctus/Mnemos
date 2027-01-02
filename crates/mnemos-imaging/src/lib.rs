//! Tratamiento de imágenes de MNEMOS.
//!
//! Reconoce los formatos de imagen, lee sus dimensiones y su orientación, y
//! genera miniaturas. Lee del EXIF la fecha de captura y los datos de cámara
//! para el panel de información, y define las recetas de edición no
//! destructiva (spec 009). De los vídeos lee lo que dice su contenedor
//! (spec 019). Lee la descripción y las palabras clave del
//! XMP sin escribir nunca en los archivos (spec 024). Encuentra el vídeo
//! incrustado de las fotos con movimiento y lee el identificador de contenido
//! de las Live Photos de Apple (spec 025). Calcula la huella perceptual que
//! encuentra fotos parecidas (spec 027).

mod apple;
mod camera;
mod capture;
mod copy;
mod files;
mod motion;
mod perceptual;
mod raw;
pub mod recipe;
mod thumbnail;
mod video;
mod xmp;

pub use apple::apple_content_id;
pub use camera::{CameraInfo, camera_info};
pub use capture::{CaptureTime, capture_time};
pub use copy::{COPY_QUALITY, CopyFormat, EditedCopy, edited_copy};
pub use files::{
    MAX_IMAGE_FILE, MAX_THUMBNAIL_FILE, is_too_large, open_regular, read_regular_limited,
};
pub use motion::{MotionClip, motion_clip, video_info_at};
pub use perceptual::{
    FLAT_RANGE, PerceptualHash, hamming, perceptual_hash, perceptual_hash_bytes,
    perceptual_hash_file,
};
pub use raw::raw_preview;
pub use thumbnail::clipboard_image;
pub use thumbnail::{
    DISPLAY_MAX_SIDE, DISPLAY_QUALITY, display_image, display_image_edited, display_size, web_mime,
};
pub use thumbnail::{
    EXPORT_MAX_SIDE, EXPORT_QUALITY, export_image, export_image_edited, export_size,
};
pub use thumbnail::{
    Source, THUMBNAIL_HEIGHT, THUMBNAIL_MAX_WIDTH, THUMBNAIL_QUALITY, Thumbnail, ThumbnailError,
    read_source, thumbnail, thumbnail_edited, thumbnail_of_source, thumbnail_size,
};
pub use video::{VIDEO_EXTENSIONS, VideoInfo, is_video, video_info};
pub use xmp::{XMP_MAX_BYTES, XmpData, parse_xmp, read_xmp, read_xmp_sidecar};

use std::io::{BufRead, BufReader, Seek};
use std::path::Path;

/// Extensiones de imagen que MNEMOS reconoce, en minúsculas.
///
/// `jpe`, `jfif`, `jfi` y `jif` son otras extensiones de JPEG: algunos
/// navegadores y Windows guardan así las fotos descargadas.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "jfi", "jif", "png", "webp", "gif", "bmp", "tif", "tiff", "heic",
    "heif", "avif", "dng", "cr2", "cr3", "nef", "nrw", "arw", "raf", "orf", "rw2", "pef", "srw",
];

/// Extensiones de los formatos RAW, en minúsculas. Son un subconjunto de
/// [`SUPPORTED_EXTENSIONS`].
pub const RAW_EXTENSIONS: &[&str] = &[
    "dng", "cr2", "cr3", "nef", "nrw", "arw", "raf", "orf", "rw2", "pef", "srw",
];

/// Indica si el archivo tiene una extensión de imagen reconocida.
pub fn is_supported_image(path: &Path) -> bool {
    has_extension(path, SUPPORTED_EXTENSIONS)
}

/// Indica si el archivo es un RAW de cámara, según su extensión.
pub fn is_raw(path: &Path) -> bool {
    has_extension(path, RAW_EXTENSIONS)
}

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| list.iter().any(|s| s.eq_ignore_ascii_case(ext)))
}

/// Ancho y alto en píxeles, leídos solo de la cabecera del archivo.
///
/// Devuelve `None` si la cabecera no se reconoce o está dañada.
pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    // `imagesize::size` abriría con `File::open`, que se queda esperando
    // en un FIFO y sigue enlaces.
    let file = open_regular(path).ok()?;
    let size = imagesize::reader_size(BufReader::new(file)).ok()?;
    Some((
        u32::try_from(size.width).ok()?,
        u32::try_from(size.height).ok()?,
    ))
}

/// Ancho y alto de un JPEG en memoria, o `None` si los bytes no son un JPEG.
/// Sirve para comprobar las miniaturas de vídeo que manda la interfaz (spec
/// 019).
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    let size = imagesize::blob_size(bytes).ok()?;
    Some((
        u32::try_from(size.width).ok()?,
        u32::try_from(size.height).ok()?,
    ))
}

/// Diferencia máxima por canal entre píxeles para que un JPEG cuente como
/// liso; la misma que usa la interfaz con los fotogramas de vídeo.
const FLAT_JPEG_TOLERANCE: u8 = 6;

/// Si un JPEG del tamaño de una miniatura es todo casi del mismo color. Con
/// uno mayor o que no se puede decodificar responde que no.
pub fn is_flat_jpeg(bytes: &[u8]) -> bool {
    if !jpeg_size(bytes).is_some_and(|(w, h)| w <= THUMBNAIL_MAX_WIDTH && h <= THUMBNAIL_HEIGHT) {
        return false;
    }
    let Ok(img) = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg) else {
        return false;
    };
    let (mut min, mut max) = ([u8::MAX; 3], [u8::MIN; 3]);
    img.to_rgb8().pixels().all(|pixel| {
        (0..3).all(|c| {
            min[c] = min[c].min(pixel.0[c]);
            max[c] = max[c].max(pixel.0[c]);
            max[c] - min[c] <= FLAT_JPEG_TOLERANCE
        })
    })
}

/// Orientación EXIF (1 a 8) de la imagen principal.
///
/// Devuelve `None` si el archivo no tiene EXIF, no trae la etiqueta o su
/// valor no es válido; en ese caso la imagen se muestra tal cual (valor 1).
/// Entiende JPEG, TIFF y los RAW basados en TIFF, PNG, WebP y HEIF. Los RAW
/// con contenedor propio (CR3, RAF, ORF y RW2) se leen con el extractor de
/// vistas previas de la decisión 004.
pub fn orientation(path: &Path) -> Option<u16> {
    let file = open_regular(path).ok()?;
    orientation_from_container(&mut BufReader::new(file))
        .or_else(|| is_raw(path).then(|| raw::raw_orientation(path)).flatten())
}

/// Orientación EXIF de un contenedor que entiende `kamadak-exif`.
pub(crate) fn orientation_from_container(reader: &mut (impl BufRead + Seek)) -> Option<u16> {
    orientation_of_exif(&read_exif(reader)?)
}

/// Orientación (1 a 8) de un EXIF ya leído.
fn orientation_of_exif(exif: &exif::Exif) -> Option<u16> {
    let value = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
        .value
        .get_uint(0)?;
    u16::try_from(value).ok().filter(|v| (1..=8).contains(v))
}

/// Orientación, fecha de captura y cámara del EXIF de una foto, leídos de una
/// sola vez. Cada campo vale lo mismo que [`orientation`], [`capture_time`] y
/// [`camera_info`] por separado, pero el archivo se abre (con
/// [`open_regular`]) y su EXIF se interpreta una sola vez. No sirve para los
/// vídeos, cuya fecha y cámara salen del contenedor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExifSummary {
    pub orientation: Option<u16>,
    pub capture_time: Option<CaptureTime>,
    pub camera: Option<CameraInfo>,
}

/// Lee el [`ExifSummary`] de la foto `path`. Solo da error si el archivo no
/// se puede abrir o no es un archivo normal; sin EXIF legible, todos los
/// campos faltan. Solo lee el archivo.
pub fn exif_summary(path: &Path) -> std::io::Result<ExifSummary> {
    let file = open_regular(path)?;
    let summary = match read_exif(&mut BufReader::new(file)) {
        Some(exif) => ExifSummary {
            orientation: orientation_of_exif(&exif),
            capture_time: capture::capture_time_of_exif(&exif),
            camera: camera::camera_info_of_exif(&exif),
        },
        None => ExifSummary::default(),
    };
    Ok(ExifSummary {
        orientation: summary
            .orientation
            .or_else(|| is_raw(path).then(|| raw::raw_orientation(path)).flatten()),
        ..summary
    })
}

/// EXIF de un contenedor que entiende `kamadak-exif` (JPEG, TIFF y los RAW
/// con cabecera TIFF, PNG, WebP y HEIF), con las etiquetas que se leyeron
/// enteras aunque otras estén dañadas (decisión 010).
///
/// Un IFD cortado o una entrada que apunta fuera de su bloque ya no tiran
/// todo el EXIF: se conserva lo leído y se descartan los errores. Los límites
/// son los mismos, así que nunca se lee fuera del segmento. Un contenedor
/// ilegible (sin cabecera TIFF, o un JPEG cortado antes de acabar el APP1)
/// sigue dando `None`. Cada lector valida sus valores como siempre: la
/// orientación de 1 a 8, las fechas posibles, la cámara y el GPS.
///
/// Todos los lectores de EXIF de este crate pasan por aquí, salvo el EXIF que
/// se copia a «Guardar como copia», que sigue siendo estricto (`copy.rs`).
pub(crate) fn read_exif(reader: &mut (impl BufRead + Seek)) -> Option<exif::Exif> {
    exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(reader)
        .or_else(|err| err.distill_partial_result(|_errors| {}))
        .ok()
}

/// Indica si la orientación gira la imagen 90° o 270°, de modo que su ancho y
/// su alto se intercambian al mostrarla.
pub fn swaps_dimensions(orientation: u16) -> bool {
    (5..=8).contains(&orientation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_imagenes_sin_importar_mayusculas() {
        assert!(is_supported_image(Path::new("viaje/IMG_0001.JPG")));
        assert!(is_supported_image(Path::new("foto.heic")));
    }

    #[test]
    fn reconoce_las_otras_extensiones_de_jpeg() {
        for name in ["descarga.jfif", "b.JFIF", "c.jpe", "d.jfi", "e.JIF"] {
            assert!(is_supported_image(Path::new(name)), "{name}");
            assert!(!is_raw(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn lee_las_dimensiones_de_la_cabecera() {
        let dir = std::env::temp_dir().join(format!("mnemos-imaging-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("prueba.png");
        std::fs::write(&png, png_header(640, 480)).unwrap();
        assert_eq!(dimensions(&png), Some((640, 480)));

        let roto = dir.join("roto.png");
        std::fs::write(&roto, b"no es un png").unwrap();
        assert_eq!(dimensions(&roto), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Cabecera PNG mínima: firma y bloque IHDR.
    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&width.to_be_bytes());
        v.extend_from_slice(&height.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    fn fixture(nombre: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures")
                .join(nombre),
        )
        .unwrap()
    }

    fn orientacion_de(exif: &exif::Exif) -> Option<u32> {
        exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    }

    #[test]
    fn el_exif_cortado_conserva_las_etiquetas_enteras() {
        let roto = fixture("exif-roto.jpg");
        // El lector estricto lo pierde todo; el tolerante, solo lo cortado.
        assert!(
            exif::Reader::new()
                .read_from_container(&mut std::io::Cursor::new(&roto))
                .is_err()
        );
        let exif = read_exif(&mut std::io::Cursor::new(&roto)).unwrap();
        assert_eq!(orientacion_de(&exif), Some(6));
        assert_eq!(exif.fields().count(), 1);

        let sano = fixture("orientacion-6.jpg");
        let exif = read_exif(&mut std::io::Cursor::new(&sano)).unwrap();
        assert_eq!(orientacion_de(&exif), Some(6));
    }

    #[test]
    fn sin_exif_o_sin_contenedor_no_hay_nada_que_conservar() {
        let sin_exif = fixture("foto de año 🌅.jpg");
        assert!(read_exif(&mut std::io::Cursor::new(&sin_exif)).is_none());
        assert!(read_exif(&mut std::io::Cursor::new(b"no es una imagen")).is_none());
        // Un JPEG cortado antes de acabar el APP1 sigue siendo un error duro.
        let roto = fixture("exif-roto.jpg");
        let corte = roto.windows(4).position(|w| w == b"Exif").unwrap() + 8;
        assert!(read_exif(&mut std::io::Cursor::new(&roto[..corte])).is_none());
    }

    #[test]
    fn el_resumen_del_exif_coincide_con_cada_lector() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let mut fotos = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if !is_supported_image(&path) {
                continue;
            }
            fotos += 1;
            let summary = exif_summary(&path).unwrap();
            assert_eq!(summary.orientation, orientation(&path), "{path:?}");
            assert_eq!(summary.capture_time, capture_time(&path), "{path:?}");
            assert_eq!(summary.camera, camera_info(&path), "{path:?}");
        }
        assert!(fotos >= 6, "{fotos}");
        // Sin archivo, error; sin EXIF, todo vacío.
        assert!(exif_summary(&dir.join("no_existe.jpg")).is_err());
        assert_eq!(
            exif_summary(&dir.join("degradado.png")).unwrap(),
            ExifSummary::default()
        );
    }

    #[test]
    fn reconoce_los_raw() {
        for name in [
            "a.DNG", "b.cr3", "c.NEF", "d.arw", "e.RAF", "f.orf", "g.rw2",
        ] {
            assert!(is_supported_image(Path::new(name)), "{name}");
            assert!(is_raw(Path::new(name)), "{name}");
        }
        assert!(!is_raw(Path::new("foto.jpg")));
        assert!(
            RAW_EXTENSIONS
                .iter()
                .all(|e| SUPPORTED_EXTENSIONS.contains(e))
        );
    }

    #[test]
    fn lee_la_orientacion_exif() {
        let dir = tempdir("orientacion");
        let girada = dir.join("girada.jpg");
        std::fs::write(&girada, jpeg_with_orientation(Some(6))).unwrap();
        assert_eq!(orientation(&girada), Some(6));

        let tiff = dir.join("girada.dng");
        std::fs::write(&tiff, tiff_with_orientation(8)).unwrap();
        assert_eq!(orientation(&tiff), Some(8));

        let sin_exif = dir.join("sin_exif.jpg");
        std::fs::write(&sin_exif, jpeg_with_orientation(None)).unwrap();
        assert_eq!(orientation(&sin_exif), None);

        let invalida = dir.join("invalida.jpg");
        std::fs::write(&invalida, jpeg_with_orientation(Some(9))).unwrap();
        assert_eq!(orientation(&invalida), None);

        let rota = dir.join("rota.jpg");
        std::fs::write(&rota, b"no es un jpeg").unwrap();
        assert_eq!(orientation(&rota), None);
        assert_eq!(orientation(&dir.join("no_existe.jpg")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn las_orientaciones_5_a_8_intercambian_ancho_y_alto() {
        assert!(!(1..=4).any(swaps_dimensions));
        assert!((5..=8).all(swaps_dimensions));
    }

    fn tempdir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mnemos-imaging-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// TIFF mínimo en little endian con una sola entrada: la orientación.
    fn tiff_with_orientation(value: u16) -> Vec<u8> {
        let mut v = b"II*\0".to_vec();
        v.extend_from_slice(&8u32.to_le_bytes()); // desplazamiento del IFD0
        v.extend_from_slice(&1u16.to_le_bytes()); // número de entradas
        v.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation
        v.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        v.extend_from_slice(&1u32.to_le_bytes()); // un valor
        v.extend_from_slice(&value.to_le_bytes());
        v.extend_from_slice(&[0, 0]); // relleno del valor
        v.extend_from_slice(&0u32.to_le_bytes()); // no hay más IFD
        v
    }

    /// JPEG mínimo con un segmento APP1 EXIF, si se pide una orientación.
    fn jpeg_with_orientation(value: Option<u16>) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8];
        if let Some(value) = value {
            let mut payload = b"Exif\0\0".to_vec();
            payload.extend_from_slice(&tiff_with_orientation(value));
            v.extend_from_slice(&[0xFF, 0xE1]);
            v.extend_from_slice(&(payload.len() as u16 + 2).to_be_bytes());
            v.extend_from_slice(&payload);
        }
        v.extend_from_slice(&[0xFF, 0xD9]);
        v
    }

    #[test]
    fn ignora_otros_archivos() {
        assert!(!is_supported_image(Path::new("notas.txt")));
        assert!(!is_supported_image(Path::new("sin_extension")));
        assert!(!is_supported_image(Path::new(".jpg")));
    }
}
