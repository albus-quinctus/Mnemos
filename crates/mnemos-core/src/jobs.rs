//! Cola de trabajos pendientes por foto (spec 026).
//!
//! La tabla `photo_jobs` guarda una fila por foto y paso. Las fotos nuevas
//! entran solas (un disparador de SQLite) y la fila se borra cuando el paso
//! termina bien. Si falla cuenta un intento; a los [`MAX_ATTEMPTS`] queda
//! fallida y no se vuelve a tomar hasta [`Library::retry_failed_jobs`].
//!
//! [`run_jobs`] es el motor: toma tandas pequeñas, cada una en una sola
//! transacción, y se puede cortar (cancelación o disco desenchufado) sin
//! perder lo ya hecho ni repetirlo. Los trabajos solo leen los originales.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::error::Result;
use crate::library::{Library, ORIGINALS_DIR};
use crate::paths::RelPath;

/// Intentos que se dan a un trabajo antes de darlo por fallido.
pub const MAX_ATTEMPTS: u32 = 3;

/// Paso de la cola. Los pasos nuevos se añaden aquí.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum JobStep {
    /// Ciudad más cercana a las coordenadas de la foto.
    #[serde(rename = "lugar")]
    Place,
}

impl JobStep {
    /// Nombre guardado en `photo_jobs.step`.
    pub fn as_str(self) -> &'static str {
        match self {
            JobStep::Place => "lugar",
        }
    }
}

/// Trabajos de un paso, para enseñar el avance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct JobStatus {
    /// Pendientes, sin contar los fallidos.
    pub pending: u64,
    /// Fallidos tras [`MAX_ATTEMPTS`] intentos.
    pub failed: u64,
}

/// Por qué paró [`run_jobs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum JobStop {
    /// No queda nada que tomar en esta ejecución.
    Finished,
    /// Se pidió parar.
    Cancelled,
    /// Falta la carpeta de la biblioteca (disco desenchufado).
    LibraryMissing,
}

/// Resultado de una ejecución de [`run_jobs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct JobRun {
    /// Trabajos terminados bien en esta ejecución.
    pub done: u64,
    /// Trabajos que fallaron (y contaron un intento) en esta ejecución.
    pub failed: u64,
    pub stop: JobStop,
}

/// Avance de [`run_jobs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct JobProgress {
    pub step: JobStep,
    /// Trabajos ya procesados en esta ejecución (buenos y fallidos).
    pub done: u64,
    /// Procesados en esta ejecución más los que quedan por tomar. Crece si
    /// entran fotos nuevas mientras se trabaja.
    pub total: u64,
}

/// Trabajo tomado de la cola.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Job {
    pub photo_id: i64,
    pub rel_path: String,
}

/// Hasta `limit` trabajos no fallidos del paso con `photo_id` mayor que
/// `after`, por `photo_id`, con la ruta relativa de su foto.
#[allow(dead_code)] // Lo usa el paso 'lugar' (spec 026, tarea 4).
pub(crate) fn take_jobs(
    conn: &Connection,
    step: JobStep,
    after: i64,
    limit: usize,
) -> Result<Vec<Job>> {
    let mut stmt = conn.prepare_cached(
        "SELECT j.photo_id, p.rel_path
           FROM photo_jobs j JOIN photos p ON p.id = j.photo_id
          WHERE j.step = ?1 AND j.failed = 0 AND j.photo_id > ?2
          ORDER BY j.photo_id
          LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![step.as_str(), after, limit as i64], |r| {
        Ok(Job {
            photo_id: r.get(0)?,
            rel_path: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Quita el trabajo de la cola: terminó bien.
#[allow(dead_code)] // Lo usa el paso 'lugar' (spec 026, tarea 4).
pub(crate) fn complete_job(conn: &Connection, step: JobStep, photo_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM photo_jobs WHERE photo_id = ?1 AND step = ?2",
        params![photo_id, step.as_str()],
    )?;
    Ok(())
}

/// Cuenta un intento fallido y guarda el error. Al llegar a
/// [`MAX_ATTEMPTS`] el trabajo queda fallido.
#[allow(dead_code)] // Lo usa el paso 'lugar' (spec 026, tarea 4).
pub(crate) fn fail_job(conn: &Connection, step: JobStep, photo_id: i64, error: &str) -> Result<()> {
    conn.execute(
        "UPDATE photo_jobs
            SET attempts = attempts + 1,
                last_error = ?3,
                failed = (attempts + 1 >= ?4)
          WHERE photo_id = ?1 AND step = ?2",
        params![photo_id, step.as_str(), error, MAX_ATTEMPTS],
    )?;
    Ok(())
}

/// Trabajos no fallidos del paso con `photo_id` mayor que `after`.
fn count_pending(conn: &Connection, step: JobStep, after: i64) -> Result<u64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM photo_jobs WHERE step = ?1 AND failed = 0 AND photo_id > ?2",
        params![step.as_str(), after],
        |r| r.get(0),
    )?)
}

impl Library {
    /// Trabajos pendientes y fallidos de un paso.
    pub fn job_status(&self, step: JobStep) -> Result<JobStatus> {
        let (pending, failed) = self.conn.query_row(
            "SELECT coalesce(sum(failed = 0), 0), coalesce(sum(failed = 1), 0)
               FROM photo_jobs WHERE step = ?1",
            [step.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(JobStatus { pending, failed })
    }

    /// Vuelve a poner en la cola los trabajos fallidos del paso, con los
    /// intentos a cero. Devuelve cuántos eran.
    pub fn retry_failed_jobs(&self, step: JobStep) -> Result<u64> {
        let n = self.conn.execute(
            "UPDATE photo_jobs SET failed = 0, attempts = 0 WHERE step = ?1 AND failed = 1",
            [step.as_str()],
        )?;
        Ok(n as u64)
    }
}

/// `Originales/` existe y se puede listar. Si no, el disco no está.
fn library_present(root: &Path) -> bool {
    std::fs::read_dir(root.join(ORIGINALS_DIR)).is_ok()
}

/// Procesa la cola de un paso por tandas de `batch` trabajos.
///
/// `work` recibe la transacción de la tanda (donde debe escribir), el id de
/// la foto, su ruta relativa y la ruta absoluta del original, que solo puede
/// leer. Cada trabajo corre en un punto de guardado: si falla, lo que haya
/// escrito se deshace y cuenta un intento. Los buenos se quitan de la cola.
///
/// Cada trabajo se prueba una sola vez por ejecución: un fallo con intentos
/// por gastar se reintenta en la siguiente, no en la misma vuelta.
///
/// Antes de cada tanda, y antes de contar un fallo, se mira que `Originales/`
/// siga ahí. Si falta se para con [`JobStop::LibraryMissing`] y **se deshace
/// la tanda entera**: un fallo puede deberse al disco y no a la foto, y un
/// «bien» a medias de una tanda cortada no merece más confianza que repetirlo
/// (los trabajos pueden repetirse sin daño). Las tandas anteriores ya están
/// guardadas. Nada cuenta intentos en ese caso.
///
/// Se para con [`JobStop::Cancelled`] cuando `cancel` es true; se mira antes
/// de cada trabajo y lo ya hecho en la tanda se guarda.
#[allow(dead_code)] // Lo usa el paso 'lugar' (spec 026, tarea 4).
pub(crate) fn run_jobs<W, P>(
    lib: &mut Library,
    step: JobStep,
    batch: usize,
    cancel: &AtomicBool,
    mut work: W,
    mut progress: P,
) -> Result<JobRun>
where
    W: FnMut(&Connection, i64, &str, &Path) -> Result<()>,
    P: FnMut(JobProgress),
{
    let batch = batch.max(1);
    let root = lib.root.clone();
    let mut run = JobRun {
        done: 0,
        failed: 0,
        stop: JobStop::Finished,
    };
    // Último `photo_id` tomado: cada trabajo se prueba una vez por ejecución.
    let mut after = 0;
    let mut total = count_pending(&lib.conn, step, after)?;
    progress(JobProgress {
        step,
        done: 0,
        total,
    });
    loop {
        if cancel.load(Ordering::Relaxed) {
            run.stop = JobStop::Cancelled;
            return Ok(run);
        }
        if !library_present(&root) {
            run.stop = JobStop::LibraryMissing;
            return Ok(run);
        }
        let jobs = take_jobs(&lib.conn, step, after, batch)?;
        let Some(last) = jobs.last() else {
            return Ok(run);
        };
        after = last.photo_id;

        let mut tx = lib.conn.transaction()?;
        let (mut done, mut failed) = (0, 0);
        let mut stop = None;
        for job in &jobs {
            if cancel.load(Ordering::Relaxed) {
                stop = Some(JobStop::Cancelled);
                break;
            }
            let mut sp = tx.savepoint()?;
            let result = match RelPath::new(&job.rel_path) {
                Ok(rel) => work(&sp, job.photo_id, &job.rel_path, &rel.to_path(&root)),
                Err(e) => Err(e),
            };
            match result {
                Ok(()) => {
                    complete_job(&sp, step, job.photo_id)?;
                    sp.commit()?;
                    done += 1;
                }
                Err(e) => {
                    // Se deshace lo que el trabajo escribiera a medias.
                    sp.rollback()?;
                    drop(sp);
                    if !library_present(&root) {
                        stop = Some(JobStop::LibraryMissing);
                        break;
                    }
                    fail_job(&tx, step, job.photo_id, &e.to_string())?;
                    failed += 1;
                }
            }
        }
        if stop == Some(JobStop::LibraryMissing) {
            // Se descarta la tanda entera (ver la documentación).
            tx.rollback()?;
            run.stop = JobStop::LibraryMissing;
            return Ok(run);
        }
        tx.commit()?;
        run.done += done;
        run.failed += failed;
        let processed = run.done + run.failed;
        total = processed + count_pending(&lib.conn, step, after)?;
        progress(JobProgress {
            step,
            done: processed,
            total,
        });
        if let Some(stop) = stop {
            run.stop = stop;
            return Ok(run);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::fs;

    /// Biblioteca con `n` fotos (a1.jpg ...) cuyos originales existen.
    fn biblioteca(n: usize) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for i in 1..=n {
            let rel = format!("{ORIGINALS_DIR}/a{i}.jpg");
            fs::write(dir.path().join(&rel), b"x").unwrap();
            lib.conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                     VALUES (?1, 1, 1, 1)",
                    [rel],
                )
                .unwrap();
        }
        (dir, lib)
    }

    fn nunca() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn intentos(lib: &Library, id: i64) -> (i64, bool, Option<String>) {
        lib.conn
            .query_row(
                "SELECT attempts, failed, last_error FROM photo_jobs WHERE photo_id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
    }

    fn ok(_: &Connection, _: i64, _: &str, _: &Path) -> Result<()> {
        Ok(())
    }

    fn sin_aviso(_: JobProgress) {}

    #[test]
    fn termina_todo_y_vacia_la_cola() {
        let (dir, mut lib) = biblioteca(7);
        let vistos = RefCell::new(Vec::new());
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            3,
            &nunca(),
            |conn, id, rel, abs| {
                assert!(rel.starts_with("Originales/"));
                assert_eq!(abs, dir.path().join(rel));
                conn.execute(
                    "UPDATE photos SET description = 'hecho' WHERE id = ?1",
                    [id],
                )?;
                vistos.borrow_mut().push(id);
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!(
            run,
            JobRun {
                done: 7,
                failed: 0,
                stop: JobStop::Finished
            }
        );
        assert_eq!(*vistos.borrow(), (1..=7).collect::<Vec<i64>>());
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus::default()
        );
        let hechas: i64 = lib
            .conn
            .query_row(
                "SELECT count(*) FROM photos WHERE description = 'hecho'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hechas, 7);
    }

    #[test]
    fn un_fallo_cuenta_intentos_y_a_los_tres_queda_fallido() {
        let (_dir, mut lib) = biblioteca(3);
        let mala = |conn: &Connection, id: i64, _: &str, _: &Path| -> Result<()> {
            // Escribe y falla: lo escrito se tiene que deshacer.
            conn.execute(
                "UPDATE photos SET description = 'a medias' WHERE id = ?1",
                [id],
            )?;
            if id == 2 {
                return Err(crate::error::Error::InvalidRelPath("ilegible".into()));
            }
            Ok(())
        };
        for vuelta in 1..=MAX_ATTEMPTS {
            let run = run_jobs(&mut lib, JobStep::Place, 10, &nunca(), mala, sin_aviso).unwrap();
            assert_eq!(run.stop, JobStop::Finished);
            assert_eq!(run.failed, 1, "vuelta {vuelta}");
            // Solo la primera vuelta termina las buenas.
            assert_eq!(run.done, if vuelta == 1 { 2 } else { 0 });
            let (n, fallido, error) = intentos(&lib, 2);
            assert_eq!(n, i64::from(vuelta));
            assert_eq!(fallido, vuelta == MAX_ATTEMPTS);
            assert!(error.unwrap().contains("ilegible"));
        }
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus {
                pending: 0,
                failed: 1
            }
        );
        let sin_escribir: i64 = lib
            .conn
            .query_row(
                "SELECT count(*) FROM photos WHERE id = 2 AND description IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sin_escribir, 1);
        // Ya no se vuelve a tomar.
        let tomadas = Cell::new(0);
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            10,
            &nunca(),
            |_, _, _, _| {
                tomadas.set(tomadas.get() + 1);
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!((run.done, run.failed, tomadas.get()), (0, 0, 0));
    }

    #[test]
    fn un_fallo_no_se_reintenta_en_la_misma_ejecucion() {
        let (_dir, mut lib) = biblioteca(2);
        let veces = Cell::new(0);
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            1,
            &nunca(),
            |_, id, _, _| {
                if id == 1 {
                    veces.set(veces.get() + 1);
                    return Err(crate::error::Error::InvalidRelPath("x".into()));
                }
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!((run.done, run.failed, veces.get()), (1, 1, 1));
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 1);
    }

    #[test]
    fn cancelar_a_mitad_deja_el_resto_y_otra_ejecucion_sigue_sin_repetir() {
        let (_dir, mut lib) = biblioteca(6);
        let cancel = AtomicBool::new(false);
        let primeros = RefCell::new(Vec::new());
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            4,
            &cancel,
            |_, id, _, _| {
                primeros.borrow_mut().push(id);
                if id == 2 {
                    cancel.store(true, Ordering::Relaxed);
                }
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!(run.stop, JobStop::Cancelled);
        assert_eq!(run.done, 2);
        assert_eq!(*primeros.borrow(), [1, 2]);
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 4);

        let segundos = RefCell::new(Vec::new());
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            4,
            &nunca(),
            |_, id, _, _| {
                segundos.borrow_mut().push(id);
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!((run.done, run.stop), (4, JobStop::Finished));
        assert_eq!(*segundos.borrow(), [3, 4, 5, 6]);
    }

    #[test]
    fn cancelar_antes_de_empezar_no_toma_nada() {
        let (_dir, mut lib) = biblioteca(2);
        let cancel = AtomicBool::new(true);
        let run = run_jobs(&mut lib, JobStep::Place, 5, &cancel, ok, sin_aviso).unwrap();
        assert_eq!((run.done, run.stop), (0, JobStop::Cancelled));
        assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 2);
    }

    #[test]
    fn si_falta_la_biblioteca_para_sin_contar_intentos() {
        let (dir, mut lib) = biblioteca(6);
        let originales = dir.path().join(ORIGINALS_DIR);
        let oculta = dir.path().join("Originales.fuera");
        // Se desenchufa en mitad de la segunda tanda: el trabajo 5 falla
        // porque el disco ya no está.
        let run = run_jobs(
            &mut lib,
            JobStep::Place,
            3,
            &nunca(),
            |conn, id, _, _| {
                conn.execute(
                    "UPDATE photos SET description = 'hecho' WHERE id = ?1",
                    [id],
                )?;
                if id == 5 {
                    fs::rename(&originales, &oculta).unwrap();
                    return Err(crate::error::Error::InvalidRelPath("sin disco".into()));
                }
                Ok(())
            },
            sin_aviso,
        )
        .unwrap();
        assert_eq!(run.stop, JobStop::LibraryMissing);
        // La primera tanda quedó guardada; la cortada se deshizo entera.
        assert_eq!((run.done, run.failed), (3, 0));
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus {
                pending: 3,
                failed: 0
            }
        );
        for id in 4..=6 {
            assert_eq!(intentos(&lib, id), (0, false, None));
        }
        let hechas: i64 = lib
            .conn
            .query_row(
                "SELECT count(*) FROM photos WHERE description = 'hecho'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hechas, 3);

        // Sin disco ni siquiera empieza.
        let run = run_jobs(&mut lib, JobStep::Place, 3, &nunca(), ok, sin_aviso).unwrap();
        assert_eq!(
            (run.done, run.failed, run.stop),
            (0, 0, JobStop::LibraryMissing)
        );

        // Con el disco otra vez sigue donde se quedó.
        fs::rename(&oculta, dir.path().join(ORIGINALS_DIR)).unwrap();
        let run = run_jobs(&mut lib, JobStep::Place, 3, &nunca(), ok, sin_aviso).unwrap();
        assert_eq!((run.done, run.stop), (3, JobStop::Finished));
    }

    #[test]
    fn el_progreso_es_coherente() {
        let (_dir, mut lib) = biblioteca(5);
        let avisos = RefCell::new(Vec::new());
        run_jobs(
            &mut lib,
            JobStep::Place,
            2,
            &nunca(),
            |_, id, _, _| {
                if id == 3 {
                    return Err(crate::error::Error::InvalidRelPath("x".into()));
                }
                Ok(())
            },
            |p| avisos.borrow_mut().push(p),
        )
        .unwrap();
        let avisos = avisos.into_inner();
        let pares: Vec<(u64, u64)> = avisos.iter().map(|p| (p.done, p.total)).collect();
        assert_eq!(pares, [(0, 5), (2, 5), (4, 5), (5, 5)]);
        assert!(avisos.iter().all(|p| p.step == JobStep::Place));
    }

    #[test]
    fn una_foto_nueva_durante_la_ejecucion_amplia_el_total() {
        let (dir, mut lib) = biblioteca(2);
        let avisos = RefCell::new(Vec::new());
        let anadida = Cell::new(false);
        run_jobs(
            &mut lib,
            JobStep::Place,
            1,
            &nunca(),
            |conn, _, _, _| {
                if !anadida.replace(true) {
                    conn.execute(
                        "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                         VALUES ('Originales/nueva.jpg', 1, 1, 1)",
                        [],
                    )?;
                    fs::write(dir.path().join("Originales/nueva.jpg"), b"x").unwrap();
                }
                Ok(())
            },
            |p| avisos.borrow_mut().push((p.done, p.total)),
        )
        .unwrap();
        assert_eq!(*avisos.borrow(), [(0, 2), (1, 3), (2, 3), (3, 3)]);
    }

    #[test]
    fn reintentar_fallidos_los_devuelve_a_la_cola() {
        let (_dir, mut lib) = biblioteca(2);
        lib.conn
            .execute(
                "UPDATE photo_jobs SET failed = 1, attempts = 3, last_error = 'x'
                  WHERE photo_id = 2",
                [],
            )
            .unwrap();
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus {
                pending: 1,
                failed: 1
            }
        );
        assert_eq!(lib.retry_failed_jobs(JobStep::Place).unwrap(), 1);
        assert_eq!(
            lib.job_status(JobStep::Place).unwrap(),
            JobStatus {
                pending: 2,
                failed: 0
            }
        );
        assert_eq!(intentos(&lib, 2).0, 0);
        let run = run_jobs(&mut lib, JobStep::Place, 5, &nunca(), ok, sin_aviso).unwrap();
        assert_eq!(run.done, 2);
    }

    #[test]
    fn solo_toma_trabajos_de_su_paso_y_por_orden() {
        let (_dir, lib) = biblioteca(3);
        lib.conn
            .execute(
                "INSERT INTO photo_jobs (photo_id, step, queued_at) VALUES (1, 'otro', 1)",
                [],
            )
            .unwrap();
        let tanda = take_jobs(&lib.conn, JobStep::Place, 0, 2).unwrap();
        assert_eq!(
            tanda,
            [
                Job {
                    photo_id: 1,
                    rel_path: "Originales/a1.jpg".into()
                },
                Job {
                    photo_id: 2,
                    rel_path: "Originales/a2.jpg".into()
                }
            ]
        );
        assert_eq!(take_jobs(&lib.conn, JobStep::Place, 2, 5).unwrap().len(), 1);
    }
}
