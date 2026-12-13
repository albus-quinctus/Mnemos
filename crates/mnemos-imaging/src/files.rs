//! Lectura de archivos que no ha escrito MNEMOS: originales, `.json` de
//! Takeout, `.xmp` sueltos, recetas y miniaturas.
//!
//! Solo se abren archivos normales: ni enlaces simbólicos (igual que el
//! recorrido de la importación), ni FIFOs (abrir uno para leer se queda
//! esperando a que alguien escriba), ni dispositivos como `/dev/zero`, que
//! dicen medir 0 bytes y no se acaban nunca. Lo que se lee entero en memoria
//! lleva además un tope de tamaño.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

/// Mayor imagen que se lee entera en memoria para decodificarla o servirla
/// tal cual: 512 MiB, lo mismo que puede reservar el decodificador para los
/// píxeles. Una imagen de más ocupa casi siempre más de eso ya decodificada
/// (los formatos comprimen o, como el TIFF sin comprimir, guardan los píxeles
/// tal cual), así que tampoco se podría decodificar.
pub const MAX_IMAGE_FILE: u64 = 512 * 1024 * 1024;

/// Mayor miniatura guardada que se lee: 16 MiB. Las de las fotos miden como
/// mucho 1080 × 360 píxeles (algo más de 1 MiB sin comprimir) y las de los
/// vídeos se aceptan hasta 2 MiB.
pub const MAX_THUMBNAIL_FILE: u64 = 16 * 1024 * 1024;

/// Abre `path` solo si es un archivo normal, sin seguir enlaces simbólicos.
///
/// Se mira el tipo antes de abrir, para no quedarse esperando en un FIFO, y
/// otra vez sobre el archivo ya abierto, por si lo cambiaron entre medias.
pub fn open_regular(path: &Path) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(not_regular());
    }
    let file = File::open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(not_regular());
    }
    Ok(file)
}

/// Lee entero `path` si es un archivo normal (ver [`open_regular`]) de
/// `max` bytes como mucho. Si pasa de ahí, devuelve un error de tipo
/// [`io::ErrorKind::FileTooLarge`] sin leerlo: el tamaño se mira antes y la
/// lectura nunca pasa de `max + 1` bytes, aunque el archivo crezca mientras.
pub fn read_regular_limited(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let file = open_regular(path)?;
    let len = file.metadata()?.len();
    if len > max {
        return Err(too_large(max));
    }
    read_capped(file, max, len)
}

/// Lee `reader` hasta el final si no pasa de `max` bytes. `hint` es el
/// tamaño esperado, para reservar la memoria de una vez.
fn read_capped(reader: impl Read, max: u64, hint: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(usize::try_from(hint.min(max)).unwrap_or(0));
    reader.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(too_large(max));
    }
    Ok(bytes)
}

/// Indica si `err` es el de un archivo que pasa del tope.
pub fn is_too_large(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::FileTooLarge
}

fn not_regular() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "no es un archivo normal")
}

fn too_large(max: u64) -> io::Error {
    io::Error::new(
        io::ErrorKind::FileTooLarge,
        format!("el archivo pasa de {max} bytes"),
    )
}

/// Pruebas: hace que `path` mida `len` bytes sin ocupar disco, como archivo
/// disperso. Lo crea si no existe y conserva lo que ya tenga.
///
/// En Unix basta con alargarlo: lo que no se escribe no ocupa disco. En
/// Windows, NTFS reserva de verdad todo el tamaño (64 GiB llenan el disco de
/// la CI) salvo que antes se marque el archivo como disperso con
/// `fsutil sparse setflag`. Si `fsutil` falla o no existe, el archivo mide
/// `tope + 1`: lo justo para pasar del tope, que es lo que se comprueba (por
/// los metadatos, sin leerlo).
#[cfg(test)]
pub(crate) fn archivo_disperso(path: &Path, len: u64, tope: u64) {
    // Se crea y se cierra antes de llamar a `fsutil`, que lo abre por su cuenta.
    drop(
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .unwrap(),
    );
    let len = if cfg!(windows) && !marca_dispersa(path) {
        tope + 1
    } else {
        len
    };
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

/// Marca `path` como disperso en NTFS. Indica si se ha podido.
#[cfg(test)]
fn marca_dispersa(path: &Path) -> bool {
    std::process::Command::new("fsutil")
        .args(["sparse", "setflag"])
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_archivos_normales_hasta_el_tope() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        fs::write(&path, b"12345").unwrap();
        assert_eq!(read_regular_limited(&path, 5).unwrap(), b"12345");
        let err = read_regular_limited(&path, 4).unwrap_err();
        assert!(is_too_large(&err), "{err}");
        assert_eq!(
            read_regular_limited(&dir.path().join("no.json"), 5)
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        // Una carpeta tampoco es un archivo normal.
        assert!(!is_too_large(
            &read_regular_limited(dir.path(), 5).unwrap_err()
        ));
    }

    #[test]
    fn un_archivo_enorme_no_se_lee() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("enorme.jpg");
        // Disperso: mide 64 GiB sin ocupar disco. Leerlo agotaría la memoria.
        archivo_disperso(&path, 64 << 30, MAX_IMAGE_FILE);
        assert!(is_too_large(
            &read_regular_limited(&path, MAX_IMAGE_FILE).unwrap_err()
        ));
    }

    #[test]
    fn la_lectura_se_corta_aunque_el_archivo_crezca() {
        // Un lector sin fin, como un archivo que crece mientras se lee.
        let err = read_capped(io::repeat(0), 1 << 20, 10).unwrap_err();
        assert!(is_too_large(&err));
        assert_eq!(read_capped(&b"abc"[..], 3, 0).unwrap(), b"abc");
    }

    /// Crea un FIFO con `mkfifo`, o `None` si no se puede (entonces la prueba
    /// se salta).
    #[cfg(unix)]
    fn mkfifo(path: &Path) -> Option<()> {
        let status = std::process::Command::new("mkfifo")
            .arg(path)
            .status()
            .ok()?;
        status.success().then_some(())
    }

    /// Ejecuta `f` en otro hilo y falla si no acaba en 20 s, por ejemplo
    /// porque se ha quedado esperando en un FIFO. El hilo bloqueado no impide
    /// que terminen las pruebas.
    #[cfg(unix)]
    fn sin_bloquearse<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        let hilo = std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        let value = rx
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("la lectura se ha quedado esperando en el FIFO");
        hilo.join().unwrap();
        value
    }

    #[cfg(unix)]
    #[test]
    fn no_abre_fifos_ni_sigue_enlaces() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("tuberia.json");
        if mkfifo(&fifo).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        let ruta = fifo.clone();
        let err = sin_bloquearse(move || read_regular_limited(&ruta, 1 << 20)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);

        let cero = dir.path().join("cero.json");
        std::os::unix::fs::symlink("/dev/zero", &cero).unwrap();
        assert_eq!(
            read_regular_limited(&cero, 1 << 20).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );

        // Ni siquiera un enlace a un archivo normal.
        let normal = dir.path().join("normal.json");
        fs::write(&normal, b"{}").unwrap();
        let enlace = dir.path().join("enlace.json");
        std::os::unix::fs::symlink(&normal, &enlace).unwrap();
        assert!(open_regular(&enlace).is_err());
        assert!(open_regular(&normal).is_ok());
    }

    /// Los lectores de originales no se quedan esperando si alguien cambió la
    /// foto por un FIFO después de indexarla.
    #[cfg(unix)]
    #[test]
    fn los_lectores_de_originales_no_abren_fifos() {
        let dir = tempfile::tempdir().unwrap();
        let mut fifos = Vec::new();
        for nombre in ["foto.jpg", "foto.png", "clip.mov", "clip.mp", "foto.dng"] {
            let fifo = dir.path().join(nombre);
            if mkfifo(&fifo).is_none() {
                eprintln!("sin mkfifo: se salta la prueba");
                return;
            }
            fifos.push(fifo);
        }
        sin_bloquearse(move || {
            for f in &fifos {
                assert_eq!(crate::dimensions(f), None, "{}", f.display());
                assert_eq!(crate::orientation(f), None);
                assert!(crate::capture_time(f).is_none());
                assert!(crate::camera_info(f).is_none());
                assert!(crate::video_info(f).is_none());
                assert!(crate::motion_clip(f).is_none());
                assert!(crate::video_info_at(f, 0, 1).is_none());
                assert!(crate::apple_content_id(f).is_none());
                assert!(crate::read_xmp(f).is_none());
                assert!(!crate::is_video(f) || crate::has_extension(f, &["mov"]));
                assert!(crate::edited_copy(f, 1, &Default::default()).is_err());
                assert!(crate::web_mime(f).is_err() || crate::is_raw(f));
                assert!(crate::thumbnail(f, 1).is_err());
                assert!(crate::perceptual_hash_file(f).is_err());
                assert!(crate::raw_preview(f).is_err());
            }
        });
    }

    /// Ni siguen un enlace simbólico que ocupa el sitio de un original, aunque
    /// apunte a una foto o a un vídeo de verdad.
    #[cfg(unix)]
    #[test]
    fn los_lectores_de_originales_no_siguen_enlaces() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let dir = tempfile::tempdir().unwrap();
        let enlace = |nombre: &str| {
            let link = dir.path().join(nombre);
            std::os::unix::fs::symlink(fixtures.join(nombre), &link).unwrap();
            link
        };
        let foto = enlace("orientacion-6.jpg");
        let fecha = enlace("fecha-exif.jpg");
        let video = enlace("video-camara.mov");
        let png = enlace("degradado.png");
        // Sin el enlace, se leen.
        assert_eq!(
            crate::orientation(&fixtures.join("orientacion-6.jpg")),
            Some(6)
        );
        assert!(crate::video_info(&fixtures.join("video-camara.mov")).is_some());

        assert_eq!(crate::dimensions(&foto), None);
        assert_eq!(crate::orientation(&foto), None);
        assert!(crate::capture_time(&fecha).is_none());
        assert!(crate::read_xmp(&fecha).is_none());
        assert!(crate::camera_info(&video).is_none());
        assert!(crate::video_info(&video).is_none());
        assert!(crate::video_info_at(&video, 0, 16).is_none());
        assert!(crate::edited_copy(&png, 1, &Default::default()).is_err());
        assert!(crate::thumbnail(&png, 1).is_err());
    }
}
