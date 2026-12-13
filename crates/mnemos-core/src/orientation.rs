//! Relectura única de la orientación de las fotos ya indexadas (decisión 010).
//!
//! Antes, un EXIF dañado se descartaba entero y la foto se guardaba con
//! orientación 1, aunque la etiqueta de orientación estuviera bien. El
//! indexado solo vuelve a leer la orientación si es `NULL`, así que esas
//! fotos se quedarían tumbadas. Esta pasada relee, una sola vez por
//! biblioteca, la orientación de las fotos que la tienen a 1. Se marca como
//! hecha con una clave en `library_meta`, sin migración.
//!
//! Solo lee los originales. Cambia la base de datos y borra las miniaturas
//! afectadas (`.mnemos/miniaturas/`), que la cola vuelve a generar ya giradas.

use std::io;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::edits::{StoredRecipe, read_recipe};
use crate::error::Result;
use crate::library::{DATA_DIR, Library};
use crate::paths::RelPath;
use crate::thumbnails::remove_thumbnail;

/// Clave de `library_meta` que marca la relectura como hecha.
pub const ORIENTATION_REREAD_KEY: &str = "orientacion_exif_tolerante";

/// Resumen de [`Library::reread_orientations`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct OrientationReport {
    /// La pasada ya se había hecho: no se ha leído nada.
    pub already_done: bool,
    /// Fotos con orientación 1 cuyo original se ha vuelto a leer.
    pub examined: u64,
    /// Fotos cuya orientación ha cambiado.
    pub corrected: u64,
    /// Fotos que no están en el disco: se quedan como estaban.
    pub missing: u64,
    /// Fotos editadas cuya orientación sería otra: se quedan como estaban,
    /// para que su edición se siga viendo igual.
    pub edited: u64,
}

/// Una foto que hay que corregir.
struct Correction {
    id: i64,
    content_hash: Option<String>,
    orientation: u16,
}

impl Library {
    /// Relee una sola vez la orientación de las fotos que la tienen a 1 y
    /// corrige las que la tenían en un EXIF dañado. Borra sus miniaturas y sus
    /// huellas perceptuales para que se vuelvan a calcular ya giradas.
    ///
    /// Las fotos que no están en el disco y las editadas se quedan como
    /// estaban. Si falla (por ejemplo, porque el disco desaparece), no cambia
    /// ninguna orientación ni se marca como hecha: se repite la próxima vez.
    /// Solo lee los originales.
    pub fn reread_orientations(&mut self) -> Result<OrientationReport> {
        if self.orientation_reread_done()? {
            return Ok(OrientationReport {
                already_done: true,
                ..OrientationReport::default()
            });
        }
        let candidates: Vec<(i64, String, Option<String>)> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, rel_path, content_hash FROM photos
                 WHERE media_kind = 'foto' AND orientation = 1 ORDER BY id",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?
        };

        // Primero se leen los archivos, sin tener la base bloqueada.
        let mut report = OrientationReport::default();
        let mut corrections = Vec::new();
        for (id, rel, content_hash) in candidates {
            let path = RelPath::new(&rel)?.to_path(&self.root);
            if !path.is_file() {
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
            report.examined += 1;
            let orientation = mnemos_imaging::orientation(&path).unwrap_or(1);
            if orientation == 1 {
                continue;
            }
            if let Some(hash) = &content_hash
                && !matches!(read_recipe(&self.root, hash)?, StoredRecipe::None)
            {
                report.edited += 1;
                continue;
            }
            corrections.push(Correction {
                id,
                content_hash,
                orientation,
            });
        }

        let tx = self.conn.transaction()?;
        for c in &corrections {
            let changed = tx.execute(
                "UPDATE photos SET orientation = ?2 WHERE id = ?1 AND orientation = 1",
                params![c.id, c.orientation],
            )? > 0;
            if !changed {
                continue;
            }
            report.corrected += 1;
            let Some(hash) = &c.content_hash else {
                continue;
            };
            // La huella perceptual sale de la miniatura girada (spec 027).
            tx.execute(
                "DELETE FROM perceptual_hashes WHERE content_hash = ?1",
                [hash],
            )?;
            // Antes de guardar el cambio: si falla, la miniatura vieja sigue
            // de acuerdo con la orientación vieja y la pasada se repite.
            remove_thumbnail(&self.root, hash)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO library_meta (key, value)
             VALUES (?1, CAST(unixepoch() AS TEXT))",
            [ORIENTATION_REREAD_KEY],
        )?;
        tx.commit()?;
        Ok(report)
    }

    fn orientation_reread_done(&self) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM library_meta WHERE key = ?1",
                [ORIENTATION_REREAD_KEY],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use mnemos_imaging::recipe::Geometry;

    use super::*;
    use crate::library::ORIGINALS_DIR;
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

    /// Una biblioteca de antes de la decisión 010: indexada con el lector
    /// estricto, así que todo lo que tenía el EXIF dañado está a 1, y sin la
    /// pasada hecha.
    fn as_before(lib: &Library) {
        lib.connection()
            .execute_batch(&format!(
                "UPDATE photos SET orientation = 1 WHERE media_kind = 'foto';
                 DELETE FROM library_meta WHERE key = '{ORIENTATION_REREAD_KEY}';"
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

        let report = lib.reread_orientations().unwrap();
        assert_eq!(
            report,
            OrientationReport {
                examined: 2,
                corrected: 1,
                ..Default::default()
            }
        );
        assert_eq!(orientation_of(&lib, "Originales/roto.jpg"), 6);
        assert_eq!(orientation_of(&lib, "Originales/sin_exif.jpg"), 1);
        // Solo se releen las que estaban a 1.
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
        let again = lib.reread_orientations().unwrap();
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

        let report = lib.reread_orientations().unwrap();
        assert_eq!(
            report,
            OrientationReport {
                examined: 1,
                missing: 1,
                edited: 1,
                ..Default::default()
            }
        );
        assert_eq!(orientation_of(&lib, "Originales/editada.jpg"), 1);
        assert_eq!(orientation_of(&lib, "Originales/falta.jpg"), 1);
        assert!(lib.reread_orientations().unwrap().already_done);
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

        assert!(lib.reread_orientations().is_err());
        assert!(!lib.orientation_reread_done().unwrap());
    }
}
