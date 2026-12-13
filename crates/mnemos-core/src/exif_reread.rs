//! Relectura única del EXIF de las fotos ya indexadas (decisión 010).
//!
//! Antes, un EXIF dañado se descartaba entero, aunque la mayoría de sus
//! etiquetas estuvieran bien. Las fotos indexadas así se quedaron con
//! orientación 1 y sin fecha de captura, cámara, objetivo ni coordenadas, y
//! el indexado no vuelve a leer lo que ya buscó. Esta pasada relee, una sola
//! vez por biblioteca y con el lector tolerante, el EXIF de esas fotos:
//!
//! - **Orientación** (clave [`ORIENTATION_REREAD_KEY`]): de las que la tienen
//!   a 1. Las que cambian pierden su miniatura y su huella perceptual.
//! - **Fecha, cámara y lugar** (clave [`FILL_REREAD_KEY`]): solo rellena lo
//!   que falta. La fecha, si `taken_at` es NULL; con fecha a mano (spec 011),
//!   solo la automática de reserva, si falta. La cámara y el objetivo, si
//!   `camera` es NULL. Las coordenadas, si no hay; entonces la foto vuelve a
//!   la cola del paso `lugar` (spec 026), que pone su lugar y lo añade a la
//!   búsqueda. Nunca pisa un valor que ya está.
//!
//! Las fotos sueltas que reciben fecha o cámara vuelven a pasar por la
//! agrupación automática de pilas (spec 023), como al indexar; las que el
//! usuario apiló o desapiló no se tocan.
//!
//! Cada parte se marca como hecha con su clave en `library_meta`, sin
//! migración. Si faltan las dos, cada archivo se abre una sola vez para las
//! dos.
//!
//! Solo lee los originales (con `open_regular`). Cambia la base de datos y
//! borra las miniaturas afectadas (`.mnemos/miniaturas/`), que la cola vuelve
//! a generar ya giradas.

use std::io;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::edits::{StoredRecipe, read_recipe};
use crate::error::Result;
use crate::jobs::JobStep;
use crate::library::{DATA_DIR, Library};
use crate::paths::RelPath;
use crate::taken::{MANUAL, Taken, fill_taken};
use crate::thumbnails::remove_thumbnail;

/// Clave de `library_meta` que marca como hecha la relectura de la
/// orientación.
pub const ORIENTATION_REREAD_KEY: &str = "orientacion_exif_tolerante";

/// Clave de `library_meta` que marca como hecho el relleno de la fecha, la
/// cámara y las coordenadas.
pub const FILL_REREAD_KEY: &str = "fecha_camara_exif_tolerante";

/// Resumen de [`Library::reread_damaged_exif`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ExifRereadReport {
    /// Las dos partes ya se habían hecho: no se ha leído nada.
    pub already_done: bool,
    /// Fotos cuyo original se ha vuelto a leer.
    pub examined: u64,
    /// Fotos que no están en el disco o no se pueden abrir: se quedan como
    /// estaban.
    pub missing: u64,
    /// Fotos con alguno de los cambios de abajo.
    pub updated: u64,
    /// Fotos cuya orientación ha cambiado.
    pub corrected: u64,
    /// Fotos editadas cuya orientación sería otra: se quedan como estaban,
    /// para que su edición se siga viendo igual.
    pub edited: u64,
    /// Fotos que han recibido su fecha de captura (o, con fecha a mano, la
    /// automática de reserva).
    pub dated: u64,
    /// Fotos que han recibido su cámara o su objetivo.
    pub cameras: u64,
    /// Fotos que han recibido coordenadas y vuelven a la cola de lugares.
    pub located: u64,
    /// Pilas automáticas creadas o ampliadas con las fotos que han recibido
    /// fecha o cámara (spec 023).
    pub stacked: u64,
}

/// Lo leído de una foto que hay que guardar.
struct Change {
    id: i64,
    content_hash: Option<String>,
    /// Orientación nueva, si hay que corregirla.
    orientation: Option<u16>,
    /// Lo que rellena la segunda parte, si está pendiente.
    fill: Option<Fill>,
}

/// Fecha, cámara y coordenadas del EXIF.
struct Fill {
    taken: Option<Taken>,
    camera: Option<String>,
    lens: Option<String>,
    gps: Option<(f64, f64)>,
}

/// Condición SQL de las fotos a las que les falta algo que el EXIF podría
/// dar: la fecha (o, con fecha a mano, la automática de reserva) o la cámara.
/// Las que tienen cámara se leyeron enteras con el lector estricto: no les
/// faltan coordenadas del EXIF, así que no se miran solo por eso.
fn fill_pending_sql() -> String {
    format!(
        "(taken_at IS NULL AND taken_source IS NOT '{MANUAL}')
         OR (taken_source IS '{MANUAL}' AND taken_auto_at IS NULL)
         OR camera IS NULL"
    )
}

impl Library {
    /// Relee una sola vez el EXIF de las fotos ya indexadas que podrían
    /// haberlo tenido dañado (ver el módulo): corrige su orientación y
    /// rellena su fecha, su cámara y sus coordenadas si faltan.
    ///
    /// Las fotos que no están en el disco se quedan como estaban; las
    /// editadas, con su orientación. Si falla (por ejemplo, porque el disco
    /// desaparece), no cambia nada ni se marca como hecha: se repite la
    /// próxima vez. Solo lee los originales.
    pub fn reread_damaged_exif(&mut self) -> Result<ExifRereadReport> {
        let orientation_pending = !meta_key_exists(&self.conn, ORIENTATION_REREAD_KEY)?;
        let fill_pending = !meta_key_exists(&self.conn, FILL_REREAD_KEY)?;
        if !orientation_pending && !fill_pending {
            return Ok(ExifRereadReport {
                already_done: true,
                ..ExifRereadReport::default()
            });
        }
        // id, ruta, huella, si se relee la orientación y si se rellena.
        type Candidate = (i64, String, Option<String>, bool, bool);
        let candidates: Vec<Candidate> = {
            let fill = fill_pending_sql();
            let mut stmt = self.conn.prepare(&format!(
                "SELECT id, rel_path, content_hash, ?1 AND orientation IS 1, ?2 AND ({fill})
                 FROM photos
                 WHERE media_kind = 'foto' AND ((?1 AND orientation IS 1) OR (?2 AND ({fill})))
                 ORDER BY id"
            ))?;
            stmt.query_map(params![orientation_pending, fill_pending], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };

        // Primero se leen los archivos, sin tener la base bloqueada.
        let mut report = ExifRereadReport::default();
        let mut changes = Vec::new();
        for (id, rel, content_hash, reorient, fill) in candidates {
            let path = RelPath::new(&rel)?.to_path(&self.root);
            let summary = match mnemos_imaging::exif_summary(&path) {
                Ok(summary) => summary,
                Err(_) => {
                    if !self.root.join(DATA_DIR).is_dir() {
                        // La biblioteca ya no está: se deja para otra vez.
                        return Err(io::Error::new(
                            io::ErrorKind::NotFound,
                            "la biblioteca ya no está accesible",
                        )
                        .into());
                    }
                    report.missing += 1;
                    continue;
                }
            };
            report.examined += 1;
            let mut orientation = None;
            let turned = summary.orientation.unwrap_or(1);
            if reorient && turned != 1 {
                if let Some(hash) = &content_hash
                    && !matches!(read_recipe(&self.root, hash)?, StoredRecipe::None)
                {
                    report.edited += 1;
                } else {
                    orientation = Some(turned);
                }
            }
            let camera = summary.camera.unwrap_or_default();
            let fill = fill.then(|| Fill {
                taken: summary.capture_time.map(Taken::exif),
                camera: camera.camera,
                lens: camera.lens,
                gps: camera.gps,
            });
            let fill = fill.filter(|f| {
                f.taken.is_some() || f.camera.is_some() || f.lens.is_some() || f.gps.is_some()
            });
            if orientation.is_some() || fill.is_some() {
                changes.push(Change {
                    id,
                    content_hash,
                    orientation,
                    fill,
                });
            }
        }

        let tx = self.conn.transaction()?;
        let mut restack = false;
        for c in &changes {
            let mut updated = false;
            if let Some(o) = c.orientation
                && correct_orientation(&tx, &self.root, c, o)?
            {
                report.corrected += 1;
                updated = true;
            }
            if let Some(fill) = &c.fill {
                let (dated, camera, located) = apply_fill(&tx, c.id, fill)?;
                report.dated += u64::from(dated);
                report.cameras += u64::from(camera);
                report.located += u64::from(located);
                updated |= dated || camera || located;
                if dated || camera {
                    restack |= mark_for_auto_stack(&tx, c.id)?;
                }
            }
            report.updated += u64::from(updated);
        }
        for (pending, key) in [
            (orientation_pending, ORIENTATION_REREAD_KEY),
            (fill_pending, FILL_REREAD_KEY),
        ] {
            if pending {
                tx.execute(
                    "INSERT OR REPLACE INTO library_meta (key, value)
                     VALUES (?1, CAST(unixepoch() AS TEXT))",
                    [key],
                )?;
            }
        }
        tx.commit()?;
        // Con la fecha y la cámara, las reglas de las pilas automáticas (la
        // ráfaga por la cámara) pueden dar otra cosa: se vuelven a aplicar a
        // esas fotos por el mismo camino que al indexar. Si falla, siguen
        // pendientes y se apilan al indexar o al abrir la próxima vez.
        if restack {
            report.stacked = self.auto_stack_pending()? as u64;
        }
        Ok(report)
    }
}

/// Deja la foto `id` pendiente de la agrupación automática (spec 023) si va
/// suelta y el usuario no la apiló ni la desapiló (`stack_manual`): esas no
/// las mira la agrupación. Una foto que ya está en una pila automática se
/// queda en ella. Devuelve si la marcó.
fn mark_for_auto_stack(tx: &Connection, id: i64) -> Result<bool> {
    Ok(tx.execute(
        "UPDATE photos SET stack_auto_at = NULL
         WHERE id = ?1 AND stack_manual = 0 AND stack_id IS NULL",
        [id],
    )? > 0)
}

/// Cambia la orientación de la foto si sigue a 1 y borra su huella
/// perceptual y su miniatura para que se rehagan ya giradas. Devuelve si
/// cambió.
fn correct_orientation(
    tx: &Connection,
    root: &std::path::Path,
    c: &Change,
    orientation: u16,
) -> Result<bool> {
    let changed = tx.execute(
        "UPDATE photos SET orientation = ?2 WHERE id = ?1 AND orientation = 1",
        params![c.id, orientation],
    )? > 0;
    if let (true, Some(hash)) = (changed, &c.content_hash) {
        // La huella perceptual sale de la miniatura girada (spec 027).
        tx.execute(
            "DELETE FROM perceptual_hashes WHERE content_hash = ?1",
            [hash],
        )?;
        // Antes de guardar el cambio: si falla, la miniatura vieja sigue de
        // acuerdo con la orientación vieja y la pasada se repite.
        remove_thumbnail(root, hash)?;
    }
    Ok(changed)
}

/// Rellena lo que falte de la foto `id`: fecha de captura, cámara y
/// objetivo, y coordenadas (que la devuelven a la cola de lugares). Nunca
/// pisa un valor que ya está. Devuelve si puso fecha, cámara y coordenadas.
fn apply_fill(tx: &Connection, id: i64, fill: &Fill) -> Result<(bool, bool, bool)> {
    let dated = match &fill.taken {
        Some(taken) => fill_taken(tx, id, taken)?,
        None => false,
    };
    // Cámara y objetivo van juntos: si ya hay cámara, el EXIF se leyó entero
    // y el objetivo que falta es que no lo trae.
    let camera = (fill.camera.is_some() || fill.lens.is_some())
        && tx.execute(
            "UPDATE photos SET camera = ?2, lens = coalesce(lens, ?3)
             WHERE id = ?1 AND camera IS NULL",
            params![id, fill.camera, fill.lens],
        )? > 0;
    let located = match fill.gps {
        Some((lat, lon)) => {
            tx.execute(
                "UPDATE photos SET latitude = ?2, longitude = ?3
                 WHERE id = ?1 AND latitude IS NULL AND longitude IS NULL",
                params![id, lat, lon],
            )? > 0
        }
        None => false,
    };
    if located {
        // El paso `lugar` usa las coordenadas guardadas: pone el lugar y la
        // columna `place` de la búsqueda (spec 026).
        tx.execute(
            "INSERT INTO photo_jobs (photo_id, step, queued_at)
             VALUES (?1, ?2, unixepoch())
             ON CONFLICT (photo_id, step)
             DO UPDATE SET attempts = 0, failed = 0, last_error = NULL",
            params![id, JobStep::Place.as_str()],
        )?;
    }
    Ok((dated, camera, located))
}

/// Indica si `key` está en `library_meta`.
fn meta_key_exists(conn: &Connection, key: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM library_meta WHERE key = ?1", [key], |_| {
            Ok(())
        })
        .optional()?
        .is_some())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use mnemos_imaging::recipe::Geometry;

    use super::*;
    use crate::library::ORIGINALS_DIR;
    use crate::tags::tests::found;
    use crate::thumbnails::thumbnail_rel_path;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");

    /// JPEG de 32 × 16 con el EXIF cortado de `exif-roto.jpg`: orientación 6
    /// entera y el puntero al ExifIFD a medias.
    fn write_damaged_jpeg(path: &Path, shade: u8) {
        let roto = fs::read(format!("{FIXTURES}/exif-roto.jpg")).unwrap();
        let start = roto.windows(4).position(|w| w == b"Exif").unwrap() - 4;
        let len = u16::from_be_bytes([roto[start + 2], roto[start + 3]]) as usize;
        let app1 = &roto[start..start + 2 + len];

        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(32, 16, image::Rgb([shade, 60, 200]))
            .write_to(&mut io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        let mut v = jpeg[..2].to_vec();
        v.extend_from_slice(app1);
        v.extend_from_slice(&jpeg[2..]);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, v).unwrap();
    }

    /// Entrada de un IFD: etiqueta, tipo TIFF, número de valores y bytes.
    type Entry = (u16, u16, u32, Vec<u8>);

    fn ascii(tag: u16, text: &str) -> Entry {
        let mut b = text.as_bytes().to_vec();
        b.push(0);
        (tag, 2, b.len() as u32, b)
    }

    fn rationals(tag: u16, values: &[(u32, u32)]) -> Entry {
        let b = values
            .iter()
            .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
            .collect();
        (tag, 5, values.len() as u32, b)
    }

    /// Segmento APP1 con un EXIF dañado que trae orientación 6, marca y
    /// modelo, objetivo, la fecha `date` y el GPS de Oviedo. La entrada
    /// `Software` dice medir 1000 bytes y apunta fuera del bloque: el lector
    /// estricto lo descarta entero; el tolerante, solo esa entrada.
    fn damaged_app1(date: &str) -> Vec<u8> {
        let pointer = |tag| (tag, 4, 1, vec![0; 4]);
        let mut ifds = [
            vec![
                ascii(0x010F, "Canon"),
                ascii(0x0110, "Canon EOS 80D"),
                (0x0112, 3, 1, 6u16.to_le_bytes().to_vec()),
                (0x0131, 2, 1000, 0xFFFF_FF00u32.to_le_bytes().to_vec()),
                pointer(0x8769),
                pointer(0x8825),
            ],
            vec![ascii(0x9003, date), ascii(0xA434, "EF50mm f/1.8 STM")],
            vec![
                ascii(0x0001, "N"),
                rationals(0x0002, &[(43, 1), (21, 1), (4104, 100)]),
                ascii(0x0003, "W"),
                rationals(0x0004, &[(5, 1), (50, 1), (5784, 100)]),
            ],
        ];
        let size = |ifd: &[Entry]| {
            6 + ifd
                .iter()
                .map(|e| 12 + if e.3.len() > 4 { e.3.len() } else { 0 })
                .sum::<usize>()
        };
        let exif_at = 8 + size(&ifds[0]);
        let gps_at = exif_at + size(&ifds[1]);
        ifds[0][4].3 = (exif_at as u32).to_le_bytes().to_vec();
        ifds[0][5].3 = (gps_at as u32).to_le_bytes().to_vec();
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        for ifd in ifds {
            let mut data_at = tiff.len() + 6 + 12 * ifd.len();
            let mut data = Vec::new();
            tiff.extend_from_slice(&(ifd.len() as u16).to_le_bytes());
            for (tag, kind, count, mut bytes) in ifd {
                tiff.extend_from_slice(&tag.to_le_bytes());
                tiff.extend_from_slice(&kind.to_le_bytes());
                tiff.extend_from_slice(&count.to_le_bytes());
                if bytes.len() <= 4 {
                    bytes.resize(4, 0);
                    tiff.extend_from_slice(&bytes);
                } else {
                    tiff.extend_from_slice(&(data_at as u32).to_le_bytes());
                    data_at += bytes.len();
                    data.extend_from_slice(&bytes);
                }
            }
            tiff.extend_from_slice(&0u32.to_le_bytes());
            tiff.extend_from_slice(&data);
        }
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        app1
    }

    /// JPEG de 32 × 16 con el EXIF dañado de [`damaged_app1`].
    fn write_damaged_jpeg_with_data(path: &Path, shade: u8, date: &str) {
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(32, 16, image::Rgb([shade, 60, 200]))
            .write_to(&mut io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        let mut v = jpeg[..2].to_vec();
        v.extend_from_slice(&damaged_app1(date));
        v.extend_from_slice(&jpeg[2..]);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, v).unwrap();
    }

    /// Como si el lector estricto hubiera indexado la biblioteca: sin
    /// orientación, fecha (la hora local es la de modificación), cámara,
    /// coordenadas ni lugar, y sin la pasada hecha.
    fn as_strict(lib: &Library) {
        lib.connection()
            .execute_batch(&format!(
                "UPDATE photos SET orientation = 1, taken_at = NULL, taken_source = 'ninguna',
                     taken_local = unixepoch(modified_at, 'unixepoch', 'localtime'),
                     taken_offset = NULL, camera = NULL, lens = NULL,
                     latitude = NULL, longitude = NULL, place_id = NULL;
                 UPDATE photo_search SET place = '';
                 DELETE FROM photo_jobs;
                 DELETE FROM library_meta
                  WHERE key IN ('{ORIENTATION_REREAD_KEY}', '{FILL_REREAD_KEY}');"
            ))
            .unwrap();
    }

    /// Fecha, cámara, coordenadas y lugar de una foto, y su texto de lugar
    /// en la búsqueda.
    type Row = (
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<f64>,
        Option<f64>,
        Option<i64>,
        String,
    );

    fn row(lib: &Library, rel: &str) -> Row {
        lib.connection()
            .query_row(
                "SELECT taken_at, taken_source, taken_local, taken_offset, camera, lens,
                        latitude, longitude, place_id, s.place
                 FROM photos p JOIN photo_search s ON s.rowid = p.id
                 WHERE p.rel_path = ?1",
                [rel],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .unwrap()
    }

    fn run_places(lib: &mut Library) {
        lib.run_place_jobs(&Default::default(), |_| {}).unwrap();
    }

    /// Una biblioteca de antes de la decisión 010: indexada con el lector
    /// estricto, así que todo lo que tenía el EXIF dañado está a 1, y sin la
    /// pasada hecha.
    fn as_before(lib: &Library) {
        lib.connection()
            .execute_batch(&format!(
                "UPDATE photos SET orientation = 1 WHERE media_kind = 'foto';
                 DELETE FROM library_meta
                  WHERE key IN ('{ORIENTATION_REREAD_KEY}', '{FILL_REREAD_KEY}');"
            ))
            .unwrap();
    }

    fn orientation_of(lib: &Library, rel: &str) -> u16 {
        lib.connection()
            .query_row(
                "SELECT orientation FROM photos WHERE rel_path = ?1",
                [rel],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn id_of(lib: &Library, rel: &str) -> i64 {
        lib.connection()
            .query_row("SELECT id FROM photos WHERE rel_path = ?1", [rel], |r| {
                r.get(0)
            })
            .unwrap()
    }

    #[test]
    fn el_indexado_guarda_la_orientacion_de_un_exif_danado() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        write_damaged_jpeg(&dir.path().join("Originales/roto.jpg"), 10);
        lib.index().unwrap();
        assert_eq!(orientation_of(&lib, "Originales/roto.jpg"), 6);
    }

    #[test]
    fn corrige_una_vez_las_fotos_ya_indexadas_y_rehace_su_miniatura() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = Library::create(root).unwrap();
        let originals = root.join(ORIGINALS_DIR);
        write_damaged_jpeg(&originals.join("roto.jpg"), 10);
        fs::copy(
            format!("{FIXTURES}/foto de año 🌅.jpg"),
            originals.join("sin_exif.jpg"),
        )
        .unwrap();
        fs::copy(
            format!("{FIXTURES}/orientacion-6.jpg"),
            originals.join("sana.jpg"),
        )
        .unwrap();
        lib.index().unwrap();
        as_before(&lib);
        lib.connection()
            .execute(
                "UPDATE photos SET orientation = 8 WHERE rel_path = 'Originales/sana.jpg'",
                [],
            )
            .unwrap();
        // Miniaturas y huellas perceptuales hechas con la orientación vieja.
        assert_eq!(lib.generate_thumbnails().unwrap().written, 3);
        lib.compute_perceptual_hashes(&Default::default(), |_| {})
            .unwrap();
        let hash: String = lib
            .connection()
            .query_row(
                "SELECT content_hash FROM photos WHERE rel_path = 'Originales/roto.jpg'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let perceptual = |lib: &Library| -> i64 {
            lib.connection()
                .query_row(
                    "SELECT count(*) FROM perceptual_hashes WHERE content_hash = ?1",
                    [&hash],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(perceptual(&lib), 1);
        let thumb = root.join(thumbnail_rel_path(&hash).unwrap());
        let tumbada = image::open(&thumb).unwrap();
        assert!(tumbada.width() > tumbada.height());

        let report = lib.reread_damaged_exif().unwrap();
        assert_eq!(
            report,
            ExifRereadReport {
                // `sana.jpg` también se lee: no tiene cámara.
                examined: 3,
                updated: 1,
                corrected: 1,
                ..Default::default()
            }
        );
        assert_eq!(orientation_of(&lib, "Originales/roto.jpg"), 6);
        assert_eq!(orientation_of(&lib, "Originales/sin_exif.jpg"), 1);
        // Solo se corrige la orientación de las que estaban a 1.
        assert_eq!(orientation_of(&lib, "Originales/sana.jpg"), 8);

        // Su miniatura y su huella perceptual se rehacen, ya en vertical.
        assert!(!thumb.exists());
        assert_eq!(perceptual(&lib), 0);
        let jobs = lib.pending_thumbnails().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            (jobs[0].photo_id, jobs[0].orientation),
            (id_of(&lib, "Originales/roto.jpg"), 6)
        );
        assert_eq!(lib.generate_thumbnails().unwrap().written, 1);
        let derecha = image::open(&thumb).unwrap();
        assert!(derecha.width() < derecha.height());

        // Una sola vez por biblioteca, también tras reabrirla.
        drop(lib);
        let mut lib = Library::open(root).unwrap();
        lib.connection()
            .execute(
                "UPDATE photos SET orientation = 1 WHERE rel_path = 'Originales/roto.jpg'",
                [],
            )
            .unwrap();
        let again = lib.reread_damaged_exif().unwrap();
        assert!(again.already_done);
        assert_eq!(again.examined, 0);
        assert_eq!(orientation_of(&lib, "Originales/roto.jpg"), 1);
    }

    #[test]
    fn deja_como_estaban_las_editadas_y_las_que_faltan() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = Library::create(root).unwrap();
        write_damaged_jpeg(&root.join("Originales/editada.jpg"), 10);
        write_damaged_jpeg(&root.join("Originales/falta.jpg"), 90);
        write_damaged_jpeg(&root.join("Originales/video.mp4"), 170);
        lib.index().unwrap();
        as_before(&lib);
        // Girada a mano mientras se veía tumbada: corregir la orientación la
        // giraría dos veces.
        let id = id_of(&lib, "Originales/editada.jpg");
        lib.save_edit(id, Geometry::default()).unwrap();
        fs::remove_file(root.join("Originales/falta.jpg")).unwrap();

        let report = lib.reread_damaged_exif().unwrap();
        assert_eq!(
            report,
            ExifRereadReport {
                examined: 1,
                missing: 1,
                edited: 1,
                ..Default::default()
            }
        );
        assert_eq!(orientation_of(&lib, "Originales/editada.jpg"), 1);
        assert_eq!(orientation_of(&lib, "Originales/falta.jpg"), 1);
        assert!(lib.reread_damaged_exif().unwrap().already_done);
    }

    #[test]
    fn sin_la_biblioteca_no_se_marca_como_hecha() {
        let dir = tempfile::tempdir().unwrap();
        let carpeta = dir.path().join("Biblioteca");
        fs::create_dir(&carpeta).unwrap();
        // En Windows no se puede mover una carpeta con la base abierta. Allí
        // la biblioteca se abre por un enlace simbólico y el disco se
        // «desconecta» quitando el enlace.
        #[cfg(windows)]
        let root = {
            let root = dir.path().join("enlace");
            std::os::windows::fs::symlink_dir(&carpeta, &root)
                .expect("crear un enlace simbólico (modo de desarrollador o administrador)");
            root
        };
        #[cfg(not(windows))]
        let root = carpeta;
        let mut lib = Library::create(&root).unwrap();
        write_damaged_jpeg(&root.join("Originales/roto.jpg"), 10);
        lib.index().unwrap();
        as_before(&lib);
        // Como un disco que se desconecta: la conexión sigue abierta, pero
        // los archivos ya no están.
        #[cfg(windows)]
        fs::remove_dir(&root).unwrap();
        #[cfg(not(windows))]
        fs::rename(&root, dir.path().join("otra")).unwrap();

        assert!(lib.reread_damaged_exif().is_err());
        assert!(!meta_key_exists(lib.connection(), ORIENTATION_REREAD_KEY).unwrap());
        assert!(!meta_key_exists(lib.connection(), FILL_REREAD_KEY).unwrap());
    }

    #[test]
    fn rellena_fecha_camara_y_lugar_como_el_indexado() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = Library::create(root).unwrap();
        let rel = "Originales/roto.jpg";
        write_damaged_jpeg_with_data(&root.join(rel), 10, "2019:05:12 14:30:05");
        let bytes = fs::read(root.join(rel)).unwrap();
        assert!(
            exif::Reader::new()
                .read_from_container(&mut io::Cursor::new(&bytes))
                .is_err()
        );
        // Con el lector tolerante, el indexado ya lo guarda todo.
        lib.index().unwrap();
        run_places(&mut lib);
        let indexed = row(&lib, rel);
        assert_eq!(indexed.1.as_deref(), Some("exif"));
        assert_eq!(indexed.4.as_deref(), Some("Canon EOS 80D"));
        assert!(indexed.8.is_some(), "{indexed:?}");
        assert!(indexed.9.contains("Oviedo"), "{indexed:?}");
        let day = |lib: &Library| -> String {
            lib.connection()
                .query_row(
                    "SELECT strftime('%Y-%m-%d', taken_local, 'unixepoch') FROM photos",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let id = id_of(&lib, rel);
        assert_eq!(day(&lib), "2019-05-12");
        assert_eq!(found(&lib, "oviedo"), [id]);

        // Indexada con el lector estricto: no hay nada.
        as_strict(&lib);
        let before = row(&lib, rel);
        assert_eq!((before.0, before.4, before.8), (None, None, None));
        assert!(found(&lib, "oviedo").is_empty());

        let report = lib.reread_damaged_exif().unwrap();
        assert_eq!(
            report,
            ExifRereadReport {
                examined: 1,
                updated: 1,
                corrected: 1,
                dated: 1,
                cameras: 1,
                located: 1,
                ..Default::default()
            }
        );
        assert_eq!(orientation_of(&lib, rel), 6);
        // El lugar sale de la cola, que la pasada vuelve a llenar.
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 1);
        run_places(&mut lib);
        // Lo mismo que habría guardado el indexado: fecha y hora local (el
        // día de la línea de tiempo), cámara, coordenadas, lugar y búsqueda.
        assert_eq!(row(&lib, rel), indexed);
        assert_eq!(day(&lib), "2019-05-12");
        assert_eq!(found(&lib, "oviedo"), [id]);

        // Una sola vez: aunque vuelva a faltar, no se relee.
        as_strict(&lib);
        lib.connection()
            .execute_batch(&format!(
                "INSERT INTO library_meta (key, value) VALUES
                     ('{ORIENTATION_REREAD_KEY}', '1'), ('{FILL_REREAD_KEY}', '1');"
            ))
            .unwrap();
        let again = lib.reread_damaged_exif().unwrap();
        assert!(again.already_done);
        assert_eq!(row(&lib, rel).0, None);
    }

    #[test]
    fn no_pisa_lo_que_ya_hay_ni_la_fecha_a_mano() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = Library::create(root).unwrap();
        let (con_datos, a_mano) = ("Originales/takeout.jpg", "Originales/a_mano.jpg");
        write_damaged_jpeg_with_data(&root.join(con_datos), 10, "2019:05:12 14:30:05");
        write_damaged_jpeg_with_data(&root.join(a_mano), 90, "2019:05:12 14:30:05");
        lib.index().unwrap();
        run_places(&mut lib);
        let exif_at = row(&lib, a_mano).0.unwrap();
        as_strict(&lib);
        // La orientación ya se releyó: esta vez solo falta rellenar.
        lib.connection()
            .execute(
                "INSERT INTO library_meta (key, value) VALUES (?1, '1')",
                [ORIENTATION_REREAD_KEY],
            )
            .unwrap();
        // Fecha, cámara y coordenadas del `.json` de Takeout u otra fuente.
        lib.connection()
            .execute(
                "UPDATE photos SET taken_at = 1000, taken_source = 'takeout', taken_local = 1000,
                     camera = 'Otra', latitude = 1.5, longitude = 2.5
                 WHERE rel_path = ?1",
                [con_datos],
            )
            .unwrap();
        let id = id_of(&lib, a_mano);
        assert!(lib.set_manual_taken(id, "2001-02-03 04:05").unwrap());
        let antes = (row(&lib, con_datos), row(&lib, a_mano).0);

        let report = lib.reread_damaged_exif().unwrap();
        assert_eq!(
            report,
            ExifRereadReport {
                // A la de Takeout no le falta nada: ni se abre.
                examined: 1,
                updated: 1,
                dated: 1,
                cameras: 1,
                located: 1,
                ..Default::default()
            }
        );
        // Lo que había se queda, y la orientación ya no se toca.
        assert_eq!(row(&lib, con_datos), antes.0);
        assert_eq!(orientation_of(&lib, con_datos), 1);
        let (taken_at, source, ..) = row(&lib, a_mano);
        assert_eq!((taken_at, source.as_deref()), (antes.1, Some(MANUAL)));
        assert_eq!(row(&lib, a_mano).4.as_deref(), Some("Canon EOS 80D"));
        // Solo la de `a_mano` vuelve a la cola de lugares.
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 1);
        // La fecha del EXIF queda como la automática de reserva: al quitar la
        // fecha a mano, vuelve.
        assert!(lib.clear_manual_taken(id).unwrap());
        let (taken_at, source, ..) = row(&lib, a_mano);
        assert_eq!((taken_at, source.as_deref()), (Some(exif_at), Some("exif")));
        assert!(lib.reread_damaged_exif().unwrap().already_done);
    }

    #[test]
    fn rehace_las_pilas_automaticas_sin_tocar_las_del_usuario() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = Library::create(root).unwrap();
        // Tres ráfagas de la misma cámara, con 1 s entre foto y foto.
        let rafagas = [
            ["Originales/IMG_4501.JPG", "Originales/IMG_4502.JPG"],
            ["Originales/IMG_4601.JPG", "Originales/IMG_4602.JPG"],
            ["Originales/IMG_4701.JPG", "Originales/IMG_4702.JPG"],
        ];
        for (k, [a, b]) in rafagas.iter().enumerate() {
            let shade = 40 * k as u8;
            write_damaged_jpeg_with_data(&root.join(a), shade, "2019:05:12 14:30:05");
            write_damaged_jpeg_with_data(&root.join(b), shade + 20, "2019:05:12 14:30:06");
        }
        lib.index().unwrap();
        let stack_of = |lib: &Library, rel: &str| -> Option<i64> {
            lib.connection()
                .query_row(
                    "SELECT stack_id FROM photos WHERE rel_path = ?1",
                    [rel],
                    |r| r.get(0),
                )
                .unwrap()
        };
        // Con el lector tolerante, el indexado las apila. El usuario separa
        // la segunda.
        let separada = stack_of(&lib, rafagas[1][0]).unwrap();
        lib.unstack(&[separada]).unwrap();

        // El lector estricto no las apiló: sin fecha ni cámara no hay ráfaga.
        as_strict(&lib);
        lib.connection()
            .execute_batch("DELETE FROM stacks; UPDATE photos SET stack_hidden = 0;")
            .unwrap();
        // El usuario apila a mano la tercera.
        let ids: Vec<i64> = rafagas[2].iter().map(|r| id_of(&lib, r)).collect();
        lib.stack_photos(&ids).unwrap();
        let manual = stack_of(&lib, rafagas[2][0]).unwrap();
        let manual_before: (String, i64) = lib
            .connection()
            .query_row(
                "SELECT kind, cover_id FROM stacks WHERE id = ?1",
                [manual],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(stack_of(&lib, rafagas[0][0]), None);

        let report = lib.reread_damaged_exif().unwrap();
        assert_eq!((report.dated, report.stacked), (6, 1), "{report:?}");

        // La primera ráfaga vuelve a ser una pila automática.
        let rafaga = stack_of(&lib, rafagas[0][0]).unwrap();
        assert_eq!(stack_of(&lib, rafagas[0][1]), Some(rafaga));
        let kind: String = lib
            .connection()
            .query_row("SELECT kind FROM stacks WHERE id = ?1", [rafaga], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(kind, "rafaga");
        // La separada sigue suelta y la manual no cambia.
        assert_eq!(stack_of(&lib, rafagas[1][0]), None);
        assert_eq!(stack_of(&lib, rafagas[1][1]), None);
        assert_eq!(stack_of(&lib, rafagas[2][0]), Some(manual));
        assert_eq!(stack_of(&lib, rafagas[2][1]), Some(manual));
        let manual_after: (String, i64) = lib
            .connection()
            .query_row(
                "SELECT kind, cover_id FROM stacks WHERE id = ?1",
                [manual],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(manual_after, manual_before);
        let stacks: i64 = lib
            .connection()
            .query_row("SELECT count(*) FROM stacks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stacks, 2);
        assert!(crate::stacks::invariant_violations(lib.connection()).is_empty());
    }
}
