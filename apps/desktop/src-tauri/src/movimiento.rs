//! Comandos de las fotos con movimiento (spec 025): separar una foto de su
//! vídeo y deshacerlo, los datos del clip para Detalles y abrirlo con el
//! programa del sistema cuando el motor web no lo reproduce.
//!
//! El clip incrustado se sirve con `mnemos://localhost/movimiento/<id>` (ver
//! `media.rs`); el vídeo emparejado, con `…/video/<id>` como cualquier vídeo.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use mnemos_core::LiveUndo;
use serde::Serialize;
use tauri::State;

use crate::videos::orden_abrir;
use crate::{OpenLibrary, with_library, with_library_mut};

/// Carpeta, dentro de la temporal del sistema, a la que se escriben los
/// clips para abrirlos fuera. Nunca está en la biblioteca.
const CARPETA_TEMPORAL: &str = "mnemos-movimiento";

/// Lo que Detalles enseña del movimiento de una foto.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DatosMovimiento {
    /// `"incrustada"` o `"emparejada"`.
    pub tipo: &'static str,
    /// El vídeo emparejado, si lo hay (también en una incrustada que lo
    /// tenga, como los `.MP.jpg` de Takeout con su `.MP`).
    pub video_id: Option<i64>,
    /// Nombre del archivo del vídeo emparejado: «IMG_1234.MOV».
    pub nombre_video: Option<String>,
    pub duracion_ms: Option<u64>,
    pub ancho: Option<u32>,
    pub alto: Option<u32>,
    pub codec_video: Option<String>,
    pub codec_audio: Option<String>,
    /// Instante del clip que es la foto, en microsegundos.
    pub frame_us: Option<i64>,
}

/// De dónde sale el movimiento de una foto, ya traducido a rutas.
#[derive(Debug, Clone, PartialEq)]
enum Fuente {
    /// El clip incrustado: `ruta` es la foto.
    Clip {
        ruta: PathBuf,
        offset: u64,
        length: u64,
        frame_us: Option<i64>,
        video: Option<(i64, PathBuf)>,
    },
    /// El vídeo emparejado.
    Video { id: i64, ruta: PathBuf },
}

/// El movimiento de la foto `id`: el clip incrustado si lo tiene (es lo que
/// se reproduce) y, si no, el vídeo emparejado. Solo bloquea la biblioteca
/// para leer la base de datos.
fn fuente(id: i64, estado: &OpenLibrary) -> Result<Option<Fuente>, String> {
    with_library(estado, |lib| {
        let video = lib
            .paired_video(id)?
            .map(|(video, rel)| (video, rel.to_path(lib.root())));
        if let Some((offset, length)) = lib.embedded_clip(id)? {
            let Some(media) = lib.photo_media(id)? else {
                return Ok(None);
            };
            return Ok(Some(Fuente::Clip {
                ruta: media.rel_path.to_path(lib.root()),
                offset,
                length,
                frame_us: lib.motion_frame_us(id)?,
                video,
            }));
        }
        Ok(video.map(|(id, ruta)| Fuente::Video { id, ruta }))
    })
}

fn nombre(ruta: &Path) -> Option<String> {
    ruta.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn datos(fuente: &Fuente) -> DatosMovimiento {
    let (tipo, info, video, frame_us) = match fuente {
        Fuente::Clip {
            ruta,
            offset,
            length,
            frame_us,
            video,
        } => (
            "incrustada",
            mnemos_imaging::video_info_at(ruta, *offset, *length),
            video.clone(),
            *frame_us,
        ),
        Fuente::Video { id, ruta } => (
            "emparejada",
            mnemos_imaging::video_info(ruta),
            Some((*id, ruta.clone())),
            None,
        ),
    };
    let info = info.unwrap_or_default();
    DatosMovimiento {
        tipo,
        video_id: video.as_ref().map(|(id, _)| *id),
        nombre_video: video.as_ref().and_then(|(_, ruta)| nombre(ruta)),
        duracion_ms: info.duration_ms,
        ancho: info.width,
        alto: info.height,
        codec_video: info.video_codec,
        codec_audio: info.audio_codec,
        frame_us,
    }
}

/// Separa una foto de su movimiento (o un vídeo de su foto). Devuelve lo
/// que hace falta para deshacerlo con `deshacer_movimiento`.
#[tauri::command]
pub fn separar_movimiento(id: i64, estado: State<'_, OpenLibrary>) -> Result<LiveUndo, String> {
    with_library_mut(&estado, |lib| lib.unlink_live(id))
}

/// Deshace `separar_movimiento`.
#[tauri::command]
pub fn deshacer_movimiento(undo: LiveUndo, estado: State<'_, OpenLibrary>) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.restore_live(&undo))
}

/// Duración, tamaño y códecs del movimiento de la foto `id`, o `null` si no
/// tiene. Es asíncrono para leer el disco fuera del hilo de la interfaz.
#[tauri::command]
pub async fn datos_movimiento(
    id: i64,
    estado: State<'_, OpenLibrary>,
) -> Result<Option<DatosMovimiento>, String> {
    Ok(fuente(id, &estado)?.as_ref().map(datos))
}

/// Abre el movimiento de la foto `id` con el programa del sistema. El clip
/// incrustado se escribe antes en la carpeta temporal del sistema (nunca en
/// la biblioteca); el vídeo emparejado se abre en su sitio, sin copiarlo.
#[tauri::command]
pub fn abrir_movimiento_fuera(id: i64, estado: State<'_, OpenLibrary>) -> Result<(), String> {
    let ruta = match fuente(id, &estado)?.ok_or("la foto no tiene movimiento")? {
        Fuente::Clip {
            ruta,
            offset,
            length,
            ..
        } => {
            let carpeta = std::env::temp_dir().join(CARPETA_TEMPORAL);
            escribir_clip(&ruta, offset, length, &carpeta, id)
                .map_err(|e| format!("no se puede preparar el clip: {e}"))?
        }
        Fuente::Video { ruta, .. } => {
            if !ruta.is_file() {
                return Err("el archivo no está en el disco".into());
            }
            ruta
        }
    };
    orden_abrir(&ruta)?
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("no se puede abrir el vídeo: {e}"))
}

/// Copia por trozos los `length` bytes del clip que empiezan en `offset`
/// dentro de `origen` a `carpeta/<id>.mp4` (o `.mov` si es QuickTime) y
/// devuelve la ruta. Reemplaza el de una vez anterior, pero solo al terminar:
/// escribe a un temporal y lo renombra. `origen` solo se lee.
fn escribir_clip(
    origen: &Path,
    offset: u64,
    length: u64,
    carpeta: &Path,
    id: i64,
) -> io::Result<PathBuf> {
    // Solo un archivo normal: ni un FIFO, que dejaría la copia esperando, ni
    // un enlace a otro archivo.
    let mut archivo = mnemos_imaging::open_regular(origen)?;
    let tamano = archivo.metadata()?.len();
    if length == 0 || offset.checked_add(length).is_none_or(|fin| fin > tamano) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "el clip ya no está en el archivo",
        ));
    }
    archivo.seek(SeekFrom::Start(offset))?;
    let mut cabecera = [0u8; 12];
    let quicktime = length >= 12
        && archivo.read_exact(&mut cabecera).is_ok()
        && &cabecera[4..8] == b"ftyp"
        && &cabecera[8..12] == b"qt  ";
    let ext = if quicktime { "mov" } else { "mp4" };
    fs::create_dir_all(carpeta)?;
    let destino = carpeta.join(format!("{id}.{ext}"));
    let parte = carpeta.join(format!(".{id}.{}.part", std::process::id()));
    let escrito = (|| {
        let mut salida = File::create(&parte)?;
        archivo.seek(SeekFrom::Start(offset))?;
        let copiados = io::copy(&mut (&mut archivo).take(length), &mut salida)?;
        if copiados != length {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "el archivo se ha acortado a mitad",
            ));
        }
        salida.flush()?;
        salida.sync_all()?;
        fs::rename(&parte, &destino)
    })();
    match escrito {
        Ok(()) => Ok(destino),
        Err(e) => {
            let _ = fs::remove_file(&parte);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foto_con_clip(marca: &[u8; 4]) -> (tempfile::TempDir, PathBuf, Vec<u8>, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("PXL_1.MP.jpg");
        let mut clip: Vec<u8> = (0..5000).map(|i| (i % 251) as u8).collect();
        clip[4..8].copy_from_slice(b"ftyp");
        clip[8..12].copy_from_slice(marca);
        let mut todo = vec![0xAAu8; 700];
        todo.extend(&clip);
        todo.extend([0xBB; 30]);
        fs::write(&ruta, &todo).unwrap();
        (dir, ruta, clip, todo)
    }

    #[test]
    fn escribe_el_clip_aparte_sin_tocar_la_foto() {
        let (dir, ruta, clip, todo) = foto_con_clip(b"mp42");
        let carpeta = dir.path().join("tmp").join(CARPETA_TEMPORAL);
        let destino = escribir_clip(&ruta, 700, 5000, &carpeta, 7).unwrap();
        assert_eq!(destino, carpeta.join("7.mp4"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(fs::read(&ruta).unwrap(), todo);
        // Una segunda vez reemplaza la anterior y no deja temporales.
        escribir_clip(&ruta, 700, 5000, &carpeta, 7).unwrap();
        assert_eq!(fs::read_dir(&carpeta).unwrap().count(), 1);
    }

    #[test]
    fn un_clip_quicktime_sale_como_mov_y_uno_que_no_cabe_falla() {
        let (dir, ruta, clip, _) = foto_con_clip(b"qt  ");
        let carpeta = dir.path().join("tmp");
        let destino = escribir_clip(&ruta, 700, 5000, &carpeta, 3).unwrap();
        assert_eq!(destino, carpeta.join("3.mov"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert!(escribir_clip(&ruta, 700, 9999, &carpeta, 4).is_err());
        assert!(escribir_clip(&ruta, 700, 0, &carpeta, 4).is_err());
        assert_eq!(fs::read_dir(&carpeta).unwrap().count(), 1);
    }

    #[test]
    fn los_datos_llegan_en_espanol() {
        let datos = DatosMovimiento {
            tipo: "emparejada",
            video_id: Some(9),
            nombre_video: Some("IMG_1234.MOV".into()),
            duracion_ms: Some(2800),
            ancho: Some(1440),
            alto: Some(1920),
            codec_video: Some("HEVC".into()),
            codec_audio: None,
            frame_us: None,
        };
        assert_eq!(
            serde_json::to_value(&datos).unwrap(),
            serde_json::json!({
                "tipo": "emparejada",
                "video_id": 9,
                "nombre_video": "IMG_1234.MOV",
                "duracion_ms": 2800,
                "ancho": 1440,
                "alto": 1920,
                "codec_video": "HEVC",
                "codec_audio": null,
                "frame_us": null
            })
        );
    }

    #[test]
    fn el_deshacer_viaja_como_json() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = mnemos_core::Library::create(dir.path()).unwrap();
        let undo = lib.unlink_live(1).unwrap();
        let ida: LiveUndo = serde_json::from_value(serde_json::to_value(&undo).unwrap()).unwrap();
        assert_eq!(ida, undo);
    }
}
