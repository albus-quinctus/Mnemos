//! Identificador de contenido de Apple (spec 025).
//!
//! Una Live Photo del iPhone son dos archivos: la foto y un vídeo corto. Los
//! dos llevan el mismo identificador (un UUID): la foto en las notas del
//! fabricante de su EXIF (etiqueta `0x0011`, `ContentIdentifier`) y el vídeo
//! en la clave `com.apple.quicktime.content.identifier` de su contenedor.
//! Con él se emparejan aunque estén en carpetas distintas.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Extensiones de las fotos de iPhone cuyo EXIF se mira.
const PHOTO_EXTENSIONS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "jfi", "jif", "heic", "heif"];

/// Cabecera de las notas del fabricante de Apple.
const APPLE_HEADER: &[u8] = b"Apple iOS\0";

/// Donde empieza el directorio de las notas, tras la cabecera, la versión y
/// el orden de los bytes.
const IFD_AT: usize = 14;

/// Etiqueta `ContentIdentifier` en las notas de Apple.
const TAG_CONTENT_ID: u16 = 0x0011;

/// Tipo ASCII de TIFF.
const TYPE_ASCII: u16 = 2;

/// Tope de entradas del directorio, por si las notas están dañadas.
const MAX_ENTRIES: usize = 512;

/// Identificador de contenido de Apple de una foto (JPEG o HEIC) o de un
/// vídeo (MOV, MP4…), en mayúsculas.
///
/// Devuelve `None` si el archivo no lo lleva, no se puede leer o sus datos
/// están dañados.
pub fn apple_content_id(path: &Path) -> Option<String> {
    if crate::is_video(path) {
        return crate::video_info(path)?.content_id.and_then(normalize);
    }
    if !crate::has_extension(path, PHOTO_EXTENSIONS) {
        return None;
    }
    let file = File::open(path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok()?;
    let field = exif.get_field(exif::Tag::MakerNote, exif::In::PRIMARY)?;
    let exif::Value::Undefined(note, _) = &field.value else {
        return None;
    };
    maker_note_content_id(note)
}

/// `ContentIdentifier` de las notas del fabricante de Apple: la cabecera
/// `Apple iOS\0`, la versión, `MM` o `II` y, en el byte 14, un directorio
/// como los de TIFF cuyas posiciones cuentan desde el principio de las notas.
fn maker_note_content_id(note: &[u8]) -> Option<String> {
    if !note.starts_with(APPLE_HEADER) {
        return None;
    }
    let big_endian = match note.get(12..14)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = note.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if big_endian {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = note.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if big_endian {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let count = usize::from(u16_at(IFD_AT)?).min(MAX_ENTRIES);
    (0..count).find_map(|i| {
        let entry = IFD_AT + 2 + i * 12;
        if u16_at(entry)? != TAG_CONTENT_ID || u16_at(entry + 2)? != TYPE_ASCII {
            return None;
        }
        let len = usize::try_from(u32_at(entry + 4)?).ok()?;
        let at = if len <= 4 {
            entry + 8
        } else {
            usize::try_from(u32_at(entry + 8)?).ok()?
        };
        let text = note.get(at..at.checked_add(len)?)?;
        normalize(String::from_utf8_lossy(text).into_owned())
    })
}

/// Sin espacios ni nulos alrededor y en mayúsculas; `None` si queda vacío.
fn normalize(s: String) -> Option<String> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.chars().take(200).collect::<String>().to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "8c5e2f3a-1b2c-4d5e-9f00-112233445566";

    /// Notas de Apple (big-endian) con las entradas dadas: etiqueta, tipo y
    /// valor. Los valores de más de 4 bytes van tras el directorio.
    fn nota(entries: &[(u16, u16, &[u8])]) -> Vec<u8> {
        let mut v = APPLE_HEADER.to_vec();
        v.extend_from_slice(&1u16.to_be_bytes());
        v.extend_from_slice(b"MM");
        v.extend_from_slice(&(entries.len() as u16).to_be_bytes());
        let mut data_at = IFD_AT + 2 + 12 * entries.len() + 4;
        let mut data = Vec::new();
        for &(tag, ty, value) in entries {
            v.extend_from_slice(&tag.to_be_bytes());
            v.extend_from_slice(&ty.to_be_bytes());
            v.extend_from_slice(&(value.len() as u32).to_be_bytes());
            if value.len() <= 4 {
                let mut inline = value.to_vec();
                inline.resize(4, 0);
                v.extend_from_slice(&inline);
            } else {
                v.extend_from_slice(&(data_at as u32).to_be_bytes());
                data.extend_from_slice(value);
                data_at += value.len();
            }
        }
        v.extend_from_slice(&[0; 4]);
        v.extend(data);
        v
    }

    /// JPEG mínimo con un segmento APP1 Exif: TIFF little-endian con IFD0,
    /// que apunta al sub-IFD Exif, que lleva `MakerNote` (`0x927C`).
    fn jpeg_con_nota(note: &[u8]) -> Vec<u8> {
        let mut tiff = b"II*\0".to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes());
        // IFD0: una entrada, el puntero al sub-IFD Exif.
        let exif_at = 8 + 2 + 12 + 4;
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&(exif_at as u32).to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // Sub-IFD Exif: una entrada, las notas (UNDEFINED) tras el directorio.
        let note_at = exif_at + 2 + 12 + 4;
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x927Cu16.to_le_bytes());
        tiff.extend_from_slice(&7u16.to_le_bytes());
        tiff.extend_from_slice(&(note.len() as u32).to_le_bytes());
        tiff.extend_from_slice(&(note_at as u32).to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(note);

        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(tiff);
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE1];
        v.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        v.extend(app1);
        v.extend_from_slice(&[0xFF, 0xD9]);
        v
    }

    fn tempdir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mnemos-apple-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lee_el_identificador_de_las_notas_de_apple() {
        let mut uuid = UUID.as_bytes().to_vec();
        uuid.push(0);
        let n = nota(&[
            (0x0001, 9, &[0, 0, 0, 14]),
            (0x0008, 10, &[0; 24]),
            (TAG_CONTENT_ID, TYPE_ASCII, &uuid),
        ]);
        assert_eq!(
            maker_note_content_id(&n).as_deref(),
            Some("8C5E2F3A-1B2C-4D5E-9F00-112233445566")
        );
    }

    #[test]
    fn lee_el_identificador_de_un_jpeg_de_iphone() {
        let dir = tempdir("jpeg");
        let foto = dir.join("IMG_1234.JPG");
        let mut uuid = UUID.as_bytes().to_vec();
        uuid.push(0);
        std::fs::write(
            &foto,
            jpeg_con_nota(&nota(&[(TAG_CONTENT_ID, TYPE_ASCII, &uuid)])),
        )
        .unwrap();
        assert_eq!(
            apple_content_id(&foto).as_deref(),
            Some("8C5E2F3A-1B2C-4D5E-9F00-112233445566")
        );

        // Notas de otra marca: no hay identificador.
        let otra = dir.join("otra.jpg");
        std::fs::write(&otra, jpeg_con_nota(b"Nikon\0\x02\x10\0\0MM\0*")).unwrap();
        assert_eq!(apple_content_id(&otra), None);

        // Sin EXIF, roto o inexistente.
        let roto = dir.join("roto.jpg");
        std::fs::write(&roto, b"no es un jpeg").unwrap();
        assert_eq!(apple_content_id(&roto), None);
        assert_eq!(apple_content_id(&dir.join("no_existe.heic")), None);
        // Un PNG no se mira.
        assert_eq!(apple_content_id(&dir.join("foto.png")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unas_notas_danadas_no_dan_identificador_ni_fallan() {
        let mut uuid = UUID.as_bytes().to_vec();
        uuid.push(0);
        let buena = nota(&[(TAG_CONTENT_ID, TYPE_ASCII, &uuid)]);
        // Cortadas en cualquier punto.
        for len in 0..buena.len() {
            assert_eq!(maker_note_content_id(&buena[..len]), None, "{len}");
        }
        // Posición del texto fuera de las notas.
        let mut fuera = buena.clone();
        fuera[IFD_AT + 2 + 8..IFD_AT + 2 + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(maker_note_content_id(&fuera), None);
        // Longitud imposible.
        let mut larga = buena.clone();
        larga[IFD_AT + 2 + 4..IFD_AT + 2 + 8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(maker_note_content_id(&larga), None);
        // Directorio que dice tener más entradas de las que caben.
        let mut muchas = buena.clone();
        muchas[IFD_AT..IFD_AT + 2].copy_from_slice(&u16::MAX.to_be_bytes());
        assert!(maker_note_content_id(&muchas).is_some());
        // Orden de bytes desconocido, tipo que no es texto o texto vacío.
        let mut orden = buena.clone();
        orden[12..14].copy_from_slice(b"XX");
        assert_eq!(maker_note_content_id(&orden), None);
        assert_eq!(
            maker_note_content_id(&nota(&[(TAG_CONTENT_ID, 7, &uuid)])),
            None
        );
        assert_eq!(
            maker_note_content_id(&nota(&[(TAG_CONTENT_ID, TYPE_ASCII, b" \0\0\0\0\0")])),
            None
        );
        assert_eq!(maker_note_content_id(&[0xFF; 64]), None);
    }

    #[test]
    fn lee_el_identificador_de_un_video() {
        let dir = tempdir("video");
        let mut keys = vec![0, 0, 0, 0, 0, 0, 0, 1];
        keys.extend(bx(b"mdta", b"com.apple.quicktime.content.identifier"));
        let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
        data.extend_from_slice(UUID.as_bytes());
        let ilst = bx(b"ilst", &bx(&1u32.to_be_bytes(), &bx(b"data", &data)));
        let meta = bx(
            b"meta",
            &[bx(b"hdlr", &[0; 24]), bx(b"keys", &keys), ilst].concat(),
        );
        let mov = [
            bx(b"ftyp", b"qt  "),
            bx(b"moov", &[bx(b"mvhd", &[0; 100]), meta].concat()),
        ]
        .concat();
        for name in ["IMG_1234.MOV", "IMG_1234.mp4", "PXL_x.MP"] {
            let path = dir.join(name);
            std::fs::write(&path, &mov).unwrap();
            assert_eq!(
                apple_content_id(&path).as_deref(),
                Some("8C5E2F3A-1B2C-4D5E-9F00-112233445566"),
                "{name}"
            );
        }
        let sin = dir.join("sin.mov");
        std::fs::write(&sin, bx(b"ftyp", b"qt  ")).unwrap();
        assert_eq!(apple_content_id(&sin), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }
}
