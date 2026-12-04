//! Comandos de la spec 024: valorar con estrellas, deshacer, y leer en segundo
//! plano los metadatos de las fotos que aún no se han leído. Solo cambian la
//! base de datos; ninguno modifica un original.

use std::path::Path;

use mnemos_core::{Library, PreviousRating};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::{OpenLibrary, with_library_mut};

/// Pone `estrellas` (0 a 5) a las fotos. Devuelve cómo estaban las que han
/// cambiado, para «Deshacer».
#[tauri::command]
pub fn valorar(
    ids: Vec<i64>,
    estrellas: u8,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<PreviousRating>, String> {
    with_library_mut(&estado, |lib| lib.set_rating(&ids, estrellas))
}

/// Devuelve a cada foto las estrellas que tenía antes de `valorar`.
#[tauri::command]
pub fn deshacer_valoracion(
    anteriores: Vec<PreviousRating>,
    estado: State<'_, OpenLibrary>,
) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.restore_ratings(&anteriores))
}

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

/// Lee en segundo plano los metadatos que faltan. Si lee alguno, emite el
/// evento `metadatos` con `{leidas: n}`.
pub fn leer_metadatos_pendientes(app: &AppHandle, root: &Path) {
    let app = app.clone();
    let root = root.to_owned();
    std::thread::spawn(move || match leer_metadatos(&root) {
        Ok(0) => {}
        Ok(leidas) => {
            let _ = app.emit("metadatos", EventoMetadatos { leidas });
        }
        Err(e) => eprintln!("no se pudieron leer los metadatos pendientes: {e}"),
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// JPEG mínimo con un paquete XMP en un segmento APP1.
    fn jpeg_con_xmp(path: &Path, estrellas: u8) {
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><rdf:Description xmp:Rating="{estrellas}"/></rdf:RDF></x:xmpmeta>"#
        );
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
        jpeg_con_xmp(&root.join("Originales/2024/foto.jpg"), 4);
        lib.index().unwrap();
        // Como una biblioteca anterior a la spec 024: sin metadatos leídos.
        let conn = rusqlite::Connection::open(root.join(".mnemos/mnemos.db")).unwrap();
        conn.execute(
            "UPDATE photos SET metadata_at = NULL, rating = 0, rating_source = NULL",
            [],
        )
        .unwrap();
        drop(conn);
        drop(lib);

        assert!(leer_metadatos(&root).unwrap() > 0);
        assert_eq!(leer_metadatos(&root).unwrap(), 0);
    }

    #[test]
    fn valoracion_anterior_ida_y_vuelta() {
        for source in [None, Some("archivo".to_string())] {
            let antes = PreviousRating {
                id: 7,
                rating: 3,
                source,
            };
            let json = serde_json::to_value(&antes).unwrap();
            assert_eq!(json["id"], 7);
            assert_eq!(json["rating"], 3);
            assert_eq!(json["source"], serde_json::to_value(&antes.source).unwrap());
            let vuelta: PreviousRating = serde_json::from_value(json).unwrap();
            assert_eq!(vuelta, antes);
        }
    }
}
