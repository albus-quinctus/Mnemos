//! Spec 006, tarea 14: favoritos, archivo, títulos de día y selección no
//! tocan los originales. Cada acción se comprueba contra la huella BLAKE3, el
//! tamaño y la fecha de modificación de todos los archivos de la biblioteca
//! fuera de `.mnemos/`.
//!
//! Spec 015, tarea 11: enviar a la Papelera y restaurar tampoco los tocan, y
//! eliminar para siempre borra solo los originales de las fotos de la
//! Papelera, nunca otro archivo.
//!
//! Spec 014, tarea 8: crear, renombrar, llenar, vaciar y eliminar álbumes
//! solo cambia la base de datos; los nombres nunca llegan al disco.
//!
//! Spec 019, tarea 12: importar, indexar, sacar la miniatura, exportar y
//! organizar vídeos tampoco tocan sus originales.
//!
//! Spec 021, tarea 8: Explorar, sus colecciones y los recuerdos solo leen la
//! base de datos.
//!
//! Spec 024, tarea 10: leer el XMP, valorar y filtrar tampoco tocan los
//! originales ni crean ningún `.xmp`.
//!
//! Spec 022, tarea 9: comprobar la biblioteca (completa, cancelada, retomada
//! y desde cero) solo lee: huella y fecha de todo, también de lo que sobra,
//! quedan iguales.
//!
//! Spec 022, tarea 14: las copias de la base (diaria y con retención), listar,
//! restaurar con la base sana o dañada y reabrir tampoco los tocan, y dentro
//! de `.mnemos/` solo cambian la base, `copias/` y `tmp/`.

#![cfg(test)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use std::sync::atomic::{AtomicBool, Ordering};

use mnemos_core::{
    BackupKind, Error, Library, Scope, SearchFilters, SearchQuery, TimelineCursor, VerifyOptions,
    View, list_backups, restore_backup,
};
use mnemos_imaging::recipe::Geometry;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");

type Estado = BTreeMap<PathBuf, (String, u64, SystemTime)>;

/// Huella, tamaño y fecha de modificación de cada archivo fuera de `.mnemos/`.
fn estado(raiz: &Path) -> Estado {
    let mut estado = Estado::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    while let Some(dir) = pendientes.pop() {
        for entrada in fs::read_dir(&dir).unwrap() {
            let entrada = entrada.unwrap();
            let ruta = entrada.path();
            if ruta.file_name().is_some_and(|n| n == ".mnemos") {
                continue;
            }
            if entrada.file_type().unwrap().is_dir() {
                pendientes.push(ruta);
                continue;
            }
            let datos = fs::metadata(&ruta).unwrap();
            let huella = blake3::hash(&fs::read(&ruta).unwrap()).to_hex().to_string();
            estado.insert(
                ruta.strip_prefix(raiz).unwrap().to_path_buf(),
                (huella, datos.len(), datos.modified().unwrap()),
            );
        }
    }
    estado
}

/// Biblioteca con las fotos de `tests/fixtures`, importadas como lo haría un
/// usuario. Devuelve también los ids en el orden de la línea de tiempo.
fn biblioteca() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    Library,
    Vec<(i64, i64)>,
) {
    let origen = tempfile::tempdir().unwrap();
    for entrada in fs::read_dir(FIXTURES).unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.extension().is_some_and(|e| e == "jpg") {
            fs::copy(&ruta, origen.path().join(ruta.file_name().unwrap())).unwrap();
        }
    }
    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    lib.import_from(origen.path()).unwrap();
    let fotos = lib
        .view_page(View::Photos, None, 100)
        .unwrap()
        .photos
        .iter()
        .map(|f| (f.id, f.date))
        .collect::<Vec<_>>();
    assert!(fotos.len() >= 2, "hacen falta al menos dos fotos de prueba");
    (origen, raiz, lib, fotos)
}

#[test]
fn ninguna_accion_toca_los_originales() {
    let (_origen, raiz, mut lib, fotos) = biblioteca();
    let ids: Vec<i64> = fotos.iter().map(|f| f.0).collect();
    let antes = estado(raiz.path());
    assert!(!antes.is_empty());

    // Con la biblioteca aún abierta: el disco ya tiene que estar igual.
    let comprobar = |accion: &str| {
        assert_eq!(
            estado(raiz.path()),
            antes,
            "«{accion}» ha cambiado un original"
        );
    };

    // Seleccionar.
    let cursor = |(id, date): (i64, i64)| TimelineCursor { date, id };
    let busqueda = SearchQuery::parse("fecha");
    lib.select_all(Scope::View(View::Photos)).unwrap();
    lib.select_all(Scope::Search(&busqueda)).unwrap();
    lib.select_range(
        Scope::View(View::Photos),
        cursor(fotos[0]),
        cursor(fotos[1]),
    )
    .unwrap();
    comprobar("seleccionar");

    // Favoritos, marcar y deshacer.
    let cambiadas = lib.set_favorite(&ids, true).unwrap();
    comprobar("marcar favoritas");
    lib.set_favorite(&cambiadas, false).unwrap();
    comprobar("deshacer favoritas");

    // Archivo, archivar y deshacer.
    let cambiadas = lib.set_archived(&ids, true).unwrap();
    assert!(
        lib.view_page(View::Photos, None, 100)
            .unwrap()
            .photos
            .is_empty()
    );
    comprobar("archivar");
    lib.set_archived(&cambiadas, false).unwrap();
    comprobar("desarchivar");

    // Títulos de día: guardar, cambiar y borrar.
    lib.set_day_title("2024-10-12", "Ruta del Cares").unwrap();
    lib.set_day_title("2024-10-12", "Ruta del Cares 🏔️")
        .unwrap();
    lib.set_day_title("2024-10-12", "").unwrap();
    comprobar("títulos de día");

    // Papelera: una foto editada, favorita y archivada vuelve igual.
    let giro = Geometry {
        rotate: 90,
        ..Geometry::default()
    };
    assert_eq!(lib.save_edit(ids[0], giro).unwrap(), 1);
    lib.set_favorite(&ids[..1], true).unwrap();
    lib.set_archived(&ids[..1], true).unwrap();
    lib.send_to_trash(&ids[..1]).unwrap();
    lib.restore_from_trash(&ids[..1]).unwrap();
    assert_eq!(lib.edit_summary(ids[0]).unwrap().current, Some(1));
    let archivada = lib.view_page(View::Archive, None, 100).unwrap().photos;
    assert!(archivada.iter().any(|f| f.id == ids[0] && f.favorite));
    lib.set_archived(&ids[..1], false).unwrap();
    lib.set_favorite(&ids[..1], false).unwrap();
    comprobar("restaurar una foto editada");

    // Papelera: enviar, ver y restaurar. Eliminar para siempre fotos que no
    // están en la Papelera, o vaciar sin nada caducado, no borra nada.
    let cambiadas = lib.send_to_trash(&ids).unwrap();
    assert_eq!(cambiadas.len(), ids.len());
    comprobar("enviar a la Papelera");
    lib.restore_from_trash(&cambiadas).unwrap();
    comprobar("restaurar");
    let informe = lib.delete_permanently(&ids, |_, _| {}).unwrap();
    assert!(informe.deleted.is_empty() && informe.failed.is_empty());
    let ahora = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    lib.empty_expired_trash(ahora, false, |_, _| {}).unwrap();
    comprobar("eliminar o vaciar fuera de la Papelera");

    // Álbumes: crear (con un nombre que sería mala carpeta), añadir, quitar,
    // renombrar y eliminar. Una foto archivada sigue en su álbum.
    let album = lib.create_album("Viaje / «Picos» 🏔️").unwrap();
    assert_eq!(lib.add_to_album(album, &ids).unwrap(), ids);
    comprobar("añadir a un álbum");
    lib.set_archived(&ids[..1], true).unwrap();
    let dentro = lib.view_page(View::Album(album), None, 100).unwrap().photos;
    assert_eq!(dentro.len(), ids.len());
    lib.set_archived(&ids[..1], false).unwrap();
    lib.remove_from_album(album, &ids[..1]).unwrap();
    comprobar("quitar de un álbum");
    lib.rename_album(album, "..").unwrap();
    comprobar("renombrar un álbum");
    lib.delete_album(album).unwrap();
    assert!(lib.albums().unwrap().is_empty());
    assert_eq!(
        lib.view_page(View::Photos, None, 100).unwrap().photos.len(),
        ids.len(),
        "eliminar un álbum no quita fotos de la biblioteca"
    );
    comprobar("eliminar un álbum");

    // Etiquetas (spec 016): crear (con operadores de FTS5 en el nombre),
    // poner, quitar, renombrar, unir y borrar. Solo cambia la base de datos;
    // borrar una etiqueta no quita fotos.
    let playa = lib.create_tag("Playa \"AND\" * / 🏖️").unwrap();
    let viaje = lib.create_tag("Viaje").unwrap();
    assert_eq!(lib.add_tag(&ids, playa.id).unwrap(), ids);
    lib.add_tag(&ids[..1], viaje.id).unwrap();
    comprobar("poner etiquetas");
    lib.set_archived(&ids[..1], true).unwrap();
    let dentro = lib
        .view_page(View::Tag(playa.id), None, 100)
        .unwrap()
        .photos;
    assert_eq!(dentro.len(), ids.len());
    lib.set_archived(&ids[..1], false).unwrap();
    lib.tag_usage(&ids).unwrap();
    lib.photo_tags(ids[0]).unwrap();
    lib.remove_tag(&ids[..1], playa.id).unwrap();
    comprobar("quitar una etiqueta");
    lib.rename_tag(playa.id, "..").unwrap();
    comprobar("renombrar una etiqueta");
    lib.merge_tags(viaje.id, playa.id).unwrap();
    comprobar("unir etiquetas");
    lib.delete_tag(playa.id).unwrap();
    assert!(lib.tags().unwrap().is_empty());
    assert_eq!(
        lib.view_page(View::Photos, None, 100).unwrap().photos.len(),
        ids.len(),
        "borrar una etiqueta no quita fotos de la biblioteca"
    );
    comprobar("borrar una etiqueta");

    // Ver las vistas.
    for vista in [View::Photos, View::Favorites, View::Archive, View::Trash] {
        lib.view_months(vista).unwrap();
        lib.view_page(vista, None, 100).unwrap();
    }
    comprobar("ver Fotos, Favoritos, Archivo y Papelera");

    // Al cerrar y volver a abrir, todo sigue igual.
    drop(lib);
    Library::open(raiz.path()).unwrap();
    comprobar("cerrar y abrir");
}

#[test]
fn eliminar_para_siempre_solo_borra_lo_de_la_papelera() {
    let (_origen, raiz, mut lib, fotos) = biblioteca();
    let ids: Vec<i64> = fotos.iter().map(|f| f.0).collect();
    let antes = estado(raiz.path());

    // Una foto a la Papelera; se pide eliminar todas.
    lib.send_to_trash(&ids[..1]).unwrap();
    let en_papelera = lib.trash_entries().unwrap();
    assert_eq!(en_papelera.len(), 1);
    let borrada = PathBuf::from(&en_papelera[0].rel_path);
    let informe = lib.delete_permanently(&ids, |_, _| {}).unwrap();
    assert_eq!(informe.deleted, vec![ids[0]]);
    assert!(informe.failed.is_empty());

    let mut esperado = antes.clone();
    assert!(esperado.remove(&borrada).is_some(), "no era un original");
    assert_eq!(estado(raiz.path()), esperado, "se ha borrado otro archivo");

    // Vaciado automático 31 días después: solo lo que está en la Papelera.
    lib.send_to_trash(&ids[1..2]).unwrap();
    let otra = PathBuf::from(&lib.trash_entries().unwrap()[0].rel_path);
    let dentro_de_31_dias = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + 31 * 24 * 3600;
    lib.empty_expired_trash(dentro_de_31_dias, true, |_, _| {})
        .unwrap();
    esperado.remove(&otra);
    assert_eq!(
        estado(raiz.path()),
        esperado,
        "el vaciado ha borrado otro archivo"
    );
    assert_eq!(
        lib.view_page(View::Photos, None, 100).unwrap().photos.len(),
        ids.len() - 2
    );
}

#[test]
fn los_videos_no_se_tocan() {
    let origen = tempfile::tempdir().unwrap();
    for nombre in ["video-girado.mp4", "video-camara.mov"] {
        fs::copy(Path::new(FIXTURES).join(nombre), origen.path().join(nombre)).unwrap();
    }
    let origen_antes = estado(origen.path());
    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert_eq!((informe.copied, informe.videos), (2, 2));
    assert_eq!(
        estado(origen.path()),
        origen_antes,
        "se ha tocado el origen"
    );

    let antes = estado(raiz.path());
    let ids: Vec<i64> = lib
        .view_page(View::Photos, None, 100)
        .unwrap()
        .photos
        .iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(ids.len(), 2);

    // Miniatura (la saca la interfaz), indexado y metadatos.
    let jpeg = {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(64, 36)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    };
    lib.save_video_thumbnail(ids[0], &jpeg).unwrap().unwrap();
    lib.index().unwrap();
    lib.photo_details(ids[0]).unwrap().unwrap();

    // Organizar.
    lib.set_favorite(&ids, true).unwrap();
    lib.set_archived(&ids, true).unwrap();
    let album = lib.create_album("Vídeos").unwrap();
    lib.add_to_album(album, &ids).unwrap();
    lib.send_to_trash(&ids).unwrap();
    lib.restore_from_trash(&ids).unwrap();

    // Exportar en tamaño original (el reducido se rechaza).
    let destino = tempfile::tempdir().unwrap();
    for &id in &ids {
        lib.export_photo(id, destino.path(), mnemos_core::ExportSize::Original)
            .unwrap();
        assert!(
            lib.export_photo(id, destino.path(), mnemos_core::ExportSize::Reduced)
                .is_err()
        );
    }

    assert_eq!(estado(raiz.path()), antes, "se ha tocado un original");
}

#[test]
fn explorar_no_toca_los_originales() {
    let (_origen, raiz, lib, fotos) = biblioteca();
    let antes = estado(raiz.path());
    let ahora = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;

    let explorar = lib.explore(ahora).unwrap();
    // Las fotos recién importadas salen, al menos, en «Añadidas recientemente».
    assert!(!explorar.collections.is_empty());

    // Cada colección y cada recuerdo se abren como una vista más.
    let mut vistas: Vec<View> = mnemos_core::Collection::ALL
        .into_iter()
        .map(View::Collection)
        .collect();
    vistas.extend(explorar.memories.iter().map(|m| View::Range {
        desde: m.desde,
        hasta: m.hasta,
    }));
    // Un rango que cubre todas las fotos de prueba.
    let fechas = fotos.iter().map(|f| f.1);
    vistas.push(View::Range {
        desde: fechas.clone().min().unwrap(),
        hasta: fechas.max().unwrap() + 1,
    });
    for vista in vistas {
        lib.view_months(vista).unwrap();
        lib.view_page(vista, None, 100).unwrap();
        lib.select_all(Scope::View(vista)).unwrap();
    }

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "Explorar ha cambiado un original"
    );
}

/// XMP con valoración, descripción y palabras clave.
fn paquete(rating: u8, descripcion: &str, claves: &[&str]) -> String {
    let items: String = claves
        .iter()
        .map(|k| format!("<rdf:li>{k}</rdf:li>"))
        .collect();
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description xmp:Rating="{rating}"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">{descripcion}</rdf:li></rdf:Alt></dc:description><dc:subject><rdf:Bag>{items}</rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

/// `base` con un segmento APP1 de XMP justo después de SOI.
fn jpeg_con_xmp(base: &[u8], paquete: &str) -> Vec<u8> {
    let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    seg.extend_from_slice(paquete.as_bytes());
    let mut out = base[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(((seg.len() + 2) as u16).to_be_bytes());
    out.extend(seg);
    out.extend_from_slice(&base[2..]);
    out
}

/// Rutas de todos los `.xmp` bajo `raiz`, sin mirar mayúsculas ni `.mnemos/`.
fn xmp_en(raiz: &Path) -> Vec<PathBuf> {
    let mut encontrados = Vec::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    while let Some(dir) = pendientes.pop() {
        for entrada in fs::read_dir(&dir).unwrap() {
            let ruta = entrada.unwrap().path();
            if ruta.file_name().is_some_and(|n| n == ".mnemos") {
                continue;
            }
            if ruta.is_dir() {
                pendientes.push(ruta);
            } else if ruta
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xmp"))
            {
                encontrados.push(ruta);
            }
        }
    }
    encontrados
}

#[test]
fn estrellas_y_filtros_no_tocan_los_originales() {
    let origen = tempfile::tempdir().unwrap();
    let base = fs::read(Path::new(FIXTURES).join("fecha-exif.jpg")).unwrap();
    let otra = fs::read(Path::new(FIXTURES).join("cmyk.jpg")).unwrap();
    // a.jpg: XMP incrustado y otro, lateral, que gana.
    fs::write(
        origen.path().join("a.jpg"),
        jpeg_con_xmp(&base, &paquete(2, "", &["Dentro"])),
    )
    .unwrap();
    fs::write(origen.path().join("a.jpg.xmp"), paquete(5, "", &["Fuera"])).unwrap();
    // b.jpg: otra imagen, con su `.xmp` de Lightroom.
    fs::write(origen.path().join("b.jpg"), &otra).unwrap();
    fs::write(origen.path().join("b.xmp"), paquete(3, "", &[])).unwrap();
    // c.jpg: sin XMP.
    fs::write(origen.path().join("c.jpg"), &base).unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert!(informe.errors.is_empty(), "{:?}", informe.errors);

    let fotos = lib.view_page(View::Photos, None, 100).unwrap().photos;
    let mut estrellas: Vec<u8> = fotos.iter().map(|f| f.rating).filter(|&r| r > 0).collect();
    estrellas.sort_unstable();
    assert_eq!(estrellas, [3, 5], "gana el `.xmp` junto al origen");
    let ids: Vec<i64> = fotos.iter().map(|f| f.id).collect();
    let opciones = lib.filter_options().unwrap();
    let fuera = opciones
        .tags
        .iter()
        .find(|t| t.name == "Fuera")
        .expect("la etiqueta del `.xmp` lateral")
        .id;

    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");
    assert!(xmp_en(raiz.path()).is_empty(), "se ha copiado un `.xmp`");

    let antes = estado(raiz.path());

    // Reindexar y leer lo que falte.
    lib.index().unwrap();
    lib.read_pending_metadata().unwrap();

    // Valorar, deshacer y quitar las estrellas.
    let previas = lib.set_rating(&ids, 4).unwrap();
    lib.restore_ratings(&previas).unwrap();
    lib.set_rating(&ids[..1], 0).unwrap();

    // Filtrar, con la cámara solo si hay alguna.
    let opciones = lib.filter_options().unwrap();
    let mut filtros = vec![
        SearchFilters {
            min_rating: Some(3),
            ..SearchFilters::default()
        },
        SearchFilters {
            tag: Some(fuera),
            ..SearchFilters::default()
        },
        SearchFilters {
            favorites: true,
            ..SearchFilters::default()
        },
    ];
    if let Some(camara) = opciones.cameras.first() {
        filtros.push(SearchFilters {
            camera: Some(camara.name.clone()),
            ..SearchFilters::default()
        });
    }
    for filtros in filtros {
        let consulta = SearchQuery {
            filters: filtros,
            ..SearchQuery::default()
        };
        lib.search_page(&consulta, None, 100).unwrap();
        lib.search_months(&consulta).unwrap();
        lib.select_all(Scope::Search(&consulta)).unwrap();
    }

    // Volver a importar el mismo origen.
    lib.import_from(origen.path()).unwrap();

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "estrellas o filtros han cambiado un original"
    );
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");
    assert!(xmp_en(raiz.path()).is_empty(), "se ha creado un `.xmp`");
}

#[test]
fn comprobar_la_biblioteca_no_toca_los_originales() {
    let (_origen, raiz, mut lib, _fotos) = biblioteca();
    // Un archivo añadido a mano, otro del sistema, y un original alterado y
    // otro borrado para que haya algo que contar.
    let originales = raiz.path().join("Originales");
    fs::write(originales.join("a-mano.jpg"), b"a mano").unwrap();
    fs::write(originales.join(".DS_Store"), b"sistema").unwrap();
    let jpgs: Vec<PathBuf> = estado(raiz.path())
        .into_keys()
        .filter(|p| p.starts_with("Originales") && p.extension().is_some_and(|e| e == "jpg"))
        .map(|p| raiz.path().join(p))
        .collect();
    assert!(jpgs.len() >= 2, "hacen falta al menos dos originales");
    fs::write(&jpgs[0], b"alterado").unwrap();
    fs::remove_file(&jpgs[1]).unwrap();
    let antes = estado(raiz.path());

    // Vuelta completa.
    let informe = lib
        .verify(VerifyOptions::default(), &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(informe.damaged.len(), 1);
    assert_eq!(informe.missing.len(), 1);
    assert_eq!(informe.extra.len(), 1);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "comprobar ha cambiado un original"
    );

    // Cancelada a la primera foto, retomada y vuelta a empezar.
    let cancelar = AtomicBool::new(false);
    let informe = lib
        .verify(VerifyOptions { restart: true }, &cancelar, |_| {
            cancelar.store(true, Ordering::Relaxed);
        })
        .unwrap();
    assert!(informe.cancelled);
    lib.verify(VerifyOptions::default(), &AtomicBool::new(false), |_| {})
        .unwrap();
    lib.verify(
        VerifyOptions { restart: true },
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "cancelar, retomar o empezar de nuevo ha cambiado un original"
    );
}

/// Huella de cada archivo de `.mnemos/` salvo la base (y sus archivos de
/// apoyo), `copias/` y `tmp/`, que son lo único que las copias pueden tocar.
fn estado_de_datos(raiz: &Path) -> BTreeMap<PathBuf, String> {
    let datos = raiz.join(".mnemos");
    let mut estado = BTreeMap::new();
    let mut pendientes = vec![datos.clone()];
    while let Some(dir) = pendientes.pop() {
        for entrada in fs::read_dir(&dir).unwrap() {
            let entrada = entrada.unwrap();
            let ruta = entrada.path();
            let relativa = ruta.strip_prefix(&datos).unwrap().to_path_buf();
            let nombre = relativa.to_string_lossy().into_owned();
            if nombre == "copias" || nombre == "tmp" || nombre.starts_with("mnemos.db") {
                continue;
            }
            if entrada.file_type().unwrap().is_dir() {
                pendientes.push(ruta);
            } else {
                let huella = blake3::hash(&fs::read(&ruta).unwrap()).to_hex().to_string();
                estado.insert(relativa, huella);
            }
        }
    }
    estado
}

#[test]
fn copias_y_restaurar_no_tocan_los_originales() {
    let (_origen, raiz, lib, fotos) = biblioteca();
    let antes = estado(raiz.path());
    let datos_antes = estado_de_datos(raiz.path());
    let copias = raiz.path().join(".mnemos/copias");

    // Copia diaria: la primera del día se hace, la segunda no.
    let diaria = lib.daily_backup().unwrap().expect("copia de hoy");
    assert!(lib.daily_backup().unwrap().is_none());

    // Retención: con 8 diarias viejas y 4 de «antes de restaurar» ya
    // guardadas, las copias nuevas dejan 7 y 3. Un archivo ajeno de
    // `copias/` no se toca.
    fs::create_dir_all(&copias).unwrap();
    for dia in 1..=8 {
        fs::copy(&diaria, copias.join(format!("mnemos-2020-01-0{dia}.db"))).unwrap();
    }
    for hora in 1..=4 {
        fs::copy(
            &diaria,
            copias.join(format!(
                "mnemos-2020-02-01-10000{hora}-antes-de-restaurar.db"
            )),
        )
        .unwrap();
    }
    fs::write(copias.join("notas.txt"), b"ajeno").unwrap();
    fs::remove_file(&diaria).unwrap();
    assert!(lib.daily_backup().unwrap().is_some());
    let contar = |tipo: fn(&BackupKind) -> bool| {
        list_backups(raiz.path())
            .unwrap()
            .iter()
            .filter(|b| tipo(&b.kind))
            .count()
    };
    let diarias = |k: &BackupKind| matches!(k, BackupKind::Daily);
    let de_restaurar = |k: &BackupKind| matches!(k, BackupKind::BeforeRestore);
    assert_eq!(contar(diarias), 7);
    assert!(!copias.join("mnemos-2020-01-01.db").exists());
    assert!(!copias.join("mnemos-2020-01-02.db").exists());
    assert!(copias.join("mnemos-2020-01-03.db").exists());
    assert_eq!(fs::read(copias.join("notas.txt")).unwrap(), b"ajeno");

    // Restaurar con la base sana: guarda otra copia de «antes de restaurar»
    // y la retención las deja en 3.
    let informe = restore_backup(raiz.path(), "mnemos-2020-01-03.db").unwrap();
    assert!(informe.safety.is_some_and(|s| s.starts_with(&copias)));
    assert_eq!(contar(de_restaurar), 3);
    assert_eq!(contar(diarias), 7);

    // La base dañada a propósito: no abre, y restaurar la guarda aparte.
    drop(lib);
    let base = raiz.path().join(".mnemos/mnemos.db");
    fs::write(&base, b"basura de base").unwrap();
    assert!(matches!(
        Library::open(raiz.path()),
        Err(Error::DatabaseDamaged(_))
    ));
    let informe = restore_backup(raiz.path(), "mnemos-2020-01-04.db").unwrap();
    let guardada = informe.safety.unwrap();
    assert_eq!(fs::read(&guardada).unwrap(), b"basura de base");
    assert!(guardada.starts_with(&copias));

    // Reabrir aplica las migraciones y deja la biblioteca como estaba.
    let lib = Library::open(raiz.path()).unwrap();
    assert_eq!(
        lib.view_page(View::Photos, None, 100).unwrap().photos.len(),
        fotos.len()
    );
    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "copiar o restaurar ha cambiado un original"
    );
    assert_eq!(
        estado_de_datos(raiz.path()),
        datos_antes,
        "ha cambiado algo de `.mnemos/` fuera de la base, `copias/` y `tmp/`"
    );
}
