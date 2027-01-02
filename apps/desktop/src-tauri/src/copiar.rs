//! Copiar, descargar y «Guardar como…» (spec 020).
//!
//! Copiar pone en el portapapeles del sistema la foto tal como se ve, a
//! tamaño completo. Descargar es exportar en tamaño original a la carpeta de
//! Descargas, sin preguntar. «Guardar como…» guarda en el archivo que el
//! usuario elige en el diálogo del sistema. Nada de esto toca la biblioteca.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use mnemos_core::{Error, ExportSize, PhotoMedia};
use mnemos_imaging::ThumbnailError;
use tauri::image::Image;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::exportacion::{Exportacion, exportar_varias};
#[cfg(not(windows))]
use crate::videos::sin_entorno_de_la_appimage;
use crate::{OpenLibrary, with_library};

/// Raíz de la biblioteca y lo que hace falta para leer la foto `id`.
fn foto(id: i64, estado: &OpenLibrary) -> Result<(PathBuf, PhotoMedia), String> {
    with_library(estado, |lib| {
        let media = lib.photo_media(id)?.ok_or(Error::PhotoNotFound(id))?;
        Ok((lib.root().to_path_buf(), media))
    })
}

/// Cada copia pedida lleva un número; solo la última llega al portapapeles,
/// aunque una anterior tarde más en decodificarse.
static ULTIMA_COPIA: AtomicU64 = AtomicU64::new(0);

/// Copia la foto `id` al portapapeles, tal como se ve. Devuelve `false` si
/// mientras tanto se pidió otra copia, que es la que queda.
#[tauri::command]
pub async fn copiar_imagen(
    id: i64,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
) -> Result<bool, String> {
    let turno = ULTIMA_COPIA.fetch_add(1, Ordering::SeqCst) + 1;
    let (root, media) = foto(id, &estado)?;
    let src = media.rel_path.to_path(&root);
    if mnemos_imaging::is_video(&src) {
        return Err("Los vídeos no se pueden copiar".into());
    }
    if !src.is_file() {
        return Err("El archivo no está en el disco".into());
    }
    let geometria = media.edit.map(|e| e.geometry).unwrap_or_default();
    let img = tauri::async_runtime::spawn_blocking(move || {
        mnemos_imaging::clipboard_image(&src, media.orientation, &geometria)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(motivo_copia)?;
    if ULTIMA_COPIA.load(Ordering::SeqCst) != turno {
        return Ok(false);
    }
    let (ancho, alto) = img.dimensions();
    app.clipboard()
        .write_image(&Image::new_owned(img.into_raw(), ancho, alto))
        .map_err(|e| format!("No se pudo copiar al portapapeles: {e}"))?;
    Ok(true)
}

/// El motivo de una copia fallida, en lenguaje claro.
fn motivo_copia(err: ThumbnailError) -> String {
    match err {
        ThumbnailError::Unsupported => {
            "Esta foto no se puede copiar todavía. Usa Descargar".to_owned()
        }
        ThumbnailError::Io(e) => format!("No se pudo leer la foto: {e}"),
        ThumbnailError::Decode(e) => format!("No se pudo leer la foto: {e}"),
    }
}

/// La carpeta de Descargas del sistema, si existe.
fn descargas(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .download_dir()
        .ok()
        .filter(|d| d.is_dir())
        .ok_or_else(|| "No se encuentra la carpeta Descargas. Usa Guardar como…".to_owned())
}

/// La primera de las dos carpetas que exista.
fn primera_que_exista(imagenes: Option<PathBuf>, inicio: Option<PathBuf>) -> Option<PathBuf> {
    imagenes
        .filter(|d| d.is_dir())
        .or_else(|| inicio.filter(|d| d.is_dir()))
}

/// Carpeta en la que se abren «Guardar como» y exportar la primera vez:
/// Imágenes o, si no existe, la de inicio. Sin ella el diálogo se abre en el
/// directorio actual, que en la AppImage es su montaje temporal.
#[tauri::command]
pub fn carpeta_inicial(app: AppHandle) -> Option<String> {
    let rutas = app.path();
    primera_que_exista(rutas.picture_dir().ok(), rutas.home_dir().ok())
        .map(|d| d.display().to_string())
}

/// El error de exportar a Descargas, con el consejo que corresponde.
fn motivo_descarga(err: Error) -> String {
    match err {
        Error::DestinationInsideLibrary(_) => {
            "Tu carpeta Descargas está dentro de Originales o .mnemos de la biblioteca. Usa Guardar como…".to_owned()
        }
        other => mayuscula(&other.to_string()),
    }
}

fn mayuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    match letras.next() {
        Some(primera) => primera.to_uppercase().chain(letras).collect(),
        None => String::new(),
    }
}

/// Guarda la foto `id` en Descargas, como «Exportar · Tamaño original», y
/// devuelve la ruta del archivo creado.
#[tauri::command]
pub async fn descargar(
    id: i64,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
) -> Result<String, String> {
    let carpeta = descargas(&app)?;
    let (root, media) = foto(id, &estado)?;
    tauri::async_runtime::spawn_blocking(move || {
        mnemos_core::export::export(&root, &media, &carpeta, ExportSize::Original)
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|ruta| ruta.display().to_string())
    .map_err(motivo_descarga)
}

/// Descarga varias fotos con el lote de la spec 017 (evento `exportacion`).
/// Devuelve la carpeta de Descargas.
#[tauri::command]
pub fn descargar_varias(
    ids: Vec<i64>,
    alcance: Option<mnemos_core::Alcance>,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    exportacion: State<'_, Exportacion>,
) -> Result<String, String> {
    let carpeta = descargas(&app)?;
    let raiz = with_library(&estado, |lib| Ok(lib.root().to_path_buf()))?;
    if mnemos_core::export::inside(&raiz, &carpeta).unwrap_or(false) {
        return Err(motivo_descarga(Error::DestinationInsideLibrary(carpeta)));
    }
    let texto = carpeta.display().to_string();
    exportar_varias(
        ids,
        texto.clone(),
        ExportSize::Original,
        alcance,
        // Descargar lleva solo la foto (spec 025).
        None,
        app,
        estado,
        exportacion,
    )?;
    Ok(texto)
}

/// «Guardar como…»: guarda la foto `id` en `ruta`, elegida en el diálogo del
/// sistema, y devuelve la ruta real escrita (con la extensión añadida si
/// faltaba y, en ese caso, con otro nombre libre si ya existía uno).
#[tauri::command]
pub async fn guardar_como(
    id: i64,
    ruta: String,
    estado: State<'_, OpenLibrary>,
) -> Result<String, String> {
    let (root, media) = foto(id, &estado)?;
    tauri::async_runtime::spawn_blocking(move || {
        mnemos_core::export::export_to_file(&root, &media, Path::new(&ruta))
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|ruta| ruta.display().to_string())
    .map_err(|e| mayuscula(&e.to_string()))
}

/// Abre el gestor de archivos en la carpeta de `ruta`, con el archivo
/// marcado donde el sistema lo permite. Si `ruta` es una carpeta (el destino
/// de un lote), abre esa carpeta.
#[tauri::command]
pub fn mostrar_en_carpeta(ruta: String) -> Result<(), String> {
    let ruta = PathBuf::from(ruta);
    if !ruta.exists() {
        return Err("El archivo ya no está ahí".into());
    }
    let mut orden = if ruta.is_dir() {
        orden_abrir_carpeta(&ruta)?
    } else {
        orden_mostrar(&ruta)?
    };
    orden
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se puede abrir la carpeta: {e}"))
}

/// La orden de cada sistema para enseñar un archivo en su carpeta.
fn orden_mostrar(ruta: &Path) -> Result<Command, String> {
    #[cfg(windows)]
    let orden = {
        use std::os::windows::process::CommandExt;
        let mut orden = Command::new("explorer");
        // Sin el entrecomillado de std: el argumento ya va entre comillas.
        orden.raw_arg(argumento_seleccionar(ruta)?);
        orden
    };
    #[cfg(not(windows))]
    let orden = if cfg!(target_os = "macos") {
        let mut orden = Command::new("open");
        orden.arg("-R").arg(ruta);
        orden
    } else {
        // `xdg-open` no sabe marcar un archivo: abre su carpeta.
        xdg_open(ruta.parent().unwrap_or(ruta), |n| std::env::var_os(n))
    };
    Ok(orden)
}

/// La orden de cada sistema para abrir una carpeta en su gestor de archivos.
fn orden_abrir_carpeta(carpeta: &Path) -> Result<Command, String> {
    #[cfg(windows)]
    let orden = {
        use std::os::windows::process::CommandExt;
        let mut orden = Command::new("explorer");
        orden.raw_arg(argumento_carpeta(carpeta)?);
        orden
    };
    #[cfg(not(windows))]
    let orden = if cfg!(target_os = "macos") {
        let mut orden = Command::new("open");
        orden.arg(carpeta);
        orden
    } else {
        xdg_open(carpeta, |n| std::env::var_os(n))
    };
    Ok(orden)
}

/// `xdg-open` de `carpeta`, sin el entorno de la AppImage (ver
/// [`sin_entorno_de_la_appimage`]): con sus librerías, el gestor de archivos
/// puede no arrancar. `var` lee las variables de entorno.
#[cfg(not(windows))]
fn xdg_open(carpeta: &Path, var: impl Fn(&str) -> Option<OsString>) -> Command {
    let mut orden = Command::new("xdg-open");
    orden.arg(carpeta);
    sin_entorno_de_la_appimage(&mut orden, var);
    orden
}

/// Argumento de `explorer` para marcar `ruta` en su carpeta: `/select,` y la
/// ruta entre comillas, todo junto, para pasarlo tal cual con `raw_arg`.
///
/// Con `arg`, std entrecomilla el argumento entero si lleva espacios
/// (`"/select,C:\a b\c.jpg"`) y `explorer` no lo entiende: abre otra carpeta
/// sin marcar nada. Sin comillas alrededor de la ruta, `explorer` la parte
/// además en las comas del nombre.
#[cfg(any(windows, test))]
fn argumento_seleccionar(ruta: &Path) -> Result<OsString, String> {
    let mut argumento = OsString::from("/select,");
    argumento.push(argumento_carpeta(ruta)?);
    Ok(argumento)
}

/// `ruta` entre comillas para pasarla tal cual a `explorer`. En Windows un
/// nombre no puede llevar `"`, así que una ruta con comillas o caracteres de
/// control es sospechosa y se rechaza: cerraría las comillas antes de tiempo.
///
/// Las barras invertidas del final se quitan, salvo la de la raíz de una
/// unidad (`E:\` se queda igual). `explorer` no lee su línea de órdenes con
/// la regla de la CRT de C, donde `\"` escapa la comilla: `"E:\"` le abre
/// la raíz, pero con las barras duplicadas (`"E:\\"`) abre Documentos.
///
/// La ruta llega de la interfaz como texto, así que pasarla a `String` no
/// pierde nada.
#[cfg(any(windows, test))]
fn argumento_carpeta(ruta: &Path) -> Result<OsString, String> {
    let texto = ruta.to_string_lossy();
    if texto.chars().any(|c| c == '"' || c.is_control()) {
        return Err("La ruta tiene caracteres que no se pueden abrir".into());
    }
    let mut limpia = texto.trim_end_matches('\\').to_owned();
    if limpia.ends_with(':') || (limpia.is_empty() && !texto.is_empty()) {
        limpia.push('\\');
    }
    Ok(OsString::from(format!("\"{limpia}\"")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_carpeta_inicial_es_imagenes_y_si_no_existe_la_de_inicio() {
        let inicio = std::env::temp_dir();
        let imagenes = inicio.join(".");
        let falta = inicio.join("mnemos-carpeta-que-no-existe");
        let elegir = |a: &Path, b: &Path| primera_que_exista(Some(a.into()), Some(b.into()));
        assert_eq!(elegir(&imagenes, &inicio), Some(imagenes.clone()));
        assert_eq!(elegir(&falta, &inicio), Some(inicio.clone()));
        assert_eq!(primera_que_exista(None, Some(inicio.clone())), Some(inicio));
        assert_eq!(primera_que_exista(Some(falta), None), None);
    }

    #[test]
    fn la_carpeta_va_como_un_solo_argumento() {
        let ruta = Path::new("/home/lilith/Descargas/IMG con espacios & ñ.jpg");
        let orden = orden_mostrar(ruta).unwrap();
        let args: Vec<_> = orden.get_args().collect();
        if cfg!(target_os = "linux") {
            assert_eq!(args, [Path::new("/home/lilith/Descargas").as_os_str()]);
        } else {
            assert!(args.last().is_some());
        }
    }

    #[test]
    fn en_windows_select_lleva_la_ruta_entre_comillas_sin_recitar() {
        let ruta = r"C:\Mis fotos\2026\IMG con espacios, comas & ñ.jpg";
        let argumento = argumento_seleccionar(Path::new(ruta)).unwrap();
        assert_eq!(
            argumento,
            OsString::from(format!("/select,\"{ruta}\"")),
            "explorer necesita `/select,` pegado a la ruta entre comillas"
        );
    }

    #[test]
    fn en_windows_la_carpeta_va_entre_comillas() {
        let ruta = r"D:\Exportadas\lote,1 (copia)";
        let argumento = argumento_carpeta(Path::new(ruta)).unwrap();
        assert_eq!(argumento, OsString::from(format!("\"{ruta}\"")));
    }

    #[test]
    fn en_windows_la_carpeta_va_sin_barras_finales_salvo_en_la_raiz_de_una_unidad() {
        // `explorer "E:\\"` abre Documentos; `explorer "E:\"`, la raíz.
        for (ruta, esperado) in [
            (r"E:\", r#""E:\""#),
            (r"D:\Exportadas\lote 1\", r#""D:\Exportadas\lote 1""#),
            (r"D:\Exportadas\lote 1\\", r#""D:\Exportadas\lote 1""#),
            (r"D:\Exportadas\lote 1", r#""D:\Exportadas\lote 1""#),
            (r"\\servidor\compartida\", r#""\\servidor\compartida""#),
        ] {
            let argumento = argumento_carpeta(Path::new(ruta)).unwrap();
            assert_eq!(argumento, OsString::from(esperado), "{ruta}");
        }
    }

    #[test]
    fn en_windows_se_rechazan_rutas_con_comillas_o_caracteres_de_control() {
        for ruta in [
            r#"C:\Fotos\x" & calc & ".jpg"#,
            "C:\\Fotos\\x\ny.jpg",
            "C:\\Fotos\\x\u{0}y.jpg",
        ] {
            assert!(argumento_seleccionar(Path::new(ruta)).is_err(), "{ruta:?}");
            assert!(argumento_carpeta(Path::new(ruta)).is_err(), "{ruta:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn en_windows_la_orden_lleva_el_argumento_tal_cual() {
        let ruta = Path::new(r"C:\Mis fotos\IMG 1.jpg");
        let orden = orden_mostrar(ruta).unwrap();
        assert_eq!(orden.get_program(), std::ffi::OsStr::new("explorer"));
        let args: Vec<_> = orden.get_args().collect();
        assert_eq!(args, [argumento_seleccionar(ruta).unwrap().as_os_str()]);
        let orden = orden_abrir_carpeta(Path::new(r"C:\Mis fotos")).unwrap();
        let args: Vec<_> = orden.get_args().collect();
        assert_eq!(args, [std::ffi::OsStr::new(r#""C:\Mis fotos""#)]);
    }

    #[cfg(not(windows))]
    #[test]
    fn desde_la_appimage_xdg_open_no_hereda_su_entorno() {
        let entorno = |nombre: &str| -> Option<OsString> {
            match nombre {
                "APPDIR" => Some("/tmp/.mount_MNEMOSab".into()),
                "PATH" => Some("/tmp/.mount_MNEMOSab/usr/bin:/usr/bin".into()),
                _ => None,
            }
        };
        let orden = xdg_open(Path::new("/home/lilith/Descargas"), entorno);
        let valor = |nombre: &str| {
            orden
                .get_envs()
                .find(|(n, _)| *n == std::ffi::OsStr::new(nombre))
                .map(|(_, v)| v)
        };
        assert_eq!(valor("LD_LIBRARY_PATH"), Some(None));
        assert_eq!(valor("PATH"), Some(Some(std::ffi::OsStr::new("/usr/bin"))));

        let orden = xdg_open(Path::new("/home/lilith/Descargas"), |_| None);
        assert_eq!(orden.get_envs().count(), 0);
    }

    #[test]
    fn los_motivos_se_dicen_claros() {
        assert_eq!(
            motivo_copia(ThumbnailError::Unsupported),
            "Esta foto no se puede copiar todavía. Usa Descargar"
        );
        assert!(
            motivo_descarga(Error::DestinationInsideLibrary(PathBuf::from("/x")))
                .starts_with("Tu carpeta Descargas")
        );
        assert_eq!(
            motivo_descarga(Error::OriginalMissing("a.jpg".into())),
            "El archivo a.jpg no está en el disco"
        );
    }
}
