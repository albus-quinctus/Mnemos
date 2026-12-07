//! Comando de la spec 028: el árbol de carpetas, de la biblioteca o del origen
//! de cada importación. Solo lee la base de datos; no toca ningún archivo.

use mnemos_core::{FolderKind, FolderNode};
use tauri::State;

use crate::{OpenLibrary, with_library};

/// El árbol completo de carpetas de `tipo` (`"biblioteca"` u `"origen"`), en
/// una sola llamada.
#[tauri::command]
pub fn arbol_carpetas(
    tipo: FolderKind,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<FolderNode>, String> {
    with_library(&estado, |lib| lib.folder_tree(tipo))
}

#[cfg(test)]
mod tests {
    use mnemos_core::{FolderKind, Library};

    fn claves(v: &serde_json::Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    #[test]
    fn el_tipo_se_lee_del_json_de_la_interfaz() {
        let tipo: FolderKind = serde_json::from_str(r#""biblioteca""#).unwrap();
        assert_eq!(tipo, FolderKind::Biblioteca);
        let tipo: FolderKind = serde_json::from_str(r#""origen""#).unwrap();
        assert_eq!(tipo, FolderKind::Origen);
    }

    /// Los nombres de los campos son los que espera `NodoCarpeta` en
    /// `biblioteca.ts`.
    #[test]
    fn el_json_tiene_los_campos_de_la_interfaz() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let conn = lib.connection();
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
             VALUES (1, 'Originales/2024/a.jpg', 1, 100, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO imports (id, source_name, started_at, copied) VALUES (1, 'DCIM', 50, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO source_folders (id, import_id, path) VALUES (1, 1, '100CANON')",
            [],
        )
        .unwrap();
        conn.execute("UPDATE photos SET source_folder_id = 1 WHERE id = 1", [])
            .unwrap();

        let biblioteca =
            serde_json::to_value(lib.folder_tree(FolderKind::Biblioteca).unwrap()).unwrap();
        let nodo = &biblioteca[0];
        assert_eq!(
            claves(nodo),
            [
                "children",
                "cover",
                "cover_edit_version",
                "folder",
                "import",
                "name",
                "path",
                "photos",
                "photos_total"
            ]
        );
        assert_eq!(nodo["name"], "Originales");
        assert_eq!(nodo["children"][0]["path"], "Originales/2024");
        assert_eq!(nodo["children"][0]["photos"], 1);

        let origen = serde_json::to_value(lib.folder_tree(FolderKind::Origen).unwrap()).unwrap();
        assert_eq!(origen[0]["name"], "DCIM");
        assert_eq!(origen[0]["path"], "");
        assert_eq!(
            claves(&origen[0]["import"]),
            ["copied", "id", "source_name", "started_at"]
        );
        assert_eq!(origen[0]["children"][0]["folder"], 1);
    }
}
