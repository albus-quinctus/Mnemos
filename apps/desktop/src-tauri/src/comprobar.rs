//! Comandos de «Comprobar biblioteca» (spec 022).
//!
//! La comprobación lee todos los originales, así que va en segundo plano con
//! una conexión propia y avisa con eventos `comprobacion`. Solo puede haber
//! una a la vez y sigue aunque se cierre Ajustes: al volver, la interfaz pide
//! el estado y ve el progreso. Nunca borra, mueve ni repara nada.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mnemos_core::{Library, VerifyOptions, VerifyOverview, VerifyProgress};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{OpenLibrary, lock, with_library};

/// Se avisa del avance como mucho a este ritmo.
const INTERVALO: Duration = Duration::from_millis(250);

/// La comprobación en marcha, si la hay: la señal para pararla y lo último
/// que se avisó.
#[derive(Default)]
pub struct Comprobacion(Mutex<Option<Marcha>>);

struct Marcha {
    cancelar: Arc<AtomicBool>,
    ultimo: EventoComprobacion,
}

/// Lo que dejó la última vuelta guardada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resumen {
    /// Segundos Unix.
    pub inicio: i64,
    /// `None` si la vuelta quedó a medias.
    pub fin: Option<i64>,
    pub total: u64,
    pub comprobadas: u64,
    pub danadas: u64,
    pub faltan: u64,
    /// Rutas relativas de lo que hay en `Originales/` y no está en la base.
    pub sobran: Vec<String>,
}

impl From<VerifyOverview> for Resumen {
    fn from(o: VerifyOverview) -> Self {
        Resumen {
            inicio: o.round.started_at,
            fin: o.round.finished_at,
            total: o.total,
            comprobadas: o.checked,
            danadas: o.damaged,
            faltan: o.missing,
            sobran: o.extra.iter().map(|r| r.as_str().to_owned()).collect(),
        }
    }
}

/// Lo que recibe la interfaz. `estado`: `en_curso`, `terminada`, `cancelada`
/// o `fallida`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoComprobacion {
    pub estado: &'static str,
    pub comprobadas: u64,
    pub total: u64,
    pub bytes_leidos: u64,
    pub bytes_total: u64,
    pub segundos_restantes: Option<u64>,
    /// Con `terminada` y `cancelada`: cómo queda la última vuelta.
    pub resumen: Option<Resumen>,
    /// Con `terminada`: fotos que faltaban y se han reubicado porque estaban
    /// en otra ruta (decisión 012).
    pub reubicadas: u64,
    pub mensaje: Option<String>,
}

impl EventoComprobacion {
    fn en_curso(p: &VerifyProgress) -> Self {
        EventoComprobacion {
            estado: "en_curso",
            comprobadas: p.checked,
            total: p.total,
            bytes_leidos: p.bytes_read,
            bytes_total: p.bytes_total,
            segundos_restantes: p.eta.map(|d| d.as_secs()),
            resumen: None,
            reubicadas: 0,
            mensaje: None,
        }
    }

    fn final_(
        estado: &'static str,
        anterior: &EventoComprobacion,
        resumen: Option<Resumen>,
        reubicadas: u64,
        mensaje: Option<String>,
    ) -> Self {
        EventoComprobacion {
            estado,
            segundos_restantes: None,
            resumen,
            reubicadas,
            mensaje,
            ..anterior.clone()
        }
    }
}

#[derive(Debug, Serialize)]
pub struct EstadoComprobacion {
    /// Lo último que avisó la comprobación en marcha.
    pub en_curso: Option<EventoComprobacion>,
    /// La última vuelta guardada, terminada o a medias.
    pub ultima: Option<Resumen>,
    /// Carpeta de la biblioteca, para que «Importar» abra `Originales/`.
    pub raiz: String,
}

/// Qué pasa con la comprobación y con la última vuelta, para pintar Ajustes.
#[tauri::command]
pub fn comprobacion_estado(
    estado: State<'_, OpenLibrary>,
    comprobacion: State<'_, Comprobacion>,
) -> Result<EstadoComprobacion, String> {
    let en_curso = lock(&comprobacion.0).as_ref().map(|m| m.ultimo.clone());
    let (ultima, raiz) = with_library(&estado, |lib| {
        Ok((lib.verify_overview()?, lib.root().display().to_string()))
    })?;
    Ok(EstadoComprobacion {
        en_curso,
        ultima: ultima.map(Resumen::from),
        raiz,
    })
}

/// Empieza a comprobar. Sin `reiniciar` continúa la vuelta a medias, si la hay.
#[tauri::command]
pub fn comprobar(
    reiniciar: bool,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    comprobacion: State<'_, Comprobacion>,
) -> Result<(), String> {
    let root = with_library(&estado, |lib| Ok(lib.root().to_path_buf()))?;
    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let mut marcha = lock(&comprobacion.0);
        if marcha.is_some() {
            return Err("ya hay una comprobación en marcha".to_owned());
        }
        *marcha = Some(Marcha {
            cancelar: Arc::clone(&cancelar),
            ultimo: EventoComprobacion::en_curso(&VerifyProgress {
                checked: 0,
                total: 0,
                bytes_read: 0,
                bytes_total: 0,
                eta: None,
            }),
        });
    }
    let emisor = app.clone();
    std::thread::spawn(move || {
        let resultado = Library::open(&root).and_then(|mut lib| {
            let mut ultimo_aviso: Option<Instant> = None;
            let informe = lib.verify(VerifyOptions { restart: reiniciar }, &cancelar, |p| {
                let evento = EventoComprobacion::en_curso(p);
                if let Some(m) = lock(&emisor.state::<Comprobacion>().0).as_mut() {
                    m.ultimo = evento.clone();
                }
                if ultimo_aviso.is_some_and(|t| t.elapsed() < INTERVALO) {
                    return;
                }
                ultimo_aviso = Some(Instant::now());
                let _ = emisor.emit("comprobacion", evento);
            })?;
            let reubicadas = informe.relocated.len() as u64;
            Ok((informe.cancelled, reubicadas, lib.verify_overview()?))
        });
        let anterior = lock(&emisor.state::<Comprobacion>().0)
            .as_ref()
            .map(|m| m.ultimo.clone())
            .unwrap_or_else(|| {
                EventoComprobacion::en_curso(&VerifyProgress {
                    checked: 0,
                    total: 0,
                    bytes_read: 0,
                    bytes_total: 0,
                    eta: None,
                })
            });
        let evento = match resultado {
            Ok((cancelada, reubicadas, resumen)) => EventoComprobacion::final_(
                if cancelada { "cancelada" } else { "terminada" },
                &anterior,
                resumen.map(Resumen::from),
                reubicadas,
                None,
            ),
            Err(e) => {
                EventoComprobacion::final_("fallida", &anterior, None, 0, Some(e.to_string()))
            }
        };
        // Se libera antes de avisar, para poder empezar otra al recibirlo.
        lock(&emisor.state::<Comprobacion>().0).take();
        let _ = emisor.emit("comprobacion", evento);
    });
    Ok(())
}

/// Pide parar la comprobación en marcha. Lo hecho queda guardado.
#[tauri::command]
pub fn cancelar_comprobacion(comprobacion: State<'_, Comprobacion>) {
    if let Some(m) = lock(&comprobacion.0).as_ref() {
        m.cancelar.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_evento_final_conserva_los_contadores() {
        let p = VerifyProgress {
            checked: 612,
            total: 1547,
            bytes_read: 8,
            bytes_total: 21,
            eta: Some(Duration::from_secs(360)),
        };
        let en_curso = EventoComprobacion::en_curso(&p);
        assert_eq!(en_curso.segundos_restantes, Some(360));
        let fin = EventoComprobacion::final_("cancelada", &en_curso, None, 0, None);
        assert_eq!(
            (fin.estado, fin.comprobadas, fin.total),
            ("cancelada", 612, 1547)
        );
        assert_eq!(fin.segundos_restantes, None);
    }
}
