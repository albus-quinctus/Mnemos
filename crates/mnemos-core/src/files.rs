//! Utilidades de archivos compartidas por el indexado y la importación.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::DirEntry;

/// Huella BLAKE3 del contenido del archivo, en hexadecimal.
///
/// Solo de un archivo normal (ver [`mnemos_imaging::open_regular`]): un
/// original cambiado por un FIFO o un enlace después de recorrerlo da un error
/// de archivo ilegible, no se queda esperando ni lleva a otro archivo.
pub(crate) fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(mnemos_imaging::open_regular(path)?)?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// Segundos desde la época Unix; negativos para fechas anteriores a 1970.
pub(crate) fn unix_secs(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// Año y mes (UTC) de una fecha en segundos Unix.
///
/// Algoritmo `civil_from_days` de Howard Hinnant, para no depender de una
/// biblioteca de fechas solo por esto.
pub(crate) fn year_month(secs: i64) -> (i64, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32)
}

/// Días desde el 1970-01-01 de una fecha del calendario gregoriano; la
/// inversa de [`year_month`] (algoritmo `days_from_civil`, también de Hinnant).
pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Archivos y carpetas ocultos (empiezan por `.`), salvo la raíz del recorrido.
pub(crate) fn is_hidden(entry: &DirEntry) -> bool {
    entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.')
}

/// Crea `path` con `bytes` y lo lleva al disco con el mismo descriptor con el
/// que se ha escrito, antes de devolver.
///
/// No se reabre para leer y volcar: en Windows `FlushFileBuffers` (lo que hay
/// debajo de [`File::sync_all`]) exige permiso de escritura y, con un archivo
/// abierto solo para leer, falla con «Access is denied».
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Lleva al disco un archivo que ya está escrito (por ejemplo, por SQLite o
/// por [`std::fs::copy`]). Se abre para escribir, sin truncar ni cambiar nada,
/// porque en Windows volcar un archivo abierto solo para leer falla con
/// «Access is denied». Es solo para archivos temporales de `.mnemos/`.
pub(crate) fn sync_file(path: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(path)?.sync_all()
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
        OpenOptions::new()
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
    OpenOptions::new()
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
    fn calcula_anio_y_mes() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(-1), (1969, 12));
        assert_eq!(year_month(951_782_400), (2000, 2)); // 2000-02-29
        assert_eq!(year_month(1_700_000_000), (2023, 11));
        assert_eq!(year_month(1_704_067_199), (2023, 12)); // 2023-12-31 23:59:59
        assert_eq!(year_month(1_704_067_200), (2024, 1));
    }

    #[test]
    fn calcula_los_dias_desde_1970() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        assert_eq!(days_from_civil(2000, 2, 29) * 86_400, 951_782_400);
        assert_eq!(days_from_civil(2024, 1, 1) * 86_400, 1_704_067_200);
    }

    /// La huella de un original cambiado por un FIFO tras indexarlo no se
    /// queda esperando, y la de uno cambiado por un enlace no lo sigue.
    #[cfg(unix)]
    #[test]
    fn la_huella_solo_lee_archivos_normales() {
        use crate::takeout::tests::{mkfifo, sin_bloquearse};
        let dir = tempfile::tempdir().unwrap();
        let normal = dir.path().join("a.jpg");
        std::fs::write(&normal, b"aaaa").unwrap();
        assert!(hash_file(&normal).is_ok());
        let enlace = dir.path().join("b.jpg");
        std::os::unix::fs::symlink(&normal, &enlace).unwrap();
        assert!(hash_file(&enlace).is_err());
        let fifo = dir.path().join("c.jpg");
        if mkfifo(&fifo).is_none() {
            eprintln!("sin mkfifo: se salta la prueba");
            return;
        }
        let err = sin_bloquearse(move || hash_file(&fifo).unwrap_err());
        // Ilegible, no que falta.
        assert_ne!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn escribe_y_vuelca_sin_tocar_el_contenido() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        write_synced(&path, b"hola").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hola");
        // Volcar otra vez no trunca ni cambia nada.
        sync_file(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hola");
        // Uno que no existe es un error, no un archivo nuevo.
        assert!(sync_file(&dir.path().join("no")).is_err());
        assert!(!dir.path().join("no").exists());
    }
}
