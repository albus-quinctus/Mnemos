//! Comandos de las fotos con movimiento (spec 025): separar una foto de su
//! vídeo y deshacerlo, los datos del clip para Detalles y abrirlo con el
//! programa del sistema cuando el motor web no lo reproduce.
//!
//! El clip incrustado se sirve con `mnemos://localhost/movimiento/<id>` (ver
//! `media.rs`); el vídeo emparejado, con `…/video/<id>` como cualquier vídeo.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use mnemos_core::LiveUndo;
use serde::Serialize;
use tauri::State;
use tempfile::TempDir;

use crate::videos::orden_abrir;
use crate::{OpenLibrary, lock, with_library, with_library_mut};

/// Prefijo de la carpeta, dentro de la temporal del sistema, a la que se
/// escriben los clips para abrirlos fuera. El resto del nombre es aleatorio.
/// Nunca está en la biblioteca.
const PREFIJO_CARPETA: &str = "mnemos-movimiento-";

/// Cuántos nombres libres se prueban para un clip (`7.mp4`, `7-2.mp4`…)
/// antes de rendirse.
const MAX_NOMBRES: u32 = 1000;

/// La carpeta temporal propia de este proceso para los clips (S-06 de la
/// revisión de seguridad 0.5): nombre aleatorio y, en Unix, permisos 0700,
/// así que nadie más puede dejar nada dentro. Se crea al abrir el primer clip
/// y se borra al cerrar la app (`limpiar`) con todo lo que hay dentro, que
/// solo puede ser lo que ha escrito este proceso. Mientras la app está
/// abierta los clips siguen ahí para el reproductor externo. Si la app muere
/// sin cerrarse, la carpeta se queda en la temporal del sistema.
///
/// Antes de cada clip se comprueba que sigue siendo la misma carpeta. Si un
/// limpiador de la temporal (systemd-tmpfiles, macOS) la ha borrado, se crea
/// otra igual de segura, con otro nombre aleatorio. Si en su sitio hay un
/// enlace u otra carpeta, se rechaza y no se escribe nada.
#[derive(Default)]
pub struct ClipsTemporales(Mutex<Option<Carpeta>>);

impl ClipsTemporales {
    /// La carpeta, creada la primera vez que se pide y otra vez si la han
    /// borrado.
    fn carpeta(&self) -> io::Result<PathBuf> {
        self.carpeta_en(&std::env::temp_dir())
    }

    fn carpeta_en(&self, base: &Path) -> io::Result<PathBuf> {
        let mut carpeta = lock(&self.0);
        if let Some(actual) = carpeta.as_ref() {
            match actual.comprobar() {
                Ok(()) => return Ok(actual.dir.path().to_path_buf()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    // Ya no existe: se suelta sin intentar borrarla, por si
                    // alguien ocupa su nombre después.
                    if let Some(vieja) = carpeta.take() {
                        let _ = vieja.dir.keep();
                    }
                }
                Err(e) => return Err(e),
            }
        }
        let nueva = Carpeta::crear(base)?;
        let ruta = nueva.dir.path().to_path_buf();
        *carpeta = Some(nueva);
        Ok(ruta)
    }

    /// Borra la carpeta y los clips. Se llama al cerrar la app. Si ya no es
    /// la carpeta que creó la app (un enlace, otra carpeta), no la toca.
    pub fn limpiar(&self) {
        if let Some(carpeta) = lock(&self.0).take() {
            if carpeta.comprobar().is_ok() {
                // En Windows falla si el reproductor aún tiene el clip
                // abierto: entonces se queda en la temporal del sistema.
                let _ = carpeta.dir.close();
            } else {
                let _ = carpeta.dir.keep();
            }
        }
    }
}

/// La carpeta de los clips y, en Unix, lo que la identifica (dispositivo,
/// inodo y dueño) tal como era al crearla.
struct Carpeta {
    dir: TempDir,
    #[cfg(unix)]
    identidad: (u64, u64, u32),
}

impl Carpeta {
    fn crear(base: &Path) -> io::Result<Self> {
        let dir = crear_carpeta(base)?;
        #[cfg(unix)]
        let identidad = identidad(&fs::symlink_metadata(dir.path())?);
        Ok(Self {
            dir,
            #[cfg(unix)]
            identidad,
        })
    }

    /// Comprueba, sin seguir enlaces, que la carpeta sigue ahí, que es una
    /// carpeta y (en Unix) que es la misma que se creó, del mismo dueño y
    /// con permisos 0700. Si ha desaparecido, el error es `NotFound`.
    fn comprobar(&self) -> io::Result<()> {
        let meta = fs::symlink_metadata(self.dir.path())?;
        if !meta.is_dir() {
            return Err(io::Error::other("la carpeta temporal no es una carpeta"));
        }
        #[cfg(unix)]
        if identidad(&meta) != self.identidad {
            return Err(io::Error::other(
                "la carpeta temporal ha sido sustituida por otra",
            ));
        }
        asegurar_privada(self.dir.path())
    }
}

#[cfg(unix)]
fn identidad(meta: &fs::Metadata) -> (u64, u64, u32) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino(), meta.uid())
}

/// Crea dentro de `base` una carpeta nueva con nombre aleatorio (nunca
/// acepta una que ya exista) y se asegura de que solo la puede abrir el
/// usuario actual.
fn crear_carpeta(base: &Path) -> io::Result<TempDir> {
    let dir = tempfile::Builder::new()
        .prefix(PREFIJO_CARPETA)
        .tempdir_in(base)?;
    asegurar_privada(dir.path())?;
    Ok(dir)
}

/// Comprueba que `carpeta` es una carpeta (no un enlace) con permisos 0700 y,
/// si no los tiene, se los pone.
#[cfg(unix)]
fn asegurar_privada(carpeta: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::symlink_metadata(carpeta)?;
    if !meta.is_dir() {
        return Err(io::Error::other("la carpeta temporal no es una carpeta"));
    }
    if meta.permissions().mode() & 0o777 != 0o700 {
        fs::set_permissions(carpeta, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn asegurar_privada(carpeta: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(carpeta)?.is_dir() {
        return Err(io::Error::other("la carpeta temporal no es una carpeta"));
    }
    Ok(())
}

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
/// incrustado se escribe antes en la carpeta temporal propia de la app
/// (`ClipsTemporales`, nunca en la biblioteca); el vídeo emparejado se abre
/// en su sitio, sin copiarlo.
#[tauri::command]
pub fn abrir_movimiento_fuera(
    id: i64,
    estado: State<'_, OpenLibrary>,
    clips: State<'_, ClipsTemporales>,
) -> Result<(), String> {
    let ruta = match fuente(id, &estado)?.ok_or("la foto no tiene movimiento")? {
        Fuente::Clip {
            ruta,
            offset,
            length,
            ..
        } => clips
            .carpeta()
            .and_then(|carpeta| escribir_clip(&ruta, offset, length, &carpeta, id))
            .map_err(|e| format!("no se puede preparar el clip: {e}"))?,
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
/// devuelve la ruta. Nunca reemplaza ni sigue nada que ya exista: escribe a
/// un temporal nuevo (`create_new`, nombre aleatorio) y solo al terminar lo
/// mueve sin reemplazar a `<id>.mp4` o, si está cogido (el reproductor puede
/// tener abierto el de una vez anterior), a `<id>-2.mp4`, `<id>-3.mp4`…
/// `origen` solo se lee.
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
    // Si algo falla, el temporal se borra al soltarlo.
    let mut parte = tempfile::Builder::new()
        .prefix(&format!(".{id}."))
        .suffix(".part")
        .tempfile_in(carpeta)?;
    archivo.seek(SeekFrom::Start(offset))?;
    let salida = parte.as_file_mut();
    let copiados = io::copy(&mut (&mut archivo).take(length), salida)?;
    if copiados != length {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "el archivo se ha acortado a mitad",
        ));
    }
    salida.flush()?;
    salida.sync_all()?;
    for n in 1..=MAX_NOMBRES {
        let destino = if n == 1 {
            carpeta.join(format!("{id}.{ext}"))
        } else {
            carpeta.join(format!("{id}-{n}.{ext}"))
        };
        match parte.persist_noclobber(&destino) {
            Ok(_) => return Ok(destino),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => parte = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no queda ningún nombre libre para el clip",
    ))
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
        let carpeta = crear_carpeta(dir.path()).unwrap();
        let carpeta = carpeta.path();
        let destino = escribir_clip(&ruta, 700, 5000, carpeta, 7).unwrap();
        assert_eq!(destino, carpeta.join("7.mp4"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(fs::read(&ruta).unwrap(), todo);
        // Una segunda vez no pisa la anterior (el reproductor puede tenerla
        // abierta) y no deja temporales.
        let otra = escribir_clip(&ruta, 700, 5000, carpeta, 7).unwrap();
        assert_eq!(otra, carpeta.join("7-2.mp4"));
        assert_eq!(fs::read(&otra).unwrap(), clip);
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(fs::read_dir(carpeta).unwrap().count(), 2);
    }

    #[test]
    fn dos_clips_seguidos_no_se_pisan() {
        // Mismo `id` en dos bibliotecas distintas: cada clip con lo suyo.
        let (_a, ruta_a, clip_a, _) = foto_con_clip(b"mp42");
        let (_b, ruta_b, clip_b, _) = foto_con_clip(b"isom");
        assert_ne!(clip_a, clip_b);
        let dir = tempfile::tempdir().unwrap();
        let carpeta = crear_carpeta(dir.path()).unwrap();
        let carpeta = carpeta.path();
        let primero = escribir_clip(&ruta_a, 700, 5000, carpeta, 5).unwrap();
        let segundo = escribir_clip(&ruta_b, 700, 5000, carpeta, 5).unwrap();
        let tercero = escribir_clip(&ruta_b, 700, 5000, carpeta, 6).unwrap();
        assert_eq!(primero, carpeta.join("5.mp4"));
        assert_eq!(segundo, carpeta.join("5-2.mp4"));
        assert_eq!(tercero, carpeta.join("6.mp4"));
        assert_eq!(fs::read(&primero).unwrap(), clip_a);
        assert_eq!(fs::read(&segundo).unwrap(), clip_b);
        assert_eq!(fs::read(&tercero).unwrap(), clip_b);
        assert_eq!(fs::read_dir(carpeta).unwrap().count(), 3);
    }

    #[test]
    fn un_clip_quicktime_sale_como_mov_y_uno_que_no_cabe_falla() {
        let (dir, ruta, clip, _) = foto_con_clip(b"qt  ");
        let carpeta = crear_carpeta(dir.path()).unwrap();
        let carpeta = carpeta.path();
        let destino = escribir_clip(&ruta, 700, 5000, carpeta, 3).unwrap();
        assert_eq!(destino, carpeta.join("3.mov"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert!(escribir_clip(&ruta, 700, 9999, carpeta, 4).is_err());
        assert!(escribir_clip(&ruta, 700, 0, carpeta, 4).is_err());
        assert_eq!(fs::read_dir(carpeta).unwrap().count(), 1);
    }

    #[cfg(unix)]
    fn permisos(ruta: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(ruta).unwrap().permissions().mode() & 0o777
    }

    /// S-06: otro usuario ha preparado la carpeta de antes
    /// (`mnemos-movimiento/`) con enlaces con los nombres que usaba el clip.
    /// MNEMOS no la usa: crea una nueva, propia y con permisos 0700.
    #[cfg(unix)]
    #[test]
    fn no_usa_una_carpeta_preparada_por_otro() {
        let (dir, ruta, clip, _) = foto_con_clip(b"mp42");
        let victima = dir.path().join("victima.txt");
        fs::write(&victima, b"intacto").unwrap();
        let base = dir.path().join("tmp");
        let ajena = base.join("mnemos-movimiento");
        fs::create_dir_all(&ajena).unwrap();
        let parte = ajena.join(format!(".7.{}.part", std::process::id()));
        std::os::unix::fs::symlink(&victima, &parte).unwrap();
        std::os::unix::fs::symlink(&victima, ajena.join("7.mp4")).unwrap();

        let propia = crear_carpeta(&base).unwrap();
        let carpeta = propia.path();
        assert_ne!(carpeta, ajena);
        assert_eq!(carpeta.parent(), Some(base.as_path()));
        let nombre = carpeta.file_name().unwrap().to_string_lossy().into_owned();
        assert!(nombre.starts_with(PREFIJO_CARPETA) && nombre.len() > PREFIJO_CARPETA.len());
        assert!(fs::symlink_metadata(carpeta).unwrap().is_dir());
        assert_eq!(permisos(carpeta), 0o700);
        assert_eq!(fs::read_dir(carpeta).unwrap().count(), 0);

        let destino = escribir_clip(&ruta, 700, 5000, carpeta, 7).unwrap();
        assert_eq!(destino, carpeta.join("7.mp4"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(fs::read(&victima).unwrap(), b"intacto");
        assert!(fs::symlink_metadata(&parte).unwrap().is_symlink());
        assert_eq!(fs::read_dir(&ajena).unwrap().count(), 2);
        // Cada vez, un nombre distinto.
        let otra = crear_carpeta(&base).unwrap();
        assert_ne!(otra.path(), carpeta);
    }

    /// El clip se crea con `create_new`: si ya hay algo con su nombre, aunque
    /// sea un enlace, ni lo sigue ni lo reemplaza.
    #[cfg(unix)]
    #[test]
    fn el_clip_no_sigue_ni_reemplaza_lo_que_ya_existe() {
        let (dir, ruta, clip, _) = foto_con_clip(b"mp42");
        let victima = dir.path().join("victima.txt");
        fs::write(&victima, b"intacto").unwrap();
        let propia = crear_carpeta(dir.path()).unwrap();
        let carpeta = propia.path();
        let enlace = carpeta.join("7.mp4");
        std::os::unix::fs::symlink(&victima, &enlace).unwrap();
        let destino = escribir_clip(&ruta, 700, 5000, carpeta, 7).unwrap();
        assert_eq!(destino, carpeta.join("7-2.mp4"));
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(permisos(&destino) & 0o077, 0);
        assert!(fs::symlink_metadata(&enlace).unwrap().is_symlink());
        assert_eq!(fs::read(&victima).unwrap(), b"intacto");
    }

    #[cfg(unix)]
    #[test]
    fn asegura_los_permisos_0700_de_la_carpeta() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let abierta = dir.path().join("abierta");
        fs::create_dir(&abierta).unwrap();
        fs::set_permissions(&abierta, fs::Permissions::from_mode(0o755)).unwrap();
        asegurar_privada(&abierta).unwrap();
        assert_eq!(permisos(&abierta), 0o700);
        let enlace = dir.path().join("enlace");
        std::os::unix::fs::symlink(&abierta, &enlace).unwrap();
        assert!(asegurar_privada(&enlace).is_err());
    }

    /// Un limpiador de la temporal (systemd-tmpfiles, macOS) borra la
    /// carpeta con la app abierta: el clip siguiente la vuelve a crear, nueva,
    /// privada y vacía.
    #[test]
    fn si_borran_la_carpeta_el_clip_siguiente_la_recrea() {
        let (dir, ruta, clip, _) = foto_con_clip(b"mp42");
        let base = dir.path().join("tmp");
        fs::create_dir(&base).unwrap();
        let clips = ClipsTemporales::default();
        let primera = clips.carpeta_en(&base).unwrap();
        escribir_clip(&ruta, 700, 5000, &primera, 1).unwrap();
        fs::remove_dir_all(&primera).unwrap();

        let segunda = clips.carpeta_en(&base).unwrap();
        assert!(fs::symlink_metadata(&segunda).unwrap().is_dir());
        #[cfg(unix)]
        assert_eq!(permisos(&segunda), 0o700);
        let destino = escribir_clip(&ruta, 700, 5000, &segunda, 2).unwrap();
        assert_eq!(fs::read(&destino).unwrap(), clip);
        assert_eq!(clips.carpeta_en(&base).unwrap(), segunda);
        clips.limpiar();
        assert!(!segunda.exists());
        assert!(!primera.exists());
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
    }

    /// Si alguien cambia la carpeta por un enlace (o por otra suya), no se
    /// sigue ni se escribe nada: el clip falla. Al cerrar no se toca lo
    /// ajeno.
    #[cfg(unix)]
    #[test]
    fn si_cambian_la_carpeta_por_un_enlace_se_rechaza() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, ruta, _, _) = foto_con_clip(b"mp42");
        let base = dir.path().join("tmp");
        fs::create_dir(&base).unwrap();
        let destino_enlace = dir.path().join("ajena");
        fs::create_dir(&destino_enlace).unwrap();
        fs::set_permissions(&destino_enlace, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(destino_enlace.join("suyo.txt"), b"intacto").unwrap();
        let clips = ClipsTemporales::default();
        let carpeta = clips.carpeta_en(&base).unwrap();
        escribir_clip(&ruta, 700, 5000, &carpeta, 1).unwrap();
        fs::remove_dir_all(&carpeta).unwrap();
        std::os::unix::fs::symlink(&destino_enlace, &carpeta).unwrap();

        assert!(clips.carpeta_en(&base).is_err());
        assert!(clips.carpeta_en(&base).is_err());
        clips.limpiar();
        assert!(fs::symlink_metadata(&carpeta).unwrap().is_symlink());
        assert_eq!(fs::read_dir(&destino_enlace).unwrap().count(), 1);
        assert_eq!(
            fs::read(destino_enlace.join("suyo.txt")).unwrap(),
            b"intacto"
        );
    }

    /// Lo mismo si en su sitio aparece otra carpeta, aunque sea privada: no
    /// es la que creó la app (otro inodo, quizá otro dueño).
    #[cfg(unix)]
    #[test]
    fn si_cambian_la_carpeta_por_otra_se_rechaza() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, ruta, _, _) = foto_con_clip(b"mp42");
        let base = dir.path().join("tmp");
        fs::create_dir(&base).unwrap();
        let clips = ClipsTemporales::default();
        let carpeta = clips.carpeta_en(&base).unwrap();
        escribir_clip(&ruta, 700, 5000, &carpeta, 1).unwrap();
        // La otra se crea mientras la primera existe: otro inodo seguro.
        let otra = dir.path().join("otra");
        fs::create_dir(&otra).unwrap();
        fs::set_permissions(&otra, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(otra.join("suyo.txt"), b"intacto").unwrap();
        fs::remove_dir_all(&carpeta).unwrap();
        fs::rename(&otra, &carpeta).unwrap();

        assert!(clips.carpeta_en(&base).is_err());
        clips.limpiar();
        assert_eq!(fs::read(carpeta.join("suyo.txt")).unwrap(), b"intacto");
    }

    #[test]
    fn la_carpeta_de_la_app_es_una_por_proceso_y_se_borra_al_cerrar() {
        let (_dir, ruta, clip, _) = foto_con_clip(b"mp42");
        let clips = ClipsTemporales::default();
        let carpeta = clips.carpeta().unwrap();
        assert_eq!(clips.carpeta().unwrap(), carpeta);
        assert_eq!(carpeta.parent(), Some(std::env::temp_dir().as_path()));
        assert_ne!(carpeta, std::env::temp_dir().join("mnemos-movimiento"));
        #[cfg(unix)]
        assert_eq!(permisos(&carpeta), 0o700);
        let destino = escribir_clip(&ruta, 700, 5000, &carpeta, 1).unwrap();
        assert_eq!(fs::read(&destino).unwrap(), clip);
        clips.limpiar();
        assert!(!carpeta.exists());
        // Si se vuelve a pedir, otra nueva.
        let nueva = clips.carpeta().unwrap();
        assert_ne!(nueva, carpeta);
        clips.limpiar();
        assert!(!nueva.exists());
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
