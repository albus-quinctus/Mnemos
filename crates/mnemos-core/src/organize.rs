//! Favoritos y archivo (spec 006).
//!
//! Cada acción recibe la lista de ids de la selección y la aplica en una sola
//! transacción: o cambian todas las fotos o ninguna. Solo se toca la base de
//! datos; los archivos de imagen no se abren.
//!
//! Devuelven los ids que han cambiado de verdad, en el orden recibido y sin
//! repetir. La interfaz los usa para «Deshacer»: aplicar la acción contraria
//! solo a esas fotos deja la biblioteca como estaba, aunque la selección
//! mezclara fotos que ya eran favoritas o ya estaban archivadas.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use rusqlite::{OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::files::unix_secs;
use crate::library::Library;
use crate::stacks::{
    Alcance, StackUndo, resolver_con_movimiento_en, restore_stacks_tx, sacar_de_sus_pilas,
};

impl Library {
    /// Añade a Favoritos (`true`) o quita de Favoritos (`false`) las fotos
    /// `ids` y las de sus pilas. Los ids que no existen se ignoran.
    pub fn set_favorite(&mut self, ids: &[i64], favorite: bool) -> Result<Vec<i64>> {
        self.set_favorite_in(ids, favorite, Alcance::Pila)
    }

    /// Como [`Library::set_favorite`], con el [`Alcance`] a elegir.
    pub fn set_favorite_in(
        &mut self,
        ids: &[i64],
        favorite: bool,
        alcance: Alcance,
    ) -> Result<Vec<i64>> {
        let ids = self.resolver(ids, alcance)?;
        self.update_each(
            &ids,
            "UPDATE photos SET favorite = ?2 WHERE id = ?1 AND favorite <> ?2",
            Some(i64::from(favorite)),
        )
    }

    /// Archiva (`true`) o desarchiva (`false`) las fotos `ids`. Una foto ya
    /// archivada conserva su fecha de archivo. Los ids que no existen se
    /// ignoran. Actúa sobre las pilas enteras.
    pub fn set_archived(&mut self, ids: &[i64], archived: bool) -> Result<Vec<i64>> {
        Ok(self.set_archived_in(ids, archived, Alcance::Pila)?.changed)
    }

    /// Como [`Library::set_archived`], con el [`Alcance`] a elegir. Con
    /// `Foto`, cada foto que cambia sale de su pila (salvo que la selección
    /// cubra la pila entera, que se mueve intacta).
    pub fn set_archived_in(
        &mut self,
        ids: &[i64],
        archived: bool,
        alcance: Alcance,
    ) -> Result<Movidas> {
        let movimiento = if archived {
            Movimiento::Archivar
        } else {
            Movimiento::Desarchivar
        };
        self.mover(ids, alcance, movimiento)
    }

    /// Cambia de sitio las fotos `ids` (ver [`Movimiento`]) en una sola
    /// transacción.
    pub(crate) fn mover(
        &mut self,
        ids: &[i64],
        alcance: Alcance,
        movimiento: Movimiento,
    ) -> Result<Movidas> {
        let tx = self.conn.transaction()?;
        let movidas = mover_tx(&tx, ids, alcance, movimiento)?;
        tx.commit()?;
        Ok(movidas)
    }

    /// Aplica la acción contraria a la que hizo `movidas`, solo sobre las
    /// fotos que cambiaron, y deja las pilas como estaban antes. Todo en una
    /// sola transacción.
    ///
    /// Deshacer un «Restaurar» devuelve a cada foto la fecha de envío a la
    /// Papelera que tenía (`Movidas::fechas`), para que el plazo de 30 días
    /// no vuelva a empezar (spec 015). Una foto que ya había vuelto a la
    /// Papelera por otro camino conserva la fecha de ese último envío.
    pub fn deshacer_movidas(&mut self, movidas: &Movidas) -> Result<()> {
        let tx = self.conn.transaction()?;
        let hechas = mover_tx(
            &tx,
            &movidas.changed,
            Alcance::Foto,
            movidas.movimiento.contrario(),
        )?;
        if movidas.movimiento == Movimiento::Restaurar {
            devolver_fechas_de_envio(&tx, &hechas.changed, &movidas.fechas)?;
        }
        restore_stacks_tx(&tx, &movidas.pilas)?;
        tx.commit()?;
        Ok(())
    }

    /// Ejecuta `sql` (con `?1` = id y, si hay `value`, `?2`) para cada id dentro de
    /// una transacción. Una fila por sentencia evita el límite de parámetros
    /// de SQLite con selecciones de decenas de miles de fotos.
    pub(crate) fn update_each(
        &mut self,
        ids: &[i64],
        sql: &str,
        value: Option<i64>,
    ) -> Result<Vec<i64>> {
        let tx = self.conn.transaction()?;
        let changed = update_each_tx(&tx, ids, sql, value)?;
        tx.commit()?;
        Ok(changed)
    }
}

/// Cambio de sitio de una foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Movimiento {
    Archivar,
    Desarchivar,
    Papelera,
    Restaurar,
}

impl Movimiento {
    /// La acción que lo deshace.
    fn contrario(self) -> Self {
        match self {
            Self::Archivar => Self::Desarchivar,
            Self::Desarchivar => Self::Archivar,
            Self::Papelera => Self::Restaurar,
            Self::Restaurar => Self::Papelera,
        }
    }

    fn sql(self) -> (&'static str, Option<i64>) {
        match self {
            Self::Archivar => (
                "UPDATE photos SET archived_at = ?2 WHERE id = ?1 AND archived_at IS NULL",
                Some(unix_secs(SystemTime::now())),
            ),
            Self::Desarchivar => (
                "UPDATE photos SET archived_at = NULL WHERE id = ?1 AND archived_at IS NOT NULL",
                None,
            ),
            Self::Papelera => (
                "UPDATE photos SET trashed_at = ?2 WHERE id = ?1 AND trashed_at IS NULL",
                Some(unix_secs(SystemTime::now())),
            ),
            Self::Restaurar => (
                "UPDATE photos SET trashed_at = NULL WHERE id = ?1 AND trashed_at IS NOT NULL",
                None,
            ),
        }
    }
}

/// Lo que cambió una acción de cambio de sitio y lo que hace falta para
/// deshacerla con [`Library::deshacer_movidas`]: la interfaz lo guarda tal
/// cual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Movidas {
    /// Los ids que han cambiado de verdad, en el orden recibido.
    pub changed: Vec<i64>,
    /// Cómo estaban las pilas de las fotos que salieron de ellas.
    pub pilas: StackUndo,
    /// La acción que se hizo.
    pub movimiento: Movimiento,
    /// Solo al restaurar: la fecha de envío a la Papelera (`trashed_at`) que
    /// tenía cada foto que salió, como `(id, fecha)`. «Deshacer» se la
    /// devuelve (ver [`Library::deshacer_movidas`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fechas: Vec<(i64, i64)>,
}

/// Ejecuta `sql` para cada id dentro de la transacción de quien llama.
pub(crate) fn update_each_tx(
    tx: &Transaction,
    ids: &[i64],
    sql: &str,
    value: Option<i64>,
) -> Result<Vec<i64>> {
    let mut changed = Vec::new();
    let mut stmt = tx.prepare(sql)?;
    for &id in ids {
        let rows = match value {
            Some(value) => stmt.execute((id, value))?,
            None => stmt.execute([id])?,
        };
        if rows > 0 {
            changed.push(id);
        }
    }
    Ok(changed)
}

fn mover_tx(
    tx: &Transaction,
    ids: &[i64],
    alcance: Alcance,
    movimiento: Movimiento,
) -> Result<Movidas> {
    // El vídeo de una Live Photo va con su foto (spec 025).
    let ids = resolver_con_movimiento_en(tx, ids, alcance)?;
    // Al restaurar se pierde `trashed_at`: se apunta antes para «Deshacer».
    let antes = match movimiento {
        Movimiento::Restaurar => fechas_de_envio(tx, &ids)?,
        _ => HashMap::new(),
    };
    let (sql, value) = movimiento.sql();
    let changed = update_each_tx(tx, &ids, sql, value)?;
    let fechas = changed
        .iter()
        .filter_map(|id| antes.get(id).map(|&fecha| (*id, fecha)))
        .collect();
    let pilas = match alcance {
        Alcance::Pila => StackUndo::default(),
        Alcance::Foto => sacar_de_sus_pilas(tx, &changed)?,
    };
    Ok(Movidas {
        changed,
        pilas,
        movimiento,
        fechas,
    })
}

/// La fecha de envío a la Papelera de las fotos `ids` que están en ella.
fn fechas_de_envio(tx: &Transaction, ids: &[i64]) -> Result<HashMap<i64, i64>> {
    let mut stmt =
        tx.prepare("SELECT trashed_at FROM photos WHERE id = ?1 AND trashed_at IS NOT NULL")?;
    let mut fechas = HashMap::new();
    for &id in ids {
        if let Some(fecha) = stmt.query_row([id], |r| r.get(0)).optional()? {
            fechas.insert(id, fecha);
        }
    }
    Ok(fechas)
}

/// Pone a las fotos `vueltas` (las que «Deshacer» acaba de devolver a la
/// Papelera con la fecha de hoy) la fecha de envío que tenían en `fechas`.
/// Las demás no se tocan.
fn devolver_fechas_de_envio(
    tx: &Transaction,
    vueltas: &[i64],
    fechas: &[(i64, i64)],
) -> Result<()> {
    let vueltas: HashSet<i64> = vueltas.iter().copied().collect();
    let mut stmt =
        tx.prepare("UPDATE photos SET trashed_at = ?2 WHERE id = ?1 AND trashed_at IS NOT NULL")?;
    for &(id, fecha) in fechas {
        if vueltas.contains(&id) {
            stmt.execute((id, fecha))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn library(n: i64) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        for i in 1..=n {
            tx.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                     VALUES (?1, ?2, 1, ?1, 0)",
                params![i, format!("Originales/{i}.jpg")],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        (dir, lib)
    }

    fn ids_where(lib: &Library, condition: &str) -> Vec<i64> {
        lib.conn
            .prepare(&format!(
                "SELECT id FROM photos WHERE {condition} ORDER BY id"
            ))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn marca_y_desmarca_solo_las_fotos_elegidas() {
        let (_dir, mut lib) = library(5);
        assert_eq!(lib.set_favorite(&[2, 4], true).unwrap(), [2, 4]);
        assert_eq!(ids_where(&lib, "favorite = 1"), [2, 4]);

        assert_eq!(lib.set_favorite(&[4], false).unwrap(), [4]);
        assert_eq!(ids_where(&lib, "favorite = 1"), [2]);
    }

    #[test]
    fn devuelve_solo_lo_que_cambia_para_poder_deshacer() {
        let (_dir, mut lib) = library(4);
        lib.set_favorite(&[1], true).unwrap();
        // Selección mixta: la 1 ya era favorita, la 99 no existe y la 3 va
        // repetida.
        let changed = lib.set_favorite(&[1, 3, 99, 3, 2], true).unwrap();
        assert_eq!(changed, [3, 2]);

        // Deshacer quita solo las que se añadieron: la 1 sigue siendo favorita.
        lib.set_favorite(&changed, false).unwrap();
        assert_eq!(ids_where(&lib, "favorite = 1"), [1]);
    }

    #[test]
    fn archiva_y_desarchiva_conservando_la_fecha_de_archivo() {
        let (_dir, mut lib) = library(3);
        assert_eq!(lib.set_archived(&[1, 2], true).unwrap(), [1, 2]);
        assert_eq!(ids_where(&lib, "archived_at IS NOT NULL"), [1, 2]);

        lib.conn
            .execute("UPDATE photos SET archived_at = 5 WHERE id = 1", [])
            .unwrap();
        assert_eq!(lib.set_archived(&[1, 3], true).unwrap(), [3]);
        let first: i64 = lib
            .conn
            .query_row("SELECT archived_at FROM photos WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(first, 5);

        assert_eq!(lib.set_archived(&[2, 3, 99], false).unwrap(), [2, 3]);
        assert_eq!(ids_where(&lib, "archived_at IS NOT NULL"), [1]);
    }

    #[test]
    fn favorito_y_archivo_son_independientes() {
        let (_dir, mut lib) = library(2);
        lib.set_favorite(&[1], true).unwrap();
        lib.set_archived(&[1], true).unwrap();
        lib.set_archived(&[1], false).unwrap();
        assert_eq!(ids_where(&lib, "favorite = 1"), [1]);
    }

    #[test]
    fn si_falla_a_mitad_no_cambia_ninguna_foto() {
        let (_dir, mut lib) = library(5);
        // Simula un fallo de escritura al llegar a la foto 4.
        lib.conn
            .execute_batch(
                "CREATE TRIGGER fallo BEFORE UPDATE ON photos WHEN NEW.id = 4
                 BEGIN SELECT RAISE(ABORT, 'disco desconectado'); END;",
            )
            .unwrap();
        assert!(lib.set_favorite(&[1, 2, 3, 4, 5], true).is_err());
        assert!(ids_where(&lib, "favorite = 1").is_empty());
        assert!(lib.set_archived(&[1, 2, 3, 4, 5], true).is_err());
        assert!(ids_where(&lib, "archived_at IS NOT NULL").is_empty());
    }

    #[test]
    fn selecciones_enormes_y_vacias() {
        let (_dir, mut lib) = library(40_000);
        let all: Vec<i64> = (1..=40_000).collect();
        assert_eq!(lib.set_favorite(&all, true).unwrap().len(), 40_000);
        assert_eq!(lib.set_archived(&all, true).unwrap().len(), 40_000);
        assert!(lib.set_favorite(&[], true).unwrap().is_empty());
    }

    #[test]
    fn no_toca_los_archivos() {
        let dir = tempfile::tempdir().unwrap();
        let originales = dir.path().join("Originales");
        std::fs::create_dir_all(&originales).unwrap();
        let foto = originales.join("a.jpg");
        std::fs::write(&foto, b"no es un jpeg de verdad").unwrap();
        let antes = std::fs::metadata(&foto).unwrap().modified().unwrap();

        let mut lib = Library::create(dir.path()).unwrap();
        lib.index().unwrap();
        let hash = |lib: &Library| -> Option<String> {
            lib.conn
                .query_row("SELECT content_hash FROM photos", [], |r| r.get(0))
                .unwrap()
        };
        let id: i64 = lib
            .conn
            .query_row("SELECT id FROM photos", [], |r| r.get(0))
            .unwrap();
        let huella = hash(&lib);

        lib.set_favorite(&[id], true).unwrap();
        lib.set_archived(&[id], true).unwrap();
        lib.set_archived(&[id], false).unwrap();
        lib.set_favorite(&[id], false).unwrap();

        assert_eq!(std::fs::read(&foto).unwrap(), b"no es un jpeg de verdad");
        assert_eq!(std::fs::metadata(&foto).unwrap().modified().unwrap(), antes);
        assert_eq!(crate::files::hash_file(&foto).ok(), huella);
    }
}
