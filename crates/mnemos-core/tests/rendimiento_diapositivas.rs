//! Medición de la lista del pase de diapositivas (spec 028) con 10 000 fotos.
//!
//! Las fotos son solo filas de la base de datos: ninguna medida abre un
//! archivo. No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_diapositivas -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::time::{Duration, Instant};

use mnemos_core::{Library, SearchQuery, View};
use rusqlite::params;

const FOTOS: i64 = 10_000;
/// 2026-10-26 a mediodía, en hora de pared.
const AHORA: i64 = 1_793_016_000;
/// Segundos entre dos fotos seguidas.
const PASO: i64 = 50_000;
const LIMITE: Duration = Duration::from_millis(100);

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

/// Fotos de la 1 (la más reciente) a la `FOTOS` (la más antigua). Una de
/// cada 10 es un vídeo y una de cada 13 está editada.
fn biblioteca() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let conn = lib.connection();
    conn.execute_batch("BEGIN").unwrap();
    for i in 1..=FOTOS {
        let rel = format!("Originales/{:03}/IMG_{i:05}.jpg", i / 1000);
        let fecha = AHORA - i * PASO;
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                 taken_at, taken_local, metadata_at, stack_auto_at,
                                 media_kind, edit_version)
             VALUES (?1, ?2, 1, ?3, 0, ?3, ?3, 1, 1, ?4, ?5)",
            params![
                i,
                rel,
                fecha,
                if i % 10 == 0 { "video" } else { "foto" },
                (i % 13 == 0).then_some(1),
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
            params![i, rel],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
    (dir, lib)
}

#[test]
#[ignore]
fn diapositivas_con_10_000_fotos() {
    let (_dir, mut lib) = biblioteca();
    // 500 pilas de 3 fotos y un álbum de 5 000 fotos.
    for k in 0..500 {
        let miembros: Vec<i64> = (0..3).map(|j| 20 * k + 1 + j).collect();
        lib.stack_photos(&miembros).unwrap();
    }
    let album = lib.create_album("Grande").unwrap();
    let ids: Vec<i64> = (1..=FOTOS).step_by(2).collect();
    lib.add_to_album(album, &ids).unwrap();
    let pila: i64 = lib
        .connection()
        .query_row("SELECT stack_id FROM photos WHERE id = 5001", [], |r| {
            r.get(0)
        })
        .unwrap();
    let todo = SearchQuery::parse("img");

    let mut peor = Duration::ZERO;
    let (n, t) = medir("diapositivas de Fotos", || {
        lib.slides(View::Photos).unwrap().len()
    });
    assert_eq!(n, 9_000 - 1_000);
    peor = peor.max(t);
    let (n, t) = medir("diapositivas del álbum (5 000 fotos)", || {
        lib.slides(View::Album(album)).unwrap().len()
    });
    assert!(n > 0);
    peor = peor.max(t);
    let (n, t) = medir("diapositivas de una pila", || {
        lib.slides(View::Stack(pila)).unwrap().len()
    });
    assert_eq!(n, 3);
    peor = peor.max(t);
    let (n, t) = medir("diapositivas de la búsqueda «img»", || {
        lib.search_slides(&todo).unwrap().len()
    });
    assert_eq!(n, 8_000);
    peor = peor.max(t);
    assert!(peor < LIMITE, "la más lenta tardó {peor:?}");
}
