//! Exportar una foto a una carpeta fuera de la biblioteca (spec 008).
//!
//! Lee el original y escribe una copia nueva en el destino: nunca toca el
//! original ni la base de datos, y nunca sobrescribe un archivo del destino.
//! Si la foto tiene una versión editada a la vista (spec 009), se exporta esa:
//! la receta se aplica al exportar, sobre el original leído.

use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::copies::copy_name;
use crate::error::{Error, Result};
use crate::files::hash_file;
use crate::library::{DATA_DIR, DB_FILE, Library, ORIGINALS_DIR, PhotoMedia};
use crate::live::MotionMedia;

/// Tamaño de la foto exportada. Con una edición a la vista, los dos tamaños
/// salen con la edición aplicada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportSize {
    /// Copia exacta del archivo, con sus metadatos. Si la foto está
    /// editada, la foto editada a tamaño completo (JPEG 95 o PNG, como
    /// «Guardar como copia») con el EXIF del original.
    Original,
    /// JPEG con el lado mayor de [`mnemos_imaging::EXPORT_MAX_SIDE`] como
    /// mucho, ya girado y sin metadatos.
    #[serde(rename = "reducida")]
    Reduced,
}

impl Library {
    /// Exporta la foto `id` a la carpeta `dest_dir` y devuelve la ruta del
    /// archivo creado. Con `incluir_movimiento`, deja junto a ella su
    /// movimiento (spec 025, ver [`export_motion`]).
    pub fn export_photo(
        &self,
        id: i64,
        dest_dir: &Path,
        size: ExportSize,
        incluir_movimiento: bool,
    ) -> Result<PathBuf> {
        let media = self.photo_media(id)?.ok_or(Error::PhotoNotFound(id))?;
        let motion = if incluir_movimiento {
            self.motion_media(id)?
        } else {
            None
        };
        let path = export(&self.root, &media, dest_dir, size)?;
        if let Some(motion) = &motion {
            export_motion(&self.root, &media, motion, dest_dir)?;
        }
        Ok(path)
    }

    /// «Guardar como…» de la foto `id` en `dest_file` (ver
    /// [`export_to_file`]).
    pub fn save_photo_as(&self, id: i64, dest_file: &Path) -> Result<PathBuf> {
        let media = self.photo_media(id)?.ok_or(Error::PhotoNotFound(id))?;
        export_to_file(&self.root, &media, dest_file)
    }
}

/// Exporta la foto `media` de la biblioteca de `root` a `dest_dir`. No
/// necesita la base de datos, así que se puede llamar sin tener la biblioteca
/// bloqueada.
pub fn export(
    root: &Path,
    media: &PhotoMedia,
    dest_dir: &Path,
    size: ExportSize,
) -> Result<PathBuf> {
    if inside(root, dest_dir)? {
        return Err(Error::DestinationInsideLibrary(dest_dir.to_owned()));
    }
    let src = media.rel_path.to_path(root);
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::NonUtf8Path(src.clone()))?;
    if !src.is_file() {
        return Err(Error::OriginalMissing(media.rel_path.to_string()));
    }
    if let Some(edit) = &media.edit {
        return export_edited(media, &src, &edit.geometry, dest_dir, size, name);
    }
    match size {
        ExportSize::Original => {
            // Por trozos, sin cargar el archivo en memoria: un vídeo puede
            // ocupar varios GB (spec 019). Solo un archivo normal: un original
            // cambiado por un FIFO o un enlace da un error de lectura.
            let hash = hash_file(&src)?;
            let modified = fs::metadata(&src)?.modified()?;
            write_new(dest_dir, name, |out| {
                io::copy(&mut mnemos_imaging::open_regular(&src)?, out)?;
                out.set_modified(modified)?;
                Ok(())
            })
            .and_then(|dest| verify(dest, &hash, &src))
        }
        ExportSize::Reduced if mnemos_imaging::is_video(&src) => {
            Err(Error::VideoNotReducible(media.rel_path.to_string()))
        }
        ExportSize::Reduced => {
            let img = match mnemos_imaging::export_image(&src, media.orientation) {
                Ok(img) => img,
                Err(mnemos_imaging::ThumbnailError::Io(e)) => return Err(e.into()),
                Err(_) => return Err(Error::CannotReduce(media.rel_path.to_string())),
            };
            write_new(dest_dir, &format!("{}.jpg", stem_of(name)), |out| {
                out.write_all(&img.jpeg)
            })
        }
    }
}

/// Exporta a `dest_dir` el movimiento (spec 025) de la foto `media` y
/// devuelve la ruta del archivo creado. El vídeo emparejado sale como
/// cualquier vídeo, con su nombre; el clip incrustado se copia por trozos del
/// original a un archivo nuevo `<nombre de la foto>.mp4` (o `.mov` si su
/// contenedor es QuickTime). Mismas reglas que [`export`]: nunca dentro de la
/// biblioteca, nunca encima de otro archivo y el original solo se lee.
pub fn export_motion(
    root: &Path,
    media: &PhotoMedia,
    motion: &MotionMedia,
    dest_dir: &Path,
) -> Result<PathBuf> {
    match motion {
        MotionMedia::Video { rel_path, .. } => {
            let video = PhotoMedia {
                rel_path: rel_path.clone(),
                content_hash: None,
                orientation: 1,
                edit: None,
            };
            export(root, &video, dest_dir, ExportSize::Original)
        }
        &MotionMedia::Clip { offset, length } => {
            if inside(root, dest_dir)? {
                return Err(Error::DestinationInsideLibrary(dest_dir.to_owned()));
            }
            let src = media.rel_path.to_path(root);
            let name = src
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| Error::NonUtf8Path(src.clone()))?;
            if !src.is_file() {
                return Err(Error::OriginalMissing(media.rel_path.to_string()));
            }
            let mut file = mnemos_imaging::open_regular(&src)?;
            let len = file.metadata()?.len();
            if offset.checked_add(length).is_none_or(|end| end > len) {
                return Err(Error::CopyMismatch(src));
            }
            let (hash, quicktime) = hash_window(&mut file, offset, length)?;
            let ext = if quicktime { "mov" } else { "mp4" };
            let modified = fs::metadata(&src)?.modified()?;
            let dest = write_new(dest_dir, &format!("{}.{ext}", stem_of(name)), |out| {
                file.seek(SeekFrom::Start(offset))?;
                io::copy(&mut (&mut file).take(length), out)?;
                out.set_modified(modified)?;
                Ok(())
            })?;
            verify(dest, &hash, &src)
        }
    }
}

/// Huella BLAKE3 de `length` bytes desde `offset` y si la marca de su `ftyp`
/// es la de QuickTime (`qt  `).
fn hash_window(file: &mut File, offset: u64, length: u64) -> io::Result<(String, bool)> {
    file.seek(SeekFrom::Start(offset))?;
    let mut head = [0u8; 12];
    let quicktime = length >= 12
        && file.read_exact(&mut head).is_ok()
        && &head[4..8] == b"ftyp"
        && &head[8..12] == b"qt  ";
    file.seek(SeekFrom::Start(offset))?;
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(file.take(length))?;
    Ok((hasher.finalize().to_hex().to_string(), quicktime))
}

/// «Guardar como…» (spec 020): guarda la foto `media` en el archivo
/// `dest_file`, elegido por el usuario en el diálogo del sistema, y devuelve
/// la ruta final.
///
/// Guarda lo mismo que [`ExportSize::Original`]: el archivo tal cual,
/// verificado con BLAKE3, o la foto editada a tamaño completo si hay una
/// edición a la vista. Si el nombre no acaba en una extensión del formato que
/// se guarda, se le añade, y entonces nunca se pisa un archivo existente (el
/// diálogo no ha preguntado por esa ruta): se usa el primer nombre libre, como
/// al exportar (`viaje (1).jpg`). Si la ruta es la elegida, un archivo
/// existente se reemplaza (el diálogo ya lo ha preguntado), pero solo al
/// terminar: se escribe a un temporal en la misma carpeta y se renombra
/// encima, así que si algo falla el anterior queda intacto. Nunca escribe
/// dentro de la biblioteca.
pub fn export_to_file(root: &Path, media: &PhotoMedia, dest_file: &Path) -> Result<PathBuf> {
    let dir = match dest_file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if inside(root, dir)? {
        return Err(Error::DestinationInsideLibrary(dir.to_owned()));
    }
    let src = media.rel_path.to_path(root);
    if !src.is_file() {
        return Err(Error::OriginalMissing(media.rel_path.to_string()));
    }
    let modified = fs::metadata(&src)?.modified()?;
    if let Some(edit) = &media.edit {
        let copy = mnemos_imaging::edited_copy(&src, media.orientation, &edit.geometry).map_err(
            |err| match err {
                mnemos_imaging::ThumbnailError::Io(e) => Error::Io(e),
                other => Error::CannotRender {
                    path: media.rel_path.to_string(),
                    message: other.to_string(),
                },
            },
        )?;
        let dest = with_extension(dest_file, copy.format.extension(), |e| {
            copy.format.matches_extension(e)
        });
        let fill = |out: &mut File| {
            out.write_all(&copy.bytes)?;
            out.set_modified(modified)?;
            Ok(())
        };
        return if dest == dest_file {
            replace(&dest, fill)
        } else {
            write_new(dir, file_name(&dest)?, fill)
        };
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
    let dest = if ext.is_empty() {
        dest_file.to_owned()
    } else {
        with_extension(dest_file, ext, |e| same_format(e, ext))
    };
    let hash = hash_file(&src)?;
    let fill = |out: &mut File| {
        io::copy(&mut mnemos_imaging::open_regular(&src)?, out)?;
        out.set_modified(modified)?;
        Ok(())
    };
    if dest != dest_file {
        return write_new(dir, file_name(&dest)?, fill).and_then(|dest| verify(dest, &hash, &src));
    }
    let part = write_part(dir, fill)?;
    if hash_file(&part)? != hash {
        let _ = fs::remove_file(&part);
        return Err(Error::CopyMismatch(src));
    }
    finish(part, dest)
}

/// `dest` tal cual si su extensión cumple `ok`; si no, con `.ext` añadida.
fn with_extension(dest: &Path, ext: &str, ok: impl Fn(&str) -> bool) -> PathBuf {
    match dest.extension().and_then(|e| e.to_str()) {
        Some(e) if ok(e) => dest.to_owned(),
        _ => {
            let mut name = dest.as_os_str().to_owned();
            name.push(".");
            name.push(ext);
            PathBuf::from(name)
        }
    }
}

/// Nombre del archivo de `path`, que tiene que ser UTF-8.
fn file_name(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::NonUtf8Path(path.to_owned()))
}

/// Indica si dos extensiones son del mismo formato, sin distinguir caja
/// (`jpg` y `JPEG`, `tif` y `tiff`, `heic` y `heif`).
fn same_format(a: &str, b: &str) -> bool {
    const FAMILIAS: &[&[&str]] = &[
        &["jpg", "jpeg", "jpe", "jfif", "jfi", "jif"],
        &["tif", "tiff"],
        &["heic", "heif"],
    ];
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    a == b
        || FAMILIAS
            .iter()
            .any(|f| f.contains(&a.as_str()) && f.contains(&b.as_str()))
}

/// Escribe con `fill` a un temporal junto a `dest` y lo renombra encima.
fn replace(dest: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> Result<PathBuf> {
    let dir = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    finish(write_part(dir, fill)?, dest.to_owned())
}

/// Lleva el temporal `part` a `dest`, reemplazando lo que hubiera. Si falla,
/// borra el temporal.
fn finish(part: PathBuf, dest: PathBuf) -> Result<PathBuf> {
    match fs::rename(&part, &dest) {
        Ok(()) => Ok(dest),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e.into())
        }
    }
}

/// Crea en `dir` un temporal oculto con un nombre libre, lo llena con `fill`
/// y lo lleva al disco. Si algo falla, lo borra.
fn write_part(dir: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> Result<PathBuf> {
    write_new(
        dir,
        &format!(".mnemos-guardando-{}.part", std::process::id()),
        fill,
    )
}

/// Exporta la foto con la geometría de su edición aplicada. El original solo
/// se lee.
fn export_edited(
    media: &PhotoMedia,
    src: &Path,
    geometry: &mnemos_imaging::recipe::Geometry,
    dest_dir: &Path,
    size: ExportSize,
    name: &str,
) -> Result<PathBuf> {
    let rel = media.rel_path.to_string();
    let cannot_render = |err: mnemos_imaging::ThumbnailError| match err {
        mnemos_imaging::ThumbnailError::Io(e) => Error::Io(e),
        other => Error::CannotRender {
            path: rel.clone(),
            message: other.to_string(),
        },
    };
    match size {
        ExportSize::Original => {
            let copy = mnemos_imaging::edited_copy(src, media.orientation, geometry)
                .map_err(cannot_render)?;
            let (stem, ext) = copy_name(src, copy.format)?;
            let modified = fs::metadata(src)?.modified()?;
            write_new(dest_dir, &format!("{stem}.{ext}"), |out| {
                out.write_all(&copy.bytes)?;
                out.set_modified(modified)?;
                Ok(())
            })
        }
        ExportSize::Reduced => {
            let img = mnemos_imaging::export_image_edited(src, media.orientation, geometry)
                .map_err(cannot_render)?;
            write_new(dest_dir, &format!("{}.jpg", stem_of(name)), |out| {
                out.write_all(&img.jpeg)
            })
        }
    }
}

/// Nombre sin la extensión, o el nombre entero si quedaría vacío.
fn stem_of(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
}

/// Comprueba que lo escrito en `dest` tiene la huella del original; si no,
/// lo borra.
fn verify(dest: PathBuf, hash: &str, src: &Path) -> Result<PathBuf> {
    if hash_file(&dest)? == hash {
        return Ok(dest);
    }
    let _ = fs::remove_file(&dest);
    Err(Error::CopyMismatch(src.to_owned()))
}

/// Indica si `dir` está dentro de las carpetas que gestiona la biblioteca de
/// `root`: `Originales/` o `.mnemos/` (o es una de ellas). El resto de la
/// carpeta de la biblioteca sí se puede usar como destino: en el disco
/// portátil la biblioteca puede ser la raíz y el usuario quiere exportar, por
/// ejemplo, a `Exportadas/` en el mismo disco.
///
/// Se mira la ruta real (`canonicalize`: sin `..` ni enlaces simbólicos) y
/// cada carpeta que la contiene se compara por identidad de archivo con
/// `Originales/` y `.mnemos/`, no por nombre: en exFAT, FAT32, NTFS o APFS
/// `originales/` es la misma carpeta que `Originales/`.
pub fn inside(root: &Path, dir: &Path) -> Result<bool> {
    let dir = fs::canonicalize(dir)?;
    let mut gestionadas = Vec::new();
    for nombre in [ORIGINALS_DIR, DATA_DIR] {
        match same_file::Handle::from_path(root.join(nombre)) {
            Ok(handle) => gestionadas.push(handle),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    for carpeta in dir.ancestors() {
        let Ok(handle) = same_file::Handle::from_path(carpeta) else {
            continue;
        };
        if gestionadas.contains(&handle) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Si `dir` está dentro de `Originales/` o `.mnemos/` de alguna biblioteca de
/// MNEMOS (una carpeta con `.mnemos/mnemos.db`), devuelve la carpeta de esa
/// biblioteca. Para quien no sabe qué biblioteca hay cerca, como la orden
/// `mnemos vista-previa`. `dir` tiene que existir.
pub fn managed_library_of(dir: &Path) -> Result<Option<PathBuf>> {
    let dir = fs::canonicalize(dir)?;
    for carpeta in dir.ancestors() {
        if carpeta.join(DATA_DIR).join(DB_FILE).is_file() && inside(carpeta, &dir)? {
            return Ok(Some(carpeta.to_owned()));
        }
    }
    Ok(None)
}

/// Crea en `dir` un archivo nuevo con el primer nombre libre (`foto.jpg`,
/// `foto (1).jpg`…), lo llena con `fill` y lo guarda en el disco. El nombre se
/// reserva al crear el archivo, así que nunca se pisa uno existente. Si algo
/// falla, el archivo a medias se borra. El nombre se hace antes válido en
/// Windows ([`windows_safe_name`]).
fn write_new(
    dir: &Path,
    name: &str,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<PathBuf> {
    let name = windows_safe_name(name);
    let name = name.as_ref();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let mut i = 0u32;
    let (mut file, path) = loop {
        let candidate = if i == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({i}){ext}"))
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (file, candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => i += 1,
            Err(e) => return Err(e.into()),
        }
    };
    let written = fill(&mut file).and_then(|()| file.sync_all());
    drop(file);
    match written {
        Ok(()) => Ok(path),
        Err(e) => {
            let _ = fs::remove_file(&path);
            Err(e.into())
        }
    }
}

/// Hace `name` válido como nombre de archivo en Windows, en todos los
/// sistemas: el destino de una biblioteca portátil suele ser un disco que
/// luego se lee en Windows. Cambia por `_` los caracteres `<>:"/\|?*` y los
/// de control, quita los puntos y espacios del final y añade `_` a los
/// nombres reservados (`CON.jpg` → `CON_.jpg`). Un nombre que se queda vacío
/// pasa a `foto`. Los nombres que ya valen salen tal cual.
fn windows_safe_name(name: &str) -> Cow<'_, str> {
    let invalid = |c: char| c < ' ' || r#"<>:"/\|?*"#.contains(c);
    let trimmed = name.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return Cow::Borrowed("foto");
    }
    // Windows mira el nombre hasta el primer punto, sin espacios al final.
    let base = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches(' ');
    let reserved = is_windows_reserved(base);
    if !reserved && trimmed.len() == name.len() && !name.contains(invalid) {
        return Cow::Borrowed(name);
    }
    // Los caracteres cambiados ocupan un byte, igual que `_`: `base.len()`
    // sigue marcando el final del nombre base.
    let mut out: String = trimmed
        .chars()
        .map(|c| if invalid(c) { '_' } else { c })
        .collect();
    if reserved {
        out.insert(base.len(), '_');
    }
    Cow::Owned(out)
}

/// Indica si `base` (el nombre hasta el primer punto) es un nombre de
/// dispositivo de Windows: `CON`, `PRN`, `AUX`, `NUL`, `COM0`–`COM9` y
/// `LPT0`–`LPT9`, también con `¹`, `²` o `³`, sin distinguir mayúsculas.
fn is_windows_reserved(base: &str) -> bool {
    if ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|r| base.eq_ignore_ascii_case(r))
    {
        return true;
    }
    let Some(prefix) = base.get(..3) else {
        return false;
    };
    let mut rest = base[3..].chars();
    (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
        && matches!(
            (rest.next(), rest.next()),
            (Some('0'..='9' | '¹' | '²' | '³'), None)
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemos_imaging::recipe::{Crop, Geometry};

    struct Setup {
        _dir: tempfile::TempDir,
        lib: Library,
        dest: PathBuf,
        id: i64,
    }

    /// Biblioteca con una sola foto, `name`, y una carpeta de destino fuera.
    fn setup(name: &str, write: impl FnOnce(&Path)) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Biblioteca");
        let mut lib = Library::create(&root).unwrap();
        write(&root.join(ORIGINALS_DIR).join(name));
        lib.index().unwrap();
        let id = lib
            .connection()
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        let dest = dir.path().join("Para enviar ñ");
        fs::create_dir(&dest).unwrap();
        Setup {
            _dir: dir,
            lib,
            dest,
            id,
        }
    }

    fn jpeg(width: u32, height: u32) -> impl FnOnce(&Path) {
        move |path| {
            image::RgbImage::from_fn(width, height, |x, y| {
                image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
            })
            .save_with_format(path, image::ImageFormat::Jpeg)
            .unwrap();
        }
    }

    /// Contenido, fecha de modificación y fila de la base de datos del
    /// original, para comprobar que no cambian.
    fn snapshot(s: &Setup) -> (Vec<u8>, std::time::SystemTime, String) {
        let path = s.lib.root().join(ORIGINALS_DIR).join(
            fs::read_dir(s.lib.root().join(ORIGINALS_DIR))
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .file_name(),
        );
        let row: String = s
            .lib
            .connection()
            .query_row(
                "SELECT rel_path || size_bytes || modified_at || content_hash FROM photos",
                [],
                |r| r.get(0),
            )
            .unwrap();
        (
            fs::read(&path).unwrap(),
            fs::metadata(&path).unwrap().modified().unwrap(),
            row,
        )
    }

    #[test]
    fn los_nombres_se_hacen_validos_en_windows() {
        for (name, safe) in [
            ("CON.jpg", "CON_.jpg"),
            ("aux", "aux_"),
            ("Nul.tar.gz", "Nul_.tar.gz"),
            ("prn .jpg", "prn_ .jpg"),
            ("com1.mp4", "com1_.mp4"),
            ("LPT9.JPG", "LPT9_.JPG"),
            ("COM¹.jpg", "COM¹_.jpg"),
            ("lpt³", "lpt³_"),
            ("foto. ", "foto"),
            ("foto.jpg...", "foto.jpg"),
            ("CON.", "CON_"),
            ("a<b>:c\"d|e?f*g\\h.jpg", "a_b__c_d_e_f_g_h.jpg"),
            ("tab\there\x1b[2J.jpg", "tab_here_[2J.jpg"),
            ("", "foto"),
            (". . .", "foto"),
        ] {
            assert_eq!(windows_safe_name(name), safe, "{name:?}");
        }
    }

    #[test]
    fn los_nombres_normales_no_cambian() {
        for name in [
            "IMG_0001.JPG",
            "Ruta del Cares.jpg",
            "Año nuevo 🎉.heic",
            "CONSOLA.jpg",
            "com10.jpg",
            "COM.jpg",
            "lpt.png",
            "auxiliar",
            "foto (1).jpg",
            ".oculto.jpg",
            "foto .jpg",
            "a\u{7f}b.jpg",
        ] {
            assert!(
                matches!(windows_safe_name(name), Cow::Borrowed(n) if n == name),
                "{name:?}"
            );
        }
    }

    /// Un nombre válido en Linux pero reservado en Windows sale con `_`, en
    /// los dos tamaños, y el siguiente no pisa al primero.
    #[cfg(not(windows))]
    #[test]
    fn un_nombre_reservado_en_windows_se_exporta_con_un_nombre_valido() {
        let s = setup("CON.jpg", jpeg(64, 48));
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, s.dest.join("CON_.jpg"));
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap();
        assert_eq!(out, s.dest.join("CON_ (1).jpg"));
        assert!(s.lib.root().join("Originales/CON.jpg").is_file());
    }

    #[test]
    fn el_original_se_copia_identico() {
        let s = setup("Ruta del Cares.jpg", jpeg(64, 48));
        let antes = snapshot(&s);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, s.dest.join("Ruta del Cares.jpg"));
        let original = s.lib.root().join("Originales/Ruta del Cares.jpg");
        assert_eq!(fs::read(&out).unwrap(), fs::read(&original).unwrap());
        assert_eq!(
            fs::metadata(&out).unwrap().modified().unwrap(),
            fs::metadata(&original).unwrap().modified().unwrap()
        );
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn la_reducida_es_un_jpeg_girado_y_sin_exif() {
        let s = setup("grande.png", |path| {
            image::RgbImage::from_pixel(3000, 1000, image::Rgb([200, 10, 10]))
                .save_with_format(path, image::ImageFormat::Png)
                .unwrap();
        });
        // Orientación 6: se gira 90° al exportar.
        s.lib
            .connection()
            .execute("UPDATE photos SET orientation = 6", [])
            .unwrap();
        let antes = snapshot(&s);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap();
        assert_eq!(out, s.dest.join("grande.jpg"));
        let bytes = fs::read(&out).unwrap();
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (683, 2048));
        assert!(
            exif::Reader::new()
                .read_from_container(&mut io::Cursor::new(&bytes))
                .is_err(),
            "la reducida no debe llevar EXIF"
        );
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn no_sobrescribe_nada_en_el_destino() {
        let s = setup("a.jpg", jpeg(32, 32));
        fs::write(s.dest.join("a.jpg"), b"mio").unwrap();
        let primera = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        let segunda = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap();
        assert_eq!(primera, s.dest.join("a (1).jpg"));
        assert_eq!(segunda, s.dest.join("a (2).jpg"));
        assert_eq!(fs::read(s.dest.join("a.jpg")).unwrap(), b"mio");
    }

    #[test]
    fn rechaza_exportar_en_originales_y_en_mnemos() {
        let s = setup("a.jpg", jpeg(16, 16));
        let root = s.lib.root().to_path_buf();
        let antes = snapshot(&s);
        fs::create_dir(root.join(ORIGINALS_DIR).join("x")).unwrap();
        fs::create_dir(root.join(DATA_DIR).join("x")).unwrap();
        fs::create_dir(root.join("Exportadas")).unwrap();
        for dest in [
            root.join(ORIGINALS_DIR),
            root.join(ORIGINALS_DIR).join("x"),
            root.join(DATA_DIR),
            root.join(DATA_DIR).join("x"),
            // Con `..` desde una carpeta permitida.
            root.join("Exportadas").join("..").join(ORIGINALS_DIR),
            root.join(ORIGINALS_DIR).join("..").join(DATA_DIR),
        ] {
            let err = s
                .lib
                .export_photo(s.id, &dest, ExportSize::Original, false)
                .unwrap_err();
            assert!(
                matches!(err, Error::DestinationInsideLibrary(_)),
                "{dest:?}: {err}"
            );
        }
        assert_eq!(nombres(&root.join(ORIGINALS_DIR)), ["a.jpg", "x"]);
        assert!(
            fs::read_dir(root.join(ORIGINALS_DIR).join("x"))
                .unwrap()
                .next()
                .is_none()
        );
        assert!(
            fs::read_dir(root.join(DATA_DIR).join("x"))
                .unwrap()
                .next()
                .is_none()
        );
        fs::remove_dir(root.join(ORIGINALS_DIR).join("x")).unwrap();
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn exporta_en_la_carpeta_de_la_biblioteca_fuera_de_originales() {
        let s = setup("a.jpg", jpeg(16, 16));
        let root = s.lib.root().to_path_buf();
        let exportadas = root.join("Exportadas");
        fs::create_dir(&exportadas).unwrap();
        let antes = snapshot(&s);
        let out = s
            .lib
            .export_photo(s.id, &exportadas, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, exportadas.join("a.jpg"));
        assert_eq!(
            fs::read(&out).unwrap(),
            fs::read(root.join(ORIGINALS_DIR).join("a.jpg")).unwrap()
        );
        // También en la raíz misma: la biblioteca solo mira `Originales/`.
        let out = s
            .lib
            .export_photo(s.id, &root, ExportSize::Reduced, false)
            .unwrap();
        assert_eq!(out, root.join("a.jpg"));
        assert_eq!(snapshot(&s), antes);
        assert_eq!(nombres(&root.join(ORIGINALS_DIR)), ["a.jpg"]);
    }

    #[cfg(unix)]
    #[test]
    fn un_enlace_a_originales_no_se_cuela() {
        let s = setup("a.jpg", jpeg(16, 16));
        let root = s.lib.root().to_path_buf();
        let antes = snapshot(&s);
        // Un enlace dentro de la biblioteca y otro fuera.
        let dentro = root.join("atajo");
        let fuera = s.dest.join("atajo");
        std::os::unix::fs::symlink(root.join(ORIGINALS_DIR), &dentro).unwrap();
        std::os::unix::fs::symlink(root.join(DATA_DIR), &fuera).unwrap();
        for dest in [dentro, fuera] {
            let err = s
                .lib
                .export_photo(s.id, &dest, ExportSize::Original, false)
                .unwrap_err();
            assert!(
                matches!(err, Error::DestinationInsideLibrary(_)),
                "{dest:?}: {err}"
            );
            let err = s.lib.save_photo_as(s.id, &dest.join("b.jpg")).unwrap_err();
            assert!(matches!(err, Error::DestinationInsideLibrary(_)), "{err}");
        }
        assert_eq!(snapshot(&s), antes);
        assert_eq!(nombres(&root.join(ORIGINALS_DIR)), ["a.jpg"]);
    }

    #[test]
    fn originales_con_otras_mayusculas_se_rechaza_si_es_la_misma_carpeta() {
        let s = setup("a.jpg", jpeg(16, 16));
        let root = s.lib.root().to_path_buf();
        let otra = root.join("ORIGINALES");
        // En un sistema de archivos que distingue mayúsculas es otra carpeta
        // y se puede usar; si no las distingue (exFAT, NTFS, APFS) es
        // `Originales/` y se rechaza.
        let misma = otra.is_dir();
        if !misma {
            fs::create_dir(&otra).unwrap();
        }
        let r = s.lib.export_photo(s.id, &otra, ExportSize::Original, false);
        assert_eq!(
            matches!(r, Err(Error::DestinationInsideLibrary(_))),
            misma,
            "{r:?}"
        );
    }

    #[test]
    fn un_video_sale_identico_y_nunca_reducido() {
        let video: &[u8] = include_bytes!("../../../tests/fixtures/video-girado.mp4");
        let s = setup("VID_0001.mp4", |path| fs::write(path, video).unwrap());
        let antes = snapshot(&s);
        let err = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap_err();
        assert!(matches!(err, Error::VideoNotReducible(_)), "{err}");
        assert_eq!(fs::read_dir(&s.dest).unwrap().count(), 0);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, s.dest.join("VID_0001.mp4"));
        assert_eq!(fs::read(out).unwrap(), video);
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn un_formato_sin_decodificar_solo_sale_en_original() {
        let s = setup("movil.heic", |path| {
            fs::write(path, b"no es un heic de verdad").unwrap()
        });
        let err = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap_err();
        assert!(matches!(err, Error::CannotReduce(_)), "{err}");
        assert_eq!(fs::read_dir(&s.dest).unwrap().count(), 0);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(fs::read(out).unwrap(), b"no es un heic de verdad");
    }

    #[test]
    fn avisa_si_falta_el_original_o_la_foto() {
        let s = setup("a.jpg", jpeg(16, 16));
        fs::remove_file(s.lib.root().join("Originales/a.jpg")).unwrap();
        let err = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap_err();
        assert!(matches!(err, Error::OriginalMissing(_)), "{err}");
        let err = s
            .lib
            .export_photo(999, &s.dest, ExportSize::Original, false)
            .unwrap_err();
        assert!(matches!(err, Error::PhotoNotFound(999)), "{err}");
        assert_eq!(fs::read_dir(&s.dest).unwrap().count(), 0);
    }

    fn geometry(rotate: u16, crop: Option<(f64, f64, f64, f64)>) -> Geometry {
        Geometry {
            rotate,
            flip_horizontal: false,
            crop: crop.map(|(x, y, width, height)| Crop {
                x,
                y,
                width,
                height,
            }),
        }
    }

    #[test]
    fn el_original_editado_sale_con_la_edicion_a_tamano_completo() {
        let mut s = setup("Picos.jpg", jpeg(400, 200));
        // Girada 90° (200 × 400) y con la mitad izquierda: 100 × 400.
        s.lib
            .save_edit(s.id, geometry(90, Some((0.0, 0.0, 0.5, 1.0))))
            .unwrap();
        let antes = snapshot(&s);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, s.dest.join("Picos.jpg"));
        let bytes = fs::read(&out).unwrap();
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (100, 400));
        let original = s.lib.root().join("Originales/Picos.jpg");
        assert_ne!(bytes, fs::read(&original).unwrap());
        assert_eq!(
            fs::metadata(&out).unwrap().modified().unwrap(),
            fs::metadata(&original).unwrap().modified().unwrap()
        );
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn la_reducida_editada_mide_el_lado_mayor_sobre_la_editada() {
        let mut s = setup("panoramica.png", |path| {
            image::RgbImage::from_pixel(3000, 1000, image::Rgb([10, 200, 10]))
                .save_with_format(path, image::ImageFormat::Png)
                .unwrap();
        });
        // Girada 90° (1000 × 3000) y sin el 10 % de abajo: 1000 × 2700, que
        // se reduce a 759 × 2048.
        s.lib
            .save_edit(s.id, geometry(90, Some((0.0, 0.0, 1.0, 0.9))))
            .unwrap();
        let antes = snapshot(&s);
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Reduced, false)
            .unwrap();
        assert_eq!(out, s.dest.join("panoramica.jpg"));
        let bytes = fs::read(&out).unwrap();
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (759, 2048));
        assert!(
            exif::Reader::new()
                .read_from_container(&mut io::Cursor::new(&bytes))
                .is_err(),
            "la reducida no debe llevar EXIF"
        );
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn un_png_editado_sale_en_png() {
        let mut s = setup("captura.png", |path| {
            image::RgbaImage::from_pixel(80, 40, image::Rgba([0, 0, 255, 128]))
                .save_with_format(path, image::ImageFormat::Png)
                .unwrap();
        });
        s.lib.save_edit(s.id, geometry(180, None)).unwrap();
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(out, s.dest.join("captura.png"));
        let img = image::open(&out).unwrap();
        assert_eq!((img.width(), img.height()), (80, 40));
        assert!(img.color().has_alpha());
    }

    #[test]
    fn al_volver_al_original_se_exporta_el_archivo_tal_cual() {
        let mut s = setup("a.jpg", jpeg(64, 48));
        s.lib.save_edit(s.id, geometry(90, None)).unwrap();
        s.lib.set_edit_version(s.id, None).unwrap();
        let out = s
            .lib
            .export_photo(s.id, &s.dest, ExportSize::Original, false)
            .unwrap();
        assert_eq!(
            fs::read(out).unwrap(),
            fs::read(s.lib.root().join("Originales/a.jpg")).unwrap()
        );
    }

    // ── Guardar como (spec 020) ──

    /// Nombres de los archivos de `dir`, ordenados.
    fn nombres(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn guardar_como_usa_el_nombre_elegido_y_anade_la_extension() {
        let s = setup("Ruta del Cares.jpg", jpeg(64, 48));
        let antes = snapshot(&s);
        let original = s.lib.root().join("Originales/Ruta del Cares.jpg");
        let out = s.lib.save_photo_as(s.id, &s.dest.join("viaje")).unwrap();
        assert_eq!(out, s.dest.join("viaje.jpg"));
        assert_eq!(fs::read(&out).unwrap(), fs::read(&original).unwrap());
        assert_eq!(
            fs::metadata(&out).unwrap().modified().unwrap(),
            fs::metadata(&original).unwrap().modified().unwrap()
        );
        // Otra extensión del mismo formato vale tal cual; otra distinta no.
        let out = s
            .lib
            .save_photo_as(s.id, &s.dest.join("Cares.JPEG"))
            .unwrap();
        assert_eq!(out, s.dest.join("Cares.JPEG"));
        let out = s
            .lib
            .save_photo_as(s.id, &s.dest.join("Cares.png"))
            .unwrap();
        assert_eq!(out, s.dest.join("Cares.png.jpg"));
        assert_eq!(
            nombres(&s.dest),
            ["Cares.JPEG", "Cares.png.jpg", "viaje.jpg"]
        );
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn guardar_como_reemplaza_el_existente_sin_dejar_temporales() {
        let s = setup("a.jpg", jpeg(16, 16));
        fs::write(s.dest.join("a.jpg"), b"viejo").unwrap();
        let out = s.lib.save_photo_as(s.id, &s.dest.join("a.jpg")).unwrap();
        assert_eq!(out, s.dest.join("a.jpg"));
        assert_eq!(
            fs::read(&out).unwrap(),
            fs::read(s.lib.root().join("Originales/a.jpg")).unwrap()
        );
        assert_eq!(nombres(&s.dest), ["a.jpg"]);
    }

    fn png(path: &Path) {
        image::RgbaImage::from_pixel(80, 40, image::Rgba([0, 0, 255, 128]))
            .save_with_format(path, image::ImageFormat::Png)
            .unwrap();
    }

    #[test]
    fn guardar_como_no_reemplaza_otro_archivo_al_anadir_la_extension() {
        let s = setup("foto.png", png);
        let antes = snapshot(&s);
        fs::write(s.dest.join("vacaciones.png"), b"mio").unwrap();
        // El diálogo no pregunta: «vacaciones» no existe.
        let out = s
            .lib
            .save_photo_as(s.id, &s.dest.join("vacaciones"))
            .unwrap();
        assert_eq!(out, s.dest.join("vacaciones (1).png"));
        assert_eq!(fs::read(s.dest.join("vacaciones.png")).unwrap(), b"mio");
        assert_eq!(
            fs::read(&out).unwrap(),
            fs::read(s.lib.root().join("Originales/foto.png")).unwrap()
        );
        assert_eq!(nombres(&s.dest), ["vacaciones (1).png", "vacaciones.png"]);
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn guardar_como_una_editada_no_reemplaza_otro_al_cambiar_la_extension() {
        let mut s = setup("captura.png", png);
        s.lib.save_edit(s.id, geometry(180, None)).unwrap();
        fs::write(s.dest.join("x.jpg.png"), b"mio").unwrap();
        let out = s.lib.save_photo_as(s.id, &s.dest.join("x.jpg")).unwrap();
        assert_eq!(out, s.dest.join("x.jpg (1).png"));
        assert_eq!(fs::read(s.dest.join("x.jpg.png")).unwrap(), b"mio");
        let img = image::open(&out).unwrap();
        assert_eq!((img.width(), img.height()), (80, 40));
        assert_eq!(nombres(&s.dest), ["x.jpg (1).png", "x.jpg.png"]);
    }

    #[test]
    fn guardar_como_una_editada_reemplaza_la_ruta_exacta_elegida() {
        let mut s = setup("captura.png", png);
        s.lib.save_edit(s.id, geometry(180, None)).unwrap();
        fs::write(s.dest.join("x.png"), b"viejo").unwrap();
        let out = s.lib.save_photo_as(s.id, &s.dest.join("x.png")).unwrap();
        assert_eq!(out, s.dest.join("x.png"));
        assert!(image::open(&out).is_ok());
        assert_eq!(nombres(&s.dest), ["x.png"]);
    }

    #[test]
    fn guardar_como_rechaza_la_biblioteca_y_lo_que_falta() {
        let s = setup("a.jpg", jpeg(16, 16));
        let original = s.lib.root().join(ORIGINALS_DIR).join("a.jpg");
        let antes = snapshot(&s);
        for dest in [
            original.clone(),
            s.lib.root().join(ORIGINALS_DIR).join("otra.jpg"),
            s.lib.root().join(DATA_DIR).join("otra.jpg"),
        ] {
            let err = s.lib.save_photo_as(s.id, &dest).unwrap_err();
            assert!(
                matches!(err, Error::DestinationInsideLibrary(_)),
                "{dest:?}: {err}"
            );
        }
        assert_eq!(snapshot(&s), antes);
        assert!(matches!(
            s.lib.save_photo_as(s.id + 1, &s.dest.join("x.jpg")),
            Err(Error::PhotoNotFound(_))
        ));
        fs::remove_file(&original).unwrap();
        assert!(matches!(
            s.lib.save_photo_as(s.id, &s.dest.join("x.jpg")),
            Err(Error::OriginalMissing(_))
        ));
        assert!(nombres(&s.dest).is_empty());
    }

    #[test]
    fn guardar_como_en_la_carpeta_de_la_biblioteca_fuera_de_originales() {
        let s = setup("a.jpg", jpeg(16, 16));
        let root = s.lib.root().to_path_buf();
        fs::create_dir(root.join("Exportadas")).unwrap();
        let antes = snapshot(&s);
        for dest in [root.join("otra.jpg"), root.join("Exportadas").join("b.jpg")] {
            assert_eq!(s.lib.save_photo_as(s.id, &dest).unwrap(), dest);
        }
        assert_eq!(snapshot(&s), antes);
        assert_eq!(nombres(&root.join(ORIGINALS_DIR)), ["a.jpg"]);
    }

    #[test]
    fn guardar_como_una_editada_sale_con_la_edicion_y_su_formato() {
        let mut s = setup("Picos.jpg", jpeg(400, 200));
        s.lib
            .save_edit(s.id, geometry(90, Some((0.0, 0.0, 0.5, 1.0))))
            .unwrap();
        let antes = snapshot(&s);
        let out = s
            .lib
            .save_photo_as(s.id, &s.dest.join("picos.png"))
            .unwrap();
        assert_eq!(out, s.dest.join("picos.png.jpg"));
        let bytes = fs::read(&out).unwrap();
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (100, 400));
        assert_eq!(snapshot(&s), antes);
    }

    #[test]
    fn el_tamano_llega_de_la_interfaz_en_minusculas() {
        let original: ExportSize = serde_json::from_str("\"original\"").unwrap();
        let reducida: ExportSize = serde_json::from_str("\"reducida\"").unwrap();
        assert_eq!(
            (original, reducida),
            (ExportSize::Original, ExportSize::Reduced)
        );
    }
}
