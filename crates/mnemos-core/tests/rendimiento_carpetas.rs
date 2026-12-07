//! Medición del árbol de carpetas (spec 028) con 10 000 fotos repartidas en
//! 15 años de `Originales/AAAA/MM`, con pilas, Papelera y 20 importaciones.
//!
//! Las fotos son solo filas de la base de datos: el árbol no abre ningún
//! archivo. No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_carpetas -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::time::{Duration, Instant};

use mnemos_core::timeline::View;
use mnemos_core::{FolderKind, Library};
use rusqlite::params;

const FOTOS: i64 = 10_000;
const IMPORTACIONES: i64 = 20;
const DIA: i64 = 86_400;
/// 2026-11-16 12:00 UTC.
const HOY: i64 = 1_794_830_400;

#[test]
#[ignore]
fn arbol_de_carpetas_con_10_000_fotos() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    {
        let conn = lib.connection();
        conn.execute_batch("BEGIN").unwrap();
        // 20 importaciones con la raíz y 5 subcarpetas cada una.
        let mut source_folders = Vec::new();
        for i in 1..=IMPORTACIONES {
            conn.execute(
                "INSERT INTO imports (id, source_name, started_at, copied) VALUES (?1, ?2, ?3, 500)",
                params![i, format!("DCIM {i}"), HOY - i * DIA],
            )
            .unwrap();
            for sub in [
                "",
                "100CANON",
                "101CANON",
                "Viaje/Día 1",
                "Viaje/Día 2",
                "Viaje/Día 10",
            ] {
                let id: i64 = conn
                    .query_row(
                        "INSERT INTO source_folders (import_id, path) VALUES (?1, ?2) RETURNING id",
                        params![i, sub],
                        |r| r.get(0),
                    )
                    .unwrap();
                source_folders.push(id);
            }
        }
        for i in 1..=FOTOS {
            let taken = HOY - (i * 473_053) % (15 * 365 * DIA);
            let year = 2026 - (HOY - taken) / (365 * DIA);
            let month = 1 + (i % 12);
            conn.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, taken_at, imported_at,
                                     edit_version, archived_at, trashed_at, source_folder_id)
                 VALUES (?1, ?2, 1, ?3, ?3, 0, ?4, ?5, ?6, ?7)",
                params![
                    i,
                    format!("Originales/{year}/{month:02}/IMG_{i:05}.jpg"),
                    taken,
                    (i % 61 == 0).then_some(1),
                    (i % 113 == 0).then_some(HOY),
                    (i % 97 == 0).then_some(HOY),
                    // Las de antes de la spec 028 (1 de cada 4) no tienen origen.
                    (i % 4 != 0).then(|| source_folders[(i as usize) % source_folders.len()]),
                ],
            )
            .unwrap();
        }
        // Una pila de dos fotos cada diez.
        for i in (10..=FOTOS).step_by(10) {
            conn.execute(
                "INSERT INTO stacks (id, cover_id, kind, created_at) VALUES (?1, ?1, 'rafaga', 0)",
                [i],
            )
            .unwrap();
            conn.execute(
                "UPDATE photos SET stack_id = ?1, stack_hidden = (id <> ?1) WHERE id IN (?1, ?1 - 1)",
                [i],
            )
            .unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
    }

    for kind in [FolderKind::Biblioteca, FolderKind::Origen] {
        // La primera vez SQLite aún prepara y lee páginas: se mide la segunda.
        lib.folder_tree(kind).unwrap();
        let inicio = Instant::now();
        let tree = lib.folder_tree(kind).unwrap();
        let t = inicio.elapsed();
        let total: u64 = tree.iter().map(|n| n.photos_total).sum();
        println!(
            "folder_tree({kind:?}): {:.1} ms ({} nodos de primer nivel, {total} tarjetas)",
            t.as_secs_f64() * 1000.0,
            tree.len()
        );
        assert!(!tree.is_empty());
        assert!(t < Duration::from_millis(100), "{t:?}");
    }

    let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
    let mes = &tree[0].children[0].children[0];
    let carpeta = mes.folder.unwrap();
    let inicio = Instant::now();
    let pagina = lib.view_page(View::Folder(carpeta), None, 200).unwrap();
    let t = inicio.elapsed();
    println!(
        "view_page(Folder): {:.1} ms ({} fotos)",
        t.as_secs_f64() * 1000.0,
        pagina.photos.len()
    );
    assert_eq!(pagina.photos.len() as u64, mes.photos.min(200));
    assert!(t < Duration::from_millis(100), "{t:?}");
}
