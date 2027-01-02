//! Miniaturas en disco y su cola de generación en segundo plano (spec 002).
//!
//! Cada miniatura se guarda en `.mnemos/miniaturas/v1/<ab>/<huella>.jpg`: al ir
//! por la huella, dos copias iguales comparten miniatura y mover o renombrar
//! una foto no obliga a regenerarla. Se escribe primero en `.mnemos/tmp/` y
//! luego se mueve a su sitio, así que un corte nunca deja una a medias.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use mnemos_imaging::recipe::Geometry;

use crate::db;
use crate::edits::StoredRecipe;
use crate::error::Result;
use crate::library::{DATA_DIR, DB_FILE, Library, TMP_DIR};
use crate::paths::{RelPath, is_content_hash};

/// Carpeta de las miniaturas, relativa a la raíz. `v1` cambia si cambia su
/// tamaño o su calidad, para regenerarlas todas.
pub const THUMBNAILS_DIR: &str = ".mnemos/miniaturas/v1";

/// 19 de diciembre de 2026 (UTC). Antes de #308, la interfaz podía guardar
/// como miniatura de vídeo un fotograma liso (verde o gris) que aún no estaba
/// listo. Solo se revisan las escritas antes: las de después ya se comprobaron
/// al sacarlas y no se vuelven a tirar, sea cual sea su color.
const FLAT_VIDEO_THUMBNAILS_UNTIL: Duration = Duration::from_secs(1_797_638_400);

/// Un JPEG liso del tamaño de una miniatura no llega a esto: lo que pese más
/// no hace falta ni leerlo.
const MAX_FLAT_THUMBNAIL: u64 = 16 * 1024;

/// Hilos por defecto: uno por núcleo, entre 2 y 4. Lo que más cuesta es
/// decodificar el JPEG, que va por núcleos; la lectura del disco va de una en
/// una (ver `Shared::reading`), así que un HDD no salta entre varios archivos
/// aunque haya más hilos.
pub fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4))
}

/// Foto cuya miniatura falta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailJob {
    pub photo_id: i64,
    pub rel_path: RelPath,
    pub content_hash: String,
    pub orientation: u16,
    /// Versión de la receta de edición que se ve (spec 009), o `None` si se
    /// ve el original. Cada versión tiene su propia miniatura.
    pub edit_version: Option<u32>,
}

impl ThumbnailJob {
    /// Ruta relativa de la miniatura que genera este trabajo, o `None` si
    /// su huella no es válida.
    pub fn rel_path_of_thumbnail(&self) -> Option<String> {
        thumbnail_rel_path_for(&self.content_hash, self.edit_version)
    }
}

/// Lo que pasa con cada trabajo de la cola.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ThumbnailEvent {
    /// La miniatura está lista. Lleva todas las fotos que la comparten.
    Ready { photo_ids: Vec<i64> },
    /// No se pudo generar y no se volverá a intentar hasta que cambie el archivo.
    Failed {
        photo_ids: Vec<i64>,
        message: String,
    },
    /// La cola se ha parado porque la biblioteca ya no está accesible, por
    /// ejemplo porque se desconectó el disco. Se reanuda abriéndola de nuevo.
    Stopped { message: String },
}

/// Resultado de generar una miniatura.
#[derive(Debug)]
pub enum Outcome {
    Written,
    AlreadyThere,
    /// El formato no tiene miniatura o la imagen está dañada.
    Failed(String),
}

/// Ruta relativa de la miniatura de una foto con esta huella, o `None` si
/// la huella no es válida (ver [`is_content_hash`]).
pub fn thumbnail_rel_path(content_hash: &str) -> Option<String> {
    thumbnail_rel_path_for(content_hash, None)
}

/// Ruta relativa de la miniatura de una huella tal como se ve: la del
/// original, o `<huella>-e<versión>.jpg` si se ve una versión editada (spec
/// 009). La del original se conserva siempre.
///
/// La huella viene de la base de datos, que no es de fiar: si no es válida,
/// devuelve `None` y no hay miniatura (nunca una ruta fuera de `.mnemos/`).
pub fn thumbnail_rel_path_for(content_hash: &str, edit_version: Option<u32>) -> Option<String> {
    if !is_content_hash(content_hash) {
        return None;
    }
    let prefix = &content_hash[..2];
    Some(match edit_version {
        Some(v) => format!("{THUMBNAILS_DIR}/{prefix}/{content_hash}-e{v}.jpg"),
        None => format!("{THUMBNAILS_DIR}/{prefix}/{content_hash}.jpg"),
    })
}

impl Library {
    /// Ruta absoluta de la miniatura de una foto con esta huella, o `None`
    /// si la huella no es válida.
    pub fn thumbnail_path(&self, content_hash: &str) -> Option<PathBuf> {
        thumbnail_rel_path(content_hash).map(|rel| self.root.join(rel))
    }

    /// Fotos sin miniatura en disco, sin contar las que ya fallaron con su
    /// contenido actual, por ruta de la más nueva a la más vieja. Si dos fotos
    /// comparten huella, solo sale una.
    ///
    /// Van por ruta y no en el orden de la cuadrícula para leer el disco casi
    /// seguido: en un HDD, saltar entre carpetas lejanas cuesta más que
    /// decodificar. `Originales/AAAA/MM/` deja las nuevas delante igualmente,
    /// y las que se ven las adelanta la interfaz con `prioritize`.
    pub fn pending_thumbnails(&self) -> Result<Vec<ThumbnailJob>> {
        self.pending_where("1", &[])
    }

    /// Miniatura que le falta a la foto `id` para lo que se ve de ella, o
    /// `None` si ya la tiene o ya falló. Sirve tras guardar una edición, sin
    /// mirar el resto de la biblioteca.
    pub fn pending_thumbnail(&self, id: i64) -> Result<Option<ThumbnailJob>> {
        Ok(self.pending_where("p.id = ?1", &[id])?.pop())
    }

    fn pending_where(&self, filter: &str, params: &[i64]) -> Result<Vec<ThumbnailJob>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.id, p.rel_path, p.content_hash, coalesce(p.orientation, 1), p.edit_version
             FROM photos p
             LEFT JOIN thumbnail_failures f ON f.content_hash = p.content_hash
             WHERE p.content_hash IS NOT NULL AND f.content_hash IS NULL
                   AND p.media_kind = 'foto' AND {filter}
             ORDER BY p.rel_path DESC"
        ))?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u16>(3)?,
                r.get::<_, Option<u32>>(4)?,
            ))
        })?;
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for row in rows {
            let (photo_id, rel_path, content_hash, orientation, edit_version) = row?;
            // Con una huella no válida no hay miniatura que generar.
            let Some(thumbnail) = thumbnail_rel_path_for(&content_hash, edit_version) else {
                continue;
            };
            if !seen.insert((content_hash.clone(), edit_version))
                || self.root.join(thumbnail).is_file()
            {
                continue;
            }
            jobs.push(ThumbnailJob {
                photo_id,
                rel_path: RelPath::new(&rel_path)?,
                content_hash,
                orientation,
                edit_version,
            });
        }
        Ok(jobs)
    }

    /// Genera ahora todas las miniaturas que faltan, con
    /// [`default_workers`] hilos, y espera a que acaben.
    pub fn generate_thumbnails(&self) -> Result<ThumbnailReport> {
        let jobs = self.pending_thumbnails()?;
        let root = &self.root;
        let next = AtomicUsize::new(0);
        let reading = Mutex::new(());
        let gone = AtomicBool::new(false);
        let done = Mutex::new(Vec::with_capacity(jobs.len()));
        std::thread::scope(|s| {
            for _ in 0..default_workers().min(jobs.len()) {
                s.spawn(|| {
                    while !gone.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        let outcome = make_thumbnail_reading(root, job, Some(&reading));
                        if outcome.is_err() && !root.join(DATA_DIR).is_dir() {
                            gone.store(true, Ordering::Relaxed);
                        }
                        lock(&done).push((i, outcome));
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
        done.sort_by_key(|(i, _)| *i);
        let mut report = ThumbnailReport::default();
        for (i, outcome) in done {
            let job = &jobs[i];
            let path = job.rel_path.as_str().to_owned();
            match outcome {
                Ok(Outcome::Written) => report.written += 1,
                Ok(Outcome::AlreadyThere) => {}
                Ok(Outcome::Failed(message)) => {
                    if job.edit_version.is_none() {
                        record_failure(&self.conn, &job.content_hash, &message)?;
                    }
                    report.failed.push((path, message));
                }
                // La biblioteca ya no está (disco desconectado): se para todo.
                Err(err) if !self.root.join(DATA_DIR).is_dir() => return Err(err.into()),
                // El original falta o no se puede leer: no se anota, se
                // reintenta la próxima vez.
                Err(err) => report.failed.push((path, err.to_string())),
            }
        }
        Ok(report)
    }
}

/// Resumen de [`Library::generate_thumbnails`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ThumbnailReport {
    pub written: u64,
    /// Ruta relativa y motivo de cada foto sin miniatura.
    pub failed: Vec<(String, String)>,
}

/// Genera y guarda la miniatura de un trabajo. Un error de lectura o escritura
/// se devuelve como `Err` (puede ser un disco desconectado); un formato sin
/// miniatura o una imagen dañada, como [`Outcome::Failed`].
///
/// Si el trabajo es de una versión editada, la geometría sale de la receta de
/// `.mnemos/ediciones/`; si esa versión ya no existe o la receta está dañada,
/// el trabajo falla (y no se anota: la miniatura del original sigue).
pub fn make_thumbnail(root: &Path, job: &ThumbnailJob) -> io::Result<Outcome> {
    make_thumbnail_reading(root, job, None)
}

/// Como [`make_thumbnail`]; si hay `reading`, el original se lee con ese
/// cerrojo tomado, para que varios hilos no lean del disco a la vez.
fn make_thumbnail_reading(
    root: &Path,
    job: &ThumbnailJob,
    reading: Option<&Mutex<()>>,
) -> io::Result<Outcome> {
    let Some(rel) = job.rel_path_of_thumbnail() else {
        return Ok(Outcome::Failed("la huella de la foto no es válida".into()));
    };
    let dest = root.join(rel);
    if dest.is_file() {
        return Ok(Outcome::AlreadyThere);
    }
    let geometry = match job.edit_version {
        None => Geometry::default(),
        Some(version) => match crate::edits::read_recipe(root, &job.content_hash)? {
            StoredRecipe::Valid(recipe) => match recipe.versions.iter().find(|v| v.id == version) {
                Some(v) => v.geometry,
                None => return Ok(Outcome::Failed(format!("no existe la versión {version}"))),
            },
            StoredRecipe::Damaged(reason) => return Ok(Outcome::Failed(reason)),
            StoredRecipe::None => return Ok(Outcome::Failed("falta la receta".into())),
        },
    };
    let path = job.rel_path.to_path(root);
    let source = {
        let _turn = reading.map(lock);
        mnemos_imaging::read_source(&path)
    };
    let thumb = match source
        .and_then(|source| mnemos_imaging::thumbnail_of_source(source, job.orientation, &geometry))
    {
        Ok(thumb) => thumb,
        Err(mnemos_imaging::ThumbnailError::Io(err)) => return Err(err),
        Err(err) => return Ok(Outcome::Failed(err.to_string())),
    };

    write_thumbnail(root, &dest, &job.content_hash, &thumb.jpeg)?;
    Ok(Outcome::Written)
}

/// Si una miniatura está entera: empieza y acaba como un JPEG.
///
/// Las miniaturas se escriben sin `fsync` (es caché: llevar cada una al disco
/// costaba 39 ms en un HDD exFAT, casi la mitad del tiempo), así que tras un
/// corte de luz puede quedar alguna vacía o a medias. Quien la lee la
/// comprueba con esta función, la borra y se vuelve a generar.
pub fn is_complete_thumbnail(jpeg: &[u8]) -> bool {
    jpeg.len() >= 4 && jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9])
}

/// Lee la miniatura de esta huella (y versión editada) de la biblioteca de
/// `root`. Si está a medias, la borra (es caché de `.mnemos/miniaturas/`) y
/// responde como si no estuviera, para que se rehaga. La ruta sale siempre de
/// la huella, así que nunca puede apuntar a un original.
pub fn read_thumbnail(
    root: &Path,
    content_hash: &str,
    edit_version: Option<u32>,
) -> io::Result<Vec<u8>> {
    let Some(rel) = thumbnail_rel_path_for(content_hash, edit_version) else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "la huella no es válida",
        ));
    };
    let path = root.join(rel);
    let jpeg = mnemos_imaging::read_regular_limited(&path, mnemos_imaging::MAX_THUMBNAIL_FILE)?;
    if is_complete_thumbnail(&jpeg) {
        return Ok(jpeg);
    }
    let _ = fs::remove_file(&path);
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "la miniatura estaba a medias",
    ))
}

/// Escribe una miniatura en `.mnemos/tmp/` y la mueve a `dest`: mientras la
/// app funciona, nadie ve una a medias. No se lleva al disco con `fsync`
/// (ver [`is_complete_thumbnail`]).
fn write_thumbnail(root: &Path, dest: &Path, content_hash: &str, jpeg: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp_dir = root.join(DATA_DIR).join(TMP_DIR);
    fs::create_dir_all(&tmp_dir)?;
    let part = tmp_dir.join(format!(
        "{}-{}-{}.jpg.part",
        content_hash,
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = fs::write(&part, jpeg)
        .and_then(|()| fs::create_dir_all(dest.parent().unwrap_or(root)))
        .and_then(|()| fs::rename(&part, dest));
    if let Err(err) = written {
        let _ = fs::remove_file(&part);
        return Err(err);
    }
    Ok(())
}

/// Borra la miniatura del original de esta huella (caché de `.mnemos/`), por
/// ejemplo porque se hizo con otra orientación. No hacer nada si no está o si
/// la huella no es válida; la cola la vuelve a generar como cualquier otra
/// que falte.
pub(crate) fn remove_thumbnail(root: &Path, content_hash: &str) -> io::Result<()> {
    let Some(rel) = thumbnail_rel_path(content_hash) else {
        return Ok(());
    };
    let thumb = root.join(rel);
    match fs::remove_file(&thumb) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Mayor miniatura de vídeo que se acepta, en bytes.
const MAX_VIDEO_THUMBNAIL: usize = 2 << 20;

impl Library {
    /// Vídeos sin miniatura en disco, uno por huella y de los más recientes a
    /// los más antiguos (spec 019). Las genera la interfaz, que es la que sabe
    /// descodificar vídeo; un vídeo que falla no se anota: se reintenta en la
    /// siguiente sesión, quizá en un equipo con otros códecs.
    pub fn pending_video_thumbnails(&self, limit: u32) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, content_hash FROM photos
             WHERE media_kind = 'video' AND content_hash IS NOT NULL
             ORDER BY taken_local DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for row in rows {
            let (id, hash) = row?;
            if ids.len() >= limit as usize {
                break;
            }
            // Con una huella no válida no hay miniatura que pedir.
            if seen.insert(hash.clone())
                && thumbnail_rel_path(&hash).is_some_and(|t| {
                    let path = self.root.join(t);
                    !path.is_file() || discard_old_flat_thumbnail(&path)
                })
            {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    /// Guarda la miniatura que la interfaz ha sacado del vídeo `id` y devuelve
    /// los ids de todas las copias que la comparten. Devuelve `None` si `id`
    /// no es un vídeo de la biblioteca o si su huella no es válida (entonces
    /// no se escribe nada); falla si los bytes no son un JPEG del tamaño de
    /// una miniatura.
    pub fn save_video_thumbnail(&self, id: i64, jpeg: &[u8]) -> Result<Option<Vec<i64>>> {
        let hash: Option<String> = self
            .conn
            .query_row(
                "SELECT content_hash FROM photos WHERE id = ?1 AND media_kind = 'video'",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let Some(hash) = hash else { return Ok(None) };
        let Some(rel) = thumbnail_rel_path(&hash) else {
            return Ok(None);
        };
        let valid = jpeg.len() <= MAX_VIDEO_THUMBNAIL
            && is_complete_thumbnail(jpeg)
            && mnemos_imaging::jpeg_size(jpeg).is_some_and(|(w, h)| {
                (1..=mnemos_imaging::THUMBNAIL_MAX_WIDTH).contains(&w)
                    && (1..=mnemos_imaging::THUMBNAIL_HEIGHT).contains(&h)
            });
        if !valid {
            return Err(crate::error::Error::InvalidThumbnail);
        }
        let dest = self.root.join(rel);
        write_thumbnail(&self.root, &dest, &hash, jpeg)?;
        Ok(Some(photos_with_hash(&self.conn, &hash)?))
    }

    /// Ids de las copias del vídeo `id` (él incluido), para avisar de que su
    /// miniatura no se pudo sacar. No anota nada en la base de datos.
    pub fn video_copies(&self, id: i64) -> Result<Vec<i64>> {
        let hash: Option<String> = self
            .conn
            .query_row(
                "SELECT content_hash FROM photos WHERE id = ?1 AND media_kind = 'video'",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(match hash {
            Some(hash) => photos_with_hash(&self.conn, &hash)?,
            None => Vec::new(),
        })
    }
}

/// Borra la miniatura de vídeo de `path` si es una lisa de antes de #308,
/// para que se vuelva a pedir. `path` sale siempre de la huella, dentro de
/// `.mnemos/miniaturas/`.
fn discard_old_flat_thumbnail(path: &Path) -> bool {
    let candidate = fs::symlink_metadata(path).is_ok_and(|meta| {
        meta.is_file()
            && meta.len() <= MAX_FLAT_THUMBNAIL
            && meta
                .modified()
                .is_ok_and(|m| m < SystemTime::UNIX_EPOCH + FLAT_VIDEO_THUMBNAILS_UNTIL)
    });
    candidate
        && mnemos_imaging::read_regular_limited(path, MAX_FLAT_THUMBNAIL)
            .is_ok_and(|jpeg| mnemos_imaging::is_flat_jpeg(&jpeg))
        && fs::remove_file(path).is_ok()
}

fn record_failure(conn: &Connection, content_hash: &str, message: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO thumbnail_failures (content_hash, message, failed_at)
         VALUES (?1, ?2, unixepoch())",
        params![content_hash, message],
    )?;
    Ok(())
}

/// Ids de las fotos que comparten una huella.
fn photos_with_hash(conn: &Connection, content_hash: &str) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached("SELECT id FROM photos WHERE content_hash = ?1")?;
    stmt.query_map([content_hash], |r| r.get(0))?.collect()
}

/// Lo que identifica la miniatura de un trabajo: huella y versión.
type Key = (String, Option<u32>);

/// Trabajos pendientes, con los prioritarios delante y sin huellas repetidas.
#[derive(Default)]
struct Jobs {
    queue: VecDeque<ThumbnailJob>,
    /// Huella y versión de cada trabajo en la cola, para no repetirlos.
    hashes: HashSet<Key>,
    /// Huella y versión de cada trabajo sacado de la cola cuyo evento aún no
    /// se ha avisado: su miniatura puede no estar todavía en disco, así que
    /// tampoco se repiten.
    running: HashSet<Key>,
    stopped: bool,
}

impl Jobs {
    fn push(&mut self, job: ThumbnailJob) {
        let key = (job.content_hash.clone(), job.edit_version);
        if !self.running.contains(&key) && self.hashes.insert(key) {
            self.queue.push_back(job);
        }
    }

    /// Pone delante, en este orden, los trabajos de estas fotos.
    fn prioritize(&mut self, photo_ids: &[i64]) {
        for id in photo_ids.iter().rev() {
            if let Some(pos) = self.queue.iter().position(|j| j.photo_id == *id)
                && let Some(job) = self.queue.remove(pos)
            {
                self.queue.push_front(job);
            }
        }
    }

    fn pop(&mut self) -> Option<ThumbnailJob> {
        let job = self.queue.pop_front()?;
        let key = (job.content_hash.clone(), job.edit_version);
        self.hashes.remove(&key);
        self.running.insert(key);
        Some(job)
    }

    /// El trabajo sacado con `pop` ha terminado.
    fn done(&mut self, key: &Key) {
        self.running.remove(key);
    }
}

struct Shared {
    root: PathBuf,
    jobs: Mutex<Jobs>,
    wake: Condvar,
    /// Conexión propia para anotar fallos y saber qué fotos comparten huella.
    conn: Mutex<Connection>,
    /// Turno para leer del disco: los hilos decodifican a la vez, pero leen
    /// los originales de uno en uno.
    reading: Mutex<()>,
    /// Miniaturas escritas y fallidas desde que arrancó la cola.
    written: AtomicUsize,
    failed: AtomicUsize,
    on_event: Box<dyn Fn(ThumbnailEvent) + Send + Sync>,
}

/// Cola de miniaturas con unos pocos hilos. Se para al soltarla.
pub struct ThumbnailQueue {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl ThumbnailQueue {
    /// Arranca `workers` hilos (al menos uno) sobre la biblioteca de `root`.
    /// `on_event` se llama desde los hilos de la cola.
    pub fn start(
        root: &Path,
        workers: usize,
        on_event: impl Fn(ThumbnailEvent) + Send + Sync + 'static,
    ) -> Result<Self> {
        let conn = db::open(&root.join(DATA_DIR).join(DB_FILE))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let shared = Arc::new(Shared {
            root: root.to_owned(),
            jobs: Mutex::new(Jobs::default()),
            wake: Condvar::new(),
            conn: Mutex::new(conn),
            reading: Mutex::new(()),
            written: AtomicUsize::new(0),
            failed: AtomicUsize::new(0),
            on_event: Box::new(on_event),
        });
        let workers = (0..workers.max(1))
            .map(|_| {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || work(&shared))
            })
            .collect();
        Ok(Self { shared, workers })
    }

    /// Añade trabajos al final de la cola.
    pub fn push(&self, jobs: impl IntoIterator<Item = ThumbnailJob>) {
        let mut queue = lock(&self.shared.jobs);
        for job in jobs {
            queue.push(job);
        }
        self.shared.wake.notify_all();
    }

    /// Adelanta las fotos que se ven en pantalla, en el orden dado.
    pub fn prioritize(&self, photo_ids: &[i64]) {
        lock(&self.shared.jobs).prioritize(photo_ids);
    }

    /// Trabajos que aún esperan.
    pub fn pending(&self) -> usize {
        lock(&self.shared.jobs).queue.len()
    }

    /// Trabajos que esperan o están en curso. Cuando es cero, el evento de
    /// cada trabajo ya se ha avisado.
    pub fn unfinished(&self) -> usize {
        let jobs = lock(&self.shared.jobs);
        jobs.queue.len() + jobs.running.len()
    }

    /// Miniaturas escritas y fallidas desde que arrancó la cola. Las que ya
    /// estaban hechas no cuentan. Cada una se cuenta antes de avisar de su
    /// evento, así que leído después de [`Self::unfinished`] ya la incluye.
    pub fn terminadas(&self) -> (usize, usize) {
        (
            self.shared.written.load(Ordering::Relaxed),
            self.shared.failed.load(Ordering::Relaxed),
        )
    }

    /// Espera a que se vacíe la cola y se paran los hilos. Los trabajos en
    /// curso terminan.
    pub fn finish(mut self) {
        lock(&self.shared.jobs).stopped = true;
        self.shared.wake.notify_all();
        self.join();
    }

    fn join(&mut self) {
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

impl Drop for ThumbnailQueue {
    /// Al soltarla, la cola se para sin esperar a los trabajos pendientes.
    fn drop(&mut self) {
        {
            let mut jobs = lock(&self.shared.jobs);
            jobs.queue.clear();
            jobs.stopped = true;
        }
        self.shared.wake.notify_all();
        self.join();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Un pánico en otro hilo no debe bloquear la cola para siempre.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un trabajo en curso: deja de contar al soltarlo, después de avisar de su
/// evento (o si el hilo acaba antes).
struct InFlight<'a>(&'a Shared, Key);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        lock(&self.0.jobs).done(&self.1);
    }
}

fn work(shared: &Shared) {
    loop {
        let (job, _in_flight) = {
            let mut jobs = lock(&shared.jobs);
            loop {
                if let Some(job) = jobs.pop() {
                    let key = (job.content_hash.clone(), job.edit_version);
                    break (job, InFlight(shared, key));
                }
                if jobs.stopped {
                    return;
                }
                jobs = shared.wake.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        let outcome = make_thumbnail_reading(&shared.root, &job, Some(&shared.reading));
        if matches!(outcome, Ok(Outcome::Written)) {
            shared.written.fetch_add(1, Ordering::Relaxed);
        }
        let event = match outcome {
            Ok(Outcome::Written | Outcome::AlreadyThere) => ThumbnailEvent::Ready {
                photo_ids: sharing(shared, &job),
            },
            Ok(Outcome::Failed(message)) => {
                if job.edit_version.is_none() {
                    let _ = record_failure(&lock(&shared.conn), &job.content_hash, &message);
                }
                shared.failed.fetch_add(1, Ordering::Relaxed);
                ThumbnailEvent::Failed {
                    photo_ids: sharing(shared, &job),
                    message,
                }
            }
            Err(err) if !shared.root.join(DATA_DIR).is_dir() => {
                // La biblioteca ya no está: se para la cola entera.
                let mut jobs = lock(&shared.jobs);
                jobs.queue.clear();
                jobs.stopped = true;
                shared.wake.notify_all();
                drop(jobs);
                (shared.on_event)(ThumbnailEvent::Stopped {
                    message: err.to_string(),
                });
                return;
            }
            // El original falta o no se puede leer: se reintenta en otra sesión.
            Err(err) => {
                shared.failed.fetch_add(1, Ordering::Relaxed);
                ThumbnailEvent::Failed {
                    photo_ids: vec![job.photo_id],
                    message: err.to_string(),
                }
            }
        };
        (shared.on_event)(event);
    }
}

fn sharing(shared: &Shared, job: &ThumbnailJob) -> Vec<i64> {
    photos_with_hash(&lock(&shared.conn), &job.content_hash)
        .ok()
        .filter(|ids| !ids.is_empty())
        .unwrap_or_else(|| vec![job.photo_id])
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        (dir, lib)
    }

    /// Escribe una imagen PNG que se puede decodificar.
    fn write_image(path: &Path, width: u32, height: u32, shade: u8) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(width, height, image::Rgb([shade, 100, 50]))
            .save(path)
            .unwrap();
    }

    fn job(id: i64, hash: &str) -> ThumbnailJob {
        ThumbnailJob {
            photo_id: id,
            rel_path: RelPath::new("Originales/x.png").unwrap(),
            content_hash: hash.to_owned(),
            orientation: 1,
            edit_version: None,
        }
    }

    #[test]
    fn la_ruta_va_por_la_huella() {
        let hash = "abcdef".repeat(10) + "0123";
        assert_eq!(
            thumbnail_rel_path(&hash).unwrap(),
            format!(".mnemos/miniaturas/v1/ab/{hash}.jpg")
        );
        assert_eq!(
            thumbnail_rel_path_for(&hash, Some(3)).unwrap(),
            format!(".mnemos/miniaturas/v1/ab/{hash}-e3.jpg")
        );
    }

    /// S-02: una huella de la base que no es BLAKE3 en hexadecimal no da
    /// ninguna ruta, así que nunca sale de `.mnemos/miniaturas/`.
    #[test]
    fn una_huella_no_valida_no_tiene_miniatura() {
        let buena = "ab".repeat(32);
        for mala in [
            "",
            "abcdef",
            "../../../victima",
            "/etc/passwd",
            "C:\\Windows\\victima",
            "..\\..\\victima",
            &format!("../{}", &buena[3..]),
            &format!("{}/x", &buena[..62]),
            &buena.to_uppercase(),
            &format!("{buena}0"),
        ] {
            assert_eq!(thumbnail_rel_path(mala), None, "{mala:?}");
            assert_eq!(thumbnail_rel_path_for(mala, Some(1)), None, "{mala:?}");
        }
    }

    #[test]
    fn con_una_huella_manipulada_no_genera_ni_guarda_miniaturas() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lib");
        fs::create_dir_all(root.join("Originales")).unwrap();
        let mut lib = Library::create(&root).unwrap();
        write_image(&root.join("Originales/a.png"), 50, 50, 1);
        lib.index().unwrap();
        fs::create_dir_all(root.join(THUMBNAILS_DIR)).unwrap();
        lib.connection()
            .execute("UPDATE photos SET content_hash = '../../../victima'", [])
            .unwrap();
        let fuera = tmp.path().join("victima.jpg");

        assert!(lib.pending_thumbnails().unwrap().is_empty());
        let mut trabajo = job(1, "../../../victima");
        trabajo.rel_path = RelPath::new("Originales/a.png").unwrap();
        assert!(matches!(
            make_thumbnail(&root, &trabajo).unwrap(),
            Outcome::Failed(_)
        ));
        assert_eq!(lib.generate_thumbnails().unwrap().written, 0);
        assert!(!fuera.exists());
    }

    #[test]
    fn genera_las_que_faltan_una_sola_vez() {
        let (dir, mut lib) = library();
        let originals = dir.path().join("Originales");
        write_image(&originals.join("a.png"), 800, 600, 1);
        write_image(&originals.join("b.png"), 600, 800, 2);
        // Copia idéntica de a.png: comparte miniatura.
        fs::copy(originals.join("a.png"), originals.join("copia.png")).unwrap();
        lib.index().unwrap();

        assert_eq!(lib.pending_thumbnails().unwrap().len(), 2);
        let report = lib.generate_thumbnails().unwrap();
        assert_eq!(report.written, 2);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(lib.pending_thumbnails().unwrap().is_empty());

        let thumbs: Vec<_> = walkdir::WalkDir::new(dir.path().join(THUMBNAILS_DIR))
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .collect();
        assert_eq!(thumbs.len(), 2);
        let tmp = dir.path().join(".mnemos/tmp");
        assert_eq!(fs::read_dir(tmp).map(|d| d.count()).unwrap_or(0), 0);

        assert_eq!(lib.generate_thumbnails().unwrap().written, 0);
    }

    #[test]
    fn las_pendientes_van_por_ruta_aunque_las_fechas_se_crucen() {
        let (dir, mut lib) = library();
        let originals = dir.path().join("Originales");
        for (n, rel) in [
            "vuelta-1/a.png",
            "vuelta-1/b.png",
            "vuelta-2/a.png",
            "vuelta-2/b.png",
        ]
        .iter()
        .enumerate()
        {
            write_image(&originals.join(rel), 64, 48, n as u8);
        }
        lib.index().unwrap();
        // Las copias de cada foto comparten fecha: por fecha se saltaría de
        // una carpeta a otra en cada miniatura.
        lib.conn
            .execute(
                "UPDATE photos SET taken_local = CASE WHEN rel_path LIKE '%a.png'
                 THEN '2024-01-02T00:00:00' ELSE '2024-01-01T00:00:00' END",
                [],
            )
            .unwrap();
        let rutas: Vec<_> = lib
            .pending_thumbnails()
            .unwrap()
            .into_iter()
            .map(|j| j.rel_path.as_str().to_owned())
            .collect();
        assert_eq!(
            rutas,
            [
                "Originales/vuelta-2/b.png",
                "Originales/vuelta-2/a.png",
                "Originales/vuelta-1/b.png",
                "Originales/vuelta-1/a.png",
            ]
        );
    }

    #[test]
    fn reconoce_una_miniatura_a_medias() {
        assert!(is_complete_thumbnail(&[0xFF, 0xD8, 0xFF, 0xD9]));
        assert!(!is_complete_thumbnail(&[]));
        assert!(!is_complete_thumbnail(&[0; 4096]));
        assert!(!is_complete_thumbnail(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]));
    }

    #[test]
    fn una_miniatura_a_medias_se_borra_al_leerla_y_se_rehace() {
        let (dir, mut lib) = library();
        write_image(&dir.path().join("Originales/a.png"), 800, 600, 1);
        lib.index().unwrap();
        assert_eq!(lib.generate_thumbnails().unwrap().written, 1);
        let (id, hash): (i64, String) = lib
            .conn
            .query_row("SELECT id, content_hash FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        let thumb = lib.thumbnail_path(&hash).unwrap();
        let entera = fs::read(&thumb).unwrap();
        assert!(is_complete_thumbnail(&entera));
        assert_eq!(read_thumbnail(dir.path(), &hash, None).unwrap(), entera);

        // Como tras un corte de luz: el archivo está, pero cortado.
        fs::write(&thumb, &entera[..entera.len() / 2]).unwrap();
        let err = read_thumbnail(dir.path(), &hash, None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(!thumb.exists());

        // Vuelve a estar pendiente y se genera igual que antes.
        assert_eq!(
            lib.pending_thumbnail(id).unwrap().map(|j| j.photo_id),
            Some(id)
        );
        assert_eq!(lib.generate_thumbnails().unwrap().written, 1);
        assert_eq!(fs::read(&thumb).unwrap(), entera);
    }

    #[test]
    fn un_fallo_se_anota_y_no_se_repite_hasta_que_cambia_el_archivo() {
        let (dir, mut lib) = library();
        let rota = dir.path().join("Originales/rota.png");
        fs::create_dir_all(rota.parent().unwrap()).unwrap();
        fs::write(&rota, b"\x89PNG\r\n\x1a\nroto").unwrap();
        write_image(&dir.path().join("Originales/sana.png"), 40, 30, 5);
        lib.index().unwrap();

        // La foto rota no impide generar la sana.
        let report = lib.generate_thumbnails().unwrap();
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.written, 1);
        assert!(lib.pending_thumbnails().unwrap().is_empty());

        write_image(&rota, 10, 10, 3);
        let file = fs::File::options().write(true).open(&rota).unwrap();
        file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
        lib.index().unwrap();
        assert_eq!(lib.pending_thumbnails().unwrap().len(), 1);
    }

    #[test]
    fn no_modifica_los_originales() {
        let (dir, mut lib) = library();
        let foto = dir.path().join("Originales/foto.png");
        write_image(&foto, 640, 480, 4);
        let before = fs::read(&foto).unwrap();
        let mtime = fs::metadata(&foto).unwrap().modified().unwrap();
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        assert_eq!(fs::read(&foto).unwrap(), before);
        assert_eq!(fs::metadata(&foto).unwrap().modified().unwrap(), mtime);
    }

    #[test]
    fn la_prioridad_adelanta_las_fotos_en_pantalla() {
        let mut jobs = Jobs::default();
        for (id, hash) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
            jobs.push(job(id, hash));
        }
        jobs.push(job(5, "a")); // misma huella que la 1: no se repite
        jobs.prioritize(&[3, 99, 2]);
        let order: Vec<i64> = std::iter::from_fn(|| jobs.pop())
            .map(|j| j.photo_id)
            .collect();
        assert_eq!(order, [3, 2, 1, 4]);
    }

    #[test]
    fn un_trabajo_en_curso_no_se_vuelve_a_encolar() {
        let mut jobs = Jobs::default();
        jobs.push(job(1, "a"));
        let en_curso = jobs.pop().unwrap();
        jobs.push(job(1, "a"));
        assert!(jobs.pop().is_none());

        // Al terminar, se puede volver a encolar.
        jobs.done(&(en_curso.content_hash, en_curso.edit_version));
        jobs.push(job(1, "a"));
        assert!(jobs.pop().is_some());
    }

    #[test]
    fn una_miniatura_ya_hecha_avisa_pero_no_cuenta() {
        let (dir, mut lib) = library();
        write_image(&dir.path().join("Originales/a.png"), 300, 200, 1);
        lib.index().unwrap();
        // La lista se busca antes de generarla y llega a la cola después.
        let atrasada = lib.pending_thumbnails().unwrap();
        assert_eq!(lib.generate_thumbnails().unwrap().written, 1);

        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let queue = ThumbnailQueue::start(dir.path(), 1, move |event| {
            lock(&tx).send(event).unwrap();
        })
        .unwrap();
        queue.push(atrasada);
        assert!(matches!(rx.recv().unwrap(), ThumbnailEvent::Ready { .. }));
        assert_eq!(queue.terminadas(), (0, 0));
        queue.finish();
    }

    #[test]
    fn la_cola_genera_en_segundo_plano_y_avisa() {
        let (dir, mut lib) = library();
        let originals = dir.path().join("Originales");
        for i in 0..5u8 {
            write_image(&originals.join(format!("{i}.png")), 300, 200, i);
        }
        fs::write(originals.join("rota.png"), b"no es png").unwrap();
        lib.index().unwrap();

        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let queue = ThumbnailQueue::start(dir.path(), default_workers(), move |event| {
            lock(&tx).send(event).unwrap();
        })
        .unwrap();
        queue.push(lib.pending_thumbnails().unwrap());
        let hasta = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while queue.unfinished() > 0 && std::time::Instant::now() < hasta {
            std::thread::yield_now();
        }
        assert_eq!(queue.terminadas(), (5, 1));
        queue.finish();

        let events: Vec<_> = rx.try_iter().collect();
        let ready = events
            .iter()
            .filter(|e| matches!(e, ThumbnailEvent::Ready { .. }))
            .count();
        let failed = events
            .iter()
            .filter(|e| matches!(e, ThumbnailEvent::Failed { .. }))
            .count();
        assert_eq!((ready, failed), (5, 1), "{events:?}");
        // El fallo quedó anotado por la conexión de la cola.
        assert!(lib.pending_thumbnails().unwrap().is_empty());
    }

    #[test]
    fn un_trabajo_cuenta_hasta_que_se_avisa_su_evento() {
        let (dir, mut lib) = library();
        write_image(&dir.path().join("Originales/a.png"), 300, 200, 1);
        lib.index().unwrap();

        // El evento se queda esperando hasta que la prueba lo suelta.
        let (dentro_tx, dentro_rx) = mpsc::channel();
        let (soltar_tx, soltar_rx) = mpsc::channel::<()>();
        let canales = Mutex::new((dentro_tx, soltar_rx));
        let queue = ThumbnailQueue::start(dir.path(), 1, move |_| {
            let canales = lock(&canales);
            canales.0.send(()).unwrap();
            canales.1.recv().unwrap();
        })
        .unwrap();
        queue.push(lib.pending_thumbnails().unwrap());

        dentro_rx.recv().unwrap();
        assert_eq!(queue.pending(), 0);
        assert_eq!(queue.unfinished(), 1);
        soltar_tx.send(()).unwrap();
        queue.finish();
    }

    #[test]
    fn sin_trabajos_no_queda_ninguno_sin_terminar() {
        let (dir, mut lib) = library();
        write_image(&dir.path().join("Originales/a.png"), 300, 200, 1);
        lib.index().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let queue = ThumbnailQueue::start(dir.path(), default_workers(), move |event| {
            lock(&tx).send(event).unwrap();
        })
        .unwrap();
        assert_eq!(queue.unfinished(), 0);
        queue.push(lib.pending_thumbnails().unwrap());
        rx.recv().unwrap();
        // El contador baja justo después de avisar: se espera un poco.
        let hasta = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while queue.unfinished() > 0 && std::time::Instant::now() < hasta {
            std::thread::yield_now();
        }
        assert_eq!(queue.unfinished(), 0);
        queue.finish();
    }

    #[test]
    fn la_cola_se_para_si_desaparece_la_biblioteca() {
        let (dir, mut lib) = library();
        write_image(&dir.path().join("Originales/a.png"), 50, 50, 1);
        lib.index().unwrap();
        let jobs = lib.pending_thumbnails().unwrap();
        drop(lib);

        // En Windows no se puede borrar `.mnemos` mientras la cola tiene la
        // base abierta. Allí la cola abre la biblioteca por un enlace
        // simbólico y el disco se «desconecta» quitando el enlace.
        #[cfg(windows)]
        let enlaces = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let root = {
            let root = enlaces.path().join("biblioteca");
            std::os::windows::fs::symlink_dir(dir.path(), &root)
                .expect("crear un enlace simbólico (modo de desarrollador o administrador)");
            root
        };
        #[cfg(not(windows))]
        let root = dir.path().to_owned();

        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let queue = ThumbnailQueue::start(&root, 1, move |event| {
            lock(&tx).send(event).unwrap();
        })
        .unwrap();
        // Simula un disco desconectado: la biblioteca ya no está.
        #[cfg(windows)]
        fs::remove_dir(&root).unwrap();
        #[cfg(not(windows))]
        {
            fs::remove_dir_all(root.join(".mnemos")).unwrap();
            fs::remove_dir_all(root.join("Originales")).unwrap();
        }
        queue.push(jobs);
        queue.finish();
        let events: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(events.as_slice(), [ThumbnailEvent::Stopped { .. }]),
            "{events:?}"
        );
    }

    fn biblioteca_con_videos() -> (tempfile::TempDir, Library, Vec<i64>) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let video = include_bytes!("../../../tests/fixtures/video-girado.mp4");
        fs::create_dir_all(dir.path().join("Originales/b")).unwrap();
        fs::write(dir.path().join("Originales/a.mp4"), video).unwrap();
        // Otra copia del mismo vídeo y uno distinto.
        fs::write(dir.path().join("Originales/b/a.mp4"), video).unwrap();
        fs::write(dir.path().join("Originales/c.mov"), b"otro video").unwrap();
        lib.index().unwrap();
        let ids = lib
            .connection()
            .prepare("SELECT id FROM photos ORDER BY rel_path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        (dir, lib, ids)
    }

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 100, 50]))
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn los_videos_sin_miniatura_se_piden_una_vez_por_huella() {
        let (_dir, lib, ids) = biblioteca_con_videos();
        let pendientes = lib.pending_video_thumbnails(10).unwrap();
        assert_eq!(pendientes.len(), 2, "las dos copias comparten miniatura");
        assert!(pendientes.contains(&ids[2]));
        assert_eq!(lib.pending_video_thumbnails(1).unwrap().len(), 1);
        // Nunca entran en la cola del núcleo.
        assert!(lib.pending_thumbnails().unwrap().is_empty());
    }

    #[test]
    fn guarda_la_miniatura_del_video_para_todas_sus_copias() {
        let (dir, lib, ids) = biblioteca_con_videos();
        let thumb = jpeg(203, 360);
        let mut copias = lib.save_video_thumbnail(ids[0], &thumb).unwrap().unwrap();
        copias.sort_unstable();
        let mut esperadas = vec![ids[0], ids[1]];
        esperadas.sort_unstable();
        assert_eq!(copias, esperadas);
        let hash: String = lib
            .connection()
            .query_row(
                "SELECT content_hash FROM photos WHERE id = ?1",
                [ids[0]],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            fs::read(dir.path().join(thumbnail_rel_path(&hash).unwrap())).unwrap(),
            thumb
        );
        assert_eq!(lib.pending_video_thumbnails(10).unwrap(), vec![ids[2]]);
        // No deja nada a medias en tmp.
        let tmp = dir.path().join(".mnemos/tmp");
        assert_eq!(fs::read_dir(tmp).map(|d| d.count()).unwrap_or(0), 0);
    }

    #[test]
    fn vuelve_a_pedir_la_miniatura_lisa_de_antes_de_308_y_solo_esa() {
        let (dir, lib, ids) = biblioteca_con_videos();
        let thumbs = dir.path().join(THUMBNAILS_DIR);
        let antigua = SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
        let guardar = |id, jpeg: &[u8], fecha: Option<SystemTime>| {
            lib.save_video_thumbnail(id, jpeg).unwrap().unwrap();
            let hash: String = lib
                .connection()
                .query_row("SELECT content_hash FROM photos WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .unwrap();
            let path = dir.path().join(thumbnail_rel_path(&hash).unwrap());
            assert!(path.starts_with(&thumbs));
            if let Some(fecha) = fecha {
                let file = fs::File::options().write(true).open(&path).unwrap();
                file.set_modified(fecha).unwrap();
            }
            path
        };
        // La más grande que se guarda: tiene que entrar en el límite.
        let lisa = jpeg(1080, 360);
        assert!(lisa.len() as u64 <= MAX_FLAT_THUMBNAIL, "{}", lisa.len());
        let con_imagen = {
            let img = image::RgbImage::from_fn(64, 36, |x, _| image::Rgb([(x * 4) as u8; 3]));
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
            out.into_inner()
        };

        // Lisa pero nueva, y antigua pero con imagen: se quedan.
        let nueva = guardar(ids[0], &lisa, None);
        let buena = guardar(ids[2], &con_imagen, Some(antigua));
        assert!(lib.pending_video_thumbnails(10).unwrap().is_empty());
        assert!(nueva.is_file() && buena.is_file());

        // Antigua y lisa: se borra y se pide.
        let vieja = guardar(ids[0], &lisa, Some(antigua));
        let pendientes = lib.pending_video_thumbnails(10).unwrap();
        assert_eq!(pendientes.len(), 1);
        assert!(pendientes[0] == ids[0] || pendientes[0] == ids[1]);
        assert!(!vieja.exists() && buena.is_file());
        assert!(dir.path().join("Originales/a.mp4").is_file());
    }

    #[test]
    fn rechaza_miniaturas_de_video_que_no_lo_son() {
        let (dir, lib, ids) = biblioteca_con_videos();
        assert!(lib.save_video_thumbnail(ids[0], b"no es un jpeg").is_err());
        assert!(lib.save_video_thumbnail(ids[0], &jpeg(64, 2000)).is_err());
        let png = {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(10, 10)
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        assert!(lib.save_video_thumbnail(ids[0], &png).is_err());
        // Un id que no existe o que no es un vídeo no escribe nada.
        assert_eq!(lib.save_video_thumbnail(9999, &jpeg(10, 10)).unwrap(), None);
        assert!(!dir.path().join(THUMBNAILS_DIR).exists());
    }

    #[test]
    fn un_video_con_la_huella_manipulada_no_pide_ni_guarda_miniatura() {
        let (dir, lib, ids) = biblioteca_con_videos();
        lib.connection()
            .execute(
                "UPDATE photos SET content_hash = '../../../victima' WHERE id = ?1",
                [ids[2]],
            )
            .unwrap();
        assert!(!lib.pending_video_thumbnails(10).unwrap().contains(&ids[2]));
        assert_eq!(
            lib.save_video_thumbnail(ids[2], &jpeg(10, 10)).unwrap(),
            None
        );
        assert!(!dir.path().join(THUMBNAILS_DIR).exists());
        let tmp = dir.path().join(".mnemos/tmp");
        assert_eq!(fs::read_dir(tmp).map(|d| d.count()).unwrap_or(0), 0);
    }

    /// Un original cambiado por un FIFO tras indexarlo no deja la miniatura
    /// esperando: falla como un archivo ilegible.
    #[cfg(unix)]
    #[test]
    fn un_original_cambiado_por_un_fifo_no_bloquea_la_miniatura() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("Originales/x.png");
        fs::create_dir_all(fifo.parent().unwrap()).unwrap();
        if mkfifo(&fifo).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        let root = dir.path().to_owned();
        let hecho = sin_bloquearse(move || make_thumbnail(&root, &job(1, &"ab".repeat(32))));
        assert!(hecho.is_err());
    }
}
