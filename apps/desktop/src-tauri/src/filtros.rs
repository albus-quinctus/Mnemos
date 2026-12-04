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

#[cfg(test)]
mod tests {
    use mnemos_core::{Library, SearchFilters};

    #[test]
    fn los_filtros_se_leen_del_json_de_la_interfaz() {
        let json = r#"{"tipo":"raw","camara":"Canon EOS R5","objetivo":null,
            "desde":"2024-01-01","hasta":"2024-12-31","valoracion_minima":4,
            "favoritas":true,"album":2,"etiqueta":7}"#;
        let f: SearchFilters = serde_json::from_str(json).unwrap();
        assert_eq!(f.camera.as_deref(), Some("Canon EOS R5"));
        assert_eq!(f.from.as_deref(), Some("2024-01-01"));
        assert_eq!(f.min_rating, Some(4));
        assert!(f.favorites);
        assert_eq!((f.album, f.tag), (Some(2), Some(7)));
        let vacio: SearchFilters = serde_json::from_str("{}").unwrap();
        assert!(vacio.is_empty());
    }

    #[test]
    fn las_opciones_de_una_biblioteca_vacia_estan_vacias() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let o = lib.filter_options().unwrap();
        assert!(o.cameras.is_empty() && o.lenses.is_empty());
        assert!(o.albums.is_empty() && o.tags.is_empty());
    }
}
