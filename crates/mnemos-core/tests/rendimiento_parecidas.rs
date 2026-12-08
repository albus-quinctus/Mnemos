//! Medición de los duplicados parecidos (spec 027) con 10 000 fotos y sus
//! huellas perceptuales sintéticas.
//!
//! Las fotos y las huellas son solo filas de la base de datos: ninguna medida
//! abre un archivo ni calcula una huella. Una de cada ocho fotos empieza una
//! ráfaga de 2 a 5 parecidas (de 1 a 6 bits distintos de la primera); las
//! demás son huellas al azar. Hay además copias exactas, huellas planas, fallos,
//! vídeos, fotos en la Papelera y parejas marcadas como «No son parecidas».
//! No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_parecidas -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::time::{Duration, Instant};

use mnemos_core::Library;
use mnemos_core::similar::{DEFAULT_MAX_DISTANCE, MAX_DISTANCE};
use rusqlite::params;

const FOTOS: i64 = 10_000;
/// 2026-10-26 a mediodía, en hora de pared.
const AHORA: i64 = 1_793_016_000;
const PASO: i64 = 50_000;
const LIMITE: Duration = Duration::from_secs(1);
/// Parejas marcadas como «No son parecidas».
const DESCARTADAS: usize = 100;

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

/// Generador xorshift: los mismos datos en cada pasada.
struct Azar(u64);

impl Azar {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Una máscara con `n` bits al azar (pueden repetirse).
    fn bits(&mut self, n: u64) -> u64 {
        (0..n).fold(0, |m, _| m | 1 << (self.next() % 64))
    }
}

fn biblioteca() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let conn = lib.connection();
    let mut azar = Azar(0x9E37_79B9_7F4A_7C15);
    let mut descartadas = Vec::new();
    conn.execute_batch("BEGIN").unwrap();
    let mut id = 1;
    let mut anterior = String::new();
    while id <= FOTOS {
        let r = azar.next();
        let base = azar.next();
        let rafaga = if r.is_multiple_of(8) {
            2 + (r >> 8) % 4
        } else {
            1
        };
        let primera = format!("h{id:08}");
        for k in 0..rafaga {
            if id > FOTOS {
                break;
            }
            let video = id % 37 == 0;
            // Una de cada 50, copia exacta de la anterior: comparte huella.
            let copia = id % 50 == 0 && !anterior.is_empty() && !video;
            let hash = if copia {
                anterior.clone()
            } else {
                format!("h{id:08}")
            };
            conn.execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                     taken_at, taken_local, content_hash, media_kind,
                                     width, height, trashed_at)
                 VALUES (?1, ?2, ?3, ?4, 0, ?4, ?4, ?5, ?6, 4000, 3000, ?7)",
                params![
                    id,
                    format!("Originales/{:03}/IMG_{id:05}.jpg", id / 1000),
                    1_000_000 + id,
                    AHORA - id * PASO,
                    hash,
                    if video { "video" } else { "foto" },
                    (id % 113 == 0).then_some(AHORA),
                ],
            )
            .unwrap();
            if !copia && !video {
                let bits = if k == 0 {
                    base
                } else {
                    let n = 1 + azar.next() % 6;
                    base ^ azar.bits(n)
                };
                let (dhash, plana, fallo) = if id % 211 == 0 {
                    (None, false, Some("no se pudo leer"))
                } else {
                    (Some(bits as i64), id % 97 == 0, None)
                };
                conn.execute(
                    "INSERT INTO perceptual_hashes (content_hash, dhash, flat, failed, computed_at)
                     VALUES (?1, ?2, ?3, ?4, 0)",
                    params![hash, dhash, plana, fallo],
                )
                .unwrap();
                if k == 1 && descartadas.len() < DESCARTADAS {
                    descartadas.push((primera.clone(), hash.clone()));
                }
                anterior = hash;
            }
            id += 1;
        }
    }
    for (a, b) in descartadas {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        conn.execute(
            "INSERT INTO similar_dismissed (hash_a, hash_b, dismissed_at) VALUES (?1, ?2, 0)",
            params![a, b],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
    (dir, lib)
}

#[test]
#[ignore]
fn parecidas_con_10_000_huellas() {
    let (_dir, lib) = biblioteca();
    let huellas: i64 = lib
        .connection()
        .query_row(
            "SELECT count(*) FROM perceptual_hashes WHERE dhash IS NOT NULL AND flat = 0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("{:<56} {huellas:>8}", "huellas que se comparan");

    let (estado, _) = medir("perceptual_status", || lib.perceptual_status().unwrap());
    println!(
        "{:<56} {:>8}",
        "  calculadas / planas / fallidas / total",
        format!(
            "{} / {} / {} / {}",
            estado.hashed, estado.flat, estado.failed, estado.total
        )
    );

    let (resumen, t_resumen) = medir("similar_summary (distancia 8)", || {
        lib.similar_summary(DEFAULT_MAX_DISTANCE).unwrap()
    });
    println!(
        "{:<56} {:>8}",
        "  grupos / fotos",
        format!("{} / {}", resumen.groups, resumen.photos)
    );
    let (pagina, t_pagina) = medir("similar_groups: 1.ª página de 50 (distancia 8)", || {
        lib.similar_groups(None, 50, DEFAULT_MAX_DISTANCE).unwrap()
    });
    assert_eq!(pagina.summary, resumen);
    assert_eq!(pagina.groups.len(), 50);

    // Todas las páginas: cada una vuelve a calcular los grupos.
    let ((paginas, grupos), _) = medir("similar_groups: todas las páginas de 50", || {
        let mut cursor = None;
        let (mut paginas, mut grupos) = (0, 0);
        loop {
            let p = lib
                .similar_groups(cursor.as_ref(), 50, DEFAULT_MAX_DISTANCE)
                .unwrap();
            paginas += 1;
            grupos += p.groups.len() as u64;
            match p.next {
                Some(c) => cursor = Some(c),
                None => break,
            }
        }
        (paginas, grupos)
    });
    println!("{:<56} {paginas:>8}", "  páginas");
    assert_eq!(grupos, resumen.groups);

    let (lejos, _) = medir("similar_groups: 1.ª página de 50 (distancia 16)", || {
        lib.similar_groups(None, 50, MAX_DISTANCE).unwrap()
    });
    println!(
        "{:<56} {:>8}",
        "  grupos / fotos",
        format!("{} / {}", lejos.summary.groups, lejos.summary.photos)
    );

    assert!(resumen.groups > 0);
    assert!(t_resumen < LIMITE, "resumen: {t_resumen:?}");
    assert!(t_pagina < LIMITE, "primera página: {t_pagina:?}");
}
