//! Comprobar la biblioteca (spec 022): lee cada original y recalcula su
//! huella BLAKE3 para encontrar archivos dañados o que faltan.
//!
//! Solo lee y apunta: no borra, mueve, renombra ni repara nada, y los
//! originales se abren únicamente para leerlos. Lo que escribe es la base
//! (`verified_at`, `verify_problem`) y `.mnemos/comprobacion.json`, con la
//! vuelta en curso, para poder cancelar y retomar.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::Result;
use crate::files::{is_hidden, unix_secs};
use crate::index::FileError;
use crate::library::{DATA_DIR, Library, ORIGINALS_DIR};
use crate::missing::{Relocated, relocate_extras};
use crate::paths::RelPath;

/// Archivo con la vuelta en curso, dentro de `.mnemos/`.
const ROUND_FILE: &str = "comprobacion.json";
/// Mayor `comprobacion.json` que se lee: 64 KiB. Solo guarda la vuelta en
/// curso, dos fechas que no llegan a 128 bytes ni con los números más largos
/// (lo comprueba una prueba); lo que falta o está dañado va en la base, no
/// aquí. El tope deja sitio de sobra para campos nuevos y leerlo entero no
/// cuesta nada. Uno mayor no lo ha escrito MNEMOS: se trata como si no
/// existiera.
const MAX_ROUND_FILE: u64 = 64 * 1024;
/// Fotos que se piden a la base de una vez.
const BLOCK: i64 = 200;
/// Se guarda lo hecho cada tantas fotos o cada tanto tiempo.
const FLUSH_EVERY: usize = 50;
const FLUSH_AFTER: Duration = Duration::from_secs(2);
/// Se avisa del avance dentro de un archivo grande como mucho a este ritmo.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// Tamaño de lectura: entre bloque y bloque se mira si hay que cancelar.
const READ_BLOCK: usize = 1024 * 1024;

/// Opciones de [`Library::verify`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VerifyOptions {
    /// Empezar una vuelta nueva aunque haya una a medias.
    pub restart: bool,
}

/// Avance de la comprobación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifyProgress {
    /// Fotos ya comprobadas en esta vuelta, también las de ejecuciones
    /// anteriores que se cancelaron.
    pub checked: u64,
    /// Fotos y vídeos de la biblioteca.
    pub total: u64,
    /// Bytes leídos en esta ejecución.
    pub bytes_read: u64,
    /// Bytes que hay que leer en esta ejecución (lo que falta de la vuelta).
    pub bytes_total: u64,
    /// Tiempo restante estimado con la velocidad de lectura de esta
    /// ejecución; `None` mientras no se pueda calcular.
    pub eta: Option<Duration>,
}

/// Vuelta de comprobación guardada en `.mnemos/comprobacion.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyRound {
    /// Segundos Unix en que empezó la vuelta.
    pub started_at: i64,
    /// Segundos Unix en que terminó; `None` si quedó a medias.
    pub finished_at: Option<i64>,
}

/// Lo que dejó la última vuelta de comprobación, para enseñarlo sin volver a
/// leer los originales (spec 022, Ajustes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyOverview {
    pub round: VerifyRound,
    /// Fotos y vídeos de la biblioteca.
    pub total: u64,
    /// Comprobados en esa vuelta.
    pub checked: u64,
    pub damaged: u64,
    pub missing: u64,
    /// Solo con la vuelta terminada: se calcula mirando `Originales/`.
    pub extra: Vec<RelPath>,
}

/// Resultado de una comprobación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    /// Dañados: la huella no coincide con `content_hash`.
    pub damaged: Vec<RelPath>,
    /// Que faltan: el archivo no está en su ruta.
    pub missing: Vec<RelPath>,
    /// Que sobran: archivos de `Originales/` que no están en la base.
    pub extra: Vec<RelPath>,
    /// Fotos que faltaban y estaban en otra ruta: un archivo que sobraba con
    /// su huella y su tamaño, sin más candidatos (decisión 012). Ya no salen
    /// en `missing` ni en `extra`.
    pub relocated: Vec<Relocated>,
    /// Archivos que no se pudieron comprobar. No cuentan como dañados.
    pub errors: Vec<FileError>,
    /// La comprobación se detuvo antes de terminar; lo hecho queda guardado.
    pub cancelled: bool,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// Resultado de comprobar una foto.
enum Outcome {
    Good,
    Damaged,
    Missing,
}

/// Cómo acaba la lectura de un original.
enum Hashed {
    Hash(String),
    Cancelled,
}

impl Library {
    /// Vuelta de comprobación guardada, si hay alguna. Con `finished_at` a
    /// `None` quedó a medias y se puede continuar.
    pub fn verify_status(&self) -> Result<Option<VerifyRound>> {
        Ok(read_round(&self.root))
    }

    /// Resumen de la última vuelta guardada, o `None` si nunca se comprobó.
    /// Solo lee la base y, con la vuelta terminada, lista `Originales/`.
    pub fn verify_overview(&self) -> Result<Option<VerifyOverview>> {
        let Some(round) = read_round(&self.root) else {
            return Ok(None);
        };
        let (total, checked, damaged, missing) = self.conn.query_row(
            "SELECT count(*),
                    count(*) FILTER (WHERE verified_at >= ?1),
                    count(*) FILTER (WHERE verify_problem = 'danada'),
                    count(*) FILTER (WHERE verify_problem = 'falta')
             FROM photos",
            [round.started_at],
            |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, i64>(2)? as u64,
                    r.get::<_, i64>(3)? as u64,
                ))
            },
        )?;
        let finished = round.finished_at.is_some();
        let extra = if finished {
            find_extra(&self.conn, &self.root, &mut Vec::new())?
        } else {
            Vec::new()
        };
        Ok(Some(VerifyOverview {
            round,
            total,
            // Las que no cuadran no llevan `verified_at`; en una vuelta
            // terminada se han mirado todas.
            checked: if finished { total } else { checked },
            damaged,
            missing,
            extra,
        }))
    }

    /// Comprueba todas las fotos y vídeos de la base, también los de la
    /// Papelera y los archivados.
    ///
    /// Sin `restart` continúa la vuelta a medias, si la hay, con las fotos
    /// que aún no tienen comprobación de esa vuelta. `cancel` se mira entre
    /// bloques de lectura; la foto que se estaba leyendo no se marca. Si
    /// `Originales/` deja de ser legible (disco desenchufado) cuenta como
    /// cancelar y no se marca ninguna foto como «falta». `progress` se llama
    /// tras cada foto.
    pub fn verify(
        &mut self,
        opts: VerifyOptions,
        cancel: &AtomicBool,
        mut progress: impl FnMut(&VerifyProgress),
    ) -> Result<VerifyReport> {
        let root = self.root.clone();
        let mut round = match read_round(&root) {
            Some(r) if r.finished_at.is_none() && !opts.restart => r,
            _ => {
                if !originals_readable(&root) {
                    return Ok(cancelled_without_writing());
                }
                let round = new_round(&self.conn)?;
                write_round(&root, &round)?;
                round
            }
        };
        let started = round.started_at;
        if !originals_readable(&root) {
            return self.report(round, true, Vec::new());
        }

        let (total, done, bytes_total) = self.conn.query_row(
            "SELECT count(*),
                    count(*) FILTER (WHERE verified_at >= ?1),
                    coalesce(sum(size_bytes) FILTER (WHERE verified_at IS NULL OR verified_at < ?1), 0)
             FROM photos",
            [started],
            |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, i64>(2)? as u64,
                ))
            },
        )?;

        let began = Instant::now();
        let mut state = Run {
            checked: done,
            total,
            bytes_read: 0,
            bytes_total,
            began,
            last_progress: began,
        };
        let mut errors = Vec::new();
        let mut batch: Vec<(i64, Outcome)> = Vec::new();
        let mut last_flush = Instant::now();
        let mut last_id = 0_i64;
        let mut cancelled = false;

        'blocks: loop {
            let block = pending_block(&self.conn, last_id, started)?;
            if block.is_empty() {
                break;
            }
            for (id, rel, hash) in block {
                last_id = id;
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break 'blocks;
                }
                let outcome = match check_photo(
                    &root,
                    &rel,
                    hash.as_deref(),
                    cancel,
                    &mut state,
                    &mut progress,
                ) {
                    Check::Done(outcome) => outcome,
                    Check::Error(message) => {
                        errors.push(FileError::new(Path::new(&rel), message));
                        state.checked += 1;
                        progress(&state.snapshot());
                        continue;
                    }
                    // Sin disco no se puede saber qué falta de verdad: cuenta
                    // como cancelar.
                    Check::Cancelled | Check::Unplugged => {
                        cancelled = true;
                        break 'blocks;
                    }
                };
                batch.push((id, outcome));
                state.checked += 1;
                progress(&state.snapshot());
                if batch.len() >= FLUSH_EVERY || last_flush.elapsed() >= FLUSH_AFTER {
                    flush(&mut self.conn, &mut batch, started)?;
                    last_flush = Instant::now();
                }
            }
        }

        if cancelled && !originals_readable(&root) {
            // Disco desenchufado: se guarda lo que ya estaba comprobado si
            // aún se puede y no se escribe nada más.
            let _ = flush(&mut self.conn, &mut batch, started);
            return self.report(round, true, errors);
        }
        flush(&mut self.conn, &mut batch, started)?;
        // «Que sobran» solo sale de una vuelta completa y no se guarda: la
        // vuelta que termina la calcula con lo que hay en ese momento.
        // Las que faltan y están en otra ruta se reubican, también solo al
        // terminar la vuelta: hace falta la lista completa de las que faltan.
        let (extra, relocated) = if cancelled {
            (Vec::new(), Vec::new())
        } else {
            round.finished_at = Some(now().max(started));
            write_round(&root, &round)?;
            let mut extra = find_extra(&self.conn, &root, &mut errors)?;
            let relocated = if originals_readable(&root) {
                let at = now().max(started);
                relocate_extras(&mut self.conn, &root, &mut extra, &mut errors, at)?
            } else {
                Vec::new()
            };
            (extra, relocated)
        };
        progress(&state.snapshot());
        let mut report = self.report(round, cancelled, errors)?;
        report.extra = extra;
        report.relocated = relocated;
        Ok(report)
    }

    /// Listas finales, que salen de la base.
    fn report(
        &self,
        round: VerifyRound,
        cancelled: bool,
        errors: Vec<FileError>,
    ) -> Result<VerifyReport> {
        let list = |problem: &str| -> Result<Vec<RelPath>> {
            let mut stmt = self.conn.prepare(
                "SELECT rel_path FROM photos WHERE verify_problem = ?1 ORDER BY rel_path",
            )?;
            let rows = stmt.query_map([problem], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for rel in rows {
                out.push(RelPath::new(&rel?)?);
            }
            Ok(out)
        };
        Ok(VerifyReport {
            damaged: list("danada")?,
            missing: list("falta")?,
            extra: Vec::new(),
            relocated: Vec::new(),
            errors,
            cancelled,
            started_at: round.started_at,
            finished_at: round.finished_at,
        })
    }
}

/// Nombres de archivos del sistema que no cuentan como «sobran».
fn is_system_file(name: &str) -> bool {
    name.starts_with("._")
        || name == ".DS_Store"
        || name.eq_ignore_ascii_case("Thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
}

/// Archivos de `Originales/` que no están en la base, sin contar los ocultos
/// ni los del sistema. Un solo recorrido contra un conjunto de rutas.
fn find_extra(conn: &Connection, root: &Path, errors: &mut Vec<FileError>) -> Result<Vec<RelPath>> {
    let mut known = HashSet::new();
    let mut stmt = conn.prepare("SELECT rel_path FROM photos")?;
    for rel in stmt.query_map([], |r| r.get::<_, String>(0))? {
        known.insert(rel?);
    }
    let walker = WalkDir::new(root.join(ORIGINALS_DIR))
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_hidden(e));
    let mut extra = Vec::new();
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                let path = err.path().unwrap_or(root).to_owned();
                errors.push(FileError::new(&path, err));
                continue;
            }
        };
        if !entry.file_type().is_file() || is_system_file(&entry.file_name().to_string_lossy()) {
            continue;
        }
        match RelPath::from_absolute(root, entry.path()) {
            Ok(rel) if !known.contains(rel.as_str()) => extra.push(rel),
            Ok(_) => {}
            Err(err) => errors.push(FileError::new(entry.path(), err)),
        }
    }
    extra.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    Ok(extra)
}

/// Contadores de la ejecución en curso.
struct Run {
    checked: u64,
    total: u64,
    bytes_read: u64,
    bytes_total: u64,
    began: Instant,
    last_progress: Instant,
}

impl Run {
    fn snapshot(&self) -> VerifyProgress {
        let secs = self.began.elapsed().as_secs_f64();
        let eta = if self.bytes_read > 0 && secs > 0.0 {
            let rate = self.bytes_read as f64 / secs;
            let left = self.bytes_total.saturating_sub(self.bytes_read) as f64;
            Some(Duration::from_secs_f64(left / rate))
        } else {
            None
        };
        VerifyProgress {
            checked: self.checked,
            total: self.total,
            bytes_read: self.bytes_read,
            bytes_total: self.bytes_total,
            eta,
        }
    }
}

enum Check {
    Done(Outcome),
    /// No se pudo comprobar; no cuenta como dañada ni se marca.
    Error(String),
    Cancelled,
    Unplugged,
}

fn check_photo(
    root: &Path,
    rel: &str,
    hash: Option<&str>,
    cancel: &AtomicBool,
    state: &mut Run,
    progress: &mut impl FnMut(&VerifyProgress),
) -> Check {
    let path = match RelPath::new(rel) {
        Ok(rel) => rel.to_path(root),
        Err(e) => return Check::Error(e.to_string()),
    };
    // Solo un archivo normal: un original cambiado por un FIFO dejaría la
    // comprobación esperando, y un enlace llevaría a otro archivo. Los dos
    // salen como ilegibles, no como que faltan.
    let file = match mnemos_imaging::open_regular(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return if originals_readable(root) {
                Check::Done(Outcome::Missing)
            } else {
                Check::Unplugged
            };
        }
        Err(e) => return Check::Error(e.to_string()),
    };
    let Some(expected) = hash else {
        return Check::Error("la foto no tiene huella guardada".to_owned());
    };
    match hash_counting(file, cancel, state, progress) {
        Ok(Hashed::Hash(actual)) if actual == expected => Check::Done(Outcome::Good),
        Ok(Hashed::Hash(_)) => Check::Done(Outcome::Damaged),
        Ok(Hashed::Cancelled) => Check::Cancelled,
        // Error de lectura del disco (EIO): el archivo está dañado.
        Err(e) if is_io_damage(&e) => Check::Done(Outcome::Damaged),
        Err(_) if !originals_readable(root) => Check::Unplugged,
        Err(e) => Check::Error(e.to_string()),
    }
}

fn is_io_damage(e: &io::Error) -> bool {
    e.raw_os_error() == Some(5)
}

/// BLAKE3 del archivo leyéndolo por bloques de 1 MiB, contando los bytes y
/// mirando `cancel` entre bloque y bloque.
fn hash_counting(
    mut file: File,
    cancel: &AtomicBool,
    state: &mut Run,
    progress: &mut impl FnMut(&VerifyProgress),
) -> io::Result<Hashed> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0_u8; READ_BLOCK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Hashed::Cancelled);
        }
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buf[..n]);
        state.bytes_read += n as u64;
        if state.last_progress.elapsed() >= PROGRESS_EVERY {
            state.last_progress = Instant::now();
            progress(&state.snapshot());
        }
    }
    Ok(Hashed::Hash(hasher.finalize().to_hex().to_string()))
}

/// `Originales/` existe y se puede listar. Si no, el disco no está.
fn originals_readable(root: &Path) -> bool {
    fs::read_dir(root.join(ORIGINALS_DIR)).is_ok()
}

fn pending_block(
    conn: &Connection,
    after: i64,
    started: i64,
) -> Result<Vec<(i64, String, Option<String>)>> {
    let mut stmt = conn.prepare(
        "SELECT id, rel_path, content_hash FROM photos
         WHERE id > ?1 AND (verified_at IS NULL OR verified_at < ?2)
         ORDER BY id LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![after, started, BLOCK], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Guarda lo comprobado en una transacción. Cuadra: `verified_at` y sin
/// problema. No cuadra: solo `verify_problem`.
fn flush(conn: &mut Connection, batch: &mut Vec<(i64, Outcome)>, started: i64) -> Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let at = now().max(started);
    let tx = conn.transaction()?;
    {
        let mut good = tx.prepare_cached(
            "UPDATE photos SET verified_at = ?2, verify_problem = NULL WHERE id = ?1",
        )?;
        let mut bad = tx.prepare_cached("UPDATE photos SET verify_problem = ?2 WHERE id = ?1")?;
        for (id, outcome) in batch.iter() {
            match outcome {
                Outcome::Good => good.execute(params![id, at])?,
                Outcome::Damaged => bad.execute(params![id, "danada"])?,
                Outcome::Missing => bad.execute(params![id, "falta"])?,
            };
        }
    }
    tx.commit()?;
    batch.clear();
    Ok(())
}

fn now() -> i64 {
    unix_secs(SystemTime::now())
}

/// Vuelta nueva. Empieza después de cualquier comprobación anterior, aunque
/// sea en el mismo segundo, para que nada parezca ya comprobado.
fn new_round(conn: &Connection) -> Result<VerifyRound> {
    let last: i64 = conn.query_row(
        "SELECT coalesce(max(verified_at), 0) FROM photos",
        [],
        |r| r.get(0),
    )?;
    Ok(VerifyRound {
        started_at: now().max(last + 1),
        finished_at: None,
    })
}

fn cancelled_without_writing() -> VerifyReport {
    VerifyReport {
        damaged: Vec::new(),
        missing: Vec::new(),
        extra: Vec::new(),
        relocated: Vec::new(),
        errors: Vec::new(),
        cancelled: true,
        started_at: now(),
        finished_at: None,
    }
}

/// Vuelta guardada. Si el archivo no está, no es un archivo normal (un FIFO
/// dejaría la comprobación esperando), pasa de [`MAX_ROUND_FILE`] o está
/// dañado, es como si no hubiera ninguna: la comprobación empieza de cero.
fn read_round(root: &Path) -> Option<VerifyRound> {
    let path = root.join(DATA_DIR).join(ROUND_FILE);
    let bytes = mnemos_imaging::read_regular_limited(&path, MAX_ROUND_FILE).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Escribe la vuelta en un temporal y lo mueve a su sitio, para que nunca
/// quede a medias.
fn write_round(root: &Path, round: &VerifyRound) -> Result<()> {
    let dest = root.join(DATA_DIR).join(ROUND_FILE);
    let part = root.join(DATA_DIR).join(format!("{ROUND_FILE}.part"));
    fs::write(&part, serde_json::to_vec(round).map_err(io::Error::other)?)?;
    fs::rename(&part, &dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Biblioteca con fotos de contenido conocido: (ruta, contenido).
    fn biblioteca(fotos: &[(&str, &[u8])]) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for (rel, bytes) in fotos {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            lib.conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, content_hash)
                     VALUES (?1, ?2, 1, 1, ?3)",
                    params![rel, bytes.len() as i64, blake3::hash(bytes).to_hex().to_string()],
                )
                .unwrap();
        }
        (dir, lib)
    }

    fn nunca() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn problema(lib: &Library, rel: &str) -> Option<String> {
        lib.conn
            .query_row(
                "SELECT verify_problem FROM photos WHERE rel_path = ?1",
                [rel],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn rels(v: &[RelPath]) -> Vec<&str> {
        v.iter().map(RelPath::as_str).collect()
    }

    #[test]
    fn encuentra_los_danados_y_los_que_faltan() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/a.jpg", b"aaaa"),
            ("Originales/b.jpg", b"bbbb"),
            ("Originales/c.jpg", b"cccc"),
        ]);
        fs::write(dir.path().join("Originales/b.jpg"), b"bbbX").unwrap();
        fs::remove_file(dir.path().join("Originales/c.jpg")).unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(!r.cancelled);
        assert!(r.finished_at.is_some());
        assert_eq!(rels(&r.damaged), ["Originales/b.jpg"]);
        assert_eq!(rels(&r.missing), ["Originales/c.jpg"]);
        assert!(r.extra.is_empty() && r.errors.is_empty());
        // La buena queda comprobada y las malas no.
        let verified: Vec<Option<i64>> = ["a", "b", "c"]
            .iter()
            .map(|n| {
                lib.conn
                    .query_row(
                        "SELECT verified_at FROM photos WHERE rel_path = ?1",
                        [format!("Originales/{n}.jpg")],
                        |r| r.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert!(verified[0].is_some() && verified[1].is_none() && verified[2].is_none());
        let ronda = lib.verify_status().unwrap().unwrap();
        assert_eq!(ronda.started_at, r.started_at);
        assert_eq!(ronda.finished_at, r.finished_at);
    }

    #[test]
    fn cancelar_y_retomar_no_relee_lo_comprobado() {
        let fotos: Vec<(String, Vec<u8>)> = (0..6)
            .map(|i| (format!("Originales/{i}.jpg"), vec![i as u8; 100]))
            .collect();
        let refs: Vec<(&str, &[u8])> = fotos
            .iter()
            .map(|(r, b)| (r.as_str(), b.as_slice()))
            .collect();
        let (dir, mut lib) = biblioteca(&refs);
        fs::write(dir.path().join("Originales/4.jpg"), b"roto").unwrap();

        let cancel = AtomicBool::new(false);
        let r = lib
            .verify(VerifyOptions::default(), &cancel, |p| {
                if p.checked == 3 {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(r.cancelled);
        assert!(r.finished_at.is_none());
        let ronda = lib.verify_status().unwrap().unwrap();
        assert_eq!(ronda.finished_at, None);
        assert_eq!(ronda.started_at, r.started_at);

        let ultimo = Cell::new(None);
        let r2 = lib
            .verify(VerifyOptions::default(), &nunca(), |p| {
                ultimo.set(Some(p.clone()));
            })
            .unwrap();
        let p = ultimo.take().unwrap();
        assert!(!r2.cancelled);
        assert_eq!(r2.started_at, r.started_at, "continúa la misma vuelta");
        // Solo se leen las 3 que faltaban: 3 × 100 bytes según la base, y
        // 100 + 100 + 4 bytes reales (la tercera se cambió por una rota).
        assert_eq!(p.bytes_total, 300);
        assert_eq!(p.bytes_read, 204);
        assert_eq!((p.checked, p.total), (6, 6));
        assert_eq!(rels(&r2.damaged), ["Originales/4.jpg"]);
    }

    #[test]
    fn empezar_de_nuevo_lo_comprueba_todo() {
        let (_dir, mut lib) =
            biblioteca(&[("Originales/a.jpg", b"aaaa"), ("Originales/b.jpg", b"bb")]);
        let r1 = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(r1.finished_at.is_some());

        let leidos = Cell::new(0);
        let r2 = lib
            .verify(VerifyOptions { restart: true }, &nunca(), |p| {
                leidos.set(p.bytes_read);
            })
            .unwrap();
        assert_eq!(leidos.get(), 6);
        assert!(r2.started_at > r1.started_at);
        assert!(!r2.cancelled);

        // Sin `restart` y con la vuelta terminada, también empieza otra.
        let leidos = Cell::new(0);
        lib.verify(VerifyOptions::default(), &nunca(), |p| {
            leidos.set(p.bytes_read);
        })
        .unwrap();
        assert_eq!(leidos.get(), 6);
    }

    #[test]
    fn restaurar_el_archivo_deja_la_foto_limpia() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let path = dir.path().join("Originales/a.jpg");
        fs::write(&path, b"zzzz").unwrap();
        lib.verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(
            problema(&lib, "Originales/a.jpg").as_deref(),
            Some("danada")
        );

        fs::remove_file(&path).unwrap();
        lib.verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(problema(&lib, "Originales/a.jpg").as_deref(), Some("falta"));

        fs::write(&path, b"aaaa").unwrap();
        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(problema(&lib, "Originales/a.jpg"), None);
        assert!(r.damaged.is_empty() && r.missing.is_empty());
    }

    #[test]
    fn comprueba_la_papelera_y_las_fotos_ocultas_en_pilas() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/papelera.jpg", b"pppp"),
            ("Originales/oculta.jpg", b"oooo"),
            ("Originales/visible.jpg", b"vvvv"),
        ]);
        lib.conn
            .execute(
                "UPDATE photos SET trashed_at = 5 WHERE rel_path = 'Originales/papelera.jpg'",
                [],
            )
            .unwrap();
        lib.conn
            .execute_batch(
                "INSERT INTO stacks (id, cover_id, kind, created_at)
                     VALUES (1, (SELECT id FROM photos WHERE rel_path = 'Originales/visible.jpg'),
                             'manual', 1);
                 UPDATE photos SET stack_id = 1, stack_hidden = 1
                     WHERE rel_path = 'Originales/oculta.jpg';
                 UPDATE photos SET stack_id = 1
                     WHERE rel_path = 'Originales/visible.jpg';",
            )
            .unwrap();
        fs::write(dir.path().join("Originales/papelera.jpg"), b"rota").unwrap();
        fs::write(dir.path().join("Originales/oculta.jpg"), b"rota").unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(
            rels(&r.damaged),
            ["Originales/oculta.jpg", "Originales/papelera.jpg"]
        );
    }

    #[test]
    fn si_originales_desaparece_a_mitad_se_cancela_sin_marcar_faltas() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/a.jpg", b"aaaa"),
            ("Originales/b.jpg", b"bbbb"),
            ("Originales/c.jpg", b"cccc"),
        ]);
        let originales = dir.path().join("Originales");
        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |p| {
                if p.checked == 1 {
                    fs::remove_dir_all(&originales).unwrap();
                }
            })
            .unwrap();
        assert!(r.cancelled);
        assert!(r.missing.is_empty());
        for rel in ["a", "b", "c"] {
            assert_eq!(problema(&lib, &format!("Originales/{rel}.jpg")), None);
        }
        // La vuelta sigue abierta para retomarla al volver el disco.
        assert_eq!(lib.verify_status().unwrap().unwrap().finished_at, None);
    }

    #[test]
    fn sin_huella_guardada_va_a_errores_y_no_se_rellena() {
        let (_dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        lib.conn
            .execute("UPDATE photos SET content_hash = NULL", [])
            .unwrap();
        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].path, "Originales/a.jpg");
        assert!(r.damaged.is_empty() && r.missing.is_empty());
        let hash: Option<String> = lib
            .conn
            .query_row("SELECT content_hash FROM photos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(hash, None);
    }

    #[test]
    fn lista_alterado_borrado_y_anadido_a_mano() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/2024/a.jpg", b"aaaa"),
            ("Originales/2024/b.jpg", b"bbbb"),
            ("Originales/2024/c.jpg", b"cccc"),
        ]);
        let o = dir.path().join("Originales");
        fs::write(o.join("2024/b.jpg"), b"bbbX").unwrap();
        fs::remove_file(o.join("2024/c.jpg")).unwrap();
        fs::write(o.join("2024/nueva.jpg"), b"nnnn").unwrap();
        fs::write(o.join("suelto.txt"), b"x").unwrap();
        // Ocultos y del sistema no sobran, ni nada de `.mnemos/`.
        for nombre in [".DS_Store", "Thumbs.db", "desktop.ini", "._x", ".oculto"] {
            fs::write(o.join(nombre), b"x").unwrap();
            fs::write(o.join("2024").join(nombre), b"x").unwrap();
        }
        fs::write(dir.path().join(DATA_DIR).join("otro.bin"), b"x").unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(rels(&r.damaged), ["Originales/2024/b.jpg"]);
        assert_eq!(rels(&r.missing), ["Originales/2024/c.jpg"]);
        assert_eq!(
            rels(&r.extra),
            ["Originales/2024/nueva.jpg", "Originales/suelto.txt"]
        );
    }

    #[test]
    fn el_resumen_cuenta_la_ultima_vuelta() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/a.jpg", b"aaaa"),
            ("Originales/b.jpg", b"bbbb"),
            ("Originales/c.jpg", b"cccc"),
        ]);
        assert!(lib.verify_overview().unwrap().is_none());
        fs::write(dir.path().join("Originales/b.jpg"), b"bbbX").unwrap();
        fs::remove_file(dir.path().join("Originales/c.jpg")).unwrap();
        fs::write(dir.path().join("Originales/d.jpg"), b"dddd").unwrap();
        lib.verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();

        let o = lib.verify_overview().unwrap().unwrap();
        assert_eq!((o.total, o.checked, o.damaged, o.missing), (3, 3, 1, 1));
        assert!(o.round.finished_at.is_some());
        assert_eq!(rels(&o.extra), ["Originales/d.jpg"]);
    }

    #[test]
    fn el_resumen_de_una_vuelta_a_medias_no_lista_los_que_sobran() {
        let (dir, mut lib) =
            biblioteca(&[("Originales/a.jpg", b"aaaa"), ("Originales/b.jpg", b"bbbb")]);
        fs::write(dir.path().join("Originales/d.jpg"), b"dddd").unwrap();
        let parar = AtomicBool::new(false);
        lib.verify(VerifyOptions::default(), &parar, |p| {
            if p.checked >= 1 {
                parar.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        let o = lib.verify_overview().unwrap().unwrap();
        assert!(o.round.finished_at.is_none());
        assert_eq!((o.total, o.checked), (2, 1));
        assert!(o.extra.is_empty());
    }

    #[test]
    fn si_se_cancela_no_se_calculan_los_que_sobran() {
        let (dir, mut lib) =
            biblioteca(&[("Originales/a.jpg", b"aaaa"), ("Originales/b.jpg", b"bbbb")]);
        fs::write(dir.path().join("Originales/nueva.jpg"), b"nnnn").unwrap();
        let cancel = AtomicBool::new(false);
        let r = lib
            .verify(VerifyOptions::default(), &cancel, |p| {
                if p.checked == 1 {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(r.cancelled && r.extra.is_empty());
        // La vuelta que se completa al retomar sí los lista.
        let r2 = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(rels(&r2.extra), ["Originales/nueva.jpg"]);
    }

    #[test]
    fn no_toca_los_originales() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let path = dir.path().join("Originales/a.jpg");
        let antes = fs::metadata(&path).unwrap().modified().unwrap();
        lib.verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"aaaa");
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), antes);
    }

    fn id_de(lib: &Library, rel: &str) -> Option<i64> {
        use rusqlite::OptionalExtension;
        lib.conn
            .query_row("SELECT id FROM photos WHERE rel_path = ?1", [rel], |r| {
                r.get(0)
            })
            .optional()
            .unwrap()
    }

    #[test]
    fn reubica_la_que_falta_si_sobra_un_archivo_con_su_huella() {
        let (dir, mut lib) =
            biblioteca(&[("Originales/a.jpg", b"aaaa"), ("Originales/b.jpg", b"bbbb")]);
        let id = id_de(&lib, "Originales/a.jpg").unwrap();
        let o = dir.path().join("Originales");
        fs::create_dir_all(o.join("2024")).unwrap();
        fs::rename(o.join("a.jpg"), o.join("2024/a.jpg")).unwrap();
        // Del mismo tamaño pero con otra huella: se lee y no es pareja.
        fs::write(o.join("otra.jpg"), b"zzzz").unwrap();
        // Uno que no es foto ni vídeo no se lee.
        fs::write(o.join("notas.txt"), b"aaaa").unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert_eq!(r.relocated.len(), 1);
        assert_eq!(
            (
                r.relocated[0].id,
                r.relocated[0].from.as_str(),
                r.relocated[0].to.as_str()
            ),
            (id, "Originales/a.jpg", "Originales/2024/a.jpg")
        );
        assert!(r.missing.is_empty(), "{:?}", r.missing);
        assert_eq!(
            rels(&r.extra),
            ["Originales/notas.txt", "Originales/otra.jpg"]
        );
        assert_eq!(id_de(&lib, "Originales/2024/a.jpg"), Some(id));
        assert_eq!(problema(&lib, "Originales/2024/a.jpg"), None);
        // Queda comprobada, y el resumen ya no cuenta ninguna que falte.
        let o = lib.verify_overview().unwrap().unwrap();
        assert_eq!((o.missing, o.checked, o.total), (0, 2, 2));
        assert_eq!(o.extra.len(), 2);
    }

    #[test]
    fn con_dos_archivos_que_sobran_iguales_no_reubica() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let o = dir.path().join("Originales");
        fs::rename(o.join("a.jpg"), o.join("x.jpg")).unwrap();
        fs::write(o.join("y.jpg"), b"aaaa").unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(r.relocated.is_empty());
        assert_eq!(rels(&r.missing), ["Originales/a.jpg"]);
        assert_eq!(rels(&r.extra), ["Originales/x.jpg", "Originales/y.jpg"]);
    }

    #[test]
    fn con_otra_fila_con_la_misma_huella_no_reubica() {
        let (dir, mut lib) = biblioteca(&[
            ("Originales/a.jpg", b"aaaa"),
            ("Originales/copia.jpg", b"aaaa"),
        ]);
        let o = dir.path().join("Originales");
        fs::rename(o.join("a.jpg"), o.join("x.jpg")).unwrap();

        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(r.relocated.is_empty());
        assert_eq!(rels(&r.missing), ["Originales/a.jpg"]);
        assert_eq!(rels(&r.extra), ["Originales/x.jpg"]);
    }

    /// Fotos sin comprobar de esta vuelta: ni bien ni con problema.
    fn sin_marcar(lib: &Library, rel: &str) -> bool {
        lib.conn
            .query_row(
                "SELECT verified_at IS NULL AND verify_problem IS NULL
                 FROM photos WHERE rel_path = ?1",
                [rel],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// Un original cambiado por un FIFO después de indexarlo no deja la
    /// comprobación esperando: no se puede leer, pero no falta.
    #[cfg(unix)]
    #[test]
    fn un_original_cambiado_por_un_fifo_no_bloquea_la_comprobacion() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let (dir, mut lib) =
            biblioteca(&[("Originales/a.jpg", b"aaaa"), ("Originales/b.jpg", b"bbbb")]);
        let b = dir.path().join("Originales/b.jpg");
        fs::remove_file(&b).unwrap();
        if mkfifo(&b).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        let (r, lib) = sin_bloquearse(move || {
            let r = lib
                .verify(VerifyOptions::default(), &nunca(), |_| {})
                .unwrap();
            (r, lib)
        });
        assert!(!r.cancelled);
        assert!(r.missing.is_empty() && r.damaged.is_empty());
        assert_eq!(r.errors.len(), 1);
        assert!(r.errors[0].path.ends_with("b.jpg"), "{:?}", r.errors);
        assert!(sin_marcar(&lib, "Originales/b.jpg"));
        assert!(!sin_marcar(&lib, "Originales/a.jpg"));
    }

    /// Un enlace simbólico en el sitio de un original no se sigue, aunque
    /// apunte a un archivo con el mismo contenido: no cuenta como bien.
    #[cfg(unix)]
    #[test]
    fn un_original_cambiado_por_un_enlace_no_se_sigue() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let a = dir.path().join("Originales/a.jpg");
        let fuera = dir.path().join("fuera.jpg");
        fs::rename(&a, &fuera).unwrap();
        std::os::unix::fs::symlink(&fuera, &a).unwrap();
        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(r.missing.is_empty() && r.damaged.is_empty());
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert!(sin_marcar(&lib, "Originales/a.jpg"));
    }

    fn vuelta_a_medias(dir: &Path) -> String {
        let round = VerifyRound {
            started_at: 5,
            finished_at: None,
        };
        let json = serde_json::to_string(&round).unwrap();
        // Se lee bien mientras no pase del tope.
        fs::write(dir.join(DATA_DIR).join(ROUND_FILE), &json).unwrap();
        assert_eq!(read_round(dir), Some(round));
        json
    }

    /// La comprobación empezó de cero: la vuelta guardada es otra.
    fn empieza_de_cero(lib: &mut Library) {
        let r = lib
            .verify(VerifyOptions::default(), &nunca(), |_| {})
            .unwrap();
        assert!(!r.cancelled);
        assert_ne!(r.started_at, 5);
        assert!(r.finished_at.is_some());
        assert_eq!(
            lib.verify_status().unwrap().unwrap().started_at,
            r.started_at
        );
    }

    /// Un `comprobacion.json` de más del tope no se lee, aunque empiece por
    /// una vuelta válida: la comprobación empieza de cero.
    #[test]
    fn una_vuelta_guardada_que_pasa_del_tope_no_se_lee() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let json = vuelta_a_medias(dir.path());
        let relleno = format!(
            "{json}{}",
            " ".repeat(MAX_ROUND_FILE as usize + 1 - json.len())
        );
        fs::write(dir.path().join(DATA_DIR).join(ROUND_FILE), relleno).unwrap();
        assert_eq!(lib.verify_status().unwrap(), None);
        assert_eq!(lib.verify_overview().unwrap(), None);
        empieza_de_cero(&mut lib);
    }

    /// Ni uno enorme y disperso: leerlo agotaría la memoria.
    #[test]
    fn una_vuelta_guardada_enorme_no_se_lee() {
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        vuelta_a_medias(dir.path());
        File::options()
            .write(true)
            .open(dir.path().join(DATA_DIR).join(ROUND_FILE))
            .unwrap()
            .set_len(64 << 30)
            .unwrap();
        assert_eq!(lib.verify_status().unwrap(), None);
        empieza_de_cero(&mut lib);
    }

    /// Ni un FIFO, que dejaría la comprobación esperando.
    #[cfg(unix)]
    #[test]
    fn una_vuelta_guardada_que_es_un_fifo_no_se_abre() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let (dir, mut lib) = biblioteca(&[("Originales/a.jpg", b"aaaa")]);
        let ruta = dir.path().join(DATA_DIR).join(ROUND_FILE);
        if mkfifo(&ruta).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        sin_bloquearse(move || {
            assert_eq!(lib.verify_status().unwrap(), None);
            empieza_de_cero(&mut lib);
        });
    }

    /// De dónde sale [`MAX_ROUND_FILE`]: la vuelta guardada son dos fechas y
    /// mide menos de 128 bytes incluso con los números más largos, así que el
    /// tope deja sitio para 500 veces lo que se guarda hoy.
    #[test]
    fn el_tope_de_la_vuelta_guardada_sobra() {
        let mayor = VerifyRound {
            started_at: i64::MIN,
            finished_at: Some(i64::MIN),
        };
        let bytes = serde_json::to_vec(&mayor).unwrap().len() as u64;
        assert!(bytes < 128, "{bytes}");
        const { assert!(MAX_ROUND_FILE >= 500 * 128) };
    }
}
