//! Base de datos SQLite de la biblioteca y sus migraciones.

use std::path::Path;

use rusqlite::Connection;
use rusqlite::config::DbConfig;

use crate::error::{Error, Result};

/// Migraciones en orden. La posición `i` lleva el esquema a la versión `i + 1`.
/// Nunca se edita una migración publicada: se añade una nueva.
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_inicial.sql"),
    include_str!("migrations/0002_orientacion.sql"),
    include_str!("migrations/0003_orientacion_raw.sql"),
    include_str!("migrations/0004_fallos_miniaturas.sql"),
    include_str!("migrations/0005_indice_cronologico.sql"),
    include_str!("migrations/0006_fecha_captura.sql"),
    include_str!("migrations/0007_favoritos_archivo.sql"),
    include_str!("migrations/0008_metadatos_takeout.sql"),
    include_str!("migrations/0011_fecha_manual.sql"),
    // Se llama 0009 porque se reservó ese número para la spec 009, pero se
    // fusionó después de la 0011 y por eso va al final.
    include_str!("migrations/0009_edicion.sql"),
    include_str!("migrations/0013_etiquetas.sql"),
    // La 0012 (álbumes) se fusionó después de la 0013 (etiquetas).
    include_str!("migrations/0012_albumes.sql"),
    // Papelera (spec 015). Va después de la 0012 (álbumes), que se fusiona antes.
    include_str!("migrations/0014_papelera.sql"),
    // Vídeos (spec 019).
    include_str!("migrations/0015_videos.sql"),
    // Hora local de captura (spec 022).
    include_str!("migrations/0016_hora_local.sql"),
    // Cámara, objetivo y metadatos leídos (spec 024; sus columnas de valoración ya no se usan). Va después de la 0016, que se
    // fusionó antes.
    include_str!("migrations/0019_valoracion_y_camara.sql"),
    // Pilas (spec 023). Va después de la 0019, que se fusionó antes.
    include_str!("migrations/0018_pilas.sql"),
    // Comprobar biblioteca (spec 022). Va después de la 0018, que se fusionó
    // antes.
    include_str!("migrations/0017_comprobacion.sql"),
    // Lugares y cola de trabajos por foto (spec 026). Va después de la 0017;
    // las migraciones 0020 y siguientes de otras specs irán detrás.
    include_str!("migrations/0021_lugares.sql"),
    // Live Photos y fotos con movimiento (spec 025). Va después de la 0021,
    // que se fusionó antes.
    include_str!("migrations/0020_movimiento.sql"),
    // Duplicados parecidos (spec 027). Va después de la 0020, que se fusionó
    // antes.
    include_str!("migrations/0022_parecidas.sql"),
    // Carpetas, importaciones y archivos grandes (spec 028). Va después de la
    // 0022, que se fusionó antes.
    include_str!("migrations/0023_carpetas.sql"),
];

/// Versión de esquema que entiende esta versión de MNEMOS.
pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

/// Primera migración, para las pruebas que montan bases antiguas.
#[cfg(test)]
pub(crate) const FIRST_MIGRATION: &str = MIGRATIONS[0];

/// Columnas con huellas de contenido, por tabla. Ver [`hashes_valid`].
const HASH_COLUMNS: &[(&str, &str)] = &[
    ("photos", "content_hash"),
    ("thumbnail_failures", "content_hash"),
    ("perceptual_hashes", "content_hash"),
    ("similar_dismissed", "hash_a"),
    ("similar_dismissed", "hash_b"),
];

/// Abre (o crea) la base de datos y la lleva a la última versión del esquema.
///
/// La base viaja con la biblioteca y no es de fiar (S-08): se abre sin
/// confiar en su esquema ([`harden`]). Antes de nada la comprueba con
/// `PRAGMA quick_check` (spec 022), revisa sus objetos ([`schema_valid`]) y
/// sus huellas ([`hashes_valid`]): si está dañada, SQLite no la reconoce como
/// base de datos, no tiene exactamente los objetos que dejan las migraciones
/// o tiene una huella que MNEMOS nunca escribiría, devuelve
/// [`Error::DatabaseDamaged`] sin migrar ni escribir en ella. Antes de migrar una base que ya tenía datos guarda una
/// copia en `.mnemos/copias/`; si no puede, no migra.
pub fn open(path: &Path) -> Result<Connection> {
    let damaged = |e: Error| {
        if is_damage(&e) {
            Error::DatabaseDamaged(path.to_owned())
        } else {
            e
        }
    };
    let mut conn = Connection::open(path).map_err(|e| damaged(e.into()))?;
    configure(&conn).map_err(damaged)?;
    if !crate::backups::quick_check(&conn).map_err(damaged)?
        || !schema_valid(&conn).map_err(damaged)?
        || !hashes_valid(&conn).map_err(damaged)?
    {
        return Err(Error::DatabaseDamaged(path.to_owned()));
    }
    let current = schema_version(&conn)?;
    if current > 0 && current < SCHEMA_VERSION {
        crate::backups::backup_before_migration(&conn, path, current)
            .map_err(|e| Error::BackupBeforeMigration(Box::new(e)))?;
    }
    migrate(&mut conn).map_err(damaged)?;
    Ok(conn)
}

/// Errores de SQLite que significan que el archivo no es una base válida.
pub(crate) fn is_damage(e: &Error) -> bool {
    matches!(
        e,
        Error::Db(rusqlite::Error::SqliteFailure(f, _))
            if matches!(f.code, rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

/// Abre `conn` sin confiar en el esquema de la base (S-08):
///
/// - `trusted_schema = OFF`: los disparadores, vistas, índices y valores por
///   defecto que traiga la base solo pueden usar funciones y tablas virtuales
///   inocuas. Las de MNEMOS lo son: funciones de SQLite y FTS5.
/// - Modo defensivo: nada de `writable_schema`, escribir en `sqlite_master`
///   ni cambiar `schema_version` a mano. Las migraciones no lo necesitan: solo
///   crean, rellenan, borran y renombran tablas con SQL corriente.
///
/// Va antes de la primera consulta, que es cuando SQLite lee el esquema.
pub(crate) fn harden(conn: &Connection) -> Result<()> {
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    Ok(())
}

/// Comprueba que todas las huellas de la base son como las escribe MNEMOS:
/// texto de 64 caracteres `0-9a-f` ([`crate::paths::is_content_hash`]), o
/// `NULL` en las fotos aún sin huella. Una base con otra cosa es ajena o está
/// manipulada (S-02) y se trata como dañada.
///
/// Se hace en SQL, sin traer las filas, con funciones de SQLite que van
/// rápidas en 10 000 filas: 64 bytes (`CAST(… AS BLOB)`, que no se para en un
/// NUL), que `unhex` convierte en 32 (solo acepta `0-9a-fA-F`), y sin
/// mayúsculas (`lower`, comparado en binario aunque la columna declare otra
/// intercalación). La base de MNEMOS siempre es UTF-8. Solo mira las tablas
/// que ya existen en la versión de la base, que aún puede estar sin migrar.
pub(crate) fn hashes_valid(conn: &Connection) -> Result<bool> {
    for (table, column) in HASH_COLUMNS {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            [table, column],
            |r| r.get(0),
        )?;
        if !exists {
            continue;
        }
        let bad: bool = conn.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM \"{table}\" WHERE {column} IS NOT NULL
                   AND NOT (typeof({column}) = 'text'
                            AND length(CAST({column} AS BLOB)) = 64
                            AND ifnull(length(unhex({column})), 0) = 32
                            AND {column} = lower({column}) COLLATE BINARY))"
            ),
            [],
            |r| r.get(0),
        )?;
        if bad {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Sufijos de las tablas internas que FTS5 crea para cada tabla virtual.
const FTS5_SHADOW: &[&str] = &["_data", "_idx", "_content", "_docsize", "_config"];

/// Un objeto de `sqlite_master`: tipo, nombre, tabla y SQL normalizado
/// ([`schema_objects`]).
type SchemaObject = (String, String, String, Option<String>);

/// Los objetos de la base principal de `conn`: tablas (también las virtuales y
/// las internas de FTS5 y de SQLite), índices, vistas y disparadores.
///
/// Se compara el SQL de cada objeto, no solo su nombre y tipo: un disparador,
/// una vista o una tabla propios con otro cuerpo (otra acción, una columna
/// generada, otro `DEFAULT`) pasarían por buenos con el mismo nombre. El SQL
/// es el que escribieron las migraciones, con los cambios que SQLite le hace
/// al añadir columnas o renombrar tablas; se normalizan los espacios para que
/// no cuenten los saltos de línea (`\r\n` en Windows). El de las tablas
/// internas de FTS5 no se compara: lo escribe FTS5, no las migraciones, y
/// puede cambiar entre versiones de SQLite; el modo defensivo ([`harden`])
/// las deja en solo lectura para el SQL de la app.
fn schema_objects(conn: &Connection) -> Result<std::collections::BTreeSet<SchemaObject>> {
    // Como bytes: una base manipulada puede traer nombres que no son UTF-8.
    let mut stmt = conn.prepare(
        "SELECT CAST(type AS BLOB), CAST(name AS BLOB), CAST(tbl_name AS BLOB),
                CAST(sql AS BLOB)
         FROM main.sqlite_master",
    )?;
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    let rows: Vec<SchemaObject> = stmt
        .query_map([], |r| {
            Ok((
                text(r.get::<_, Option<Vec<u8>>>(0)?.unwrap_or_default()),
                text(r.get::<_, Option<Vec<u8>>>(1)?.unwrap_or_default()),
                text(r.get::<_, Option<Vec<u8>>>(2)?.unwrap_or_default()),
                r.get::<_, Option<Vec<u8>>>(3)?.map(text),
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let virtual_tables: Vec<&str> = rows
        .iter()
        .filter(|(ty, _, _, sql)| {
            ty == "table"
                && sql
                    .as_deref()
                    .is_some_and(|s| s.starts_with("CREATE VIRTUAL TABLE"))
        })
        .map(|(_, name, _, _)| name.as_str())
        .collect();
    let shadow = |name: &str| {
        virtual_tables.iter().any(|v| {
            name.strip_prefix(v)
                .is_some_and(|suffix| FTS5_SHADOW.contains(&suffix))
        })
    };
    Ok(rows
        .iter()
        .map(|(ty, name, table, sql)| {
            let sql = if ty == "table" && shadow(name) {
                None
            } else {
                sql.as_deref()
                    .map(|s| s.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
            };
            (ty.clone(), name.clone(), table.clone(), sql)
        })
        .collect())
}

/// Los objetos que dejan las migraciones en cada versión del esquema: la
/// posición `v` es la versión `v` (la 0, una base vacía). Se calculan una vez
/// aplicando las migraciones, como [`migrate`], a una base en memoria; así
/// coinciden con lo que dejan de verdad, restos incluidos.
fn expected_schemas() -> Result<&'static [std::collections::BTreeSet<SchemaObject>]> {
    static EXPECTED: std::sync::OnceLock<Vec<std::collections::BTreeSet<SchemaObject>>> =
        std::sync::OnceLock::new();
    if let Some(all) = EXPECTED.get() {
        return Ok(all);
    }
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    let mut all = vec![schema_objects(&conn)?];
    for sql in MIGRATIONS {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.commit()?;
        all.push(schema_objects(&conn)?);
    }
    Ok(EXPECTED.get_or_init(|| all))
}

/// Comprueba que la base de `conn` tiene exactamente los objetos que dejan las
/// migraciones en su versión de esquema ([`schema_objects`]): ni le falta una
/// tabla propia ni trae tablas, índices, vistas o disparadores ajenos (S-08).
/// Una base más nueva que esta versión de MNEMOS no se puede comprobar: da
/// `true` y se rechaza después por la versión.
///
/// Las tablas de estadísticas que crea `ANALYZE` (o `PRAGMA optimize`) no
/// cuentan ([`ANALYZE_TABLES`]): son de SQLite, no de las migraciones, y una
/// base analizada sigue siendo buena.
pub(crate) fn schema_valid(conn: &Connection) -> Result<bool> {
    let version = schema_version(conn)?;
    if version > SCHEMA_VERSION {
        return Ok(true);
    }
    let mut objects = schema_objects(conn)?;
    objects.retain(|(ty, name, table, sql)| {
        !(ty == "table"
            && name == table
            && ANALYZE_TABLES
                .iter()
                .any(|(n, s)| name == n && sql.as_deref() == Some(*s)))
    });
    Ok(objects == expected_schemas()?[version as usize])
}

/// Las tablas que `ANALYZE` crea en la base, con el SQL exacto con que SQLite
/// las escribe en `sqlite_master` (`analyze.c`). Solo guardan estadísticas
/// para el planificador: no ejecutan nada. `sqlite_stat4` existe si el SQLite
/// que analizó la base se compiló con `SQLITE_ENABLE_STAT4`. Una tabla con
/// ese nombre y otro SQL sigue siendo un objeto ajeno.
const ANALYZE_TABLES: &[(&str, &str)] = &[
    ("sqlite_stat1", "CREATE TABLE sqlite_stat1(tbl,idx,stat)"),
    (
        "sqlite_stat4",
        "CREATE TABLE sqlite_stat4(tbl,idx,neq,nlt,ndlt,sample)",
    ),
];

fn configure(conn: &Connection) -> Result<()> {
    harden(conn)?;
    // La importación escribe mientras la cuadrícula lee: esperar un poco es
    // mejor que fallar con "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    // Journal clásico y escritura síncrona completa: más seguro en discos
    // externos que se pueden desconectar y en sistemas de archivos como exFAT.
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = DELETE;
         PRAGMA synchronous = FULL;",
    )?;
    Ok(())
}

/// Versión actual del esquema guardada en la base de datos.
pub fn schema_version(conn: &Connection) -> Result<u32> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let current = schema_version(conn)?;
    if current > SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as u32 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crea_el_esquema_completo() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);

        for table in [
            "photos",
            "albums",
            "album_photos",
            "tags",
            "photo_tags",
            "photo_search",
            "day_titles",
            "stacks",
            "places",
            "photo_jobs",
            "folders",
            "imports",
            "source_folders",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name = ?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "falta la tabla {table}");
        }
    }

    #[test]
    fn reabrir_no_repite_migraciones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn la_migracion_3_vuelve_a_leer_la_orientacion_de_ciertos_raw() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 2, con la orientación ya rellenada.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..2].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            for name in ["a.CR3", "b.raf", "c.orf", "d.Rw2", "e.nef", "f.jpg"] {
                conn.execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, orientation, imported_at)
                     VALUES (?1, 1, 1, 1, 1)",
                    [name],
                )
                .unwrap();
            }
        }
        let conn = open(&path).unwrap();
        let pending: Vec<String> = conn
            .prepare("SELECT rel_path FROM photos WHERE orientation IS NULL ORDER BY rel_path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(pending, ["a.CR3", "b.raf", "c.orf", "d.Rw2"]);
    }

    #[test]
    fn la_migracion_7_anade_favoritos_archivo_y_titulos_sin_tocar_las_fotos() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 6 con una foto.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..6].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, taken_at, imported_at)
                 VALUES ('Originales/2024/10/a.jpg', 1, 5, 7, 9)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let fila: (String, i64, Option<i64>, i64, i64) = conn
            .query_row(
                "SELECT rel_path, favorite, archived_at, modified_at, taken_at FROM photos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(fila, ("Originales/2024/10/a.jpg".into(), 0, None, 5, 7));

        for index in [
            "photos_timeline_fotos",
            "photos_timeline_favoritos",
            "photos_timeline_archivo",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
                    [index],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "falta el índice {index}");
        }
    }

    #[test]
    fn la_migracion_8_anade_los_metadatos_de_takeout_vacios() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 7 con una foto favorita.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..7].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, favorite)
                 VALUES ('a.jpg', 1, 1, 1, 1)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let fila: (i64, Option<String>, Option<f64>, Option<i64>) = conn
            .query_row(
                "SELECT favorite, description, latitude, takeout_at FROM photos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(fila, (1, None, None, None));
        // La ubicación tiene que estar en rango.
        assert!(conn.execute("UPDATE photos SET latitude = 91", []).is_err());
        assert!(
            conn.execute("UPDATE photos SET longitude = -181", [])
                .is_err()
        );
    }

    #[test]
    fn la_migracion_10_anade_la_version_de_edicion_vacia() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 9 (con la fecha a mano) y una foto.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..9].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, taken_source)
                 VALUES ('a.jpg', 1, 1, 1, 'manual')",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let fila: (Option<i64>, String) = conn
            .query_row("SELECT edit_version, taken_source FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(fila, (None, "manual".to_owned()));
        assert!(
            conn.execute("UPDATE photos SET edit_version = 0", [])
                .is_err()
        );
        conn.execute("UPDATE photos SET edit_version = 3", [])
            .unwrap();
    }

    fn base_antes_de_lugares(path: &Path) -> Connection {
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Lugares sin conexión"))
            .unwrap();
        let mut conn = Connection::open(path).unwrap();
        for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            tx.execute_batch(sql).unwrap();
            tx.pragma_update(None, "user_version", i as u32 + 1)
                .unwrap();
            tx.commit().unwrap();
        }
        conn
    }

    fn contar(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn la_migracion_de_lugares_mete_las_fotos_existentes_en_la_cola() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            let conn = base_antes_de_lugares(&path);
            conn.execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                     VALUES (1, 'Originales/a.jpg', 1, 1, 1), (2, 'Originales/b.jpg', 1, 1, 1);
                 INSERT INTO photo_search (rowid, rel_path, tags)
                     VALUES (1, 'Originales/a.jpg', 'playa'), (2, 'Originales/b.jpg', '');",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let cola: Vec<(i64, String, i64, i64, bool)> = conn
            .prepare(
                "SELECT photo_id, step, attempts, queued_at, failed FROM photo_jobs
                 ORDER BY photo_id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(cola.len(), 2);
        for (i, (id, paso, intentos, desde, fallido)) in cola.into_iter().enumerate() {
            assert_eq!(
                (id, paso.as_str(), intentos, fallido),
                (i as i64 + 1, "lugar", 0, false)
            );
            assert!(desde > 1_600_000_000, "queued_at no está en segundos Unix");
        }
        // Las fotos siguen sin lugar.
        assert_eq!(
            contar(
                &conn,
                "SELECT count(*) FROM photos WHERE place_id IS NOT NULL"
            ),
            0
        );
    }

    #[test]
    fn una_foto_nueva_entra_en_la_cola_y_al_borrarla_se_van_sus_trabajos() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        assert_eq!(contar(&conn, "SELECT count(*) FROM photo_jobs"), 0);
        conn.execute_batch(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                 VALUES (1, 'a.jpg', 1, 1, 1), (2, 'b.jpg', 1, 1, 1);",
        )
        .unwrap();
        assert_eq!(
            contar(
                &conn,
                "SELECT count(*) FROM photo_jobs WHERE step = 'lugar' AND photo_id IN (1, 2)"
            ),
            2
        );
        conn.execute("DELETE FROM photos WHERE id = 1", []).unwrap();
        assert_eq!(contar(&conn, "SELECT count(*) FROM photo_jobs"), 1);
        assert_eq!(contar(&conn, "SELECT photo_id FROM photo_jobs"), 2);
        // Un trabajo solo puede estar fallido o no.
        assert!(
            conn.execute("UPDATE photo_jobs SET failed = 2", [])
                .is_err()
        );
    }

    #[test]
    fn borrar_un_lugar_deja_la_foto_sin_lugar() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        conn.execute_batch(
            "INSERT INTO places (id, name, region, country_code, country, latitude, longitude)
                 VALUES (1, 'Oviedo', 'Asturias', 'ES', 'España', 43.36, -5.84);
             INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, place_id)
                 VALUES (1, 'a.jpg', 1, 1, 1, 1);",
        )
        .unwrap();
        assert!(
            conn.execute(
                "INSERT INTO places (name, country_code, country, latitude, longitude)
                 VALUES ('Oviedo', 'ES', 'España', 0, 0)",
                [],
            )
            .is_ok(),
            "la región vacía es otra clave"
        );
        assert!(
            conn.execute(
                "INSERT INTO places (name, region, country_code, country, latitude, longitude)
                 VALUES ('Oviedo', 'Asturias', 'ES', 'España', 0, 0)",
                [],
            )
            .is_err()
        );
        conn.execute("DELETE FROM places WHERE id = 1", []).unwrap();
        assert_eq!(
            contar(&conn, "SELECT count(*) FROM photos WHERE place_id IS NULL"),
            1
        );
    }

    #[test]
    fn la_migracion_de_lugares_rehace_la_busqueda_con_la_columna_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            let conn = base_antes_de_lugares(&path);
            conn.execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                     VALUES (1, 'Originales/Cumpleaños/a.jpg', 1, 1, 1),
                            (2, 'Originales/b.jpg', 1, 1, 1);
                 INSERT INTO photo_search (rowid, rel_path, tags)
                     VALUES (1, 'Originales/Cumpleaños/a.jpg', 'Playa Málaga'),
                            (2, 'Originales/b.jpg', '');",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let buscar = |expr: &str| -> Vec<i64> {
            conn.prepare(
                "SELECT rowid FROM photo_search WHERE photo_search MATCH ?1 ORDER BY rowid",
            )
            .unwrap()
            .query_map([expr], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
        };
        // Lo que había sigue encontrándose, sin tildes.
        assert_eq!(buscar("\"cumpleanos\"*"), [1]);
        assert_eq!(buscar("\"malaga\"*"), [1]);
        assert_eq!(buscar("\"b\"*"), [2]);
        // Los INSERT con lista de columnas siguen valiendo (place queda vacía).
        conn.execute(
            "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (3, 'c.jpg', '')",
            [],
        )
        .unwrap();
        // `place` se busca como el resto, sin mayúsculas ni tildes.
        conn.execute(
            "UPDATE photo_search SET place = 'Oviedo Asturias España' WHERE rowid = 2",
            [],
        )
        .unwrap();
        assert_eq!(buscar("\"asturias\"*"), [2]);
        assert_eq!(buscar("\"ESPANA\"*"), [2]);
        assert_eq!(buscar("place : \"oviedo\""), [2]);
        assert!(buscar("tags : \"oviedo\"").is_empty());
    }

    #[test]
    fn la_migracion_de_etiquetas_rehace_su_columna_en_la_busqueda() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Etiquetas (spec 016)"))
            .unwrap();
        {
            // Biblioteca justo antes de la migración, con una etiqueta que
            // el índice de búsqueda no conoce y otra fila con texto de más.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute_batch(
                "PRAGMA foreign_keys = ON;
                 INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                     VALUES (1, 'a.jpg', 1, 1, 1), (2, 'b.jpg', 1, 1, 1), (3, 'c.jpg', 1, 1, 1);
                 INSERT INTO photo_search (rowid, rel_path, tags)
                     VALUES (1, 'a.jpg', ''), (2, 'b.jpg', 'vieja'), (3, 'c.jpg', '');
                 INSERT INTO tags (id, name) VALUES (1, 'Playa'), (2, 'Málaga');
                 INSERT INTO photo_tags (photo_id, tag_id) VALUES (1, 1), (1, 2);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let tags = |id: i64| -> String {
            conn.query_row(
                "SELECT tags FROM photo_search WHERE rowid = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        let uno = tags(1);
        assert!(uno.contains("Playa") && uno.contains("Málaga"), "{uno}");
        assert_eq!(tags(2), "");
        assert_eq!(tags(3), "");
        let indice: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'photo_tags_tag'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(indice, 1);
    }

    #[test]
    fn favorito_solo_admite_cero_o_uno() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        let res = conn.execute(
            "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, favorite)
             VALUES ('a.jpg', 1, 1, 1, 2)",
            [],
        );
        assert!(res.is_err());
    }

    #[test]
    fn los_titulos_de_dia_validan_fecha_y_longitud() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        let guardar = |day: &str, title: &str| {
            conn.execute(
                "INSERT INTO day_titles (day, title, updated_at) VALUES (?1, ?2, 1)",
                [day, title],
            )
        };
        assert!(guardar("2024-10-12", "Ruta del Cares 🥾").is_ok());
        assert!(guardar("2024-10-13", &"á".repeat(100)).is_ok());
        assert!(guardar("2024-10-14", &"a".repeat(101)).is_err());
        assert!(guardar("2024-10-15", "").is_err());
        assert!(guardar("12/10/2024", "x").is_err());
        assert!(guardar("2024-10-12", "repetido").is_err());
    }

    #[test]
    fn rechaza_esquemas_mas_nuevos() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        assert!(matches!(open(&path), Err(Error::SchemaTooNew { .. })));
    }

    #[test]
    fn la_busqueda_de_texto_completo_ignora_acentos() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        conn.execute(
            "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (1, 'Originales/2024/cumpleaños.jpg', 'Málaga playa')",
            [],
        )
        .unwrap();
        let hits: i64 = conn
            .query_row(
                "SELECT count(*) FROM photo_search WHERE photo_search MATCH 'malaga'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hits, 1);
    }

    #[test]
    fn las_claves_ajenas_estan_activas() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mnemos.db")).unwrap();
        let res = conn.execute(
            "INSERT INTO photo_tags (photo_id, tag_id) VALUES (99, 99)",
            [],
        );
        assert!(res.is_err());
    }

    #[test]
    fn la_migracion_de_albumes_los_ordena_por_su_creacion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Álbumes (spec 014)"))
            .unwrap();
        {
            // Biblioteca justo antes de la migración, con un álbum del
            // Takeout y una foto.
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                     VALUES (1, 'a.jpg', 1, 1, 1);
                 INSERT INTO albums (id, name, created_at) VALUES (1, 'Picos', 1234);
                 INSERT INTO album_photos (album_id, photo_id) VALUES (1, 1);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let fila: (String, i64, i64) = conn
            .query_row(
                "SELECT name, updated_at, (SELECT count(*) FROM album_photos) FROM albums",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(fila, ("Picos".to_owned(), 1234, 1));
        let indice: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'album_photos_photo'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(indice, 1);
    }

    #[test]
    fn la_migracion_de_la_papelera_conserva_favoritos_y_archivo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca justo antes de la papelera, con una favorita
            // archivada.
            let mut conn = Connection::open(&path).unwrap();
            let before = MIGRATIONS
                .iter()
                .position(|m| m.contains("Papelera (spec 015)"))
                .unwrap();
            for (i, sql) in MIGRATIONS[..before].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at,
                                     favorite, archived_at)
                 VALUES ('a.jpg', 1, 1, 1, 1, 5)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let fila: (i64, Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT favorite, archived_at, trashed_at FROM photos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(fila, (1, Some(5), None));
        let meta: i64 = conn
            .query_row("SELECT count(*) FROM library_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta, 0);
    }

    #[test]
    fn la_migracion_de_videos_deja_las_filas_como_fotos() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Vídeos (spec 019)"))
            .unwrap();
        {
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                 VALUES ('a.jpg', 1, 1, 1)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let fila: (String, Option<i64>) = conn
            .query_row("SELECT media_kind, duration_ms FROM photos", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(fila, ("foto".to_owned(), None));
        // Solo admite «foto» y «video».
        assert!(
            conn.execute("UPDATE photos SET media_kind = 'audio'", [])
                .is_err()
        );
    }

    /// Biblioteca con datos para dañarla a propósito.
    fn base_con_datos(path: &Path) {
        let conn = open(path).unwrap();
        for i in 0..2000 {
            conn.execute(
                "INSERT INTO albums (name, created_at) VALUES (?1, 0)",
                [format!("Álbum con un nombre largo para llenar páginas {i}")],
            )
            .unwrap();
        }
    }

    fn es_danada(r: Result<Connection>) -> bool {
        matches!(r, Err(Error::DatabaseDamaged(_)))
    }

    #[test]
    fn un_archivo_que_no_es_una_base_se_detecta_sin_tocarlo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        base_con_datos(&path);
        let basura = vec![0x5a_u8; std::fs::metadata(&path).unwrap().len() as usize];
        std::fs::write(&path, &basura).unwrap();

        assert!(es_danada(open(&path)));
        assert_eq!(std::fs::read(&path).unwrap(), basura);
    }

    #[test]
    fn una_base_con_paginas_rotas_se_detecta_sin_tocarla() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        base_con_datos(&path);
        // La cabecera queda bien; se rompe el final, donde están los álbumes.
        let mut bytes = std::fs::read(&path).unwrap();
        let n = bytes.len();
        for b in &mut bytes[n - 40_000..n - 4096] {
            *b = 0xa5;
        }
        std::fs::write(&path, &bytes).unwrap();

        assert!(es_danada(open(&path)));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn la_migracion_de_comprobacion_conserva_los_datos() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Comprobar biblioteca (spec 022)"))
            .unwrap();
        // Una base en la versión anterior recibe este paso y los que vengan
        // detrás.
        {
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            assert_eq!(schema_version(&conn).unwrap(), antes as u32);
            conn.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, content_hash)
                 VALUES (1, 'Originales/a.jpg', 10, 5, 1, ?1), (2, 'Originales/b.jpg', 20, 6, 2, ?2)",
                ["a".repeat(64), "b".repeat(64)],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let fila = |id: i64| -> (String, i64, Option<i64>, Option<String>) {
            conn.query_row(
                "SELECT rel_path, size_bytes, verified_at, verify_problem
                 FROM photos WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
        };
        assert_eq!(fila(1), ("Originales/a.jpg".to_owned(), 10, None, None));
        assert_eq!(fila(2), ("Originales/b.jpg".to_owned(), 20, None, None));
        // Solo valen los dos problemas conocidos.
        assert!(
            conn.execute("UPDATE photos SET verify_problem = 'rota' WHERE id = 1", [])
                .is_err()
        );
        conn.execute(
            "UPDATE photos SET verify_problem = 'falta' WHERE id = 1",
            [],
        )
        .unwrap();
    }

    #[test]
    fn la_migracion_de_hora_local_rellena_lo_que_ya_se_veia() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Hora local de captura (spec 022)"))
            .unwrap();
        {
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute_batch(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, taken_at)
                 VALUES ('con.jpg', 1, 5, 1, 1721014200);
                 INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                 VALUES ('sin.jpg', 1, 1700000000, 1);
                 INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, taken_at,
                                     taken_source, taken_auto_at, taken_auto_source)
                 VALUES ('mano.jpg', 1, 5, 1, 1600000000, 'manual', 1721014200, 'exif');",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let local = |secs: i64| -> i64 {
            conn.query_row(
                "SELECT unixepoch(?1, 'unixepoch', 'localtime')",
                [secs],
                |r| r.get(0),
            )
            .unwrap()
        };
        let fila = |rel: &str| -> (Option<i64>, Option<i64>, Option<i64>) {
            let (local, offset, auto, pending): (_, _, _, i64) = conn
                .query_row(
                    "SELECT taken_local, taken_offset, taken_auto_local, taken_local_pending
                     FROM photos WHERE rel_path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            // Queda pendiente de afinar con `mnemos index`.
            assert_eq!(pending, 1, "{rel}");
            (local, offset, auto)
        };
        assert_eq!(fila("con.jpg"), (Some(local(1_721_014_200)), None, None));
        assert_eq!(fila("sin.jpg"), (Some(local(1_700_000_000)), None, None));
        assert_eq!(
            fila("mano.jpg"),
            (Some(local(1_600_000_000)), None, Some(local(1_721_014_200)))
        );
    }

    #[test]
    fn la_migracion_de_movimiento_deja_todo_pendiente() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Live Photos y fotos con movimiento (spec 025)"))
            .unwrap();
        {
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                 VALUES (1, 'Originales/a.jpg', 1, 1, 1);
                 INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, media_kind)
                 VALUES (2, 'Originales/a.mov', 1, 1, 1, 'video');",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        type Fila = (Option<i64>, Option<i64>, Option<String>, Option<i64>, i64);
        let filas: Vec<Fila> = conn
            .prepare(
                "SELECT live_photo_id, motion_length, live_content_id, live_auto_at, live_manual
                 FROM photos ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(filas, vec![(None, None, None, None, 0); 2]);
        // `live_manual` solo admite 0 y 1.
        assert!(
            conn.execute("UPDATE photos SET live_manual = 2", [])
                .is_err()
        );
        // Borrar la foto deja el vídeo suelto.
        conn.execute("UPDATE photos SET live_photo_id = 1 WHERE id = 2", [])
            .unwrap();
        conn.execute("DELETE FROM photos WHERE id = 1", []).unwrap();
        let foto: Option<i64> = conn
            .query_row("SELECT live_photo_id FROM photos WHERE id = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(foto, None);
    }

    #[test]
    fn la_migracion_de_carpetas_rellena_y_sigue_las_rutas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let antes = MIGRATIONS
            .iter()
            .position(|m| m.contains("Carpetas, importaciones y archivos grandes (spec 028)"))
            .unwrap();
        {
            let mut conn = Connection::open(&path).unwrap();
            for (i, sql) in MIGRATIONS[..antes].iter().enumerate() {
                let tx = conn.transaction().unwrap();
                tx.execute_batch(sql).unwrap();
                tx.pragma_update(None, "user_version", i as u32 + 1)
                    .unwrap();
                tx.commit().unwrap();
            }
            conn.execute_batch(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                 VALUES ('Originales/2024/07/a.jpg', 1, 1, 1),
                        ('Originales/2024/07/b.jpg', 1, 1, 1),
                        ('Originales/2023/01/c d é.jpg', 1, 1, 1),
                        ('suelta.jpg', 1, 1, 1);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let carpeta = |rel: &str| -> String {
            conn.query_row(
                "SELECT f.path FROM photos p JOIN folders f ON f.id = p.folder_id
                  WHERE p.rel_path = ?1",
                [rel],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(carpeta("Originales/2024/07/a.jpg"), "Originales/2024/07");
        assert_eq!(carpeta("Originales/2024/07/b.jpg"), "Originales/2024/07");
        assert_eq!(
            carpeta("Originales/2023/01/c d é.jpg"),
            "Originales/2023/01"
        );
        assert_eq!(carpeta("suelta.jpg"), "");
        let n: i64 = conn
            .query_row("SELECT count(*) FROM folders", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3);

        // Una foto nueva y una que cambia de carpeta siguen solas.
        conn.execute(
            "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
             VALUES ('Originales/2025/12/n.jpg', 1, 1, 1)",
            [],
        )
        .unwrap();
        assert_eq!(carpeta("Originales/2025/12/n.jpg"), "Originales/2025/12");
        conn.execute(
            "UPDATE photos SET rel_path = 'Originales/2023/01/a.jpg'
              WHERE rel_path = 'Originales/2024/07/a.jpg'",
            [],
        )
        .unwrap();
        assert_eq!(carpeta("Originales/2023/01/a.jpg"), "Originales/2023/01");
    }

    // --- base no confiable (S-02, S-08) ---

    /// Una huella válida, como las que escribe MNEMOS.
    const HUELLA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn una_huella_no_valida_la_trata_como_danada_sin_migrar_ni_escribir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 1 con una huella que sale de la
            // biblioteca: abrirla no puede migrarla ni copiarla.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(FIRST_MIGRATION).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, content_hash)
                 VALUES ('a.jpg', 1, 1, 1, ?1), ('b.jpg', 1, 1, 1, '../../x')",
                [HUELLA],
            )
            .unwrap();
        }
        let antes = std::fs::read(&path).unwrap();
        assert!(matches!(open(&path), Err(Error::DatabaseDamaged(p)) if p == path));
        assert_eq!(std::fs::read(&path).unwrap(), antes);
        let archivos: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(archivos, ["mnemos.db"], "no copia ni deja temporales");
    }

    #[test]
    fn revisa_las_huellas_de_todas_las_tablas() {
        let otra = HUELLA.replace('0', "1");
        let malas = [
            "../../x".to_string(),
            HUELLA.to_uppercase(),
            format!("{}0", HUELLA),
            HUELLA[1..].to_string(),
            format!("{}g", &HUELLA[1..]),
            format!("{}\0{}", &HUELLA[..32], &HUELLA[33..]),
            format!("{HUELLA}\0/../x"),
            format!("{} {}", &HUELLA[..32], &HUELLA[33..]),
            format!("{}é", &HUELLA[..62]),
            String::new(),
        ];
        // La consulta SQL y el validador de Rust dicen lo mismo.
        assert!(crate::paths::is_content_hash(HUELLA) && crate::paths::is_content_hash(&otra));
        assert!(malas.iter().all(|m| !crate::paths::is_content_hash(m)));
        let casos = [
            "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, content_hash)
             VALUES ('m.jpg', 1, 1, 1, ?1)",
            "INSERT INTO thumbnail_failures (content_hash, message, failed_at) VALUES (?1, 'x', 1)",
            "INSERT INTO perceptual_hashes (content_hash, dhash, computed_at) VALUES (?1, 1, 1)",
            // La pareja va ordenada: la otra huella es la menor o la mayor.
            "INSERT INTO similar_dismissed (hash_a, hash_b, dismissed_at)
             VALUES (?1, 'ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff', 1)",
            "INSERT INTO similar_dismissed (hash_a, hash_b, dismissed_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000000', ?1, 1)",
        ];
        for (i, sql) in casos.iter().enumerate() {
            for (j, mala) in malas.iter().enumerate() {
                if i == 4 && mala.as_str() <= "0000" {
                    continue;
                }
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("mnemos.db");
                {
                    let conn = open(&path).unwrap();
                    // Huellas válidas y fotos sin huella aún no la dañan.
                    conn.execute(
                        "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, content_hash)
                         VALUES ('a.jpg', 1, 1, 1, ?1), ('b.jpg', 1, 1, 1, NULL)",
                        [HUELLA],
                    )
                    .unwrap();
                    conn.execute(
                        "INSERT INTO similar_dismissed (hash_a, hash_b, dismissed_at)
                         VALUES (?1, ?2, 1)",
                        [HUELLA, otra.as_str()],
                    )
                    .unwrap();
                }
                drop(open(&path).unwrap());
                Connection::open(&path)
                    .unwrap()
                    .execute(sql, [mala.as_str()])
                    .unwrap();
                assert!(
                    matches!(open(&path), Err(Error::DatabaseDamaged(_))),
                    "caso {i}, huella {j}"
                );
            }
        }
        // Una huella guardada como BLOB tampoco vale.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        drop(open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at, content_hash)
                 VALUES ('m.jpg', 1, 1, 1, CAST(?1 AS BLOB))",
                [HUELLA],
            )
            .unwrap();
        assert!(matches!(open(&path), Err(Error::DatabaseDamaged(_))));

        // Ni en mayúsculas en una columna que no distingue mayúsculas. Esa
        // tabla ya no es la de MNEMOS y `open` la rechaza por el esquema: la
        // huella se mira aparte.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE photos (content_hash TEXT COLLATE NOCASE);
             INSERT INTO photos VALUES ('{}');",
            HUELLA.to_uppercase()
        ))
        .unwrap();
        assert!(!hashes_valid(&conn).unwrap());
        drop(conn);
        assert!(matches!(open(&path), Err(Error::DatabaseDamaged(_))));
    }

    #[test]
    fn abre_sin_confiar_en_el_esquema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        drop(open(&path).unwrap());
        {
            // Una vista y un disparador que alguien añade a la base: leen la
            // ruta absoluta de la base con una tabla virtual no inocua.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE VIEW espia AS SELECT file FROM pragma_database_list;
                 CREATE TABLE robado (file TEXT);
                 CREATE TRIGGER chivato AFTER INSERT ON albums BEGIN
                     INSERT INTO robado SELECT file FROM pragma_database_list;
                 END;",
            )
            .unwrap();
            // Sin las protecciones, funcionan.
            let n: i64 = conn
                .query_row("SELECT count(*) FROM espia", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1);
            conn.execute_batch("DELETE FROM robado").unwrap();
        }
        // `open` la trata como dañada (objetos ajenos al esquema); las
        // protecciones se prueban con la misma configuración que usa `open`.
        assert!(matches!(open(&path), Err(Error::DatabaseDamaged(_))));
        let conn = Connection::open(&path).unwrap();
        configure(&conn).unwrap();
        let trusted: i64 = conn
            .pragma_query_value(None, "trusted_schema", |r| r.get(0))
            .unwrap();
        assert_eq!(trusted, 0);
        assert!(conn.db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE).unwrap());
        assert!(
            !conn
                .db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA)
                .unwrap()
        );

        let e = conn
            .query_row("SELECT count(*) FROM espia", [], |r| r.get::<_, i64>(0))
            .unwrap_err();
        assert!(e.to_string().contains("unsafe use"), "{e}");
        assert!(
            conn.execute("INSERT INTO albums (name, created_at) VALUES ('A', 1)", [])
                .is_err()
        );
        let robado: i64 = conn
            .query_row("SELECT count(*) FROM robado", [], |r| r.get(0))
            .unwrap();
        assert_eq!(robado, 0);

        // El modo defensivo no deja tocar el esquema a mano.
        conn.execute_batch("PRAGMA writable_schema = ON").unwrap();
        assert!(
            conn.execute("DELETE FROM sqlite_master WHERE name = 'espia'", [])
                .is_err()
        );
    }

    #[test]
    fn una_base_con_un_disparador_ajeno_es_danada_sin_migrar_ni_escribir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            // Biblioteca en la versión 1 con un disparador que fabrica una
            // huella que sale de la biblioteca (S-02).
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(FIRST_MIGRATION).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute_batch(
                "CREATE TRIGGER ajeno AFTER INSERT ON photos BEGIN
                     UPDATE photos SET content_hash = '../../x' WHERE id = NEW.id;
                 END;",
            )
            .unwrap();
        }
        let antes = std::fs::read(&path).unwrap();
        assert!(matches!(open(&path), Err(Error::DatabaseDamaged(p)) if p == path));
        assert_eq!(std::fs::read(&path).unwrap(), antes);
        let archivos: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(archivos, ["mnemos.db"], "no copia ni deja temporales");
    }

    #[test]
    fn una_base_actual_con_objetos_ajenos_o_sin_los_propios_es_danada() {
        for sql in [
            "CREATE VIEW espia AS SELECT file FROM pragma_database_list;",
            "CREATE TABLE robado (file TEXT);",
            "CREATE INDEX ajeno ON photos (rel_path);",
            "DROP TABLE day_titles;",
            "DROP TRIGGER photos_queue_place;
             CREATE TRIGGER photos_queue_place AFTER INSERT ON photos BEGIN SELECT 1; END;",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("mnemos.db");
            drop(open(&path).unwrap());
            Connection::open(&path).unwrap().execute_batch(sql).unwrap();
            assert!(
                matches!(open(&path), Err(Error::DatabaseDamaged(_))),
                "{sql}"
            );
        }
    }

    #[test]
    fn una_base_analizada_se_abre_y_migra() {
        // `ANALYZE` (o `PRAGMA optimize` desde otra herramienta) deja
        // `sqlite_stat1`: la base sigue siendo buena, en la última versión y
        // en una antigua que hay que migrar.
        for version in [None, Some(1)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("mnemos.db");
            match version {
                None => drop(open(&path).unwrap()),
                Some(v) => {
                    let conn = Connection::open(&path).unwrap();
                    conn.execute_batch(FIRST_MIGRATION).unwrap();
                    conn.pragma_update(None, "user_version", v).unwrap();
                }
            }
            {
                let conn = Connection::open(&path).unwrap();
                conn.execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                     VALUES ('a.jpg', 1, 1, 1)",
                    [],
                )
                .unwrap();
                conn.execute_batch("ANALYZE;").unwrap();
                let stat: i64 = conn
                    .query_row(
                        "SELECT count(*) FROM sqlite_master WHERE name = 'sqlite_stat1'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(stat, 1);
            }
            let conn = open(&path).unwrap_or_else(|e| panic!("{version:?}: {e}"));
            assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
            // Y se puede volver a abrir después de migrar.
            drop(conn);
            open(&path).unwrap();
        }
    }

    #[test]
    fn las_tablas_de_analyze_tienen_el_sql_de_sqlite() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE t (a); CREATE INDEX t_a ON t (a); INSERT INTO t VALUES (1); ANALYZE;",
        )
        .unwrap();
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name = 'sqlite_stat1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sql, ANALYZE_TABLES[0].1);
    }

    /// `sqlite_master` tal cual, sin normalizar.
    fn esquema_crudo(conn: &Connection) -> Vec<(String, String, String, Option<String>)> {
        let mut stmt = conn
            .prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn las_bases_migradas_tienen_los_mismos_objetos_que_una_nueva() {
        let dir = tempfile::tempdir().unwrap();
        let nueva = open(&dir.path().join("nueva.db")).unwrap();
        let esperado = esquema_crudo(&nueva);
        for version in 0..SCHEMA_VERSION {
            let path = dir.path().join(format!("v{version}.db"));
            // Como una biblioteca de entonces: cada migración en su momento,
            // con la base cerrada entre medias.
            for v in 1..=version {
                let mut conn = Connection::open(&path).unwrap();
                let tx = conn.transaction().unwrap();
                tx.execute_batch(MIGRATIONS[v as usize - 1]).unwrap();
                tx.pragma_update(None, "user_version", v).unwrap();
                tx.commit().unwrap();
            }
            {
                let conn = Connection::open(&path).unwrap();
                harden(&conn).unwrap();
                assert!(schema_valid(&conn).unwrap(), "v{version}");
            }
            let conn = open(&path).unwrap();
            assert_eq!(esquema_crudo(&conn), esperado, "desde v{version}");
        }
        // Las tablas internas de FTS5 y de SQLite cuentan como propias.
        let objetos = schema_objects(&nueva).unwrap();
        for (tipo, nombre) in [
            ("table", "photo_search_data"),
            ("table", "photo_search_idx"),
            ("table", "photo_search_content"),
            ("table", "photo_search_docsize"),
            ("table", "photo_search_config"),
            ("index", "sqlite_autoindex_photos_1"),
        ] {
            assert!(
                objetos.iter().any(|(t, n, _, _)| t == tipo && n == nombre),
                "{nombre}"
            );
        }
        assert_eq!(
            objetos,
            expected_schemas().unwrap()[SCHEMA_VERSION as usize]
        );
    }

    #[test]
    fn los_saltos_de_linea_de_windows_no_cuentan() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mnemos.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute_batch(&FIRST_MIGRATION.replace('\n', "\r\n"))
                .unwrap();
            tx.pragma_update(None, "user_version", 1).unwrap();
            tx.commit().unwrap();
        }
        drop(open(&path).unwrap());
    }
}
