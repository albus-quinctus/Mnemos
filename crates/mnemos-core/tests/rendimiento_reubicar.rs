//! Medición de las fotos desaparecidas (decisión 012, spec 029) con 10 000
//! archivos pequeños de verdad en disco: reubicar al indexar y al comprobar,
//! listar las que faltan y olvidarlas.
//!
//! No corre con `cargo test` normal. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_reubicar -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mnemos_core::{Library, VerifyOptions};

const ARCHIVOS: usize = 10_000;
/// Fotos que se mueven a mano en cada prueba.
const MOVIDAS: usize = 1_000;
/// Fotos que se borran a mano para olvidarlas.
const BORRADAS: usize = 100;

/// PNG mínimo (solo cabecera) con contenido distinto para cada `i`.
fn png(i: usize) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend_from_slice(&13u32.to_be_bytes());
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&64u32.to_be_bytes());
    v.extend_from_slice(&48u32.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    v.extend_from_slice(format!("foto {i:05}").as_bytes());
    v
}

fn ruta(i: usize) -> String {
    format!("Originales/{:02}/IMG_{i:05}.png", i / 1000)
}

fn mover(raiz: &Path, de: &str, a: &str) {
    let a = raiz.join(a);
    fs::create_dir_all(a.parent().unwrap()).unwrap();
    fs::rename(raiz.join(de), a).unwrap();
}

fn ms(inicio: Instant) -> f64 {
    inicio.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore]
fn reubicar_y_olvidar_con_10_000_fotos() {
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path();
    let mut lib = Library::create(raiz).unwrap();
    for i in 0..ARCHIVOS {
        let path = raiz.join(ruta(i));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, png(i)).unwrap();
    }
    let inicio = Instant::now();
    assert_eq!(lib.index().unwrap().added as usize, ARCHIVOS);
    println!("indexar {ARCHIVOS} fotos nuevas: {:.0} ms", ms(inicio));

    let inicio = Instant::now();
    let r = lib.index().unwrap();
    assert_eq!(r.unchanged as usize, ARCHIVOS);
    println!("indexar sin cambios: {:.0} ms", ms(inicio));

    // Al indexar: 1 000 fotos movidas a mano a otra carpeta.
    for i in 0..MOVIDAS {
        mover(
            raiz,
            &ruta(i),
            &format!("Originales/movidas/IMG_{i:05}.png"),
        );
    }
    let inicio = Instant::now();
    let r = lib.index().unwrap();
    println!(
        "indexar con {MOVIDAS} movidas: {:.0} ms ({} reubicadas)",
        ms(inicio),
        r.relocated
    );
    assert_eq!((r.relocated as usize, r.added, r.missing), (MOVIDAS, 0, 0));
    assert_eq!(lib.info().unwrap().photos as usize, ARCHIVOS);

    // Al comprobar: otras 1 000 movidas, sin indexar.
    for i in MOVIDAS..2 * MOVIDAS {
        mover(raiz, &ruta(i), &format!("Originales/otra/IMG_{i:05}.png"));
    }
    let inicio = Instant::now();
    let r = lib
        .verify(
            VerifyOptions { restart: true },
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    println!(
        "comprobar con {MOVIDAS} movidas: {:.0} ms ({} reubicadas)",
        ms(inicio),
        r.relocated.len()
    );
    assert_eq!(r.relocated.len(), MOVIDAS);
    assert!(r.missing.is_empty() && r.extra.is_empty());

    // Olvidar: 100 borradas a mano.
    for i in 2 * MOVIDAS..2 * MOVIDAS + BORRADAS {
        fs::remove_file(raiz.join(ruta(i))).unwrap();
    }
    let inicio = Instant::now();
    let faltan = lib.missing_photos().unwrap();
    println!("listar las que faltan: {:.0} ms", ms(inicio));
    assert_eq!(faltan.len(), BORRADAS);
    let ids: Vec<i64> = faltan.iter().map(|m| m.id).collect();
    let inicio = Instant::now();
    let r = lib.forget_missing(&ids).unwrap();
    println!("olvidar {BORRADAS}: {:.0} ms", ms(inicio));
    assert_eq!(r.forgotten.len(), BORRADAS);
    assert_eq!(lib.info().unwrap().photos as usize, ARCHIVOS - BORRADAS);
}
