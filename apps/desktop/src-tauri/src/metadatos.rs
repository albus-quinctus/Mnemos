//! Spec 024: lee en segundo plano los metadatos (descripción, palabras clave,
//! cámara y objetivo) de las fotos que aún no se han leído. Solo cambia la base
//! de datos; no modifica ningún original.
//!
//! Decisión 010: al abrir, relee una sola vez el EXIF de las fotos indexadas
//! con un EXIF dañado (orientación, fecha, cámara y coordenadas), antes de
//! buscar las miniaturas que faltan.

use std::path::Path;

use mnemos_core::{ExifRereadReport, Library, ThumbnailJob};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::tiempos;

/// Lo que lleva el evento `metadatos`.
#[derive(Debug, Clone, Serialize)]
struct EventoMetadatos {
    leidas: u64,
}

/// Lee los metadatos pendientes con su propia conexión, para no retener la
/// biblioteca abierta mientras dura.
fn leer_metadatos(root: &Path) -> mnemos_core::Result<u64> {
    Library::open(root)?.read_pending_metadata()
}

/// Avisa a la interfaz de que se leyeron metadatos de `leidas` fotos, para que
/// las vistas abiertas se recarguen.
pub fn avisar(app: &AppHandle, leidas: u64) {
    if leidas > 0 {
        let _ = app.emit("metadatos", EventoMetadatos { leidas });
    }
}

/// Relee una sola vez el EXIF de las fotos indexadas con un EXIF dañado
/// (decisión 010) y busca las miniaturas que faltan. Devuelve lo que cambió
/// la relectura y las miniaturas que faltan.
///
/// Va en este orden y en el mismo hilo para que la cola nunca reciba una
/// foto corregida con la orientación vieja: las corregidas pierden su
/// miniatura y entran en la lista ya giradas. Si la relectura falla, se
/// buscan igual las miniaturas y se repite al abrir la próxima vez.
///
/// Con el registro de tiempos (spec 030) escribe cuánto tardó la relectura,
/// solo la vez que de verdad se hace, y cuántas miniaturas faltan y cuánto
/// costó buscarlas, sin contar la relectura.
pub fn exif_y_miniaturas(
    root: &Path,
) -> mnemos_core::Result<(ExifRereadReport, Vec<ThumbnailJob>)> {
    let reloj = tiempos::empezar();
    let mut lib = Library::open(root)?;
    let inicio = tiempos::empezar();
    let relectura = lib.reread_damaged_exif();
    let hecha = relectura.as_ref().ok().filter(|i| !i.already_done);
    let reloj = tiempos::relectura_exif(reloj, inicio, hecha.map(|i| i.examined));
    let informe = relectura.unwrap_or_else(|e| {
        eprintln!("no se pudo releer el EXIF de las fotos: {e}");
        ExifRereadReport::default()
    });
    let jobs = lib.pending_thumbnails()?;
    tiempos::por_hacer(reloj, jobs.len());
    Ok((informe, jobs))
}

/// Lee en segundo plano los metadatos que faltan. Si lee alguno, emite el
/// evento `metadatos` con `{leidas: n}`.
pub fn leer_metadatos_pendientes(app: &AppHandle, root: &Path) {
    let app = app.clone();
    let root = root.to_owned();
    std::thread::spawn(move || match leer_metadatos(&root) {
        Ok(leidas) => avisar(&app, leidas),
        Err(e) => eprintln!("no se pudieron leer los metadatos pendientes: {e}"),
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// JPEG mínimo con un paquete XMP en un segmento APP1.
    fn jpeg_con_xmp(path: &Path) {
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:subject><rdf:Bag><rdf:li>Playa</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let mut app1 = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        app1.extend(xmp.as_bytes());
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE1];
        v.extend(((app1.len() + 2) as u16).to_be_bytes());
        v.extend(app1);
        v.extend([0xFF, 0xD9]);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, v).unwrap();
    }

    #[test]
    fn leer_metadatos_lee_una_vez() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Biblioteca");
        let mut lib = Library::create(&root).unwrap();
        jpeg_con_xmp(&root.join("Originales/2024/foto.jpg"));
        lib.index().unwrap();
        // Como una biblioteca anterior a la spec 024: sin metadatos leídos.
        let conn = rusqlite::Connection::open(root.join(".mnemos/mnemos.db")).unwrap();
        conn.execute("UPDATE photos SET metadata_at = NULL", [])
            .unwrap();
        drop(conn);
        drop(lib);

        assert!(leer_metadatos(&root).unwrap() > 0);
        assert_eq!(leer_metadatos(&root).unwrap(), 0);
    }

    #[test]
    fn al_abrir_corrige_la_orientacion_y_pide_la_miniatura_girada() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Biblioteca");
        let mut lib = Library::create(&root).unwrap();
        let foto = root.join("Originales/roto.jpg");
        fs::create_dir_all(foto.parent().unwrap()).unwrap();
        fs::write(
            &foto,
            include_bytes!("../../../../tests/fixtures/exif-roto.jpg"),
        )
        .unwrap();
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        // Como una biblioteca indexada antes de la decisión 010.
        lib.connection()
            .execute_batch(&format!(
                "UPDATE photos SET orientation = 1;
                 DELETE FROM library_meta WHERE key = '{}';",
                mnemos_core::exif_reread::ORIENTATION_REREAD_KEY
            ))
            .unwrap();
        drop(lib);

        let (informe, trabajos) = exif_y_miniaturas(&root).unwrap();
        assert_eq!((informe.corrected, informe.updated), (1, 1));
        assert_eq!(trabajos.len(), 1);
        assert_eq!(trabajos[0].orientation, 6);
        // La segunda vez ya no relee nada.
        assert!(exif_y_miniaturas(&root).unwrap().0.already_done);
    }
}
