//! «Olvidar» las fotos desaparecidas (decisión 012): quita sus filas de la
//! base, con sus álbumes y etiquetas. No toca ningún archivo, ni los
//! originales ni las recetas o miniaturas de `.mnemos/`.

use mnemos_core::ForgetReport;
use tauri::State;

use crate::{OpenLibrary, with_library_mut};

/// Olvida las fotos `ids` cuyo archivo no está en el disco. La interfaz ya ha
/// pedido confirmación. El núcleo exige el disco conectado y vuelve a mirar
/// cada archivo: las que lo tienen salen en `kept` y no cambian.
#[tauri::command]
pub fn olvidar_desaparecidas(
    ids: Vec<i64>,
    estado: State<'_, OpenLibrary>,
) -> Result<ForgetReport, String> {
    with_library_mut(&estado, |lib| lib.forget_missing(&ids))
}
