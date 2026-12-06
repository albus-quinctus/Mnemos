//! Comandos de las copias de la base (spec 022): listar y restaurar.
//!
//! Solo tocan `mnemos.db` y `.mnemos/copias/`; los originales no se tocan.

use std::path::PathBuf;

use mnemos_core::{BackupInfo, BackupKind, Library, LibraryInfo, list_backups, restore_backup};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{OpenLibrary, Thumbnails, adoptar, lock};

/// Una copia tal como la ve la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Copia {
    pub nombre: String,
    /// `diaria`, `antes_de_migrar` o `antes_de_restaurar`.
    pub tipo: &'static str,
    /// `AAAA-MM-DD` en las diarias, `AAAA-MM-DD hh:mm:ss` en las demás.
    pub fecha: String,
    pub bytes: u64,
    pub esquema: Option<u32>,
    pub fotos: Option<u64>,
    /// `false` si la copia no pasa `quick_check`.
    pub buena: bool,
}

impl From<BackupInfo> for Copia {
    fn from(b: BackupInfo) -> Self {
        Copia {
            nombre: b.name,
            tipo: match b.kind {
                BackupKind::Daily => "diaria",
                BackupKind::BeforeMigration(_) => "antes_de_migrar",
                BackupKind::BeforeRestore => "antes_de_restaurar",
            },
            fecha: b.fecha,
            bytes: b.bytes,
            esquema: b.schema,
            fotos: b.photos,
            buena: b.ok,
        }
    }
}

/// `ruta` si se da (la pantalla de base dañada, con otra biblioteca quizá
/// abierta) o, si no, la raíz de la biblioteca abierta.
fn raiz(estado: &OpenLibrary, ruta: Option<String>) -> Result<PathBuf, String> {
    if let Some(ruta) = ruta {
        return Ok(PathBuf::from(ruta));
    }
    lock(&estado.0)
        .as_ref()
        .map(|lib| lib.root().to_path_buf())
        .ok_or_else(|| "no hay ninguna biblioteca abierta".to_string())
}

/// Copias de la base, de la más reciente a la más antigua.
#[tauri::command]
pub fn copias(estado: State<'_, OpenLibrary>, ruta: Option<String>) -> Result<Vec<Copia>, String> {
    let root = raiz(&estado, ruta)?;
    let lista = list_backups(&root).map_err(|e| e.to_string())?;
    Ok(lista.into_iter().map(Copia::from).collect())
}

/// Restaura la copia `nombre`. Cierra la biblioteca abierta, restaura y la
/// vuelve a abrir (también si falla, para no dejar la app sin biblioteca).
#[tauri::command]
pub fn restaurar_copia(
    nombre: String,
    ruta: Option<String>,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<LibraryInfo, String> {
    let root = raiz(&estado, ruta)?;
    // Si la que se restaura es la abierta, se cierran ella y su cola de
    // miniaturas antes de tocar la base. Con la base dañada no hay ninguna
    // abierta de esa carpeta y no se toca la que haya.
    let abierta = lock(&estado.0)
        .as_ref()
        .is_some_and(|lib| lib.root() == root);
    if abierta {
        lock(&miniaturas.0).take();
        lock(&estado.0).take();
    }
    let hecho = restore_backup(&root, &nombre).map_err(|e| e.to_string());
    let lib = Library::open(&root).map_err(|e| e.to_string());
    match (hecho, lib) {
        (Ok(_), Ok(lib)) => adoptar(lib, &app, &estado, &miniaturas),
        (Err(e), Ok(lib)) => {
            if abierta {
                let _ = adoptar(lib, &app, &estado, &miniaturas);
            }
            Err(e)
        }
        (Err(e), Err(_)) | (Ok(_), Err(e)) => Err(e),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_tipo_sale_del_nombre_de_la_copia() {
        let base = |kind| BackupInfo {
            name: "x".into(),
            kind,
            fecha: "2026-11-24".into(),
            bytes: 1,
            schema: Some(16),
            photos: Some(2),
            ok: true,
        };
        assert_eq!(Copia::from(base(BackupKind::Daily)).tipo, "diaria");
        assert_eq!(
            Copia::from(base(BackupKind::BeforeMigration(15))).tipo,
            "antes_de_migrar"
        );
        assert_eq!(
            Copia::from(base(BackupKind::BeforeRestore)).tipo,
            "antes_de_restaurar"
        );
    }
}
