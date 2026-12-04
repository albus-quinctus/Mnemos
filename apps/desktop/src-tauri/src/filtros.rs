//! Comando de la spec 024: las opciones del panel de filtros. Solo lee la base
//! de datos.

use mnemos_core::FilterOptions;
use tauri::State;

use crate::{OpenLibrary, with_library};

/// Cámaras, objetivos, álbumes y etiquetas de la biblioteca, con cuántas fotos
/// tiene cada uno.
#[tauri::command]
pub fn opciones_filtros(estado: State<'_, OpenLibrary>) -> Result<FilterOptions, String> {
    with_library(&estado, |lib| lib.filter_options())
}
