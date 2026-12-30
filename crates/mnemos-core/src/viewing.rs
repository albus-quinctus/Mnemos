//! Copias de visionado de los vídeos que el motor web no reproduce (spec 031).
//!
//! En Windows, WebView2 no decodifica HEVC sin la extensión de Microsoft. Para
//! esos vídeos se hace con `ffmpeg` una copia H.264 + AAC de como mucho
//! 1920 px por el lado largo, con el giro aplicado, en
//! `.mnemos/visionado/v1/<ab>/<huella>.mp4`. Es una caché de `.mnemos/`: el
//! original no se lee más que para convertirlo y nunca se escribe (regla 1).
//!
//! La copia se escribe primero en `.mnemos/tmp/visionado-*.mp4` y se mueve a
//! su sitio al terminar, así que una copia en su sitio siempre está entera.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use rusqlite::OptionalExtension;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::library::{DATA_DIR, Library, TMP_DIR};
use crate::paths::{RelPath, is_content_hash};

/// Carpeta de las copias de visionado, relativa a la raíz. `v1` cambia si
/// cambia cómo se hacen y hay que rehacerlas.
pub const VIEWING_DIR: &str = ".mnemos/visionado/v1";
/// Lado largo máximo de una copia, en píxeles. Nunca se agranda.
pub const MAX_SIDE: u32 = 1920;
/// Fotogramas por segundo máximos de una copia.
pub const MAX_FPS: u32 = 60;
/// Prefijo de las copias a medias en `.mnemos/tmp/`.
const TMP_PREFIX: &str = "visionado-";
/// Cuánto del final de la salida de errores de ffmpeg se guarda para el motivo.
const MAX_STDERR: usize = 4096;

/// Ruta relativa de la copia de visionado de un vídeo con esta huella, o
/// `None` si la huella no es válida (nunca una ruta fuera de `.mnemos/`).
pub fn viewing_rel_path(content_hash: &str) -> Option<String> {
    if !is_content_hash(content_hash) {
        return None;
    }
    Some(format!(
        "{VIEWING_DIR}/{}/{content_hash}.mp4",
        &content_hash[..2]
    ))
}

/// Lo que hace falta para preparar la copia de un vídeo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewingJob {
    pub id: i64,
    pub content_hash: String,
    /// El original, relativo a la raíz.
    pub rel_path: RelPath,
    /// Duración del original, si se conoce, para calcular el progreso.
    pub duration_ms: Option<u64>,
}

/// Cuántas copias de visionado hay y cuánto ocupan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ViewingUsage {
    pub videos: u64,
    pub bytes: u64,
}

impl Library {
    /// El trabajo para preparar la copia del vídeo `id`, o `None` si `id` no
    /// es un vídeo de la biblioteca o su huella no es válida.
    pub fn viewing_job(&self, id: i64) -> Result<Option<ViewingJob>> {
        let row = self
            .conn
            .query_row(
                "SELECT rel_path, content_hash, duration_ms FROM photos
                 WHERE id = ?1 AND media_kind = 'video'",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<i64>>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((rel_path, Some(content_hash), duration_ms)) = row else {
            return Ok(None);
        };
        if !is_content_hash(&content_hash) {
            return Ok(None);
        }
        Ok(Some(ViewingJob {
            id,
            content_hash,
            rel_path: RelPath::new(&rel_path)?,
            duration_ms: duration_ms.and_then(|d| u64::try_from(d).ok()),
        }))
    }

    /// La copia de visionado ya hecha del vídeo `id`, si la hay.
    pub fn viewing_copy(&self, id: i64) -> Result<Option<PathBuf>> {
        let Some(job) = self.viewing_job(id)? else {
            return Ok(None);
        };
        Ok(viewing_rel_path(&job.content_hash)
            .map(|rel| self.root.join(rel))
            .filter(|path| is_regular_file(path)))
    }

    /// Borra las copias a medias que dejó una preparación interrumpida
    /// (programa cerrado, disco desconectado). Solo toca
    /// `.mnemos/tmp/visionado-*`.
    pub fn clean_partial_viewing(&self) {
        let Ok(entries) = fs::read_dir(self.root.join(DATA_DIR).join(TMP_DIR)) else {
            return;
        };
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(TMP_PREFIX))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Cuántas copias de visionado hay y cuánto ocupan.
    pub fn viewing_usage(&self) -> ViewingUsage {
        let mut usage = ViewingUsage::default();
        for_each_copy(&self.root, |_, len| {
            usage.videos += 1;
            usage.bytes += len;
        });
        usage
    }

    /// Borra todas las copias de visionado y devuelve lo que se ha liberado.
    /// Solo borra archivos con nombre de copia (`<huella>.mp4`) dentro de
    /// `.mnemos/visionado/v1/`; se rehacen cuando hagan falta.
    pub fn clear_viewing_copies(&self) -> Result<ViewingUsage> {
        let mut freed = ViewingUsage::default();
        let mut first_error = None;
        for_each_copy(&self.root, |path, len| match fs::remove_file(path) {
            Ok(()) => {
                freed.videos += 1;
                freed.bytes += len;
            }
            Err(err) => {
                first_error.get_or_insert(err);
            }
        });
        match first_error {
            Some(err) => Err(err.into()),
            None => Ok(freed),
        }
    }
}

/// Borra la copia de visionado de una huella que ya no tiene ninguna foto.
/// Es caché de `.mnemos/`; un fallo no importa.
pub(crate) fn remove_viewing_copy(root: &Path, content_hash: &str) {
    if let Some(rel) = viewing_rel_path(content_hash) {
        let _ = fs::remove_file(root.join(rel));
    }
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// Llama a `f` con cada copia de visionado (archivo normal con nombre
/// `<huella>.mp4` en la subcarpeta de sus dos primeras letras).
fn for_each_copy(root: &Path, mut f: impl FnMut(&Path, u64)) {
    let Ok(prefixes) = fs::read_dir(root.join(VIEWING_DIR)) else {
        return;
    };
    for prefix in prefixes.flatten() {
        let Some(prefix_name) = prefix.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !prefix.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(prefix.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let is_copy = name
                .to_str()
                .and_then(|n| n.strip_suffix(".mp4"))
                .is_some_and(|hash| is_content_hash(hash) && hash.starts_with(&prefix_name));
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if is_copy && meta.file_type().is_file() {
                f(&entry.path(), meta.len());
            }
        }
    }
}

/// Codificador H.264 de la copia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// Media Foundation de Windows: usa la GPU si la hay (decisión 014).
    MediaFoundation,
    /// x264 por software, el de respaldo.
    X264,
}

/// Codificadores que se prueban, en orden.
pub fn encoders() -> &'static [Encoder] {
    if cfg!(windows) {
        &[Encoder::MediaFoundation, Encoder::X264]
    } else {
        &[Encoder::X264]
    }
}

/// Argumentos de ffmpeg para convertir `source` en la copia `dest`.
pub fn ffmpeg_args(source: &Path, dest: &Path, encoder: Encoder) -> Vec<OsString> {
    // Lado largo como mucho MAX_SIDE, sin agrandar y con medidas pares. El
    // giro ya viene aplicado (autorotate), así que iw e ih son los que se ven.
    let scale = format!(
        "scale=w='if(gte(iw,ih),trunc(min({m},iw)/2)*2,-2)':h='if(gte(iw,ih),-2,trunc(min({m},ih)/2)*2)'",
        m = MAX_SIDE
    );
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]
        .iter()
        .map(OsString::from)
        .collect();
    if encoder == Encoder::MediaFoundation {
        // Decodificar con la GPU cuando se pueda; si no, por software.
        args.extend(["-hwaccel", "auto"].map(OsString::from));
    }
    args.push("-i".into());
    args.push(source.as_os_str().to_owned());
    let video: &[&str] = match encoder {
        Encoder::MediaFoundation => &["-c:v", "h264_mf", "-b:v", "6M"],
        Encoder::X264 => &[
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-maxrate", "8M", "-bufsize",
            "16M",
        ],
    };
    let fps = MAX_FPS.to_string();
    let rest: Vec<&str> = [
        &["-map", "0:v:0", "-map", "0:a:0?", "-vf", &scale][..],
        video,
        &[
            "-pix_fmt",
            "yuv420p",
            "-fpsmax",
            &fps,
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-ac",
            "2",
            "-movflags",
            "+faststart",
            "-map_metadata",
            "-1",
            "-progress",
            "pipe:1",
            "-nostats",
            "-f",
            "mp4",
        ][..],
    ]
    .concat();
    args.extend(rest.into_iter().map(OsString::from));
    args.push(dest.as_os_str().to_owned());
    args
}

/// Microsegundos ya convertidos según una línea de `-progress`, si la línea
/// los dice.
pub fn progress_us(line: &str) -> Option<u64> {
    let value = line
        .strip_prefix("out_time_us=")
        .or_else(|| line.strip_prefix("out_time_ms="))?;
    value.trim().parse().ok()
}

/// Prepara la copia de visionado de `job` con el ffmpeg de `ffmpeg` y
/// devuelve su ruta. Si ya existe, la devuelve sin convertir nada.
///
/// `progress` recibe la fracción hecha (0 a 1). Si `cancel` se pone a cierto,
/// se para ffmpeg, se borra lo hecho y se devuelve
/// [`Error::ViewingCancelled`]. Solo lee el original.
pub fn prepare(
    ffmpeg: &Path,
    root: &Path,
    job: &ViewingJob,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f64),
) -> Result<PathBuf> {
    let rel = viewing_rel_path(&job.content_hash)
        .ok_or_else(|| Error::InvalidContentHash(job.content_hash.clone()))?;
    let dest = root.join(rel);
    if is_regular_file(&dest) {
        return Ok(dest);
    }
    let source = job.rel_path.to_path(root);
    if !is_regular_file(&source) {
        return Err(Error::OriginalMissing(job.rel_path.as_str().to_owned()));
    }
    if !is_regular_file(ffmpeg) {
        return Err(Error::FfmpegMissing);
    }
    let tmp_dir = root.join(DATA_DIR).join(TMP_DIR);
    fs::create_dir_all(&tmp_dir)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let part = tmp_dir.join(format!(
        "{TMP_PREFIX}{}-{}-{}.mp4",
        job.content_hash,
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut last_error = Error::ViewingFailed("no hay ningún codificador".into());
    for &encoder in encoders() {
        progress(0.0);
        let result = run_ffmpeg(
            ffmpeg,
            &ffmpeg_args(&source, &part, encoder),
            job.duration_ms,
            cancel,
            &mut progress,
        );
        match result {
            Ok(()) if is_regular_file(&part) => {
                let moved = fs::create_dir_all(dest.parent().unwrap_or(root)).and_then(|()| {
                    if is_regular_file(&dest) {
                        // Otra preparación terminó antes: se queda la suya.
                        fs::remove_file(&part)
                    } else {
                        fs::rename(&part, &dest)
                    }
                });
                if let Err(err) = moved {
                    let _ = fs::remove_file(&part);
                    return Err(err.into());
                }
                progress(1.0);
                return Ok(dest);
            }
            Ok(()) => {
                last_error = Error::ViewingFailed("ffmpeg no ha dejado ningún archivo".into());
            }
            Err(err) => {
                let _ = fs::remove_file(&part);
                if matches!(
                    err,
                    Error::ViewingCancelled | Error::DiskFull | Error::FfmpegMissing
                ) {
                    return Err(err);
                }
                // El original desapareció a medias (disco desconectado).
                if !is_regular_file(&source) {
                    return Err(Error::OriginalMissing(job.rel_path.as_str().to_owned()));
                }
                last_error = err;
            }
        }
    }
    let _ = fs::remove_file(&part);
    Err(last_error)
}

/// Cuánto se espera, como mucho, a que ffmpeg saque un fotograma.
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(60);

/// Segundo del fotograma de la miniatura: el 1, o la mitad si dura menos de
/// 2 s (como la interfaz, spec 019).
fn thumbnail_second(duration_ms: Option<u64>) -> f64 {
    match duration_ms {
        Some(d) if d > 0 && d < 2000 => d as f64 / 2000.0,
        Some(0) => 0.0,
        _ => 1.0,
    }
}

/// Argumentos de ffmpeg para sacar la miniatura de `source` en el segundo
/// `second`: un JPEG de 360 px de alto (como mucho 1080 de ancho), con el giro
/// aplicado, por la salida estándar.
pub fn thumbnail_args(source: &Path, second: f64) -> Vec<OsString> {
    let alto = mnemos_imaging::THUMBNAIL_HEIGHT;
    let ancho = mnemos_imaging::THUMBNAIL_MAX_WIDTH;
    let scale = format!("scale=w='min({ancho},trunc({alto}*iw/ih/2)*2)':h=-2");
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-ss"]
        .iter()
        .map(OsString::from)
        .collect();
    args.push(format!("{second:.3}").into());
    args.push("-i".into());
    args.push(source.as_os_str().to_owned());
    args.extend(
        [
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-pix_fmt",
            "yuvj420p",
            "-c:v",
            "mjpeg",
            "-q:v",
            "3",
            "-f",
            "image2pipe",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    args
}

/// Saca con ffmpeg la miniatura del vídeo de `job`, para cuando la interfaz
/// no puede (el motor web no entiende el códec). Devuelve el JPEG; no guarda
/// nada. Solo lee el original.
pub fn extract_thumbnail(ffmpeg: &Path, root: &Path, job: &ViewingJob) -> Result<Vec<u8>> {
    let source = job.rel_path.to_path(root);
    if !is_regular_file(&source) {
        return Err(Error::OriginalMissing(job.rel_path.as_str().to_owned()));
    }
    if !is_regular_file(ffmpeg) {
        return Err(Error::FfmpegMissing);
    }
    let segundos = thumbnail_second(job.duration_ms);
    let mut child = spawn(ffmpeg, &thumbnail_args(&source, segundos))?;
    let lector = |pipe: Option<Box<dyn Read + Send>>, max: usize| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(max as u64).read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let salida = lector(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        4 << 20,
    );
    let errores = lector(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        MAX_STDERR,
    );
    let limite = std::time::Instant::now() + THUMBNAIL_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() > limite {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::ViewingFailed(
                "ffmpeg tarda demasiado en sacar la miniatura".into(),
            ));
        }
        thread::sleep(Duration::from_millis(20));
    };
    let jpeg = salida.join().unwrap_or_default();
    let mensaje = String::from_utf8_lossy(&errores.join().unwrap_or_default()).into_owned();
    if !status.success() || jpeg.is_empty() {
        let motivo = mensaje
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("ffmpeg no ha sacado ningún fotograma")
            .trim()
            .to_owned();
        return Err(Error::ViewingFailed(motivo));
    }
    Ok(jpeg)
}

/// Lanza ffmpeg sin ventana de consola.
fn spawn(ffmpeg: &Path, args: &[OsString]) -> std::io::Result<Child> {
    let mut command = Command::new(ffmpeg);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// Ejecuta ffmpeg con `args` hasta que termine, informando del progreso y
/// parándolo si se cancela.
fn run_ffmpeg(
    ffmpeg: &Path,
    args: &[OsString],
    duration_ms: Option<u64>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(f64),
) -> Result<()> {
    let mut child = match spawn(ffmpeg, args) {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::FfmpegMissing);
        }
        Err(err) => return Err(err.into()),
    };
    // La salida de errores se lee aparte para que ffmpeg no se quede
    // esperando con la tubería llena.
    let stderr = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let start = bytes.len().saturating_sub(MAX_STDERR);
            String::from_utf8_lossy(&bytes[start..]).into_owned()
        })
    });
    let (lines_tx, lines) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if lines_tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let total_us = duration_ms.filter(|&d| d > 0).map(|d| d * 1000);
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::ViewingCancelled);
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                if let (Some(done), Some(total)) = (progress_us(&line), total_us) {
                    progress((done as f64 / total as f64).clamp(0.0, 0.99));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // ffmpeg cerró su salida: esperar a que termine, sin dejar de
                // atender a la cancelación.
                match child.try_wait()? {
                    Some(status) => break status,
                    None => thread::sleep(Duration::from_millis(50)),
                }
            }
        }
    };
    let message = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    let lower = message.to_lowercase();
    if lower.contains("no space left") || lower.contains("not enough space") {
        return Err(Error::DiskFull);
    }
    let reason = message
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("ffmpeg ha fallado sin decir por qué")
        .trim()
        .to_owned();
    Err(Error::ViewingFailed(reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Biblioteca con un vídeo HEVC y una foto; devuelve sus ids.
    fn library_with_video() -> (tempfile::TempDir, Library, i64, i64) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let originals = dir.path().join("Originales");
        fs::write(
            originals.join("v.mp4"),
            include_bytes!("../../../tests/fixtures/video-hevc.mp4"),
        )
        .unwrap();
        fs::write(
            originals.join("f.png"),
            include_bytes!("../../../tests/fixtures/degradado.png"),
        )
        .unwrap();
        lib.index().unwrap();
        let id = |rel: &str| -> i64 {
            lib.connection()
                .query_row("SELECT id FROM photos WHERE rel_path = ?1", [rel], |r| {
                    r.get(0)
                })
                .unwrap()
        };
        let (video, foto) = (id("Originales/v.mp4"), id("Originales/f.png"));
        (dir, lib, video, foto)
    }

    #[test]
    fn la_ruta_va_por_huella_y_rechaza_huellas_raras() {
        let hash = "ab".repeat(32);
        assert_eq!(
            viewing_rel_path(&hash).unwrap(),
            format!(".mnemos/visionado/v1/ab/{hash}.mp4")
        );
        assert!(viewing_rel_path("../../etc").is_none());
        assert!(viewing_rel_path(&"AB".repeat(32)).is_none());
    }

    #[test]
    fn lee_el_progreso_de_ffmpeg() {
        assert_eq!(progress_us("out_time_us=1500000"), Some(1_500_000));
        assert_eq!(progress_us("out_time_ms=20"), Some(20));
        assert_eq!(progress_us("out_time_us=N/A"), None);
        assert_eq!(progress_us("frame=12"), None);
    }

    #[test]
    fn los_argumentos_no_agrandan_y_dejan_el_destino_al_final() {
        let args = ffmpeg_args(Path::new("a b.mov"), Path::new("salida.mp4"), Encoder::X264);
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args.last().unwrap(), "salida.mp4");
        let i = args.iter().position(|a| a == "-i").unwrap();
        assert_eq!(args[i + 1], "a b.mov");
        let vf = &args[args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert!(vf.contains("min(1920,iw)"));
        assert!(args.contains(&"libx264".to_owned()));
        assert!(!args.contains(&"-hwaccel".to_owned()));
        let mf = ffmpeg_args(Path::new("a"), Path::new("b"), Encoder::MediaFoundation);
        assert!(mf.iter().any(|a| a == "h264_mf"));
    }

    #[test]
    fn la_miniatura_sale_del_segundo_1_o_de_la_mitad() {
        assert_eq!(thumbnail_second(Some(42_000)), 1.0);
        assert_eq!(thumbnail_second(Some(630)), 0.315);
        assert_eq!(thumbnail_second(None), 1.0);
        let args = thumbnail_args(Path::new("v.mp4"), 0.315);
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args[args.iter().position(|a| a == "-ss").unwrap() + 1],
            "0.315"
        );
        assert_eq!(args.last().unwrap(), "pipe:1");
        assert!(
            args.iter()
                .any(|a| a.contains("min(1080,trunc(360*iw/ih/2)*2)"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn la_miniatura_es_lo_que_ffmpeg_saca() {
        let (dir, lib, video, _) = library_with_video();
        let job = lib.viewing_job(video).unwrap().unwrap();
        let ff = ffmpeg_falso(dir.path(), "printf JPEG");
        assert_eq!(extract_thumbnail(&ff, lib.root(), &job).unwrap(), b"JPEG");
        let mudo = ffmpeg_falso(dir.path(), "echo 'Output file is empty' >&2");
        match extract_thumbnail(&mudo, lib.root(), &job).unwrap_err() {
            Error::ViewingFailed(m) => assert!(m.contains("empty")),
            otro => panic!("{otro:?}"),
        }
    }

    #[test]
    fn el_trabajo_es_solo_de_videos_con_huella_valida() {
        let (_dir, lib, video, foto) = library_with_video();
        let job = lib.viewing_job(video).unwrap().unwrap();
        assert_eq!(job.id, video);
        assert!(lib.viewing_job(foto).unwrap().is_none());
        assert!(lib.viewing_job(9999).unwrap().is_none());
        assert!(lib.viewing_copy(video).unwrap().is_none());
    }

    #[test]
    fn cuenta_borra_y_limpia_solo_lo_suyo() {
        let (_dir, lib, video, _) = library_with_video();
        let job = lib.viewing_job(video).unwrap().unwrap();
        let copy = lib
            .root()
            .join(viewing_rel_path(&job.content_hash).unwrap());
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::write(&copy, b"12345").unwrap();
        // Algo que no es una copia no se cuenta ni se borra.
        let ajeno = copy.parent().unwrap().join("nota.txt");
        fs::write(&ajeno, b"x").unwrap();
        assert_eq!(lib.viewing_copy(video).unwrap(), Some(copy.clone()));
        assert_eq!(
            lib.viewing_usage(),
            ViewingUsage {
                videos: 1,
                bytes: 5
            }
        );

        let tmp = lib.root().join(DATA_DIR).join(TMP_DIR);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("visionado-x.mp4"), b"a medias").unwrap();
        fs::write(tmp.join("otra-cosa.part"), b"de otro").unwrap();
        lib.clean_partial_viewing();
        assert!(!tmp.join("visionado-x.mp4").exists());
        assert!(tmp.join("otra-cosa.part").exists());

        assert_eq!(
            lib.clear_viewing_copies().unwrap(),
            ViewingUsage {
                videos: 1,
                bytes: 5
            }
        );
        assert!(!copy.exists());
        assert!(ajeno.exists());
        assert_eq!(lib.viewing_usage(), ViewingUsage::default());
    }

    #[test]
    fn sin_ffmpeg_lo_dice_y_no_deja_nada() {
        let (_dir, lib, video, _) = library_with_video();
        let job = lib.viewing_job(video).unwrap().unwrap();
        let cancel = AtomicBool::new(false);
        let err = prepare(
            Path::new("/no/existe/ffmpeg"),
            lib.root(),
            &job,
            &cancel,
            |_| {},
        )
        .unwrap_err();
        assert!(matches!(err, Error::FfmpegMissing));
        assert_eq!(lib.viewing_usage(), ViewingUsage::default());
    }

    /// Un ffmpeg de mentira: un guion que imita su salida.
    #[cfg(unix)]
    fn ffmpeg_falso(dir: &Path, cuerpo: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("ffmpeg-falso");
        fs::write(&path, format!("#!/bin/sh\n{cuerpo}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn prepara_la_copia_con_progreso_y_la_reutiliza() {
        let (dir, lib, video, _) = library_with_video();
        // El destino es el último argumento.
        let ff = ffmpeg_falso(
            dir.path(),
            r#"for a; do dest="$a"; done
echo out_time_us=500000
echo progress=continue
printf copia > "$dest"
echo progress=end"#,
        );
        let mut job = lib.viewing_job(video).unwrap().unwrap();
        job.duration_ms = Some(1000);
        let cancel = AtomicBool::new(false);
        let mut avances = Vec::new();
        let dest = prepare(&ff, lib.root(), &job, &cancel, |p| avances.push(p)).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"copia");
        assert!(avances.contains(&0.5));
        assert_eq!(*avances.last().unwrap(), 1.0);
        assert_eq!(lib.viewing_copy(video).unwrap(), Some(dest.clone()));
        // La segunda vez no se lanza ffmpeg.
        let roto = ffmpeg_falso(dir.path(), "exit 1");
        assert_eq!(
            prepare(&roto, lib.root(), &job, &cancel, |_| {}).unwrap(),
            dest
        );
    }

    #[cfg(unix)]
    #[test]
    fn un_fallo_da_el_motivo_y_no_deja_nada() {
        let (dir, lib, video, _) = library_with_video();
        let ff = ffmpeg_falso(
            dir.path(),
            r#"for a; do dest="$a"; done
printf medio > "$dest"
echo "Invalid data found when processing input" >&2
exit 1"#,
        );
        let job = lib.viewing_job(video).unwrap().unwrap();
        let err = prepare(&ff, lib.root(), &job, &AtomicBool::new(false), |_| {}).unwrap_err();
        match err {
            Error::ViewingFailed(motivo) => assert!(motivo.contains("Invalid data")),
            otro => panic!("esperaba ViewingFailed, no {otro:?}"),
        }
        assert_eq!(lib.viewing_usage(), ViewingUsage::default());
        let tmp = lib.root().join(DATA_DIR).join(TMP_DIR);
        assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn disco_lleno() {
        let (dir, lib, video, _) = library_with_video();
        let ff = ffmpeg_falso(
            dir.path(),
            r#"echo "Error writing trailer: No space left on device" >&2; exit 1"#,
        );
        let job = lib.viewing_job(video).unwrap().unwrap();
        let err = prepare(&ff, lib.root(), &job, &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(matches!(err, Error::DiskFull));
    }

    #[cfg(unix)]
    #[test]
    fn cancelar_para_ffmpeg_y_borra_lo_hecho() {
        let (dir, lib, video, _) = library_with_video();
        let ff = ffmpeg_falso(
            dir.path(),
            r#"for a; do dest="$a"; done
printf medio > "$dest"
echo out_time_us=1
exec sleep 30"#,
        );
        let job = lib.viewing_job(video).unwrap().unwrap();
        let cancel = AtomicBool::new(false);
        let inicio = std::time::Instant::now();
        let err = prepare(&ff, lib.root(), &job, &cancel, |_| {
            cancel.store(true, Ordering::Relaxed);
        })
        .unwrap_err();
        assert!(matches!(err, Error::ViewingCancelled));
        assert!(inicio.elapsed() < Duration::from_secs(10));
        let tmp = lib.root().join(DATA_DIR).join(TMP_DIR);
        assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
        assert_eq!(lib.viewing_usage(), ViewingUsage::default());
    }
}
