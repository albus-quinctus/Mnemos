//! Spec 026: lugares sin conexión. Comandos para leer los lugares y el hilo
//! que procesa la cola del paso `lugar` (ciudad más cercana a las coordenadas
//! de cada foto). Solo cambia la base de datos; no modifica ningún original.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mnemos_core::{JobProgress, JobStatus, JobStep, Library, Place, PlaceCard};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{OpenLibrary, lock, with_library};

/// Nombre del evento con el avance de la cola.
const EVENTO: &str = "trabajos";

/// Separación mínima entre dos eventos de avance (unos 4 por segundo).
const INTERVALO: Duration = Duration::from_millis(250);

/// El hilo de la cola de lugares en marcha, si lo hay.
#[derive(Default)]
pub struct Lugares(Mutex<Option<Marcha>>);

struct Marcha {
    cancelar: Arc<AtomicBool>,
    /// Alguien pidió otra pasada mientras esta corría (p. ej. una importación).
    repetir: bool,
}

/// Para el hilo en marcha, si lo hay, y deja libre el sitio para otro. Se usa
/// al cambiar de biblioteca y al salir.
pub fn cancelar(app: &AppHandle) {
    if let Some(marcha) = lock(&app.state::<Lugares>().0).take() {
        marcha.cancelar.store(true, Ordering::Relaxed);
    }
}

/// Procesa la cola de lugares de `root` en segundo plano. Si ya hay un hilo
/// de esta biblioteca, solo le pide una pasada más al terminar. Avisa con el
/// evento `trabajos` (`{step: "lugar", done, total}`). Al acabar con trabajo
/// hecho emite un último `trabajos` con `done == total`: la interfaz recarga
/// Explorar con él (no existe otro evento de recarga).
pub fn procesar_lugares(app: &AppHandle, root: &Path) {
    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let estado = app.state::<Lugares>();
        let mut guard = lock(&estado.0);
        if let Some(marcha) = guard.as_mut() {
            marcha.repetir = true;
            return;
        }
        *guard = Some(Marcha {
            cancelar: Arc::clone(&cancelar),
            repetir: false,
        });
    }
    let app = app.clone();
    let root: PathBuf = root.to_owned();
    std::thread::spawn(move || {
        loop {
            match ejecutar(&root, &cancelar, |p| {
                let _ = app.emit(EVENTO, p);
            }) {
                Ok(()) => {}
                Err(e) => eprintln!("no se pudieron procesar los lugares: {e}"),
            }
            let estado = app.state::<Lugares>();
            let mut guard = lock(&estado.0);
            let nuestra = guard
                .as_ref()
                .is_some_and(|m| Arc::ptr_eq(&m.cancelar, &cancelar));
            if !nuestra {
                // Cancelada o sustituida: el sitio ya no es nuestro.
                return;
            }
            if guard.as_ref().is_some_and(|m| m.repetir) {
                if let Some(m) = guard.as_mut() {
                    m.repetir = false;
                }
            } else {
                guard.take();
                return;
            }
        }
    });
}

/// Una pasada con su propia conexión. Limita los avances a unos 4 por segundo
/// y emite siempre el último; con trabajo hecho, cierra con `done == total`.
fn ejecutar(
    root: &Path,
    cancelar: &AtomicBool,
    mut emitir: impl FnMut(JobProgress),
) -> mnemos_core::Result<()> {
    let mut lib = Library::open(root)?;
    let mut ultimo: Option<JobProgress> = None;
    let mut enviado_en: Option<Instant> = None;
    let run = lib.run_place_jobs(cancelar, |p| {
        // El núcleo avisa también con la cola vacía (0 de 0): no es un avance.
        if p.total == 0 {
            return;
        }
        ultimo = Some(p);
        if enviado_en.is_none_or(|t| t.elapsed() >= INTERVALO) {
            enviado_en = Some(Instant::now());
            ultimo = None;
            emitir(p);
        }
    })?;
    if let Some(p) = ultimo {
        emitir(p);
    }
    let hechos = run.done + run.failed;
    if hechos > 0 && !cancelar.load(Ordering::Relaxed) {
        emitir(JobProgress {
            step: JobStep::Place,
            done: hechos,
            total: hechos,
        });
    }
    Ok(())
}

/// Lugares con alguna foto visible, de más a menos fotos.
#[tauri::command]
pub fn lugares(estado: State<'_, OpenLibrary>) -> Result<Vec<PlaceCard>, String> {
    with_library(&estado, |lib| lib.places())
}

/// El lugar de una foto, si lo tiene (para Detalles).
#[tauri::command]
pub fn lugar_de_foto(id: i64, estado: State<'_, OpenLibrary>) -> Result<Option<Place>, String> {
    with_library(&estado, |lib| lib.photo_place(id))
}

/// Fotos pendientes y fallidas del paso `lugar`.
#[tauri::command]
pub fn estado_trabajos(estado: State<'_, OpenLibrary>) -> Result<JobStatus, String> {
    with_library(&estado, |lib| lib.job_status(JobStep::Place))
}

#[cfg(test)]
mod tests {
    use mnemos_core::View;
    use serde_json::json;

    use super::*;

    fn biblioteca_con_foto_en_oviedo(dir: &Path) -> PathBuf {
        let root = dir.join("Biblioteca");
        let lib = Library::create(&root).unwrap();
        lib.connection()
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, taken_at, imported_at,
                                     latitude, longitude)
                 VALUES ('Originales/a.jpg', 1, 0, 1700000000, 5, 43.3603, -5.8448)",
                [],
            )
            .unwrap();
        root
    }

    #[test]
    fn el_hilo_procesa_la_cola_y_pone_el_lugar() {
        let dir = tempfile::tempdir().unwrap();
        let root = biblioteca_con_foto_en_oviedo(dir.path());
        let mut eventos = Vec::new();
        ejecutar(&root, &AtomicBool::new(false), |p| eventos.push(p)).unwrap();

        let lib = Library::open(&root).unwrap();
        let place_id: Option<i64> = lib
            .connection()
            .query_row("SELECT place_id FROM photos", [], |r| r.get(0))
            .unwrap();
        assert!(place_id.is_some());
        let ultimo = eventos.last().unwrap();
        assert_eq!(ultimo.done, ultimo.total);
        assert_eq!(ultimo.done, 1);
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus::default()
        );
        assert_eq!(lib.places().unwrap().len(), 1);
        // Sin nada que hacer, no hay eventos.
        let mut otros = 0;
        ejecutar(&root, &AtomicBool::new(false), |_| otros += 1).unwrap();
        assert_eq!(otros, 0);
    }

    #[test]
    fn los_json_tienen_los_campos_de_la_interfaz() {
        let dir = tempfile::tempdir().unwrap();
        let root = biblioteca_con_foto_en_oviedo(dir.path());
        ejecutar(&root, &AtomicBool::new(false), |_| {}).unwrap();
        let lib = Library::open(&root).unwrap();
        let claves = |v: &serde_json::Value| {
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        let tarjeta = serde_json::to_value(&lib.places().unwrap()[0]).unwrap();
        assert_eq!(
            claves(&tarjeta),
            [
                "cover",
                "cover_duration_ms",
                "cover_edit_version",
                "photos",
                "place"
            ]
        );
        let lugar_json = &tarjeta["place"];
        assert_eq!(
            claves(lugar_json),
            [
                "country",
                "country_code",
                "id",
                "latitude",
                "longitude",
                "name",
                "region"
            ]
        );
        let id: i64 = lib
            .connection()
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        let lugar = serde_json::to_value(lib.photo_place(id).unwrap()).unwrap();
        assert_eq!(&lugar, lugar_json);
        assert_eq!(
            serde_json::to_value(lib.job_status(JobStep::Place).unwrap()).unwrap(),
            json!({"pending": 0, "failed": 0})
        );
        assert_eq!(
            serde_json::to_value(JobProgress {
                step: JobStep::Place,
                done: 1,
                total: 2
            })
            .unwrap(),
            json!({"step": "lugar", "done": 1, "total": 2})
        );
    }

    #[test]
    fn la_vista_lugar_llega_como_lugar() {
        let vista: View = serde_json::from_value(json!({"lugar": 7})).unwrap();
        assert_eq!(vista, View::Place(7));
    }

    #[test]
    fn cancelada_no_cierra_con_final() {
        let dir = tempfile::tempdir().unwrap();
        let root = biblioteca_con_foto_en_oviedo(dir.path());
        let mut eventos = Vec::new();
        ejecutar(&root, &AtomicBool::new(true), |p| eventos.push(p)).unwrap();
        // Solo el aviso inicial (0 de 1): nada de cierre con `done == total`.
        assert!(eventos.iter().all(|p| p.done < p.total));
        let lib = Library::open(&root).unwrap();
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 1);
    }
}
