//! Comandos de las pilas (spec 023).
//!
//! Apilar, desapilar y cambiar la portada devuelven un `StackUndo` opaco que
//! la interfaz guarda y entrega a `deshacer_pila`. La agrupación automática de
//! las fotos pendientes corre en segundo plano al abrir la biblioteca, con
//! una conexión propia para no retener la biblioteca abierta.

use std::path::{Path, PathBuf};

use mnemos_core::{Library, LiveReport, Movidas, StackUndo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::{OpenLibrary, with_library, with_library_mut};

/// Lo que recibe la interfaz cuando la agrupación automática termina.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EventoPilas {
    /// Pilas creadas o ampliadas.
    pub agrupadas: usize,
}

/// Junta las fotos (y las pilas en las que estén) en una sola pila manual.
#[tauri::command]
pub fn apilar(ids: Vec<i64>, estado: State<'_, OpenLibrary>) -> Result<StackUndo, String> {
    with_library_mut(&estado, |lib| lib.stack_photos(&ids))
}

/// Deshace las pilas indicadas; sus fotos quedan sueltas.
#[tauri::command]
pub fn desapilar(pilas: Vec<i64>, estado: State<'_, OpenLibrary>) -> Result<StackUndo, String> {
    with_library_mut(&estado, |lib| lib.unstack(&pilas))
}

/// Hace de `foto` la portada de su pila.
#[tauri::command]
pub fn usar_como_portada(foto: i64, estado: State<'_, OpenLibrary>) -> Result<StackUndo, String> {
    with_library_mut(&estado, |lib| lib.set_stack_cover(foto))
}

/// Ids de las fotos de una pila: la portada primero y luego por fecha.
#[tauri::command]
pub fn pila(pila: i64, estado: State<'_, OpenLibrary>) -> Result<Vec<i64>, String> {
    with_library(&estado, |lib| lib.stack_members(pila))
}

/// Devuelve las pilas a como estaban antes del cambio que produjo `deshacer`.
#[tauri::command]
pub fn deshacer_pila(deshacer: StackUndo, estado: State<'_, OpenLibrary>) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.restore_stacks(&deshacer))
}

/// Deshace un archivado, un envío a la Papelera o una restauración con lo que
/// devolvió el comando: las fotos vuelven a su estado y a sus pilas.
#[tauri::command]
pub fn deshacer_movidas(movidas: Movidas, estado: State<'_, OpenLibrary>) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.deshacer_movidas(&movidas))
}

/// Cuántos archivos toca una acción con alcance `pila` sobre `ids`: las
/// fotos recibidas con todas las de sus pilas y los vídeos de sus Live Photos
/// (spec 025). La interfaz lo usa para avisos como «Se eliminarán N fotos
/// para siempre».
#[tauri::command]
pub fn recuento_pila(ids: Vec<i64>, estado: State<'_, OpenLibrary>) -> Result<usize, String> {
    with_library(&estado, |lib| Ok(lib.expand_with_motion(&ids)?.len()))
}

/// Examina en segundo plano las fotos pendientes: primero el movimiento
/// (spec 025, clips incrustados y Live Photos) y luego las pilas, el mismo
/// orden que la importación. No retiene la biblioteca abierta. Emite
/// `movimiento` (con el [`LiveReport`]) si ha encontrado fotos con movimiento
/// o parejas, y `pilas` si ha agrupado algo.
pub fn agrupar_al_abrir(app: &AppHandle, root: &Path) {
    let emisor = app.clone();
    let root: PathBuf = root.to_owned();
    std::thread::spawn(move || {
        match movimiento_pendiente(&root) {
            Ok(informe) if informe.incrustadas + informe.emparejadas > 0 => {
                let _ = emisor.emit("movimiento", informe);
            }
            Ok(_) => {}
            Err(e) => eprintln!("no se pudieron examinar las fotos con movimiento: {e}"),
        }
        match agrupar_pendientes(&root) {
            Ok(0) => {}
            Ok(agrupadas) => {
                let _ = emisor.emit("pilas", EventoPilas { agrupadas });
            }
            Err(e) => eprintln!("no se pudieron agrupar las fotos en pilas: {e}"),
        }
    });
}

/// Abre su propia conexión y busca los clips y las parejas pendientes.
fn movimiento_pendiente(root: &Path) -> Result<LiveReport, String> {
    let mut lib = Library::open(root).map_err(|e| e.to_string())?;
    lib.live_pending().map_err(|e| e.to_string())
}

/// Abre su propia conexión y aplica la agrupación automática.
fn agrupar_pendientes(root: &Path) -> Result<usize, String> {
    let mut lib = Library::open(root).map_err(|e| e.to_string())?;
    lib.auto_stack_pending().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_raw_y_su_jpeg_quedan_en_una_pila_y_no_se_reagrupan() {
        let fuente = tempfile::tempdir().unwrap();
        let jpeg = include_bytes!("../../../../tests/fixtures/fecha-exif.jpg");
        std::fs::write(fuente.path().join("IMG_0001.jpg"), jpeg).unwrap();
        // Un «RAW» con la misma fecha EXIF y otro contenido (un byte más).
        let mut raw = jpeg.to_vec();
        raw.push(0);
        std::fs::write(fuente.path().join("IMG_0001.nef"), raw).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        lib.import_from(fuente.path()).unwrap();
        // La importación ya agrupa; aquí se comprueba el resultado y que la
        // función, con su propia conexión, no deshace ni repite nada.
        drop(lib);

        agrupar_pendientes(dir.path()).unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let ids: Vec<i64> = lib
            .timeline_page(None, 10)
            .unwrap()
            .photos
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(ids.len(), 1, "una sola tarjeta: la pila");
        let pila = lib.timeline_page(None, 10).unwrap().photos[0]
            .stack
            .unwrap();
        assert_eq!(pila.photos, 2);
        assert_eq!(lib.stack_members(pila.id).unwrap().len(), 2);
        // Una segunda pasada no encuentra nada que hacer.
        assert_eq!(agrupar_pendientes(dir.path()).unwrap(), 0);
    }

    #[test]
    fn la_pasada_de_movimiento_examina_lo_pendiente_con_su_conexion() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let jpeg = include_bytes!("../../../../tests/fixtures/fecha-exif.jpg");
        std::fs::write(dir.path().join("Originales/a.jpg"), jpeg).unwrap();
        lib.connection()
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                 VALUES ('Originales/a.jpg', 1, 1, 0)",
                [],
            )
            .unwrap();
        drop(lib);
        let informe = movimiento_pendiente(dir.path()).unwrap();
        assert_eq!((informe.examinadas, informe.incrustadas), (1, 0));
        // Ya examinada: la segunda pasada no hace nada.
        assert_eq!(movimiento_pendiente(dir.path()).unwrap().examinadas, 0);
        let json = serde_json::to_value(&informe).unwrap();
        assert_eq!(json["emparejadas"], 0);
    }

    #[test]
    fn el_evento_lleva_las_agrupadas() {
        let json = serde_json::to_value(EventoPilas { agrupadas: 3 }).unwrap();
        assert_eq!(json, serde_json::json!({ "agrupadas": 3 }));
    }

    #[test]
    fn el_deshacer_viaja_como_json_sin_perder_nada() {
        let fuente = tempfile::tempdir().unwrap();
        let jpeg = include_bytes!("../../../../tests/fixtures/fecha-exif.jpg");
        std::fs::write(fuente.path().join("a.jpg"), jpeg).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        lib.import_from(fuente.path()).unwrap();
        let id = lib.timeline_page(None, 10).unwrap().photos[0].id;
        let undo = lib.unstack(&[]).unwrap();
        let ida: StackUndo = serde_json::from_value(serde_json::to_value(&undo).unwrap()).unwrap();
        assert_eq!(ida, undo);
        lib.restore_stacks(&ida).unwrap();
        assert_eq!(lib.timeline_page(None, 10).unwrap().photos[0].id, id);
    }

    #[test]
    fn el_alcance_se_lee_de_json_y_por_defecto_es_la_pila() {
        use mnemos_core::Alcance;
        let pila: Option<Alcance> = serde_json::from_str(r#""pila""#).unwrap();
        let foto: Option<Alcance> = serde_json::from_str(r#""foto""#).unwrap();
        let ninguno: Option<Alcance> = serde_json::from_str("null").unwrap();
        assert_eq!(pila, Some(Alcance::Pila));
        assert_eq!(foto, Some(Alcance::Foto));
        assert_eq!(ninguno.unwrap_or_default(), Alcance::Pila);
    }

    #[test]
    fn las_movidas_viajan_como_json_y_deshacen() {
        let fuente = tempfile::tempdir().unwrap();
        let jpeg = include_bytes!("../../../../tests/fixtures/fecha-exif.jpg");
        std::fs::write(fuente.path().join("a.jpg"), jpeg).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        lib.import_from(fuente.path()).unwrap();
        let id = lib.timeline_page(None, 10).unwrap().photos[0].id;

        let movidas = lib
            .send_to_trash_in(&[id], mnemos_core::Alcance::Pila)
            .unwrap();
        let json = serde_json::to_value(&movidas).unwrap();
        assert_eq!(json["changed"], serde_json::json!([id]));
        assert_eq!(json["movimiento"], "papelera");
        let de_vuelta: Movidas = serde_json::from_value(json).unwrap();
        assert_eq!(de_vuelta, movidas);

        lib.deshacer_movidas(&de_vuelta).unwrap();
        assert_eq!(lib.timeline_page(None, 10).unwrap().photos[0].id, id);
    }

    #[test]
    fn el_recuento_cuenta_las_fotos_de_las_pilas() {
        let fuente = tempfile::tempdir().unwrap();
        let jpeg = include_bytes!("../../../../tests/fixtures/fecha-exif.jpg");
        std::fs::write(fuente.path().join("IMG_0001.jpg"), jpeg).unwrap();
        let mut raw = jpeg.to_vec();
        raw.push(0);
        std::fs::write(fuente.path().join("IMG_0001.nef"), raw).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        lib.import_from(fuente.path()).unwrap();
        let tarjeta = lib.timeline_page(None, 10).unwrap().photos[0].id;
        // Una tarjeta (la portada de la pila) afecta a las dos fotos.
        assert_eq!(lib.expand_stacks(&[tarjeta]).unwrap().len(), 2);
        assert_eq!(lib.expand_stacks(&[]).unwrap().len(), 0);
    }
}
