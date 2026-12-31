//! Copias de visionado de los vídeos que el motor web no reproduce (spec 031,
//! decisión 014). La conversión la hace `mnemos_core::viewing` con el
//! `ffmpeg.exe` que va junto a MNEMOS en Windows; aquí se busca ese ffmpeg, se
//! lanza en un hilo, se avisa del progreso a la interfaz y se sirve la copia.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mnemos_core::thumbnails::ThumbnailEvent;
use mnemos_core::viewing::{self, ViewingUsage};
use mnemos_core::{Library, PhotoMedia, RelPath};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{OpenLibrary, lock, media, with_library};

/// Cada cuánto, como mucho, se avisa del progreso.
const INTERVALO: Duration = Duration::from_millis(250);

/// La preparación en marcha, si la hay. Solo una a la vez.
#[derive(Default)]
pub struct Visionado(Mutex<Option<Marcha>>);

struct Marcha {
    id: i64,
    cancelar: Arc<AtomicBool>,
}

/// Lo que recibe la interfaz en el evento `visionado`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EventoVisionado {
    pub id: i64,
    /// `en_curso`, `lista`, `cancelada` o `fallida`.
    pub estado: &'static str,
    /// Fracción hecha, de 0 a 1.
    pub fraccion: f64,
    /// Con `fallida`, el motivo para el usuario.
    pub error: Option<String>,
}

/// El ffmpeg que se usa: el de `MNEMOS_FFMPEG` si está (para desarrollo y
/// pruebas), o en Windows el `ffmpeg.exe` junto al ejecutable de MNEMOS. En
/// Linux y macOS no hay (spec 031: allí reproduce el motor web).
pub fn ruta_ffmpeg() -> Option<PathBuf> {
    if let Some(ruta) = std::env::var_os("MNEMOS_FFMPEG").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(ruta));
    }
    if cfg!(windows) {
        let exe = std::env::current_exe().ok()?;
        return Some(exe.parent()?.join("ffmpeg.exe"));
    }
    None
}

/// Si una petición de `visionado/<id>` se puede servir como el vídeo de su
/// copia: devuelve el tipo y los datos con la ruta de la copia. Cualquier
/// otro tipo pasa tal cual. `None` si el elemento no tiene huella válida.
pub fn como_video(kind: media::Kind, mut datos: PhotoMedia) -> Option<(media::Kind, PhotoMedia)> {
    if kind != media::Kind::Viewing {
        return Some((kind, datos));
    }
    let rel = viewing::viewing_rel_path(datos.content_hash.as_deref()?)?;
    datos.rel_path = RelPath::new(&rel).ok()?;
    datos.edit = None;
    Some((media::Kind::Video, datos))
}

/// Si en este equipo se pueden preparar copias: hay ffmpeg junto a MNEMOS.
#[tauri::command]
pub fn visionado_disponible() -> bool {
    ruta_ffmpeg().is_some_and(|ruta| ruta.is_file())
}

/// Si el vídeo `id` ya tiene su copia de visionado.
#[tauri::command]
pub fn hay_visionado(id: i64, estado: State<'_, OpenLibrary>) -> Result<bool, String> {
    with_library(&estado, |lib| Ok(lib.viewing_copy(id)?.is_some()))
}

/// Empieza a preparar la copia del vídeo `id`. Si había otra en marcha, la
/// cancela. El progreso y el final llegan en el evento `visionado`.
#[tauri::command]
pub fn preparar_visionado(
    id: i64,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    visionado: State<'_, Visionado>,
) -> Result<(), String> {
    let ffmpeg = ruta_ffmpeg().ok_or_else(|| mnemos_core::Error::FfmpegMissing.to_string())?;
    let (root, trabajo) = with_library(&estado, |lib| {
        Ok((lib.root().to_path_buf(), lib.viewing_job(id)?))
    })?;
    let trabajo = trabajo.ok_or("no es un vídeo de la biblioteca")?;
    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let mut marcha = lock(&visionado.0);
        if let Some(anterior) = marcha.as_ref() {
            if anterior.id == id {
                return Ok(());
            }
            anterior.cancelar.store(true, Ordering::Relaxed);
        }
        *marcha = Some(Marcha {
            id,
            cancelar: Arc::clone(&cancelar),
        });
    }
    let emisor = app.clone();
    std::thread::spawn(move || {
        let mut ultimo: Option<Instant> = None;
        let resultado = viewing::prepare(&ffmpeg, &root, &trabajo, &cancelar, |fraccion| {
            if ultimo.is_some_and(|t| t.elapsed() < INTERVALO) {
                return;
            }
            ultimo = Some(Instant::now());
            let _ = emisor.emit(
                "visionado",
                EventoVisionado {
                    id,
                    estado: "en_curso",
                    fraccion,
                    error: None,
                },
            );
        });
        let evento = match resultado {
            Ok(_) => EventoVisionado {
                id,
                estado: "lista",
                fraccion: 1.0,
                error: None,
            },
            Err(mnemos_core::Error::ViewingCancelled) => EventoVisionado {
                id,
                estado: "cancelada",
                fraccion: 0.0,
                error: None,
            },
            Err(e) => EventoVisionado {
                id,
                estado: "fallida",
                fraccion: 0.0,
                error: Some(motivo(&e)),
            },
        };
        // Se libera antes de avisar, si sigue siendo la suya.
        {
            let estado = emisor.state::<Visionado>();
            let mut marcha = lock(&estado.0);
            if marcha
                .as_ref()
                .is_some_and(|m| Arc::ptr_eq(&m.cancelar, &cancelar))
            {
                marcha.take();
            }
        }
        let _ = emisor.emit("visionado", evento);
    });
    Ok(())
}

/// El motivo de un fallo, como lo ve el usuario.
fn motivo(error: &mnemos_core::Error) -> String {
    match error {
        mnemos_core::Error::OriginalMissing(_) => "El archivo no está disponible".to_owned(),
        mnemos_core::Error::DiskFull => "No queda sitio en el disco".to_owned(),
        mnemos_core::Error::FfmpegMissing => "Falta el componente de vídeo de MNEMOS".to_owned(),
        otro => otro.to_string(),
    }
}

/// Para la preparación del vídeo `id`, si es la que está en marcha. Lo hecho
/// se borra.
#[tauri::command]
pub fn cancelar_visionado(id: i64, visionado: State<'_, Visionado>) {
    if let Some(m) = lock(&visionado.0).as_ref().filter(|m| m.id == id) {
        m.cancelar.store(true, Ordering::Relaxed);
    }
}

/// Saca con ffmpeg la miniatura de un vídeo que la interfaz no ha podido
/// (spec 031, tarea 7), la guarda y avisa a la cuadrícula como la cola de
/// miniaturas. Es asíncrono: ffmpeg corre fuera del hilo de la interfaz.
#[tauri::command]
pub async fn miniatura_con_ffmpeg(
    id: i64,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
) -> Result<(), String> {
    let ffmpeg = ruta_ffmpeg().ok_or_else(|| mnemos_core::Error::FfmpegMissing.to_string())?;
    let (root, trabajo) = with_library(&estado, |lib| {
        Ok((lib.root().to_path_buf(), lib.viewing_job(id)?))
    })?;
    let trabajo = trabajo.ok_or("no es un vídeo de la biblioteca")?;
    let jpeg = tauri::async_runtime::spawn_blocking(move || {
        viewing::extract_thumbnail(&ffmpeg, &root, &trabajo)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    let copias = with_library(&estado, |lib| lib.save_video_thumbnail(id, &jpeg))?
        .ok_or("no es un vídeo de la biblioteca")?;
    let _ = app.emit("miniaturas", ThumbnailEvent::Ready { photo_ids: copias });
    Ok(())
}

/// Cuántas copias de visionado hay y cuánto ocupan (Ajustes).
#[tauri::command]
pub async fn uso_visionado(estado: State<'_, OpenLibrary>) -> Result<ViewingUsage, String> {
    with_library(&estado, |lib| Ok(lib.viewing_usage()))
}

/// Borra todas las copias de visionado (Ajustes). Antes para la preparación
/// en marcha. Devuelve lo liberado.
#[tauri::command]
pub async fn borrar_visionado(
    estado: State<'_, OpenLibrary>,
    visionado: State<'_, Visionado>,
) -> Result<ViewingUsage, String> {
    if let Some(m) = lock(&visionado.0).as_ref() {
        m.cancelar.store(true, Ordering::Relaxed);
    }
    with_library(&estado, Library::clear_viewing_copies)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn datos(hash: Option<&str>) -> PhotoMedia {
        PhotoMedia {
            rel_path: RelPath::new("Originales/v.mp4").unwrap(),
            content_hash: hash.map(str::to_owned),
            orientation: 1,
            edit: None,
        }
    }

    #[test]
    fn la_copia_se_sirve_como_un_video() {
        let hash = "cd".repeat(32);
        let (kind, copia) = como_video(media::Kind::Viewing, datos(Some(&hash))).unwrap();
        assert_eq!(kind, media::Kind::Video);
        assert_eq!(
            copia.rel_path.as_str(),
            format!(".mnemos/visionado/v1/cd/{hash}.mp4")
        );
        // Sin huella, o con una rara, no hay copia que servir.
        assert!(como_video(media::Kind::Viewing, datos(None)).is_none());
        assert!(como_video(media::Kind::Viewing, datos(Some("../x"))).is_none());
        // Lo demás pasa tal cual.
        let (kind, igual) = como_video(media::Kind::Video, datos(Some(&hash))).unwrap();
        assert_eq!(kind, media::Kind::Video);
        assert_eq!(igual.rel_path.as_str(), "Originales/v.mp4");
    }
}
