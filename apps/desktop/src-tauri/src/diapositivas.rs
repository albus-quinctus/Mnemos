//! Comandos de la spec 028: la lista de fotos del pase de diapositivas, de una
//! vista o de una búsqueda. Solo leen la base de datos.

use mnemos_core::{Slide, View};
use tauri::State;

use crate::organizacion::ConsultaBusqueda;
use crate::{OpenLibrary, with_library};

/// Fotos de `vista` para el pase, en el orden de la cuadrícula y sin vídeos.
#[tauri::command]
pub fn diapositivas(vista: View, estado: State<'_, OpenLibrary>) -> Result<Vec<Slide>, String> {
    with_library(&estado, |lib| lib.slides(vista))
}

/// Resultados de una búsqueda para el pase: solo el texto (`"playa"`) o el
/// texto con los filtros (`{"texto": "playa", "filtros": {...}}`), como en
/// `seleccionar_todo`.
#[tauri::command]
pub fn diapositivas_busqueda(
    consulta: ConsultaBusqueda,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<Slide>, String> {
    with_library(&estado, |lib| lib.search_slides(&consulta.consulta()))
}

#[cfg(test)]
mod tests {
    use mnemos_core::{Library, View};

    use crate::organizacion::ConsultaBusqueda;

    fn biblioteca() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.connection()
            .execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, taken_at, imported_at,
                                     media_kind, duration_ms)
                 VALUES (1, 'Originales/playa.jpg', 1, 0, 100, 0, 'foto', NULL),
                        (2, 'Originales/monte.jpg', 1, 0, 200, 0, 'foto', NULL),
                        (3, 'Originales/playa.mp4', 1, 0, 300, 0, 'video', 1000);
                 INSERT INTO photo_search (rowid, rel_path, tags)
                 SELECT id, rel_path, '' FROM photos;",
            )
            .unwrap();
        (dir, lib)
    }

    /// Los nombres de los campos son los que espera `Diapositiva` en
    /// `biblioteca.ts`, y los vídeos no salen.
    #[test]
    fn el_json_tiene_los_campos_de_la_interfaz() {
        let (_dir, lib) = biblioteca();
        let vista: View = serde_json::from_str(r#""fotos""#).unwrap();
        let json = serde_json::to_value(lib.slides(vista).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                { "id": 2, "edit_version": null },
                { "id": 1, "edit_version": null }
            ])
        );
    }

    #[test]
    fn la_vista_de_una_carpeta_se_lee_del_json_de_la_interfaz() {
        let carpeta: View = serde_json::from_str(r#"{"carpeta": 4}"#).unwrap();
        assert_eq!(carpeta, View::Folder(4));
        let origen: View = serde_json::from_str(r#"{"carpeta_origen": 7}"#).unwrap();
        assert_eq!(origen, View::SourceFolder(7));
    }

    #[test]
    fn la_busqueda_admite_texto_o_texto_con_filtros() {
        let (_dir, lib) = biblioteca();
        let texto: ConsultaBusqueda = serde_json::from_str(r#""playa""#).unwrap();
        let ids = |c: &ConsultaBusqueda| -> Vec<i64> {
            lib.search_slides(&c.consulta())
                .unwrap()
                .iter()
                .map(|s| s.id)
                .collect()
        };
        assert_eq!(ids(&texto), [1]);
        let con_filtros: ConsultaBusqueda =
            serde_json::from_str(r#"{"texto": "", "filtros": {"tipo": "fotos"}}"#).unwrap();
        assert_eq!(ids(&con_filtros), [2, 1]);
    }
}
