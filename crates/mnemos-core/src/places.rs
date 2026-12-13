//! Lugar de cada foto (spec 026).
//!
//! Paso `'lugar'` de la cola de trabajos: completa las coordenadas de la foto
//! con las del archivo (EXIF o contenedor de vídeo) si faltan, busca la ciudad
//! más cercana de la lista que lleva la app ([`crate::geodata`]) y la guarda en
//! `places`. También rehace la columna `place` del índice de búsqueda.
//! Solo se leen los originales.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::Result;
use crate::geodata;
use crate::jobs::{self, JobProgress, JobRun, JobStep};
use crate::library::Library;
use crate::timeline::DATE;

/// Un lugar guardado en la biblioteca.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    pub id: i64,
    pub name: String,
    /// División administrativa; vacía si no hay.
    pub region: String,
    pub country_code: String,
    /// Nombre del país en español.
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Una tarjeta de la fila «Lugares»: un lugar con alguna foto visible. Se
/// abre con `View::Place(place.id)`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlaceCard {
    pub place: Place,
    /// Fotos visibles (sin archivadas ni Papelera); una pila cuenta una.
    pub photos: u64,
    /// La favorita más reciente del lugar o, si no hay, la más reciente.
    pub cover: i64,
    pub cover_edit_version: Option<u32>,
    /// Duración de la portada si es un vídeo.
    pub cover_duration_ms: Option<u64>,
}

const PLACE_COLUMNS: &str = "id, name, region, country_code, country, latitude, longitude";

fn place_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Place> {
    Ok(Place {
        id: r.get(0)?,
        name: r.get(1)?,
        region: r.get(2)?,
        country_code: r.get(3)?,
        country: r.get(4)?,
        latitude: r.get(5)?,
        longitude: r.get(6)?,
    })
}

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
            // pero no trae GPS, la foto simplemente no tiene lugar. Solo un
            // archivo normal: un FIFO dejaría el paso esperando.
            mnemos_imaging::open_regular(path)?;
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
    /// Lugares con alguna foto visible, de más a menos fotos y luego por
    /// nombre. Las fotos son las de [`crate::timeline::View::Place`].
    pub fn places(&self) -> Result<Vec<PlaceCard>> {
        // Una sola pasada: cada pila cuenta por su portada (la regla de
        // [`crate::timeline::View::Place`]) y, de entre esas tarjetas, la portada del lugar es
        // la favorita más reciente o la más reciente.
        let mut stmt = self.conn.prepare(&format!(
            "WITH vis AS (
                 SELECT DISTINCT p.place_id, coalesce(s.cover_id, p.id) AS rep
                   FROM photos p LEFT JOIN stacks s ON s.id = p.stack_id
                  WHERE p.place_id IS NOT NULL
                    AND p.archived_at IS NULL AND p.trashed_at IS NULL
             ), ranked AS (
                 SELECT v.place_id, ph.id, ph.edit_version, ph.duration_ms,
                        count(*) OVER (PARTITION BY v.place_id) AS n,
                        row_number() OVER (PARTITION BY v.place_id
                            ORDER BY ph.favorite DESC, ph.{DATE} DESC, ph.id DESC) AS rn
                   FROM vis v JOIN photos ph ON ph.id = v.rep
             )
             SELECT pl.id, pl.name, pl.region, pl.country_code, pl.country,
                    pl.latitude, pl.longitude,
                    r.n, r.id, r.edit_version, r.duration_ms
               FROM ranked r JOIN places pl ON pl.id = r.place_id
              WHERE r.rn = 1
              ORDER BY r.n DESC, pl.name COLLATE NOCASE, pl.region, pl.country_code"
        ))?;
        let cards = stmt.query_map([], |r| {
            Ok(PlaceCard {
                place: place_from_row(r)?,
                photos: r.get(7)?,
                cover: r.get(8)?,
                cover_edit_version: r.get(9)?,
                cover_duration_ms: r.get(10)?,
            })
        })?;
        Ok(cards.collect::<rusqlite::Result<_>>()?)
    }

    /// El lugar de una foto, si lo tiene.
    pub fn photo_place(&self, id: i64) -> Result<Option<Place>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {PLACE_COLUMNS} FROM places
                      WHERE id = (SELECT place_id FROM photos WHERE id = ?1)"
                ),
                [id],
                place_from_row,
            )
            .optional()?)
    }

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
    use crate::timeline::View;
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

    // --- Vista, tarjetas y lugar de una foto ---

    fn lugar_nuevo(b: &Bib, nombre: &str) -> i64 {
        b.lib
            .conn
            .execute(
                "INSERT INTO places (name, region, country_code, country, latitude, longitude)
                 VALUES (?1, 'Asturias', 'ES', 'España', 43.0, -5.0)",
                [nombre],
            )
            .unwrap();
        b.lib.conn.last_insert_rowid()
    }

    /// Foto con lugar y fecha de captura `taken`.
    fn foto_en(b: &Bib, nombre: &str, lugar: i64, taken: i64) -> i64 {
        let id = b.foto(nombre, b"x", None);
        b.lib
            .conn
            .execute(
                "UPDATE photos SET place_id = ?2, taken_at = ?3 WHERE id = ?1",
                params![id, lugar, taken],
            )
            .unwrap();
        id
    }

    fn ids_vista(b: &Bib, lugar: i64) -> Vec<i64> {
        b.lib
            .view_page(View::Place(lugar), None, 100)
            .unwrap()
            .photos
            .into_iter()
            .map(|p| p.id)
            .collect()
    }

    fn marcar(b: &Bib, id: i64, columna: &str) {
        b.lib
            .conn
            .execute(
                &format!("UPDATE photos SET {columna} = 1 WHERE id = ?1"),
                [id],
            )
            .unwrap();
    }

    #[test]
    fn la_vista_del_lugar_no_enseña_archivadas_ni_papelera() {
        let b = Bib::nueva();
        let p = lugar_nuevo(&b, "Oviedo");
        let otro = lugar_nuevo(&b, "Gijón");
        let a = foto_en(&b, "a.jpg", p, 1000);
        let c = foto_en(&b, "c.jpg", p, 3000);
        let arch = foto_en(&b, "arch.jpg", p, 2000);
        let pap = foto_en(&b, "pap.jpg", p, 2500);
        foto_en(&b, "otra.jpg", otro, 4000);
        marcar(&b, arch, "archived_at");
        marcar(&b, pap, "trashed_at");
        assert_eq!(ids_vista(&b, p), [c, a]);
        let meses = b.lib.view_months(View::Place(p)).unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 2);
        assert_eq!(
            serde_json::to_string(&View::Place(7)).unwrap(),
            r#"{"lugar":7}"#
        );
    }

    #[test]
    fn una_pila_cuenta_una_en_el_lugar() {
        let mut b = Bib::nueva();
        let p = lugar_nuevo(&b, "Oviedo");
        let a = foto_en(&b, "a.jpg", p, 1000);
        let c = foto_en(&b, "b.jpg", p, 2000);
        let suelta = foto_en(&b, "c.jpg", p, 3000);
        b.lib.stack_photos(&[a, c]).unwrap();
        assert_eq!(ids_vista(&b, p).len(), 2);
        let tarjetas = b.lib.places().unwrap();
        assert_eq!(tarjetas[0].photos, 2);
        assert!(ids_vista(&b, p).contains(&suelta));
    }

    #[test]
    fn la_portada_es_la_favorita_mas_reciente_o_la_mas_reciente() {
        let b = Bib::nueva();
        let p = lugar_nuevo(&b, "Oviedo");
        let vieja = foto_en(&b, "a.jpg", p, 1000);
        let fav = foto_en(&b, "b.jpg", p, 2000);
        let nueva = foto_en(&b, "c.jpg", p, 3000);
        assert_eq!(b.lib.places().unwrap()[0].cover, nueva);
        marcar(&b, vieja, "favorite");
        assert_eq!(b.lib.places().unwrap()[0].cover, vieja);
        marcar(&b, fav, "favorite");
        assert_eq!(b.lib.places().unwrap()[0].cover, fav);
    }

    #[test]
    fn los_lugares_van_de_mas_a_menos_fotos_y_luego_por_nombre() {
        let b = Bib::nueva();
        let uno = lugar_nuevo(&b, "Zamora");
        let dos = lugar_nuevo(&b, "Avilés");
        let tres = lugar_nuevo(&b, "Boal");
        let vacio = lugar_nuevo(&b, "Sin fotos");
        let solo_archivada = lugar_nuevo(&b, "Archivada");
        foto_en(&b, "1.jpg", uno, 1);
        foto_en(&b, "2.jpg", dos, 1);
        foto_en(&b, "3.jpg", tres, 1);
        foto_en(&b, "4.jpg", tres, 2);
        let arch = foto_en(&b, "5.jpg", solo_archivada, 1);
        marcar(&b, arch, "archived_at");
        let nombres: Vec<_> = b
            .lib
            .places()
            .unwrap()
            .into_iter()
            .map(|c| (c.place.name, c.photos))
            .collect();
        assert_eq!(
            nombres,
            [
                ("Boal".into(), 2),
                ("Avilés".into(), 1),
                ("Zamora".into(), 1)
            ]
        );
        assert!(!nombres.iter().any(|(n, _)| n == "Sin fotos") && vacio > 0);
    }

    #[test]
    fn explorar_trae_los_12_primeros_y_el_total() {
        let b = Bib::nueva();
        for i in 0..15 {
            let p = lugar_nuevo(&b, &format!("Ciudad {i:02}"));
            for j in 0..=i {
                foto_en(&b, &format!("{i}-{j}.jpg"), p, 1000 + j);
            }
        }
        let e = b.lib.explore(2_000_000_000).unwrap();
        assert_eq!(e.places_total, 15);
        assert_eq!(e.places.len(), crate::explore::EXPLORE_PLACES);
        assert_eq!(e.places[0].place.name, "Ciudad 14");
        assert_eq!(e.places[0].photos, 15);
        assert_eq!(e.places[11].place.name, "Ciudad 03");
    }

    #[test]
    fn el_lugar_de_una_foto() {
        let b = Bib::nueva();
        let p = lugar_nuevo(&b, "Oviedo");
        let con = foto_en(&b, "a.jpg", p, 1);
        let sin = b.foto("b.jpg", b"x", None);
        let lugar = b.lib.photo_place(con).unwrap().unwrap();
        assert_eq!((lugar.id, lugar.name.as_str()), (p, "Oviedo"));
        assert_eq!(lugar.country_code, "ES");
        assert_eq!(b.lib.photo_place(sin).unwrap(), None);
        assert_eq!(b.lib.photo_place(999).unwrap(), None);
    }

    /// Un original cambiado por un FIFO tras indexarlo no deja el paso del
    /// lugar esperando: cuenta como un fallo.
    #[cfg(unix)]
    #[test]
    fn un_original_cambiado_por_un_fifo_no_bloquea_el_lugar() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let fifo = dir.path().join(ORIGINALS_DIR).join("a.jpg");
        fs::create_dir_all(fifo.parent().unwrap()).unwrap();
        if mkfifo(&fifo).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        assert!(sin_bloquearse(
            move || place_job(&lib.conn, 1, &fifo).is_err()
        ));
    }
}
