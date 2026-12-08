//! Medición de las Live Photos y fotos con movimiento (spec 025) con 10 000
//! fotos, 1 000 de ellas emparejadas con su vídeo.
//!
//! Las fotos son filas de la base de datos con un archivo pequeño de verdad en
//! una carpeta temporal (una copia de `tests/fixtures/fecha-exif.jpg` o de
//! `video-camara.mov`), para que `live_pending` pueda abrirlos. Los archivos
//! se acaban de escribir y están en la caché del sistema: la medida no cuenta
//! la lectura del disco. Después se marcan 500 fotos con clip incrustado y se
//! miden las vistas. No corre con `cargo test` normal. Se lanza en modo
//! release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_movimiento -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fs;
use std::time::{Duration, Instant};

use mnemos_core::{Collection, Library, SearchQuery, View};
use rusqlite::params;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");
const FOTOS: i64 = 10_000;
/// Una foto de cada `CADA` lleva su vídeo emparejado.
const CADA: i64 = 10;
/// Vídeos largos sueltos, que no son de ninguna Live Photo.
const SUELTOS: i64 = 200;
/// 2026-10-26 a mediodía, en hora de pared.
const AHORA: i64 = 1_793_016_000;
const PASO: i64 = 50_000;
const LIMITE: Duration = Duration::from_millis(100);

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

/// Fotos de la 1 (la más reciente) a la `FOTOS`, en carpetas de 200. Los
/// vídeos de las Live Photos (ids desde `FOTOS + 1`) van en la carpeta de su
/// foto, con el mismo nombre y la misma fecha. Todo está ya examinado por las
/// pilas y pendiente de la detección de movimiento.
fn biblioteca() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let jpg = fs::read(format!("{FIXTURES}/fecha-exif.jpg")).unwrap();
    let mov = fs::read(format!("{FIXTURES}/video-camara.mov")).unwrap();
    let conn = lib.connection();
    conn.execute_batch("BEGIN").unwrap();
    let fila = |id: i64, rel: String, fecha: i64, video: bool, duracion: Option<i64>| {
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                 taken_at, taken_local, camera, metadata_at, favorite,
                                 media_kind, duration_ms, stack_auto_at)
             VALUES (?1, ?2, 1, ?3, 0, ?3, ?3, 'iPhone 15', 1, ?4, ?5, ?6, 1)",
            params![
                id,
                rel,
                fecha,
                id % 7 == 3,
                if video { "video" } else { "foto" },
                duracion
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
            params![id, rel],
        )
        .unwrap();
    };
    let mut video = FOTOS;
    for i in 1..=FOTOS {
        let carpeta = format!("Originales/{:03}", i / 200);
        fs::create_dir_all(dir.path().join(&carpeta)).unwrap();
        let fecha = AHORA - i * PASO;
        let rel = format!("{carpeta}/IMG_{i:05}.JPG");
        fs::write(dir.path().join(&rel), &jpg).unwrap();
        fila(i, rel, fecha, false, None);
        if i % CADA == 0 {
            video += 1;
            let rel = format!("{carpeta}/IMG_{i:05}.MOV");
            fs::write(dir.path().join(&rel), &mov).unwrap();
            fila(video, rel, fecha, true, Some(2_500));
        }
    }
    for k in 1..=SUELTOS {
        // Más de 10 s: la detección no los abre.
        let id = video + k;
        let rel = format!("Originales/{:03}/VID_{k:05}.MP4", (k * 50) / 200);
        fila(id, rel, AHORA - k * 50 * PASO + 7, true, Some(60_000));
    }
    conn.execute_batch("COMMIT").unwrap();
    (dir, lib)
}

#[test]
#[ignore]
fn movimiento_con_10_000_fotos() {
    let (_dir, mut lib) = biblioteca();
    let videos = FOTOS / CADA;

    let (informe, t_pendiente) = medir(
        "live_pending (10 000 fotos, 1 000 vídeos de Live Photo)",
        || lib.live_pending().unwrap(),
    );
    println!(
        "{:<56} {:>8}",
        "  examinadas / emparejadas",
        format!("{} / {}", informe.examinadas, informe.emparejadas)
    );
    assert_eq!(informe.examinadas as i64, FOTOS + videos + SUELTOS);
    assert_eq!(informe.emparejadas as i64, videos);
    assert_eq!(informe.sin_archivo, 0);
    let (otra, t_repetir) = medir("live_pending otra vez (nada pendiente)", || {
        lib.live_pending().unwrap()
    });
    assert_eq!(otra.examinadas, 0);

    // 500 fotos con el clip incrustado (como las de Pixel y Samsung), 300
    // pilas de 3 fotos, y un álbum y una etiqueta de 1 000 fotos con la mitad
    // emparejadas.
    lib.connection()
        .execute(
            "UPDATE photos SET motion_offset = 100, motion_length = 500
             WHERE id <= ?1 AND id % 20 = 5",
            [FOTOS],
        )
        .unwrap();
    for k in 0..300 {
        let miembros: Vec<i64> = (1..=3).map(|j| 30 * k + j).collect();
        lib.stack_photos(&miembros).unwrap();
    }
    let ids: Vec<i64> = (1..=500).flat_map(|k| [10 * k - 1, 10 * k]).collect();
    let album = lib.create_album("Grande").unwrap();
    lib.add_to_album(album, &ids).unwrap();
    let etiqueta = lib.create_tag("Grande").unwrap().id;
    lib.add_tag(&ids, etiqueta).unwrap();

    let vistas = [
        ("Fotos", View::Photos),
        ("Favoritos", View::Favorites),
        ("Álbum de 1 000 fotos", View::Album(album)),
        ("Etiqueta de 1 000 fotos", View::Tag(etiqueta)),
        ("Con movimiento", View::Collection(Collection::Motion)),
        ("Vídeos", View::Collection(Collection::Videos)),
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
        if matches!(vista, View::Collection(Collection::Motion)) {
            assert_eq!(total, 1_500);
        }
        if matches!(vista, View::Collection(Collection::Videos)) {
            assert_eq!(total as i64, SUELTOS);
        }
        peor = peor.max(t_meses).max(t_pagina);
    }

    let query = SearchQuery::parse("img");
    let ((meses, pagina), t_busqueda) =
        medir("búsqueda «img»: meses y 1.ª página de 500", || {
            (
                lib.search_months(&query).unwrap(),
                lib.search_page(&query, None, 500).unwrap(),
            )
        });
    let total: u64 = meses.iter().map(|m| m.photos).sum();
    println!(
        "{:<56} {:>8}",
        "  encontradas y en la página",
        format!("{total} / {}", pagina.photos.len())
    );
    let (_, t_albumes) = medir("lista de álbumes (recuento y portada)", || {
        lib.albums().unwrap()
    });
    let (_, t_opciones) = medir("opciones del panel de filtros", || {
        lib.filter_options().unwrap()
    });
    let (explorar, t_explorar) = medir("Explorar (recuerdos y colecciones)", || {
        lib.explore(AHORA).unwrap()
    });
    assert!(!explorar.collections.is_empty());

    assert!(peor < LIMITE, "peor vista: {peor:?}");
    for (nombre, t) in [
        ("búsqueda", t_busqueda),
        ("álbumes", t_albumes),
        ("opciones", t_opciones),
        ("explorar", t_explorar),
        ("repetir la detección", t_repetir),
    ] {
        assert!(t < LIMITE, "{nombre}: {t:?}");
    }
    assert!(
        t_pendiente < Duration::from_secs(2),
        "detección: {t_pendiente:?}"
    );
}
