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
//! Nada de este módulo borra, mueve ni renombra archivos (regla 1): solo
//! cambia filas, y las rutas que guarda son relativas (regla 2).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::files::{hash_file, unix_secs};
use crate::index::{FileError, is_media};
use crate::paths::RelPath;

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
