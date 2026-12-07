//! Live Photos y fotos con movimiento (spec 025): detección del clip
//! incrustado al final de los JPEG y HEIC, e identificador de contenido de
//! Apple de fotos y vídeos cortos.
//!
//! Cada fila se examina una sola vez (`live_auto_at`), como en las pilas
//! (spec 023). Los originales solo se leen: nada de esto escribe en la
//! biblioteca fuera de la base de datos.

use std::time::SystemTime;

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::error::Result;
use crate::files::unix_secs;
use crate::library::Library;
use crate::paths::RelPath;

/// Filas que se examinan en cada transacción. Si el disco se desconecta a
/// mitad, lo ya confirmado queda examinado y el resto, pendiente.
const BATCH: usize = 200;

/// Extensiones de las fotos en las que puede haber un clip incrustado y un
/// identificador de Apple.
const MOTION_EXTENSIONS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "heic", "heif"];

/// Duración máxima del vídeo de una Live Photo, en milisegundos.
pub(crate) const LIVE_MAX_MS: i64 = 10_000;

/// Resultado de una pasada de [`Library::live_pending`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct LiveReport {
    /// Filas examinadas y marcadas.
    pub examinadas: usize,
    /// De las examinadas, fotos con un clip incrustado válido.
    pub incrustadas: usize,
    /// Parejas de foto y vídeo hechas en esta pasada.
    pub emparejadas: usize,
    /// Filas cuyo original no se pudo abrir (disco desconectado o archivo que
    /// falta): siguen pendientes y se miran en la próxima pasada.
    pub sin_archivo: usize,
}

/// Cómo se mueve una foto de la cuadrícula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LiveKind {
    /// El vídeo va al final del propio archivo de la foto.
    #[serde(rename = "incrustada")]
    Embedded,
    /// El vídeo es otro archivo de la biblioteca, emparejado con la foto.
    #[serde(rename = "emparejada")]
    Paired,
}

/// Insignia de movimiento de una tarjeta. `video_id` es el vídeo emparejado,
/// si lo hay; una foto con clip incrustado y vídeo emparejado es
/// [`LiveKind::Embedded`] con `video_id`, porque se reproduce el clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LiveBadge {
    pub kind: LiveKind,
    pub video_id: Option<i64>,
}

/// Una fila pendiente de examinar.
struct Pending {
    id: i64,
    rel: String,
    video: bool,
    duration_ms: Option<i64>,
}

impl Library {
    /// Examina las fotos y vídeos que aún no se han mirado (`live_auto_at IS
    /// NULL`, fuera de la Papelera): guarda dónde está el clip incrustado de
    /// los JPEG y HEIC y el identificador de Apple de esas fotos y de los
    /// vídeos de 10 s o menos (o de duración desconocida), y las marca como
    /// examinadas.
    ///
    /// Va por lotes de [`BATCH`] filas, cada uno en su transacción. Una fila
    /// cuyo original no se puede abrir no se marca: se cuenta en
    /// `sin_archivo` y se retoma la próxima vez, como hace la lectura de
    /// metadatos. Así, un disco que se desconecta a mitad deja pendiente
    /// justo lo que faltaba.
    pub fn live_pending(&mut self) -> Result<LiveReport> {
        let pending = pending(&self.conn)?;
        let mut report = LiveReport::default();
        let now = unix_secs(SystemTime::now());
        for chunk in pending.chunks(BATCH) {
            let tx = self.conn.transaction()?;
            for row in chunk {
                if examine(&tx, &self.root, row, now, &mut report)? {
                    report.examinadas += 1;
                }
            }
            tx.commit()?;
        }
        Ok(report)
    }
}

fn pending(conn: &Connection) -> Result<Vec<Pending>> {
    let mut stmt = conn.prepare(
        "SELECT id, rel_path, media_kind = 'video', duration_ms FROM photos
         WHERE live_auto_at IS NULL AND trashed_at IS NULL ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Pending {
            id: r.get(0)?,
            rel: r.get(1)?,
            video: r.get(2)?,
            duration_ms: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Examina una fila y la marca. Devuelve `false` si su original no se pudo
/// abrir y se queda pendiente.
fn examine(
    conn: &Connection,
    root: &std::path::Path,
    row: &Pending,
    now: i64,
    report: &mut LiveReport,
) -> Result<bool> {
    let ext = row
        .rel
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    let photo = !row.video && MOTION_EXTENSIONS.contains(&ext.as_str());
    let short_video = row.video && row.duration_ms.is_none_or(|ms| ms <= LIVE_MAX_MS);
    let (clip, content_id) = if photo || short_video {
        let path = RelPath::new(&row.rel)?.to_path(root);
        if !path.is_file() {
            report.sin_archivo += 1;
            return Ok(false);
        }
        let clip = if photo {
            mnemos_imaging::motion_clip(&path)
        } else {
            None
        };
        (clip, mnemos_imaging::apple_content_id(&path))
    } else {
        (None, None)
    };
    if clip.is_some() {
        report.incrustadas += 1;
    }
    conn.execute(
        "UPDATE photos SET motion_offset = ?2, motion_length = ?3, motion_frame_us = ?4,
                           live_content_id = ?5, live_auto_at = ?6
         WHERE id = ?1",
        params![
            row.id,
            clip.as_ref().map(|c| c.offset as i64),
            clip.as_ref().map(|c| c.length as i64),
            clip.as_ref().and_then(|c| c.frame_us),
            content_id,
            now,
        ],
    )?;
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use super::*;
    use crate::timeline::View;

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    /// MP4 pequeño (`ftyp`, `moov` de 2,5 s y relleno) de más de 1 KB.
    pub(crate) fn mp4() -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&2500u32.to_be_bytes());
        [
            bx(b"ftyp", b"mp42\0\0\0\0isom"),
            bx(b"moov", &bx(b"mvhd", &mvhd)),
            bx(b"free", &[0; 1200]),
        ]
        .concat()
    }

    /// JPEG mínimo (sin datos de imagen) con el XMP de Motion Photo 1.0 que
    /// apunta a un clip de `length` bytes al final.
    fn jpeg_motion(length: usize) -> Vec<u8> {
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:GCamera="http://ns.google.com/photos/1.0/camera/"
    xmlns:Container="http://ns.google.com/photos/1.0/container/"
    xmlns:Item="http://ns.google.com/photos/1.0/container/item/"
    GCamera:MotionPhoto="1"
    GCamera:MotionPhotoPresentationTimestampUs="500000">
   <Container:Directory><rdf:Seq>
    <rdf:li rdf:parseType="Resource">
     <Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0"/>
    </rdf:li>
    <rdf:li rdf:parseType="Resource">
     <Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{length}"/>
    </rdf:li>
   </rdf:Seq></Container:Directory>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#
        );
        let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        seg.extend_from_slice(xmp.as_bytes());
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(((seg.len() + 2) as u16).to_be_bytes());
        out.extend(seg);
        out.extend([0xFF, 0xDA, 0x00, 0x02, 0x00, 0x00, 0xFF, 0xD9]);
        out
    }

    /// Una foto con movimiento de Pixel: el JPEG y, al final, el clip.
    /// Devuelve el tamaño del JPEG (donde empieza el clip) y el del clip.
    pub(crate) fn motion_photo() -> (Vec<u8>, usize, usize) {
        let video = mp4();
        let foto = jpeg_motion(video.len());
        let (a, b) = (foto.len(), video.len());
        ([foto, video].concat(), a, b)
    }

    pub(crate) fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        (dir, lib)
    }

    /// Escribe el archivo en la biblioteca (si hay bytes) y registra su fila.
    pub(crate) fn add(lib: &Library, rel: &str, bytes: Option<&[u8]>, video: bool) -> i64 {
        if let Some(bytes) = bytes {
            let path = lib.root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
        }
        lib.conn
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, media_kind)
                 VALUES (?1, 1, 1, 0, ?2)",
                params![rel, if video { "video" } else { "foto" }],
            )
            .unwrap();
        lib.conn.last_insert_rowid()
    }

    fn movimiento(lib: &Library, id: i64) -> (Option<i64>, Option<i64>, Option<i64>, bool) {
        lib.conn
            .query_row(
                "SELECT motion_offset, motion_length, motion_frame_us, live_auto_at IS NOT NULL
                 FROM photos WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
    }

    #[test]
    fn detecta_el_clip_incrustado_de_un_jpeg() {
        let (_dir, mut lib) = library();
        let (bytes, offset, length) = motion_photo();
        let pixel = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        let normal = add(&lib, "Originales/normal.jpg", Some(&mp4()[..20]), false);
        let png = add(&lib, "Originales/captura.png", None, false);

        let report = lib.live_pending().unwrap();
        assert_eq!(
            report,
            LiveReport {
                examinadas: 3,
                incrustadas: 1,
                emparejadas: 0,
                sin_archivo: 0,
            }
        );
        assert_eq!(
            movimiento(&lib, pixel),
            (
                Some(offset as i64),
                Some(length as i64),
                Some(500_000),
                true
            )
        );
        assert_eq!(movimiento(&lib, normal), (None, None, None, true));
        // Un PNG no se abre: se marca sin más.
        assert_eq!(movimiento(&lib, png), (None, None, None, true));
    }

    #[test]
    fn una_segunda_pasada_no_cambia_nada() {
        let (_dir, mut lib) = library();
        let (bytes, ..) = motion_photo();
        let id = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        lib.live_pending().unwrap();
        let antes = movimiento(&lib, id);
        assert_eq!(lib.live_pending().unwrap(), LiveReport::default());
        assert_eq!(movimiento(&lib, id), antes);
    }

    #[test]
    fn un_original_que_no_se_encuentra_queda_pendiente() {
        let (_dir, mut lib) = library();
        let falta = add(&lib, "Originales/falta.jpg", None, false);
        let video = add(&lib, "Originales/falta.mov", None, true);
        let report = lib.live_pending().unwrap();
        assert_eq!((report.examinadas, report.sin_archivo), (0, 2));
        assert!(!movimiento(&lib, falta).3);
        assert!(!movimiento(&lib, video).3);

        // Vuelve el disco: se retoma.
        let (bytes, ..) = motion_photo();
        fs::write(lib.root.join("Originales/falta.jpg"), bytes).unwrap();
        let report = lib.live_pending().unwrap();
        assert_eq!((report.examinadas, report.incrustadas), (1, 1));
        assert!(movimiento(&lib, falta).3);
    }

    #[test]
    fn los_videos_largos_y_la_papelera_no_se_abren() {
        let (_dir, mut lib) = library();
        let largo = add(&lib, "Originales/largo.mov", None, true);
        lib.conn
            .execute(
                "UPDATE photos SET duration_ms = 60000 WHERE id = ?1",
                [largo],
            )
            .unwrap();
        let tirada = add(&lib, "Originales/tirada.jpg", None, false);
        lib.conn
            .execute("UPDATE photos SET trashed_at = 1 WHERE id = ?1", [tirada])
            .unwrap();
        let report = lib.live_pending().unwrap();
        assert_eq!((report.examinadas, report.sin_archivo), (1, 0));
        assert!(movimiento(&lib, largo).3);
        assert!(!movimiento(&lib, tirada).3);
    }

    #[test]
    fn la_cuadricula_marca_las_fotos_con_movimiento() {
        let (_dir, mut lib) = library();
        let (bytes, ..) = motion_photo();
        let pixel = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        let normal = add(&lib, "Originales/normal.jpg", Some(b"no"), false);
        lib.live_pending().unwrap();

        let page = lib.view_page(View::Photos, None, 10).unwrap();
        let live = |id: i64| page.photos.iter().find(|p| p.id == id).unwrap().live;
        assert_eq!(
            live(pixel),
            Some(LiveBadge {
                kind: LiveKind::Embedded,
                video_id: None,
            })
        );
        assert_eq!(live(normal), None);

        // Separada por el usuario, deja de moverse.
        lib.conn
            .execute("UPDATE photos SET live_manual = 1 WHERE id = ?1", [pixel])
            .unwrap();
        let page = lib.view_page(View::Photos, None, 10).unwrap();
        assert_eq!(
            page.photos.iter().find(|p| p.id == pixel).unwrap().live,
            None
        );
    }

    #[test]
    fn la_insignia_se_serializa_en_espanol() {
        let badge = LiveBadge {
            kind: LiveKind::Paired,
            video_id: Some(7),
        };
        assert_eq!(
            serde_json::to_string(&badge).unwrap(),
            r#"{"kind":"emparejada","video_id":7}"#
        );
    }

    #[test]
    fn indexar_detecta_el_movimiento() {
        let (dir, mut lib) = library();
        let (bytes, ..) = motion_photo();
        let dest = dir.path().join("Originales/2023/02/PXL_1.MP.jpg");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&dest, bytes).unwrap();
        let report = lib.index().unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(report.movimiento, 1);
        let pendientes: i64 = lib
            .conn
            .query_row(
                "SELECT count(*) FROM photos WHERE live_auto_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pendientes, 0);
    }

    #[test]
    fn importar_detecta_el_movimiento_y_trae_los_mp() {
        let (_dir, mut lib) = library();
        let origen = tempfile::tempdir().unwrap();
        let (bytes, ..) = motion_photo();
        fs::write(origen.path().join("PXL_1.MP.jpg"), bytes).unwrap();
        fs::write(origen.path().join("PXL_1.MP"), mp4()).unwrap();
        // Un `.MP` que no es MP4 se salta.
        fs::write(origen.path().join("otro.MP"), b"no es un video").unwrap();
        let report = lib.import_from(origen.path()).unwrap();
        assert_eq!((report.copied, report.videos), (2, 1));
        assert_eq!(report.movimiento, 1);
        let kinds: Vec<String> = lib
            .conn
            .prepare("SELECT media_kind FROM photos ORDER BY media_kind")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(kinds, ["foto", "video"]);
    }
}
