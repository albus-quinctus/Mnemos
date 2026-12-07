//! Medición de los lugares sin conexión (spec 026) con 10 000 fotos con
//! coordenadas repartidas por España y Europa.
//!
//! Los originales son archivos mínimos: las coordenadas ya están en la base
//! (como las de Takeout), así que el trabajo no abre el archivo y se mide la
//! ciudad más cercana, la escritura de `places` y del índice de búsqueda. No
//! corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_lugares -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mnemos_core::{JobStep, JobStop, Library, SearchQuery, View};
use rusqlite::params;

const FOTOS: i64 = 10_000;
/// 2026-11-16 12:00 UTC.
const HOY: i64 = 1_794_830_400;

#[test]
#[ignore]
fn lugares_con_10_000_fotos() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Originales/x")).unwrap();
    let mut lib = Library::create(dir.path()).unwrap();
    {
        let conn = lib.connection();
        conn.execute_batch("BEGIN").unwrap();
        for i in 1..=FOTOS {
            // Dos tercios por España (35,5 a 43,8 N, -9 a 3 E) y el resto por
            // Europa (36 a 60 N, -10 a 30 E), con una rejilla pseudoaleatoria.
            let (a, b) = ((i * 7919) % 1000, (i * 104_729) % 1000);
            let (lat, lon) = if i % 3 != 0 {
                (
                    35.5 + 8.3 * a as f64 / 1000.0,
                    -9.0 + 12.0 * b as f64 / 1000.0,
                )
            } else {
                (
                    36.0 + 24.0 * a as f64 / 1000.0,
                    -10.0 + 40.0 * b as f64 / 1000.0,
                )
            };
            let rel = format!("Originales/x/IMG_{i:05}.jpg");
            std::fs::write(dir.path().join(&rel), b"x").unwrap();
            conn.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, taken_at, imported_at,
                                     latitude, longitude)
                 VALUES (?1, ?2, 1, ?3, ?3, ?3, ?4, ?5)",
                params![i, rel, HOY - i * 3600, lat, lon],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
                params![i, rel],
            )
            .unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
    }
    assert_eq!(
        lib.job_status(JobStep::Place).unwrap().pending,
        FOTOS as u64
    );

    let inicio = Instant::now();
    mnemos_core::geodata::city_count();
    println!("carga de las ciudades: {:?}", inicio.elapsed());

    let inicio = Instant::now();
    let run = lib.run_place_jobs(&AtomicBool::new(false), |_| {}).unwrap();
    let t = inicio.elapsed();
    println!(
        "run_place_jobs: {:.2} s ({:.0} µs por foto, {} hechas, {} fallidas)",
        t.as_secs_f64(),
        t.as_secs_f64() * 1e6 / FOTOS as f64,
        run.done,
        run.failed
    );
    assert_eq!(
        (run.done, run.failed, run.stop),
        (FOTOS as u64, 0, JobStop::Finished)
    );

    // La primera vez SQLite aún prepara y lee páginas: se mide la segunda.
    lib.places().unwrap();
    lib.explore(HOY).unwrap();
    let inicio = Instant::now();
    let lugares = lib.places().unwrap();
    println!("places: {:?} ({} lugares)", inicio.elapsed(), lugares.len());
    let inicio = Instant::now();
    let e = lib.explore(HOY).unwrap();
    println!(
        "explore: {:?} ({} lugares de {})",
        inicio.elapsed(),
        e.places.len(),
        e.places_total
    );
    let primero = lugares[0].place.id;
    let inicio = Instant::now();
    lib.view_months(View::Place(primero)).unwrap();
    let pagina = lib.view_page(View::Place(primero), None, 500).unwrap();
    println!(
        "vista del lugar más grande: {:?} ({} fotos)",
        inicio.elapsed(),
        pagina.photos.len()
    );
    let consulta = SearchQuery::parse(&lugares[0].place.name);
    let inicio = Instant::now();
    lib.search_months(&consulta).unwrap();
    let r = lib.search_page(&consulta, None, 500).unwrap();
    println!(
        "búsqueda por lugar: {:?} ({} en la primera página)",
        inicio.elapsed(),
        r.photos.len()
    );
}
