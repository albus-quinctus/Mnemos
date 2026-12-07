//! Comandos de la pestaña «Parecidas» de Duplicados (spec 027).
//!
//! El cálculo de las huellas perceptuales lee todas las miniaturas, así que va
//! en segundo plano con una conexión propia y avisa con eventos `parecidas`,
//! como «Comprobar biblioteca». Solo hay uno a la vez y sigue aunque se cambie
//! de vista. Nada de esto borra, mueve ni apila fotos: la Papelera y las pilas
//! usan sus propios comandos.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mnemos_core::similar::DEFAULT_MAX_DISTANCE;
use mnemos_core::{Library, PerceptualProgress, SimilarCursor, SimilarPage, SimilarUndo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{OpenLibrary, lock, with_library, with_library_mut};

/// Se avisa del avance como mucho a este ritmo.
const INTERVALO: Duration = Duration::from_millis(250);

/// El cálculo en marcha, si lo hay: la señal para pararlo y lo último que se
/// avisó.
#[derive(Default)]
pub struct Parecidas(Mutex<Option<Marcha>>);

struct Marcha {
    cancelar: Arc<AtomicBool>,
    ultimo: EventoParecidas,
}

/// Lo que recibe la interfaz. `estado`: `en_curso`, `terminada`, `cancelada`
/// o `error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoParecidas {
    pub estado: &'static str,
    pub hechas: u64,
    pub total: u64,
    pub mensaje: Option<String>,
}

impl EventoParecidas {
    fn en_curso(p: &PerceptualProgress) -> Self {
        EventoParecidas {
            estado: "en_curso",
            hechas: p.done,
            total: p.total,
            mensaje: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct EstadoParecidas {
    pub total: u64,
    pub calculadas: u64,
    pub planas: u64,
    pub fallidas: u64,
    pub pendientes: u64,
    pub esperan_miniatura: u64,
    /// Lo último que avisó el cálculo en marcha.
    pub en_curso: Option<EventoParecidas>,
}

/// Cómo va el cálculo de las huellas, para pintar la pestaña.
#[tauri::command]
pub fn parecidas_estado(
    estado: State<'_, OpenLibrary>,
    parecidas: State<'_, Parecidas>,
) -> Result<EstadoParecidas, String> {
    let en_curso = lock(&parecidas.0).as_ref().map(|m| m.ultimo.clone());
    let s = with_library(&estado, Library::perceptual_status)?;
    Ok(EstadoParecidas {
        total: s.total,
        calculadas: s.hashed,
        planas: s.flat,
        fallidas: s.failed,
        pendientes: s.pending,
        esperan_miniatura: s.waiting_thumbnails,
        en_curso,
    })
}

/// Empieza a calcular las huellas que faltan. Si ya hay un cálculo en marcha
/// no hace nada: la interfaz sigue sus eventos.
#[tauri::command]
pub fn parecidas_calcular(
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    parecidas: State<'_, Parecidas>,
) -> Result<(), String> {
    let root = with_library(&estado, |lib| Ok(lib.root().to_path_buf()))?;
    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let mut marcha = lock(&parecidas.0);
        if marcha.is_some() {
            return Ok(());
        }
        *marcha = Some(Marcha {
            cancelar: Arc::clone(&cancelar),
            ultimo: EventoParecidas::en_curso(&PerceptualProgress::default()),
        });
    }
    let emisor = app.clone();
    std::thread::spawn(move || {
        let resultado = Library::open(&root).and_then(|lib| {
            let mut ultimo_aviso: Option<Instant> = None;
            lib.compute_perceptual_hashes(&cancelar, |p| {
                let evento = EventoParecidas::en_curso(p);
                if let Some(m) = lock(&emisor.state::<Parecidas>().0).as_mut() {
                    m.ultimo = evento.clone();
                }
                if ultimo_aviso.is_some_and(|t| t.elapsed() < INTERVALO) {
                    return;
                }
                ultimo_aviso = Some(Instant::now());
                let _ = emisor.emit("parecidas", evento);
            })
        });
        let anterior = lock(&emisor.state::<Parecidas>().0)
            .as_ref()
            .map(|m| m.ultimo.clone())
            .unwrap_or_else(|| EventoParecidas::en_curso(&PerceptualProgress::default()));
        let evento = final_(resultado.map(|r| r.cancelled), &anterior);
        // Se libera antes de avisar, para poder empezar otro al recibirlo.
        lock(&emisor.state::<Parecidas>().0).take();
        let _ = emisor.emit("parecidas", evento);
    });
    Ok(())
}

/// El evento con que acaba un cálculo, con los contadores del último aviso.
fn final_(resultado: mnemos_core::Result<bool>, anterior: &EventoParecidas) -> EventoParecidas {
    let (estado, mensaje) = match resultado {
        Ok(true) => ("cancelada", None),
        Ok(false) => ("terminada", None),
        Err(e) => ("error", Some(e.to_string())),
    };
    EventoParecidas {
        estado,
        mensaje,
        ..anterior.clone()
    }
}

/// Pide parar el cálculo en marcha. Lo hecho queda guardado.
#[tauri::command]
pub fn parecidas_cancelar(parecidas: State<'_, Parecidas>) {
    if let Some(m) = lock(&parecidas.0).as_ref() {
        m.cancelar.store(true, Ordering::Relaxed);
    }
}

/// Página de grupos de parecidas, a partir de `despues` o desde el más
/// reciente, con el resumen de todos.
#[tauri::command]
pub fn parecidas_grupos(
    despues: Option<SimilarCursor>,
    limite: u32,
    estado: State<'_, OpenLibrary>,
) -> Result<SimilarPage, String> {
    with_library(&estado, |lib| {
        lib.similar_groups(despues.as_ref(), limite, DEFAULT_MAX_DISTANCE)
    })
}

/// «No son parecidas»: las fotos `marcadas` salen del grupo; sin marcadas,
/// el grupo entero desaparece. Devuelve lo necesario para deshacer.
#[tauri::command]
pub fn parecidas_descartar(
    marcadas: Vec<i64>,
    grupo: Vec<i64>,
    estado: State<'_, OpenLibrary>,
) -> Result<SimilarUndo, String> {
    with_library_mut(&estado, |lib| lib.dismiss_similar(&marcadas, &grupo))
}

/// Deshace un «No son parecidas».
#[tauri::command]
pub fn parecidas_restaurar(
    deshacer: SimilarUndo,
    estado: State<'_, OpenLibrary>,
) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.restore_similar(&deshacer))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_evento_final_conserva_los_contadores() {
        let en_curso = EventoParecidas::en_curso(&PerceptualProgress {
            done: 40,
            total: 100,
        });
        let fin = final_(Ok(true), &en_curso);
        assert_eq!((fin.estado, fin.hechas, fin.total), ("cancelada", 40, 100));
        assert_eq!(final_(Ok(false), &en_curso).estado, "terminada");
        let error = final_(Err(mnemos_core::Error::PhotoNotFound(1)), &en_curso);
        assert_eq!(error.estado, "error");
        assert!(error.mensaje.is_some());
    }
}
