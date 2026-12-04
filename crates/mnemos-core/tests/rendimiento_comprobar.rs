//! Medición de comprobar la biblioteca (spec 022) con 10 000 archivos
//! pequeños de verdad en disco.
//!
//! No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_comprobar -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fs;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mnemos_core::{Library, VerifyOptions};
use rusqlite::params;

const ARCHIVOS: i64 = 10_000;
const SOBRAN: i64 = 50;

#[test]
#[ignore]
fn comprobar_10_000_archivos() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::create(dir.path()).unwrap();
    {
        let conn = lib.connection();
        conn.execute_batch("BEGIN").unwrap();
        for i in 1..=ARCHIVOS {
            let rel = format!("Originales/{:03}/IMG_{i:05}.jpg", i / 1000);
            let bytes = format!("contenido de la foto {i:05} {}", "x".repeat(2_000)).into_bytes();
            let path = dir.path().join(&rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &bytes).unwrap();
            conn.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at, content_hash)
                 VALUES (?1, ?2, ?3, 1, 1, ?4)",
                params![i, rel, bytes.len() as i64, blake3::hash(&bytes).to_hex().to_string()],
            )
            .unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
    }
    // Algunos dañados, algunos que faltan y algunos que sobran.
    for i in 1..=SOBRAN {
        let rel = format!("Originales/{:03}/IMG_{i:05}.jpg", i / 1000);
        fs::write(dir.path().join(&rel), b"roto").unwrap();
        let rel = format!("Originales/{:03}/IMG_{:05}.jpg", (i + 100) / 1000, i + 100);
        fs::remove_file(dir.path().join(rel)).unwrap();
        fs::write(dir.path().join(format!("Originales/extra_{i}.jpg")), b"x").unwrap();
    }

    let inicio = Instant::now();
    let informe = lib
        .verify(VerifyOptions::default(), &AtomicBool::new(false), |_| {})
        .unwrap();
    let total = inicio.elapsed();
    println!(
        "comprobar {ARCHIVOS} archivos: {:.0} ms ({:.1} us por archivo)",
        total.as_secs_f64() * 1000.0,
        total.as_secs_f64() * 1e6 / ARCHIVOS as f64
    );
    assert!(!informe.cancelled);
    assert_eq!(informe.damaged.len() as i64, SOBRAN);
    assert_eq!(informe.missing.len() as i64, SOBRAN);
    assert_eq!(informe.extra.len() as i64, SOBRAN);

    // Segunda vuelta, desde cero: ya con la caché del sistema caliente y con
    // las marcas de la base que hay que reescribir.
    let inicio = Instant::now();
    lib.verify(
        VerifyOptions { restart: true },
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    println!(
        "segunda vuelta: {:.0} ms",
        inicio.elapsed().as_secs_f64() * 1000.0
    );
}
