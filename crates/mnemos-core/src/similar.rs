//! Duplicados parecidos (spec 027).
//!
//! Cada huella de contenido de una foto tiene una huella perceptual (dHash de
//! 64 bits) calculada desde su miniatura y guardada en `perceptual_hashes`.
//! El cálculo es incremental: lo que no tiene fila está pendiente, se guarda
//! imagen a imagen y se puede cancelar y retomar. Nunca lee de más ni escribe
//! en los originales.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::library::{Library, ORIGINALS_DIR};
use crate::paths::RelPath;
use crate::timeline::DATE;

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
            .filter(|p| {
                !self
                    .thumbnail_path(&p.content_hash)
                    .is_some_and(|t| t.is_file())
                    && !p.edited
            })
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
            // Con una huella no válida no hay miniatura de la que partir.
            // Una miniatura a medias se borra y cuenta como que aún no está.
            let thumb = crate::thumbnails::read_thumbnail(&self.root, &p.content_hash, None).ok();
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
            } else if let Some(thumb) = thumb {
                Some(mnemos_imaging::perceptual_hash_bytes(thumb).map_err(|e| e.to_string()))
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

/// Distancia de Hamming máxima entre dos huellas parecidas.
pub const DEFAULT_MAX_DISTANCE: u32 = 8;

/// Distancia máxima que se puede pedir (`mnemos parecidas --distancia`).
pub const MAX_DISTANCE: u32 = 16;

/// Huellas de contenido por grupo como mucho, para que la fila se pueda
/// revisar.
pub const MAX_GROUP_SIZE: usize = 50;

/// Grupos por página como máximo.
pub const MAX_SIMILAR_PAGE: u32 = 100;

/// Resumen de las parecidas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SimilarSummary {
    pub groups: u64,
    /// Fotos en esos grupos (todas las copias de cada contenido).
    pub photos: u64,
}

/// Una foto de un grupo de parecidas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SimilarPhoto {
    pub id: i64,
    pub content_hash: String,
    pub rel_path: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: u64,
    /// La fecha de la cuadrícula (`timeline::DATE`).
    pub date: i64,
    pub day: String,
    /// Extensión en mayúsculas, `"JPG"`, o vacía.
    pub format: String,
    pub favorite: bool,
    pub archived: bool,
    pub in_stack: bool,
    /// `false` si el archivo ya no está en el disco.
    pub exists: bool,
}

/// Fotos parecidas entre sí, de mayor a menor resolución y, si empatan, de
/// mayor a menor tamaño. El orden no es una recomendación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SimilarGroup {
    /// La menor huella de contenido del grupo: lo identifica en el cursor.
    pub key: String,
    /// La fecha más reciente de sus fotos: ordena los grupos.
    pub date: i64,
    pub photos: Vec<SimilarPhoto>,
}

/// Dónde sigue la página siguiente: justo después de este grupo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimilarCursor {
    pub date: i64,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SimilarPage {
    /// El resumen de todos los grupos, no solo de esta página.
    pub summary: SimilarSummary,
    pub groups: Vec<SimilarGroup>,
    pub next: Option<SimilarCursor>,
}

/// Parejas marcadas con «No son parecidas», para deshacer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimilarUndo {
    pub pairs: Vec<(String, String)>,
}

/// Índice por trozos de la huella: si dos huellas se diferencian en `max`
/// bits o menos y se parten en `max + 1` trozos, al menos un trozo es igual
/// (palomar). Así solo se comparan las huellas que comparten algún trozo, sin
/// comparar todas con todas.
struct ChunkIndex {
    /// Por trozo: desplazamiento, máscara y huellas por valor del trozo.
    chunks: Vec<(u32, u64, HashMap<u64, Vec<usize>>)>,
    max: u32,
}

impl ChunkIndex {
    fn new(bits: &[u64], max: u32) -> Self {
        let parts = max + 1;
        let mut chunks = Vec::with_capacity(parts as usize);
        let mut start = 0;
        for p in 0..parts {
            // Reparte los 64 bits: los primeros trozos llevan uno de más.
            let len = 64 / parts + u32::from(p < 64 % parts);
            let mask = if len == 64 {
                u64::MAX
            } else {
                (1u64 << len) - 1
            };
            let mut map: HashMap<u64, Vec<usize>> = HashMap::new();
            for (i, b) in bits.iter().enumerate() {
                map.entry((b >> start) & mask).or_default().push(i);
            }
            chunks.push((start, mask, map));
            start += len;
        }
        ChunkIndex { chunks, max }
    }

    /// Índices de las huellas a `max` bits o menos de `target`, sin repetir.
    fn within(&self, bits: &[u64], target: u64, out: &mut Vec<usize>) {
        out.clear();
        for (start, mask, map) in &self.chunks {
            if let Some(list) = map.get(&((target >> start) & mask)) {
                out.extend(
                    list.iter()
                        .copied()
                        .filter(|&j| hamming(bits[j], target) <= self.max),
                );
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

fn hamming(a: u64, b: u64) -> u32 {
    mnemos_imaging::hamming(a, b)
}

/// Reparte las huellas en grupos en los que **todas** se parecen entre sí
/// (enlace completo): así una cadena A~B~C no junta A con C si están lejos.
///
/// `pairs[d]` son las parejas a distancia `d` que se parecen. Se recorren de
/// más a menos parecidas y dos grupos se unen solo si cada huella de uno se
/// parece (`similar`) a todas las del otro y no pasan de [`MAX_GROUP_SIZE`].
/// Así las casi idénticas se juntan primero y cada huella está en un grupo
/// como mucho.
fn complete_linkage(
    len: usize,
    pairs: &[Vec<(usize, usize)>],
    similar: impl Fn(usize, usize) -> bool,
) -> Vec<Vec<usize>> {
    let mut cluster: Vec<usize> = (0..len).collect();
    let mut members: Vec<Vec<usize>> = (0..len).map(|i| vec![i]).collect();
    for &(i, j) in pairs.iter().flatten() {
        let (a, b) = (cluster[i], cluster[j]);
        if a == b
            || members[a].len() + members[b].len() > MAX_GROUP_SIZE
            || !members[a]
                .iter()
                .all(|&x| members[b].iter().all(|&y| similar(x, y)))
        {
            continue;
        }
        let moved = std::mem::take(&mut members[b]);
        for &m in &moved {
            cluster[m] = a;
        }
        members[a].extend(moved);
    }
    members.retain(|g| g.len() > 1);
    members
}

impl Library {
    /// Resumen de las parecidas con la distancia `max_distance`.
    pub fn similar_summary(&self, max_distance: u32) -> Result<SimilarSummary> {
        let groups = self.similar_hash_groups(max_distance)?;
        let mut photos = 0;
        let mut count = 0;
        for g in &groups {
            photos += g.1.len() as u64;
            count += 1;
        }
        Ok(SimilarSummary {
            groups: count,
            photos,
        })
    }

    /// Hasta `limit` grupos de parecidas a partir de `after`.
    pub fn similar_groups(
        &self,
        after: Option<&SimilarCursor>,
        limit: u32,
        max_distance: u32,
    ) -> Result<SimilarPage> {
        if !self.root.join(ORIGINALS_DIR).is_dir() {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "no se encuentra {} en {}: ¿está conectado el disco?",
                    ORIGINALS_DIR,
                    self.root.display()
                ),
            )));
        }
        let limit = limit.clamp(1, MAX_SIMILAR_PAGE) as usize;
        let mut groups: Vec<SimilarGroup> = self
            .similar_hash_groups(max_distance)?
            .into_iter()
            .map(|(hashes, photos)| SimilarGroup {
                key: hashes.into_iter().min().unwrap_or_default(),
                date: photos.iter().map(|p| p.date).max().unwrap_or(0),
                photos,
            })
            .filter(|g| after.is_none_or(|c| (g.date, g.key.as_str()) < (c.date, c.key.as_str())))
            .collect();
        let summary = SimilarSummary {
            groups: groups.len() as u64,
            photos: groups.iter().map(|g| g.photos.len() as u64).sum(),
        };
        groups
            .retain(|g| after.is_none_or(|c| (g.date, g.key.as_str()) < (c.date, c.key.as_str())));
        groups.sort_by(|a, b| (b.date, &b.key).cmp(&(a.date, &a.key)));
        let more = groups.len() > limit;
        groups.truncate(limit);
        for g in &mut groups {
            for p in &mut g.photos {
                p.exists = RelPath::new(&p.rel_path)
                    .map(|r| r.to_path(&self.root).is_file())
                    .unwrap_or(false);
            }
        }
        let next = more
            .then(|| groups.last())
            .flatten()
            .map(|g| SimilarCursor {
                date: g.date,
                key: g.key.clone(),
            });
        Ok(SimilarPage {
            summary,
            groups,
            next,
        })
    }

    /// Los grupos como huellas de contenido y sus fotos, sin orden, ya sin
    /// los resueltos.
    fn similar_hash_groups(
        &self,
        max_distance: u32,
    ) -> Result<Vec<(Vec<String>, Vec<SimilarPhoto>)>> {
        let max_distance = max_distance.min(MAX_DISTANCE);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT h.content_hash, h.dhash FROM perceptual_hashes h
             WHERE h.dhash IS NOT NULL AND h.flat = 0
               AND EXISTS (SELECT 1 FROM photos p
                           WHERE p.content_hash = h.content_hash AND {SIMILAR_PHOTOS})
             ORDER BY h.content_hash"
        ))?;
        let (hashes, bits): (Vec<String>, Vec<u64>) = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .unzip();
        let index: HashMap<&str, usize> = hashes
            .iter()
            .enumerate()
            .map(|(i, h)| (h.as_str(), i))
            .collect();
        let mut dismissed = HashSet::new();
        let mut stmt = self
            .conn
            .prepare("SELECT hash_a, hash_b FROM similar_dismissed")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (a, b) = row?;
            if let (Some(&i), Some(&j)) = (index.get(a.as_str()), index.get(b.as_str())) {
                dismissed.insert((i.min(j), i.max(j)));
            }
        }

        let similar = |i: usize, j: usize| {
            hamming(bits[i], bits[j]) <= max_distance && !dismissed.contains(&(i.min(j), i.max(j)))
        };
        let index = ChunkIndex::new(&bits, max_distance);
        let mut pairs = vec![Vec::new(); max_distance as usize + 1];
        let mut near = Vec::new();
        for (i, &b) in bits.iter().enumerate() {
            index.within(&bits, b, &mut near);
            for &j in near.iter().filter(|&&j| j > i) {
                if similar(i, j) {
                    pairs[hamming(b, bits[j]) as usize].push((i, j));
                }
            }
        }
        let groups = complete_linkage(bits.len(), &pairs, similar);
        let mut photos_stmt = self.conn.prepare(&format!(
            "SELECT p.id, p.content_hash, p.rel_path, p.width, p.height, p.size_bytes,
                    p.{DATE}, strftime('%Y-%m-%d', p.{DATE}, 'unixepoch'), p.favorite,
                    p.archived_at IS NOT NULL, p.stack_id
             FROM photos p WHERE p.content_hash = ?1 AND {SIMILAR_PHOTOS}"
        ))?;
        let mut out = Vec::with_capacity(groups.len());
        for g in groups {
            let mut photos = Vec::new();
            let mut stacks = HashSet::new();
            for &i in &g {
                for row in photos_stmt.query_map([&hashes[i]], |r| {
                    let rel_path: String = r.get(2)?;
                    let format = rel_path
                        .rsplit_once('.')
                        .filter(|(_, ext)| !ext.contains('/'))
                        .map(|(_, ext)| ext.to_uppercase())
                        .unwrap_or_default();
                    let stack: Option<i64> = r.get(10)?;
                    Ok((
                        SimilarPhoto {
                            id: r.get(0)?,
                            content_hash: r.get(1)?,
                            rel_path,
                            width: r.get(3)?,
                            height: r.get(4)?,
                            size_bytes: r.get(5)?,
                            date: r.get(6)?,
                            day: r.get(7)?,
                            format,
                            favorite: r.get(8)?,
                            archived: r.get(9)?,
                            in_stack: stack.is_some(),
                            exists: false,
                        },
                        stack,
                    ))
                })? {
                    let (photo, stack) = row?;
                    stacks.insert(stack);
                    photos.push(photo);
                }
            }
            // Ya resuelto: todas en la misma pila.
            if stacks.len() == 1 && stacks.iter().next().is_some_and(|s| s.is_some()) {
                continue;
            }
            photos.sort_by(|a, b| {
                let px = |p: &SimilarPhoto| {
                    u64::from(p.width.unwrap_or(0)) * u64::from(p.height.unwrap_or(0))
                };
                (px(b), b.size_bytes, a.id).cmp(&(px(a), a.size_bytes, b.id))
            });
            out.push((g.into_iter().map(|i| hashes[i].clone()).collect(), photos));
        }
        Ok(out)
    }

    /// «No son parecidas»: marca las parejas entre las fotos `selected` y las
    /// demás de `group`. Si `selected` cubre todo el grupo (o está vacía),
    /// marca todas las parejas del grupo. Las copias exactas de un mismo
    /// contenido no forman pareja. Devuelve lo que hay que borrar para
    /// deshacer.
    pub fn dismiss_similar(&mut self, selected: &[i64], group: &[i64]) -> Result<SimilarUndo> {
        let tx = self.conn.transaction()?;
        let hashes_of = |ids: &[i64]| -> Result<HashSet<String>> {
            let mut stmt = tx.prepare_cached("SELECT content_hash FROM photos WHERE id = ?1")?;
            let mut out = HashSet::new();
            for &id in ids {
                let h: Option<String> = stmt
                    .query_row([id], |r| r.get(0))
                    .optional()?
                    .ok_or(Error::PhotoNotFound(id))?;
                out.extend(h);
            }
            Ok(out)
        };
        let all = hashes_of(group)?;
        let sel = hashes_of(selected)?;
        let sel = if sel.is_empty() { all.clone() } else { sel };
        let rest: HashSet<&String> = all.iter().filter(|h| !sel.contains(*h)).collect();
        let mut pairs = Vec::new();
        for a in &sel {
            let others: Vec<&String> = if rest.is_empty() {
                sel.iter().filter(|b| *b != a).collect()
            } else {
                rest.iter().copied().collect()
            };
            for b in others {
                let pair = if a < b {
                    (a.clone(), b.clone())
                } else {
                    (b.clone(), a.clone())
                };
                pairs.push(pair);
            }
        }
        pairs.sort();
        pairs.dedup();
        let mut undo = SimilarUndo::default();
        {
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO similar_dismissed (hash_a, hash_b, dismissed_at)
                 VALUES (?1, ?2, unixepoch())",
            )?;
            for (a, b) in pairs {
                if insert.execute(params![a, b])? > 0 {
                    undo.pairs.push((a, b));
                }
            }
        }
        tx.commit()?;
        Ok(undo)
    }

    /// Deshace un «No son parecidas».
    pub fn restore_similar(&mut self, undo: &SimilarUndo) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut delete =
                tx.prepare("DELETE FROM similar_dismissed WHERE hash_a = ?1 AND hash_b = ?2")?;
            for (a, b) in &undo.pairs {
                delete.execute(params![a, b])?;
            }
        }
        tx.commit()?;
        Ok(())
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
    // --- Grupos (tarea 3) ---

    /// Inserta una foto con su huella perceptual, sin archivos.
    fn foto_con_huella(lib: &Library, id: i64, hash: &str, bits: u64, date: i64) {
        lib.conn
            .execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                     content_hash, taken_local, width, height)
                 VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?4, 100, 100)",
                params![id, format!("Originales/{id}.jpg"), 1000 + id, date, hash],
            )
            .unwrap();
        lib.conn
            .execute(
                "INSERT OR IGNORE INTO perceptual_hashes (content_hash, dhash, computed_at)
                 VALUES (?1, ?2, 0)",
                params![hash, bits as i64],
            )
            .unwrap();
    }

    fn grupos(lib: &Library) -> Vec<Vec<i64>> {
        let mut out = Vec::new();
        let mut cursor = None;
        loop {
            let page = lib
                .similar_groups(cursor.as_ref(), 2, DEFAULT_MAX_DISTANCE)
                .unwrap();
            for g in page.groups {
                let mut ids: Vec<i64> = g.photos.iter().map(|p| p.id).collect();
                ids.sort();
                out.push(ids);
            }
            match page.next {
                Some(c) => cursor = Some(c),
                None => return out,
            }
        }
    }

    #[test]
    fn recompresion_reduccion_y_recorte_forman_un_grupo() {
        let (dir, mut lib) = library();
        let o = originales(&dir);
        let original = foto(7, 800, 600);
        guarda(&original, &o.join("original.png"));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 50)
            .encode_image(&original.to_rgb8())
            .unwrap();
        std::fs::write(o.join("whatsapp.jpg"), out).unwrap();
        guarda(
            &original.resize_exact(400, 300, image::imageops::FilterType::Lanczos3),
            &o.join("pequena.png"),
        );
        guarda(&original.crop_imm(24, 18, 752, 564), &o.join("recorte.png"));
        guarda(&foto(30, 800, 600), &o.join("otra.png"));
        guarda(&original, &o.join("copia-exacta/original.png"));
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        calcula(&lib);

        let page = lib.similar_groups(None, 10, DEFAULT_MAX_DISTANCE).unwrap();
        assert_eq!(page.groups.len(), 1);
        let mut nombres: Vec<&str> = page.groups[0]
            .photos
            .iter()
            .map(|p| p.rel_path.rsplit('/').next().unwrap())
            .collect();
        // La primera es la de más resolución.
        assert_eq!(page.groups[0].photos[0].width, Some(800));
        assert!(page.groups[0].photos.iter().all(|p| p.exists));
        nombres.sort();
        assert_eq!(
            nombres,
            [
                "original.png",
                "original.png",
                "pequena.png",
                "recorte.png",
                "whatsapp.jpg"
            ]
        );
        let s = lib.similar_summary(DEFAULT_MAX_DISTANCE).unwrap();
        assert_eq!((s.groups, s.photos), (1, 5));
    }

    #[test]
    fn las_copias_exactas_solas_no_forman_grupo() {
        let (_dir, lib) = library();
        foto_con_huella(&lib, 1, "aa", 0xF0F0, 1);
        foto_con_huella(&lib, 2, "aa", 0xF0F0, 2);
        foto_con_huella(&lib, 3, "bb", 0xFFFF_0000_FFFF_0000, 3);
        assert!(grupos(&lib).is_empty());
    }

    #[test]
    fn planas_fallidas_papelera_y_videos_no_cuentan() {
        let (_dir, mut lib) = library();
        foto_con_huella(&lib, 1, "aa", 0xF0F0, 1);
        foto_con_huella(&lib, 2, "bb", 0xF0F1, 2);
        foto_con_huella(&lib, 3, "cc", 0xF0F3, 3);
        foto_con_huella(&lib, 4, "dd", 0xF0F7, 4);
        lib.conn
            .execute(
                "UPDATE perceptual_hashes SET flat = 1 WHERE content_hash = 'bb'",
                [],
            )
            .unwrap();
        lib.conn
            .execute("UPDATE photos SET media_kind = 'video' WHERE id = 3", [])
            .unwrap();
        lib.send_to_trash(&[4]).unwrap();
        assert!(grupos(&lib).is_empty());
        lib.restore_from_trash(&[4]).unwrap();
        assert_eq!(grupos(&lib), [vec![1, 4]]);
    }

    #[test]
    fn pagina_por_fecha_sin_repetir() {
        let (_dir, lib) = library();
        for g in 0..5u64 {
            let base = 0x0101_0101_0101_0101u64.rotate_left(g as u32 * 13) ^ (g << 40);
            let base = base.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let id = g as i64 * 10;
            foto_con_huella(&lib, id + 1, &format!("{g}a"), base, id + 1);
            foto_con_huella(&lib, id + 2, &format!("{g}b"), base ^ 1, id + 2);
        }
        let todos = grupos(&lib);
        assert_eq!(
            todos,
            [
                vec![41, 42],
                vec![31, 32],
                vec![21, 22],
                vec![11, 12],
                vec![1, 2]
            ]
        );
    }

    #[test]
    fn los_grupos_enormes_se_cortan() {
        let (_dir, lib) = library();
        // 120 huellas a 4 bits o menos entre sí: todas se parecen.
        let mut id = 0;
        for a in 0..16 {
            for b in a..16 {
                if id == 120 {
                    break;
                }
                id += 1;
                foto_con_huella(&lib, id, &format!("h{id:03}"), (1 << a) | (1 << b), id);
            }
        }
        let g = grupos(&lib);
        assert!(g.iter().all(|g| g.len() <= MAX_GROUP_SIZE));
        assert_eq!(g.iter().map(Vec::len).sum::<usize>(), 120);
        assert!(g.len() >= 3);
    }

    #[test]
    fn una_cadena_no_junta_los_extremos() {
        let (_dir, lib) = library();
        // A–B–C–D–E: cada una a 6 bits de la siguiente y A a 24 de E.
        for (i, hash) in ["aa", "bb", "cc", "dd", "ee"].into_iter().enumerate() {
            let id = i as i64 + 1;
            foto_con_huella(&lib, id, hash, (1u64 << (6 * i)) - 1, id);
        }
        assert_eq!(grupos(&lib), [vec![3, 4], vec![1, 2]]);
    }

    #[test]
    fn un_grupo_claro_no_arrastra_a_la_vecina() {
        let (_dir, lib) = library();
        // Tres casi iguales y una cuarta a 8 bits o menos solo de la última.
        foto_con_huella(&lib, 1, "aa", 0, 1);
        foto_con_huella(&lib, 2, "bb", 0b1, 2);
        foto_con_huella(&lib, 3, "cc", 0b11, 3);
        foto_con_huella(&lib, 4, "dd", 0x3FF, 4);
        assert_eq!(grupos(&lib), [vec![1, 2, 3]]);
    }

    #[test]
    fn un_grupo_en_una_sola_pila_no_sale() {
        let (_dir, mut lib) = library();
        foto_con_huella(&lib, 1, "aa", 0xF0F0, 1);
        foto_con_huella(&lib, 2, "bb", 0xF0F1, 2);
        lib.stack_photos(&[1, 2]).unwrap();
        assert!(grupos(&lib).is_empty());
        foto_con_huella(&lib, 3, "cc", 0xF0F3, 3);
        assert_eq!(grupos(&lib), [vec![1, 2, 3]]);
        let p = lib.similar_groups(None, 1, DEFAULT_MAX_DISTANCE).unwrap();
        assert_eq!(p.groups[0].photos.iter().filter(|p| p.in_stack).count(), 2);
    }

    #[test]
    fn el_indice_encuentra_lo_mismo_que_comparar_todo() {
        let mut x = 0x1234_5678_9ABC_DEF0u64;
        let mut bits = Vec::new();
        for i in 0..3000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            // Unas cuantas cerca de otras para que haya aciertos.
            bits.push(if i % 3 == 0 {
                x
            } else {
                bits[i - 1] ^ (x & 0x0101)
            });
        }
        let mut near = Vec::new();
        for max in [0, 3, DEFAULT_MAX_DISTANCE, MAX_DISTANCE] {
            let index = ChunkIndex::new(&bits, max);
            for (i, &b) in bits.iter().enumerate().step_by(7) {
                index.within(&bits, b, &mut near);
                let todos: Vec<usize> = (0..bits.len())
                    .filter(|&j| hamming(bits[j], b) <= max)
                    .collect();
                assert_eq!(near, todos, "{max} {i}");
            }
        }
    }

    /// Medida del criterio de aceptación: `cargo test --release -p
    /// mnemos-core -- --ignored diez_mil`.
    #[test]
    #[ignore]
    fn diez_mil_huellas_en_menos_de_un_segundo() {
        let (_dir, lib) = library();
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut prev = 0;
        lib.conn.execute_batch("BEGIN").unwrap();
        for id in 1..=10_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            // Una de cada diez, parecida a la anterior.
            let bits = if id % 10 == 0 { prev ^ 0b101 } else { x };
            prev = bits;
            foto_con_huella(&lib, id, &format!("{id:05}"), bits, id);
        }
        lib.conn.execute_batch("COMMIT").unwrap();
        let t = std::time::Instant::now();
        let page = lib.similar_groups(None, 50, DEFAULT_MAX_DISTANCE).unwrap();
        let ms = t.elapsed().as_millis();
        eprintln!("10 000 huellas: {ms} ms, {} grupos", page.summary.groups);
        assert_eq!(page.summary.groups, 1000);
        assert!(!page.groups.is_empty());
        assert!(ms < 1000, "{ms} ms");
    }

    // --- «No son parecidas» (tarea 4) ---

    #[test]
    fn no_son_parecidas_quita_el_grupo_y_se_deshace() {
        let (dir, mut lib) = library();
        // Huellas válidas: la base se vuelve a abrir.
        foto_con_huella(&lib, 1, &"a".repeat(64), 0xF0F0, 1);
        foto_con_huella(&lib, 2, &"b".repeat(64), 0xF0F1, 2);
        foto_con_huella(&lib, 3, &"c".repeat(64), 0xF0F3, 3);
        let undo = lib.dismiss_similar(&[], &[1, 2, 3]).unwrap();
        assert_eq!(undo.pairs.len(), 3);
        assert!(grupos(&lib).is_empty());
        // Sobrevive a reabrir la biblioteca.
        drop(lib);
        let mut lib = Library::open(dir.path()).unwrap();
        assert!(grupos(&lib).is_empty());
        lib.restore_similar(&undo).unwrap();
        assert_eq!(grupos(&lib), [vec![1, 2, 3]]);
    }

    #[test]
    fn no_son_parecidas_con_seleccion_solo_saca_esas() {
        let (_dir, mut lib) = library();
        foto_con_huella(&lib, 1, "aa", 0xF0F0, 1);
        foto_con_huella(&lib, 2, "bb", 0xF0F1, 2);
        foto_con_huella(&lib, 3, "cc", 0xF0F3, 3);
        foto_con_huella(&lib, 4, "cc", 0xF0F3, 4);
        let undo = lib.dismiss_similar(&[3], &[1, 2, 3, 4]).unwrap();
        // cc con aa y con bb; las dos copias de cc no son pareja.
        assert_eq!(undo.pairs.len(), 2);
        assert_eq!(grupos(&lib), [vec![1, 2]]);
        // Repetirlo no añade nada que deshacer.
        assert!(
            lib.dismiss_similar(&[3], &[1, 2, 3, 4])
                .unwrap()
                .pairs
                .is_empty()
        );
        assert!(matches!(
            lib.dismiss_similar(&[99], &[1, 99]),
            Err(Error::PhotoNotFound(99))
        ));
    }
}
