//! Duplicados parecidos (spec 027).
//!
//! Cada huella de contenido de una foto tiene una huella perceptual (dHash de
//! 64 bits) calculada desde su miniatura y guardada en `perceptual_hashes`.
//! El cálculo es incremental: lo que no tiene fila está pendiente, se guarda
//! imagen a imagen y se puede cancelar y retomar. Nunca lee de más ni escribe
//! en los originales.

use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::params;
use serde::Serialize;

use crate::error::Result;
use crate::library::Library;
use crate::paths::RelPath;

/// Fotos que cuentan para Parecidas: imágenes con huella de contenido que no
/// están en la Papelera.
/// Las columnas van con el alias `p` de `photos`.
pub(crate) const SIMILAR_PHOTOS: &str =
    "p.content_hash IS NOT NULL AND p.media_kind = 'foto' AND p.trashed_at IS NULL";

/// Cómo va el cálculo de las huellas perceptuales.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PerceptualStatus {
    /// Huellas de contenido que cuentan (las copias exactas, una vez).
    pub total: u64,
    /// Con huella perceptual calculada (incluidas las planas).
    pub hashed: u64,
    /// De esas, planas: no se comparan.
    pub flat: u64,
    /// No se pudo calcular: miniatura dañada o formato sin miniatura.
    pub failed: u64,
    /// Pendientes, con o sin miniatura todavía.
    pub pending: u64,
    /// De las pendientes, las que esperan su miniatura.
    pub waiting_thumbnails: u64,
}

/// Avance del cálculo, para la barra de progreso.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PerceptualProgress {
    /// Imágenes miradas en esta vuelta.
    pub done: u64,
    /// Imágenes pendientes al empezar la vuelta.
    pub total: u64,
}

/// Lo que hizo una vuelta del cálculo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PerceptualReport {
    pub computed: u64,
    pub failed: u64,
    /// Saltadas porque todavía no tienen miniatura.
    pub waiting_thumbnails: u64,
    pub cancelled: bool,
}

/// Una huella de contenido pendiente.
struct Pending {
    content_hash: String,
    /// Una de sus fotos, por si hay que generar la miniatura en memoria.
    rel_path: String,
    orientation: u16,
    edited: bool,
}

impl Library {
    /// Cuántas huellas hay calculadas, pendientes y fallidas. Solo consulta
    /// la base y mira si existe la miniatura de las pendientes.
    pub fn perceptual_status(&self) -> Result<PerceptualStatus> {
        let (total, hashed, flat, failed) = self.conn.query_row(
            &format!(
                "SELECT count(*), count(h.content_hash), coalesce(sum(h.flat), 0),
                        count(h.failed)
                 FROM (SELECT DISTINCT p.content_hash FROM photos p WHERE {SIMILAR_PHOTOS}) p
                 LEFT JOIN perceptual_hashes h ON h.content_hash = p.content_hash"
            ),
            [],
            |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, u64>(2)?,
                    r.get::<_, u64>(3)?,
                ))
            },
        )?;
        let pending = self.pending_perceptual()?;
        let waiting_thumbnails = pending
            .iter()
            .filter(|p| !self.thumbnail_path(&p.content_hash).is_file() && !p.edited)
            .count() as u64;
        Ok(PerceptualStatus {
            total,
            hashed: hashed - failed,
            flat,
            failed,
            pending: pending.len() as u64,
            waiting_thumbnails,
        })
    }

    /// Calcula las huellas perceptuales que faltan, desde las miniaturas.
    ///
    /// Una imagen sin miniatura se salta y sigue pendiente, salvo que esté
    /// editada (spec 009): entonces su miniatura del original quizá no se
    /// genere nunca y se hace en memoria leyendo el original, sin escribir
    /// nada. Si la miniatura ya falló o no se puede leer, se apunta como
    /// fallida y no se vuelve a intentar con ese contenido. `cancel` se mira
    /// entre imagen e imagen; lo hecho queda guardado.
    pub fn compute_perceptual_hashes(
        &self,
        cancel: &AtomicBool,
        mut progress: impl FnMut(&PerceptualProgress),
    ) -> Result<PerceptualReport> {
        // Las filas de contenidos que ya no están en la biblioteca sobran.
        self.conn.execute(
            "DELETE FROM perceptual_hashes WHERE content_hash NOT IN
                 (SELECT content_hash FROM photos WHERE content_hash IS NOT NULL)",
            [],
        )?;
        let pending = self.pending_perceptual()?;
        let mut state = PerceptualProgress {
            done: 0,
            total: pending.len() as u64,
        };
        let mut report = PerceptualReport::default();
        progress(&state);
        let mut insert = self.conn.prepare(
            "INSERT OR REPLACE INTO perceptual_hashes
                 (content_hash, dhash, flat, failed, computed_at)
             VALUES (?1, ?2, ?3, ?4, unixepoch())",
        )?;
        for p in pending {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            let thumb = self.thumbnail_path(&p.content_hash);
            let failure: Option<String> = self
                .conn
                .query_row(
                    "SELECT message FROM thumbnail_failures WHERE content_hash = ?1",
                    [&p.content_hash],
                    |r| r.get(0),
                )
                .ok();
            let result = if let Some(message) = failure {
                Some(Err(message))
            } else if thumb.is_file() {
                Some(mnemos_imaging::perceptual_hash_file(&thumb).map_err(|e| e.to_string()))
            } else if p.edited {
                Some(self.hash_from_original(&p))
            } else {
                None
            };
            match result {
                Some(Ok(h)) => {
                    insert.execute(params![
                        p.content_hash,
                        h.bits as i64,
                        h.flat,
                        Option::<String>::None
                    ])?;
                    report.computed += 1;
                }
                Some(Err(message)) => {
                    // Si el disco se ha ido, no es culpa de la imagen: se para
                    // sin apuntar nada para retomarlo después.
                    if !self.root.join(crate::library::DATA_DIR).is_dir() {
                        report.cancelled = true;
                        break;
                    }
                    insert.execute(params![p.content_hash, Option::<i64>::None, false, message])?;
                    report.failed += 1;
                }
                None => report.waiting_thumbnails += 1,
            }
            state.done += 1;
            progress(&state);
        }
        Ok(report)
    }

    /// Huellas de contenido sin huella perceptual, de la más reciente a la
    /// más antigua, con una de sus fotos.
    fn pending_perceptual(&self) -> Result<Vec<Pending>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.content_hash, min(p.rel_path), coalesce(min(p.orientation), 1),
                    max(p.edit_version IS NOT NULL)
             FROM photos p
             LEFT JOIN perceptual_hashes h ON h.content_hash = p.content_hash
             WHERE {SIMILAR_PHOTOS} AND h.content_hash IS NULL
             GROUP BY p.content_hash
             ORDER BY max(p.taken_local) DESC, p.content_hash"
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok(Pending {
                content_hash: r.get(0)?,
                rel_path: r.get(1)?,
                orientation: r.get(2)?,
                edited: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Huella de una foto editada sin miniatura del original: la miniatura se
    /// hace en memoria leyendo el original y no se guarda.
    fn hash_from_original(
        &self,
        p: &Pending,
    ) -> std::result::Result<mnemos_imaging::PerceptualHash, String> {
        let rel = RelPath::new(&p.rel_path).map_err(|e| e.to_string())?;
        let thumb = mnemos_imaging::thumbnail(&rel.to_path(&self.root), p.orientation)
            .map_err(|e| e.to_string())?;
        mnemos_imaging::perceptual_hash_bytes(thumb.jpeg).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use image::{DynamicImage, Rgb, RgbImage};

    use super::*;

    /// Una «foto» sintética distinta para cada `seed`.
    pub(crate) fn foto(seed: u32, width: u32, height: u32) -> DynamicImage {
        let s = seed as f32;
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let a = ((u * (3.0 + s) + s).sin() * (v * (2.0 + s * 0.7) - s).cos() + 1.0) * 0.5;
            let cx = 0.3 + 0.4 * (s * 1.3).sin().abs();
            let cy = 0.3 + 0.4 * (s * 0.9).cos().abs();
            let blob = if (u - cx).powi(2) + (v - cy).powi(2) < 0.04 {
                0.6
            } else {
                0.0
            };
            let l = ((a * 0.7 + blob) * 255.0).clamp(0.0, 255.0) as u8;
            Rgb([l, l.saturating_sub(30), 255 - l / 2])
        }))
    }

    pub(crate) fn guarda(img: &DynamicImage, path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        img.save(path).unwrap();
    }

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        (dir, lib)
    }

    fn originales(dir: &tempfile::TempDir) -> std::path::PathBuf {
        dir.path().join("Originales")
    }

    fn calcula(lib: &Library) -> PerceptualReport {
        lib.compute_perceptual_hashes(&AtomicBool::new(false), |_| {})
            .unwrap()
    }

    #[test]
    fn calcula_desde_la_miniatura_y_no_repite() {
        let (dir, mut lib) = library();
        let o = originales(&dir);
        guarda(&foto(1, 640, 480), &o.join("a.png"));
        guarda(&foto(2, 640, 480), &o.join("b.png"));
        guarda(&foto(1, 640, 480), &o.join("copia/a.png"));
        lib.index().unwrap();

        // Sin miniaturas, todo espera.
        let r = calcula(&lib);
        assert_eq!((r.computed, r.waiting_thumbnails), (0, 2));
        let s = lib.perceptual_status().unwrap();
        assert_eq!((s.total, s.pending, s.waiting_thumbnails), (2, 2, 2));

        lib.generate_thumbnails().unwrap();
        let r = calcula(&lib);
        // Las dos copias exactas comparten una sola fila.
        assert_eq!((r.computed, r.failed, r.waiting_thumbnails), (2, 0, 0));
        let filas: u64 = lib
            .conn
            .query_row("SELECT count(*) FROM perceptual_hashes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(filas, 2);
        let s = lib.perceptual_status().unwrap();
        assert_eq!((s.total, s.hashed, s.pending, s.failed), (2, 2, 0, 0));
        assert_eq!(calcula(&lib), PerceptualReport::default());
    }

    #[test]
    fn se_cancela_y_retoma_donde_lo_dejo() {
        let (dir, mut lib) = library();
        for i in 0..4 {
            guarda(
                &foto(i, 320, 240),
                &originales(&dir).join(format!("{i}.png")),
            );
        }
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();

        let cancel = AtomicBool::new(false);
        let r = lib
            .compute_perceptual_hashes(&cancel, |p| {
                if p.done == 1 {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(r.cancelled);
        assert_eq!(r.computed, 1);

        let mut vistos = Vec::new();
        let r = lib
            .compute_perceptual_hashes(&AtomicBool::new(false), |p| vistos.push(*p))
            .unwrap();
        assert_eq!(r.computed, 3);
        assert_eq!(vistos.first().unwrap().total, 3);
    }

    #[test]
    fn imagenes_lisas_danadas_videos_y_papelera() {
        let (dir, mut lib) = library();
        let o = originales(&dir);
        let lisa = DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([10, 10, 10])));
        guarda(&lisa, &o.join("lisa.png"));
        guarda(&foto(3, 320, 240), &o.join("papelera.png"));
        std::fs::write(o.join("rota.jpg"), b"no es una imagen").unwrap();
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        let id: i64 = lib
            .conn
            .query_row(
                "SELECT id FROM photos WHERE rel_path LIKE '%papelera.png'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        lib.send_to_trash(&[id]).unwrap();

        let r = calcula(&lib);
        assert_eq!((r.computed, r.failed), (1, 1));
        let s = lib.perceptual_status().unwrap();
        assert_eq!((s.total, s.flat, s.failed, s.pending), (2, 1, 1, 0));
        // Fallida no se vuelve a intentar.
        assert_eq!(calcula(&lib), PerceptualReport::default());

        // Al restaurar de la Papelera vuelve a contar.
        lib.restore_from_trash(&[id]).unwrap();
        assert_eq!(calcula(&lib).computed, 1);
    }

    #[test]
    fn las_filas_huerfanas_se_borran() {
        let (dir, mut lib) = library();
        guarda(&foto(5, 320, 240), &originales(&dir).join("a.png"));
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        lib.conn
            .execute(
                "INSERT INTO perceptual_hashes (content_hash, dhash, computed_at)
                 VALUES ('ya-no-esta', 1, 0)",
                [],
            )
            .unwrap();
        calcula(&lib);
        let n: u64 = lib
            .conn
            .query_row(
                "SELECT count(*) FROM perceptual_hashes WHERE content_hash = 'ya-no-esta'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }
}
