//! Prueba de rendimiento de las specs 002, 003 y 006 con una biblioteca sintética.
//!
//! No corre con `cargo test` normal porque tarda. Se lanza en modo release:
//!
//! ```text
//! cargo test --release -p mnemos-core --test rendimiento -- --ignored --nocapture
//! ```
//!
//! `MNEMOS_FOTOS` cambia el número de fotos (10 000 por defecto).

// Para que clippy trate también las funciones auxiliares como código de prueba.
#![cfg(test)]

use std::fs::{self, File};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use mnemos_core::thumbnails::default_workers;
use mnemos_core::{
    Library, Scope, SearchQuery, ThumbnailEvent, ThumbnailQueue, TimelineCursor, View,
};

const PAGINA: u32 = 500;
// Tres años hacia atrás desde el 26-10-2026.
const AHORA: u64 = 1_793_000_000;
const TRES_ANOS: u64 = 3 * 365 * 86_400;

/// Proporciones de cámara y de móvil, en horizontal y en vertical.
const TAMANOS: [(u32, u32); 5] = [(800, 600), (600, 800), (800, 533), (1024, 512), (450, 800)];

fn crear_fotos(carpeta: &Path, total: usize) {
    for i in 0..total {
        let (w, h) = TAMANOS[i % TAMANOS.len()];
        // Cada foto tiene un contenido distinto para que no haya duplicados.
        let (r, g, b) = (
            (i % 251) as u8,
            ((i / 251) % 251) as u8,
            (i * 7 % 256) as u8,
        );
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([
                r.wrapping_add((x / 8) as u8),
                g.wrapping_add((y / 8) as u8),
                b,
            ])
        });
        let ruta = carpeta.join(format!("{:03}/IMG_{i:05}.jpg", i / 1000));
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        img.save_with_format(&ruta, image::ImageFormat::Jpeg)
            .unwrap();
        let fecha = AHORA - (i as u64 * 7919) % TRES_ANOS;
        File::options()
            .write(true)
            .open(&ruta)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(fecha))
            .unwrap();
    }
}

fn medir<T>(nombre: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let inicio = Instant::now();
    let resultado = f();
    let tiempo = inicio.elapsed();
    println!("{nombre:<40} {tiempo:>10.2?}");
    (resultado, tiempo)
}

#[test]
#[ignore = "lenta: se lanza a mano en modo release"]
fn biblioteca_de_10000_fotos() {
    let total: usize = std::env::var("MNEMOS_FOTOS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(10_000);
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().join("Biblioteca");
    let mut lib = Library::create(&raiz).unwrap();

    println!("\n{total} fotos sintéticas");
    medir("crear las fotos (no cuenta)", || {
        crear_fotos(&raiz.join("Originales"), total)
    });

    let (informe, _) = medir("indexar", || lib.index().unwrap());
    assert_eq!(informe.added as usize, total);
    assert!(informe.errors.is_empty(), "{:?}", informe.errors);

    let (informe, _) = medir("volver a indexar sin cambios", || lib.index().unwrap());
    assert_eq!(informe.unchanged as usize, total);

    // Miniaturas con la misma cola y los mismos hilos que la aplicación.
    let ((), _) = medir(&format!("miniaturas ({} hilos)", default_workers()), || {
        let trabajos = lib.pending_thumbnails().unwrap();
        assert_eq!(trabajos.len(), total);
        let (tx, rx) = mpsc::channel();
        let cola = ThumbnailQueue::start(&raiz, default_workers(), move |evento| {
            let _ = tx.send(evento);
        })
        .unwrap();
        cola.push(trabajos);
        let mut hechas = 0;
        while hechas < total {
            match rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                ThumbnailEvent::Ready { photo_ids } => hechas += photo_ids.len(),
                ThumbnailEvent::Failed { message, .. } => panic!("miniatura fallida: {message}"),
                ThumbnailEvent::Stopped { message } => panic!("cola parada: {message}"),
            }
        }
    });
    assert!(lib.pending_thumbnails().unwrap().is_empty());

    let (meses, tiempo_meses) = medir("meses de la barra lateral", || {
        lib.timeline_months().unwrap()
    });
    assert_eq!(
        meses.iter().map(|m| m.photos as usize).sum::<usize>(),
        total
    );

    // Recorrer la cuadrícula entera, página a página, como al desplazarse.
    let mut peor = Duration::ZERO;
    let mut vistas = 0;
    let mut cursor = None;
    let ((), _) = medir(&format!("recorrer todo en páginas de {PAGINA}"), || {
        loop {
            let inicio = Instant::now();
            let pagina = lib.timeline_page(cursor, PAGINA).unwrap();
            peor = peor.max(inicio.elapsed());
            vistas += pagina.photos.len();
            match pagina.next {
                Some(siguiente) => cursor = Some(siguiente),
                None => break,
            }
        }
    });
    println!("{:<40} {peor:>10.2?}", "  página más lenta");
    assert_eq!(vistas, total);

    // Búsquedas: lo que tarda la interfaz en tener los meses y la primera
    // página de resultados.
    let mut peor_busqueda = Duration::ZERO;
    for texto in [
        "img",
        "originales",
        "img_05000",
        "005",
        "2025",
        "marzo",
        "26/10",
        "img 2024",
        "marzo 2025",
        "nada",
    ] {
        let query = SearchQuery::parse(texto);
        let ((meses, pagina), tiempo) = medir(&format!("buscar «{texto}»"), || {
            (
                lib.search_months(&query).unwrap(),
                lib.search_page(&query, None, PAGINA).unwrap(),
            )
        });
        let encontradas: u64 = meses.iter().map(|m| m.photos).sum();
        println!("{:<40} {encontradas:>10}", "  fotos encontradas");
        assert!(pagina.photos.len() as u64 <= encontradas);
        peor_busqueda = peor_busqueda.max(tiempo);
    }

    let (_, tiempo_detalles) = medir("detalles de una foto (visor)", || {
        lib.photo_details(total as i64 / 2).unwrap().unwrap()
    });

    // Spec 006: marcar y archivar la biblioteca entera de una vez.
    let todas: Vec<i64> = lib
        .connection()
        .prepare("SELECT id FROM photos")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let (_, tiempo_favoritos) = medir("añadir todas a Favoritos", || {
        lib.set_favorite(&todas, true).unwrap()
    });
    let (_, tiempo_archivar) = medir("archivar todas", || lib.set_archived(&todas, true).unwrap());
    // Con todas archivadas y en Favoritos, las vistas Archivo y Favoritos son
    // el peor caso: tienen que contar y ordenar la biblioteca entera.
    let mut peor_vista = Duration::ZERO;
    for vista in [View::Favorites, View::Archive] {
        let ((meses, pagina), tiempo) =
            medir(&format!("vista {vista:?}: meses y 1.ª página"), || {
                (
                    lib.view_months(vista).unwrap(),
                    lib.view_page(vista, None, PAGINA).unwrap(),
                )
            });
        assert_eq!(
            meses.iter().map(|m| m.photos as usize).sum::<usize>(),
            total
        );
        assert_eq!(pagina.photos.len(), PAGINA as usize);
        peor_vista = peor_vista.max(tiempo);
    }
    lib.set_archived(&todas, false).unwrap();

    // Papelera (spec 015): enviar y restaurar la biblioteca entera, y la vista
    // Papelera llena, que es su peor caso.
    let (_, tiempo_enviar) = medir("enviar todas a la Papelera", || {
        lib.send_to_trash(&todas).unwrap()
    });
    let ((meses, pagina), tiempo_vista_papelera) =
        medir("vista Papelera: meses y 1.ª página", || {
            (
                lib.view_months(View::Trash).unwrap(),
                lib.view_page(View::Trash, None, PAGINA).unwrap(),
            )
        });
    assert_eq!(
        meses.iter().map(|m| m.photos as usize).sum::<usize>(),
        total
    );
    assert_eq!(pagina.photos.len(), PAGINA as usize);
    let (_, tiempo_restaurar) = medir("restaurar todas", || {
        lib.restore_from_trash(&todas).unwrap()
    });
    let peor_vista = peor_vista.max(tiempo_vista_papelera);

    // Selección sin cargar páginas: Ctrl + A y un rango de punta a punta.
    let fotos = Scope::View(View::Photos);
    let (seleccion, tiempo_todo) = medir("seleccionar todo (Ctrl + A)", || {
        lib.select_all(fotos).unwrap()
    });
    assert_eq!(seleccion.len(), total);
    let primera = lib.timeline_page(None, 1).unwrap().photos[0].clone();
    let ultima = {
        let mut cursor = None;
        let mut ultima = None;
        loop {
            let pagina = lib.timeline_page(cursor, 1000).unwrap();
            ultima = pagina.photos.last().cloned().or(ultima);
            match pagina.next {
                Some(siguiente) => cursor = Some(siguiente),
                None => break,
            }
        }
        ultima.unwrap()
    };
    let extremo = |p: &mnemos_core::GridPhoto| TimelineCursor {
        date: p.date,
        id: p.id,
    };
    let (rango, tiempo_rango) = medir("seleccionar de la primera a la última", || {
        lib.select_range(fotos, extremo(&primera), extremo(&ultima))
            .unwrap()
    });
    assert_eq!(rango, seleccion);

    let miniaturas = raiz.join(".mnemos/miniaturas");
    let ocupado: u64 = walk_size(&miniaturas);
    println!(
        "{:<40} {:>10.1} MB",
        "espacio de las miniaturas",
        ocupado as f64 / 1_048_576.0
    );

    // Límites holgados: lo que importa es que no crezcan con la biblioteca.
    assert!(
        tiempo_meses < Duration::from_millis(200),
        "{tiempo_meses:?}"
    );
    assert!(peor < Duration::from_millis(100), "{peor:?}");
    assert!(
        peor_busqueda < Duration::from_millis(100),
        "{peor_busqueda:?}"
    );
    assert!(
        tiempo_detalles < Duration::from_millis(20),
        "{tiempo_detalles:?}"
    );
    assert!(
        tiempo_favoritos.max(tiempo_archivar) < Duration::from_secs(1),
        "{tiempo_favoritos:?} {tiempo_archivar:?}"
    );
    assert!(
        tiempo_enviar.max(tiempo_restaurar) < Duration::from_secs(1),
        "{tiempo_enviar:?} {tiempo_restaurar:?}"
    );
    assert!(peor_vista < Duration::from_millis(200), "{peor_vista:?}");
    assert!(
        tiempo_todo.max(tiempo_rango) < Duration::from_millis(200),
        "{tiempo_todo:?} {tiempo_rango:?}"
    );
}

fn walk_size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|entradas| {
            entradas
                .flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => walk_size(&e.path()),
                    _ => e.metadata().map(|m| m.len()).unwrap_or(0),
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Spec 010: resumen y primera página de duplicados. Las filas se insertan
/// directamente en la base de datos (una de cada diez repite huella), sin
/// generar imágenes: la consulta solo mira `photos` y si existe cada archivo.
#[test]
#[ignore = "lenta: se lanza a mano en modo release"]
fn duplicados_en_10000_fotos() {
    let total: i64 = std::env::var("MNEMOS_FOTOS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(10_000);
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::create(dir.path()).unwrap();
    {
        let conn = lib.connection();
        conn.execute_batch("BEGIN").unwrap();
        let mut stmt = conn
            .prepare(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, content_hash, imported_at)
                 VALUES (?1, 3000000, ?2, ?3, 0)",
            )
            .unwrap();
        for i in 0..total {
            let huella = if i % 10 == 0 { i / 10 * 10 + 1 } else { i };
            stmt.execute(rusqlite::params![
                format!("Originales/{:03}/IMG_{i:05}.jpg", i / 1000),
                AHORA as i64 - (i * 7919) % TRES_ANOS as i64,
                format!("{huella:064x}")
            ])
            .unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
    }

    println!("\n{total} fotos, duplicados");
    let (resumen, tiempo) = medir("resumen y primera página de 50", || {
        (
            lib.duplicate_summary().unwrap(),
            lib.duplicate_groups(None, 50).unwrap(),
        )
    });
    println!("{:<40} {:>10}", "  grupos", resumen.0.groups);
    assert_eq!(resumen.0.groups as i64, total / 10);
    assert_eq!(resumen.1.groups.len(), 50);

    let mut cursor = None;
    let mut grupos = 0;
    let ((), _) = medir("recorrer todos los grupos de 50 en 50", || {
        loop {
            let pagina = lib.duplicate_groups(cursor.as_ref(), 50).unwrap();
            grupos += pagina.groups.len();
            match pagina.next {
                Some(c) => cursor = Some(c),
                None => break,
            }
        }
    });
    assert_eq!(grupos as u64, resumen.0.groups);
    assert!(tiempo < Duration::from_millis(100), "{tiempo:?}");
}
