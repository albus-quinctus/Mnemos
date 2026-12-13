//! Medición del relleno único de la fecha, la cámara y las coordenadas de las
//! fotos indexadas con un EXIF dañado (decisión 010), con 10 000 fotos.
//!
//! Las fotos son filas de la base como las dejó el lector estricto (metadatos
//! leídos, orientación 1, sin cámara) y un archivo pequeño de verdad en una
//! carpeta temporal. Una de cada 20 es un JPEG con un EXIF dañado que trae
//! orientación 6, fecha, cámara y GPS, sin fecha en la base (las que se
//! rellenan); otra de cada 20, una copia de `tests/fixtures/fecha-exif.jpg`
//! con su fecha ya en la base; el resto, copias de `foto de año 🌅.jpg` (sin
//! EXIF) sin fecha. Todas se leen: les falta la cámara. Los archivos se acaban
//! de escribir y están en la caché del sistema: la medida no cuenta la
//! lectura del disco.
//!
//! Se mide el relleno solo (la orientación ya releída) y las dos partes a la
//! vez, que leen cada archivo una sola vez. No corre con `cargo test` normal.
//! Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento_fecha_camara -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fs;
use std::time::{Duration, Instant};

use mnemos_core::Library;
use mnemos_core::exif_reread::ORIENTATION_REREAD_KEY;
use rusqlite::params;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");
const FOTOS: i64 = 10_000;
/// Una foto de cada `CADA` tiene el EXIF dañado; otra, EXIF con fecha.
const CADA: i64 = 20;
const LIMITE: Duration = Duration::from_secs(5);

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let r = f();
    let t = inicio.elapsed();
    println!("{nombre:<56} {:>8.1} ms", t.as_secs_f64() * 1000.0);
    (r, t)
}

/// Entrada de un IFD: etiqueta, tipo TIFF, número de valores y bytes.
type Entrada = (u16, u16, u32, Vec<u8>);

fn ascii(tag: u16, texto: &str) -> Entrada {
    let mut b = texto.as_bytes().to_vec();
    b.push(0);
    (tag, 2, b.len() as u32, b)
}

fn racionales(tag: u16, valores: &[(u32, u32)]) -> Entrada {
    let b = valores
        .iter()
        .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
        .collect();
    (tag, 5, valores.len() as u32, b)
}

/// JPEG sin EXIF de `foto de año 🌅.jpg` con un EXIF dañado delante: trae
/// orientación 6, marca y modelo, fecha y GPS, pero la entrada `Software`
/// apunta fuera del bloque y el lector estricto lo descarta entero.
fn jpeg_danado(base: &[u8]) -> Vec<u8> {
    let puntero = |tag| (tag, 4, 1, vec![0; 4]);
    let mut ifds = [
        vec![
            ascii(0x010F, "Canon"),
            ascii(0x0110, "Canon EOS 80D"),
            (0x0112, 3, 1, 6u16.to_le_bytes().to_vec()),
            (0x0131, 2, 1000, 0xFFFF_FF00u32.to_le_bytes().to_vec()),
            puntero(0x8769),
            puntero(0x8825),
        ],
        vec![ascii(0x9003, "2019:05:12 14:30:05")],
        vec![
            ascii(0x0001, "N"),
            racionales(0x0002, &[(43, 1), (21, 1), (4104, 100)]),
            ascii(0x0003, "W"),
            racionales(0x0004, &[(5, 1), (50, 1), (5784, 100)]),
        ],
    ];
    let medida = |ifd: &[Entrada]| {
        6 + ifd
            .iter()
            .map(|e| 12 + if e.3.len() > 4 { e.3.len() } else { 0 })
            .sum::<usize>()
    };
    let exif_en = 8 + medida(&ifds[0]);
    let gps_en = exif_en + medida(&ifds[1]);
    ifds[0][4].3 = (exif_en as u32).to_le_bytes().to_vec();
    ifds[0][5].3 = (gps_en as u32).to_le_bytes().to_vec();
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    for ifd in ifds {
        let mut datos_en = tiff.len() + 6 + 12 * ifd.len();
        let mut datos = Vec::new();
        tiff.extend_from_slice(&(ifd.len() as u16).to_le_bytes());
        for (tag, tipo, n, mut bytes) in ifd {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&tipo.to_le_bytes());
            tiff.extend_from_slice(&n.to_le_bytes());
            if bytes.len() <= 4 {
                bytes.resize(4, 0);
                tiff.extend_from_slice(&bytes);
            } else {
                tiff.extend_from_slice(&(datos_en as u32).to_le_bytes());
                datos_en += bytes.len();
                datos.extend_from_slice(&bytes);
            }
        }
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(&datos);
    }
    let mut v = base[..2].to_vec();
    v.extend_from_slice(&[0xFF, 0xE1]);
    v.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
    v.extend_from_slice(b"Exif\0\0");
    v.extend_from_slice(&tiff);
    v.extend_from_slice(&base[2..]);
    v
}

/// Biblioteca de 10 000 fotos como las dejó el lector estricto. Con
/// `orientacion_hecha`, la relectura de la orientación ya se hizo.
fn biblioteca(orientacion_hecha: bool) -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    let sin_exif = fs::read(format!("{FIXTURES}/foto de año 🌅.jpg")).unwrap();
    let con_fecha = fs::read(format!("{FIXTURES}/fecha-exif.jpg")).unwrap();
    let danado = jpeg_danado(&sin_exif);
    let conn = lib.connection();
    conn.execute_batch("BEGIN").unwrap();
    for i in 1..=FOTOS {
        let carpeta = format!("Originales/{:03}", i / 200);
        fs::create_dir_all(dir.path().join(&carpeta)).unwrap();
        let rel = format!("{carpeta}/IMG_{i:05}.JPG");
        let (bytes, fecha) = match i % CADA {
            0 => (&danado, None),
            1 => (&con_fecha, Some(1_557_671_405)),
            _ => (&sin_exif, None),
        };
        fs::write(dir.path().join(&rel), bytes).unwrap();
        conn.execute(
            "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at,
                                 content_hash, width, height, orientation, media_kind,
                                 taken_at, taken_source, metadata_at)
             VALUES (?1, ?2, ?3, 0, 0, ?4, 16, 16, 1, 'foto',
                     ?5, CASE WHEN ?5 IS NULL THEN 'ninguna' ELSE 'exif' END, 0)",
            params![i, rel, bytes.len() as i64, format!("{i:064x}"), fecha],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
            params![i, rel],
        )
        .unwrap();
    }
    // Las fotos nuevas entran en la cola de lugares: aquí ya se procesaron.
    conn.execute("DELETE FROM photo_jobs", []).unwrap();
    if orientacion_hecha {
        conn.execute(
            "INSERT INTO library_meta (key, value) VALUES (?1, '1')",
            [ORIENTATION_REREAD_KEY],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
    (dir, lib)
}

fn contar(lib: &Library, sql: &str) -> i64 {
    lib.connection().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
#[ignore]
fn rellenar_fecha_y_camara_de_10_000_fotos() {
    let danadas = FOTOS / CADA;

    let (_dir, mut lib) = biblioteca(true);
    let (informe, t) = medir("reread_damaged_exif: solo el relleno (10 000)", || {
        lib.reread_damaged_exif().unwrap()
    });
    println!(
        "{:<56} {:>8}",
        "  examinadas / con fecha / con cámara / con GPS",
        format!(
            "{} / {} / {} / {}",
            informe.examined, informe.dated, informe.cameras, informe.located
        )
    );
    assert_eq!(informe.examined as i64, FOTOS);
    assert_eq!(informe.corrected, 0);
    for n in [informe.dated, informe.cameras, informe.located] {
        assert_eq!(n as i64, danadas);
    }
    assert_eq!(
        contar(
            &lib,
            "SELECT count(*) FROM photos WHERE taken_source = 'exif'"
        ),
        2 * danadas
    );
    assert_eq!(
        contar(
            &lib,
            "SELECT count(*) FROM photos WHERE camera = 'Canon EOS 80D'"
        ),
        danadas
    );
    assert_eq!(contar(&lib, "SELECT count(*) FROM photo_jobs"), danadas);
    let (otra, t_otra) = medir("reread_damaged_exif otra vez (ya hecha)", || {
        lib.reread_damaged_exif().unwrap()
    });
    assert!(otra.already_done);

    // Las dos partes a la vez: cada archivo se abre una sola vez.
    let (_dir2, mut lib2) = biblioteca(false);
    let (ambas, t_ambas) = medir(
        "reread_damaged_exif: orientación y relleno (10 000)",
        || lib2.reread_damaged_exif().unwrap(),
    );
    assert_eq!(ambas.examined as i64, FOTOS);
    assert_eq!(ambas.corrected as i64, danadas);
    assert_eq!(ambas.dated as i64, danadas);
    assert_eq!(ambas.updated as i64, danadas);

    assert!(t < LIMITE, "el relleno tarda {t:?}");
    assert!(t_ambas < LIMITE, "la pasada entera tarda {t_ambas:?}");
    assert!(t_otra < Duration::from_millis(10), "{t_otra:?}");
}
