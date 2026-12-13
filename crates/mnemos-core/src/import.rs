//! Importación: copia fotos de una carpeta externa a `Originales/AAAA/MM/`.
//!
//! El origen nunca se modifica. Cada copia se verifica con su huella antes de
//! entrar en `Originales/`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use rusqlite::{Connection, params};
use serde::Serialize;
use walkdir::WalkDir;

use crate::error::{Error, Result};
use crate::files::{hash_file, is_hidden, unix_secs, year_month};
use crate::index::{FileError, MediaProps, NewPhoto, hash_exists, insert_photo, is_media};
use crate::library::{DATA_DIR, Library, ORIGINALS_DIR, TMP_DIR};
use crate::metadata::{self, FileMeta};
use crate::paths::RelPath;
use crate::taken::{Taken, improve_taken};
use crate::takeout::{self, Sidecars};

/// Resultado de una importación.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    /// Fotos y vídeos copiados.
    pub copied: u64,
    /// De los copiados, cuántos son vídeos (spec 019).
    pub videos: u64,
    /// Fotos cuyo contenido ya estaba en la biblioteca o repetido en el origen.
    pub duplicates: u64,
    /// Fotos que ya estaban en la biblioteca, pero solo en la Papelera (spec
    /// 015): no entran otra vez. No cuentan en `duplicates`.
    pub in_trash: u64,
    /// Fotos con un clip incrustado entre lo copiado (spec 025).
    pub movimiento: u64,
    /// Live Photos emparejadas tras copiar (spec 025).
    pub live_photos: u64,
    pub errors: Vec<FileError>,
    /// Si se paró a petición del usuario. Lo ya copiado se conserva.
    pub cancelled: bool,
}

/// Avance de una importación: cuántas imágenes hay en total y cuántas ya se
/// han tratado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progreso {
    pub total: u64,
    pub procesadas: u64,
}

enum Outcome {
    /// Copiado; `true` si es un vídeo.
    Copied(bool),
    Duplicate,
    InTrash,
}

impl Library {
    /// Copia las imágenes de `source` (y sus subcarpetas) a la biblioteca.
    pub fn import_from(&mut self, source: &Path) -> Result<ImportReport> {
        self.import_from_with(source, &AtomicBool::new(false), |_, _| {})
    }

    /// Como `import_from`, pero informa tras cada archivo y se para si `cancelar`
    /// se activa. Cada archivo se confirma por separado, así que una parada o un
    /// corte deja la biblioteca coherente con lo ya copiado.
    pub fn import_from_with(
        &mut self,
        source: &Path,
        cancelar: &AtomicBool,
        mut progreso: impl FnMut(Progreso, &ImportReport),
    ) -> Result<ImportReport> {
        let source = source
            .canonicalize()
            .map_err(|err| Error::SourceUnreadable {
                path: source.to_owned(),
                source: err,
            })?;
        let root = self.root.canonicalize()?;
        // Solo `Originales/` y `.mnemos/` son de la biblioteca. Lo demás que
        // haya en su carpeta (en el disco portátil, la biblioteca puede ser
        // la raíz y tener al lado el Takeout) se puede importar.
        if gestionada(&source, &root) {
            return Err(Error::SourceInsideLibrary(source));
        }
        let tmp = self.root.join(DATA_DIR).join(TMP_DIR);
        fs::create_dir_all(&tmp)?;

        let mut report = ImportReport::default();
        let archivos = candidatos(&source, &root, &mut report);
        // La importación se anota desde el principio (spec 028): solo su
        // nombre, nunca la ruta completa del origen (regla 2).
        self.conn.execute(
            "INSERT INTO imports (source_name, started_at) VALUES (?1, ?2)",
            params![source_name(&source), unix_secs(SystemTime::now())],
        )?;
        let origen = Origen {
            source: &source,
            import_id: self.conn.last_insert_rowid(),
        };
        let total = archivos.len() as u64;
        let mut imported = HashSet::new();
        let mut sidecars = Sidecars::default();
        let mut takeout_applied = HashSet::new();
        for (i, archivo) in archivos.iter().enumerate() {
            if cancelar.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            let seen = Seen {
                imported: &mut imported,
                sidecars: &mut sidecars,
                takeout_applied: &mut takeout_applied,
            };
            match import_file(&self.conn, &self.root, &tmp, archivo, seen, &origen) {
                Ok(Outcome::Copied(video)) => {
                    report.copied += 1;
                    report.videos += u64::from(video);
                }
                Ok(Outcome::Duplicate) => report.duplicates += 1,
                Ok(Outcome::InTrash) => report.in_trash += 1,
                Err(err) => report.errors.push(FileError::new(archivo, err)),
            }
            progreso(
                Progreso {
                    total,
                    procesadas: i as u64 + 1,
                },
                &report,
            );
        }
        // También si se ha cancelado. Una importación que no copió nada no
        // deja rastro: sin fotos, no saldría en Origen.
        if report.copied == 0 {
            self.conn
                .execute("DELETE FROM imports WHERE id = ?1", [origen.import_id])?;
        } else {
            self.conn.execute(
                "UPDATE imports SET copied = ?2 WHERE id = ?1",
                params![origen.import_id, report.copied as i64],
            )?;
        }
        // Fotos con movimiento y Live Photos (spec 025), antes de las pilas
        // para que el vídeo de una Live Photo no cuente como vídeo suelto.
        let live = self.live_pending()?;
        report.movimiento = live.incrustadas as u64;
        report.live_photos = live.emparejadas as u64;
        // Lo copiado se apila solo, si toca (spec 023).
        self.auto_stack_pending()?;
        Ok(report)
    }
}

/// Nombre de la importación: el último componente de la carpeta elegida, o
/// «Disco» si no lo tiene (la raíz de un disco).
fn source_name(source: &Path) -> String {
    source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Disco".to_owned())
}

/// La importación en curso y la carpeta elegida (ya canonicalizada).
struct Origen<'a> {
    source: &'a Path,
    import_id: i64,
}

impl Origen<'_> {
    /// Carpeta de `src` relativa a la carpeta elegida, con '/' ('' si está en
    /// ella misma).
    fn folder_of(&self, src: &Path) -> String {
        let parent = src.parent().unwrap_or(self.source);
        let rel = parent.strip_prefix(self.source).unwrap_or(Path::new(""));
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Fila de `source_folders` de la carpeta de `src`, creada si hace falta.
    fn folder_id(&self, conn: &Connection, src: &Path) -> Result<i64> {
        let path = self.folder_of(src);
        conn.execute(
            "INSERT OR IGNORE INTO source_folders (import_id, path) VALUES (?1, ?2)",
            params![self.import_id, path],
        )?;
        Ok(conn.query_row(
            "SELECT id FROM source_folders WHERE import_id = ?1 AND path = ?2",
            params![self.import_id, path],
            |r| r.get(0),
        )?)
    }
}

/// Indica si `path` está en una parte que lleva la biblioteca de `root`:
/// `Originales/` o `.mnemos/`. Las dos rutas ya vienen canonizadas.
fn gestionada(path: &Path, root: &Path) -> bool {
    path.starts_with(root.join(ORIGINALS_DIR)) || path.starts_with(root.join(DATA_DIR))
}

/// Imágenes de `source` que pueden importarse. Los errores al recorrer se
/// anotan en `report`. Si la biblioteca está dentro del origen (o es el
/// origen), no se recorren sus `Originales/` ni su `.mnemos/`.
fn candidatos(source: &Path, root: &Path, report: &mut ImportReport) -> Vec<PathBuf> {
    let walker = WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_hidden(e) && !gestionada(e.path(), root));
    let mut archivos = Vec::new();
    for entry in walker {
        match entry {
            Ok(entry) if entry.file_type().is_file() && is_media(entry.path()) => {
                archivos.push(entry.into_path());
            }
            Ok(_) => {}
            Err(err) => {
                let path = err.path().unwrap_or(source).to_owned();
                report.errors.push(FileError::new(&path, err));
            }
        }
    }
    archivos
}

/// Lo que la importación recuerda entre un archivo y el siguiente.
struct Seen<'a> {
    /// Huellas copiadas en esta importación.
    imported: &'a mut HashSet<String>,
    sidecars: &'a mut Sidecars,
    /// Huellas a las que se aplicó el `.json` de Takeout en esta
    /// importación: sus otras copias (la del álbum) aún pueden añadir álbum.
    takeout_applied: &'a mut HashSet<String>,
}

/// Todas las fotos con esta huella están en la Papelera (spec 015).
fn only_in_trash(conn: &Connection, hash: &str) -> Result<bool> {
    let outside: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM photos WHERE content_hash = ?1 AND trashed_at IS NULL)",
        [hash],
        |r| r.get(0),
    )?;
    Ok(!outside)
}

fn import_file(
    conn: &Connection,
    root: &Path,
    tmp: &Path,
    src: &Path,
    seen: Seen,
    origen: &Origen,
) -> Result<Outcome> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::NonUtf8Path(src.to_owned()))?;
    let meta = fs::metadata(src)?;
    let modified = meta.modified()?;
    let hash = hash_file(src)?;
    let takeout_meta = seen.sidecars.photo(src);
    let album = seen.sidecars.album(src);
    let taken = Taken::of_import(src, takeout_meta.as_ref().and_then(|m| m.taken_at));
    if seen.imported.contains(&hash) || hash_exists(conn, &hash)? {
        // Otra copia puede traer una fecha mejor y metadatos: el .json de
        // Takeout que no había cuando se importó, o la copia de un álbum.
        let tx = conn.unchecked_transaction()?;
        improve_taken(&tx, &hash, &taken)?;
        let fresh = seen.takeout_applied.contains(&hash);
        if takeout::apply(&tx, &hash, takeout_meta.as_ref(), album.as_deref(), fresh)? {
            seen.takeout_applied.insert(hash.clone());
        }
        tx.commit()?;
        if !seen.imported.contains(&hash) && only_in_trash(conn, &hash)? {
            return Ok(Outcome::InTrash);
        }
        return Ok(Outcome::Duplicate);
    }

    let part = tmp.join(format!("{hash}.part"));
    if let Err(err) = copy_verified(src, &part, &hash, modified) {
        let _ = fs::remove_file(&part);
        return Err(err);
    }

    let (year, month) = taken
        .year_month()
        .unwrap_or_else(|| year_month(unix_secs(modified)));
    let dir = root
        .join(ORIGINALS_DIR)
        .join(format!("{year:04}"))
        .join(format!("{month:02}"));
    let dest = fs::create_dir_all(&dir)
        .map_err(Error::from)
        .and_then(|()| free_name(&dir, name))
        .and_then(|dest| Ok(fs::rename(&part, &dest).map(|()| dest)?));
    let dest = match dest {
        Ok(dest) => dest,
        Err(err) => {
            let _ = fs::remove_file(&part);
            return Err(err);
        }
    };

    let rel = RelPath::from_absolute(root, &dest)?;
    // La foto y su entrada en el índice de búsqueda se guardan juntas.
    let tx = conn.unchecked_transaction()?;
    let props = MediaProps::of_file(&dest);
    let photo = NewPhoto {
        size: meta.len() as i64,
        modified: unix_secs(modified),
        hash: &hash,
        props,
        taken,
    };
    let id = insert_photo(&tx, &rel, &photo)?;
    // Carpeta de origen (spec 028), en la misma transacción que la foto.
    let source_folder = origen.folder_id(&tx, src)?;
    tx.execute(
        "UPDATE photos SET source_folder_id = ?2 WHERE id = ?1",
        params![id, source_folder],
    )?;
    if takeout::apply(&tx, &hash, takeout_meta.as_ref(), album.as_deref(), false)? {
        seen.takeout_applied.insert(hash.clone());
    }
    // Después de Takeout: la descripción del XMP solo entra si Takeout no
    // trae ninguna. Un `.xmp` junto al archivo de origen gana al XMP
    // incrustado; no se copia a la biblioteca (spec 024).
    let mut file_meta = FileMeta::of_file(&dest);
    if let Some(sidecar) = metadata::sidecar_of(src) {
        file_meta = file_meta.with_sidecar(sidecar);
    }
    metadata::apply(&tx, id, &file_meta)?;
    tx.commit()?;
    seen.imported.insert(hash);
    Ok(Outcome::Copied(props.video))
}

/// Copia `src` en `dest`, conserva su fecha de modificación y comprueba que
/// la copia tiene la misma huella que el original.
fn copy_verified(
    src: &Path,
    dest: &Path,
    hash: &str,
    modified: std::time::SystemTime,
) -> Result<()> {
    let mut out = File::create(dest)?;
    // `src` salió de un recorrido que solo admite archivos normales, pero
    // pudo cambiar después: se vuelve a mirar al abrirlo.
    io::copy(&mut mnemos_imaging::open_regular(src)?, &mut out)?;
    out.set_modified(modified)?;
    out.sync_all()?;
    drop(out);
    if hash_file(dest)? != hash {
        return Err(Error::CopyMismatch(src.to_owned()));
    }
    Ok(())
}

/// Primer nombre libre en `dir`: `foto.jpg`, `foto (1).jpg`, `foto (2).jpg`…
pub(crate) fn free_name(dir: &Path, name: &str) -> Result<PathBuf> {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return Ok(candidate);
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, ext),
        _ => (name, ""),
    };
    Ok(numbered_name(dir, stem, ext))
}

/// Primer nombre libre en `dir` con número: `foto (1).jpg`, `foto (2).jpg`…
/// `ext` va sin punto; si está vacía, el nombre no lleva extensión.
pub(crate) fn numbered_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let dot = if ext.is_empty() { "" } else { "." };
    for i in 1.. {
        let candidate = dir.join(format!("{stem} ({i}){dot}{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("el rango 1.. no termina")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::tests::{set_mtime, write_png};

    // 2023-11-14 22:13:20 UTC
    const NOV_2023: u64 = 1_700_000_000;

    fn setup() -> (tempfile::TempDir, Library, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        fs::create_dir_all(&src).unwrap();
        (dir, lib, src)
    }

    #[test]
    fn copia_a_anio_y_mes_sin_tocar_el_origen() {
        let (dir, mut lib, src) = setup();
        let foto = src.join("viaje/IMG_0001.png");
        write_png(&foto, 4000, 3000, b"a");
        set_mtime(&foto, NOV_2023);
        let before = fs::read(&foto).unwrap();
        let before_mtime = fs::metadata(&foto).unwrap().modified().unwrap();

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.copied, 1);
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        // El origen queda intacto.
        assert_eq!(fs::read(&foto).unwrap(), before);
        assert_eq!(
            fs::metadata(&foto).unwrap().modified().unwrap(),
            before_mtime
        );

        // La copia está en su sitio, idéntica y con la misma fecha.
        let dest = dir
            .path()
            .join("Biblioteca/Originales/2023/11/IMG_0001.png");
        assert_eq!(fs::read(&dest).unwrap(), before);
        assert_eq!(
            fs::metadata(&dest).unwrap().modified().unwrap(),
            before_mtime
        );

        // Registrada y sin restos temporales.
        let (rel, w): (String, u32) = lib
            .connection()
            .query_row("SELECT rel_path, width FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(rel, "Originales/2023/11/IMG_0001.png");
        assert_eq!(w, 4000);
        let tmp = dir.path().join("Biblioteca/.mnemos/tmp");
        assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);

        // Indexar después no encuentra nada nuevo.
        let index = lib.index().unwrap();
        assert_eq!((index.added, index.unchanged), (0, 1));
    }

    #[test]
    fn importa_los_jpeg_con_extension_jfif() {
        let (dir, mut lib, src) = setup();
        let foto = src.join("descarga.jfif");
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(64, 48, image::Rgb([200, 120, 40]))
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        fs::write(&foto, &bytes).unwrap();
        set_mtime(&foto, NOV_2023);

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.copied, 1);
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        let dest = dir
            .path()
            .join("Biblioteca/Originales/2023/11/descarga.jfif");
        assert_eq!(fs::read(&dest).unwrap(), bytes);
        let (rel, w, h): (String, u32, u32) = lib
            .connection()
            .query_row("SELECT rel_path, width, height FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(rel, "Originales/2023/11/descarga.jfif");
        assert_eq!((w, h), (64, 48));
    }

    #[test]
    fn no_importa_duplicados() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("a.png"), 1, 1, b"igual");
        write_png(&src.join("copia/a-bis.png"), 1, 1, b"igual");

        let first = lib.import_from(&src).unwrap();
        assert_eq!((first.copied, first.duplicates), (1, 1));

        let second = lib.import_from(&src).unwrap();
        assert_eq!((second.copied, second.duplicates), (0, 2));
        assert_eq!(lib.info().unwrap().photos, 1);
    }

    #[test]
    fn no_sobrescribe_nombres_repetidos() {
        let (dir, mut lib, src) = setup();
        let a = src.join("uno/foto.png");
        let b = src.join("dos/foto.png");
        write_png(&a, 1, 1, b"a");
        write_png(&b, 1, 1, b"b");
        set_mtime(&a, NOV_2023);
        set_mtime(&b, NOV_2023);

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.copied, 2);
        let month = dir.path().join("Biblioteca/Originales/2023/11");
        assert!(month.join("foto.png").is_file());
        assert!(month.join("foto (1).png").is_file());
    }

    #[test]
    fn rechaza_importar_desde_la_propia_biblioteca() {
        let (dir, mut lib, _src) = setup();
        let inside = dir.path().join("Biblioteca/Originales");
        assert!(matches!(
            lib.import_from(&inside),
            Err(Error::SourceInsideLibrary(_))
        ));
    }

    #[test]
    fn importa_una_carpeta_junto_a_originales() {
        // En el disco portátil la biblioteca puede ser la raíz del disco, con
        // la carpeta del Takeout al lado de `Originales/`.
        let (dir, mut lib, _src) = setup();
        let takeout = dir.path().join("Biblioteca/Takeout/Google Fotos");
        write_png(&takeout.join("a.png"), 1, 1, b"a");
        set_mtime(&takeout.join("a.png"), NOV_2023);

        let report = lib.import_from(&takeout).unwrap();
        assert_eq!(report.copied, 1);
        assert!(
            dir.path()
                .join("Biblioteca/Originales/2023/11/a.png")
                .is_file()
        );
        assert!(takeout.join("a.png").is_file());
    }

    #[test]
    fn rechaza_importar_desde_los_datos_de_la_biblioteca() {
        let (dir, mut lib, _src) = setup();
        let datos = dir.path().join("Biblioteca/.mnemos");
        assert!(matches!(
            lib.import_from(&datos),
            Err(Error::SourceInsideLibrary(_))
        ));
    }

    #[test]
    fn importa_desde_la_raiz_de_la_biblioteca_sin_volver_a_copiar_originales() {
        let (dir, mut lib, _src) = setup();
        let raiz = dir.path().join("Biblioteca");
        write_png(&raiz.join("Originales/b.png"), 1, 1, b"b");
        write_png(&raiz.join("Takeout/a.png"), 1, 1, b"a");

        let report = lib.import_from(&raiz).unwrap();
        assert_eq!(report.copied, 1);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let n: i64 = lib
            .connection()
            .query_row("SELECT COUNT(*) FROM photos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn salta_la_biblioteca_si_esta_dentro_del_origen() {
        let (dir, mut lib, src) = setup();
        write_png(&src.join("a.png"), 1, 1, b"a");
        write_png(&dir.path().join("Biblioteca/Originales/b.png"), 1, 1, b"b");

        let report = lib.import_from(dir.path()).unwrap();
        assert_eq!(report.copied, 1);
    }

    #[test]
    fn informa_del_avance_y_se_para_al_cancelar() {
        let (dir, mut lib, src) = setup();
        write_png(&src.join("a.png"), 1, 1, b"a");
        write_png(&src.join("b.png"), 1, 1, b"b");
        write_png(&src.join("c.png"), 1, 1, b"c");
        let cancelar = AtomicBool::new(false);
        let mut avances = Vec::new();
        let report = lib
            .import_from_with(&src, &cancelar, |p, _| {
                avances.push(p);
                if p.procesadas == 1 {
                    cancelar.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();

        assert!(report.cancelled);
        assert_eq!(report.copied, 1);
        assert_eq!(avances.len(), 1);
        assert_eq!(avances[0].total, 3);
        // Lo ya copiado queda registrado y no quedan restos temporales.
        assert_eq!(lib.info().unwrap().photos, 1);
        let tmp = dir.path().join("Biblioteca/.mnemos/tmp");
        assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
    }

    #[test]
    fn lo_importado_se_puede_buscar() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("Cumpleaños/a.png"), 1, 1, b"a");
        write_png(&src.join("b.png"), 1, 1, b"b");
        lib.import_from(&src).unwrap();
        let (fotos, indexadas): (i64, i64) = lib
            .connection()
            .query_row(
                "SELECT (SELECT count(*) FROM photos), (SELECT count(*) FROM photo_search)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((fotos, indexadas), (2, 2));
    }

    #[test]
    fn nombres_libres() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            free_name(dir.path(), "a.jpg").unwrap(),
            dir.path().join("a.jpg")
        );
        fs::write(dir.path().join("a.jpg"), b"").unwrap();
        fs::write(dir.path().join("a (1).jpg"), b"").unwrap();
        assert_eq!(
            free_name(dir.path(), "a.jpg").unwrap(),
            dir.path().join("a (2).jpg")
        );
        fs::write(dir.path().join("sin"), b"").unwrap();
        assert_eq!(
            free_name(dir.path(), "sin").unwrap(),
            dir.path().join("sin (1)")
        );
    }

    const FIXTURE_EXIF: &[u8] = include_bytes!("../../../tests/fixtures/fecha-exif.jpg");

    /// Fecha de captura (en hora local) y fuente de cada foto, por ruta.
    fn fechas(lib: &Library) -> Vec<(String, Option<String>, String)> {
        let mut stmt = lib
            .connection()
            .prepare(
                "SELECT rel_path, strftime('%Y-%m-%d %H:%M:%S', taken_at, 'unixepoch', 'localtime'),
                        taken_source
                 FROM photos ORDER BY rel_path",
            )
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn takeout_json(path: &Path, secs: i64) {
        fs::write(
            path,
            format!(r#"{{"title":"x","photoTakenTime":{{"timestamp":"{secs}"}}}}"#),
        )
        .unwrap();
    }

    #[test]
    fn ordena_por_la_fecha_de_captura_y_no_por_la_de_modificacion() {
        let (_dir, mut lib, src) = setup();
        // EXIF: gana a todo lo demás, también al nombre y al .json.
        fs::write(src.join("IMG_20190512_143000.jpg"), FIXTURE_EXIF).unwrap();
        takeout_json(
            &src.join("IMG_20190512_143000.jpg.supplemental-metadata.json"),
            1_000_000_000,
        );
        // Nombre con hora: gana al .json.
        write_png(&src.join("Screenshot_2018-09-11-22-06-14.png"), 1, 1, b"a");
        takeout_json(
            &src.join("Screenshot_2018-09-11-22-06-14.png.supplemental-metadata.json"),
            1_000_000_000,
        );
        // .json de Takeout: gana a un nombre con solo el día.
        write_png(&src.join("IMG-20181215-WA0003.png"), 1, 1, b"b");
        takeout_json(
            &src.join("IMG-20181215-WA0003.png.supplemental-metadata.json"),
            NOV_2023 as i64,
        );
        // Solo el día en el nombre.
        write_png(&src.join("IMG-20170102-WA0001.png"), 1, 1, b"c");
        // Nada: se queda con la fecha de modificación.
        write_png(&src.join("unknown.png"), 1, 1, b"d");
        for f in fs::read_dir(&src).unwrap() {
            set_mtime(&f.unwrap().path(), 1_800_000_000); // 2027
        }

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.copied, 5, "{:?}", report.errors);

        let nov_2023 = lib
            .connection()
            .query_row(
                "SELECT strftime('%Y-%m-%d %H:%M:%S', ?1, 'unixepoch', 'localtime')",
                [NOV_2023],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        let fila = |rel: &str, fecha: Option<&str>, fuente: &str| {
            (rel.to_owned(), fecha.map(str::to_owned), fuente.to_owned())
        };
        assert_eq!(
            fechas(&lib),
            [
                fila(
                    "Originales/2015/06/IMG_20190512_143000.jpg",
                    Some("2015-06-01 10:20:30"),
                    "exif"
                ),
                fila(
                    "Originales/2017/01/IMG-20170102-WA0001.png",
                    Some("2017-01-02 00:00:00"),
                    "nombre_dia"
                ),
                fila(
                    "Originales/2018/09/Screenshot_2018-09-11-22-06-14.png",
                    Some("2018-09-11 22:06:14"),
                    "nombre"
                ),
                fila(
                    "Originales/2023/11/IMG-20181215-WA0003.png",
                    Some(&nov_2023),
                    "takeout"
                ),
                fila("Originales/2027/01/unknown.png", None, "ninguna"),
            ]
        );
    }

    #[test]
    fn reimportar_takeout_mejora_la_fecha_sin_copiar_otra_vez() {
        let (dir, mut lib, src) = setup();
        let foto = src.join("sin_fecha.png");
        write_png(&foto, 1, 1, b"a");
        set_mtime(&foto, 1_800_000_000);
        lib.import_from(&src).unwrap();
        let dest = dir
            .path()
            .join("Biblioteca/Originales/2027/01/sin_fecha.png");
        let before = fs::read(&dest).unwrap();

        // La misma foto, ahora con su .json y su copia editada en un álbum.
        let album = dir.path().join("Takeout/Album");
        fs::create_dir_all(&album).unwrap();
        fs::copy(&foto, album.join("sin_fecha.png")).unwrap();
        takeout_json(
            &album.join("sin_fecha.png.supplemental-metadata.json"),
            NOV_2023 as i64,
        );
        let report = lib.import_from(&dir.path().join("Takeout")).unwrap();
        assert_eq!((report.copied, report.duplicates), (0, 1));

        let (rel, _, fuente) = &fechas(&lib)[0];
        assert_eq!(
            (rel.as_str(), fuente.as_str()),
            ("Originales/2027/01/sin_fecha.png", "takeout")
        );
        // El original no se mueve ni se modifica.
        assert_eq!(fs::read(&dest).unwrap(), before);

        // Una fuente peor no estropea la que ya hay.
        fs::remove_file(album.join("sin_fecha.png.supplemental-metadata.json")).unwrap();
        lib.import_from(&dir.path().join("Takeout")).unwrap();
        assert_eq!(fechas(&lib)[0].2, "takeout");
    }

    #[test]
    fn reimportar_takeout_no_pisa_una_fecha_a_mano() {
        let (dir, mut lib, src) = setup();
        let foto = src.join("sin_fecha.png");
        write_png(&foto, 1, 1, b"a");
        lib.import_from(&src).unwrap();
        let id: i64 = lib
            .connection()
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        lib.set_manual_taken(id, "2001-01-01 12:00").unwrap();

        let album = dir.path().join("Takeout/Album");
        fs::create_dir_all(&album).unwrap();
        fs::copy(&foto, album.join("sin_fecha.png")).unwrap();
        takeout_json(
            &album.join("sin_fecha.png.supplemental-metadata.json"),
            NOV_2023 as i64,
        );
        lib.import_from(&dir.path().join("Takeout")).unwrap();

        let (_, fecha, fuente) = &fechas(&lib)[0];
        assert_eq!(
            (fecha.as_deref(), fuente.as_str()),
            (Some("2001-01-01 12:00:00"), "manual")
        );
        // La fecha del .json queda como la automática a la que volver.
        let reserva: (i64, String) = lib
            .connection()
            .query_row(
                "SELECT taken_auto_at, taken_auto_source FROM photos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(reserva, (NOV_2023 as i64, "takeout".to_owned()));
    }

    #[test]
    fn usa_el_json_del_original_en_las_copias_editadas() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("foto-editada.png"), 1, 1, b"a");
        takeout_json(
            &src.join("foto.png.supplemental-metadata.json"),
            NOV_2023 as i64,
        );
        lib.import_from(&src).unwrap();
        assert_eq!(fechas(&lib)[0].2, "takeout");
    }

    /// S-03: un `.json` de Takeout que es un FIFO no deja la importación
    /// esperando para siempre: la foto entra sin sus metadatos.
    #[cfg(unix)]
    #[test]
    fn un_json_que_es_un_fifo_no_bloquea_la_importacion() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("foto.png"), 1, 1, b"a");
        let fifo = src.join("foto.png.supplemental-metadata.json");
        if mkfifo(&fifo).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        let (copiadas, fechas) = sin_bloquearse(move || {
            let copiadas = lib.import_from(&src).unwrap().copied;
            (copiadas, fechas(&lib))
        });
        assert_eq!(copiadas, 1);
        assert_ne!(fechas[0].2, "takeout");
    }

    /// Metadatos de cada foto, por ruta: descripción, latitud, favorita,
    /// archivada y álbumes.
    type Metadatos = (
        String,
        Option<String>,
        Option<f64>,
        i64,
        bool,
        Option<String>,
    );

    fn metadatos(lib: &Library) -> Vec<Metadatos> {
        let mut stmt = lib
            .connection()
            .prepare(
                "SELECT p.rel_path, p.description, p.latitude, p.favorite,
                        p.archived_at IS NOT NULL,
                        (SELECT group_concat(a.name, '|') FROM album_photos ap
                         JOIN albums a ON a.id = ap.album_id WHERE ap.photo_id = p.id)
                 FROM photos p ORDER BY p.rel_path",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    const JSON_COMPLETO: &str = r#"{"title":"a.png","description":"Subida al Naranjo",
        "photoTakenTime":{"timestamp":"1700000000"},
        "geoData":{"latitude":43.2,"longitude":-4.8,"altitude":2519.0},
        "favorited":true,"archived":true}"#;

    const ALBUM_PICOS: &str = r#"{"title":"Picos de Europa","description":"",
        "access":"protected","date":{"timestamp":"1700000000"}}"#;

    /// Contenido de todos los archivos de una carpeta, para ver que no cambia.
    fn contenido(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = WalkDir::new(dir)
            .into_iter()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| (e.path().to_owned(), fs::read(e.path()).unwrap()))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn importa_descripcion_ubicacion_favorita_archivo_y_album() {
        let (dir, mut lib, _) = setup();
        let takeout = dir.path().join("Takeout");
        let anio = takeout.join("Fotos de 2023");
        let picos = takeout.join("Picos");
        // La misma foto en la carpeta del año y en la del álbum.
        for carpeta in [&anio, &picos] {
            write_png(&carpeta.join("a.png"), 1, 1, b"a");
            fs::write(
                carpeta.join("a.png.supplemental-metadata.json"),
                JSON_COMPLETO,
            )
            .unwrap();
        }
        write_png(&picos.join("b.png"), 1, 1, b"b");
        fs::write(picos.join("metadatos.json"), ALBUM_PICOS).unwrap();
        write_png(&takeout.join("sin_json.png"), 1, 1, b"c");
        let antes = contenido(&takeout);

        let report = lib.import_from(&takeout).unwrap();
        assert_eq!(
            (report.copied, report.duplicates),
            (3, 1),
            "{:?}",
            report.errors
        );
        assert_eq!(contenido(&takeout), antes);

        let fotos = metadatos(&lib);
        assert_eq!(fotos.len(), 3);
        let a = fotos.iter().find(|f| f.0.ends_with("/a.png")).unwrap();
        assert_eq!(
            (&a.1, a.2, a.3, a.4, &a.5),
            (
                &Some("Subida al Naranjo".to_owned()),
                Some(43.2),
                1,
                true,
                &Some("Picos de Europa".to_owned())
            )
        );
        let b = fotos.iter().find(|f| f.0.ends_with("/b.png")).unwrap();
        assert_eq!(
            (&b.1, b.3, b.4, &b.5),
            (&None, 0, false, &Some("Picos de Europa".to_owned()))
        );
        let c = fotos
            .iter()
            .find(|f| f.0.ends_with("/sin_json.png"))
            .unwrap();
        assert_eq!((&c.1, c.2, c.3, c.4, &c.5), (&None, None, 0, false, &None));

        let albumes: i64 = lib
            .connection()
            .query_row("SELECT count(*) FROM albums", [], |r| r.get(0))
            .unwrap();
        assert_eq!(albumes, 1);
    }

    #[test]
    fn reimportar_completa_los_metadatos_sin_deshacer_cambios_ni_duplicar() {
        let (dir, mut lib, _) = setup();
        let takeout = dir.path().join("Takeout");
        let anio = takeout.join("Fotos de 2023");
        // Primera importación: sin .json, como las 1401 fotos de la spec 004.
        write_png(&anio.join("a.png"), 1, 1, b"a");
        lib.import_from(&takeout).unwrap();
        assert_eq!(metadatos(&lib)[0].1, None);
        let original = dir.path().join("Biblioteca").join(&metadatos(&lib)[0].0);
        let bytes = fs::read(&original).unwrap();

        // Ahora con su .json y con la copia del álbum.
        fs::write(anio.join("a.png.supplemental-metadata.json"), JSON_COMPLETO).unwrap();
        let picos = takeout.join("Picos");
        write_png(&picos.join("a.png"), 1, 1, b"a");
        fs::write(picos.join("metadata.json"), ALBUM_PICOS).unwrap();
        let report = lib.import_from(&takeout).unwrap();
        assert_eq!((report.copied, report.duplicates), (0, 2));
        let a = &metadatos(&lib)[0];
        assert_eq!(
            (a.3, a.4, a.5.as_deref()),
            (1, true, Some("Picos de Europa"))
        );
        assert_eq!(fs::read(&original).unwrap(), bytes);

        // El usuario la quita de Favoritos y la desarchiva: reimportar no lo
        // deshace, ni repite el álbum ni la entrada.
        lib.connection()
            .execute("UPDATE photos SET favorite = 0, archived_at = NULL", [])
            .unwrap();
        lib.import_from(&takeout).unwrap();
        let a = &metadatos(&lib)[0];
        assert_eq!(
            (a.3, a.4, a.5.as_deref()),
            (0, false, Some("Picos de Europa"))
        );
        let (albumes, entradas): (i64, i64) = lib
            .connection()
            .query_row(
                "SELECT (SELECT count(*) FROM albums), (SELECT count(*) FROM album_photos)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((albumes, entradas), (1, 1));
    }

    #[test]
    fn reimportar_no_resucita_albumes_eliminados_ni_fotos_quitadas() {
        let (dir, mut lib, _) = setup();
        let takeout = dir.path().join("Takeout");
        let anio = takeout.join("Fotos de 2023");
        let picos = takeout.join("Picos");
        // Como en Takeout: cada foto en la carpeta del año y en la del álbum,
        // las dos con su .json.
        for carpeta in [&anio, &picos] {
            for (nombre, bytes) in [("a.png", b"a"), ("b.png", b"b")] {
                write_png(&carpeta.join(nombre), 1, 1, bytes);
                fs::write(
                    carpeta.join(format!("{nombre}.supplemental-metadata.json")),
                    JSON_COMPLETO,
                )
                .unwrap();
            }
        }
        fs::write(picos.join("metadata.json"), ALBUM_PICOS).unwrap();
        lib.import_from(&takeout).unwrap();
        let entradas = |lib: &Library| -> (i64, i64) {
            lib.connection()
                .query_row(
                    "SELECT (SELECT count(*) FROM albums), (SELECT count(*) FROM album_photos)",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap()
        };
        assert_eq!(entradas(&lib), (1, 2));

        // Quitar una foto del álbum: reimportar no la devuelve.
        let album: i64 = lib
            .connection()
            .query_row("SELECT id FROM albums", [], |r| r.get(0))
            .unwrap();
        let a: i64 = lib
            .connection()
            .query_row(
                "SELECT id FROM photos WHERE rel_path LIKE '%a.png'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        lib.remove_from_album(album, &[a]).unwrap();
        lib.import_from(&takeout).unwrap();
        assert_eq!(entradas(&lib), (1, 1));

        // Eliminar el álbum: reimportar no lo resucita.
        lib.delete_album(album).unwrap();
        lib.import_from(&takeout).unwrap();
        assert_eq!(entradas(&lib), (0, 0));

        // Una foto nueva del álbum sí lo crea otra vez.
        write_png(&picos.join("c.png"), 1, 1, b"c");
        fs::write(
            picos.join("c.png.supplemental-metadata.json"),
            JSON_COMPLETO,
        )
        .unwrap();
        lib.import_from(&takeout).unwrap();
        assert_eq!(entradas(&lib), (1, 1));
    }

    #[test]
    fn el_error_de_un_origen_inexistente_dice_su_ruta() {
        let (dir, mut lib, _) = setup();
        let falta = dir.path().join("no-existe");
        let err = lib.import_from(&falta).unwrap_err();
        assert!(matches!(err, Error::SourceUnreadable { .. }), "{err}");
        assert!(err.to_string().contains("no-existe"), "{err}");
    }

    const VIDEO_GIRADO: &[u8] = include_bytes!("../../../tests/fixtures/video-girado.mp4");

    #[test]
    fn importa_videos_con_su_fecha_giro_y_duracion() {
        let (dir, mut lib, src) = setup();
        write_png(&src.join("foto.png"), 4, 3, b"a");
        let video = src.join("VID_viaje.mp4");
        fs::write(&video, VIDEO_GIRADO).unwrap();
        for f in fs::read_dir(&src).unwrap() {
            set_mtime(&f.unwrap().path(), 1_800_000_000); // 2027
        }

        let report = lib.import_from(&src).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.copied, report.videos), (2, 1));
        // El origen no se toca y la copia es idéntica.
        assert_eq!(fs::read(&video).unwrap(), VIDEO_GIRADO);
        let dest = dir
            .path()
            .join("Biblioteca/Originales/2019/05/VID_viaje.mp4");
        assert_eq!(fs::read(&dest).unwrap(), VIDEO_GIRADO);

        let fila = lib
            .connection()
            .query_row(
                "SELECT media_kind, duration_ms, width, height, orientation, taken_source,
                        taken_at
                 FROM photos WHERE rel_path LIKE '%VID_viaje.mp4'",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, Option<u32>>(2)?,
                        r.get::<_, Option<u32>>(3)?,
                        r.get::<_, u16>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                },
            )
            .unwrap();
        // Sin girar en la base y con orientación 6: la cuadrícula lo pone en
        // vertical, como una foto de móvil.
        assert_eq!(
            fila,
            (
                "video".to_owned(),
                Some(1000),
                Some(32),
                Some(18),
                6,
                "video".to_owned(),
                1_557_671_400
            )
        );
        let foto: String = lib
            .connection()
            .query_row(
                "SELECT media_kind FROM photos WHERE rel_path LIKE '%foto.png'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(foto, "foto");

        // La cuadrícula lo enseña en vertical, con su duración.
        let page = lib.timeline_page(None, 10).unwrap();
        let v = page
            .photos
            .iter()
            .find(|p| p.media_kind == "video")
            .unwrap();
        assert_eq!(
            (v.width, v.height, v.duration_ms),
            (Some(18), Some(32), Some(1000))
        );

        // Las miniaturas de vídeo no van a la cola del núcleo (spec 019).
        let jobs = lib.pending_thumbnails().unwrap();
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0].rel_path.as_str().ends_with("foto.png"));
    }

    #[test]
    fn importa_los_mp_de_takeout_como_video_solo_si_llevan_ftyp() {
        let (dir, mut lib, src) = setup();
        let mp = src.join("PXL_20190512_143000.MP");
        fs::write(&mp, VIDEO_GIRADO).unwrap();
        fs::write(src.join("otro.MP"), b"no es un mp4").unwrap();

        let report = lib.import_from(&src).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.copied, report.videos), (1, 1));
        let dest = dir
            .path()
            .join("Biblioteca/Originales/2019/05/PXL_20190512_143000.MP");
        assert_eq!(fs::read(&dest).unwrap(), VIDEO_GIRADO);
        let (kind, duracion): (String, Option<i64>) = lib
            .connection()
            .query_row("SELECT media_kind, duration_ms FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((kind.as_str(), duracion), ("video", Some(1000)));
    }

    #[test]
    fn un_video_archivado_en_takeout_entra_archivado() {
        let (_dir, mut lib, src) = setup();
        let video = src.join("VID_20190512_143000.mp4");
        fs::write(&video, VIDEO_GIRADO).unwrap();
        fs::write(
            src.join("VID_20190512_143000.mp4.supplemental-metadata.json"),
            r#"{"title":"VID_20190512_143000.mp4","photoTakenTime":{"timestamp":"1557671400"},
                "favorited":true,"archived":true}"#,
        )
        .unwrap();

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.videos, 1, "{:?}", report.errors);
        let (favorita, archivada): (bool, bool) = lib
            .connection()
            .query_row(
                "SELECT favorite, archived_at IS NOT NULL FROM photos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(favorita && archivada);
    }

    #[test]
    fn un_video_sin_moov_entra_sin_duracion() {
        let (_dir, mut lib, src) = setup();
        fs::write(src.join("roto.mov"), b"no es un video").unwrap();
        fs::write(src.join("clip.webm"), b"tampoco").unwrap();
        set_mtime(&src.join("roto.mov"), NOV_2023);
        set_mtime(&src.join("clip.webm"), NOV_2023);

        let report = lib.import_from(&src).unwrap();
        assert_eq!(
            (report.copied, report.videos),
            (2, 2),
            "{:?}",
            report.errors
        );
        let filas: Vec<(String, Option<i64>, Option<u32>)> = lib
            .connection()
            .prepare("SELECT media_kind, duration_ms, width FROM photos")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(filas, vec![("video".to_owned(), None, None); 2]);
    }

    /// Importaciones anotadas: (id, nombre, copiadas).
    fn importaciones(lib: &Library) -> Vec<(i64, String, i64)> {
        let mut stmt = lib
            .connection()
            .prepare("SELECT id, source_name, copied FROM imports ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Carpeta de origen de cada foto por su nombre de archivo:
    /// (nombre, import_id, carpeta), ordenado por nombre.
    fn origenes(lib: &Library) -> Vec<(String, Option<i64>, Option<String>)> {
        let mut stmt = lib
            .connection()
            .prepare(
                "SELECT p.rel_path, s.import_id, s.path FROM photos p
                 LEFT JOIN source_folders s ON s.id = p.source_folder_id",
            )
            .unwrap();
        let mut filas: Vec<(String, Option<i64>, Option<String>)> = stmt
            .query_map([], |r| {
                let rel: String = r.get(0)?;
                let name = rel.rsplit('/').next().unwrap().to_owned();
                Ok((name, r.get(1)?, r.get(2)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        filas.sort();
        filas
    }

    fn id_de(lib: &Library, name: &str) -> i64 {
        lib.connection()
            .query_row(
                "SELECT id FROM photos WHERE rel_path LIKE '%/' || ?1",
                [name],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn anota_la_importacion_y_la_carpeta_de_origen_de_cada_foto() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("raiz.png"), 1, 1, b"r");
        write_png(&src.join("DCIM/100CANON/canon.png"), 1, 1, b"c");
        write_png(
            &src.join("Vacaciones de verano/Cádiz y Málaga/playa.png"),
            1,
            1,
            b"p",
        );
        write_png(
            &src.join("Vacaciones de verano/Cádiz y Málaga/otra.png"),
            1,
            1,
            b"o",
        );
        let antes = contenido(&src);
        let inicio = unix_secs(SystemTime::now());

        let report = lib.import_from(&src).unwrap();
        assert_eq!(report.copied, 4);

        // Una importación con el nombre de la carpeta elegida, nunca su ruta.
        let imports = importaciones(&lib);
        assert_eq!(imports.len(), 1);
        let (import_id, nombre, copiadas) = imports[0].clone();
        assert_eq!((nombre.as_str(), copiadas), ("Camara", 4));
        let started: i64 = lib
            .connection()
            .query_row("SELECT started_at FROM imports", [], |r| r.get(0))
            .unwrap();
        assert!(started >= inicio && started <= unix_secs(SystemTime::now()));

        // Las carpetas del origen, relativas a la elegida y con '/'.
        let mut stmt = lib
            .connection()
            .prepare("SELECT import_id, path FROM source_folders ORDER BY path")
            .unwrap();
        let carpetas: Vec<(i64, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            carpetas,
            vec![
                (import_id, String::new()),
                (import_id, "DCIM/100CANON".to_owned()),
                (import_id, "Vacaciones de verano/Cádiz y Málaga".to_owned()),
            ]
        );
        let viaje = Some("Vacaciones de verano/Cádiz y Málaga".to_owned());
        assert_eq!(
            origenes(&lib),
            vec![
                (
                    "canon.png".to_owned(),
                    Some(import_id),
                    Some("DCIM/100CANON".to_owned())
                ),
                ("otra.png".to_owned(), Some(import_id), viaje.clone()),
                ("playa.png".to_owned(), Some(import_id), viaje.clone()),
                ("raiz.png".to_owned(), Some(import_id), Some(String::new())),
            ]
        );

        // Ninguna ruta absoluta del origen en la base.
        let origen = src.canonicalize().unwrap().to_string_lossy().into_owned();
        let con_ruta: i64 = lib
            .connection()
            .query_row(
                "SELECT (SELECT count(*) FROM imports WHERE instr(source_name, ?1) > 0)
                      + (SELECT count(*) FROM source_folders WHERE instr(path, ?1) > 0)",
                [&origen],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(con_ruta, 0);

        // Detalles enseña la carpeta de origen.
        let playa = lib
            .photo_details(id_de(&lib, "playa.png"))
            .unwrap()
            .unwrap();
        let info = playa.source_folder.unwrap();
        assert_eq!(info.import_id, import_id);
        assert_eq!(info.source_name, "Camara");
        assert_eq!(info.path, "Vacaciones de verano/Cádiz y Málaga");
        assert_eq!(info.imported_at, started);
        let otra = lib.photo_details(id_de(&lib, "otra.png")).unwrap().unwrap();
        assert_eq!(otra.source_folder.unwrap().id, info.id);

        // El origen queda intacto.
        assert_eq!(contenido(&src), antes);
    }

    #[test]
    fn duplicadas_y_en_la_papelera_conservan_su_origen() {
        let (dir, mut lib, src) = setup();
        write_png(&src.join("Primera/a.png"), 1, 1, b"a");
        write_png(&src.join("Primera/b.png"), 1, 1, b"b");
        lib.import_from(&src).unwrap();
        let primera = importaciones(&lib)[0].0;
        lib.send_to_trash(&[id_de(&lib, "b.png")]).unwrap();

        // Otro origen con las mismas dos fotos y una nueva.
        let otro = dir.path().join("Movil");
        write_png(&otro.join("Copias/a.png"), 1, 1, b"a");
        write_png(&otro.join("Copias/b.png"), 1, 1, b"b");
        write_png(&otro.join("c.png"), 1, 1, b"c");
        let report = lib.import_from(&otro).unwrap();
        assert_eq!(
            (report.copied, report.duplicates, report.in_trash),
            (1, 1, 1)
        );

        let imports = importaciones(&lib);
        assert_eq!(imports.len(), 2);
        let segunda = imports[1].0;
        assert_eq!(imports[1].1, "Movil");
        assert_eq!(imports[1].2, 1);
        assert_eq!(
            origenes(&lib),
            vec![
                (
                    "a.png".to_owned(),
                    Some(primera),
                    Some("Primera".to_owned())
                ),
                (
                    "b.png".to_owned(),
                    Some(primera),
                    Some("Primera".to_owned())
                ),
                ("c.png".to_owned(), Some(segunda), Some(String::new())),
            ]
        );
        // La carpeta «Copias» de la segunda no se anota: no se copió nada de ella.
        let copias: i64 = lib
            .connection()
            .query_row(
                "SELECT count(*) FROM source_folders WHERE path = 'Copias'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(copias, 0);
    }

    #[test]
    fn una_importacion_sin_fotos_nuevas_no_deja_rastro() {
        let (dir, mut lib, src) = setup();
        write_png(&src.join("a.png"), 1, 1, b"a");
        lib.import_from(&src).unwrap();
        assert_eq!(importaciones(&lib).len(), 1);

        // Repetir la misma carpeta no copia nada.
        let report = lib.import_from(&src).unwrap();
        assert_eq!((report.copied, report.duplicates), (0, 1));
        assert_eq!(importaciones(&lib).len(), 1);

        // Una carpeta vacía, tampoco.
        let vacia = dir.path().join("Vacia");
        fs::create_dir_all(&vacia).unwrap();
        lib.import_from(&vacia).unwrap();
        assert_eq!(importaciones(&lib).len(), 1);
        let carpetas: i64 = lib
            .connection()
            .query_row("SELECT count(*) FROM source_folders", [], |r| r.get(0))
            .unwrap();
        assert_eq!(carpetas, 1);
    }

    #[test]
    fn al_cancelar_anota_lo_que_se_copio() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("x/a.png"), 1, 1, b"a");
        write_png(&src.join("x/b.png"), 1, 1, b"b");
        write_png(&src.join("x/c.png"), 1, 1, b"c");
        let antes = contenido(&src);
        let cancelar = AtomicBool::new(false);
        let report = lib
            .import_from_with(&src, &cancelar, |p, _| {
                if p.procesadas == 2 {
                    cancelar.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(report.cancelled);
        assert_eq!(report.copied, 2);
        let imports = importaciones(&lib);
        assert_eq!(imports.len(), 1);
        assert_eq!(imports[0].2, 2);
        let con_origen: i64 = lib
            .connection()
            .query_row(
                "SELECT count(*) FROM photos WHERE source_folder_id IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(con_origen, 2);
        assert_eq!(contenido(&src), antes);
    }

    #[test]
    fn cancelar_antes_de_copiar_no_deja_rastro() {
        let (_dir, mut lib, src) = setup();
        write_png(&src.join("a.png"), 1, 1, b"a");
        let report = lib
            .import_from_with(&src, &AtomicBool::new(true), |_, _| {})
            .unwrap();
        assert!(report.cancelled);
        assert!(importaciones(&lib).is_empty());
    }

    #[test]
    fn nombre_de_la_importacion() {
        assert_eq!(source_name(Path::new("/media/usb/DCIM")), "DCIM");
        assert_eq!(
            source_name(Path::new("/media/Fotos de Mamá")),
            "Fotos de Mamá"
        );
        assert_eq!(source_name(Path::new("/")), "Disco");
    }
}
