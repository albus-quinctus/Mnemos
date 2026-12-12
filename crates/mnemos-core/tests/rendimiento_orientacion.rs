//! Medición de la relectura única de la orientación (decisión 010) con
//! 10 000 fotos.
//!
//! Las fotos son filas de la base con orientación 1 y un archivo pequeño de
//! verdad en una carpeta temporal: copias de `tests/fixtures/foto de año
//! 🌅.jpg` (sin EXIF), de `fecha-exif.jpg` (EXIF sin orientación) y de
//! `exif-roto.jpg` (EXIF cortado con la orientación 6, las que se corrigen),
//! cada una con su miniatura. Los archivos se acaban de escribir y están en la
//! caché del sistema: la medida no cuenta la lectura del disco. El relleno de
//! la fecha y la cámara se da por hecho, para medir solo la orientación (el
//! relleno se mide en `rendimiento_fecha_camara`). No corre con
//! `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_orientacion -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fs;
use std::time::{Duration, Instant};

use mnemos_core::Library;
use mnemos_core::thumbnails::thumbnail_rel_path;
use rusqlite::params;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");
const FOTOS: i64 = 10_000;
/// Una foto de cada `CADA` tiene el EXIF roto; otra, EXIF sin orientación.
const CADA: i64 = 20;
const LIMITE: Duration = Duration::from_secs(5);

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

fn biblioteca() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let sin_exif = fs::read(format!("{FIXTURES}/foto de año 🌅.jpg")).unwrap();
    let con_fecha = fs::read(format!("{FIXTURES}/fecha-exif.jpg")).unwrap();
    let roto = fs::read(format!("{FIXTURES}/exif-roto.jpg")).unwrap();
    let conn = lib.connection();
    conn.execute_batch("BEGIN").unwrap();
    for i in 1..=FOTOS {
        let carpeta = format!("Originales/{:03}", i / 200);
        fs::create_dir_all(dir.path().join(&carpeta)).unwrap();
        let rel = format!("{carpeta}/IMG_{i:05}.JPG");
        let bytes = match i % CADA {
            0 => &roto,
            1 => &con_fecha,
            _ => &sin_exif,
        };
        fs::write(dir.path().join(&rel), bytes).unwrap();
        let hash = format!("{i:064x}");
        let miniatura = dir.path().join(thumbnail_rel_path(&hash).unwrap());
        fs::create_dir_all(miniatura.parent().unwrap()).unwrap();
        fs::write(&miniatura, b"miniatura").unwrap();
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                 content_hash, width, height, orientation, media_kind)
             VALUES (?1, ?2, ?3, 0, 0, ?4, 16, 16, 1, 'foto')",
            params![i, rel, bytes.len() as i64, hash],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO library_meta (key, value) VALUES (?1, '1')",
        [mnemos_core::exif_reread::FILL_REREAD_KEY],
    )
    .unwrap();
    conn.execute_batch("COMMIT").unwrap();
    (dir, lib)
}

#[test]
#[ignore]
fn releer_la_orientacion_de_10_000_fotos() {
    let (dir, mut lib) = biblioteca();
    let rotas = FOTOS / CADA;

    let (informe, t) = medir(
        "reread_damaged_exif (10 000 fotos con orientación 1)",
        || lib.reread_damaged_exif().unwrap(),
    );
    println!(
        "{:<56} {:>8}",
        "  examinadas / corregidas",
        format!("{} / {}", informe.examined, informe.corrected)
    );
    assert_eq!(informe.examined as i64, FOTOS);
    assert_eq!(informe.corrected as i64, rotas);
    let (otra, t_otra) = medir("reread_damaged_exif otra vez (ya hecha)", || {
        lib.reread_damaged_exif().unwrap()
    });
    assert!(otra.already_done);

    let giradas: i64 = lib
        .connection()
        .query_row(
            "SELECT count(*) FROM photos WHERE orientation = 6",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(giradas, rotas);
    let miniaturas = (1..=FOTOS)
        .filter(|i| {
            dir.path()
                .join(thumbnail_rel_path(&format!("{i:064x}")).unwrap())
                .is_file()
        })
        .count() as i64;
    assert_eq!(miniaturas, FOTOS - rotas);

    assert!(t < LIMITE, "la pasada tarda {t:?}");
    assert!(t_otra < Duration::from_millis(10), "{t_otra:?}");
}
