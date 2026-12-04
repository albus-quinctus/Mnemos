//! Medición de las pilas (spec 023) con 10 000 fotos y 1 000 pilas.
//!
//! Las fotos son solo filas de la base de datos: ninguna medida abre un
//! archivo. No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_pilas -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::time::{Duration, Instant};

use mnemos_core::{Library, SearchQuery, View};
use rusqlite::params;

const FOTOS: i64 = 10_000;
const PILAS: i64 = 1_000;
/// 2026-10-26 a mediodía, en hora de pared.
const AHORA: i64 = 1_793_016_000;
/// Segundos entre dos fotos seguidas: más de un año de diferencia entre la
/// primera y la última, repartidas en unos 16 años.
const PASO: i64 = 50_000;
const LIMITE: Duration = Duration::from_millis(100);

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

/// Fotos de la 1 (la más reciente) a la `FOTOS` (la más antigua). `pendientes`
/// deja las fotos sin examinar por la agrupación automática; `pares` hace que
/// las primeras `pares` parejas sean un RAW y su JPEG.
fn biblioteca(pendientes: bool, pares: i64) -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let conn = lib.connection();
    conn.execute_batch("BEGIN").unwrap();
    for i in 1..=FOTOS {
        // Los pares ocupan ids seguidos (2k + 1 y 2k + 2) con el mismo nombre.
        let (nombre, ext) = if i <= 2 * pares {
            (
                format!("IMG_{:05}", (i + 1) / 2),
                if i % 2 == 1 { "cr2" } else { "jpg" },
            )
        } else {
            (format!("IMG_{i:05}"), "jpg")
        };
        let rel = format!(
            "Originales/{:03}/{nombre}.{ext}",
            if i <= 2 * pares { (i + 1) / 2 } else { i } / 1000
        );
        // Las parejas comparten fecha; las demás van a 50 000 s unas de otras,
        // así que no hay ráfagas por la cámara.
        let fecha = AHORA - if i <= 2 * pares { (i + 1) / 2 } else { i } * PASO;
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                 taken_at, taken_local, camera, metadata_at,
                                 favorite, stack_auto_at)
             VALUES (?1, ?2, 1, ?3, 0, ?3, ?3, 'Canon EOS 80D', 1, ?4, ?5)",
            params![i, rel, fecha, i % 7 == 3, (!pendientes).then_some(1)],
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
fn pilas_con_10_000_fotos() {
    // Sin parejas ni ráfagas: las pilas las hace el usuario.
    let (_dir, mut lib) = biblioteca(false, 0);
    // 1 000 pilas de 2 a 4 fotos con ids seguidos cada 10 (de 1 a 3 000 y
    // pico fotos apiladas, repartidas por toda la línea de tiempo).
    let mut grandes = Vec::new();
    for k in 0..PILAS {
        let miembros: Vec<i64> = (0..2 + k % 3).map(|j| 10 * k + 1 + j).collect();
        lib.stack_photos(&miembros).unwrap();
        grandes.push(miembros[0]);
    }
    let apiladas: i64 = lib
        .connection()
        .query_row(
            "SELECT count(*) FROM photos WHERE stack_id IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("fotos apiladas: {apiladas} en {PILAS} pilas");
    let pila: i64 = lib
        .connection()
        .query_row("SELECT stack_id FROM photos WHERE id = 5001", [], |r| {
            r.get(0)
        })
        .unwrap();

    // Un álbum y una etiqueta grandes (1 000 fotos) y otros muy selectivos
    // (5 fotos entre las más antiguas): con `+id` esas vistas recorren el
    // índice temporal hasta el final.
    let album = lib.create_album("Grande").unwrap();
    let ids: Vec<i64> = (0..1000).map(|k| 1 + k * 10 + k % 3).collect();
    lib.add_to_album(album, &ids).unwrap();
    let album_raro = lib.create_album("Selectivo").unwrap();
    lib.add_to_album(album_raro, &[9_991, 9_995, 9_996, 9_998, 10_000])
        .unwrap();
    let etiqueta = lib.create_tag("Grande").unwrap().id;
    lib.add_tag(&ids, etiqueta).unwrap();
    let etiqueta_rara = lib.create_tag("Selectiva").unwrap().id;
    lib.add_tag(&[9_991, 9_995, 9_996, 9_998, 10_000], etiqueta_rara)
        .unwrap();
    // Relleno para que las listas no sean de un solo elemento.
    for a in 0..29 {
        let id = lib.create_album(&format!("Álbum {a:02}")).unwrap();
        let ids: Vec<i64> = (0..300).map(|k| (a * 31 + k * 33) % FOTOS + 1).collect();
        lib.add_to_album(id, &ids).unwrap();
    }
    for t in 0..99 {
        let id = lib.create_tag(&format!("Etiqueta {t:03}")).unwrap().id;
        let ids: Vec<i64> = (0..200).map(|k| (t * 37 + k * 50) % FOTOS + 1).collect();
        lib.add_tag(&ids, id).unwrap();
    }

    let vistas = [
        ("Fotos", View::Photos),
        ("Favoritos", View::Favorites),
        ("Álbum de 1 000 fotos", View::Album(album)),
        (
            "Álbum de 5 fotos (las más antiguas)",
            View::Album(album_raro),
        ),
        ("Etiqueta de 1 000 fotos", View::Tag(etiqueta)),
        (
            "Etiqueta de 5 fotos (las más antiguas)",
            View::Tag(etiqueta_rara),
        ),
        ("Pila de 4 fotos", View::Stack(pila)),
    ];
    let mut peor = Duration::ZERO;
    for (nombre, vista) in vistas {
        let (meses, t_meses) = medir(&format!("meses: {nombre}"), || {
            lib.view_months(vista).unwrap()
        });
        let (pagina, t_pagina) = medir(&format!("1.ª página de 500: {nombre}"), || {
            lib.view_page(vista, None, 500).unwrap()
        });
        let total: u64 = meses.iter().map(|m| m.photos).sum();
        println!(
            "{:<56} {:>8}",
            "  tarjetas (meses) y en la página",
            format!("{total} / {}", pagina.photos.len())
        );
        peor = peor.max(t_meses).max(t_pagina);
    }

    // Búsqueda: una tarjeta por pila.
    let mut peor_busqueda = Duration::ZERO;
    for texto in ["img", "img_050", "2020"] {
        let query = SearchQuery::parse(texto);
        let ((meses, pagina), t) = medir(
            &format!("búsqueda «{texto}»: meses y 1.ª página de 500"),
            || {
                (
                    lib.search_months(&query).unwrap(),
                    lib.search_page(&query, None, 500).unwrap(),
                )
            },
        );
        let total: u64 = meses.iter().map(|m| m.photos).sum();
        println!(
            "{:<56} {:>8}",
            "  encontradas y en la página",
            format!("{total} / {}", pagina.photos.len())
        );
        peor_busqueda = peor_busqueda.max(t);
    }

    // Listas con recuentos por tarjetas.
    let (_, t_albumes) = medir("lista de álbumes (recuento y portada)", || {
        lib.albums().unwrap()
    });
    let (_, t_tags) = medir("lista de etiquetas (recuento y portada)", || {
        lib.tags().unwrap()
    });
    let (_, t_opciones) = medir("opciones del panel de filtros", || {
        lib.filter_options().unwrap()
    });
    let (_, t_explorar) = medir("Explorar (recuerdos y colecciones)", || {
        lib.explore(AHORA).unwrap()
    });

    // Agrupación automática sobre una biblioteca entera: 10 000 fotos
    // pendientes, 1 000 parejas RAW + JPEG.
    let (_dir2, mut nueva) = biblioteca(true, PILAS);
    let (creadas, t_auto) = medir("auto_stack_pending (10 000 fotos, 1 000 parejas)", || {
        nueva.auto_stack_pending().unwrap()
    });
    println!("{:<56} {creadas:>8}", "  pilas creadas");
    let (otra, t_repetir) = medir("auto_stack_pending otra vez (nada pendiente)", || {
        nueva.auto_stack_pending().unwrap()
    });
    assert_eq!(otra, 0);

    assert!(peor < LIMITE, "peor vista: {peor:?}");
    assert!(peor_busqueda < LIMITE, "peor búsqueda: {peor_busqueda:?}");
    for (nombre, t) in [
        ("álbumes", t_albumes),
        ("etiquetas", t_tags),
        ("opciones", t_opciones),
        ("explorar", t_explorar),
        ("repetir la agrupación", t_repetir),
    ] {
        assert!(t < LIMITE, "{nombre}: {t:?}");
    }
    assert!(t_auto < Duration::from_secs(2), "agrupación: {t_auto:?}");
}
