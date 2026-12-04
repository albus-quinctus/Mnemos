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
//! Tras guardar una copia nueva y buena se limpian las antiguas: 7 diarias,
//! 3 de antes de migrar y 3 de antes de restaurar. Cada tipo se cuenta por
//! separado y solo se borran archivos de `.mnemos/copias/` con nombre de copia.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, MAIN_DB, OpenFlags};

use crate::error::{Error, Result};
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
            let copy = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            quick_check(&copy)?
        };
        if !ok {
            return Err(Error::BackupDamaged(tmp.clone()));
        }
        // La copia tiene que estar en el disco antes de llevar su nombre.
        fs::File::open(&tmp)?.sync_all()?;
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
        assert_eq!(nombres(dir.path()).len(), 9 + 2);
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
}
