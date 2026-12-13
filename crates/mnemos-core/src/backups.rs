//! Copias automáticas de la base de datos (spec 022).
//!
//! `mnemos.db` guarda lo que no está en los originales: álbumes, etiquetas,
//! favoritos, fechas a mano, ediciones a la vista. Se copia entera, con la API
//! de copias de SQLite, en `.mnemos/copias/`:
//!
//! - una vez al día como mucho, al abrir la biblioteca: `mnemos-AAAA-MM-DD.db`;
//! - siempre antes de aplicar una migración:
//!   `mnemos-AAAA-MM-DD-hhmmss-antes-vNN.db`, con la versión copiada.
//!
//! La copia se escribe en `.mnemos/tmp/`, se comprueba con
//! `PRAGMA quick_check` y solo entonces se renombra a su sitio: nunca queda
//! una copia a medias con nombre de copia buena. Los originales no se tocan.
//!
//! Listar y restaurar: [`list_backups`] y [`restore_backup`] trabajan sobre la
//! carpeta de la biblioteca sin abrirla, así que valen también con la base
//! dañada. Restaurar guarda antes la base actual
//! (`mnemos-AAAA-MM-DD-hhmmss-antes-de-restaurar.db`) o, si está dañada, tal
//! cual (`mnemos-AAAA-MM-DD-hhmmss-danada.db`, que ni se lista ni se limpia).
//!
//! Tras guardar una copia nueva y buena se limpian las antiguas: 7 diarias,
//! 3 de antes de migrar y 3 de antes de restaurar. Cada tipo se cuenta por
//! separado y solo se borran archivos de `.mnemos/copias/` con nombre de copia.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, MAIN_DB, OpenFlags};

use crate::error::{Error, Result};
use crate::files::sync_file;
use crate::library::{DATA_DIR, Library, TMP_DIR};

/// Carpeta de las copias dentro de `.mnemos/`.
pub const BACKUP_DIR: &str = "copias";
/// Prefijo de los archivos temporales de copia en `.mnemos/tmp/`.
const TMP_PREFIX: &str = "copia-";

/// Copias diarias que se guardan.
pub const KEEP_DAILY: usize = 7;
/// Copias de antes de migrar que se guardan.
pub const KEEP_BEFORE_MIGRATION: usize = 3;
/// Copias de antes de restaurar que se guardan.
pub const KEEP_BEFORE_RESTORE: usize = 3;

/// Tipo de una copia, según su nombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupKind {
    /// Copia diaria al abrir: `mnemos-AAAA-MM-DD.db`.
    Daily,
    /// Copia de antes de migrar desde la versión indicada.
    BeforeMigration(u32),
    /// Copia de antes de restaurar.
    BeforeRestore,
}

impl BackupKind {
    /// Índice del grupo en el que se cuenta.
    fn group(self) -> usize {
        match self {
            BackupKind::Daily => 0,
            BackupKind::BeforeMigration(_) => 1,
            BackupKind::BeforeRestore => 2,
        }
    }
}

/// `n` dígitos ASCII exactos, como número.
fn digits(s: &str, n: usize) -> Option<u32> {
    if s.len() == n && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

/// `AAAA-MM-DD` con rangos razonables.
fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if s.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    matches!(
        (digits(&s[0..4], 4), digits(&s[5..7], 2), digits(&s[8..10], 2)),
        (Some(y), Some(m), Some(d)) if y >= 2000 && (1..=12).contains(&m) && (1..=31).contains(&d)
    )
}

/// `hhmmss` con rangos razonables.
fn valid_time(s: &str) -> bool {
    if s.len() != 6 || !s.is_ascii() {
        return false;
    }
    matches!(
        (digits(&s[0..2], 2), digits(&s[2..4], 2), digits(&s[4..6], 2)),
        (Some(h), Some(m), Some(x)) if h < 24 && m < 60 && x < 60
    )
}

/// Reconoce un nombre de copia. Devuelve su tipo y una clave que, comparada
/// como texto, ordena las copias del mismo tipo de más antigua a más reciente.
/// Cualquier otro nombre da `None`.
pub fn parse_backup_name(name: &str) -> Option<(BackupKind, String)> {
    let rest = name.strip_prefix("mnemos-")?.strip_suffix(".db")?;
    if rest.len() == 10 {
        return valid_date(rest).then(|| (BackupKind::Daily, rest.to_string()));
    }
    let (stamp, tail) = (rest.get(..17)?, rest.get(17..)?);
    if !valid_date(stamp.get(..10)?)
        || stamp.as_bytes()[10] != b'-'
        || !valid_time(stamp.get(11..)?)
    {
        return None;
    }
    if tail == "-antes-de-restaurar" {
        return Some((BackupKind::BeforeRestore, stamp.to_string()));
    }
    let v = tail.strip_prefix("-antes-v")?;
    if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: u32 = v.parse().ok().filter(|v| *v >= 1)?;
    Some((BackupKind::BeforeMigration(v), format!("{stamp}-{v:010}")))
}

/// Borra las copias que pasan de lo que se guarda de cada tipo. Devuelve las
/// rutas borradas. Solo mira archivos normales de `dir` (sin recursión, sin
/// enlaces ni carpetas) con nombre de copia. El orden sale del nombre, no de
/// la fecha de modificación del archivo.
pub(crate) fn prune_backups(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut groups: [Vec<(String, PathBuf)>; 3] = Default::default();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !fs::symlink_metadata(&path)?.is_file() {
            continue;
        }
        let Some((kind, key)) = entry.file_name().to_str().and_then(parse_backup_name) else {
            continue;
        };
        groups[kind.group()].push((key, path));
    }
    let keep = [KEEP_DAILY, KEEP_BEFORE_MIGRATION, KEEP_BEFORE_RESTORE];
    let mut removed = Vec::new();
    for (group, keep) in groups.iter_mut().zip(keep) {
        // De más reciente a más antigua.
        group.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in group.iter().skip(keep) {
            fs::remove_file(path)?;
            removed.push(path.clone());
        }
    }
    Ok(removed)
}

/// Momento local del equipo, `("2026-11-24", "103205")`.
fn now_local(conn: &Connection) -> Result<(String, String)> {
    Ok(conn.query_row(
        "SELECT date('now', 'localtime'), strftime('%H%M%S', 'now', 'localtime')",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Abre en solo lectura una base que no es de fiar (una copia), sin confiar en
/// su esquema ([`crate::db::harden`]).
fn open_read_only(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    crate::db::harden(&conn)?;
    Ok(conn)
}

/// Comprueba con `PRAGMA quick_check` la base de `conn`.
pub(crate) fn quick_check(conn: &Connection) -> Result<bool> {
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows == ["ok"])
}

/// Copia la base de `conn` en `data_dir/copias/name` pasando por
/// `data_dir/tmp/`. Devuelve la ruta de la copia.
pub(crate) fn write_backup(conn: &Connection, data_dir: &Path, name: &str) -> Result<PathBuf> {
    let tmp_dir = data_dir.join(TMP_DIR);
    let dir = data_dir.join(BACKUP_DIR);
    fs::create_dir_all(&tmp_dir)?;
    fs::create_dir_all(&dir)?;
    let tmp = tmp_dir.join(format!("{TMP_PREFIX}{name}"));
    let _ = fs::remove_file(&tmp);
    let result = (|| -> Result<PathBuf> {
        conn.backup(MAIN_DB, &tmp, None::<fn(rusqlite::backup::Progress)>)?;
        let ok = {
            let copy = open_read_only(&tmp)?;
            quick_check(&copy)?
        };
        if !ok {
            return Err(Error::BackupDamaged(tmp.clone()));
        }
        // La copia tiene que estar en el disco antes de llevar su nombre.
        sync_file(&tmp)?;
        let dest = dir.join(name);
        fs::rename(&tmp, &dest)?;
        // La copia ya está guardada: un fallo al limpiar no la invalida.
        let _ = prune_backups(&dir);
        Ok(dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Copia de antes de migrar la base de `db_path` desde la versión `version`.
pub(crate) fn backup_before_migration(
    conn: &Connection,
    db_path: &Path,
    version: u32,
) -> Result<PathBuf> {
    let data_dir = db_path.parent().unwrap_or(Path::new("."));
    let (day, time) = now_local(conn)?;
    write_backup(
        conn,
        data_dir,
        &format!("mnemos-{day}-{time}-antes-v{version}.db"),
    )
}

/// Borra las copias a medias que dejó una copia interrumpida (disco
/// desconectado, programa cerrado). Solo toca `.mnemos/tmp/copia-*`.
fn clean_partial(data_dir: &Path) {
    let Ok(entries) = fs::read_dir(data_dir.join(TMP_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(TMP_PREFIX))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl Library {
    fn data_dir(&self) -> PathBuf {
        self.root.join(DATA_DIR)
    }

    /// La copia diaria (spec 022): si aún no hay copia de hoy, la hace.
    /// Devuelve su ruta, o `None` si ya existía. Antes limpia las copias a
    /// medias de una vez anterior.
    pub fn daily_backup(&self) -> Result<Option<PathBuf>> {
        let data_dir = self.data_dir();
        clean_partial(&data_dir);
        let (day, _) = now_local(&self.conn)?;
        let name = format!("mnemos-{day}.db");
        if data_dir.join(BACKUP_DIR).join(&name).exists() {
            return Ok(None);
        }
        write_backup(&self.conn, &data_dir, &name).map(Some)
    }
}

/// Una copia de la base tal como la ve [`list_backups`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    /// Nombre del archivo en `.mnemos/copias/`.
    pub name: String,
    pub kind: BackupKind,
    /// `AAAA-MM-DD` en las diarias, `AAAA-MM-DD hh:mm:ss` en las demás.
    pub fecha: String,
    pub bytes: u64,
    /// Versión del esquema de la copia, si se pudo leer.
    pub schema: Option<u32>,
    /// Fotos que cuenta la copia (también las de la Papelera).
    pub photos: Option<u64>,
    /// `false` si la copia no pasa `PRAGMA quick_check`, no tiene los objetos
    /// de su versión de esquema o tiene huellas no válidas.
    pub ok: bool,
}

/// Lo que ha hecho [`restore_backup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReport {
    /// Nombre de la copia restaurada.
    pub restored: String,
    /// Dónde ha quedado la base anterior: la copia de antes de restaurar, o la
    /// base dañada guardada tal cual.
    pub safety: Option<PathBuf>,
    /// Versión del esquema de la copia si hubo que migrarla.
    pub migrated_from: Option<u32>,
}

fn fecha_de(kind: BackupKind, key: &str) -> String {
    match kind {
        BackupKind::Daily => key.to_string(),
        _ => format!(
            "{} {}:{}:{}",
            &key[..10],
            &key[11..13],
            &key[13..15],
            &key[15..17]
        ),
    }
}

/// Comprueba una copia antes de usarla, que no es de fiar: pasa
/// `PRAGMA quick_check`, es una base de MNEMOS (versión 1 o más), tiene
/// exactamente los objetos de su versión de esquema
/// ([`crate::db::schema_valid`]: sin disparadores, vistas, índices ni tablas
/// ajenos, y sin que le falte ninguno propio) y sus huellas son válidas
/// ([`crate::db::hashes_valid`]). MNEMOS nunca guarda copias de la versión 0.
fn backup_good(conn: &Connection) -> Result<bool> {
    Ok(quick_check(conn)?
        && crate::db::schema_version(conn)? > 0
        && crate::db::schema_valid(conn)?
        && crate::db::hashes_valid(conn)?)
}

/// Lee una copia en solo lectura: (versión, fotos, buena). Una copia que no
/// pasa [`backup_good`] no es buena: restaurarla se rechazaría.
fn inspect(path: &Path) -> (Option<u32>, Option<u64>, bool) {
    let Ok(conn) = open_read_only(path) else {
        return (None, None, false);
    };
    if !matches!(backup_good(&conn), Ok(true)) {
        return (None, None, false);
    }
    let schema = crate::db::schema_version(&conn).ok();
    let photos = conn
        .query_row("SELECT count(*) FROM photos", [], |r| r.get::<_, i64>(0))
        .ok()
        .and_then(|n| u64::try_from(n).ok());
    (schema, photos, true)
}

/// Las copias de `.mnemos/copias/`, de más reciente a más antigua. No abre la
/// biblioteca. Solo cuenta archivos normales con nombre de copia.
pub fn list_backups(root: &Path) -> Result<Vec<BackupInfo>> {
    let dir = root.join(DATA_DIR).join(BACKUP_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some((kind, key)) = parse_backup_name(&name) else {
            continue;
        };
        let (schema, photos, ok) = inspect(&path);
        let info = BackupInfo {
            fecha: fecha_de(kind, &key),
            name,
            kind,
            bytes: meta.len(),
            schema,
            photos,
            ok,
        };
        found.push((key, info));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(found.into_iter().map(|(_, i)| i).collect())
}

/// `mnemos.db` más el sufijo de uno de sus archivos auxiliares.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

const SIDE_FILES: [&str; 4] = ["", "-journal", "-wal", "-shm"];

/// Copia a `tmp/` los archivos auxiliares de la base (journal, wal, shm) tal
/// como están, antes de abrirla: abrir una base con un journal viejo puede
/// borrarlo. Devuelve (sufijo, ruta de la copia).
fn snapshot_side_files(
    tmp_dir: &Path,
    db_path: &Path,
    kept: &str,
) -> Result<Vec<(&'static str, PathBuf)>> {
    let mut snaps: Vec<(&'static str, PathBuf)> = Vec::new();
    for suffix in &SIDE_FILES[1..] {
        let from = with_suffix(db_path, suffix);
        if fs::symlink_metadata(&from).is_err() {
            continue;
        }
        let aside = tmp_dir.join(format!("{TMP_PREFIX}{kept}{suffix}"));
        snaps.push((suffix, aside.clone()));
        if let Err(e) = fs::copy(&from, &aside) {
            discard(&snaps);
            return Err(e.into());
        }
    }
    Ok(snaps)
}

fn discard(snaps: &[(&str, PathBuf)]) {
    for (_, aside) in snaps {
        let _ = fs::remove_file(aside);
    }
}

/// Guarda tal cual la base dañada y sus archivos auxiliares ya copiados en
/// `.mnemos/copias/<kept>`. Devuelve la ruta de la base guardada.
fn keep_damaged(
    data_dir: &Path,
    db_path: &Path,
    kept: &str,
    snaps: &[(&str, PathBuf)],
) -> Result<PathBuf> {
    let dir = data_dir.join(BACKUP_DIR);
    let aside = data_dir.join(TMP_DIR).join(format!("{TMP_PREFIX}{kept}"));
    let result = (|| -> Result<()> {
        fs::copy(db_path, &aside)?;
        sync_file(&aside)?;
        fs::rename(&aside, dir.join(kept))?;
        for (suffix, aside) in snaps {
            fs::rename(aside, dir.join(format!("{kept}{suffix}")))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(aside);
        discard(snaps);
        return Err(e);
    }
    Ok(dir.join(kept))
}

/// Restaura la copia `name` de `.mnemos/copias/` como base de la biblioteca.
///
/// Con la base actual sana, la guarda antes como copia «antes de restaurar»
/// (si no se puede, no restaura) y vuelca encima la copia con la API de SQLite.
/// Con la base dañada la guarda tal cual y pone la copia en su lugar con un
/// renombrado. Después aplica las migraciones que falten. No hace copia diaria
/// ni toca los originales. Cierra antes cualquier `Library` abierta en `root`.
pub fn restore_backup(root: &Path, name: &str) -> Result<RestoreReport> {
    let data_dir = root.join(DATA_DIR);
    let db_path = data_dir.join(crate::library::DB_FILE);
    if fs::symlink_metadata(&db_path).is_err() {
        return Err(Error::NotALibrary(root.to_owned()));
    }
    let not_found = || Error::BackupNotFound(name.to_owned());
    if parse_backup_name(name).is_none() || name.contains(['/', '\\']) || name.contains("..") {
        return Err(not_found());
    }
    let source = data_dir.join(BACKUP_DIR).join(name);
    if !fs::symlink_metadata(&source).is_ok_and(|m| m.is_file()) {
        return Err(not_found());
    }

    // La copia elegida se pasa a `tmp/` y se trabaja con esa: limpiar las
    // copias viejas al guardar la de seguridad no puede quitarla de en medio.
    let tmp_dir = data_dir.join(TMP_DIR);
    fs::create_dir_all(&tmp_dir)?;
    let staged = tmp_dir.join(format!("restaurar-{name}"));
    let _ = fs::remove_file(&staged);
    let result = restore_staged(&data_dir, &db_path, &source, &staged, name);
    let _ = fs::remove_file(&staged);
    result
}

fn restore_staged(
    data_dir: &Path,
    db_path: &Path,
    source: &Path,
    staged: &Path,
    name: &str,
) -> Result<RestoreReport> {
    fs::copy(source, staged)?;
    let version = {
        let copy = open_read_only(staged)?;
        // Una copia con objetos ajenos al esquema (S-08) o huellas no válidas
        // (S-02) está manipulada: se rechaza como dañada antes de tocar la
        // base actual.
        let good = match backup_good(&copy) {
            Ok(good) => good,
            Err(e) if matches!(&e, Error::Db(_)) && crate::db::is_damage(&e) => false,
            Err(e) => return Err(e),
        };
        if !good {
            return Err(Error::RestoreBackupDamaged(name.to_owned()));
        }
        crate::db::schema_version(&copy)?
    };
    if version > crate::db::SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            found: version,
            supported: crate::db::SCHEMA_VERSION,
        });
    }
    sync_file(staged)?;

    let (day, time) = now_local(&Connection::open_in_memory()?)?;
    let kept = format!("mnemos-{day}-{time}-danada.db");
    let snaps = snapshot_side_files(&data_dir.join(TMP_DIR), db_path, &kept)?;
    let result = replace_db(data_dir, db_path, staged, &day, &time, &kept, &snaps);
    discard(&snaps);
    let safety = result?;

    // Aplica las migraciones que falten (con su copia antes de migrar).
    drop(crate::db::open(db_path)?);
    Ok(RestoreReport {
        restored: name.to_owned(),
        safety: Some(safety),
        migrated_from: (version > 0 && version < crate::db::SCHEMA_VERSION).then_some(version),
    })
}

fn replace_db(
    data_dir: &Path,
    db_path: &Path,
    staged: &Path,
    day: &str,
    time: &str,
    kept: &str,
    snaps: &[(&str, PathBuf)],
) -> Result<PathBuf> {
    match open_current(db_path)? {
        Some(mut conn) => {
            let safety = write_backup(
                &conn,
                data_dir,
                &format!("mnemos-{day}-{time}-antes-de-restaurar.db"),
            )?;
            conn.restore(MAIN_DB, staged, None::<fn(rusqlite::backup::Progress)>)?;
            Ok(safety)
        }
        None => {
            let safety = keep_damaged(data_dir, db_path, kept, snaps)?;
            let in_use = |_| Error::RestoreInUse(db_path.to_owned());
            // Un journal viejo aplicado a la base nueva la estropearía.
            for suffix in &SIDE_FILES[1..] {
                let side = with_suffix(db_path, suffix);
                if fs::symlink_metadata(&side).is_ok() {
                    fs::remove_file(&side).map_err(in_use)?;
                }
            }
            fs::rename(staged, db_path).map_err(in_use)?;
            Ok(safety)
        }
    }
}

/// Abre la base actual. `None` si está dañada; los demás fallos (base
/// bloqueada, disco) se devuelven como error: no son motivo para sustituirla.
fn open_current(db_path: &Path) -> Result<Option<Connection>> {
    let attempt = (|| -> Result<Connection> {
        let conn = Connection::open(db_path)?;
        crate::db::harden(&conn)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        if !quick_check(&conn)? {
            return Err(Error::DatabaseDamaged(db_path.to_owned()));
        }
        Ok(conn)
    })();
    match attempt {
        Ok(conn) => Ok(Some(conn)),
        Err(Error::DatabaseDamaged(_)) => Ok(None),
        Err(e) if crate::db::is_damage(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nombres(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .map(|e| {
                e.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn una_copia_diaria_como_mucho() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("Viaje").unwrap();

        let copia = lib.daily_backup().unwrap().unwrap();
        let (day, _) = now_local(&lib.conn).unwrap();
        assert_eq!(
            copia.file_name().unwrap().to_str(),
            Some(format!("mnemos-{day}.db").as_str())
        );
        // La copia es una base completa y buena, con los mismos datos.
        let c = Connection::open(&copia).unwrap();
        assert!(quick_check(&c).unwrap());
        let albums: i64 = c
            .query_row("SELECT count(*) FROM albums", [], |r| r.get(0))
            .unwrap();
        assert_eq!(albums, 1);

        assert_eq!(lib.daily_backup().unwrap(), None);
        let copias = dir.path().join(DATA_DIR).join(BACKUP_DIR);
        assert_eq!(nombres(&copias).len(), 1);
        assert!(nombres(&dir.path().join(DATA_DIR).join(TMP_DIR)).is_empty());
    }

    #[test]
    fn limpia_las_copias_a_medias() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let tmp = dir.path().join(DATA_DIR).join(TMP_DIR);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("copia-mnemos-2020-01-01.db"), b"a medias").unwrap();
        fs::write(tmp.join("otra-cosa"), b"no es mia").unwrap();
        lib.daily_backup().unwrap();
        assert_eq!(nombres(&tmp), ["otra-cosa"]);
    }

    #[test]
    fn copia_antes_de_migrar() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join(DATA_DIR);
        fs::create_dir_all(&data).unwrap();
        let db_path = data.join("mnemos.db");
        {
            let mut conn = Connection::open(&db_path).unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute_batch(crate::db::FIRST_MIGRATION).unwrap();
            tx.pragma_update(None, "user_version", 1).unwrap();
            tx.commit().unwrap();
        }
        let conn = crate::db::open(&db_path).unwrap();
        assert_eq!(
            crate::db::schema_version(&conn).unwrap(),
            crate::db::SCHEMA_VERSION
        );
        let copias = nombres(&data.join(BACKUP_DIR));
        assert_eq!(copias.len(), 1, "{copias:?}");
        assert!(copias[0].ends_with("-antes-v1.db"), "{copias:?}");
        let copia = Connection::open(data.join(BACKUP_DIR).join(&copias[0])).unwrap();
        assert_eq!(crate::db::schema_version(&copia).unwrap(), 1);

        // Abrirla otra vez, ya al día, no copia nada.
        drop(conn);
        crate::db::open(&db_path).unwrap();
        assert_eq!(nombres(&data.join(BACKUP_DIR)).len(), 1);
    }

    fn dia(n: u32) -> String {
        format!("mnemos-2020-01-{n:02}.db")
    }

    fn crea(dir: &Path, names: &[String]) {
        fs::create_dir_all(dir).unwrap();
        for n in names {
            fs::write(dir.join(n), b"x").unwrap();
        }
    }

    #[test]
    fn reconoce_los_nombres_de_copia() {
        use BackupKind::*;
        let k = |n: &str| parse_backup_name(n);
        assert_eq!(k("mnemos-2026-11-24.db").unwrap().0, Daily);
        assert_eq!(
            k("mnemos-2026-11-24-103205-antes-v3.db").unwrap().0,
            BeforeMigration(3)
        );
        assert_eq!(
            k("mnemos-2026-11-24-103205-antes-de-restaurar.db")
                .unwrap()
                .0,
            BeforeRestore
        );
        // La clave ordena por fecha, hora y versión.
        assert!(
            k("mnemos-2026-11-24-103205-antes-v2.db").unwrap().1
                < k("mnemos-2026-11-24-103205-antes-v10.db").unwrap().1
        );
        assert!(k("mnemos-2026-11-24.db").unwrap().1 < k("mnemos-2026-11-25.db").unwrap().1);
        for malo in [
            "mnemos.db",
            "mnemos-2020-1-01.db",
            "mnemos-2020-13-01.db",
            "mnemos-2020-00-01.db",
            "mnemos-2020-01-32.db",
            "mnemos-2020-01-01.db.bak",
            "copia-mnemos-2020-01-01.db",
            "mnemos-2020-01-01-103205-antes-v.db",
            "mnemos-2020-01-01-103205-antes-v0.db",
            "mnemos-2020-01-01-103205-antes-vx.db",
            "mnemos-2020-01-01-253205-antes-v1.db",
            "mnemos-2020-01-01-1032-antes-v1.db",
            "mnemos-2020-01-01-103205-antes-de-restaurar.db.bak",
            "mnemos-2020-01-01-103205.db",
            "mnemos-2020-01-0é.db",
            "mnemos-+020-01-01.db",
        ] {
            assert!(k(malo).is_none(), "{malo}");
        }
    }

    #[test]
    fn guarda_7_diarias_3_antes_de_migrar_3_antes_de_restaurar() {
        let dir = tempfile::tempdir().unwrap();
        let mut names: Vec<String> = (1..=10).map(dia).collect();
        names.extend((1..=5).map(|n| format!("mnemos-2020-02-0{n}-100000-antes-v{n}.db")));
        names.extend((1..=5).map(|n| format!("mnemos-2020-03-0{n}-100000-antes-de-restaurar.db")));
        crea(dir.path(), &names);
        let borradas = prune_backups(dir.path()).unwrap();
        assert_eq!(borradas.len(), 3 + 2 + 2);
        let quedan = nombres(dir.path());
        assert_eq!(quedan.len(), 13);
        assert!(!quedan.contains(&dia(3)) && quedan.contains(&dia(4)) && quedan.contains(&dia(10)));
        assert!(!quedan.contains(&"mnemos-2020-02-02-100000-antes-v2.db".to_string()));
        assert!(quedan.contains(&"mnemos-2020-02-03-100000-antes-v3.db".to_string()));
        assert!(!quedan.contains(&"mnemos-2020-03-02-100000-antes-de-restaurar.db".to_string()));
        assert!(quedan.contains(&"mnemos-2020-03-03-100000-antes-de-restaurar.db".to_string()));
    }

    #[test]
    fn los_tipos_se_cuentan_por_separado() {
        let dir = tempfile::tempdir().unwrap();
        // Tres de antes de migrar, más recientes que las diarias, no las desplazan.
        let mut names: Vec<String> = (1..=7).map(dia).collect();
        names.extend((1..=3).map(|n| format!("mnemos-2030-01-0{n}-100000-antes-v{n}.db")));
        names.push("mnemos-2030-01-01-100000-antes-de-restaurar.db".into());
        crea(dir.path(), &names);
        assert!(prune_backups(dir.path()).unwrap().is_empty());
        assert_eq!(nombres(dir.path()).len(), 11);
    }

    #[test]
    fn la_limpieza_no_toca_otros_archivos() {
        let dir = tempfile::tempdir().unwrap();
        let copias = dir.path().join(DATA_DIR).join(BACKUP_DIR);
        let mut names: Vec<String> = (1..=9).map(dia).collect();
        names.extend(["notas.txt".into(), "mnemos-2020-01-01.db.bak".into()]);
        crea(&copias, &names);
        // Carpeta con nombre de copia antigua.
        fs::create_dir(copias.join("mnemos-2019-01-01.db")).unwrap();
        fs::write(copias.join("mnemos-2019-01-01.db").join("dentro"), b"x").unwrap();
        #[cfg(unix)]
        {
            let fuera = dir.path().join("fuera.db");
            fs::write(&fuera, b"x").unwrap();
            std::os::unix::fs::symlink(&fuera, copias.join("mnemos-2018-01-01.db")).unwrap();
        }
        // Fuera de la carpeta de copias, con nombre válido.
        let data = dir.path().join(DATA_DIR);
        fs::write(data.join("mnemos.db"), b"base").unwrap();
        let sueltas: Vec<String> = (1..=9).map(dia).collect();
        crea(&data, &sueltas);
        crea(dir.path(), &sueltas);

        let borradas = prune_backups(&copias).unwrap();
        assert_eq!(borradas.len(), 2);
        let quedan = nombres(&copias);
        assert!(quedan.contains(&"notas.txt".to_string()));
        assert!(quedan.contains(&"mnemos-2020-01-01.db.bak".to_string()));
        assert!(copias.join("mnemos-2019-01-01.db").join("dentro").exists());
        #[cfg(unix)]
        assert!(fs::symlink_metadata(copias.join("mnemos-2018-01-01.db")).is_ok());
        #[cfg(unix)]
        assert!(dir.path().join("fuera.db").exists());
        assert_eq!(fs::read(data.join("mnemos.db")).unwrap(), b"base");
        // Las 9 sueltas, `.mnemos` y, en Unix, `fuera.db`.
        assert_eq!(nombres(dir.path()).len(), 9 + 1 + usize::from(cfg!(unix)));
        assert_eq!(
            nombres(&data)
                .iter()
                .filter(|n| n.starts_with("mnemos-2020"))
                .count(),
            9
        );
    }

    #[test]
    fn la_copia_diaria_limpia_despues() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let copias = dir.path().join(DATA_DIR).join(BACKUP_DIR);
        crea(&copias, &(1..=7).map(dia).collect::<Vec<_>>());
        let nueva = lib.daily_backup().unwrap().unwrap();
        assert!(nueva.exists());
        let quedan = nombres(&copias);
        assert_eq!(quedan.len(), 7);
        assert!(!quedan.contains(&dia(1)) && quedan.contains(&dia(2)));
    }

    #[test]
    fn la_copia_antes_de_migrar_limpia_despues() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let data = dir.path().join(DATA_DIR);
        let copias = data.join(BACKUP_DIR);
        let viejas: Vec<String> = (1..=3)
            .map(|n| format!("mnemos-2020-01-0{n}-100000-antes-v{n}.db"))
            .collect();
        crea(&copias, &viejas);
        crea(&copias, &[dia(1)]);
        let nueva = backup_before_migration(&lib.conn, &data.join("mnemos.db"), 9).unwrap();
        assert!(nueva.exists());
        let quedan = nombres(&copias);
        assert_eq!(quedan.len(), 4, "{quedan:?}");
        assert!(!quedan.contains(&viejas[0]) && quedan.contains(&viejas[1]));
        assert!(quedan.contains(&dia(1)));
    }

    #[test]
    fn no_limpia_si_ya_habia_copia_de_hoy() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let (day, _) = now_local(&lib.conn).unwrap();
        let copias = dir.path().join(DATA_DIR).join(BACKUP_DIR);
        let mut names: Vec<String> = (1..=8).map(dia).collect();
        names.push(format!("mnemos-{day}.db"));
        crea(&copias, &names);
        assert_eq!(lib.daily_backup().unwrap(), None);
        assert_eq!(nombres(&copias).len(), 9);
    }

    // --- listar y restaurar ---

    fn carpeta_copias(root: &Path) -> PathBuf {
        root.join(DATA_DIR).join(BACKUP_DIR)
    }

    fn albums(conn: &Connection) -> i64 {
        conn.query_row("SELECT count(*) FROM albums", [], |r| r.get(0))
            .unwrap()
    }

    /// Guarda una copia con el nombre dado de la base de `lib`.
    fn guarda(lib: &Library, name: &str) -> PathBuf {
        write_backup(&lib.conn, &lib.data_dir(), name).unwrap()
    }

    #[test]
    fn lista_ordena_y_tipifica() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("A").unwrap();
        guarda(&lib, "mnemos-2026-11-24.db");
        guarda(&lib, "mnemos-2026-11-25-100000-antes-v3.db");
        guarda(&lib, "mnemos-2026-11-26-090102-antes-de-restaurar.db");
        let copias = carpeta_copias(dir.path());
        fs::write(copias.join("mnemos-2026-11-27.db"), b"esto no es una base").unwrap();
        let v = list_backups(dir.path()).unwrap();
        let nombres: Vec<_> = v.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            nombres,
            [
                "mnemos-2026-11-27.db",
                "mnemos-2026-11-26-090102-antes-de-restaurar.db",
                "mnemos-2026-11-25-100000-antes-v3.db",
                "mnemos-2026-11-24.db",
            ]
        );
        assert!(!v[0].ok && v[0].schema.is_none() && v[0].photos.is_none());
        assert_eq!(v[0].bytes, 19);
        assert_eq!(v[1].kind, BackupKind::BeforeRestore);
        assert_eq!(v[1].fecha, "2026-11-26 09:01:02");
        assert_eq!(v[2].kind, BackupKind::BeforeMigration(3));
        assert_eq!(v[3].kind, BackupKind::Daily);
        assert_eq!(v[3].fecha, "2026-11-24");
        assert!(v[3].ok && v[3].photos == Some(0));
        assert_eq!(v[3].schema, Some(crate::db::SCHEMA_VERSION));
    }

    #[test]
    fn lista_sin_carpeta_y_con_base_danada() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list_backups(dir.path()).unwrap().is_empty());
        let lib = Library::create(dir.path()).unwrap();
        guarda(&lib, "mnemos-2026-11-24.db");
        drop(lib);
        fs::write(dir.path().join(DATA_DIR).join("mnemos.db"), b"basura").unwrap();
        assert_eq!(list_backups(dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn lista_ignora_ajenos_y_enlaces() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let buena = guarda(&lib, "mnemos-2026-11-24.db");
        let copias = carpeta_copias(dir.path());
        fs::write(copias.join("notas.txt"), b"x").unwrap();
        fs::write(copias.join("mnemos-2026-11-24-100000-danada.db"), b"x").unwrap();
        fs::create_dir(copias.join("mnemos-2019-01-01.db")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&buena, copias.join("mnemos-2018-01-01.db")).unwrap();
        #[cfg(not(unix))]
        let _ = buena;
        let v = list_backups(dir.path()).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name, "mnemos-2026-11-24.db");
    }

    #[test]
    fn restaurar_rechaza_nombres_que_no_valen() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        let antes = fs::read(lib.data_dir().join("mnemos.db")).unwrap();
        guarda(&lib, "mnemos-2026-11-24.db");
        fs::write(dir.path().join("x.db"), b"x").unwrap();
        fs::write(lib.data_dir().join("mnemos-2026-11-23.db"), b"x").unwrap();
        drop(lib);
        for malo in [
            "../x.db",
            "a/b.db",
            "a\\b.db",
            "..\\x.db",
            "mnemos.db",
            "notas.txt",
            "../mnemos-2026-11-23.db",
            "mnemos-2026-11-30.db",
            "",
        ] {
            assert!(
                matches!(
                    restore_backup(dir.path(), malo),
                    Err(Error::BackupNotFound(_))
                ),
                "{malo}"
            );
        }
        // Una carpeta con nombre de copia tampoco vale.
        fs::create_dir(carpeta_copias(dir.path()).join("mnemos-2019-01-01.db")).unwrap();
        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2019-01-01.db"),
            Err(Error::BackupNotFound(_))
        ));
        assert_eq!(
            fs::read(dir.path().join(DATA_DIR).join("mnemos.db")).unwrap(),
            antes
        );
        assert_eq!(nombres(&carpeta_copias(dir.path())).len(), 2);
    }

    #[test]
    fn restaurar_sin_biblioteca() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2026-11-24.db"),
            Err(Error::NotALibrary(_))
        ));
    }

    #[test]
    fn restaurar_devuelve_los_datos_y_guarda_la_base_anterior() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("Viaje").unwrap();
        guarda(&lib, "mnemos-2026-11-24.db");
        lib.create_album("Despues").unwrap();
        drop(lib);
        // Un original de la biblioteca: no debe cambiar.
        let original = dir.path().join("foto.jpg");
        fs::write(&original, b"original").unwrap();

        let r = restore_backup(dir.path(), "mnemos-2026-11-24.db").unwrap();
        assert_eq!(r.restored, "mnemos-2026-11-24.db");
        assert_eq!(r.migrated_from, None);
        let safety = r.safety.unwrap();
        assert!(
            safety
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .ends_with("-antes-de-restaurar.db"),
            "{safety:?}"
        );
        assert_eq!(safety.parent().unwrap(), carpeta_copias(dir.path()));
        // La base anterior, con el álbum nuevo, quedó en la copia de seguridad.
        let s = Connection::open(&safety).unwrap();
        assert_eq!(albums(&s), 2);

        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(albums(&lib.conn), 1);
        assert!(crate::db::schema_version(&lib.conn).unwrap() == crate::db::SCHEMA_VERSION);
        drop(lib);
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert!(nombres(&dir.path().join(DATA_DIR).join(TMP_DIR)).is_empty());
        // Restaurar no hace copia diaria: abrir con Library::open tampoco.
        let tipos: Vec<_> = list_backups(dir.path())
            .unwrap()
            .into_iter()
            .map(|b| b.kind)
            .collect();
        assert_eq!(tipos.iter().filter(|k| **k == BackupKind::Daily).count(), 1);
    }

    #[test]
    fn restaurar_la_copia_de_seguridad_mas_vieja_no_la_pierde() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for n in 1..=3 {
            guarda(
                &lib,
                &format!("mnemos-2020-01-0{n}-100000-antes-de-restaurar.db"),
            );
        }
        drop(lib);
        let r = restore_backup(dir.path(), "mnemos-2020-01-01-100000-antes-de-restaurar.db");
        assert!(r.is_ok(), "{r:?}");
    }

    #[test]
    fn restaurar_una_copia_de_esquema_antiguo_la_migra() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("Nuevo").unwrap();
        drop(lib);
        let vieja = carpeta_copias(dir.path()).join("mnemos-2020-01-01.db");
        fs::create_dir_all(vieja.parent().unwrap()).unwrap();
        {
            let mut conn = Connection::open(&vieja).unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute_batch(crate::db::FIRST_MIGRATION).unwrap();
            tx.pragma_update(None, "user_version", 1).unwrap();
            tx.commit().unwrap();
        }
        let r = restore_backup(dir.path(), "mnemos-2020-01-01.db").unwrap();
        assert_eq!(r.migrated_from, Some(1));
        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(
            crate::db::schema_version(&lib.conn).unwrap(),
            crate::db::SCHEMA_VERSION
        );
        assert_eq!(albums(&lib.conn), 0);
        drop(lib);
        // La copia de antes de migrar y la de antes de restaurar existen.
        let tipos: Vec<_> = list_backups(dir.path())
            .unwrap()
            .into_iter()
            .map(|b| b.kind)
            .collect();
        assert!(tipos.contains(&BackupKind::BeforeMigration(1)));
        assert!(tipos.contains(&BackupKind::BeforeRestore));
    }

    #[test]
    fn restaurar_rechaza_esquema_mas_nuevo_y_copia_danada_sin_cambiar_nada() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("A").unwrap();
        let futura = guarda(&lib, "mnemos-2026-11-24.db");
        Connection::open(&futura)
            .unwrap()
            .pragma_update(None, "user_version", crate::db::SCHEMA_VERSION + 1)
            .unwrap();
        let copias = carpeta_copias(dir.path());
        fs::write(copias.join("mnemos-2026-11-25.db"), b"esto no es una base").unwrap();
        drop(lib);
        let db = dir.path().join(DATA_DIR).join("mnemos.db");
        let antes = fs::read(&db).unwrap();
        let lista = nombres(&copias);

        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2026-11-24.db"),
            Err(Error::SchemaTooNew { .. })
        ));
        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2026-11-25.db"),
            Err(Error::RestoreBackupDamaged(_))
        ));
        assert_eq!(fs::read(&db).unwrap(), antes);
        assert_eq!(nombres(&copias), lista);
        assert!(nombres(&dir.path().join(DATA_DIR).join(TMP_DIR)).is_empty());
    }

    #[test]
    fn restaurar_rechaza_una_copia_con_huellas_no_validas_sin_cambiar_nada() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("A").unwrap();
        let copia = guarda(&lib, "mnemos-2026-11-24.db");
        drop(lib);
        // Una copia manipulada: una foto en la Papelera cuya huella sale de la
        // biblioteca (S-02).
        Connection::open(&copia)
            .unwrap()
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at,
                                     content_hash, trashed_at)
                 VALUES ('a.jpg', 1, 1, 1, '../../x', 1)",
                [],
            )
            .unwrap();
        let copias = carpeta_copias(dir.path());
        let db = dir.path().join(DATA_DIR).join("mnemos.db");
        let antes = fs::read(&db).unwrap();
        let lista = nombres(&copias);

        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2026-11-24.db"),
            Err(Error::RestoreBackupDamaged(n)) if n == "mnemos-2026-11-24.db"
        ));
        assert_eq!(fs::read(&db).unwrap(), antes);
        assert_eq!(nombres(&copias), lista);
        assert!(nombres(&dir.path().join(DATA_DIR).join(TMP_DIR)).is_empty());
        // La lista la muestra como dañada.
        let v = list_backups(dir.path()).unwrap();
        let info = v.iter().find(|b| b.name == "mnemos-2026-11-24.db").unwrap();
        assert!(!info.ok && info.schema.is_none() && info.photos.is_none());
        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(albums(&lib.conn), 1);
    }

    #[test]
    fn restaurar_con_la_base_danada() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("Viaje").unwrap();
        guarda(&lib, "mnemos-2026-11-24.db");
        drop(lib);
        let data = dir.path().join(DATA_DIR);
        let original = dir.path().join("foto.jpg");
        fs::write(&original, b"original").unwrap();
        fs::write(data.join("mnemos.db"), b"basura de base").unwrap();
        fs::write(data.join("mnemos.db-journal"), b"journal viejo").unwrap();

        let r = restore_backup(dir.path(), "mnemos-2026-11-24.db").unwrap();
        let guardada = r.safety.unwrap();
        let n = guardada.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(n.starts_with("mnemos-") && n.ends_with("-danada.db"), "{n}");
        assert_eq!(fs::read(&guardada).unwrap(), b"basura de base");
        assert_eq!(
            fs::read(with_suffix(&guardada, "-journal")).unwrap(),
            b"journal viejo"
        );
        assert!(!data.join("mnemos.db-journal").exists());

        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(albums(&lib.conn), 1);
        drop(lib);
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert!(nombres(&data.join(TMP_DIR)).is_empty());
        // La base dañada guardada no se lista.
        assert!(
            list_backups(dir.path())
                .unwrap()
                .iter()
                .all(|b| !b.name.contains("danada"))
        );
    }

    // --- copias con objetos ajenos al esquema (S-08) ---

    /// Guarda una copia buena de una biblioteca con un álbum, la cambia con
    /// `sql` y comprueba que restaurarla se rechaza sin tocar la base actual
    /// ni las copias, y que la lista la marca como no buena.
    fn rechaza_copia_cambiada(sql: &str) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("A").unwrap();
        let copia = guarda(&lib, "mnemos-2026-11-24.db");
        drop(lib);
        Connection::open(&copia)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
        let copias = carpeta_copias(dir.path());
        let db = dir.path().join(DATA_DIR).join("mnemos.db");
        let antes = fs::read(&db).unwrap();
        let lista = nombres(&copias);

        let r = restore_backup(dir.path(), "mnemos-2026-11-24.db");
        assert!(
            matches!(&r, Err(Error::RestoreBackupDamaged(n)) if n == "mnemos-2026-11-24.db"),
            "{sql}: {r:?}"
        );
        assert_eq!(fs::read(&db).unwrap(), antes, "{sql}");
        assert_eq!(nombres(&copias), lista, "{sql}");
        assert!(nombres(&dir.path().join(DATA_DIR).join(TMP_DIR)).is_empty());
        let v = list_backups(dir.path()).unwrap();
        let info = v.iter().find(|b| b.name == "mnemos-2026-11-24.db").unwrap();
        assert!(
            !info.ok && info.schema.is_none() && info.photos.is_none(),
            "{sql}"
        );
        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(albums(&lib.conn), 1);
    }

    #[test]
    fn restaurar_rechaza_una_copia_con_un_disparador_ajeno() {
        // Fabrica una huella que sale de la biblioteca al importar (S-02).
        rechaza_copia_cambiada(
            "CREATE TRIGGER ajeno AFTER INSERT ON photos BEGIN
                 UPDATE photos SET content_hash = '../../x' WHERE id = NEW.id;
             END;",
        );
    }

    #[test]
    fn restaurar_rechaza_una_copia_con_una_vista_ajena() {
        rechaza_copia_cambiada("CREATE VIEW espia AS SELECT file FROM pragma_database_list;");
    }

    #[test]
    fn restaurar_rechaza_una_copia_a_la_que_le_falta_una_tabla_propia() {
        rechaza_copia_cambiada("DROP TABLE day_titles;");
    }

    #[test]
    fn restaurar_rechaza_una_copia_con_otros_cambios_en_el_esquema() {
        for sql in [
            // Un disparador propio con otro cuerpo.
            "DROP TRIGGER photos_queue_place;
             CREATE TRIGGER photos_queue_place AFTER INSERT ON photos BEGIN
                 UPDATE photos SET content_hash = '../../x' WHERE id = NEW.id;
             END;",
            // Una tabla, un índice o una tabla virtual de más.
            "CREATE TABLE robado (file TEXT);",
            "CREATE INDEX ajeno ON photos (rel_path);",
            "CREATE VIRTUAL TABLE otra USING fts5 (x);",
            // Una tabla propia con otra definición.
            "DROP TABLE day_titles;
             CREATE TABLE day_titles (day TEXT PRIMARY KEY, title TEXT);",
            // Falta un índice propio.
            "DROP INDEX photos_taken_at;",
        ] {
            rechaza_copia_cambiada(sql);
        }
    }

    #[test]
    fn restaurar_rechaza_una_copia_vacia_de_version_0() {
        let dir = tempfile::tempdir().unwrap();
        drop(Library::create(dir.path()).unwrap());
        let vacia = carpeta_copias(dir.path()).join("mnemos-2020-01-01.db");
        fs::create_dir_all(vacia.parent().unwrap()).unwrap();
        Connection::open(&vacia)
            .unwrap()
            .execute_batch("VACUUM")
            .unwrap();
        assert!(matches!(
            restore_backup(dir.path(), "mnemos-2020-01-01.db"),
            Err(Error::RestoreBackupDamaged(_))
        ));
        assert!(!list_backups(dir.path()).unwrap()[0].ok);
    }

    #[test]
    fn restaurar_copias_sanas_de_todas_las_versiones_antiguas() {
        for version in 1..crate::db::SCHEMA_VERSION {
            let dir = tempfile::tempdir().unwrap();
            drop(Library::create(dir.path()).unwrap());
            let vieja = carpeta_copias(dir.path()).join("mnemos-2020-01-01.db");
            fs::create_dir_all(vieja.parent().unwrap()).unwrap();
            {
                // Como una biblioteca de entonces: cada migración en su
                // momento, con la base cerrada entre medias.
                for v in 1..=version {
                    let mut conn = Connection::open(&vieja).unwrap();
                    let tx = conn.transaction().unwrap();
                    tx.execute_batch(crate::db::MIGRATIONS[v as usize - 1])
                        .unwrap();
                    tx.pragma_update(None, "user_version", v).unwrap();
                    tx.commit().unwrap();
                }
            }
            let v = list_backups(dir.path()).unwrap();
            assert!(v[0].ok && v[0].schema == Some(version), "v{version}");
            let r = restore_backup(dir.path(), "mnemos-2020-01-01.db");
            assert!(
                matches!(&r, Ok(r) if r.migrated_from == Some(version)),
                "v{version}: {r:?}"
            );
            drop(Library::open(dir.path()).unwrap());
        }
    }
}
