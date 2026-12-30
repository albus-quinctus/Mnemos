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
//!
//! Spec 023, tarea 12: la agrupación automática, apilar, desapilar, cambiar la
//! portada, «Guardar como copia», las acciones sobre pilas (con alcance de
//! pila y de foto), deshacer y exportar no tocan los originales, y ningún
//! archivo cambia de sitio ni de nombre.
//!
//! Spec 026, tarea 11: procesar la cola de lugares (coordenadas del EXIF y
//! del vídeo, ciudad más cercana) y consultar lugares, Explorar, la vista del
//! lugar y la búsqueda solo cambia la base de datos: ningún original cambia y
//! no aparece ningún archivo nuevo, ni en `Originales/` ni junto a ellos.
//!
//! Spec 027, tarea 9: calcular las huellas perceptuales (también cancelado y
//! retomado, y de una foto editada sin miniatura del original), buscar
//! parecidas y «No son parecidas» con su deshacer no tocan los originales, y
//! dentro de `.mnemos/` solo cambian la base, `copias/` y `tmp/`.
//!
//! Spec 028, tarea 12: importar (con su anotación en `imports` y
//! `source_folders`), los árboles de carpetas, las vistas de carpeta, la
//! colección «Archivos grandes», el pase de diapositivas y los detalles con
//! la carpeta de origen no tocan los originales ni la carpeta de origen, y
//! ningún archivo cambia de sitio ni de nombre.
//!
//! Spec 025, tarea 10: detectar el clip incrustado y emparejar Live Photos al
//! importar, indexar y abrir, separar y deshacer, archivar, tirar y restaurar
//! (el vídeo va con su foto) y exportar con el movimiento no tocan los
//! originales, y ningún archivo aparece, cambia de sitio ni de nombre.
//!
//! Spec 029 (decisión 012): reubicar al indexar y al comprobar una foto movida
//! a mano, listar las desaparecidas y «Olvidar» (negado con el archivo
//! presente) solo cambian filas: ningún original cambia y en `.mnemos/` la
//! receta y las miniaturas siguen igual.
//!
//! Spec 031, tarea 10: preparar la copia de visionado (bien, cancelada y
//! fallida), sacar la miniatura con ffmpeg, contar y borrar las copias y
//! eliminar para siempre (que borra también la copia) no tocan el original, y
//! todo lo que se escribe queda dentro de `.mnemos/`.
//!
//! Decisión 010: la relectura única del EXIF (orientación, fecha, cámara y
//! coordenadas) de las fotos ya indexadas solo lee los originales.

#![cfg(test)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use mnemos_core::export_many::export_many;
use mnemos_core::{
    Alcance, BackupKind, Collection, Error, ExportSize, FolderKind, FolderNode, JobStep, JobStop,
    LARGE_FILE_BYTES, Library, Scope, SearchFilters, SearchQuery, TimelineCursor, VerifyOptions,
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
        lib.export_photo(id, destino.path(), mnemos_core::ExportSize::Original, false)
            .unwrap();
        assert!(
            lib.export_photo(id, destino.path(), mnemos_core::ExportSize::Reduced, false)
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

/// XMP con descripción y palabras clave.
fn paquete(descripcion: &str, claves: &[&str]) -> String {
    let items: String = claves
        .iter()
        .map(|k| format!("<rdf:li>{k}</rdf:li>"))
        .collect();
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description><dc:description><rdf:Alt><rdf:li xml:lang="x-default">{descripcion}</rdf:li></rdf:Alt></dc:description><dc:subject><rdf:Bag>{items}</rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#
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
fn metadatos_y_filtros_no_tocan_los_originales() {
    let origen = tempfile::tempdir().unwrap();
    let base = fs::read(Path::new(FIXTURES).join("fecha-exif.jpg")).unwrap();
    let otra = fs::read(Path::new(FIXTURES).join("cmyk.jpg")).unwrap();
    // a.jpg: XMP incrustado y otro, lateral, que gana.
    fs::write(
        origen.path().join("a.jpg"),
        jpeg_con_xmp(&base, &paquete("", &["Dentro"])),
    )
    .unwrap();
    fs::write(origen.path().join("a.jpg.xmp"), paquete("", &["Fuera"])).unwrap();
    // b.jpg: otra imagen, con su `.xmp` de Lightroom.
    fs::write(origen.path().join("b.jpg"), &otra).unwrap();
    fs::write(origen.path().join("b.xmp"), paquete("", &[])).unwrap();
    // c.jpg: sin XMP.
    fs::write(origen.path().join("c.jpg"), &base).unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert!(informe.errors.is_empty(), "{:?}", informe.errors);

    let fotos = lib.view_page(View::Photos, None, 100).unwrap().photos;
    assert_eq!(fotos.len(), 3);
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

    // Filtrar, con la cámara solo si hay alguna.
    let opciones = lib.filter_options().unwrap();
    let mut filtros = vec![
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
        "los metadatos o los filtros han cambiado un original"
    );
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");
    assert!(xmp_en(raiz.path()).is_empty(), "se ha creado un `.xmp`");
}

fn id_de(lib: &Library, nombre: &str) -> i64 {
    lib.connection()
        .query_row(
            "SELECT id FROM photos WHERE rel_path LIKE ?1",
            [format!("%/{nombre}")],
            |r| r.get(0),
        )
        .unwrap()
}

fn pila_de(lib: &Library, foto: i64) -> Option<i64> {
    lib.connection()
        .query_row("SELECT stack_id FROM photos WHERE id = ?1", [foto], |r| {
            r.get(0)
        })
        .unwrap()
}

/// Rutas relativas de todas las fotos, ordenadas.
fn rutas(lib: &Library) -> Vec<String> {
    let mut stmt = lib
        .connection()
        .prepare("SELECT rel_path FROM photos ORDER BY rel_path")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Cuenta las invariantes de las pilas que no se cumplen (tiene que dar 0).
fn invariantes_rotas(lib: &Library) -> i64 {
    let consultas = [
        // `stack_hidden` justo en las apiladas que no son la portada.
        "SELECT count(*) FROM photos p LEFT JOIN stacks s ON s.id = p.stack_id
         WHERE p.stack_hidden <> (p.stack_id IS NOT NULL AND p.id <> s.cover_id)",
        // Al menos 2 fotos y la portada dentro de la pila.
        "SELECT count(*) FROM stacks s
         WHERE (SELECT count(*) FROM photos WHERE stack_id = s.id) < 2
            OR NOT EXISTS (SELECT 1 FROM photos WHERE stack_id = s.id AND id = s.cover_id)",
        // Todas las fotos de una pila en el mismo sitio.
        "SELECT count(*) FROM (SELECT stack_id FROM photos WHERE stack_id IS NOT NULL
         GROUP BY stack_id
         HAVING count(DISTINCT archived_at IS NOT NULL) > 1
             OR count(DISTINCT trashed_at IS NOT NULL) > 1)",
    ];
    consultas
        .iter()
        .map(|sql| {
            lib.connection()
                .query_row(sql, [], |r| r.get::<_, i64>(0))
                .unwrap()
        })
        .sum()
}

#[test]
fn las_pilas_no_tocan_los_originales() {
    // Un RAW y un JPEG con el mismo nombre (se agrupan solos) y otras dos
    // fotos sueltas. Los contenidos difieren para que la importación no las
    // tome por repetidas.
    let origen = tempfile::tempdir().unwrap();
    let base = fs::read(Path::new(FIXTURES).join("fecha-exif.jpg")).unwrap();
    let otra = fs::read(Path::new(FIXTURES).join("cmyk.jpg")).unwrap();
    let con_cola = |datos: &[u8], cola: &[u8]| [datos, cola].concat();
    fs::write(origen.path().join("IMG_0001.jpg"), &base).unwrap();
    fs::write(origen.path().join("IMG_0001.dng"), con_cola(&base, b"RAW")).unwrap();
    fs::write(origen.path().join("IMG_0002.jpg"), &otra).unwrap();
    fs::write(origen.path().join("IMG_0003.jpg"), con_cola(&otra, b"\0\0")).unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert_eq!(informe.copied, 4, "{:?}", informe.errors);
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");

    let antes = estado(raiz.path());
    let rutas_antes = rutas(&lib);
    assert_eq!(antes.len(), 4);

    let comprobar = |lib: &Library, accion: &str| {
        assert_eq!(
            estado(raiz.path()),
            antes,
            "«{accion}» ha cambiado un original"
        );
        assert_eq!(rutas(lib), rutas_antes, "«{accion}» ha movido un archivo");
        assert_eq!(invariantes_rotas(lib), 0, "«{accion}» rompe una invariante");
    };

    // Agrupación automática: el RAW y el JPEG forman una pila con el JPEG de
    // portada. Repetirla o reindexar no cambia nada.
    lib.auto_stack_pending().unwrap();
    lib.index().unwrap();
    lib.auto_stack_pending().unwrap();
    let jpg = id_de(&lib, "IMG_0001.jpg");
    let raw = id_de(&lib, "IMG_0001.dng");
    let dos = id_de(&lib, "IMG_0002.jpg");
    let tres = id_de(&lib, "IMG_0003.jpg");
    let automatica = pila_de(&lib, jpg).expect("RAW y JPEG se agrupan solos");
    assert_eq!(pila_de(&lib, raw), Some(automatica));
    assert_eq!(pila_de(&lib, dos), None);
    assert_eq!(lib.stack_members(automatica).unwrap()[0], jpg);
    comprobar(&lib, "agrupar automáticamente");

    // Apilar a mano (se funde con la pila automática), cambiar la portada,
    // desapilar y deshacer.
    let apilar = lib.stack_photos(&[jpg, dos, tres]).unwrap();
    let pila = pila_de(&lib, dos).unwrap();
    assert_eq!(lib.stack_members(pila).unwrap().len(), 4);
    comprobar(&lib, "apilar");
    lib.set_stack_cover(raw).unwrap();
    lib.set_stack_cover(dos).unwrap();
    comprobar(&lib, "cambiar la portada");
    let desapilar = lib.unstack(&[pila]).unwrap();
    assert!(
        [jpg, raw, dos, tres]
            .iter()
            .all(|&f| pila_de(&lib, f).is_none())
    );
    comprobar(&lib, "desapilar");
    lib.restore_stacks(&desapilar).unwrap();
    assert_eq!(pila_de(&lib, raw), Some(pila));
    comprobar(&lib, "deshacer desapilar");
    lib.restore_stacks(&apilar).unwrap();
    comprobar(&lib, "deshacer apilar");
    lib.stack_photos(&[jpg, raw, dos, tres]).unwrap();
    lib.set_stack_cover(jpg).unwrap();
    comprobar(&lib, "volver a apilar");

    // «Guardar como copia»: apila la copia con su original. Es el único
    // archivo nuevo; los originales siguen igual.
    let giro = Geometry {
        rotate: 90,
        ..Geometry::default()
    };
    let copia = lib.save_edit_as_copy(jpg, &giro).unwrap();
    assert_eq!(pila_de(&lib, copia), Some(pila_de(&lib, jpg).unwrap()));
    assert_eq!(
        lib.stack_members(pila_de(&lib, jpg).unwrap()).unwrap()[0],
        copia
    );
    let rutas_con_copia = rutas(&lib);
    assert_eq!(rutas_con_copia.len(), rutas_antes.len() + 1);
    let ruta_copia = rutas_con_copia
        .iter()
        .find(|r| !rutas_antes.contains(r))
        .map(PathBuf::from)
        .unwrap();
    let mut con_copia = estado(raiz.path());
    assert!(
        con_copia.remove(&ruta_copia).is_some(),
        "la copia no está en el disco"
    );
    assert_eq!(
        con_copia, antes,
        "un original ha cambiado al guardar la copia"
    );
    let con_copia = estado(raiz.path());
    assert_eq!(invariantes_rotas(&lib), 0);

    let comprobar = |lib: &Library, accion: &str| {
        assert_eq!(
            estado(raiz.path()),
            con_copia,
            "«{accion}» ha cambiado un original"
        );
        assert_eq!(
            rutas(lib),
            rutas_con_copia,
            "«{accion}» ha movido un archivo"
        );
        assert_eq!(invariantes_rotas(lib), 0, "«{accion}» rompe una invariante");
    };
    let pila = pila_de(&lib, jpg).unwrap();
    assert_eq!(lib.stack_members(pila).unwrap().len(), 5);

    // Favorita, con la pila entera y con una sola foto.
    assert_eq!(
        lib.set_favorite_in(&[jpg], true, Alcance::Pila)
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        lib.set_favorite_in(&[jpg], false, Alcance::Pila)
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        lib.set_favorite_in(&[raw], true, Alcance::Foto).unwrap(),
        [raw]
    );
    lib.set_favorite_in(&[raw], false, Alcance::Foto).unwrap();
    comprobar(&lib, "favoritas");

    // Álbum.
    let album = lib.create_album("Pilas / «prueba»").unwrap();
    assert_eq!(
        lib.add_to_album_in(album, &[jpg], Alcance::Pila)
            .unwrap()
            .len(),
        5
    );
    lib.remove_from_album_in(album, &[jpg], Alcance::Pila)
        .unwrap();
    lib.add_to_album_in(album, &[raw], Alcance::Foto).unwrap();
    lib.remove_from_album_in(album, &[raw], Alcance::Foto)
        .unwrap();
    comprobar(&lib, "álbumes");

    // Etiqueta.
    let etiqueta = lib.create_tag("Ráfaga").unwrap();
    assert_eq!(
        lib.add_tag_in(&[jpg], etiqueta.id, Alcance::Pila)
            .unwrap()
            .len(),
        5
    );
    lib.tag_usage_in(&[jpg], Alcance::Pila).unwrap();
    lib.remove_tag_in(&[jpg], etiqueta.id, Alcance::Pila)
        .unwrap();
    lib.add_tag_in(&[raw], etiqueta.id, Alcance::Foto).unwrap();
    lib.tag_usage_in(&[raw], Alcance::Foto).unwrap();
    lib.remove_tag_in(&[raw], etiqueta.id, Alcance::Foto)
        .unwrap();
    comprobar(&lib, "etiquetas");

    // Archivar y desarchivar: una foto sale de la pila y deshacer la devuelve.
    let archivada = lib.set_archived_in(&[raw], true, Alcance::Foto).unwrap();
    assert_eq!(pila_de(&lib, raw), None);
    comprobar(&lib, "archivar una foto de la pila");
    lib.deshacer_movidas(&archivada).unwrap();
    assert_eq!(pila_de(&lib, raw), Some(pila));
    comprobar(&lib, "deshacer archivar");
    let archivada = lib.set_archived_in(&[jpg], true, Alcance::Pila).unwrap();
    assert_eq!(archivada.changed.len(), 5);
    comprobar(&lib, "archivar la pila");
    lib.set_archived_in(&[jpg], false, Alcance::Pila).unwrap();
    comprobar(&lib, "desarchivar la pila");
    let sola = lib.set_archived_in(&[tres], true, Alcance::Foto).unwrap();
    lib.set_archived_in(&[tres], false, Alcance::Foto).unwrap();
    lib.deshacer_movidas(&sola).unwrap();
    lib.set_archived_in(&[tres], false, Alcance::Foto).unwrap();
    comprobar(&lib, "archivar y desarchivar una foto suelta");

    // Papelera: una foto, deshacer; la pila entera y restaurarla.
    let tirada = lib.send_to_trash_in(&[dos], Alcance::Foto).unwrap();
    assert_eq!(pila_de(&lib, dos), None);
    comprobar(&lib, "tirar una foto de la pila");
    lib.deshacer_movidas(&tirada).unwrap();
    assert_eq!(pila_de(&lib, dos), Some(pila));
    comprobar(&lib, "deshacer tirar");
    let tirada = lib.send_to_trash_in(&[jpg], Alcance::Pila).unwrap();
    assert_eq!(tirada.changed.len(), 5);
    comprobar(&lib, "tirar la pila");
    lib.restore_from_trash_in(&[jpg], Alcance::Pila).unwrap();
    assert_eq!(pila_de(&lib, raw), Some(pila));
    comprobar(&lib, "restaurar la pila");
    lib.send_to_trash_in(&[tres], Alcance::Foto).unwrap();
    lib.restore_from_trash_in(&[tres], Alcance::Foto).unwrap();
    comprobar(&lib, "tirar y restaurar una foto");

    // Exportar la pila y una sola foto a una carpeta fuera de la biblioteca.
    let destino = tempfile::tempdir().unwrap();
    let nada = AtomicBool::new(false);
    for (ids, alcance, esperadas) in [(&[jpg], Alcance::Pila, 4), (&[raw], Alcance::Foto, 1)] {
        let items = lib.export_items_in(ids, alcance).unwrap();
        assert_eq!(items.len(), esperadas);
        let carpeta = destino.path().join(format!("{esperadas}"));
        fs::create_dir(&carpeta).unwrap();
        let informe = export_many(
            raiz.path(),
            &items,
            &carpeta,
            ExportSize::Original,
            false,
            &nada,
            |_| {},
        )
        .unwrap();
        assert_eq!(informe.saved, esperadas, "{:?}", informe.skipped);
        assert_eq!(fs::read_dir(&carpeta).unwrap().count(), esperadas);
    }
    comprobar(&lib, "exportar");

    // Al cerrar y volver a abrir, todo sigue igual.
    drop(lib);
    let lib = Library::open(raiz.path()).unwrap();
    comprobar(&lib, "cerrar y abrir");
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");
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

/// JPEG mínimo con solo el IFD de GPS (norte y oeste/este según el signo).
fn jpeg_con_gps(lat: f64, lon: f64) -> Vec<u8> {
    fn dms(v: f64) -> Vec<u8> {
        let v = v.abs();
        let g = v.trunc();
        let m = ((v - g) * 60.0).trunc();
        let s = ((v - g) * 60.0 - m) * 60.0;
        [(g as u32, 1u32), (m as u32, 1), ((s * 1000.0) as u32, 1000)]
            .iter()
            .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
            .collect()
    }
    let entrada = |tag: u16, ty: u16, count: u32, v: [u8; 4]| {
        let mut e = tag.to_le_bytes().to_vec();
        e.extend(ty.to_le_bytes());
        e.extend(count.to_le_bytes());
        e.extend(v);
        e
    };
    let refer = |c: u8| [c, 0, 0, 0];
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    tiff.extend(1u16.to_le_bytes());
    tiff.extend(entrada(0x8825, 4, 1, 26u32.to_le_bytes()));
    tiff.extend(0u32.to_le_bytes());
    tiff.extend(4u16.to_le_bytes());
    tiff.extend(entrada(1, 2, 2, refer(if lat < 0.0 { b'S' } else { b'N' })));
    tiff.extend(entrada(2, 5, 3, 80u32.to_le_bytes()));
    tiff.extend(entrada(3, 2, 2, refer(if lon < 0.0 { b'W' } else { b'E' })));
    tiff.extend(entrada(4, 5, 3, 104u32.to_le_bytes()));
    tiff.extend(0u32.to_le_bytes());
    tiff.extend(dms(lat));
    tiff.extend(dms(lon));
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend(((app1.len() + 2) as u16).to_be_bytes());
    out.extend(app1);
    out.extend([0xFF, 0xD9]);
    out
}

#[test]
fn los_lugares_no_tocan_los_originales() {
    // Fotos de `tests/fixtures`, los dos vídeos (el .mov trae ubicación) y un
    // JPEG con GPS EXIF (Oviedo).
    let origen = tempfile::tempdir().unwrap();
    for entrada in fs::read_dir(FIXTURES).unwrap() {
        let ruta = entrada.unwrap().path();
        let ext = ruta.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ["jpg", "mp4", "mov"].contains(&ext) {
            fs::copy(&ruta, origen.path().join(ruta.file_name().unwrap())).unwrap();
        }
    }
    fs::write(
        origen.path().join("oviedo-gps.jpg"),
        jpeg_con_gps(43.3614, -5.8494),
    )
    .unwrap();
    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    lib.import_from(origen.path()).unwrap();
    let total = lib.view_page(View::Photos, None, 100).unwrap().photos.len();
    assert!(total >= 5, "hacen falta fotos y vídeos de prueba");

    let antes = estado(raiz.path());
    assert!(antes.len() >= 5);

    // La cola trae todas las fotos; se procesa entera.
    assert_eq!(
        lib.job_status(JobStep::Place).unwrap().pending,
        total as u64
    );
    let run = lib.run_place_jobs(&AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(
        (run.done, run.failed, run.stop),
        (total as u64, 0, JobStop::Finished)
    );
    assert_eq!(lib.job_status(JobStep::Place).unwrap().pending, 0);
    // Una segunda pasada con la cola vacía tampoco toca nada.
    lib.run_place_jobs(&AtomicBool::new(false), |_| {}).unwrap();

    // Consultas: lugares, Explorar, vista del lugar y búsqueda.
    let lugares = lib.places().unwrap();
    let oviedo = lugares
        .iter()
        .find(|l| l.place.name == "Oviedo")
        .expect("la foto con GPS tiene lugar");
    assert!(lib.photo_place(oviedo.cover).unwrap().is_some());
    let explorar = lib.explore(1_794_830_400).unwrap();
    assert!(!explorar.places.is_empty());
    let vista = lib
        .view_page(View::Place(oviedo.place.id), None, 100)
        .unwrap();
    assert_eq!(vista.photos.len() as u64, oviedo.photos);
    lib.view_months(View::Place(oviedo.place.id)).unwrap();
    let busqueda = SearchQuery::parse("oviedo");
    assert_eq!(
        lib.search_page(&busqueda, None, 100).unwrap().photos.len() as u64,
        oviedo.photos
    );
    lib.search_months(&busqueda).unwrap();

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "procesar o consultar los lugares ha cambiado un original, ha creado un archivo o ha movido otro"
    );
}

#[test]
fn las_parecidas_no_tocan_los_originales() {
    let (_origen, raiz, mut lib, fotos) = biblioteca();
    let ids: Vec<i64> = fotos.iter().map(|f| f.0).collect();
    lib.generate_thumbnails().unwrap();
    // Una foto editada: si falta la miniatura de su original, la huella se
    // hace en memoria leyendo el original.
    let giro = Geometry {
        rotate: 90,
        ..Geometry::default()
    };
    lib.save_edit(ids[0], giro).unwrap();
    lib.generate_thumbnails().unwrap();
    let hash: String = lib
        .connection()
        .query_row(
            "SELECT content_hash FROM photos WHERE id = ?1",
            [ids[0]],
            |r| r.get(0),
        )
        .unwrap();
    let miniatura = lib.thumbnail_path(&hash).unwrap();
    if miniatura.is_file() {
        fs::remove_file(&miniatura).unwrap();
    }
    let antes = estado(raiz.path());
    let datos_antes = estado_de_datos(raiz.path());

    // Cancelado tras la primera y retomado.
    let cancelar = AtomicBool::new(false);
    lib.compute_perceptual_hashes(&cancelar, |p| {
        if p.done == 1 {
            cancelar.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    let informe = lib
        .compute_perceptual_hashes(&AtomicBool::new(false), |_| {})
        .unwrap();
    assert!(!informe.cancelled);
    let s = lib.perceptual_status().unwrap();
    assert_eq!(s.pending, 0);
    assert_eq!(s.hashed + s.failed, s.total);
    assert!(!miniatura.is_file(), "la huella no debe guardar miniaturas");

    for distancia in [0, 8, 16] {
        lib.similar_groups(None, 100, distancia).unwrap();
    }
    let deshacer = lib.dismiss_similar(&[], &ids).unwrap();
    lib.restore_similar(&deshacer).unwrap();

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "Parecidas ha cambiado un original"
    );
    assert_eq!(
        estado_de_datos(raiz.path()),
        datos_antes,
        "Parecidas ha cambiado algo de .mnemos/ fuera de la base"
    );
}

#[test]
fn releer_el_exif_no_toca_los_originales() {
    let (_origen, raiz, mut lib, _fotos) = biblioteca();
    // Como una biblioteca indexada antes de la decisión 010: el EXIF roto
    // dejó la orientación a 1, sin fecha ni cámara, y la pasada no se ha
    // hecho.
    lib.connection()
        .execute_batch(&format!(
            "UPDATE photos SET orientation = 1, taken_at = NULL, taken_source = 'ninguna',
                 camera = NULL, lens = NULL;
             DELETE FROM library_meta WHERE key IN ('{}', '{}');",
            mnemos_core::exif_reread::ORIENTATION_REREAD_KEY,
            mnemos_core::exif_reread::FILL_REREAD_KEY
        ))
        .unwrap();
    lib.generate_thumbnails().unwrap();
    let antes = estado(raiz.path());

    let informe = lib.reread_damaged_exif().unwrap();
    // `exif-roto.jpg` y `orientacion-6.jpg` vuelven a la 6, y la foto con
    // fecha en el EXIF la recupera.
    assert_eq!(informe.corrected, 2, "{informe:?}");
    assert!(informe.dated > 0, "{informe:?}");
    let roto: u16 = lib
        .connection()
        .query_row(
            "SELECT orientation FROM photos WHERE rel_path LIKE '%exif-roto.jpg'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(roto, 6);
    assert_eq!(lib.generate_thumbnails().unwrap().written, 2);
    assert!(lib.reread_damaged_exif().unwrap().already_done);
    lib.index().unwrap();

    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "releer el EXIF ha cambiado un original"
    );
}

/// Ids de las carpetas con fotos directamente de todo el árbol.
fn carpetas(nodos: &[FolderNode]) -> Vec<i64> {
    let mut ids = Vec::new();
    for nodo in nodos {
        ids.extend(nodo.folder);
        ids.extend(carpetas(&nodo.children));
    }
    ids
}

#[test]
fn carpetas_grandes_y_diapositivas_no_tocan_los_originales() {
    // Origen con subcarpetas: una foto en la raíz, otra en `Viaje/`, un
    // archivo de más de 10 MiB en `Viaje/Playa/` y un vídeo, que el pase se
    // salta.
    let origen = tempfile::tempdir().unwrap();
    let playa = origen.path().join("Viaje").join("Playa");
    fs::create_dir_all(&playa).unwrap();
    let fixture = |nombre: &str| Path::new(FIXTURES).join(nombre);
    fs::copy(fixture("cmyk.jpg"), origen.path().join("cmyk.jpg")).unwrap();
    fs::copy(
        fixture("fecha-exif.jpg"),
        origen.path().join("Viaje").join("fecha-exif.jpg"),
    )
    .unwrap();
    // Un JPEG con relleno detrás del final de la imagen: otro contenido, así
    // que no es un duplicado, y más de 10 MiB.
    let mut grande = fs::read(fixture("fecha-exif.jpg")).unwrap();
    grande.resize(LARGE_FILE_BYTES as usize + 1024, 0);
    fs::write(playa.join("grande.jpg"), &grande).unwrap();
    fs::copy(
        fixture("video-girado.mp4"),
        origen.path().join("Viaje").join("video-girado.mp4"),
    )
    .unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert!(informe.errors.is_empty(), "{:?}", informe.errors);
    assert_eq!(informe.copied, 4);
    assert_eq!(
        estado(origen.path()),
        origen_antes,
        "importar ha cambiado la carpeta de origen"
    );
    let antes = estado(raiz.path());
    let rutas_antes = rutas(&lib);

    // Los dos árboles de carpetas y la vista de cada carpeta.
    let biblioteca = lib.folder_tree(FolderKind::Biblioteca).unwrap();
    let del_origen = lib.folder_tree(FolderKind::Origen).unwrap();
    assert_eq!(del_origen.len(), 1, "una importación, un nodo");
    assert!(del_origen[0].import.is_some());
    let mut vistas: Vec<View> = carpetas(&biblioteca)
        .into_iter()
        .map(View::Folder)
        .collect();
    let de_origen = carpetas(&del_origen);
    assert_eq!(de_origen.len(), 3, "raíz, Viaje y Viaje/Playa");
    vistas.extend(de_origen.into_iter().map(View::SourceFolder));
    assert!(vistas.iter().any(|v| matches!(v, View::Folder(_))));

    // «Archivos grandes» y las vistas de siempre.
    let grandes = View::Collection(Collection::Large);
    assert_eq!(lib.view_page(grandes, None, 100).unwrap().photos.len(), 1);
    vistas.extend([grandes, View::Photos]);

    for vista in vistas {
        lib.view_months(vista).unwrap();
        lib.view_page(vista, None, 100).unwrap();
        lib.select_all(Scope::View(vista)).unwrap();
        lib.slides(vista).unwrap();
    }
    // El pase de la biblioteca entera se salta el vídeo.
    assert_eq!(lib.slides(View::Photos).unwrap().len(), 3);
    for texto in ["", "grande", "Viaje"] {
        lib.search_slides(&SearchQuery::parse(texto)).unwrap();
    }

    // Detalles con la carpeta de origen.
    let fotos = lib.view_page(View::Photos, None, 100).unwrap().photos;
    let mut con_origen = 0;
    for foto in &fotos {
        let detalles = lib.photo_details(foto.id).unwrap().unwrap();
        con_origen += usize::from(detalles.source_folder.is_some());
    }
    assert_eq!(con_origen, fotos.len());

    assert_eq!(rutas(&lib), rutas_antes, "un archivo ha cambiado de sitio");
    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "las carpetas o el pase han cambiado un original"
    );
    assert_eq!(
        estado(origen.path()),
        origen_antes,
        "la carpeta de origen ha cambiado"
    );
}

fn caja(tipo: &[u8; 4], cuerpo: &[u8]) -> Vec<u8> {
    let mut v = ((cuerpo.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(tipo);
    v.extend_from_slice(cuerpo);
    v
}

/// MP4 pequeño (`ftyp`, `moov` de 2,5 s y relleno) de más de 1 KB.
fn mp4_corto() -> Vec<u8> {
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&2500u32.to_be_bytes());
    [
        caja(b"ftyp", b"mp42\0\0\0\0isom"),
        caja(b"moov", &caja(b"mvhd", &mvhd)),
        caja(b"free", &[0; 1200]),
    ]
    .concat()
}

/// XMP de Motion Photo 1.0 con un clip de `longitud` bytes al final.
fn xmp_motion_photo(longitud: usize) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1" GCamera:MotionPhotoPresentationTimestampUs="500000"><Container:Directory><rdf:Seq><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0"/></rdf:li><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{longitud}"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

/// Vídeo emparejado con la foto `id`, sin pasar por la API.
fn video_de(lib: &Library, foto: i64) -> Option<i64> {
    lib.connection()
        .query_row(
            "SELECT id FROM photos WHERE live_photo_id = ?1",
            [foto],
            |r| r.get(0),
        )
        .ok()
}

fn sitio(lib: &Library, id: i64) -> (bool, bool) {
    lib.connection()
        .query_row(
            "SELECT archived_at IS NOT NULL, trashed_at IS NOT NULL FROM photos WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn las_fotos_con_movimiento_no_tocan_los_originales() {
    // Una foto con el clip incrustado (Motion Photo de Pixel), importada.
    let origen = tempfile::tempdir().unwrap();
    let base = fs::read(Path::new(FIXTURES).join("fecha-exif.jpg")).unwrap();
    let clip = mp4_corto();
    let motion = [
        jpeg_con_xmp(&base, &xmp_motion_photo(clip.len())),
        clip.clone(),
    ]
    .concat();
    fs::write(origen.path().join("PXL_0001.MP.jpg"), &motion).unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let informe = lib.import_from(origen.path()).unwrap();
    assert_eq!(informe.copied, 1, "{:?}", informe.errors);
    assert_eq!(informe.movimiento, 1);
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");

    // Una Live Photo (foto y vídeo con el mismo nombre en la misma carpeta),
    // copiada a mano y encontrada al indexar.
    let carpeta = raiz.path().join("Originales/2024/05");
    fs::create_dir_all(&carpeta).unwrap();
    fs::copy(
        Path::new(FIXTURES).join("cmyk.jpg"),
        carpeta.join("IMG_0001.JPG"),
    )
    .unwrap();
    fs::write(carpeta.join("IMG_0001.MP4"), mp4_corto()).unwrap();
    let informe = lib.index().unwrap();
    assert_eq!((informe.added, informe.live_photos), (2, 1));

    let antes = estado(raiz.path());
    let rutas_antes = rutas(&lib);
    assert_eq!(antes.len(), 3);
    let comprobar = |lib: &Library, accion: &str| {
        assert_eq!(
            estado(raiz.path()),
            antes,
            "«{accion}» ha cambiado un original"
        );
        assert_eq!(rutas(lib), rutas_antes, "«{accion}» ha movido un archivo");
    };

    let pixel = id_de(&lib, "PXL_0001.MP.jpg");
    let foto = id_de(&lib, "IMG_0001.JPG");
    let video = id_de(&lib, "IMG_0001.MP4");
    assert!(lib.embedded_clip(pixel).unwrap().is_some());
    assert_eq!(video_de(&lib, foto), Some(video));
    // El vídeo emparejado no sale en la cuadrícula.
    let visibles: Vec<i64> = lib
        .view_page(View::Photos, None, 100)
        .unwrap()
        .photos
        .iter()
        .map(|f| f.id)
        .collect();
    assert!(visibles.contains(&foto) && visibles.contains(&pixel));
    assert!(!visibles.contains(&video));
    comprobar(&lib, "importar e indexar");

    // Otra pasada y reabrir no cambian nada.
    assert_eq!(lib.live_pending().unwrap().examinadas, 0);
    lib.index().unwrap();
    drop(lib);
    let mut lib = Library::open(raiz.path()).unwrap();
    assert_eq!(video_de(&lib, foto), Some(video));
    comprobar(&lib, "volver a examinar");

    // Separar y deshacer, con vídeo emparejado y con clip incrustado.
    let separada = lib.unlink_live(foto).unwrap();
    assert_eq!(video_de(&lib, foto), None);
    comprobar(&lib, "separar la Live Photo");
    lib.restore_live(&separada).unwrap();
    assert_eq!(video_de(&lib, foto), Some(video));
    comprobar(&lib, "deshacer separar la Live Photo");
    let separada = lib.unlink_live(pixel).unwrap();
    assert_eq!(lib.embedded_clip(pixel).unwrap(), None);
    comprobar(&lib, "separar el clip");
    lib.restore_live(&separada).unwrap();
    assert!(lib.embedded_clip(pixel).unwrap().is_some());
    comprobar(&lib, "deshacer separar el clip");

    // Archivar, tirar y restaurar: el vídeo va con su foto.
    let cambiadas = lib.set_archived(&[foto, pixel], true).unwrap();
    assert!(cambiadas.contains(&video));
    assert_eq!(sitio(&lib, video), (true, false));
    lib.set_archived(&[foto, pixel], false).unwrap();
    assert_eq!(sitio(&lib, video), (false, false));
    comprobar(&lib, "archivar y desarchivar");
    let tiradas = lib.send_to_trash(&[foto, pixel]).unwrap();
    assert!(tiradas.contains(&video));
    assert_eq!(sitio(&lib, video), (false, true));
    comprobar(&lib, "tirar a la Papelera");
    lib.restore_from_trash(&[foto, pixel]).unwrap();
    assert_eq!(sitio(&lib, video), (false, false));
    assert_eq!(video_de(&lib, foto), Some(video));
    comprobar(&lib, "restaurar de la Papelera");

    // Exportar con el movimiento a una carpeta fuera de la biblioteca: la
    // foto con su vídeo y la foto con su clip, uno a uno y en lote.
    let destino = tempfile::tempdir().unwrap();
    for (id, nombre) in [(foto, "uno"), (pixel, "otro")] {
        let carpeta = destino.path().join(nombre);
        fs::create_dir(&carpeta).unwrap();
        lib.export_photo(id, &carpeta, ExportSize::Original, true)
            .unwrap();
        assert_eq!(fs::read_dir(&carpeta).unwrap().count(), 2);
    }
    assert_eq!(
        fs::read(destino.path().join("uno/IMG_0001.MP4")).unwrap(),
        mp4_corto()
    );
    let lote = destino.path().join("lote");
    fs::create_dir(&lote).unwrap();
    let items = lib.export_items(&[foto, pixel]).unwrap();
    let nada = AtomicBool::new(false);
    let informe = export_many(
        raiz.path(),
        &items,
        &lote,
        ExportSize::Original,
        true,
        &nada,
        |_| {},
    )
    .unwrap();
    assert_eq!(informe.saved, 2, "{:?}", informe.skipped);
    assert!(informe.skipped.is_empty());
    let mut exportados: Vec<Vec<u8>> = fs::read_dir(&lote)
        .unwrap()
        .map(|e| fs::read(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(exportados.len(), 4);
    exportados.retain(|datos| *datos == clip);
    assert_eq!(exportados.len(), 2, "el vídeo y el clip, tal cual");
    comprobar(&lib, "exportar con el movimiento");

    drop(lib);
    let lib = Library::open(raiz.path()).unwrap();
    comprobar(&lib, "cerrar y abrir");
    assert_eq!(estado(origen.path()), origen_antes, "el origen ha cambiado");
}

#[test]
fn reubicar_y_olvidar_no_tocan_los_originales_ni_las_recetas() {
    let (_origen, raiz, mut lib, fotos) = biblioteca();
    let ids: Vec<i64> = fotos.iter().map(|f| f.0).collect();
    // Una edición guardada de verdad (receta en `.mnemos/ediciones/`), para
    // ver que reubicar y olvidar la conservan.
    let giro = Geometry {
        rotate: 90,
        ..Geometry::default()
    };
    assert_eq!(lib.save_edit(ids[0], giro).unwrap(), 1);
    assert!(
        fs::read_dir(raiz.path().join(".mnemos/ediciones"))
            .unwrap()
            .next()
            .is_some()
    );
    let ruta_de = |lib: &Library, id: i64| -> String {
        lib.connection()
            .query_row("SELECT rel_path FROM photos WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    };

    // El usuario mueve a mano la primera foto a otra carpeta (en la prueba,
    // fuera de MNEMOS) y vuelve a indexar y a comprobar: se reubica.
    let vieja = ruta_de(&lib, ids[0]);
    let nueva = format!(
        "Originales/movida/{}",
        Path::new(&vieja).file_name().unwrap().to_string_lossy()
    );
    fs::create_dir_all(raiz.path().join("Originales/movida")).unwrap();
    fs::rename(raiz.path().join(&vieja), raiz.path().join(&nueva)).unwrap();
    let antes = estado(raiz.path());
    let datos_antes = estado_de_datos(raiz.path());
    let informe = lib.index().unwrap();
    assert_eq!(
        (informe.relocated, informe.added, informe.missing),
        (1, 0, 0)
    );
    assert_eq!(ruta_de(&lib, ids[0]), nueva);
    lib.verify(VerifyOptions::default(), &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(
        estado(raiz.path()),
        antes,
        "reubicar ha cambiado un original"
    );
    // La comprobación apunta su vuelta en `comprobacion.json`; nada más cambia.
    let mut datos = estado_de_datos(raiz.path());
    assert!(datos.remove(Path::new("comprobacion.json")).is_some());
    assert_eq!(
        datos, datos_antes,
        "reubicar ha cambiado algo de `.mnemos/` fuera de la base"
    );

    // Olvidar una foto cuyo archivo está: se niega y no cambia nada.
    let negado = lib.forget_missing(&ids[..1]).unwrap();
    assert!(negado.forgotten.is_empty());
    assert_eq!(negado.kept.len(), 1);

    // Ahora el usuario borra el archivo a mano: olvidarla solo quita la fila.
    fs::remove_file(raiz.path().join(&nueva)).unwrap();
    let antes = estado(raiz.path());
    let datos_antes = estado_de_datos(raiz.path());
    let faltan = lib.missing_photos().unwrap();
    assert_eq!(faltan.len(), 1);
    assert_eq!(faltan[0].id, ids[0]);
    let olvidadas = lib.forget_missing(&ids).unwrap();
    assert_eq!(olvidadas.forgotten, [ids[0]]);
    assert_eq!(olvidadas.kept.len(), ids.len() - 1);
    drop(lib);
    assert_eq!(
        estado(raiz.path()),
        antes,
        "olvidar ha cambiado un original"
    );
    assert_eq!(
        estado_de_datos(raiz.path()),
        datos_antes,
        "olvidar ha cambiado la receta o las miniaturas"
    );
    let lib = Library::open(raiz.path()).unwrap();
    assert_eq!(
        lib.view_page(View::Photos, None, 100).unwrap().photos.len(),
        ids.len() - 1
    );
}

/// Un ffmpeg de mentira que copia el original en el destino (último
/// argumento) o, sin destino, escribe un JPEG por la salida estándar. Con
/// `ESPERA` se queda colgado para poder cancelarlo; con `FALLA`, falla.
#[cfg(unix)]
fn ffmpeg_falso(dir: &Path, modo: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let ruta = dir.join(format!("ffmpeg-{modo}"));
    let cuerpo = match modo {
        "bien" => {
            r#"prev=""; for a; do [ "$prev" = "-i" ] && src="$a"; prev="$a"; dest="$a"; done
if [ "$dest" = "pipe:1" ]; then printf JPEG; exit 0; fi
cat "$src" > "$dest"; echo out_time_us=1; echo progress=end"#
        }
        "espera" => {
            r#"for a; do dest="$a"; done; printf medio > "$dest"; echo out_time_us=1; exec sleep 30"#
        }
        _ => {
            r#"for a; do dest="$a"; done; printf medio > "$dest"; echo "Invalid data" >&2; exit 1"#
        }
    };
    fs::write(&ruta, format!("#!/bin/sh\n{cuerpo}\n")).unwrap();
    fs::set_permissions(&ruta, fs::Permissions::from_mode(0o755)).unwrap();
    ruta
}

#[cfg(unix)]
#[test]
fn las_copias_de_visionado_no_tocan_los_originales() {
    use mnemos_core::viewing::{self, ViewingUsage};

    let origen = tempfile::tempdir().unwrap();
    fs::copy(
        Path::new(FIXTURES).join("video-hevc.mp4"),
        origen.path().join("video-hevc.mp4"),
    )
    .unwrap();
    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    lib.import_from(origen.path()).unwrap();
    let id = lib.view_page(View::Photos, None, 10).unwrap().photos[0].id;
    let trabajo = lib.viewing_job(id).unwrap().unwrap();
    let herramientas = tempfile::tempdir().unwrap();
    let antes = estado(raiz.path());

    // Fallida y cancelada: no queda nada, ni en visionado/ ni en tmp/.
    let falla = ffmpeg_falso(herramientas.path(), "falla");
    assert!(matches!(
        viewing::prepare(
            &falla,
            raiz.path(),
            &trabajo,
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(Error::ViewingFailed(_))
    ));
    let espera = ffmpeg_falso(herramientas.path(), "espera");
    let cancelar = AtomicBool::new(false);
    assert!(matches!(
        viewing::prepare(&espera, raiz.path(), &trabajo, &cancelar, |_| {
            cancelar.store(true, Ordering::Relaxed)
        }),
        Err(Error::ViewingCancelled)
    ));
    assert_eq!(lib.viewing_usage(), ViewingUsage::default());
    let tmp = raiz.path().join(".mnemos/tmp");
    assert!(fs::read_dir(&tmp).map_or(true, |mut d| d.next().is_none()));

    // Bien: la copia queda en .mnemos/visionado/ y el original igual.
    let bien = ffmpeg_falso(herramientas.path(), "bien");
    let copia = viewing::prepare(
        &bien,
        raiz.path(),
        &trabajo,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert!(copia.starts_with(raiz.path().join(".mnemos/visionado/v1")));
    assert_eq!(lib.viewing_usage().videos, 1);
    assert_eq!(
        viewing::extract_thumbnail(&bien, raiz.path(), &trabajo).unwrap(),
        b"JPEG"
    );
    lib.clean_partial_viewing();
    assert_eq!(estado(raiz.path()), antes, "se ha tocado un original");

    // Borrar las copias solo borra la copia.
    lib.clear_viewing_copies().unwrap();
    assert!(!copia.exists());
    assert_eq!(estado(raiz.path()), antes, "se ha tocado un original");

    // Eliminar para siempre borra el original (la única excepción, spec 015)
    // y también su copia de visionado.
    viewing::prepare(
        &bien,
        raiz.path(),
        &trabajo,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    lib.send_to_trash(&[id]).unwrap();
    assert!(copia.exists(), "la Papelera no borra la copia");
    lib.delete_permanently(&[id], |_, _| {}).unwrap();
    assert!(!copia.exists(), "la copia de un vídeo eliminado se queda");
    assert!(estado(raiz.path()).is_empty());
}
