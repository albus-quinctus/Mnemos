//! Lugar de cada foto (spec 026).
//!
//! Paso `'lugar'` de la cola de trabajos: completa las coordenadas de la foto
//! con las del archivo (EXIF o contenedor de vídeo) si faltan, busca la ciudad
//! más cercana de la lista que lleva la app ([`crate::geodata`]) y la guarda en
//! `places`. También rehace la columna `place` del índice de búsqueda.
//! Solo se leen los originales.

use std::fs::File;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::geodata;
use crate::jobs::{self, JobProgress, JobRun, JobStep};
use crate::library::Library;

/// Trabajos por transacción.
const BATCH: usize = 200;

/// Coordenadas guardadas de la foto, si tiene las dos.
fn stored_coords(conn: &Connection, photo_id: i64) -> Result<Option<(f64, f64)>> {
    let coords: Option<(Option<f64>, Option<f64>)> = conn
        .query_row(
            "SELECT latitude, longitude FROM photos WHERE id = ?1",
            [photo_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match coords {
        Some((Some(lat), Some(lon))) => Some((lat, lon)),
        _ => None,
    })
}

/// Trabajo de una foto: coordenadas, lugar e índice de búsqueda.
fn place_job(conn: &Connection, photo_id: i64, path: &Path) -> Result<()> {
    let coords = match stored_coords(conn, photo_id)? {
        // Las de Takeout ganan: ni siquiera se abre el archivo.
        Some(c) => Some(c),
        None => {
            // Si no se puede abrir es un fallo (cuenta intento); si se abre
            // pero no trae GPS, la foto simplemente no tiene lugar.
            File::open(path)?;
            let gps = mnemos_imaging::camera_info(path).and_then(|i| i.gps);
            if let Some((lat, lon)) = gps {
                conn.execute(
                    "UPDATE photos SET latitude = ?2, longitude = ?3
                      WHERE id = ?1 AND latitude IS NULL",
                    params![photo_id, lat, lon],
                )?;
            }
            gps
        }
    };
    let city = coords.and_then(|(lat, lon)| geodata::nearest_city(lat, lon));
    let (place_id, text) = match city {
        Some((c, _km)) => {
            conn.execute(
                "INSERT INTO places (name, region, country_code, country, latitude, longitude)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (name, region, country_code) DO NOTHING",
                params![
                    &*c.name,
                    c.region,
                    c.country_code,
                    c.country,
                    c.latitude,
                    c.longitude
                ],
            )?;
            let id: i64 = conn.query_row(
                "SELECT id FROM places WHERE name = ?1 AND region = ?2 AND country_code = ?3",
                params![&*c.name, c.region, c.country_code],
                |r| r.get(0),
            )?;
            let text = [&*c.name, c.region, c.country]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            (Some(id), text)
        }
        None => (None, String::new()),
    };
    conn.execute(
        "UPDATE photos SET place_id = ?2 WHERE id = ?1",
        params![photo_id, place_id],
    )?;
    conn.execute(
        "UPDATE photo_search SET place = ?2 WHERE rowid = ?1",
        params![photo_id, text],
    )?;
    Ok(())
}

impl Library {
    /// Procesa la cola del paso `'lugar'`: pone coordenadas y lugar a las
    /// fotos pendientes. Se retoma donde se quedó y se puede cancelar.
    pub fn run_place_jobs(
        &mut self,
        cancel: &AtomicBool,
        progress: impl FnMut(JobProgress),
    ) -> Result<JobRun> {
        // Cargar la lista de ciudades tarda unas décimas de segundo: mejor
        // antes de abrir la primera transacción.
        geodata::city_count();
        jobs::run_jobs(
            self,
            JobStep::Place,
            BATCH,
            cancel,
            |conn, id, _rel, path| place_job(conn, id, path),
            progress,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobStop;
    use crate::library::ORIGINALS_DIR;
    use std::fs;
    use std::path::PathBuf;

    /// JPEG mínimo con solo el IFD de GPS (sur y oeste en negativo).
    fn jpeg_con_gps(lat: f64, lon: f64) -> Vec<u8> {
        fn dms(v: f64) -> Vec<u8> {
            let v = v.abs();
            let g = v.trunc();
            let m = ((v - g) * 60.0).trunc();
            let s = ((v - g) * 60.0 - m) * 60.0;
            [(g as u32, 1u32), (m as u32, 1), ((s * 1000.0) as u32, 1000)]
                .iter()
                .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
                .collect()
        }
        let entrada = |tag: u16, ty: u16, count: u32, v: [u8; 4]| {
            let mut e = tag.to_le_bytes().to_vec();
            e.extend(ty.to_le_bytes());
            e.extend(count.to_le_bytes());
            e.extend(v);
            e
        };
        let refer = |c: u8| [c, 0, 0, 0];
        // IFD0 en 8 (18 bytes) -> IFD GPS en 26 (54 bytes) -> datos en 80.
        let mut tiff = b"II*\0".to_vec();
        tiff.extend(8u32.to_le_bytes());
        tiff.extend(1u16.to_le_bytes());
        tiff.extend(entrada(0x8825, 4, 1, 26u32.to_le_bytes()));
        tiff.extend(0u32.to_le_bytes());
        tiff.extend(4u16.to_le_bytes());
        tiff.extend(entrada(1, 2, 2, refer(if lat < 0.0 { b'S' } else { b'N' })));
        tiff.extend(entrada(2, 5, 3, 80u32.to_le_bytes()));
        tiff.extend(entrada(3, 2, 2, refer(if lon < 0.0 { b'W' } else { b'E' })));
        tiff.extend(entrada(4, 5, 3, 104u32.to_le_bytes()));
        tiff.extend(0u32.to_le_bytes());
        tiff.extend(dms(lat));
        tiff.extend(dms(lon));
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(tiff);
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(((app1.len() + 2) as u16).to_be_bytes());
        out.extend(app1);
        out.extend([0xFF, 0xD9]);
        out
    }

    struct Bib {
        _dir: tempfile::TempDir,
        lib: Library,
        root: PathBuf,
    }

    impl Bib {
        fn nueva() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let lib = Library::create(dir.path()).unwrap();
            Bib {
                root: dir.path().to_path_buf(),
                _dir: dir,
                lib,
            }
        }

        /// Añade una foto con ese contenido y, opcionalmente, coordenadas de
        /// Takeout; la deja indexada en la búsqueda.
        fn foto(&self, nombre: &str, bytes: &[u8], takeout: Option<(f64, f64)>) -> i64 {
            let rel = format!("{ORIGINALS_DIR}/{nombre}");
            fs::write(self.root.join(&rel), bytes).unwrap();
            self.lib
                .conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at,
                                         latitude, longitude)
                     VALUES (?1, 1, 1, 1, ?2, ?3)",
                    params![rel, takeout.map(|c| c.0), takeout.map(|c| c.1)],
                )
                .unwrap();
            let id = self.lib.conn.last_insert_rowid();
            self.lib
                .conn
                .execute(
                    "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
                    params![id, rel],
                )
                .unwrap();
            id
        }

        fn procesar(&mut self) -> JobRun {
            self.lib
                .run_place_jobs(&AtomicBool::new(false), |_| {})
                .unwrap()
        }

        fn lugar(&self, id: i64) -> Option<(String, String, String)> {
            self.lib
                .conn
                .query_row(
                    "SELECT pl.name, pl.region, pl.country FROM photos p
                       JOIN places pl ON pl.id = p.place_id WHERE p.id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .unwrap()
        }

        fn coords(&self, id: i64) -> (Option<f64>, Option<f64>) {
            self.lib
                .conn
                .query_row(
                    "SELECT latitude, longitude FROM photos WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap()
        }

        fn busca(&self, q: &str) -> Vec<i64> {
            let mut stmt = self
                .lib
                .conn
                .prepare(
                    "SELECT rowid FROM photo_search WHERE photo_search MATCH ?1 ORDER BY rowid",
                )
                .unwrap();
            stmt.query_map([q], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }

        fn pendientes(&self) -> u64 {
            let s = self.lib.job_status(JobStep::Place).unwrap();
            s.pending + s.failed
        }
    }

    const OVIEDO: (f64, f64) = (43.3614, -5.8494);

    #[test]
    fn el_gps_del_exif_da_coordenadas_lugar_y_busqueda() {
        let mut b = Bib::nueva();
        let id = b.foto("a.jpg", &jpeg_con_gps(OVIEDO.0, OVIEDO.1), None);
        let run = b.procesar();
        assert_eq!((run.done, run.failed, run.stop), (1, 0, JobStop::Finished));
        assert_eq!(
            b.lugar(id),
            Some(("Oviedo".into(), "Asturias".into(), "España".into()))
        );
        let (lat, lon) = b.coords(id);
        assert!((lat.unwrap() - OVIEDO.0).abs() < 1e-3);
        assert!((lon.unwrap() - OVIEDO.1).abs() < 1e-3);
        assert_eq!(b.busca("asturias"), vec![id]);
        assert_eq!(b.busca("espana"), vec![id]);
        assert_eq!(b.busca("oviedo"), vec![id]);
        assert_eq!(b.pendientes(), 0);
    }

    #[test]
    fn las_coordenadas_de_takeout_no_se_pisan() {
        let mut b = Bib::nueva();
        // El archivo dice Oviedo; Takeout, París.
        let id = b.foto(
            "a.jpg",
            &jpeg_con_gps(OVIEDO.0, OVIEDO.1),
            Some((48.8566, 2.3522)),
        );
        b.procesar();
        assert_eq!(b.coords(id), (Some(48.8566), Some(2.3522)));
        let (nombre, _, pais) = b.lugar(id).unwrap();
        assert_ne!(nombre, "Oviedo");
        assert_eq!(pais, "Francia");
    }

    #[test]
    fn sin_gps_termina_bien_sin_lugar() {
        let mut b = Bib::nueva();
        let id = b.foto("a.jpg", &[0xFF, 0xD8, 0xFF, 0xD9], None);
        let run = b.procesar();
        assert_eq!((run.done, run.failed), (1, 0));
        assert_eq!(b.lugar(id), None);
        assert_eq!(b.coords(id), (None, None));
        assert_eq!(b.pendientes(), 0);
    }

    #[test]
    fn dos_fotos_de_una_ciudad_comparten_lugar() {
        let mut b = Bib::nueva();
        let a = b.foto("a.jpg", &jpeg_con_gps(43.3614, -5.8494), None);
        let c = b.foto("b.jpg", &jpeg_con_gps(43.3650, -5.8400), None);
        b.procesar();
        let n: i64 = b
            .lib
            .conn
            .query_row("SELECT count(*) FROM places", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(b.lugar(a), b.lugar(c));
        assert!(b.lugar(a).is_some());
    }

    #[test]
    fn mar_abierto_conserva_coordenadas_sin_lugar() {
        let mut b = Bib::nueva();
        let id = b.foto("a.jpg", &jpeg_con_gps(-40.0, -30.0), None);
        b.procesar();
        assert_eq!(b.lugar(id), None);
        assert_eq!(b.coords(id), (Some(-40.0), Some(-30.0)));
        assert_eq!(b.pendientes(), 0);
        assert!(b.busca("oviedo").is_empty());
    }

    #[test]
    fn las_coordenadas_guardadas_valen_aunque_el_archivo_no_se_lea() {
        let mut b = Bib::nueva();
        let id = b.foto("a.jpg", b"no es una imagen", Some(OVIEDO));
        let run = b.procesar();
        assert_eq!((run.done, run.failed), (1, 0));
        assert!(b.lugar(id).is_some());
    }

    #[test]
    fn archivo_ausente_sin_coordenadas_falla_y_cuenta_intento() {
        let mut b = Bib::nueva();
        let id = b.foto("a.jpg", b"x", None);
        fs::remove_file(b.root.join(ORIGINALS_DIR).join("a.jpg")).unwrap();
        let run = b.procesar();
        assert_eq!((run.done, run.failed, run.stop), (0, 1, JobStop::Finished));
        let intentos: i64 = b
            .lib
            .conn
            .query_row(
                "SELECT attempts FROM photo_jobs WHERE photo_id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(intentos, 1);
    }

    #[test]
    fn el_video_con_ubicacion_tiene_lugar() {
        let mut b = Bib::nueva();
        let bytes = fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/video-camara.mov"
        ))
        .unwrap();
        let id = b.foto("v.mov", &bytes, None);
        b.procesar();
        let (lat, _) = b.coords(id);
        assert!((lat.unwrap() - 43.1953).abs() < 1e-4);
        assert_eq!(b.lugar(id).unwrap().2, "España");
    }

    #[test]
    fn los_originales_no_cambian() {
        let mut b = Bib::nueva();
        b.foto("a.jpg", &jpeg_con_gps(OVIEDO.0, OVIEDO.1), None);
        b.foto("b.jpg", &[0xFF, 0xD8, 0xFF, 0xD9], None);
        let leer = |root: &Path| {
            let mut v: Vec<_> = fs::read_dir(root.join(ORIGINALS_DIR))
                .unwrap()
                .map(|e| {
                    let p = e.unwrap().path();
                    (
                        p.clone(),
                        fs::read(&p).unwrap(),
                        fs::metadata(&p).unwrap().modified().unwrap(),
                    )
                })
                .collect();
            v.sort();
            v
        };
        let antes = leer(&b.root);
        b.procesar();
        assert_eq!(antes, leer(&b.root));
    }
}
