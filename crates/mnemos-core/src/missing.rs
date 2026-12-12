//! Fotos desaparecidas (decisión 012, spec 029): una fila de `photos` cuyo
//! archivo ya no está en su ruta.
//!
//! **Reubicar.** Si el archivo se movió o se renombró dentro de la biblioteca
//! fuera de la app, la fila vieja pasa a la ruta nueva y conserva su id y todo
//! lo que cuelga de ella (favorito, álbumes, etiquetas, fecha a mano, pila,
//! receta). Solo cuando la pareja es única: una desaparecida y un archivo
//! nuevo con la misma huella BLAKE3 y el mismo tamaño, y ninguna otra fila de
//! la base con esa huella. Con cualquier duda no se hace nada: se prefiere no
//! reubicar a reubicar mal.
//!
//! **Olvidar.** Solo a mano y con confirmación: quita de la base las fotos
//! cuyo archivo no está, con sus álbumes, etiquetas y su sitio en la pila,
//! igual que «Eliminar para siempre» (spec 015) pero sin tocar el disco.
//! Exige el disco conectado y vuelve a mirar cada archivo justo antes.
//! Conserva la receta y las miniaturas de `.mnemos/`: si el archivo vuelve y
//! se importa, la edición reaparece. Nada se olvida solo.
//!
//! Nada de este módulo borra, mueve ni renombra archivos (regla 1): solo
//! cambia filas, y las rutas que guarda son relativas (regla 2).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::Result;
use crate::files::{hash_file, unix_secs};
use crate::index::{FileError, is_media};
use crate::library::Library;
use crate::paths::RelPath;
use crate::trash::{DeleteFailure, delete_photo_row};

/// Una foto cuyo archivo no está en su ruta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingPhoto {
    pub id: i64,
    pub rel_path: String,
}

/// Resultado de olvidar fotos desaparecidas.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ForgetReport {
    /// Fotos quitadas de la base.
    pub forgotten: Vec<i64>,
    /// Fotos que no se han olvidado: su archivo está, o no se ha podido
    /// saber. Siguen como estaban.
    pub kept: Vec<DeleteFailure>,
}

/// Qué hay en la ruta de una foto.
enum OnDisk {
    Absent,
    Present,
    Unknown(String),
}

fn on_disk(root: &Path, rel_path: &str) -> OnDisk {
    let rel = match RelPath::new(rel_path) {
        Ok(rel) => rel,
        Err(err) => return OnDisk::Unknown(err.to_string()),
    };
    // Sin seguir enlaces: un enlace roto también es «hay algo».
    match fs::symlink_metadata(rel.to_path(root)) {
        Ok(_) => OnDisk::Present,
        Err(err) if err.kind() == io::ErrorKind::NotFound => OnDisk::Absent,
        Err(err) => OnDisk::Unknown(err.to_string()),
    }
}

impl Library {
    /// Fotos de la base (también las archivadas y las de la Papelera) cuyo
    /// archivo no está, por ruta. Mira el disco ahora; con el disco
    /// desconectado da un error en vez de una lista con todas.
    pub fn missing_photos(&self) -> Result<Vec<MissingPhoto>> {
        self.check_disk()?;
        let mut stmt = self
            .conn
            .prepare("SELECT id, rel_path FROM photos ORDER BY rel_path")?;
        let rows = stmt.query_map([], |r| {
            Ok(MissingPhoto {
                id: r.get(0)?,
                rel_path: r.get(1)?,
            })
        })?;
        let mut missing = Vec::new();
        for row in rows {
            let photo = row?;
            if matches!(on_disk(&self.root, &photo.rel_path), OnDisk::Absent) {
                missing.push(photo);
            }
        }
        // Si el disco se ha ido a mitad, la lista no vale.
        self.check_disk()?;
        Ok(missing)
    }

    /// «Olvidar» (decisión 012): quita de la base las fotos `ids` cuyo archivo
    /// no está, con lo que cuelga de ellas, en una sola transacción. No toca
    /// ningún archivo, ni los originales ni la receta ni las miniaturas.
    ///
    /// Comprueba que el disco está conectado y, justo antes, que cada archivo
    /// sigue sin estar: las que tienen archivo (o no se puede saber) salen en
    /// `kept` y no cambian. Si el disco no está, o deja de estar mientras se
    /// mira, da un error y no olvida nada. Los ids que no existen se ignoran.
    /// Solo actúa sobre las fotos dadas, no sobre su pila entera.
    pub fn forget_missing(&mut self, ids: &[i64]) -> Result<ForgetReport> {
        self.check_disk()?;
        let mut report = ForgetReport::default();
        let mut absent = Vec::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT rel_path FROM photos WHERE id = ?1")?;
            let mut seen = HashSet::new();
            for &id in ids {
                if !seen.insert(id) {
                    continue;
                }
                let Some(rel_path) = stmt.query_row([id], |r| r.get::<_, String>(0)).optional()?
                else {
                    continue;
                };
                let reason = match on_disk(&self.root, &rel_path) {
                    OnDisk::Absent => {
                        absent.push(id);
                        continue;
                    }
                    OnDisk::Present => "el archivo está en el disco".to_owned(),
                    OnDisk::Unknown(why) => format!("no se sabe si el archivo está: {why}"),
                };
                report.kept.push(DeleteFailure {
                    id,
                    rel_path,
                    reason,
                });
            }
        }
        // Un disco desenchufado a mitad haría parecer que no está nada.
        self.check_disk()?;
        let tx = self.conn.transaction()?;
        for &id in &absent {
            delete_photo_row(&tx, id)?;
        }
        tx.commit()?;
        report.forgotten = absent;
        Ok(report)
    }
}

/// Una foto desaparecida que ha vuelto a aparecer en otra ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relocated {
    pub id: i64,
    /// Ruta que tenía.
    pub from: RelPath,
    /// Ruta donde está ahora.
    pub to: RelPath,
}

/// Una fila cuyo archivo no está: lo que hace falta para buscarle pareja.
#[derive(Debug, Clone)]
pub(crate) struct Lost {
    pub id: i64,
    pub rel_path: String,
    pub size: i64,
    pub hash: String,
}

/// Un archivo sin fila que podría ser una desaparecida.
#[derive(Debug, Clone)]
pub(crate) struct Found<'a> {
    pub size: i64,
    pub hash: &'a str,
}

/// Parejas únicas entre desaparecidas y archivos nuevos: índice en `lost` e
/// índice en `found`.
///
/// Una pareja vale solo si su huella sale una vez entre las desaparecidas, una
/// vez entre los archivos nuevos, con el mismo tamaño en los dos lados, y en
/// la base no hay ninguna otra fila con esa huella (una copia exacta que sigue
/// en su sitio, en la Papelera o archivada haría dudar de cuál se movió).
pub(crate) fn unique_pairs(
    conn: &Connection,
    lost: &[Lost],
    found: &[Found],
) -> Result<HashMap<usize, usize>> {
    let mut pairs = HashMap::new();
    if lost.is_empty() || found.is_empty() {
        return Ok(pairs);
    }
    let mut lost_by_hash: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, l) in lost.iter().enumerate() {
        lost_by_hash.entry(l.hash.as_str()).or_default().push(i);
    }
    let mut found_by_hash: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, f) in found.iter().enumerate() {
        found_by_hash.entry(f.hash).or_default().push(j);
    }
    let mut rows_with_hash =
        conn.prepare_cached("SELECT count(*) FROM photos WHERE content_hash = ?1")?;
    for (hash, found_here) in &found_by_hash {
        let ([j], Some([i])) = (
            found_here.as_slice(),
            lost_by_hash.get(hash).map(Vec::as_slice),
        ) else {
            continue;
        };
        if lost[*i].size != found[*j].size {
            continue;
        }
        let rows: i64 = rows_with_hash.query_row([hash], |r| r.get(0))?;
        if rows == 1 {
            pairs.insert(*i, *j);
        }
    }
    Ok(pairs)
}

/// Pasa la fila `id` a la ruta `to`, con la fecha de modificación del archivo
/// que hay allí. Conserva su id y lo que cuelga de él; la carpeta (spec 028)
/// la pone al día el disparador de `rel_path`.
pub(crate) fn relocate(conn: &Connection, id: i64, to: &RelPath, modified: i64) -> Result<()> {
    conn.execute(
        "UPDATE photos SET rel_path = ?2, modified_at = ?3, verify_problem = NULL WHERE id = ?1",
        params![id, to.as_str(), modified],
    )?;
    conn.execute(
        "UPDATE photo_search SET rel_path = ?2 WHERE rowid = ?1",
        params![id, to.as_str()],
    )?;
    Ok(())
}

/// Al terminar una vuelta de «Comprobar biblioteca»: busca entre los archivos
/// que sobran (`extra`) la ruta nueva de las fotos marcadas como «falta».
///
/// Solo se lee la huella de los archivos que sobran con el tamaño de alguna
/// desaparecida. Las reubicadas salen de `extra` y quedan comprobadas en
/// `verified_at`, porque su huella se acaba de leer y cuadra.
pub(crate) fn relocate_extras(
    conn: &mut Connection,
    root: &Path,
    extra: &mut Vec<RelPath>,
    errors: &mut Vec<FileError>,
    verified_at: i64,
) -> Result<Vec<Relocated>> {
    if extra.is_empty() {
        return Ok(Vec::new());
    }
    let lost = lost_marked(conn)?;
    if lost.is_empty() {
        return Ok(Vec::new());
    }
    let sizes: HashSet<i64> = lost.iter().map(|l| l.size).collect();

    // Archivos que sobran con el tamaño de alguna desaparecida.
    let mut candidates: Vec<(usize, i64, i64, String)> = Vec::new();
    for (k, rel) in extra.iter().enumerate() {
        let path = rel.to_path(root);
        if !is_media(&path) {
            continue;
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => meta,
            Ok(_) => continue,
            Err(err) => {
                errors.push(FileError::new(Path::new(rel.as_str()), err));
                continue;
            }
        };
        let size = meta.len() as i64;
        if !sizes.contains(&size) {
            continue;
        }
        let modified = match meta.modified() {
            Ok(time) => unix_secs(time),
            Err(err) => {
                errors.push(FileError::new(Path::new(rel.as_str()), err));
                continue;
            }
        };
        match hash_file(&path) {
            Ok(hash) => candidates.push((k, size, modified, hash)),
            Err(err) => errors.push(FileError::new(Path::new(rel.as_str()), err)),
        }
    }
    let found: Vec<Found> = candidates
        .iter()
        .map(|(_, size, _, hash)| Found { size: *size, hash })
        .collect();
    let pairs = unique_pairs(conn, &lost, &found)?;
    if pairs.is_empty() {
        return Ok(Vec::new());
    }

    let tx = conn.transaction()?;
    let mut relocated = Vec::new();
    let mut taken = HashSet::new();
    for (i, j) in pairs {
        let (k, _, modified, _) = &candidates[j];
        let l = &lost[i];
        let from = RelPath::new(&l.rel_path)?;
        // Justo antes de cambiar la fila: la ruta vieja sigue sin archivo.
        if fs::symlink_metadata(from.to_path(root)).is_ok() {
            continue;
        }
        let to = extra[*k].clone();
        relocate(&tx, l.id, &to, *modified)?;
        tx.execute(
            "UPDATE photos SET verified_at = ?2 WHERE id = ?1",
            params![l.id, verified_at],
        )?;
        taken.insert(*k);
        relocated.push(Relocated { id: l.id, from, to });
    }
    tx.commit()?;
    let mut k = 0;
    extra.retain(|_| {
        let keep = !taken.contains(&k);
        k += 1;
        keep
    });
    relocated.sort_by(|a, b| a.to.as_str().cmp(b.to.as_str()));
    Ok(relocated)
}

/// Fotos marcadas como «falta» por la comprobación, con huella.
fn lost_marked(conn: &Connection) -> Result<Vec<Lost>> {
    let mut stmt = conn.prepare(
        "SELECT id, rel_path, size_bytes, content_hash FROM photos
         WHERE verify_problem = 'falta' AND content_hash IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Lost {
            id: r.get(0)?,
            rel_path: r.get(1)?,
            size: r.get(2)?,
            hash: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use rusqlite::params;

    use crate::edits::recipe_rel_path;
    use crate::index::tests::write_png;
    use crate::library::{Library, ORIGINALS_DIR};
    use crate::thumbnails::thumbnail_rel_path;

    /// Biblioteca con «a.png», «b.png» y «c.png» indexadas.
    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        for (name, salt) in [("a", b"a"), ("b", b"b"), ("c", b"c")] {
            write_png(
                &dir.path().join(format!("Originales/{name}.png")),
                10,
                10,
                salt,
            );
        }
        lib.index().unwrap();
        (dir, lib)
    }

    fn id(lib: &Library, name: &str) -> i64 {
        lib.conn
            .query_row(
                "SELECT id FROM photos WHERE rel_path = 'Originales/' || ?1",
                [name],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn count(lib: &Library, sql: &str, id: i64) -> i64 {
        lib.conn.query_row(sql, [id], |r| r.get(0)).unwrap()
    }

    fn original(dir: &Path, name: &str) -> PathBuf {
        dir.join(ORIGINALS_DIR).join(name)
    }

    #[test]
    fn lista_solo_las_que_no_estan() {
        let (dir, lib) = setup();
        fs::remove_file(original(dir.path(), "b.png")).unwrap();
        let missing = lib.missing_photos().unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].rel_path, "Originales/b.png");
        assert_eq!(missing[0].id, id(&lib, "b.png"));
    }

    #[test]
    fn con_el_archivo_presente_no_olvida() {
        let (_dir, mut lib) = setup();
        let a = id(&lib, "a.png");
        let r = lib.forget_missing(&[a]).unwrap();
        assert!(r.forgotten.is_empty());
        assert_eq!(r.kept.len(), 1);
        assert_eq!(r.kept[0].rel_path, "Originales/a.png");
        assert_eq!(r.kept[0].reason, "el archivo está en el disco");
        assert_eq!(lib.info().unwrap().photos, 3);
    }

    #[test]
    fn olvida_la_fila_y_lo_que_cuelga_y_conserva_receta_y_miniaturas() {
        let (dir, mut lib) = setup();
        let (a, b, c) = (id(&lib, "a.png"), id(&lib, "b.png"), id(&lib, "c.png"));
        let album = lib.create_album("Viaje").unwrap();
        lib.add_to_album(album, &[b]).unwrap();
        let tag = lib.create_tag("playa").unwrap();
        lib.add_tag(&[b], tag.id).unwrap();
        lib.stack_photos(&[a, b]).unwrap();
        // «c» es el vídeo de la Live Photo de «b».
        lib.conn
            .execute(
                "UPDATE photos SET media_kind = 'video', live_photo_id = ?1 WHERE id = ?2",
                [b, c],
            )
            .unwrap();
        let hash: String = lib
            .conn
            .query_row("SELECT content_hash FROM photos WHERE id = ?1", [b], |r| {
                r.get(0)
            })
            .unwrap();
        let recipe = dir.path().join(recipe_rel_path(&hash).unwrap());
        let thumb = dir.path().join(thumbnail_rel_path(&hash).unwrap());
        for path in [&recipe, &thumb] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }

        fs::remove_file(original(dir.path(), "b.png")).unwrap();
        let r = lib.forget_missing(&[b, b, 999]).unwrap();
        assert_eq!(r.forgotten, [b]);
        assert!(r.kept.is_empty());

        assert_eq!(
            count(&lib, "SELECT count(*) FROM photos WHERE id = ?1", b),
            0
        );
        assert_eq!(
            count(
                &lib,
                "SELECT count(*) FROM album_photos WHERE photo_id = ?1",
                b
            ),
            0
        );
        assert_eq!(
            count(
                &lib,
                "SELECT count(*) FROM photo_tags WHERE photo_id = ?1",
                b
            ),
            0
        );
        assert_eq!(
            count(
                &lib,
                "SELECT count(*) FROM photo_search WHERE rowid = ?1",
                b
            ),
            0
        );
        // La pila de dos se deshace y el vídeo queda suelto, marcado a mano.
        assert_eq!(
            count(
                &lib,
                "SELECT count(*) FROM photos WHERE id = ?1 AND stack_id IS NULL",
                a
            ),
            1
        );
        assert_eq!(
            lib.conn
                .query_row("SELECT count(*) FROM stacks", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            count(
                &lib,
                "SELECT count(*) FROM photos WHERE id = ?1 AND live_photo_id IS NULL AND live_manual = 1",
                c
            ),
            1
        );
        // El álbum y la etiqueta siguen; la receta y la miniatura también.
        assert!(lib.album(album).unwrap().is_some());
        assert!(lib.tag(tag.id).is_ok());
        assert!(recipe.exists() && thumb.exists());
        assert_eq!(lib.info().unwrap().photos, 2);
    }

    #[test]
    fn con_el_disco_desconectado_no_olvida_nada() {
        let (dir, mut lib) = setup();
        let b = id(&lib, "b.png");
        fs::remove_file(original(dir.path(), "b.png")).unwrap();
        fs::rename(
            dir.path().join(ORIGINALS_DIR),
            dir.path().join("desenchufado"),
        )
        .unwrap();
        assert!(lib.forget_missing(&[b]).is_err());
        assert!(lib.missing_photos().is_err());
        assert_eq!(lib.info().unwrap().photos, 3);
    }

    #[test]
    fn olvidar_una_de_la_papelera_o_archivada_tambien_vale() {
        let (dir, mut lib) = setup();
        let (a, b) = (id(&lib, "a.png"), id(&lib, "b.png"));
        lib.send_to_trash(&[a]).unwrap();
        lib.conn
            .execute(
                "UPDATE photos SET archived_at = 1 WHERE id = ?1",
                params![b],
            )
            .unwrap();
        fs::remove_file(original(dir.path(), "a.png")).unwrap();
        fs::remove_file(original(dir.path(), "b.png")).unwrap();
        let r = lib.forget_missing(&[a, b]).unwrap();
        assert_eq!(r.forgotten, [a, b]);
        assert!(lib.trash_ids().unwrap().is_empty());
    }
}
