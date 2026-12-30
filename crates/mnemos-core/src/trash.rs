//! Papelera (spec 015).
//!
//! Enviar una foto a la Papelera solo pone la fecha en `photos.trashed_at`:
//! el archivo sigue en su sitio. Las vistas, la búsqueda y los duplicados
//! dejan fuera esas fotos.
//!
//! Enviar y restaurar funcionan como archivar (spec 006): una transacción
//! para toda la selección y, de vuelta, los ids que cambiaron de verdad para
//! poder deshacer.
//!
//! **Excepción a la regla 1 de `CLAUDE.md`:** este es el único módulo que
//! borra originales, siempre con [`delete_original`] y solo para fotos que
//! ya están en la Papelera. Lo llaman «Eliminar para siempre» y el vaciado.
//! La prueba `tests/solo_la_papelera_borra.rs` falla si otro código del
//! núcleo empieza a borrar archivos.

use std::fs;
use std::io;
use std::path::Path;

use rusqlite::OptionalExtension;
use serde::Serialize;

use crate::edits::recipe_rel_path;
use crate::error::{Error, Result};
use crate::files::unix_secs;
use crate::library::{Library, ORIGINALS_DIR};
use crate::organize::{Movidas, Movimiento};
use crate::paths::RelPath;
use crate::stacks::{Alcance, refresh, resolver_con_movimiento_en};
use crate::thumbnails::thumbnail_rel_path;

/// Días que pasa una foto en la Papelera antes de eliminarse para siempre.
pub const TRASH_DAYS: i64 = 30;

/// Si la fecha del equipo va más de estos días por delante de la última vez
/// que se abrió la biblioteca, el vaciado automático pregunta antes.
pub const CLOCK_AHEAD_DAYS: i64 = 60;

const DAY: i64 = 86_400;

/// Clave de `library_meta` con la última apertura (segundos Unix, UTC).
const LAST_OPEN: &str = "ultima_apertura";

/// Resultado del vaciado automático de la Papelera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum AutoEmpty {
    /// Se eliminaron (o se intentaron eliminar) las fotos caducadas.
    Emptied(DeleteReport),
    /// La fecha del equipo parece adelantada: no se ha borrado nada. Hay
    /// que preguntar y, si el usuario acepta, volver a llamar con
    /// `trust_clock`.
    ClockAhead { expired: u64, last_open: i64 },
}

/// Resultado de eliminar fotos para siempre.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteReport {
    /// Fotos eliminadas: su archivo ya no está y su fila tampoco.
    pub deleted: Vec<i64>,
    /// Fotos que no se pudieron eliminar y siguen en la Papelera.
    pub failed: Vec<DeleteFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteFailure {
    pub id: i64,
    pub rel_path: String,
    /// Por qué no, en una frase para el aviso.
    pub reason: String,
}

/// Una foto de la Papelera, para listarla.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrashEntry {
    pub id: i64,
    pub rel_path: String,
    /// Cuándo se envió (segundos Unix, UTC).
    pub trashed_at: i64,
    /// Día en que se eliminará, en hora local: `"2026-12-12"`.
    pub deletes_on: String,
}

/// Lo que la base de datos sabe del archivo de una foto de la Papelera.
struct Trashed {
    id: i64,
    rel_path: String,
    size: i64,
    modified: i64,
    hash: Option<String>,
}

/// Qué pasó con el archivo.
#[derive(Debug, PartialEq, Eq)]
enum Removed {
    Deleted,
    /// Ya no estaba: la foto era una desaparecida.
    AlreadyGone,
}

impl Library {
    /// Envía a la Papelera las fotos `ids`. No toca los archivos: solo guarda
    /// la fecha de envío. Una foto que ya estaba conserva su fecha. Los ids
    /// que no existen se ignoran. Se lleva las pilas enteras.
    pub fn send_to_trash(&mut self, ids: &[i64]) -> Result<Vec<i64>> {
        Ok(self.send_to_trash_in(ids, Alcance::Pila)?.changed)
    }

    /// Como [`Library::send_to_trash`], con el [`Alcance`] a elegir. Con
    /// `Foto`, cada foto que se envía sale de su pila (salvo que la selección
    /// cubra la pila entera, que se mueve intacta).
    pub fn send_to_trash_in(&mut self, ids: &[i64], alcance: Alcance) -> Result<Movidas> {
        self.mover(ids, alcance, Movimiento::Papelera)
    }

    /// Saca de la Papelera las fotos `ids`. Vuelven con su favorito, su
    /// archivo y su edición, que no se tocaron al enviarlas. Saca las pilas
    /// enteras.
    pub fn restore_from_trash(&mut self, ids: &[i64]) -> Result<Vec<i64>> {
        Ok(self.restore_from_trash_in(ids, Alcance::Pila)?.changed)
    }

    /// Como [`Library::restore_from_trash`], con el [`Alcance`] a elegir. Con
    /// `Foto`, cada foto que vuelve sale de su pila y vuelve suelta (salvo
    /// que la selección cubra la pila entera).
    pub fn restore_from_trash_in(&mut self, ids: &[i64], alcance: Alcance) -> Result<Movidas> {
        self.mover(ids, alcance, Movimiento::Restaurar)
    }

    /// Elimina para siempre las fotos `ids` que estén en la Papelera: borra
    /// su archivo y su fila. Las que no están en la Papelera y los ids que no
    /// existen se ignoran. `progress` recibe cuántas van y cuántas son.
    ///
    /// Una foto cuyo archivo cambió fuera de la app (otro tamaño u otra
    /// fecha), o que no se puede borrar, se queda en la Papelera y sale en
    /// `failed`. Si el disco deja de estar a mitad, para con un error: lo ya
    /// eliminado queda eliminado y el resto sigue en la Papelera.
    ///
    /// Actúa sobre las pilas enteras, pero solo borra las fotos que están en
    /// la Papelera: un miembro de la pila que no esté en ella se queda como
    /// está.
    pub fn delete_permanently(
        &mut self,
        ids: &[i64],
        progress: impl FnMut(usize, usize),
    ) -> Result<DeleteReport> {
        self.delete_permanently_in(ids, Alcance::Pila, progress)
    }

    /// Como [`Library::delete_permanently`], con el [`Alcance`] a elegir.
    pub fn delete_permanently_in(
        &mut self,
        ids: &[i64],
        alcance: Alcance,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<DeleteReport> {
        self.check_disk()?;
        // El vídeo de una Live Photo se elimina con su foto (spec 025).
        let ids = resolver_con_movimiento_en(&self.conn, ids, alcance)?;
        let photos = self.trashed_photos(&ids)?;
        let total = photos.len();
        let mut report = DeleteReport::default();
        for (done, photo) in photos.into_iter().enumerate() {
            progress(done, total);
            match delete_original(&self.root, &photo.rel_path, photo.size, photo.modified) {
                Ok(Removed::Deleted) => {}
                // Antes de dar por desaparecida la foto, se comprueba que el
                // disco sigue ahí.
                Ok(Removed::AlreadyGone) => self.check_disk()?,
                Err(err) => {
                    // ¿Se ha desconectado el disco? Entonces no se sigue.
                    self.check_disk()?;
                    report.failed.push(DeleteFailure {
                        id: photo.id,
                        rel_path: photo.rel_path,
                        reason: err.to_string(),
                    });
                    continue;
                }
            }
            self.forget_photo(&photo)?;
            report.deleted.push(photo.id);
        }
        progress(total, total);
        Ok(report)
    }

    /// Vaciado automático (spec 015): elimina para siempre las fotos que
    /// llevan [`TRASH_DAYS`] días o más en la Papelera a fecha de `now`
    /// (segundos Unix) y guarda `now` como última apertura.
    ///
    /// Si `now` va más de [`CLOCK_AHEAD_DAYS`] días por delante de la última
    /// apertura y hay algo que eliminar, no borra nada ni guarda la fecha:
    /// devuelve [`AutoEmpty::ClockAhead`] para que la app pregunte. Con
    /// `trust_clock` (el usuario ha dicho que sí) se salta esa comprobación.
    pub fn empty_expired_trash(
        &mut self,
        now: i64,
        trust_clock: bool,
        progress: impl FnMut(usize, usize),
    ) -> Result<AutoEmpty> {
        let expired = self.expired_trash(now)?;
        let last_open = self.last_open()?;
        if let Some(last_open) = last_open
            && !trust_clock
            && !expired.is_empty()
            && now - last_open > CLOCK_AHEAD_DAYS * DAY
        {
            return Ok(AutoEmpty::ClockAhead {
                expired: expired.len() as u64,
                last_open,
            });
        }
        let report = if expired.is_empty() {
            DeleteReport::default()
        } else {
            // `expired_trash` ya da las pilas enteras (las fotos de cada pila
            // que están en la Papelera) y solo cuando caducó la más reciente.
            // Sin expandir aquí: se borra exactamente lo que caducó.
            self.delete_permanently_in(&expired, Alcance::Foto, progress)?
        };
        // La última apertura nunca va hacia atrás: un equipo con la fecha
        // retrasada no debe desactivar la comprobación para los demás.
        if last_open.is_none_or(|last| now > last) {
            self.conn.execute(
                "INSERT INTO library_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (LAST_OPEN, now.to_string()),
            )?;
        }
        Ok(AutoEmpty::Emptied(report))
    }

    /// Fotos que han caducado en la Papelera a fecha de `now`, de la más
    /// antigua a la más reciente (spec 015).
    ///
    /// Una foto suelta caduca cuando lleva [`TRASH_DAYS`] días o más. Una foto
    /// apilada, cuando los lleva **la más reciente** de las fotos de su pila
    /// que están en la Papelera: la pila caduca entera de una vez y ninguna
    /// foto se borra antes de cumplir sus 30 días; como mucho, alguna espera
    /// más. Los miembros que no están en la Papelera no cuentan.
    pub fn expired_trash(&self, now: i64) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id FROM photos p
             WHERE p.trashed_at IS NOT NULL AND p.trashed_at <= ?1
               AND NOT EXISTS (
                   SELECT 1 FROM photos q
                   WHERE p.stack_id IS NOT NULL AND q.stack_id = p.stack_id
                     AND q.trashed_at > ?1)
             ORDER BY p.trashed_at, p.id",
        )?;
        let ids = stmt
            .query_map([now - TRASH_DAYS * DAY], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// Lo que hay en la Papelera, de lo enviado más tarde a lo más antiguo,
    /// con el día en que se eliminará cada foto: para una foto apilada, el de
    /// la más reciente de su pila en la Papelera (ver
    /// [`Library::expired_trash`]).
    pub fn trash_entries(&self) -> Result<Vec<TrashEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.rel_path, p.trashed_at,
                    strftime('%Y-%m-%d',
                             coalesce((SELECT max(q.trashed_at) FROM photos q
                                       WHERE p.stack_id IS NOT NULL
                                         AND q.stack_id = p.stack_id),
                                      p.trashed_at) + ?1,
                             'unixepoch', 'localtime')
             FROM photos p WHERE p.trashed_at IS NOT NULL
             ORDER BY p.trashed_at DESC, p.id DESC",
        )?;
        let entries = stmt
            .query_map([TRASH_DAYS * DAY], |r| {
                Ok(TrashEntry {
                    id: r.get(0)?,
                    rel_path: r.get(1)?,
                    trashed_at: r.get(2)?,
                    deletes_on: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(entries)
    }

    /// Todas las fotos de la Papelera («Vaciar papelera»), de la más antigua
    /// a la más reciente.
    pub fn trash_ids(&self) -> Result<Vec<i64>> {
        self.expired_trash(i64::MAX / 2)
    }

    fn last_open(&self) -> Result<Option<i64>> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM library_meta WHERE key = ?1",
                [LAST_OPEN],
                |r| r.get(0),
            )
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()))
    }

    /// Error claro si la carpeta de originales no está: sin ella, todas las
    /// fotos parecerían desaparecidas y se borrarían sus filas.
    pub(crate) fn check_disk(&self) -> Result<()> {
        if self.root.join(ORIGINALS_DIR).is_dir() {
            return Ok(());
        }
        Err(Error::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "no se encuentra {} en {}: ¿está conectado el disco?",
                ORIGINALS_DIR,
                self.root.display()
            ),
        )))
    }

    /// Las fotos de `ids` que están en la Papelera, en el orden recibido y
    /// sin repetir.
    fn trashed_photos(&self, ids: &[i64]) -> Result<Vec<Trashed>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, rel_path, size_bytes, modified_at, content_hash
             FROM photos WHERE id = ?1 AND trashed_at IS NOT NULL",
        )?;
        let mut seen = std::collections::HashSet::new();
        let mut photos = Vec::new();
        for &id in ids {
            if !seen.insert(id) {
                continue;
            }
            let photo = stmt
                .query_row([id], |r| {
                    Ok(Trashed {
                        id: r.get(0)?,
                        rel_path: r.get(1)?,
                        size: r.get(2)?,
                        modified: r.get(3)?,
                        hash: r.get(4)?,
                    })
                })
                .optional()?;
            photos.extend(photo);
        }
        Ok(photos)
    }

    /// Borra la fila de una foto ya sin archivo con [`delete_photo_row`]. Si
    /// ninguna otra foto tiene su huella, borra también su receta y sus
    /// miniaturas, que solo eran suyas.
    fn forget_photo(&mut self, photo: &Trashed) -> Result<()> {
        let tx = self.conn.transaction()?;
        delete_photo_row(&tx, photo.id)?;
        let orphan = match &photo.hash {
            Some(hash) => {
                let others: i64 = tx.query_row(
                    "SELECT count(*) FROM photos WHERE content_hash = ?1",
                    [hash],
                    |r| r.get(0),
                )?;
                if others == 0 {
                    tx.execute(
                        "DELETE FROM thumbnail_failures WHERE content_hash = ?1",
                        [hash],
                    )?;
                }
                (others == 0).then_some(hash)
            }
            None => None,
        };
        tx.commit()?;
        if let Some(hash) = orphan {
            remove_hash_files(&self.root, hash);
        }
        Ok(())
    }
}

/// Borra la fila de la foto `id` y lo que cuelga de ella, sin tocar ningún
/// archivo: su entrada de búsqueda, su vídeo emparejado (que queda suelto) y
/// su sitio en la pila, que se rehace; sus álbumes, etiquetas y trabajos
/// pendientes se van con ella (`ON DELETE CASCADE`). La usan «Eliminar para
/// siempre» y «Olvidar» (decisión 012), dentro de su transacción.
pub(crate) fn delete_photo_row(tx: &rusqlite::Connection, id: i64) -> Result<()> {
    let stack: Option<i64> =
        tx.query_row("SELECT stack_id FROM photos WHERE id = ?1", [id], |r| {
            r.get(0)
        })?;
    tx.execute("DELETE FROM photo_search WHERE rowid = ?1", [id])?;
    // Su vídeo emparejado (spec 025) vuelve a ser un vídeo suelto y no se
    // empareja solo con otra foto. `ON DELETE SET NULL` también lo soltaría,
    // pero sin marcarlo.
    tx.execute(
        "UPDATE photos SET live_photo_id = NULL, live_manual = 1 WHERE live_photo_id = ?1",
        [id],
    )?;
    tx.execute("DELETE FROM photos WHERE id = ?1", [id])?;
    // La pila no puede quedarse con la portada borrada ni con una sola foto.
    if let Some(stack) = stack {
        refresh(tx, stack)?;
    }
    Ok(())
}

/// Borra el original de una foto de la Papelera. **Es la única función de
/// MNEMOS que borra un original** (excepción a la regla 1 de `CLAUDE.md`).
///
/// Solo borra si el archivo es un archivo normal dentro de la biblioteca
/// (sin salir por enlaces simbólicos) y su tamaño y su fecha de
/// modificación son los que guarda la base de datos. Si ya no estaba,
/// no es un error.
fn delete_original(root: &Path, rel_path: &str, size: i64, modified: i64) -> Result<Removed> {
    let rel = RelPath::new(rel_path)?;
    let path = rel.to_path(root);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Removed::AlreadyGone),
        Err(err) => return Err(err.into()),
    };
    if !meta.is_file() {
        return Err(refuse(rel_path, "no es un archivo normal"));
    }
    let real_root = root.canonicalize()?;
    if !path.canonicalize()?.starts_with(&real_root) {
        return Err(Error::OutsideLibrary(path));
    }
    if (meta.len() as i64, unix_secs(meta.modified()?)) != (size, modified) {
        return Err(refuse(
            rel_path,
            "el archivo ha cambiado fuera de MNEMOS; vuelve a indexar la biblioteca",
        ));
    }
    fs::remove_file(&path)?;
    Ok(Removed::Deleted)
}

fn refuse(rel_path: &str, why: &str) -> Error {
    Error::Io(io::Error::other(format!("no se borra {rel_path}: {why}")))
}

/// Borra la receta, la copia de visionado (spec 031) y todas las miniaturas
/// (la del original y las editadas) de una huella que ya no tiene ninguna foto. Son datos de `.mnemos/`, no
/// originales; un fallo no importa, como en las demás cachés.
///
/// La huella viene de la base de datos, que no es de fiar: si no es válida,
/// no hay receta ni miniaturas suyas y no se borra nada (S-02).
fn remove_hash_files(root: &Path, hash: &str) {
    let (Some(recipe), Some(thumbnail)) = (recipe_rel_path(hash), thumbnail_rel_path(hash)) else {
        return;
    };
    let _ = fs::remove_file(root.join(recipe));
    crate::viewing::remove_viewing_copy(root, hash);
    let thumbnail = root.join(thumbnail);
    let _ = fs::remove_file(&thumbnail);
    let Some(dir) = thumbnail.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{hash}-e");
    for entry in entries.flatten() {
        let name = entry.file_name();
        let edited = name
            .to_str()
            .and_then(|n| n.strip_prefix(&prefix))
            .and_then(|n| n.strip_suffix(".jpg"))
            .is_some_and(|v| v.parse::<u32>().is_ok());
        if edited {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use crate::library::Library;
    use crate::search::SearchQuery;
    use crate::selection::Scope;
    use crate::stacks::Alcance;
    use crate::timeline::View;

    /// Seis fotos: la 1 y la 2 duplicadas, la 3 favorita, la 4 archivada, la
    /// 5 favorita y archivada. Todas se llaman «playa». Después se envían a
    /// la Papelera la 2, la 3, la 4 y la 5.
    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Originales")).unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        for i in 1..=6_i64 {
            let hash = if i <= 2 {
                "h".to_owned()
            } else {
                format!("h{i}")
            };
            tx.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                     content_hash, favorite, archived_at)
                 VALUES (?1, ?2, 1, ?1 * 86400, 0, ?3, ?4, ?5)",
                params![
                    i,
                    format!("Originales/playa {i}.jpg"),
                    hash,
                    i == 3 || i == 5,
                    (i == 4 || i == 5).then_some(10),
                ],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
                params![i, format!("Originales/playa {i}.jpg")],
            )
            .unwrap();
        }
        tx.execute(
            "UPDATE photos SET trashed_at = 100 WHERE id IN (2, 3, 4, 5)",
            [],
        )
        .unwrap();
        tx.commit().unwrap();
        (dir, lib)
    }

    fn page_ids(lib: &Library, view: View) -> Vec<i64> {
        let page = lib.view_page(view, None, 100).unwrap();
        page.photos.iter().map(|p| p.id).collect()
    }

    fn months_total(lib: &Library, view: View) -> u64 {
        lib.view_months(view)
            .unwrap()
            .iter()
            .map(|m| m.photos)
            .sum()
    }

    #[test]
    fn las_vistas_y_la_barra_de_meses_dejan_fuera_la_papelera() {
        let (_dir, lib) = library();
        assert_eq!(page_ids(&lib, View::Photos), [6, 1]);
        assert_eq!(page_ids(&lib, View::Favorites), Vec::<i64>::new());
        assert_eq!(page_ids(&lib, View::Archive), Vec::<i64>::new());
        assert_eq!(months_total(&lib, View::Photos), 2);
        assert_eq!(months_total(&lib, View::Favorites), 0);
        assert_eq!(months_total(&lib, View::Archive), 0);
        assert_eq!(lib.select_all(Scope::View(View::Photos)).unwrap(), [6, 1]);
    }

    #[test]
    fn la_busqueda_deja_fuera_la_papelera() {
        let (_dir, lib) = library();
        for text in ["playa", ""] {
            let query = SearchQuery::parse(text);
            let page = lib.search_page(&query, None, 100).unwrap();
            let ids: Vec<i64> = page.photos.iter().map(|p| p.id).collect();
            assert_eq!(ids, [6, 1], "búsqueda {text:?}");
            let total: u64 = lib
                .search_months(&query)
                .unwrap()
                .iter()
                .map(|m| m.photos)
                .sum();
            assert_eq!(total, 2, "búsqueda {text:?}");
            assert_eq!(lib.select_all(Scope::Search(&query)).unwrap(), [6, 1]);
        }
    }

    #[test]
    fn una_copia_en_la_papelera_no_cuenta_como_duplicado() {
        let (_dir, lib) = library();
        let summary = lib.duplicate_summary().unwrap();
        assert_eq!((summary.groups, summary.extra_copies), (0, 0));
        assert!(lib.duplicate_groups(None, 10).unwrap().groups.is_empty());
    }

    #[test]
    fn los_duplicados_vuelven_al_sacar_la_copia_de_la_papelera() {
        let (_dir, lib) = library();
        lib.conn
            .execute("UPDATE photos SET trashed_at = NULL WHERE id = 2", [])
            .unwrap();
        assert_eq!(lib.duplicate_summary().unwrap().groups, 1);
        let groups = lib.duplicate_groups(None, 10).unwrap().groups;
        assert_eq!(groups[0].copies.len(), 2);
    }

    #[test]
    fn enviar_y_restaurar_devuelven_solo_lo_que_cambia() {
        let (_dir, mut lib) = library();
        // La 2 ya estaba en la Papelera y la 99 no existe.
        assert_eq!(lib.send_to_trash(&[1, 2, 99, 1]).unwrap(), [1]);
        assert_eq!(page_ids(&lib, View::Photos), [6]);
        // Deshacer: solo vuelve la 1; la 2 sigue en la Papelera.
        assert_eq!(lib.restore_from_trash(&[1]).unwrap(), [1]);
        assert_eq!(page_ids(&lib, View::Photos), [6, 1]);
        assert_eq!(lib.restore_from_trash(&[1, 6]).unwrap(), Vec::<i64>::new());
    }

    #[test]
    fn enviar_conserva_la_fecha_de_envio_de_las_que_ya_estaban() {
        let (_dir, mut lib) = library();
        lib.send_to_trash(&[2, 6]).unwrap();
        let fecha = |id: i64| -> i64 {
            lib.conn
                .query_row("SELECT trashed_at FROM photos WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .unwrap()
        };
        assert_eq!(fecha(2), 100);
        assert!(fecha(6) > 1_700_000_000);
    }

    fn enviada_el(lib: &Library, id: i64) -> Option<i64> {
        lib.conn
            .query_row("SELECT trashed_at FROM photos WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    /// «Deshacer» un «Restaurar» devuelve a cada foto la fecha de envío que
    /// tenía: si pusiera la de hoy, los 30 días volverían a empezar.
    #[test]
    fn deshacer_restaurar_conserva_la_fecha_de_envio() {
        for alcance in [Alcance::Pila, Alcance::Foto] {
            let (_dir, mut lib) = library();
            for (id, at) in [(2, 300), (3, 100), (4, 400), (5, 200)] {
                lib.conn
                    .execute("UPDATE photos SET trashed_at = ?2 WHERE id = ?1", [id, at])
                    .unwrap();
            }
            // La 1 no estaba en la Papelera: no cambia ni se apunta.
            let movidas = lib.restore_from_trash_in(&[1, 2, 3, 5], alcance).unwrap();
            assert_eq!(movidas.changed, [2, 3, 5], "{alcance:?}");
            assert_eq!(enviada_el(&lib, 2), None);

            lib.deshacer_movidas(&movidas).unwrap();
            for (id, at) in [(2, 300), (3, 100), (4, 400), (5, 200)] {
                assert_eq!(enviada_el(&lib, id), Some(at), "{alcance:?}: foto {id}");
            }
            assert_eq!(enviada_el(&lib, 1), None, "{alcance:?}");
        }
    }

    /// Las «Movidas» viajan a la interfaz y vuelven: la fecha también.
    #[test]
    fn la_fecha_para_deshacer_sobrevive_al_viaje_por_la_interfaz() {
        let (_dir, mut lib) = library();
        let movidas = lib.restore_from_trash_in(&[2], Alcance::Foto).unwrap();
        let json = serde_json::to_string(&movidas).unwrap();
        let vuelta: crate::organize::Movidas = serde_json::from_str(&json).unwrap();
        assert_eq!(vuelta, movidas);
        lib.deshacer_movidas(&vuelta).unwrap();
        assert_eq!(enviada_el(&lib, 2), Some(100));
    }

    /// Si la foto ya ha vuelto a la Papelera antes de «Deshacer», conserva la
    /// fecha del último envío: nunca se adelanta su borrado.
    #[test]
    fn deshacer_no_adelanta_la_fecha_de_una_foto_que_ya_volvio() {
        let (_dir, mut lib) = library();
        let movidas = lib.restore_from_trash_in(&[2], Alcance::Foto).unwrap();
        lib.send_to_trash(&[2]).unwrap();
        let reenviada = enviada_el(&lib, 2).unwrap();
        assert!(reenviada > 1_700_000_000);
        lib.deshacer_movidas(&movidas).unwrap();
        assert_eq!(enviada_el(&lib, 2), Some(reenviada));
    }

    /// Deshacer otras acciones no toca las fechas de la Papelera.
    #[test]
    fn deshacer_enviar_y_archivar_no_cambia_como_antes() {
        let (_dir, mut lib) = library();
        let movidas = lib.send_to_trash_in(&[1], Alcance::Foto).unwrap();
        assert!(enviada_el(&lib, 1).is_some());
        lib.deshacer_movidas(&movidas).unwrap();
        assert_eq!(enviada_el(&lib, 1), None);
        assert_eq!(enviada_el(&lib, 2), Some(100));

        let movidas = lib.set_archived_in(&[6], true, Alcance::Foto).unwrap();
        lib.deshacer_movidas(&movidas).unwrap();
        assert_eq!(enviada_el(&lib, 6), None);
    }

    #[test]
    fn restaurar_devuelve_favorito_y_archivo() {
        let (_dir, mut lib) = library();
        lib.restore_from_trash(&[3, 4, 5]).unwrap();
        assert_eq!(page_ids(&lib, View::Favorites), [5, 3]);
        assert_eq!(page_ids(&lib, View::Archive), [5, 4]);
        assert_eq!(page_ids(&lib, View::Photos), [6, 3, 1]);
    }

    #[test]
    fn la_papelera_va_por_fecha_de_envio() {
        let (_dir, lib) = library();
        // Cada foto se envía en un momento distinto, en otro orden que el de
        // su fecha de captura.
        for (id, at) in [(2, 300), (3, 100), (4, 400), (5, 200)] {
            lib.conn
                .execute("UPDATE photos SET trashed_at = ?2 WHERE id = ?1", [id, at])
                .unwrap();
        }
        let page = lib.view_page(View::Trash, None, 100).unwrap();
        let got: Vec<(i64, i64)> = page.photos.iter().map(|p| (p.id, p.date)).collect();
        assert_eq!(got, [(4, 400), (2, 300), (5, 200), (3, 100)]);
        assert_eq!(months_total(&lib, View::Trash), 4);

        // Paginación por cursor con la fecha de envío.
        let first = lib.view_page(View::Trash, None, 2).unwrap();
        let ids: Vec<i64> = first.photos.iter().map(|p| p.id).collect();
        assert_eq!(ids, [4, 2]);
        let rest = lib.view_page(View::Trash, first.next, 2).unwrap();
        let ids: Vec<i64> = rest.photos.iter().map(|p| p.id).collect();
        assert_eq!(ids, [5, 3]);
        assert!(rest.next.is_none());

        // La selección sigue el mismo orden.
        let trash = Scope::View(View::Trash);
        assert_eq!(lib.select_all(trash).unwrap(), [4, 2, 5, 3]);
        let a = crate::timeline::TimelineCursor { date: 300, id: 2 };
        let b = crate::timeline::TimelineCursor { date: 100, id: 3 };
        assert_eq!(lib.select_range(trash, b, a).unwrap(), [2, 5, 3]);
        // Las cuatro se enviaron el 1-1-1970 en UTC; en hora local puede ser
        // el 31-12-1969, así que se pregunta por el día que da SQLite.
        let day: String = lib
            .conn
            .query_row(
                "SELECT strftime('%Y-%m-%d', 300, 'unixepoch', 'localtime')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(lib.select_day(trash, &day).unwrap(), [4, 2, 5, 3]);
    }

    #[test]
    fn las_etiquetas_no_cuentan_la_papelera() {
        let (_dir, mut lib) = library();
        let tag = lib.create_tag("verano").unwrap();
        // La 6 y la 1 están fuera de la Papelera; la 2 y la 3, dentro.
        for id in [1, 2, 3, 6] {
            lib.conn
                .execute(
                    "INSERT INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
                    [id, tag.id],
                )
                .unwrap();
        }
        let tag = lib.tag(tag.id).unwrap();
        assert_eq!((tag.photos, tag.cover), (2, Some(6)));
    }

    #[test]
    fn las_vistas_usan_sus_indices_parciales() {
        let (_dir, lib) = library();
        for (view, index) in [
            (View::Photos, "photos_timeline_fotos"),
            (View::Favorites, "photos_timeline_favoritos"),
            (View::Archive, "photos_timeline_archivo"),
            (View::Trash, "photos_papelera"),
        ] {
            let plan: String = lib
                .conn
                .prepare(&format!(
                    "EXPLAIN QUERY PLAN SELECT id FROM photos WHERE 1 {}
                     ORDER BY {} DESC, id DESC",
                    view.filter().sql,
                    view.filter().order
                ))
                .unwrap()
                .query_map([], |r| r.get::<_, String>(3))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
                .join("\n");
            assert!(plan.contains(index), "{view:?}: {plan}");
        }
    }
}

#[cfg(test)]
mod borrado {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::index::tests::{set_mtime, write_png};
    use crate::thumbnails::thumbnail_rel_path_for;

    struct Setup {
        dir: tempfile::TempDir,
        lib: Library,
    }

    impl Setup {
        fn root(&self) -> &Path {
            self.dir.path()
        }

        fn file(&self, name: &str) -> PathBuf {
            self.root().join(ORIGINALS_DIR).join(name)
        }

        fn id(&self, name: &str) -> i64 {
            self.lib
                .conn
                .query_row(
                    "SELECT id FROM photos WHERE rel_path = ?1",
                    [format!("{ORIGINALS_DIR}/{name}")],
                    |r| r.get(0),
                )
                .unwrap()
        }

        fn hash(&self, name: &str) -> String {
            self.lib
                .conn
                .query_row(
                    "SELECT content_hash FROM photos WHERE id = ?1",
                    [self.id(name)],
                    |r| r.get(0),
                )
                .unwrap()
        }

        fn count(&self, sql: &str) -> i64 {
            self.lib.conn.query_row(sql, [], |r| r.get(0)).unwrap()
        }

        fn delete(&mut self, ids: &[i64]) -> DeleteReport {
            self.lib.delete_permanently(ids, |_, _| {}).unwrap()
        }
    }

    /// «a.png», «b.png» y «copia de a.png» (los mismos bytes que «a.png»),
    /// indexadas. Ninguna está en la Papelera.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let originals = dir.path().join(ORIGINALS_DIR);
        write_png(&originals.join("a.png"), 10, 10, b"a");
        write_png(&originals.join("b.png"), 10, 10, b"b");
        write_png(&originals.join("copia de a.png"), 10, 10, b"a");
        for name in ["a.png", "b.png", "copia de a.png"] {
            set_mtime(&originals.join(name), 1_700_000_000);
        }
        lib.index().unwrap();
        Setup { dir, lib }
    }

    #[test]
    fn solo_borra_fotos_de_la_papelera() {
        let mut s = setup();
        let (a, b) = (s.id("a.png"), s.id("b.png"));
        s.lib.send_to_trash(&[a]).unwrap();
        let report = s.delete(&[a, b, 999, a]);
        assert_eq!(report.deleted, [a]);
        assert!(report.failed.is_empty());
        assert!(!s.file("a.png").exists());
        // La b no estaba en la Papelera: ni archivo ni fila se tocan.
        assert!(s.file("b.png").exists());
        assert!(s.file("copia de a.png").exists());
        assert_eq!(s.count("SELECT count(*) FROM photos"), 2);
        assert_eq!(s.count("SELECT count(*) FROM photo_search"), 2);
    }

    #[test]
    fn borrar_la_foto_de_una_live_photo_deja_su_video_suelto() {
        let mut s = setup();
        let (a, b) = (s.id("a.png"), s.id("b.png"));
        // La b hace de vídeo emparejado de la a (spec 025).
        s.lib
            .conn
            .execute(
                "UPDATE photos SET media_kind = 'video', live_photo_id = ?1 WHERE id = ?2",
                [a, b],
            )
            .unwrap();
        // Solo la foto en la Papelera (el vídeo se emparejó después de
        // enviarla): el vídeo, que no está en ella, se queda.
        s.lib
            .conn
            .execute("UPDATE photos SET trashed_at = 1 WHERE id = ?1", [a])
            .unwrap();
        assert_eq!(s.delete(&[a]).deleted, [a]);
        let (live, manual): (Option<i64>, bool) = s
            .lib
            .conn
            .query_row(
                "SELECT live_photo_id, live_manual FROM photos WHERE id = ?1",
                [b],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((live, manual), (None, true));
        assert!(s.file("b.png").exists());
        // Vuelve a salir en la cuadrícula.
        let page = s
            .lib
            .view_page(crate::timeline::View::Photos, None, 10)
            .unwrap();
        assert!(page.photos.iter().any(|p| p.id == b));
    }

    /// La b hace de vídeo emparejado de la a (spec 025).
    fn emparejar_b_con_a(s: &Setup) -> (i64, i64) {
        let (a, b) = (s.id("a.png"), s.id("b.png"));
        s.lib
            .conn
            .execute(
                "UPDATE photos SET media_kind = 'video', live_photo_id = ?1 WHERE id = ?2",
                [a, b],
            )
            .unwrap();
        (a, b)
    }

    #[test]
    fn eliminar_para_siempre_se_lleva_el_video_de_la_live_photo() {
        let mut s = setup();
        let (a, b) = emparejar_b_con_a(&s);
        // Con alcance «foto» también: el vídeo sigue a una sola foto.
        s.lib.send_to_trash_in(&[a], Alcance::Foto).unwrap();
        assert_eq!(s.lib.expand_with_motion(&[a]).unwrap(), [a, b]);
        let report = s
            .lib
            .delete_permanently_in(&[a], Alcance::Foto, |_, _| {})
            .unwrap();
        assert_eq!(report.deleted, [a, b]);
        assert!(!s.file("a.png").exists());
        assert!(!s.file("b.png").exists());
        assert!(s.file("copia de a.png").exists());
        assert_eq!(s.count("SELECT count(*) FROM photos"), 1);
    }

    #[test]
    fn el_vaciado_de_30_dias_se_lleva_el_video_de_la_live_photo() {
        let mut s = setup();
        let (a, b) = emparejar_b_con_a(&s);
        let now = 1_800_000_000;
        s.lib.send_to_trash(&[a]).unwrap();
        // La foto caducó; el vídeo, en la Papelera con ella, va igual.
        s.lib
            .conn
            .execute(
                "UPDATE photos SET trashed_at = ?2 WHERE id = ?1",
                [a, now - (TRASH_DAYS + 1) * DAY],
            )
            .unwrap();
        s.lib
            .conn
            .execute("UPDATE photos SET trashed_at = ?2 WHERE id = ?1", [b, now])
            .unwrap();
        let AutoEmpty::Emptied(report) = s.lib.empty_expired_trash(now, true, |_, _| {}).unwrap()
        else {
            panic!("debía vaciar");
        };
        assert_eq!(report.deleted, [a, b]);
        assert!(!s.file("a.png").exists());
        assert!(!s.file("b.png").exists());
    }

    #[test]
    fn se_lleva_sus_etiquetas_y_su_entrada_de_busqueda() {
        let mut s = setup();
        let b = s.id("b.png");
        let tag = s.lib.create_tag("verano").unwrap();
        s.lib
            .conn
            .execute(
                "INSERT INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
                [b, tag.id],
            )
            .unwrap();
        s.lib.send_to_trash(&[b]).unwrap();
        s.delete(&[b]);
        assert_eq!(s.count("SELECT count(*) FROM photo_tags"), 0);
        assert_eq!(
            s.count("SELECT count(*) FROM photo_search WHERE rel_path LIKE '%b.png'"),
            0
        );
        // La etiqueta sigue existiendo, vacía.
        assert_eq!(s.lib.tag(tag.id).unwrap().photos, 0);
    }

    #[test]
    fn no_borra_un_archivo_cambiado_fuera_de_la_app() {
        let mut s = setup();
        let (a, b) = (s.id("a.png"), s.id("b.png"));
        s.lib.send_to_trash(&[a, b]).unwrap();
        // Otro tamaño para la a y otra fecha para la b.
        write_png(&s.file("a.png"), 10, 10, b"otra foto distinta");
        set_mtime(&s.file("a.png"), 1_700_000_000);
        set_mtime(&s.file("b.png"), 1_700_000_999);
        let report = s.delete(&[a, b]);
        assert!(report.deleted.is_empty());
        let failed: Vec<i64> = report.failed.iter().map(|f| f.id).collect();
        assert_eq!(failed, [a, b]);
        assert!(report.failed[0].reason.contains("ha cambiado"));
        assert!(s.file("a.png").exists() && s.file("b.png").exists());
        // Siguen en la Papelera.
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE trashed_at IS NOT NULL"),
            2
        );
    }

    #[test]
    fn una_desaparecida_solo_pierde_su_fila() {
        let mut s = setup();
        let b = s.id("b.png");
        s.lib.send_to_trash(&[b]).unwrap();
        fs::remove_file(s.file("b.png")).unwrap();
        assert_eq!(s.delete(&[b]).deleted, [b]);
        assert_eq!(s.count("SELECT count(*) FROM photos"), 2);
    }

    #[test]
    fn con_el_disco_desconectado_no_borra_ninguna_fila() {
        let mut s = setup();
        let b = s.id("b.png");
        s.lib.send_to_trash(&[b]).unwrap();
        fs::rename(s.root().join(ORIGINALS_DIR), s.root().join("desconectado")).unwrap();
        let err = s.lib.delete_permanently(&[b], |_, _| {}).unwrap_err();
        assert!(
            err.to_string().contains("¿está conectado el disco?"),
            "{err}"
        );
        assert_eq!(s.count("SELECT count(*) FROM photos"), 3);
    }

    #[cfg(unix)]
    #[test]
    fn no_sigue_enlaces_simbolicos() {
        let mut s = setup();
        let fuera = tempfile::tempdir().unwrap();
        let victima = fuera.path().join("fuera.png");
        write_png(&victima, 10, 10, b"fuera");
        // Una foto que en la base de datos es un enlace a un archivo de fuera.
        std::os::unix::fs::symlink(&victima, s.file("enlace.png")).unwrap();
        let meta = fs::symlink_metadata(s.file("enlace.png")).unwrap();
        s.lib
            .conn
            .execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, trashed_at)
                 VALUES (50, 'Originales/enlace.png', ?1, ?2, 0, 1)",
                params_of(&meta),
            )
            .unwrap();
        let report = s.delete(&[50]);
        assert!(report.deleted.is_empty());
        assert!(victima.exists());
        assert!(fs::symlink_metadata(s.file("enlace.png")).is_ok());
    }

    #[cfg(unix)]
    fn params_of(meta: &fs::Metadata) -> [i64; 2] {
        [meta.len() as i64, unix_secs(meta.modified().unwrap())]
    }

    #[test]
    fn la_receta_y_las_miniaturas_se_van_con_la_ultima_copia() {
        let mut s = setup();
        let (a, copia) = (s.id("a.png"), s.id("copia de a.png"));
        let hash = s.hash("a.png");
        let recipe = s.root().join(recipe_rel_path(&hash).unwrap());
        let thumbs = [
            s.root().join(thumbnail_rel_path(&hash).unwrap()),
            s.root()
                .join(thumbnail_rel_path_for(&hash, Some(1)).unwrap()),
            s.root()
                .join(thumbnail_rel_path_for(&hash, Some(2)).unwrap()),
        ];
        for path in thumbs.iter().chain([&recipe]) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
        // La miniatura de otra huella en la misma carpeta no se toca.
        let other = s.root().join(thumbnail_rel_path(&s.hash("b.png")).unwrap());
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, b"x").unwrap();

        // Con la copia todavía en la biblioteca, todo se queda.
        s.lib.send_to_trash(&[a]).unwrap();
        s.delete(&[a]);
        assert!(recipe.exists());
        assert!(thumbs.iter().all(|t| t.exists()));

        // Al eliminar la última foto con esa huella, se van.
        s.lib.send_to_trash(&[copia]).unwrap();
        s.delete(&[copia]);
        assert!(!recipe.exists());
        assert!(thumbs.iter().all(|t| !t.exists()));
        assert!(other.exists());
    }

    fn sin_problemas(s: &Setup) {
        let problemas = crate::stacks::invariant_violations(&s.lib.conn);
        assert!(problemas.is_empty(), "{problemas:?}");
    }

    /// Apila las tres fotos de `setup` y devuelve (a, b, copia, pila).
    fn apilar_las_tres(s: &mut Setup) -> (i64, i64, i64, i64) {
        let (a, b, copia) = (s.id("a.png"), s.id("b.png"), s.id("copia de a.png"));
        s.lib.stack_photos(&[a, b, copia]).unwrap();
        let pila = s.count("SELECT id FROM stacks");
        (a, b, copia, pila)
    }

    #[test]
    fn eliminar_la_portada_con_alcance_pila_borra_las_tres_y_la_pila() {
        let mut s = setup();
        let (a, b, copia, pila) = apilar_las_tres(&mut s);
        let portada = s.count(&format!("SELECT cover_id FROM stacks WHERE id = {pila}"));
        s.lib.send_to_trash(&[portada]).unwrap();
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE trashed_at IS NOT NULL"),
            3
        );

        let report = s.delete(&[portada]);
        let mut borradas = report.deleted.clone();
        borradas.sort_unstable();
        let mut esperadas = vec![a, b, copia];
        esperadas.sort_unstable();
        assert_eq!(borradas, esperadas);
        assert_eq!(s.count("SELECT count(*) FROM photos"), 0);
        assert_eq!(s.count("SELECT count(*) FROM stacks"), 0);
        assert!(!s.file("a.png").exists());
        assert!(!s.file("b.png").exists());
        assert!(!s.file("copia de a.png").exists());
        sin_problemas(&s);
    }

    #[test]
    fn eliminar_con_alcance_foto_rehace_la_pila_en_cada_paso() {
        let mut s = setup();
        let (a, b, copia, pila) = apilar_las_tres(&mut s);
        s.lib.send_to_trash(&[a]).unwrap();
        let portada = s.count(&format!("SELECT cover_id FROM stacks WHERE id = {pila}"));
        // Se borra solo la portada: la pila sigue con las otras dos.
        let report = s
            .lib
            .delete_permanently_in(&[portada], Alcance::Foto, |_, _| {})
            .unwrap();
        assert_eq!(report.deleted, [portada]);
        let restantes = s.lib.stack_members(pila).unwrap();
        assert_eq!(restantes.len(), 2);
        assert!(!restantes.contains(&portada));
        sin_problemas(&s);
        // Borrar otra deja una sola foto: la pila desaparece.
        let otra = restantes[1];
        s.lib
            .delete_permanently_in(&[otra], Alcance::Foto, |_, _| {})
            .unwrap();
        assert_eq!(s.count("SELECT count(*) FROM stacks"), 0);
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE stack_id IS NOT NULL"),
            0
        );
        assert_eq!(s.count("SELECT count(*) FROM photos"), 1);
        let _ = (a, b, copia);
        sin_problemas(&s);
    }

    #[test]
    fn un_borrado_fallido_deja_la_pila_coherente() {
        let mut s = setup();
        let (a, b, copia, pila) = apilar_las_tres(&mut s);
        s.lib.send_to_trash(&[a]).unwrap();
        // «b.png» cambia fuera de la app: no se borra y sigue en la Papelera.
        set_mtime(&s.file("b.png"), 1_700_000_500);
        let report = s.delete(&[a]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].id, b);
        assert_eq!(report.deleted.len(), 2);
        assert!(s.file("b.png").exists());
        // Queda una sola foto: ya no es pila.
        assert_eq!(s.count("SELECT count(*) FROM stacks"), 0);
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE stack_id IS NOT NULL"),
            0
        );
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE trashed_at IS NOT NULL"),
            1
        );
        let _ = (copia, pila);
        sin_problemas(&s);
    }

    #[test]
    fn un_borrado_fallido_con_dos_que_quedan_conserva_la_pila() {
        let mut s = setup();
        let (a, b, copia, pila) = apilar_las_tres(&mut s);
        s.lib.send_to_trash(&[a]).unwrap();
        set_mtime(&s.file("b.png"), 1_700_000_500);
        set_mtime(&s.file("copia de a.png"), 1_700_000_500);
        let report = s.delete(&[a]);
        assert_eq!(report.deleted.len(), 1);
        assert_eq!(report.failed.len(), 2);
        let mut miembros = s.lib.stack_members(pila).unwrap();
        miembros.sort_unstable();
        let mut esperados = vec![b, copia];
        esperados.sort_unstable();
        assert_eq!(miembros, esperados);
        sin_problemas(&s);
    }

    #[test]
    fn no_borra_un_miembro_de_la_pila_que_no_esta_en_la_papelera() {
        let mut s = setup();
        let (a, b, copia, pila) = apilar_las_tres(&mut s);
        // Estado raro (la pila mezcla sitios): solo una foto está en la Papelera.
        s.lib
            .conn
            .execute("UPDATE photos SET trashed_at = 5 WHERE id = ?1", [a])
            .unwrap();
        let report = s.delete(&[a]);
        assert_eq!(report.deleted, [a]);
        assert!(report.failed.is_empty());
        assert!(s.file("b.png").exists());
        assert!(s.file("copia de a.png").exists());
        assert_eq!(
            s.count("SELECT count(*) FROM photos WHERE trashed_at IS NULL"),
            2
        );
        // Las dos que quedan siguen siendo pila.
        let mut miembros = s.lib.stack_members(pila).unwrap();
        miembros.sort_unstable();
        let mut esperados = vec![b, copia];
        esperados.sort_unstable();
        assert_eq!(miembros, esperados);
        sin_problemas(&s);
    }

    #[test]
    fn informa_del_progreso() {
        let mut s = setup();
        let ids = [s.id("a.png"), s.id("b.png")];
        s.lib.send_to_trash(&ids).unwrap();
        let mut steps = Vec::new();
        s.lib
            .delete_permanently(&ids, |done, total| steps.push((done, total)))
            .unwrap();
        assert_eq!(steps, [(0, 2), (1, 2), (2, 2)]);
    }
}

#[cfg(test)]
mod vaciado {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::index::tests::{set_mtime, write_png};

    const HOY: i64 = 1_800_000_000;

    /// Cuatro fotos: «vieja.png» enviada hace 31 días, «justa.png» hace
    /// exactamente 30, «reciente.png» hace 29 y «fuera.png» sin enviar.
    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let originals = dir.path().join(ORIGINALS_DIR);
        for name in ["vieja.png", "justa.png", "reciente.png", "fuera.png"] {
            write_png(&originals.join(name), 10, 10, name.as_bytes());
            set_mtime(&originals.join(name), 1_700_000_000);
        }
        lib.index().unwrap();
        for (name, days) in [("vieja", 31), ("justa", 30), ("reciente", 29)] {
            lib.conn
                .execute(
                    "UPDATE photos SET trashed_at = ?2 WHERE rel_path = ?1",
                    (format!("{ORIGINALS_DIR}/{name}.png"), HOY - days * DAY),
                )
                .unwrap();
        }
        (dir, lib)
    }

    fn file(dir: &tempfile::TempDir, name: &str) -> PathBuf {
        dir.path().join(ORIGINALS_DIR).join(name)
    }

    fn set_last_open(lib: &Library, at: i64) {
        lib.conn
            .execute(
                "INSERT OR REPLACE INTO library_meta (key, value) VALUES (?1, ?2)",
                (LAST_OPEN, at.to_string()),
            )
            .unwrap();
    }

    fn emptied(result: AutoEmpty) -> DeleteReport {
        match result {
            AutoEmpty::Emptied(report) => report,
            other => panic!("se esperaba vaciado: {other:?}"),
        }
    }

    #[test]
    fn elimina_solo_lo_que_lleva_30_dias_o_mas() {
        let (dir, mut lib) = setup();
        set_last_open(&lib, HOY - DAY);
        let report = emptied(lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap());
        assert_eq!(report.deleted.len(), 2);
        assert!(!file(&dir, "vieja.png").exists());
        assert!(!file(&dir, "justa.png").exists());
        assert!(file(&dir, "reciente.png").exists());
        assert!(file(&dir, "fuera.png").exists());
        assert_eq!(lib.last_open().unwrap(), Some(HOY));
    }

    fn sin_problemas(lib: &Library) {
        let problemas = crate::stacks::invariant_violations(&lib.conn);
        assert!(problemas.is_empty(), "{problemas:?}");
    }

    /// Apila `ids` directamente en la base de datos (`stack_photos` no admite
    /// fotos de la Papelera). La portada es la primera.
    fn apilar(lib: &Library, ids: &[i64]) {
        lib.conn
            .execute(
                "INSERT INTO stacks (cover_id, kind, created_at) VALUES (?1, 'manual', 0)",
                [ids[0]],
            )
            .unwrap();
        let stack = lib.conn.last_insert_rowid();
        for &id in ids {
            lib.conn
                .execute(
                    "UPDATE photos SET stack_id = ?2, stack_hidden = (id <> ?3) WHERE id = ?1",
                    [id, stack, ids[0]],
                )
                .unwrap();
        }
    }

    #[test]
    fn el_vaciado_de_una_pila_caducada_no_deja_huerfanos() {
        let (dir, mut lib) = setup();
        let id = |lib: &Library, name: &str| -> i64 {
            lib.conn
                .query_row(
                    "SELECT id FROM photos WHERE rel_path = ?1",
                    [format!("{ORIGINALS_DIR}/{name}")],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let (vieja, justa) = (id(&lib, "vieja.png"), id(&lib, "justa.png"));
        apilar(&lib, &[vieja, justa]);
        // Las dos caducadas: se van con la pila.
        set_last_open(&lib, HOY - DAY);
        let report = emptied(lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap());
        assert_eq!(report.deleted.len(), 2);
        assert!(!file(&dir, "vieja.png").exists());
        let stacks: i64 = lib
            .conn
            .query_row("SELECT count(*) FROM stacks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stacks, 0);
        sin_problemas(&lib);
    }

    #[test]
    fn el_vaciado_no_se_lleva_a_un_miembro_que_aun_no_caduca() {
        let (dir, mut lib) = setup();
        let id = |lib: &Library, name: &str| -> i64 {
            lib.conn
                .query_row(
                    "SELECT id FROM photos WHERE rel_path = ?1",
                    [format!("{ORIGINALS_DIR}/{name}")],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let (vieja, reciente) = (id(&lib, "vieja.png"), id(&lib, "reciente.png"));
        let justa = id(&lib, "justa.png");
        apilar(&lib, &[vieja, reciente]);
        set_last_open(&lib, HOY - DAY);
        let report = emptied(lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap());
        // La pila cuenta por la más reciente (spec 015): no se va ninguna, ni
        // siquiera la que ya lleva 31 días. La suelta caducada sí.
        assert_eq!(report.deleted, [justa]);
        assert!(file(&dir, "vieja.png").exists());
        assert!(file(&dir, "reciente.png").exists());
        let stacks: i64 = lib
            .conn
            .query_row("SELECT count(*) FROM stacks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stacks, 1);
        sin_problemas(&lib);
    }

    fn id_de(lib: &Library, name: &str) -> i64 {
        lib.conn
            .query_row(
                "SELECT id FROM photos WHERE rel_path = ?1",
                [format!("{ORIGINALS_DIR}/{name}")],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn enviada_el(lib: &Library, id: i64) -> Option<i64> {
        lib.conn
            .query_row("SELECT trashed_at FROM photos WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn poner_fecha(lib: &Library, id: i64, at: i64) {
        lib.conn
            .execute("UPDATE photos SET trashed_at = ?2 WHERE id = ?1", [id, at])
            .unwrap();
    }

    fn pilas(lib: &Library) -> i64 {
        lib.conn
            .query_row("SELECT count(*) FROM stacks", [], |r| r.get(0))
            .unwrap()
    }

    fn dia_local(lib: &Library, at: i64) -> String {
        lib.conn
            .query_row(
                "SELECT strftime('%Y-%m-%d', ?1, 'unixepoch', 'localtime')",
                [at],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// Decisión de la spec 015 para las pilas: una pila cuyas fotos entraron
    /// en días distintos espera a que la última cumpla los 30 días y entonces
    /// se va entera. Nada se borra antes de sus 30 días.
    #[test]
    fn una_pila_con_fechas_distintas_espera_a_la_ultima_y_se_va_entera() {
        let (dir, mut lib) = setup();
        let primera = id_de(&lib, "vieja.png");
        let ultima = id_de(&lib, "reciente.png");
        let suelta = id_de(&lib, "justa.png");
        let t0 = HOY - 100 * DAY;
        poner_fecha(&lib, primera, t0);
        poner_fecha(&lib, ultima, t0 + 5 * DAY);
        poner_fecha(&lib, suelta, t0);
        apilar(&lib, &[primera, ultima]);

        // La Papelera anuncia para toda la pila el día de la última.
        let caduca = t0 + 5 * DAY + TRASH_DAYS * DAY;
        let entries = lib.trash_entries().unwrap();
        for id in [primera, ultima] {
            let entry = entries.iter().find(|e| e.id == id).unwrap();
            assert_eq!(entry.deletes_on, dia_local(&lib, caduca), "foto {id}");
        }
        let entry = entries.iter().find(|e| e.id == suelta).unwrap();
        assert_eq!(entry.deletes_on, dia_local(&lib, t0 + TRASH_DAYS * DAY));

        // Día 31 de la primera: la suelta se va como siempre; la pila, no.
        let dia_31_primera = t0 + 31 * DAY;
        assert_eq!(lib.expired_trash(dia_31_primera).unwrap(), [suelta]);
        set_last_open(&lib, dia_31_primera - DAY);
        let report = emptied(
            lib.empty_expired_trash(dia_31_primera, false, |_, _| {})
                .unwrap(),
        );
        assert_eq!(report.deleted, [suelta]);
        assert!(!file(&dir, "justa.png").exists());
        assert!(file(&dir, "vieja.png").exists());
        assert!(file(&dir, "reciente.png").exists());
        assert_eq!(enviada_el(&lib, primera), Some(t0));
        assert_eq!(pilas(&lib), 1);
        sin_problemas(&lib);

        // Un segundo antes de que la última cumpla 30 días, tampoco.
        assert!(lib.expired_trash(caduca - 1).unwrap().is_empty());

        // Día 31 de la última: se va la pila entera, sin dejar huérfanos.
        let dia_31_ultima = t0 + 5 * DAY + 31 * DAY;
        assert_eq!(lib.expired_trash(dia_31_ultima).unwrap(), [primera, ultima]);
        set_last_open(&lib, dia_31_ultima - DAY);
        let report = emptied(
            lib.empty_expired_trash(dia_31_ultima, false, |_, _| {})
                .unwrap(),
        );
        let mut deleted = report.deleted.clone();
        deleted.sort_unstable();
        assert_eq!(deleted, [primera.min(ultima), primera.max(ultima)]);
        assert!(report.failed.is_empty());
        assert!(!file(&dir, "vieja.png").exists());
        assert!(!file(&dir, "reciente.png").exists());
        assert!(file(&dir, "fuera.png").exists());
        assert_eq!(pilas(&lib), 0);
        sin_problemas(&lib);
    }

    /// Un miembro de la pila que no está en la Papelera no retrasa ni
    /// adelanta nada: solo cuentan las fechas de las que están en ella.
    #[test]
    fn un_miembro_fuera_de_la_papelera_no_cuenta_para_el_plazo() {
        let (dir, mut lib) = setup();
        let vieja = id_de(&lib, "vieja.png");
        let fuera = id_de(&lib, "fuera.png");
        apilar(&lib, &[vieja, fuera]);
        assert!(lib.expired_trash(HOY).unwrap().contains(&vieja));
        let report = emptied(lib.empty_expired_trash(HOY, true, |_, _| {}).unwrap());
        assert!(report.deleted.contains(&vieja));
        assert!(!report.deleted.contains(&fuera));
        assert!(file(&dir, "fuera.png").exists());
        assert_eq!(enviada_el(&lib, fuera), None);
    }

    /// El camino que creaba pilas con fechas mezcladas: en la Papelera se
    /// restaura una foto de una pila (sale de ella) y se pulsa «Deshacer».
    /// Vuelve a la pila con su fecha de envío, no con la de hoy, y la pila
    /// caduca entera el día que le tocaba.
    #[test]
    fn deshacer_restaurar_una_foto_de_la_pila_conserva_su_fecha() {
        let (dir, mut lib) = setup();
        let vieja = id_de(&lib, "vieja.png");
        let justa = id_de(&lib, "justa.png");
        // Hace 25 años: con la fecha de hoy, la pila no caducaría.
        let t0 = 1_000_000_000;
        poner_fecha(&lib, vieja, t0);
        poner_fecha(&lib, justa, t0);
        apilar(&lib, &[vieja, justa]);

        let movidas = lib.restore_from_trash_in(&[justa], Alcance::Foto).unwrap();
        assert_eq!(movidas.changed, [justa]);
        assert_eq!(enviada_el(&lib, justa), None);
        assert_eq!(pilas(&lib), 0);

        lib.deshacer_movidas(&movidas).unwrap();
        assert_eq!(enviada_el(&lib, justa), Some(t0));
        assert_eq!(enviada_el(&lib, vieja), Some(t0));
        assert_eq!(pilas(&lib), 1);
        sin_problemas(&lib);

        let ahora = t0 + 31 * DAY;
        set_last_open(&lib, ahora - DAY);
        let report = emptied(lib.empty_expired_trash(ahora, false, |_, _| {}).unwrap());
        let mut deleted = report.deleted.clone();
        deleted.sort_unstable();
        assert_eq!(deleted, [vieja.min(justa), vieja.max(justa)]);
        assert!(!file(&dir, "vieja.png").exists());
        assert!(!file(&dir, "justa.png").exists());
        assert_eq!(pilas(&lib), 0);
        sin_problemas(&lib);
    }

    #[test]
    fn con_el_reloj_adelantado_pregunta_y_no_borra() {
        let (dir, mut lib) = setup();
        set_last_open(&lib, HOY - 61 * DAY);
        let result = lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap();
        assert_eq!(
            result,
            AutoEmpty::ClockAhead {
                expired: 2,
                last_open: HOY - 61 * DAY
            }
        );
        assert!(file(&dir, "vieja.png").exists());
        // No guarda la fecha dudosa: la próxima vez vuelve a preguntar.
        assert_eq!(lib.last_open().unwrap(), Some(HOY - 61 * DAY));
        assert!(matches!(
            lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap(),
            AutoEmpty::ClockAhead { .. }
        ));

        // El usuario dice que la fecha está bien.
        let report = emptied(lib.empty_expired_trash(HOY, true, |_, _| {}).unwrap());
        assert_eq!(report.deleted.len(), 2);
        assert_eq!(lib.last_open().unwrap(), Some(HOY));
    }

    #[test]
    fn sin_nada_caducado_no_pregunta_aunque_el_reloj_salte() {
        let (_dir, mut lib) = setup();
        lib.conn
            .execute("UPDATE photos SET trashed_at = NULL", [])
            .unwrap();
        set_last_open(&lib, HOY - 400 * DAY);
        let report = emptied(lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap());
        assert!(report.deleted.is_empty());
        assert_eq!(lib.last_open().unwrap(), Some(HOY));
    }

    #[test]
    fn la_primera_apertura_vacia_sin_preguntar() {
        let (_dir, mut lib) = setup();
        assert_eq!(lib.last_open().unwrap(), None);
        let report = emptied(lib.empty_expired_trash(HOY, false, |_, _| {}).unwrap());
        assert_eq!(report.deleted.len(), 2);
    }

    #[test]
    fn un_reloj_retrasado_no_borra_ni_hace_retroceder_la_fecha() {
        let (dir, mut lib) = setup();
        set_last_open(&lib, HOY);
        let report = emptied(
            lib.empty_expired_trash(HOY - 40 * DAY, false, |_, _| {})
                .unwrap(),
        );
        assert!(report.deleted.is_empty());
        assert!(file(&dir, "vieja.png").exists());
        assert_eq!(lib.last_open().unwrap(), Some(HOY));
    }

    #[test]
    fn lista_la_papelera_con_el_dia_en_que_se_elimina_cada_foto() {
        let (_dir, lib) = setup();
        let entries = lib.trash_entries().unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert_eq!(
            names,
            [
                "Originales/reciente.png",
                "Originales/justa.png",
                "Originales/vieja.png"
            ]
        );
        let expected: String = lib
            .conn
            .query_row(
                "SELECT strftime('%Y-%m-%d', ?1, 'unixepoch', 'localtime')",
                [HOY + DAY],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(entries[0].deletes_on, expected);
    }

    #[test]
    fn vaciar_la_papelera_lista_todas_de_la_mas_antigua_a_la_mas_reciente() {
        let (_dir, lib) = setup();
        let names: Vec<String> = lib
            .trash_ids()
            .unwrap()
            .into_iter()
            .map(|id| {
                lib.conn
                    .query_row("SELECT rel_path FROM photos WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .unwrap()
            })
            .collect();
        assert_eq!(
            names,
            [
                "Originales/vieja.png",
                "Originales/justa.png",
                "Originales/reciente.png"
            ]
        );
    }

    #[test]
    fn importar_una_foto_de_la_papelera_no_la_trae_otra_vez() {
        let (dir, mut lib) = setup();
        let origen = tempfile::tempdir().unwrap();
        fs::copy(file(&dir, "vieja.png"), origen.path().join("vieja.png")).unwrap();
        fs::copy(file(&dir, "fuera.png"), origen.path().join("fuera.png")).unwrap();
        write_png(&origen.path().join("nueva.png"), 10, 10, b"nueva");
        let report = lib.import_from(origen.path()).unwrap();
        assert_eq!(
            (report.copied, report.duplicates, report.in_trash),
            (1, 1, 1)
        );
    }

    /// S-02: la base viaja con la biblioteca y no es de fiar. Una huella
    /// manipulada (`../../../victima`) no puede hacer que el vaciado borre
    /// archivos fuera de `.mnemos/`: con ella, la receta sería
    /// `<tmp>/victima.json` y la miniatura `<tmp>/a/victima.jpg`.
    #[test]
    fn una_huella_manipulada_no_borra_fuera_de_la_biblioteca() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("a").join("lib");
        fs::create_dir_all(root.join(ORIGINALS_DIR)).unwrap();
        let mut lib = Library::create(&root).unwrap();
        let original = root.join(ORIGINALS_DIR).join("foto.png");
        write_png(&original, 10, 10, b"foto");
        lib.index().unwrap();
        // Carpetas que existen en cualquier biblioteca con miniaturas y
        // ediciones: en Linux y macOS, `..` solo se resuelve a través de ellas.
        fs::create_dir_all(root.join(crate::thumbnails::THUMBNAILS_DIR)).unwrap();
        fs::create_dir_all(root.join(crate::edits::EDITS_DIR)).unwrap();
        let victimas = [
            tmp.path().join("a").join("victima.jpg"),
            tmp.path().join("victima.json"),
        ];
        for victima in &victimas {
            fs::write(victima, b"ajeno").unwrap();
        }
        lib.conn
            .execute(
                "UPDATE photos SET content_hash = '../../../victima', trashed_at = ?1",
                [HOY - 40 * DAY],
            )
            .unwrap();
        fs::remove_file(&original).unwrap();

        let report = emptied(lib.empty_expired_trash(HOY, true, |_, _| {}).unwrap());

        assert_eq!(report.deleted.len(), 1);
        for victima in &victimas {
            assert!(victima.exists(), "se ha borrado {}", victima.display());
        }
    }
}
