//! Live Photos y fotos con movimiento (spec 025): detección del clip
//! incrustado al final de los JPEG y HEIC, e identificador de contenido de
//! Apple de fotos y vídeos cortos.
//!
//! Cada fila se examina una sola vez (`live_auto_at`), como en las pilas
//! (spec 023). Las filas recién examinadas buscan pareja (foto y vídeo de una
//! Live Photo) también entre las ya examinadas: por el identificador de Apple
//! en cualquier carpeta o por el nombre y la hora en la misma carpeta. Lo
//! que el usuario separa (`live_manual`) no se vuelve a unir. Los originales
//! solo se leen: nada de esto escribe en la biblioteca fuera de la base de
//! datos.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::SystemTime;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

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

/// Diferencia máxima entre las fechas de captura de una foto y su vídeo
/// emparejados por el nombre (regla 2).
const LIVE_MAX_SECS: i64 = 3;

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

/// Lo necesario para deshacer [`Library::unlink_live`]: cómo estaban la foto
/// y su vídeo. La interfaz lo guarda tal cual y lo devuelve a
/// [`Library::restore_live`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveUndo {
    photo_id: i64,
    photo_manual: bool,
    /// El vídeo emparejado que se separó, con su `live_manual` de antes.
    video: Option<(i64, bool)>,
}

/// De dónde sale el movimiento de una foto para exportarlo o abrirlo fuera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionMedia {
    /// El vídeo emparejado: otro archivo de la biblioteca.
    Video { id: i64, rel_path: RelPath },
    /// El clip incrustado: `length` bytes desde `offset` en el archivo de la
    /// propia foto.
    Clip { offset: u64, length: u64 },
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
            let mut fresh = Vec::new();
            for row in chunk {
                if examine(&tx, &self.root, row, now, &mut report)? {
                    report.examinadas += 1;
                    fresh.push(row.id);
                }
            }
            // El emparejado va en la misma transacción que la detección: un
            // lote confirmado queda examinado y emparejado a la vez.
            report.emparejadas += pair(&tx, &fresh)?;
            tx.commit()?;
        }
        Ok(report)
    }

    /// Separa una foto de su movimiento (spec 025). Con vídeo emparejado, el
    /// vídeo vuelve a ser un vídeo suelto y las dos filas quedan con
    /// `live_manual = 1`; con clip incrustado, la foto deja de enseñarse con
    /// movimiento. El archivo no cambia. `photo_id` puede ser también el del
    /// vídeo emparejado. Una foto sin movimiento no cambia.
    pub fn unlink_live(&mut self, photo_id: i64) -> Result<LiveUndo> {
        let tx = self.conn.transaction()?;
        // Si es el vídeo, se separa de su foto.
        let photo_id: i64 = tx
            .query_row(
                "SELECT coalesce(live_photo_id, id) FROM photos WHERE id = ?1",
                [photo_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(photo_id);
        let photo: Option<(bool, bool)> = tx
            .query_row(
                "SELECT live_manual, motion_length IS NOT NULL FROM photos WHERE id = ?1",
                [photo_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((photo_manual, embedded)) = photo else {
            return Ok(LiveUndo::default());
        };
        let video: Option<(i64, bool)> = tx
            .query_row(
                "SELECT id, live_manual FROM photos WHERE live_photo_id = ?1 ORDER BY id LIMIT 1",
                [photo_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if video.is_none() && !(embedded && !photo_manual) {
            return Ok(LiveUndo::default());
        }
        tx.execute(
            "UPDATE photos SET live_photo_id = NULL, live_manual = 1 WHERE live_photo_id = ?1",
            [photo_id],
        )?;
        tx.execute(
            "UPDATE photos SET live_manual = 1 WHERE id = ?1",
            [photo_id],
        )?;
        tx.commit()?;
        Ok(LiveUndo {
            photo_id,
            photo_manual,
            video,
        })
    }

    /// Deshace [`Library::unlink_live`]: vuelve a unir la foto y su vídeo y
    /// deja `live_manual` como estaba.
    pub fn restore_live(&mut self, undo: &LiveUndo) -> Result<()> {
        if undo.photo_id == 0 {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE photos SET live_manual = ?2 WHERE id = ?1",
            params![undo.photo_id, undo.photo_manual],
        )?;
        if let Some((video, manual)) = undo.video {
            tx.execute(
                "UPDATE photos SET live_photo_id = ?2, live_manual = ?3
                 WHERE id = ?1 AND EXISTS (SELECT 1 FROM photos WHERE id = ?2)",
                params![video, undo.photo_id, manual],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

impl Library {
    /// El clip incrustado de la foto `id` (`offset`, `length`), si lo tiene
    /// y no se ha separado.
    pub fn embedded_clip(&self, id: i64) -> Result<Option<(u64, u64)>> {
        embedded_clip(&self.conn, id)
    }

    /// Instante del clip incrustado de la foto `id` que coincide con la foto,
    /// en microsegundos (`MotionPhotoPresentationTimestampUs`), si se sabe.
    pub fn motion_frame_us(&self, id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT motion_frame_us FROM photos WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// El vídeo emparejado de la foto `id` (su id y su ruta), si lo tiene.
    pub fn paired_video(&self, id: i64) -> Result<Option<(i64, RelPath)>> {
        let row: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, rel_path FROM photos WHERE live_photo_id = ?1 ORDER BY id LIMIT 1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(id, rel)| Ok((id, RelPath::new(&rel)?)))
            .transpose()
    }

    /// El movimiento de la foto `id` para exportarlo: el vídeo emparejado si
    /// lo hay (es un archivo de la biblioteca, con su nombre) y, si no, el
    /// clip incrustado. `None` si la foto no tiene movimiento.
    pub fn motion_media(&self, id: i64) -> Result<Option<MotionMedia>> {
        if let Some((id, rel_path)) = self.paired_video(id)? {
            return Ok(Some(MotionMedia::Video { id, rel_path }));
        }
        Ok(self
            .embedded_clip(id)?
            .map(|(offset, length)| MotionMedia::Clip { offset, length }))
    }

    /// Las fotos `ids` con todas las de sus pilas y sus vídeos emparejados:
    /// los archivos que se eliminan para siempre al eliminar esas tarjetas.
    /// La interfaz lo usa para el aviso de confirmación.
    pub fn expand_with_motion(&self, ids: &[i64]) -> Result<Vec<i64>> {
        crate::stacks::resolver_con_movimiento_en(&self.conn, ids, crate::stacks::Alcance::Pila)
    }
}

fn embedded_clip(conn: &Connection, id: i64) -> Result<Option<(u64, u64)>> {
    let row: Option<(Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT motion_offset, motion_length FROM photos WHERE id = ?1 AND live_manual = 0",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        Some((Some(offset), Some(length))) if offset >= 0 && length > 0 => {
            Some((offset as u64, length as u64))
        }
        _ => None,
    })
}

/// `ids` con los vídeos emparejados de cada foto justo detrás de ella, sin
/// repetir (spec 025): el vídeo de una Live Photo acompaña a su foto cuando
/// cambia de sitio.
pub(crate) fn with_companions(conn: &Connection, ids: Vec<i64>) -> Result<Vec<i64>> {
    let mut stmt =
        conn.prepare_cached("SELECT id FROM photos WHERE live_photo_id = ?1 ORDER BY id")?;
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        out.push(id);
        let videos = stmt
            .query_map([id], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for video in videos {
            if seen.insert(video) {
                out.push(video);
            }
        }
    }
    Ok(out)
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

/// Lo que las reglas de emparejado necesitan de cada fila.
#[derive(Debug)]
struct Candidate {
    id: i64,
    /// Carpeta de la ruta relativa.
    dir: String,
    /// Nombre entero del archivo, en minúsculas.
    name: String,
    /// Nombre sin la última extensión, en minúsculas.
    stem: String,
    video: bool,
    taken: Option<i64>,
    duration_ms: Option<i64>,
    archived: bool,
    content_id: Option<String>,
    /// Ya tiene pareja: un vídeo emparejado o una foto con vídeo.
    paired: bool,
}

/// Columnas de [`Candidate`]. Solo filas examinadas, fuera de la Papelera y
/// que el usuario no separó; de las fotos, solo JPEG y HEIC (se mira la
/// extensión en [`candidate`]). Un vídeo que el usuario metió en una pila
/// (spec 023) no se empareja: esconderlo dejaría la pila coja.
const CANDIDATE_SQL: &str = "SELECT id, rel_path, media_kind = 'video', taken_at, duration_ms,
            archived_at IS NOT NULL, live_content_id,
            live_photo_id IS NOT NULL
              OR id IN (SELECT live_photo_id FROM photos WHERE live_photo_id IS NOT NULL)
       FROM photos
      WHERE live_auto_at IS NOT NULL AND trashed_at IS NULL AND live_manual = 0
        AND (media_kind = 'foto' OR stack_id IS NULL)";

fn candidate(r: &rusqlite::Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    let rel: String = r.get(1)?;
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
    let name = name.to_lowercase();
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    let video: bool = r.get(2)?;
    if !video && !MOTION_EXTENSIONS.contains(&ext) {
        return Ok(None);
    }
    Ok(Some(Candidate {
        id: r.get(0)?,
        dir: dir.to_owned(),
        stem: stem.to_owned(),
        name: name.clone(),
        video,
        taken: r.get(3)?,
        duration_ms: r.get(4)?,
        archived: r.get(5)?,
        content_id: r.get(6)?,
        paired: r.get(7)?,
    }))
}

/// Empareja las filas `fresh`, recién examinadas, con sus fotos o vídeos,
/// también entre las ya examinadas: primero por el identificador de Apple
/// (regla 1) y después por el nombre y la hora en la misma carpeta
/// (regla 2). Devuelve cuántas parejas ha hecho.
fn pair(conn: &Connection, fresh: &[i64]) -> Result<usize> {
    if fresh.is_empty() {
        return Ok(0);
    }
    let fresh: HashSet<i64> = fresh.iter().copied().collect();
    let mut rows = candidates(conn, &fresh)?;
    let mut made = 0;

    // Regla 1: el mismo identificador de Apple, en cualquier carpeta.
    let mut by_id: BTreeMap<&str, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        if let Some(cid) = &row.content_id {
            let group = by_id.entry(cid.as_str()).or_default();
            if row.video {
                group.1.push(i);
            } else {
                group.0.push(i);
            }
        }
    }
    let mut pairs = Vec::new();
    for (photos, videos) in by_id.into_values() {
        pairs.extend(matches(&rows, &photos, &videos, &fresh, |_, _| true));
    }
    made += link(conn, &mut rows, &pairs)?;

    // Regla 2: misma carpeta, mismo nombre (o `x.MP.jpg` con `x.MP`) y, si
    // se sabe, hora cercana y vídeo corto.
    let mut by_dir: BTreeMap<&str, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        let group = by_dir.entry(row.dir.as_str()).or_default();
        if row.video {
            group.1.push(i);
        } else {
            group.0.push(i);
        }
    }
    let mut pairs = Vec::new();
    for (photos, videos) in by_dir.into_values() {
        pairs.extend(matches(&rows, &photos, &videos, &fresh, |p, v| {
            let named = p.stem == v.stem || p.stem == v.name;
            // Dos identificadores de Apple distintos: no son pareja aunque se
            // llamen igual.
            let same_id = match (&p.content_id, &v.content_id) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            };
            let close = match (p.taken, v.taken) {
                (Some(a), Some(b)) => (a - b).abs() <= LIVE_MAX_SECS,
                _ => true,
            };
            let short = v.duration_ms.is_none_or(|ms| ms <= LIVE_MAX_MS);
            named && same_id && close && short
        }));
    }
    made += link(conn, &mut rows, &pairs)?;
    Ok(made)
}

/// Parejas de foto y vídeo de un grupo que cumplen `rule`: cada foto con el
/// primer vídeo libre que la cumpla. Al menos una de las dos tiene que estar
/// recién examinada, y las dos en el mismo sitio (archivadas o no).
fn matches(
    rows: &[Candidate],
    photos: &[usize],
    videos: &[usize],
    fresh: &HashSet<i64>,
    rule: impl Fn(&Candidate, &Candidate) -> bool,
) -> Vec<(usize, usize)> {
    let mut taken = HashSet::new();
    let mut out = Vec::new();
    for &p in photos {
        let photo = &rows[p];
        if photo.paired {
            continue;
        }
        let found = videos.iter().copied().find(|&v| {
            let video = &rows[v];
            !video.paired
                && !taken.contains(&v)
                && (fresh.contains(&photo.id) || fresh.contains(&video.id))
                && photo.archived == video.archived
                && rule(photo, video)
        });
        if let Some(v) = found {
            taken.insert(v);
            out.push((p, v));
        }
    }
    out
}

/// Guarda las parejas: el vídeo pasa a ir con su foto.
fn link(conn: &Connection, rows: &mut [Candidate], pairs: &[(usize, usize)]) -> Result<usize> {
    let mut stmt = conn.prepare_cached("UPDATE photos SET live_photo_id = ?2 WHERE id = ?1")?;
    for &(p, v) in pairs {
        stmt.execute(params![rows[v].id, rows[p].id])?;
        rows[p].paired = true;
        rows[v].paired = true;
    }
    Ok(pairs.len())
}

/// Las filas que pueden emparejarse con alguna de `fresh`: las de sus
/// carpetas y las que comparten su identificador de Apple, ordenadas por id.
fn candidates(conn: &Connection, fresh: &HashSet<i64>) -> Result<Vec<Candidate>> {
    let mut dirs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    {
        let mut stmt =
            conn.prepare_cached("SELECT rel_path, live_content_id FROM photos WHERE id = ?1")?;
        for &id in fresh {
            let (rel, cid): (String, Option<String>) =
                stmt.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            dirs.insert(dir);
            ids.extend(cid);
        }
    }
    let mut found: BTreeMap<i64, Candidate> = BTreeMap::new();
    // Las rutas de una carpeta van seguidas en el índice de `rel_path`: de
    // `dir/` a `dir0` (`0` va justo después de `/`). Las de las subcarpetas
    // se descartan después.
    let mut by_dir = conn.prepare_cached(&format!(
        "{CANDIDATE_SQL} AND rel_path > ?1 AND rel_path < ?2"
    ))?;
    let mut at_root =
        conn.prepare_cached(&format!("{CANDIDATE_SQL} AND instr(rel_path, '/') = 0"))?;
    for dir in &dirs {
        let rows = if dir.is_empty() {
            at_root.query_map([], candidate)?
        } else {
            by_dir.query_map(params![format!("{dir}/"), format!("{dir}0")], candidate)?
        };
        for row in rows {
            if let Some(row) = row?
                && row.dir == *dir
            {
                found.insert(row.id, row);
            }
        }
    }
    let mut by_id = conn.prepare_cached(&format!("{CANDIDATE_SQL} AND live_content_id = ?1"))?;
    for cid in &ids {
        for row in by_id.query_map([cid], candidate)? {
            if let Some(row) = row? {
                found.insert(row.id, row);
            }
        }
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use super::*;
    use crate::stacks::Alcance;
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

    // --- Emparejado (regla 1 y regla 2) ---

    const T: i64 = 1_700_000_000;

    /// Registra una fila ya examinada, sin archivo, con lo que miran las
    /// reglas de emparejado.
    fn fila(
        lib: &Library,
        rel: &str,
        video: bool,
        taken: Option<i64>,
        duration_ms: Option<i64>,
        content_id: Option<&str>,
    ) -> i64 {
        lib.conn
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, media_kind,
                                     taken_at, taken_local, duration_ms, live_content_id,
                                     live_auto_at)
                 VALUES (?1, 1, coalesce(?3, 1), 0, ?2, ?3, coalesce(?3, 1), ?4, ?5, 1)",
                params![
                    rel,
                    if video { "video" } else { "foto" },
                    taken,
                    duration_ms,
                    content_id
                ],
            )
            .unwrap();
        lib.conn.last_insert_rowid()
    }

    fn pareja(lib: &Library, video: i64) -> Option<i64> {
        lib.conn
            .query_row(
                "SELECT live_photo_id FROM photos WHERE id = ?1",
                [video],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn manual(lib: &Library, id: i64) -> bool {
        lib.conn
            .query_row("SELECT live_manual FROM photos WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn emparejar(lib: &Library, ids: &[i64]) -> usize {
        pair(&lib.conn, ids).unwrap()
    }

    fn ids(lib: &Library, view: View) -> Vec<i64> {
        let mut ids: Vec<i64> = lib
            .view_page(view, None, 100)
            .unwrap()
            .photos
            .iter()
            .map(|p| p.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn empareja_heic_con_mov_por_el_nombre() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/a/IMG_1234.HEIC",
            false,
            Some(T),
            None,
            None,
        );
        let video = fila(
            &lib,
            "Originales/a/IMG_1234.MOV",
            true,
            Some(T + 1),
            Some(2500),
            None,
        );
        assert_eq!(emparejar(&lib, &[foto, video]), 1);
        assert_eq!(pareja(&lib, video), Some(foto));
    }

    #[test]
    fn empareja_jpg_con_mp4_sin_distinguir_mayusculas() {
        let (_dir, lib) = library();
        let foto = fila(&lib, "Originales/a/img_1.jpg", false, None, None, None);
        let video = fila(&lib, "Originales/a/IMG_1.Mp4", true, Some(T), None, None);
        // Solo el vídeo está recién examinado: busca entre los ya examinados.
        assert_eq!(emparejar(&lib, &[video]), 1);
        assert_eq!(pareja(&lib, video), Some(foto));
    }

    #[test]
    fn empareja_los_mp_de_pixel() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/a/PXL_20230101.MP.jpg",
            false,
            Some(T),
            None,
            None,
        );
        let video = fila(
            &lib,
            "Originales/a/PXL_20230101.MP",
            true,
            Some(T),
            Some(1500),
            None,
        );
        assert_eq!(emparejar(&lib, &[foto]), 1);
        assert_eq!(pareja(&lib, video), Some(foto));
    }

    #[test]
    fn no_empareja_un_video_largo_ni_fechas_lejanas() {
        let (_dir, lib) = library();
        let foto = fila(&lib, "Originales/a/IMG_1.JPG", false, Some(T), None, None);
        let largo = fila(
            &lib,
            "Originales/a/IMG_1.MOV",
            true,
            Some(T),
            Some(60_000),
            None,
        );
        let foto2 = fila(&lib, "Originales/a/IMG_2.JPG", false, Some(T), None, None);
        let otro_dia = fila(
            &lib,
            "Originales/a/IMG_2.MOV",
            true,
            Some(T + 86_400),
            Some(2000),
            None,
        );
        let foto3 = fila(&lib, "Originales/a/IMG_3.JPG", false, Some(T), None, None);
        let cerca = fila(
            &lib,
            "Originales/a/IMG_3.MOV",
            true,
            Some(T + 4),
            Some(2000),
            None,
        );
        assert_eq!(
            emparejar(&lib, &[foto, largo, foto2, otro_dia, foto3, cerca]),
            0
        );
        assert_eq!(pareja(&lib, largo), None);
        assert_eq!(pareja(&lib, otro_dia), None);
        assert_eq!(pareja(&lib, cerca), None);
    }

    #[test]
    fn el_identificador_de_apple_empareja_en_cualquier_carpeta() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/2023/01/IMG_9.HEIC",
            false,
            Some(T),
            None,
            Some("A1"),
        );
        // Otro mes, otro nombre y otra hora: vale igual.
        let video = fila(
            &lib,
            "Originales/2023/02/clip.mov",
            true,
            Some(T + 100),
            None,
            Some("A1"),
        );
        // Sin identificador, la misma pareja repartida no se junta.
        let foto2 = fila(
            &lib,
            "Originales/2023/01/IMG_8.HEIC",
            false,
            Some(T),
            None,
            None,
        );
        let video2 = fila(
            &lib,
            "Originales/2023/02/IMG_8.MOV",
            true,
            Some(T),
            None,
            None,
        );
        assert_eq!(emparejar(&lib, &[foto, video, foto2, video2]), 1);
        assert_eq!(pareja(&lib, video), Some(foto));
        assert_eq!(pareja(&lib, video2), None);
    }

    #[test]
    fn identificadores_distintos_no_se_emparejan_por_el_nombre() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/a/IMG_1.HEIC",
            false,
            Some(T),
            None,
            Some("A"),
        );
        let video = fila(
            &lib,
            "Originales/a/IMG_1.MOV",
            true,
            Some(T),
            None,
            Some("B"),
        );
        assert_eq!(emparejar(&lib, &[foto, video]), 0);
    }

    #[test]
    fn los_nombres_con_1_no_se_emparejan_con_el_original() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/a/IMG_1 (1).HEIC",
            false,
            Some(T),
            None,
            None,
        );
        let video = fila(&lib, "Originales/a/IMG_1.MOV", true, Some(T), None, None);
        let foto2 = fila(&lib, "Originales/a/IMG_2.HEIC", false, Some(T), None, None);
        let video2 = fila(
            &lib,
            "Originales/a/IMG_2 (1).MOV",
            true,
            Some(T),
            None,
            None,
        );
        assert_eq!(emparejar(&lib, &[foto, video, foto2, video2]), 0);
    }

    #[test]
    fn no_empareja_archivadas_papelera_ni_separadas() {
        let (_dir, lib) = library();
        let foto = fila(&lib, "Originales/a/IMG_1.HEIC", false, Some(T), None, None);
        let video = fila(&lib, "Originales/a/IMG_1.MOV", true, Some(T), None, None);
        let foto2 = fila(&lib, "Originales/a/IMG_2.HEIC", false, Some(T), None, None);
        let video2 = fila(&lib, "Originales/a/IMG_2.MOV", true, Some(T), None, None);
        let foto3 = fila(&lib, "Originales/a/IMG_3.HEIC", false, Some(T), None, None);
        let video3 = fila(&lib, "Originales/a/IMG_3.MOV", true, Some(T), None, None);
        let foto4 = fila(
            &lib,
            "Originales/a/IMG_4.HEIC",
            false,
            Some(T),
            None,
            Some("X"),
        );
        let video4 = fila(
            &lib,
            "Originales/b/otro.mov",
            true,
            Some(T),
            None,
            Some("X"),
        );
        lib.conn
            .execute_batch(&format!(
                "UPDATE photos SET archived_at = 1 WHERE id IN ({video}, {video4});
                 UPDATE photos SET trashed_at = 1 WHERE id = {foto2};
                 UPDATE photos SET live_manual = 1 WHERE id = {video3};"
            ))
            .unwrap();
        let todas = [foto, video, foto2, video2, foto3, video3, foto4, video4];
        assert_eq!(emparejar(&lib, &todas), 0);

        // Las dos archivadas sí.
        lib.conn
            .execute("UPDATE photos SET archived_at = 1 WHERE id = ?1", [foto])
            .unwrap();
        assert_eq!(emparejar(&lib, &todas), 1);
        assert_eq!(pareja(&lib, video), Some(foto));
    }

    #[test]
    fn una_foto_no_se_queda_con_dos_videos() {
        let (_dir, lib) = library();
        let foto = fila(
            &lib,
            "Originales/a/IMG_1.HEIC",
            false,
            Some(T),
            None,
            Some("A"),
        );
        let por_nombre = fila(&lib, "Originales/a/IMG_1.MOV", true, Some(T), None, None);
        let por_id = fila(
            &lib,
            "Originales/b/IMG_1.MOV",
            true,
            Some(T),
            None,
            Some("A"),
        );
        assert_eq!(emparejar(&lib, &[foto, por_nombre, por_id]), 1);
        // Gana la regla 1.
        assert_eq!(pareja(&lib, por_id), Some(foto));
        assert_eq!(pareja(&lib, por_nombre), None);

        // Un vídeo ya emparejado tampoco cambia de foto.
        let otra = fila(
            &lib,
            "Originales/b/IMG_1.HEIC",
            false,
            Some(T),
            None,
            Some("A"),
        );
        assert_eq!(emparejar(&lib, &[otra]), 0);
        assert_eq!(pareja(&lib, por_id), Some(foto));
    }

    #[test]
    fn la_pasada_empareja_y_un_video_que_llega_despues_tambien() {
        let (_dir, mut lib) = library();
        let foto = add(&lib, "Originales/2024/IMG_1.JPG", Some(b"no"), false);
        let video = add(&lib, "Originales/2024/IMG_1.MOV", Some(b"no"), true);
        let suelta = add(&lib, "Originales/2024/IMG_2.JPG", Some(b"no"), false);
        assert_eq!(lib.live_pending().unwrap().emparejadas, 1);
        assert_eq!(pareja(&lib, video), Some(foto));

        let tarde = add(&lib, "Originales/2024/img_2.mov", Some(b"no"), true);
        assert_eq!(lib.live_pending().unwrap().emparejadas, 1);
        assert_eq!(pareja(&lib, tarde), Some(suelta));

        let page = lib.view_page(View::Photos, None, 10).unwrap();
        let badge = page.photos.iter().find(|p| p.id == foto).unwrap().live;
        assert_eq!(
            badge,
            Some(LiveBadge {
                kind: LiveKind::Paired,
                video_id: Some(video),
            })
        );
    }

    #[test]
    fn el_video_emparejado_no_sale_en_ninguna_vista() {
        use crate::collections::Collection;
        use crate::search::SearchQuery;
        use crate::selection::Scope;

        let (_dir, mut lib) = library();
        // Hace dos años, para que salga en Recuerdos.
        let hoy = T + 2 * 365 * 86_400;
        let foto = fila(&lib, "Originales/a/IMG_1.HEIC", false, Some(T), None, None);
        let video = fila(
            &lib,
            "Originales/a/IMG_1.MOV",
            true,
            Some(T),
            Some(2500),
            None,
        );
        let suelto = fila(
            &lib,
            "Originales/a/otro.mp4",
            true,
            Some(T),
            Some(30_000),
            None,
        );
        assert_eq!(emparejar(&lib, &[foto, video, suelto]), 1);
        lib.conn
            .execute_batch(
                "UPDATE photos SET favorite = 1, camera = 'iPhone';
                 INSERT INTO photo_search (rowid, rel_path, tags)
                 SELECT id, rel_path, '' FROM photos;",
            )
            .unwrap();
        let album = lib.create_album("viaje").unwrap();
        lib.add_to_album(album, &[foto, video]).unwrap();
        let tag = lib.create_tag("mar").unwrap();
        lib.add_tag(&[foto, video], tag.id).unwrap();

        assert_eq!(ids(&lib, View::Photos), [foto, suelto]);
        assert_eq!(ids(&lib, View::Favorites), [foto, suelto]);
        assert_eq!(ids(&lib, View::Album(album)), [foto]);
        assert_eq!(ids(&lib, View::Tag(tag.id)), [foto]);
        assert_eq!(ids(&lib, View::Collection(Collection::Videos)), [suelto]);
        assert_eq!(ids(&lib, View::Collection(Collection::Motion)), [foto]);
        assert_eq!(
            ids(&lib, View::Collection(Collection::Recent)),
            [foto, suelto]
        );
        let rango = View::Range {
            desde: T - 86_400,
            hasta: T + 86_400,
        };
        assert_eq!(ids(&lib, rango), [foto, suelto]);
        let total =
            |months: Vec<crate::timeline::Month>| -> u64 { months.iter().map(|m| m.photos).sum() };
        assert_eq!(total(lib.view_months(View::Photos).unwrap()), 2);
        assert_eq!(total(lib.view_months(View::Album(album)).unwrap()), 1);

        // Búsqueda y selección.
        let query = SearchQuery::parse("img");
        let found: Vec<i64> = lib
            .search_page(&query, None, 10)
            .unwrap()
            .photos
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(found, [foto]);
        assert_eq!(total(lib.search_months(&query).unwrap()), 1);
        let mut all = lib.select_all(Scope::View(View::Photos)).unwrap();
        all.sort_unstable();
        assert_eq!(all, [foto, suelto]);

        // Recuentos de álbumes, etiquetas, filtros y Explorar.
        assert_eq!(lib.albums().unwrap()[0].photos, 1);
        assert_eq!(lib.tags().unwrap()[0].photos, 1);
        let options = lib.filter_options().unwrap();
        assert_eq!(options.cameras[0].photos, 2);
        assert_eq!(options.albums[0].photos, 1);
        assert_eq!(options.tags[0].photos, 1);
        let explore = lib.explore(hoy).unwrap();
        let card = |c: Collection| {
            explore
                .collections
                .iter()
                .find(|card| card.collection == c)
                .map(|card| card.photos)
        };
        assert_eq!(card(Collection::Videos), Some(1));
        assert_eq!(card(Collection::Motion), Some(1));
        assert_eq!(explore.memories.len(), 1);
        assert_eq!(explore.memories[0].photos, 2);

        // Archivo y Papelera.
        lib.conn
            .execute_batch(&format!(
                "UPDATE photos SET archived_at = 1 WHERE id IN ({foto}, {video})"
            ))
            .unwrap();
        assert_eq!(ids(&lib, View::Archive), [foto]);
        lib.conn
            .execute_batch(&format!(
                "UPDATE photos SET trashed_at = 1 WHERE id IN ({foto}, {video})"
            ))
            .unwrap();
        assert_eq!(ids(&lib, View::Trash), [foto]);
    }

    #[test]
    fn separar_y_deshacer_una_live_photo() {
        let (_dir, mut lib) = library();
        let foto = add(&lib, "Originales/IMG_1.HEIC", Some(b"no"), false);
        let video = add(&lib, "Originales/IMG_1.MOV", Some(b"no"), true);
        lib.live_pending().unwrap();
        assert_eq!(pareja(&lib, video), Some(foto));

        let undo = lib.unlink_live(foto).unwrap();
        assert_eq!(pareja(&lib, video), None);
        assert!(manual(&lib, foto) && manual(&lib, video));
        assert_eq!(ids(&lib, View::Photos), [foto, video]);

        lib.restore_live(&undo).unwrap();
        assert_eq!(pareja(&lib, video), Some(foto));
        assert!(!manual(&lib, foto) && !manual(&lib, video));
        assert_eq!(ids(&lib, View::Photos), [foto]);

        // Desde el vídeo también, y una pasada nueva no vuelve a unirlas.
        lib.unlink_live(video).unwrap();
        assert_eq!(pareja(&lib, video), None);
        lib.conn
            .execute("UPDATE photos SET live_auto_at = NULL", [])
            .unwrap();
        assert_eq!(lib.live_pending().unwrap().emparejadas, 0);
        assert_eq!(pareja(&lib, video), None);
    }

    #[test]
    fn separar_y_deshacer_una_foto_con_movimiento() {
        let (_dir, mut lib) = library();
        let (bytes, ..) = motion_photo();
        let pixel = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        let normal = add(&lib, "Originales/normal.jpg", Some(b"no"), false);
        lib.live_pending().unwrap();
        let badge = |lib: &Library| {
            let page = lib.view_page(View::Photos, None, 10).unwrap();
            page.photos.iter().find(|p| p.id == pixel).unwrap().live
        };
        assert!(badge(&lib).is_some());

        let undo = lib.unlink_live(pixel).unwrap();
        assert!(manual(&lib, pixel));
        assert_eq!(badge(&lib), None);
        // El archivo no cambia.
        assert_eq!(
            fs::read(lib.root.join("Originales/PXL_1.MP.jpg")).unwrap(),
            bytes
        );
        lib.restore_live(&undo).unwrap();
        assert!(!manual(&lib, pixel));
        assert!(badge(&lib).is_some());

        // Una foto sin movimiento no cambia.
        assert_eq!(lib.unlink_live(normal).unwrap(), LiveUndo::default());
        assert!(!manual(&lib, normal));
    }

    #[test]
    fn la_coleccion_con_movimiento() {
        use crate::collections::Collection;

        let (_dir, mut lib) = library();
        let (bytes, ..) = motion_photo();
        let incrustada = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        let separada = add(&lib, "Originales/PXL_2.MP.jpg", Some(&bytes), false);
        let foto = add(&lib, "Originales/IMG_1.HEIC", Some(b"no"), false);
        let video = add(&lib, "Originales/IMG_1.MOV", Some(b"no"), true);
        let normal = add(&lib, "Originales/normal.jpg", Some(b"no"), false);
        let suelto = add(&lib, "Originales/otro.mov", Some(b"no"), true);
        lib.live_pending().unwrap();
        lib.unlink_live(separada).unwrap();
        assert_eq!(pareja(&lib, video), Some(foto));
        let _ = (normal, suelto);
        assert_eq!(
            ids(&lib, View::Collection(Collection::Motion)),
            [incrustada, foto]
        );
        assert_eq!(Collection::ALL[1], Collection::Motion);
        assert_eq!(
            serde_json::to_string(&Collection::Motion).unwrap(),
            r#""movimiento""#
        );
    }

    // --- El compañero (spec 025, tarea 6) ---

    fn dato(lib: &Library, id: i64, col: &str) -> Option<i64> {
        lib.conn
            .query_row(
                &format!("SELECT {col} FROM photos WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// Una Live Photo (foto, vídeo) y una foto suelta, ya emparejadas.
    fn live_photo(lib: &Library) -> (i64, i64, i64) {
        let foto = fila(lib, "Originales/a/IMG_1.HEIC", false, Some(T), None, None);
        let video = fila(
            lib,
            "Originales/a/IMG_1.MOV",
            true,
            Some(T),
            Some(2500),
            None,
        );
        let otra = fila(
            lib,
            "Originales/a/otra.jpg",
            false,
            Some(T + 60),
            None,
            None,
        );
        assert_eq!(emparejar(lib, &[foto, video]), 1);
        (foto, video, otra)
    }

    #[test]
    fn archivar_y_desarchivar_se_llevan_el_video() {
        let (_dir, mut lib) = library();
        let (foto, video, otra) = live_photo(&lib);
        let movidas = lib.set_archived_in(&[foto], true, Alcance::Pila).unwrap();
        assert_eq!(movidas.changed, [foto, video]);
        assert!(dato(&lib, video, "archived_at").is_some());
        assert!(dato(&lib, otra, "archived_at").is_none());
        // Deshacer devuelve los dos.
        lib.deshacer_movidas(&movidas).unwrap();
        assert!(dato(&lib, foto, "archived_at").is_none());
        assert!(dato(&lib, video, "archived_at").is_none());

        // Con alcance «foto» (visor), también.
        assert_eq!(lib.set_archived(&[foto], true).unwrap(), [foto, video]);
        let movidas = lib.set_archived_in(&[foto], false, Alcance::Foto).unwrap();
        assert_eq!(movidas.changed, [foto, video]);
        assert!(dato(&lib, video, "archived_at").is_none());
        lib.deshacer_movidas(&movidas).unwrap();
        assert!(dato(&lib, foto, "archived_at").is_some());
        assert!(dato(&lib, video, "archived_at").is_some());
        // El vídeo sigue emparejado.
        assert_eq!(pareja(&lib, video), Some(foto));
    }

    #[test]
    fn papelera_y_restaurar_se_llevan_el_video_y_deshacer_tambien() {
        let (_dir, mut lib) = library();
        let (foto, video, otra) = live_photo(&lib);
        let movidas = lib.send_to_trash_in(&[foto], Alcance::Foto).unwrap();
        assert_eq!(movidas.changed, [foto, video]);
        assert!(dato(&lib, video, "trashed_at").is_some());
        assert!(dato(&lib, otra, "trashed_at").is_none());
        lib.deshacer_movidas(&movidas).unwrap();
        assert!(dato(&lib, foto, "trashed_at").is_none());
        assert!(dato(&lib, video, "trashed_at").is_none());

        assert_eq!(lib.send_to_trash(&[foto]).unwrap(), [foto, video]);
        for (id, at) in [(foto, 1_000), (video, 2_000)] {
            lib.conn
                .execute("UPDATE photos SET trashed_at = ?2 WHERE id = ?1", [id, at])
                .unwrap();
        }
        let movidas = lib.restore_from_trash_in(&[foto], Alcance::Pila).unwrap();
        assert_eq!(movidas.changed, [foto, video]);
        assert!(dato(&lib, video, "trashed_at").is_none());
        lib.deshacer_movidas(&movidas).unwrap();
        // Cada uno vuelve con su fecha de envío (spec 015).
        assert_eq!(dato(&lib, foto, "trashed_at"), Some(1_000));
        assert_eq!(dato(&lib, video, "trashed_at"), Some(2_000));
    }

    #[test]
    fn favoritos_albumes_y_etiquetas_no_tocan_el_video() {
        let (_dir, mut lib) = library();
        let (foto, video, _) = live_photo(&lib);
        assert_eq!(lib.set_favorite(&[foto], true).unwrap(), [foto]);
        assert_eq!(dato(&lib, video, "favorite"), Some(0));
        let album = lib.create_album("Viaje").unwrap();
        assert_eq!(lib.add_to_album(album, &[foto]).unwrap(), [foto]);
        let tag = lib.create_tag("playa").unwrap().id;
        assert_eq!(lib.add_tag(&[foto], tag).unwrap(), [foto]);
        let en = |sql: &str| -> i64 { lib.conn.query_row(sql, [video], |r| r.get(0)).unwrap() };
        assert_eq!(
            en("SELECT count(*) FROM album_photos WHERE photo_id = ?1"),
            0
        );
        assert_eq!(en("SELECT count(*) FROM photo_tags WHERE photo_id = ?1"), 0);
    }

    #[test]
    fn una_live_photo_en_una_pila_lleva_su_video_y_el_video_no_entra_en_la_pila() {
        let (_dir, mut lib) = library();
        let (foto, video, otra) = live_photo(&lib);
        lib.stack_photos(&[foto, otra]).unwrap();
        assert_eq!(dato(&lib, video, "stack_id"), None);
        // Desde la tarjeta de la pila: las dos fotos y el vídeo.
        let mut movidas = lib.send_to_trash_in(&[otra], Alcance::Pila).unwrap();
        movidas.changed.sort_unstable();
        assert_eq!(movidas.changed, [foto, video, otra]);
        assert_eq!(dato(&lib, video, "stack_id"), None);
        lib.deshacer_movidas(&movidas).unwrap();
        // Solo la foto de la Live Photo (visor): sale de la pila con su vídeo.
        let movidas = lib.set_archived_in(&[foto], true, Alcance::Foto).unwrap();
        assert_eq!(movidas.changed, [foto, video]);
        assert!(dato(&lib, otra, "archived_at").is_none());
        assert_eq!(dato(&lib, video, "stack_id"), None);
        lib.deshacer_movidas(&movidas).unwrap();
        assert!(dato(&lib, video, "archived_at").is_none());
        assert_eq!(dato(&lib, foto, "stack_id"), dato(&lib, otra, "stack_id"));
        assert!(dato(&lib, foto, "stack_id").is_some());
        // El recuento del aviso de borrado cuenta los tres archivos.
        assert_eq!(lib.expand_with_motion(&[otra]).unwrap().len(), 3);
        assert_eq!(lib.expand_stacks(&[otra]).unwrap().len(), 2);
    }

    // --- Exportar con el movimiento ---

    fn destino() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn nombres(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn originales(lib: &Library) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(lib.root.join("Originales"))
            .into_iter()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| (e.path().display().to_string(), fs::read(e.path()).unwrap()))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn exportar_una_live_photo_con_y_sin_su_video() {
        use crate::export::ExportSize;
        let (_dir, lib) = library();
        let foto = add(&lib, "Originales/IMG_1.HEIC", Some(b"foto heic"), false);
        let video = add(&lib, "Originales/IMG_1.MOV", Some(&mp4()), true);
        lib.conn
            .execute(
                "UPDATE photos SET live_photo_id = ?1 WHERE id = ?2",
                [foto, video],
            )
            .unwrap();
        let antes = originales(&lib);

        let sin = destino();
        lib.export_photo(foto, sin.path(), ExportSize::Original, false)
            .unwrap();
        assert_eq!(nombres(sin.path()), ["IMG_1.HEIC"]);

        let con = destino();
        fs::write(con.path().join("IMG_1.MOV"), b"ya estaba").unwrap();
        let ruta = lib
            .export_photo(foto, con.path(), ExportSize::Original, true)
            .unwrap();
        assert_eq!(ruta, con.path().join("IMG_1.HEIC"));
        // Mismas reglas de nombres: no pisa lo que ya había.
        assert_eq!(
            nombres(con.path()),
            ["IMG_1 (1).MOV", "IMG_1.HEIC", "IMG_1.MOV"]
        );
        assert_eq!(fs::read(con.path().join("IMG_1 (1).MOV")).unwrap(), mp4());
        assert_eq!(
            fs::read(con.path().join("IMG_1.MOV")).unwrap(),
            b"ya estaba"
        );
        assert_eq!(originales(&lib), antes);
    }

    #[test]
    fn exportar_una_foto_con_movimiento_saca_el_clip_aparte() {
        use crate::export::ExportSize;
        let (_dir, mut lib) = library();
        let (bytes, offset, length) = motion_photo();
        let foto = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        lib.live_pending().unwrap();
        assert_eq!(
            lib.embedded_clip(foto).unwrap(),
            Some((offset as u64, length as u64))
        );
        let antes = originales(&lib);

        let sin = destino();
        lib.export_photo(foto, sin.path(), ExportSize::Original, false)
            .unwrap();
        assert_eq!(nombres(sin.path()), ["PXL_1.MP.jpg"]);
        // Sin la casilla, la foto sale tal cual, con el clip dentro.
        assert_eq!(fs::read(sin.path().join("PXL_1.MP.jpg")).unwrap(), bytes);

        let con = destino();
        lib.export_photo(foto, con.path(), ExportSize::Original, true)
            .unwrap();
        assert_eq!(nombres(con.path()), ["PXL_1.MP.jpg", "PXL_1.MP.mp4"]);
        assert_eq!(
            fs::read(con.path().join("PXL_1.MP.mp4")).unwrap(),
            &bytes[offset..offset + length]
        );
        assert_eq!(originales(&lib), antes);

        // Separada, ya no tiene movimiento que exportar.
        lib.unlink_live(foto).unwrap();
        let separada = destino();
        lib.export_photo(foto, separada.path(), ExportSize::Original, true)
            .unwrap();
        assert_eq!(nombres(separada.path()), ["PXL_1.MP.jpg"]);
    }

    #[test]
    fn un_clip_quicktime_sale_como_mov() {
        use crate::export::ExportSize;
        let (_dir, lib) = library();
        let (mut bytes, offset, length) = motion_photo();
        bytes[offset + 8..offset + 12].copy_from_slice(b"qt  ");
        let foto = add(&lib, "Originales/foto.jpg", Some(&bytes), false);
        lib.conn
            .execute(
                "UPDATE photos SET motion_offset = ?2, motion_length = ?3 WHERE id = ?1",
                params![foto, offset as i64, length as i64],
            )
            .unwrap();
        let con = destino();
        lib.export_photo(foto, con.path(), ExportSize::Original, true)
            .unwrap();
        assert_eq!(nombres(con.path()), ["foto.jpg", "foto.mov"]);
        assert_eq!(
            fs::read(con.path().join("foto.mov")).unwrap(),
            &bytes[offset..offset + length]
        );
    }

    #[test]
    fn exportar_varias_con_y_sin_el_movimiento() {
        use std::sync::atomic::AtomicBool;

        use crate::export::ExportSize;
        use crate::export_many::export_many;
        let (_dir, mut lib) = library();
        let (bytes, offset, length) = motion_photo();
        let pixel = add(&lib, "Originales/PXL_1.MP.jpg", Some(&bytes), false);
        let foto = add(&lib, "Originales/IMG_1.HEIC", Some(b"foto heic"), false);
        let video = add(&lib, "Originales/IMG_1.MOV", Some(&mp4()), true);
        lib.live_pending().unwrap();
        lib.conn
            .execute(
                "UPDATE photos SET live_photo_id = ?1 WHERE id = ?2",
                [foto, video],
            )
            .unwrap();
        let antes = originales(&lib);
        let items = lib.export_items(&[pixel, foto]).unwrap();
        assert_eq!(items.len(), 2, "el vídeo no es una foto más del lote");
        let nada = AtomicBool::new(false);

        let sin = destino();
        let r = export_many(
            &lib.root,
            &items,
            sin.path(),
            ExportSize::Original,
            false,
            &nada,
            |_| {},
        )
        .unwrap();
        assert_eq!(r.saved, 2);
        assert_eq!(nombres(sin.path()), ["IMG_1.HEIC", "PXL_1.MP.jpg"]);

        let con = destino();
        let r = export_many(
            &lib.root,
            &items,
            con.path(),
            ExportSize::Original,
            true,
            &nada,
            |_| {},
        )
        .unwrap();
        assert_eq!(r.saved, 2);
        assert!(r.skipped.is_empty());
        assert_eq!(
            nombres(con.path()),
            ["IMG_1.HEIC", "IMG_1.MOV", "PXL_1.MP.jpg", "PXL_1.MP.mp4"]
        );
        assert_eq!(
            fs::read(con.path().join("PXL_1.MP.mp4")).unwrap(),
            &bytes[offset..offset + length]
        );
        assert_eq!(fs::read(con.path().join("IMG_1.MOV")).unwrap(), mp4());
        assert_eq!(originales(&lib), antes);
    }
}
