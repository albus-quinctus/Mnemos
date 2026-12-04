//! Comandos de la spec 024: valorar con estrellas y deshacer. Solo cambian la
//! base de datos; ninguno modifica un original.

use mnemos_core::PreviousRating;
use tauri::State;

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

#[cfg(test)]
mod tests {
    use super::*;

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
