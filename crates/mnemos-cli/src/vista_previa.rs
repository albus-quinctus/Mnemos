//! `mnemos vista-previa`: guarda entera la vista previa JPEG que trae un RAW
//! (spec 002, decisión 004), para comprobarla sin abrir la aplicación.
//!
//! Usa el mismo extractor que las miniaturas ([`mnemos_imaging::raw_preview`]).
//! El RAW solo se lee. El JPEG se escribe tal cual, sin girar ni recomprimir,
//! en un archivo nuevo: nunca pisa uno que exista ni escribe dentro de una
//! biblioteca.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use crate::mostrar;

/// Lo que se imprime de una vista previa guardada.
struct VistaPrevia {
    destino: PathBuf,
    ancho: u32,
    alto: u32,
    orientacion: u16,
}

/// Punto de entrada de la orden. Con un archivo guarda su vista previa en
/// `destino` (o, si `destino` es una carpeta, dentro de ella); con una
/// carpeta, la de cada RAW que contiene, sin entrar en subcarpetas.
pub(crate) fn orden(origen: &Path, destino: &Path) -> ExitCode {
    let resultado = if origen.is_dir() {
        carpeta(origen, destino)
    } else {
        uno(origen, destino)
    };
    match resultado {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("Error: {}", mostrar(&err));
            ExitCode::FAILURE
        }
    }
}

fn uno(raw: &Path, destino: &Path) -> Result<bool, String> {
    let destino = if destino.is_dir() {
        destino.join(nombre_jpeg(raw))
    } else {
        destino.to_owned()
    };
    let v = guardar(raw, &destino)?;
    println!("Vista previa: {}", mostrar(&v.destino.to_string_lossy()));
    println!("Formato:      JPEG");
    println!("Tamaño:       {} × {} px", v.ancho, v.alto);
    println!("Orientación:  {}", orientacion(v.orientacion));
    Ok(true)
}

/// Guarda la vista previa de cada RAW de `dir` (sin subcarpetas) en `salida`,
/// que se crea si no existe. Un RAW que falla no para los demás.
fn carpeta(dir: &Path, salida: &Path) -> Result<bool, String> {
    let mut raws: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("no se puede leer la carpeta {}: {e}", dir.display()))?
        .filter_map(|entrada| entrada.ok().map(|e| e.path()))
        .filter(|p| mnemos_imaging::is_raw(p) && p.is_file())
        .collect();
    raws.sort();
    if raws.is_empty() {
        println!("No hay ningún RAW en {}.", mostrar(&dir.to_string_lossy()));
        return Ok(true);
    }
    if salida.exists() && !salida.is_dir() {
        return Err(format!(
            "{} no es una carpeta: con una carpeta de RAW, el destino es la carpeta donde se guardan",
            salida.display()
        ));
    }
    // Antes de crear nada: la carpeta de salida no puede quedar en una biblioteca.
    let existente = salida
        .ancestors()
        .find(|a| a.exists())
        .unwrap_or(Path::new("."));
    fuera_de_biblioteca(existente)?;
    // Lo que falta por crear no puede volver atrás con `..`: `Nueva/../Originales`
    // pasaría la comprobación (`Nueva` aún no existe) y acabaría en `Originales/`.
    if salida
        .strip_prefix(existente)
        .is_ok_and(|resto| resto.components().any(|c| c == Component::ParentDir))
    {
        return Err(format!(
            "no se puede crear la carpeta {}: la parte que aún no existe no puede llevar «..»",
            salida.display()
        ));
    }
    fs::create_dir_all(salida)
        .map_err(|e| format!("no se puede crear la carpeta {}: {e}", salida.display()))?;

    let mut guardadas = 0;
    let mut fallos = 0;
    for raw in &raws {
        let nombre = raw.file_name().unwrap_or_default().to_string_lossy();
        match guardar(raw, &salida.join(nombre_jpeg(raw))) {
            Ok(v) => {
                guardadas += 1;
                println!(
                    "{} · JPEG · {} × {} px · orientación {}",
                    mostrar(&nombre),
                    v.ancho,
                    v.alto,
                    orientacion(v.orientacion)
                );
            }
            Err(err) => {
                fallos += 1;
                eprintln!("{}: {}", mostrar(&nombre), mostrar(&err));
            }
        }
    }
    println!();
    println!("Guardadas:  {guardadas}");
    println!("Con error:  {fallos}");
    println!("Carpeta:    {}", mostrar(&salida.to_string_lossy()));
    Ok(fallos == 0)
}

/// `IMG_0001.CR3` -> `IMG_0001.CR3.jpg`: conserva la extensión del RAW para
/// que un `.CR3` y un `.JPG` con el mismo nombre no choquen.
fn nombre_jpeg(raw: &Path) -> OsString {
    let mut nombre = raw.file_name().unwrap_or_default().to_owned();
    nombre.push(".jpg");
    nombre
}

/// Extrae la vista previa de `raw` y la escribe en `destino`, que no debe
/// existir ni estar dentro de una biblioteca.
fn guardar(raw: &Path, destino: &Path) -> Result<VistaPrevia, String> {
    if !mnemos_imaging::is_raw(raw) {
        let tipos: Vec<String> = mnemos_imaging::RAW_EXTENSIONS
            .iter()
            .map(|e| e.to_uppercase())
            .collect();
        return Err(format!(
            "{} no es un RAW; se aceptan {}",
            raw.display(),
            tipos.join(", ")
        ));
    }
    let meta = fs::metadata(raw).map_err(|e| format!("no se puede leer {}: {e}", raw.display()))?;
    if !meta.is_file() {
        return Err(format!("{} no es un archivo", raw.display()));
    }
    let carpeta = match destino.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fuera_de_biblioteca(carpeta)?;

    let bytes = mnemos_imaging::raw_preview(raw)
        .map_err(|e| format!("no se puede leer {}: {e}", raw.display()))?
        .ok_or_else(|| format!("{} no trae ninguna vista previa JPEG", raw.display()))?;
    let (ancho, alto) = mnemos_imaging::jpeg_size(&bytes)
        .ok_or_else(|| format!("la vista previa de {} no es un JPEG válido", raw.display()))?;
    let orientacion = mnemos_imaging::orientation(raw).unwrap_or(1);

    escribir_nuevo(destino, &bytes)?;
    Ok(VistaPrevia {
        destino: destino.to_owned(),
        ancho,
        alto,
        orientacion,
    })
}

/// Crea `destino` y escribe `bytes`. Si ya existe no lo toca; si la escritura
/// falla, borra el archivo a medias (que acaba de crear esta orden).
fn escribir_nuevo(destino: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut out: File = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destino)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => {
                format!("ya existe {}; no se sobrescribe", destino.display())
            }
            _ => format!("no se puede crear {}: {e}", destino.display()),
        })?;
    if let Err(e) = out.write_all(bytes).and_then(|()| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(destino);
        return Err(format!("no se pudo escribir {}: {e}", destino.display()));
    }
    Ok(())
}

/// Falla si `dir` (que debe existir) está dentro de `Originales/` o `.mnemos/`
/// de una biblioteca de MNEMOS. El resto de la carpeta de la biblioteca se
/// puede usar. Se comprueba la ruta real, sin `..` ni enlaces simbólicos.
fn fuera_de_biblioteca(dir: &Path) -> Result<(), String> {
    match mnemos_core::export::managed_library_of(dir)
        .map_err(|e| format!("no se puede usar la carpeta {}: {e}", dir.display()))?
    {
        Some(biblioteca) => Err(format!(
            "no se puede guardar en {}: está dentro de Originales o .mnemos de la biblioteca {}; \
             elige una carpeta fuera de Originales y .mnemos",
            dir.display(),
            biblioteca.display()
        )),
        None => Ok(()),
    }
}

/// «6 (se gira 90° a la derecha al mostrarla)». El JPEG se guarda sin girar:
/// el número dice cómo lo gira MNEMOS en la cuadrícula y el visor.
fn orientacion(o: u16) -> String {
    let giro = match o {
        2 => "se refleja en horizontal al mostrarla",
        3 => "se gira 180° al mostrarla",
        4 => "se refleja en vertical al mostrarla",
        5 => "se refleja en horizontal y se gira 90° a la izquierda al mostrarla",
        6 => "se gira 90° a la derecha al mostrarla",
        7 => "se refleja en horizontal y se gira 90° a la derecha al mostrarla",
        8 => "se gira 90° a la izquierda al mostrarla",
        _ => "se muestra tal cual",
    };
    format!("{o} ({giro})")
}
