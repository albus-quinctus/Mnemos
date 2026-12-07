//! Base de datos SQLite de la biblioteca y sus migraciones.

use std::path::Path;

use rusqlite::Connection;

use crate::error::{Error, Result};

/// Migraciones en orden. La posición `i` lleva el esquema a la versión `i + 1`.
/// Nunca se edita una migración publicada: se añade una nueva.
const MIGRATIONS: &[&str] = &[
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

/// Abre (o crea) la base de datos y la lleva a la última versión del esquema.
///
/// Antes de nada comprueba la base con `PRAGMA quick_check` (spec 022): si
/// está dañada, o SQLite no la reconoce como base de datos, devuelve
/// [`Error::DatabaseDamaged`] sin migrar ni escribir en ella. Antes de migrar
/// una base que ya tenía datos guarda una copia en `.mnemos/copias/`; si no
/// puede, no migra.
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
    if !crate::backups::quick_check(&conn).map_err(damaged)? {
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

fn configure(conn: &Connection) -> Result<()> {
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
            conn.execute_batch(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, content_hash)
                 VALUES (1, 'Originales/a.jpg', 10, 5, 1, 'aa'), (2, 'Originales/b.jpg', 20, 6, 2, 'bb');",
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
}
