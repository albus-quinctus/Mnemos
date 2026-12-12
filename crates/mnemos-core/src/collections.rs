//! Colecciones automáticas de la pantalla Explorar (spec 021): vídeos,
//! fotos con movimiento, capturas de pantalla, panorámicas, editadas, RAW,
//! añadidas recientemente y archivos grandes (spec 028).
//!
//! Son vistas calculadas con columnas que ya existen: no guardan nada ni
//! tocan archivos. Igual que Fotos, dejan fuera las archivadas y la Papelera.

use serde::{Deserialize, Serialize};

use crate::timeline::{DATE, Filter, Sections};

/// Una colección automática de Explorar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Collection {
    /// `media_kind = 'video'` (spec 019).
    #[serde(rename = "videos")]
    Videos,
    /// Fotos con movimiento (spec 025): con el clip incrustado (si el
    /// usuario no lo separó) o con un vídeo emparejado.
    #[serde(rename = "movimiento")]
    Motion,
    /// Por el nombre del archivo: ver [`SCREENSHOT_PATTERNS`].
    #[serde(rename = "capturas")]
    Screenshots,
    /// Fotos con el lado largo al menos el doble que el corto.
    #[serde(rename = "panoramicas")]
    Panoramas,
    /// Fotos con una edición a la vista (spec 009).
    #[serde(rename = "editadas")]
    Edited,
    /// Fotos RAW o DNG, por la extensión.
    #[serde(rename = "raw")]
    Raw,
    /// Todas, por la fecha de importación: en esta colección,
    /// `GridPhoto::date` es esa fecha, como en la Papelera.
    #[serde(rename = "recientes")]
    Recent,
    /// Fotos que la última comprobación encontró dañadas o que faltan
    /// (spec 022). No está en [`Collection::ALL`]: no es una tarjeta de
    /// Explorar, se abre desde Ajustes.
    #[serde(rename = "con_problemas")]
    Problems,
    /// Filtro «Faltan» de «Con problemas» (decisión 012): solo las que la
    /// última comprobación no encontró en el disco. Tampoco está en
    /// [`Collection::ALL`].
    #[serde(rename = "faltan")]
    Missing,
    /// Filtro «Dañadas» de «Con problemas» (decisión 012): solo las que no
    /// cuadran con su huella. Tampoco está en [`Collection::ALL`].
    #[serde(rename = "danadas")]
    Damaged,
    /// Fotos y vídeos de [`LARGE_FILE_BYTES`] o más (spec 028), del más
    /// grande al más pequeño y sin la regla de pilas: cada archivo sale por
    /// separado. En esta colección, `GridPhoto::date` (y el cursor) es el
    /// tamaño en bytes, y `month` y `day` son el tramo de tamaño.
    #[serde(rename = "grandes")]
    Large,
}

/// Tamaño mínimo de un archivo de la colección «Archivos grandes»: 10 MiB.
pub const LARGE_FILE_BYTES: u64 = 10 * 1024 * 1024;

impl Collection {
    /// Todas, en el orden de la fila «Colecciones».
    pub const ALL: [Collection; 8] = [
        Collection::Videos,
        Collection::Motion,
        Collection::Screenshots,
        Collection::Panoramas,
        Collection::Edited,
        Collection::Raw,
        Collection::Recent,
        Collection::Large,
    ];
}

/// Patrones `LIKE` (con `\` de escape) sobre el nombre del archivo en
/// minúsculas que marcan una captura o grabación de pantalla. Es la única
/// lista: para reconocer otro nombre, se añade aquí.
///
/// `lower()` de SQLite solo cambia letras ASCII, por eso «grabación» va con
/// y sin tilde.
pub const SCREENSHOT_PATTERNS: &[&str] = &[
    "screenshot%",
    "screen shot%",
    "screen\\_recording%",
    "screenrecorder%",
    "captura%",
    "grabación de pantalla%",
    "grabacion de pantalla%",
    "scr\\_%",
    "%\\_screenshot%",
];

/// Nombre del archivo (lo que hay tras la última `/`) de `rel_path`, en SQL.
const FILE_NAME: &str = "replace(rel_path, rtrim(rel_path, replace(rel_path, '/', '')), '')";

/// Lo que comparten todas las colecciones: sin archivadas ni Papelera.
const BASE: &str = " AND archived_at IS NULL AND trashed_at IS NULL";

impl Collection {
    /// Condición de la colección sin la regla de pilas: la aplica
    /// `View::filter` (salvo en [`Collection::Large`]).
    pub(crate) fn filter(self) -> Filter {
        let condition = match self {
            Collection::Recent => {
                return Filter {
                    sql: BASE.to_owned(),
                    order: "imported_at",
                    ..Filter::default()
                };
            }
            // Salen también las archivadas: un original dañado importa igual.
            // Los filtros «Faltan» y «Dañadas» son la misma colección con un
            // solo tipo de problema.
            Collection::Problems | Collection::Missing | Collection::Damaged => {
                let problem = match self {
                    Collection::Missing => "= 'falta'",
                    Collection::Damaged => "= 'danada'",
                    _ => "IS NOT NULL",
                };
                return Filter {
                    sql: format!(" AND trashed_at IS NULL AND verify_problem {problem}"),
                    ..Filter::default()
                };
            }
            // El umbral va en el SQL, sin parámetro, para que SQLite recorra
            // el índice `photos_size` desde el principio.
            Collection::Large => {
                return Filter {
                    sql: format!("{BASE} AND size_bytes >= {LARGE_FILE_BYTES}"),
                    order: "size_bytes",
                    sections: Sections::Size,
                    ..Filter::default()
                };
            }
            Collection::Videos => "media_kind = 'video'".to_owned(),
            // Sin correlación con la fila: así vale también dentro de
            // `Filter::cards`, y la subconsulta sigue el índice `photos_live`.
            Collection::Motion => "media_kind = 'foto' AND \
                 ((motion_length IS NOT NULL AND live_manual = 0) \
                 OR id IN (SELECT live_photo_id FROM photos WHERE live_photo_id IS NOT NULL))"
                .to_owned(),
            Collection::Screenshots => {
                // Sacar el nombre del archivo en SQL es caro: primero se
                // descartan las rutas que no contienen ningún patrón (un
                // `LIKE` simple) y solo a las que quedan se les mira el nombre.
                let somewhere = SCREENSHOT_PATTERNS
                    .iter()
                    .map(|p| {
                        let p = p.trim_start_matches('%');
                        format!("lower(rel_path) LIKE '%{p}' ESCAPE '\\'")
                    })
                    .collect::<Vec<_>>()
                    .join(" OR ");
                let name = SCREENSHOT_PATTERNS
                    .iter()
                    .map(|p| format!("lower({FILE_NAME}) LIKE '{p}' ESCAPE '\\'"))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                format!("({somewhere}) AND ({name})")
            }
            Collection::Panoramas => "media_kind = 'foto' AND width > 0 AND height > 0 \
                 AND max(width, height) >= 2 * min(width, height)"
                .to_owned(),
            Collection::Edited => "media_kind = 'foto' AND edit_version IS NOT NULL".to_owned(),
            Collection::Raw => raw_condition(),
        };
        Filter {
            sql: format!("{BASE} AND {condition}"),
            order: DATE,
            ..Filter::default()
        }
    }
}

/// Condición SQL de las fotos RAW o DNG, por la extensión. La usan la
/// colección RAW y el filtro «RAW» de la búsqueda (spec 024).
pub(crate) fn raw_condition() -> String {
    let any = mnemos_imaging::RAW_EXTENSIONS
        .iter()
        .map(|ext| format!("lower(rel_path) LIKE '%.{ext}'"))
        .collect::<Vec<_>>()
        .join(" OR ");
    format!("({any})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::timeline::View;
    use rusqlite::params;

    const OCT_2026: i64 = 1_791_892_800;

    struct Fila<'a> {
        rel: &'a str,
        kind: &'a str,
        w: u32,
        h: u32,
        edit: Option<u32>,
        archived: bool,
        trashed: bool,
    }

    fn fila(rel: &str) -> Fila<'_> {
        Fila {
            rel,
            kind: "foto",
            w: 4000,
            h: 3000,
            edit: None,
            archived: false,
            trashed: false,
        }
    }

    fn library(rows: &[Fila]) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for (i, f) in rows.iter().enumerate() {
            lib.conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, width, height,
                                         imported_at, media_kind, edit_version, archived_at,
                                         trashed_at)
                     VALUES (?1, 1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8)",
                    params![
                        f.rel,
                        OCT_2026 - i as i64,
                        f.w,
                        f.h,
                        f.kind,
                        f.edit,
                        f.archived.then_some(OCT_2026),
                        f.trashed.then_some(OCT_2026),
                    ],
                )
                .unwrap();
        }
        (dir, lib)
    }

    fn nombres(lib: &Library, c: Collection) -> Vec<String> {
        lib.view_page(View::Collection(c), None, 100)
            .unwrap()
            .photos
            .into_iter()
            .map(|p| p.name)
            .collect()
    }

    #[test]
    fn con_problemas_saca_danadas_y_que_faltan_sin_la_papelera() {
        let (_d, lib) = library(&[
            fila("Originales/2026/10/buena.jpg"),
            fila("Originales/2026/10/rota.jpg"),
            fila("Originales/2026/10/falta.jpg"),
            fila("Originales/2026/10/archivada.jpg"),
            Fila {
                trashed: true,
                ..fila("Originales/2026/10/papelera.jpg")
            },
        ]);
        lib.conn
            .execute(
                "UPDATE photos SET verify_problem = 'danada'
                 WHERE rel_path LIKE '%rota%' OR rel_path LIKE '%papelera%'",
                [],
            )
            .unwrap();
        lib.conn
            .execute(
                "UPDATE photos SET verify_problem = 'falta'
                 WHERE rel_path LIKE '%falta%' OR rel_path LIKE '%archivada%'",
                [],
            )
            .unwrap();
        assert_eq!(
            nombres(&lib, Collection::Problems),
            ["rota.jpg", "falta.jpg", "archivada.jpg"]
        );
        let page = lib
            .view_page(View::Collection(Collection::Problems), None, 100)
            .unwrap();
        let marcas: Vec<_> = page
            .photos
            .iter()
            .map(|p| p.verify_problem.as_deref())
            .collect();
        assert_eq!(marcas, [Some("danada"), Some("falta"), Some("falta")]);
        assert!(!Collection::ALL.contains(&Collection::Problems));

        // Filtros «Faltan» y «Dañadas» (decisión 012), también sin la Papelera.
        assert_eq!(
            nombres(&lib, Collection::Missing),
            ["falta.jpg", "archivada.jpg"]
        );
        assert_eq!(nombres(&lib, Collection::Damaged), ["rota.jpg"]);
        let meses = |c| {
            lib.view_months(View::Collection(c))
                .unwrap()
                .iter()
                .map(|m| m.photos)
                .sum::<u64>()
        };
        assert_eq!(
            (
                meses(Collection::Problems),
                meses(Collection::Missing),
                meses(Collection::Damaged)
            ),
            (3, 2, 1)
        );
        assert!(!Collection::ALL.contains(&Collection::Missing));
        assert!(!Collection::ALL.contains(&Collection::Damaged));
        assert_eq!(
            serde_json::to_string(&View::Collection(Collection::Missing)).unwrap(),
            r#"{"coleccion":"faltan"}"#
        );
        assert_eq!(
            serde_json::from_str::<View>(r#"{"coleccion":"danadas"}"#).unwrap(),
            View::Collection(Collection::Damaged)
        );
    }

    #[test]
    fn videos_solo_los_videos() {
        let (_d, lib) = library(&[
            Fila {
                kind: "video",
                ..fila("Originales/2026/10/paseo.mp4")
            },
            fila("Originales/2026/10/foto.jpg"),
        ]);
        assert_eq!(nombres(&lib, Collection::Videos), ["paseo.mp4"]);
    }

    #[test]
    fn capturas_por_el_nombre_del_archivo() {
        let (_d, lib) = library(&[
            fila("Originales/2026/10/Screenshot_20261012-101010.png"),
            fila("Originales/2026/10/Screen Shot 2026-10-12 at 10.10.10.png"),
            fila("Originales/2026/10/Captura de pantalla 2026-10-12.png"),
            fila("Originales/2026/10/Grabación de pantalla 2026-10-12.mov"),
            fila("Originales/2026/10/SCREENSHOT.PNG"),
            fila("Originales/2026/10/IMG_1234_screenshot.jpg"),
            fila("Originales/2026/10/Scr_2026.png"),
            // No son capturas: el patrón mira solo el nombre, no la carpeta,
            // y `_` no es un comodín.
            fila("Originales/Screenshots/playa.jpg"),
            fila("Originales/2026/10/scrabble.jpg"),
            fila("Originales/2026/10/IMG_1235.jpg"),
        ]);
        assert_eq!(
            nombres(&lib, Collection::Screenshots),
            [
                "Screenshot_20261012-101010.png",
                "Screen Shot 2026-10-12 at 10.10.10.png",
                "Captura de pantalla 2026-10-12.png",
                "Grabación de pantalla 2026-10-12.mov",
                "SCREENSHOT.PNG",
                "IMG_1234_screenshot.jpg",
                "Scr_2026.png",
            ]
        );
    }

    #[test]
    fn panoramicas_horizontales_y_verticales_sin_videos() {
        let (_d, lib) = library(&[
            Fila {
                w: 8000,
                h: 4000,
                ..fila("Originales/ancha.jpg")
            },
            Fila {
                w: 1000,
                h: 2500,
                ..fila("Originales/alta.jpg")
            },
            Fila {
                w: 7999,
                h: 4000,
                ..fila("Originales/casi.jpg")
            },
            Fila {
                w: 0,
                h: 0,
                ..fila("Originales/sin-medidas.jpg")
            },
            Fila {
                kind: "video",
                w: 3840,
                h: 1600,
                ..fila("Originales/cine.mp4")
            },
        ]);
        assert_eq!(
            nombres(&lib, Collection::Panoramas),
            ["ancha.jpg", "alta.jpg"]
        );
    }

    #[test]
    fn editadas_y_raw() {
        let (_d, lib) = library(&[
            Fila {
                edit: Some(2),
                ..fila("Originales/editada.jpg")
            },
            fila("Originales/sin-editar.jpg"),
            fila("Originales/DSC0001.ARW"),
            fila("Originales/IMG_0001.dng"),
            fila("Originales/arw.jpg"),
        ]);
        assert_eq!(nombres(&lib, Collection::Edited), ["editada.jpg"]);
        assert_eq!(
            nombres(&lib, Collection::Raw),
            ["DSC0001.ARW", "IMG_0001.dng"]
        );
    }

    #[test]
    fn sin_archivadas_ni_papelera() {
        let (_d, lib) = library(&[
            Fila {
                kind: "video",
                ..fila("Originales/a.mp4")
            },
            Fila {
                kind: "video",
                archived: true,
                ..fila("Originales/archivado.mp4")
            },
            Fila {
                kind: "video",
                trashed: true,
                ..fila("Originales/papelera.mp4")
            },
        ]);
        assert_eq!(nombres(&lib, Collection::Videos), ["a.mp4"]);
        let meses = lib
            .view_months(View::Collection(Collection::Videos))
            .unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 1);
    }

    #[test]
    fn seleccionar_todo_en_una_coleccion() {
        let (_d, lib) = library(&[
            Fila {
                kind: "video",
                ..fila("Originales/a.mp4")
            },
            fila("Originales/b.jpg"),
            Fila {
                kind: "video",
                ..fila("Originales/c.mp4")
            },
        ]);
        let scope = crate::selection::Scope::View(View::Collection(Collection::Videos));
        assert_eq!(lib.select_all(scope).unwrap().len(), 2);
    }

    #[test]
    fn se_serializa_como_coleccion() {
        let v: View = serde_json::from_str(r#"{"coleccion":"capturas"}"#).unwrap();
        assert_eq!(v, View::Collection(Collection::Screenshots));
        assert_eq!(
            serde_json::to_string(&View::Collection(Collection::Panoramas)).unwrap(),
            r#"{"coleccion":"panoramicas"}"#
        );
    }

    /// Fila con fecha de captura e importación propias.
    fn insertar(lib: &Library, rel: &str, taken: Option<i64>, imported: i64, archived: bool) {
        lib.conn
            .execute(
                "INSERT INTO photos (rel_path, size_bytes, modified_at, taken_at, imported_at,
                                     archived_at)
                 VALUES (?1, 1, ?2, ?3, ?4, ?5)",
                params![rel, OCT_2026, taken, imported, archived.then_some(OCT_2026)],
            )
            .unwrap();
    }

    #[test]
    fn recientes_por_fecha_de_importacion() {
        let (_d, lib) = library(&[]);
        const DIA: i64 = 86_400;
        // Foto antigua importada ayer y foto nueva importada hace un mes.
        insertar(
            &lib,
            "Originales/antigua.jpg",
            Some(OCT_2026 - 3000 * DIA),
            OCT_2026 - DIA,
            false,
        );
        insertar(
            &lib,
            "Originales/nueva.jpg",
            Some(OCT_2026),
            OCT_2026 - 30 * DIA,
            false,
        );
        insertar(&lib, "Originales/hoy.jpg", None, OCT_2026, false);
        insertar(&lib, "Originales/archivada.jpg", None, OCT_2026, true);

        let vista = View::Collection(Collection::Recent);
        let pagina = lib.view_page(vista, None, 100).unwrap();
        let nombres: Vec<_> = pagina.photos.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(nombres, ["hoy.jpg", "antigua.jpg", "nueva.jpg"]);
        // La fecha de la cuadrícula es la de importación, para agrupar por día.
        assert_eq!(pagina.photos[1].date, OCT_2026 - DIA);

        let meses = lib.view_months(vista).unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 3);
        let scope = crate::selection::Scope::View(vista);
        assert_eq!(lib.select_all(scope).unwrap().len(), 3);
    }

    #[test]
    fn rango_de_un_recuerdo() {
        let (_d, lib) = library(&[]);
        let desde = OCT_2026;
        let hasta = OCT_2026 + 7 * 86_400;
        insertar(&lib, "Originales/primera.jpg", Some(desde), 0, false);
        insertar(
            &lib,
            "Originales/dentro.jpg",
            Some(desde + 3 * 86_400),
            0,
            false,
        );
        insertar(&lib, "Originales/justo-fuera.jpg", Some(hasta), 0, false);
        insertar(&lib, "Originales/antes.jpg", Some(desde - 1), 0, false);
        insertar(&lib, "Originales/archivada.jpg", Some(desde + 60), 0, true);
        // Sin fecha de captura: su fecha de modificación cae dentro, pero no
        // cuenta.
        insertar(&lib, "Originales/sin-fecha.jpg", None, 0, false);

        let vista = View::Range { desde, hasta };
        let nombres: Vec<_> = lib
            .view_page(vista, None, 100)
            .unwrap()
            .photos
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(nombres, ["dentro.jpg", "primera.jpg"]);
    }

    #[test]
    fn rango_y_recientes_se_serializan() {
        let v: View = serde_json::from_str(r#"{"rango":{"desde":10,"hasta":20}}"#).unwrap();
        assert_eq!(
            v,
            View::Range {
                desde: 10,
                hasta: 20
            }
        );
        assert_eq!(
            serde_json::to_string(&View::Collection(Collection::Recent)).unwrap(),
            r#"{"coleccion":"recientes"}"#
        );
    }

    // --- Archivos grandes (spec 028) ---

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;

    /// Una biblioteca con un archivo por tamaño, en ese orden de ids
    /// (1, 2, ...), todos con la misma fecha.
    fn con_tamanos(tamanos: &[u64]) -> (tempfile::TempDir, Library) {
        let (dir, lib) = library(&[]);
        for (i, t) in tamanos.iter().enumerate() {
            lib.conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, imported_at)
                     VALUES (?1, ?2, ?3, 0)",
                    params![format!("Originales/{}.jpg", i + 1), t, OCT_2026],
                )
                .unwrap();
        }
        (dir, lib)
    }

    const GRANDES: View = View::Collection(Collection::Large);

    fn ids_grandes(lib: &Library) -> Vec<i64> {
        lib.view_page(GRANDES, None, 100)
            .unwrap()
            .photos
            .into_iter()
            .map(|p| p.id)
            .collect()
    }

    #[test]
    fn grandes_desde_10_mib_justos() {
        let (_d, lib) = con_tamanos(&[LARGE_FILE_BYTES - 1, LARGE_FILE_BYTES, 1, 3 * GIB]);
        assert_eq!(ids_grandes(&lib), [4, 2]);
        let pagina = lib.view_page(GRANDES, None, 100).unwrap();
        let tamanos: Vec<u64> = pagina.photos.iter().map(|p| p.size_bytes).collect();
        assert_eq!(tamanos, [3 * GIB, LARGE_FILE_BYTES]);
        // En esta colección, `date` es el tamaño.
        assert_eq!(pagina.photos[0].date, (3 * GIB) as i64);
        assert_eq!(LARGE_FILE_BYTES, 10_485_760);
        assert_eq!(Collection::ALL.last(), Some(&Collection::Large));
    }

    #[test]
    fn grandes_sin_archivadas_ni_papelera() {
        let (_d, lib) = con_tamanos(&[20 * MIB, 30 * MIB, 40 * MIB]);
        lib.conn
            .execute("UPDATE photos SET archived_at = 1 WHERE id = 2", [])
            .unwrap();
        lib.conn
            .execute("UPDATE photos SET trashed_at = 1 WHERE id = 3", [])
            .unwrap();
        assert_eq!(ids_grandes(&lib), [1]);
        let meses = lib.view_months(GRANDES).unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 1);
        let scope = crate::selection::Scope::View(GRANDES);
        assert_eq!(lib.select_all(scope).unwrap(), [1]);
    }

    #[test]
    fn grandes_saca_todos_los_miembros_de_una_pila() {
        let (_d, mut lib) = con_tamanos(&[50 * MIB, 40 * MIB, 30 * MIB, MIB]);
        lib.stack_photos(&[1, 2, 3, 4]).unwrap();
        // Tres miembros de 10 MiB o más, aunque dos estén escondidos; el
        // pequeño no sale.
        assert_eq!(ids_grandes(&lib), [1, 2, 3]);
        let meses = lib.view_months(GRANDES).unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 3);
        let scope = crate::selection::Scope::View(GRANDES);
        assert_eq!(lib.select_all(scope).unwrap(), [1, 2, 3]);
    }

    #[test]
    fn grandes_paginan_por_tamano_e_id_sin_repetir_ni_saltar() {
        // Tamaños repetidos: a igual tamaño, el id más alto primero.
        let tamanos = [
            20 * MIB,
            GIB,
            20 * MIB,
            200 * MIB,
            20 * MIB,
            GIB,
            15 * MIB,
            200 * MIB,
            MIB,
        ];
        let (_d, lib) = con_tamanos(&tamanos);
        let mut vistos = Vec::new();
        let mut cursor = None;
        let mut paginas = 0;
        loop {
            let pagina = lib.view_page(GRANDES, cursor, 2).unwrap();
            assert!(pagina.photos.len() <= 2);
            vistos.extend(pagina.photos.iter().map(|p| p.id));
            paginas += 1;
            match pagina.next {
                Some(next) => {
                    let ultima = pagina.photos.last().unwrap();
                    assert_eq!(next.date, ultima.size_bytes as i64);
                    cursor = Some(next);
                }
                None => break,
            }
        }
        assert_eq!(vistos, [6, 2, 8, 4, 5, 3, 1, 7]);
        assert_eq!(paginas, 4);
        assert_eq!(ids_grandes(&lib), vistos);
    }

    #[test]
    fn grandes_van_por_tramos_de_tamano() {
        let (_d, lib) = con_tamanos(&[
            2 * GIB,
            GIB,
            GIB - 1,
            100 * MIB,
            100 * MIB - 1,
            LARGE_FILE_BYTES,
        ]);
        let meses: Vec<(String, u64)> = lib
            .view_months(GRANDES)
            .unwrap()
            .into_iter()
            .map(|m| (m.month, m.photos))
            .collect();
        assert_eq!(
            meses,
            [("t3".into(), 2), ("t2".into(), 2), ("t1".into(), 2)]
        );
        let pagina = lib.view_page(GRANDES, None, 100).unwrap();
        let tramos: Vec<(&str, &str)> = pagina
            .photos
            .iter()
            .map(|p| (p.month.as_str(), p.day.as_str()))
            .collect();
        assert_eq!(
            tramos,
            [
                ("t3", "t3"),
                ("t3", "t3"),
                ("t2", "t2"),
                ("t2", "t2"),
                ("t1", "t1"),
                ("t1", "t1"),
            ]
        );
        // Seleccionar «todo el día» es seleccionar el tramo.
        let scope = crate::selection::Scope::View(GRANDES);
        assert_eq!(lib.select_day(scope, "t2").unwrap(), [3, 4]);
        // Y el rango de `Mayús` + clic va por tamaño e id.
        let cursor = |p: &crate::timeline::GridPhoto| crate::timeline::TimelineCursor {
            date: p.date,
            id: p.id,
        };
        assert_eq!(
            lib.select_range(scope, cursor(&pagina.photos[4]), cursor(&pagina.photos[1]))
                .unwrap(),
            [2, 3, 4, 5]
        );
    }

    #[test]
    fn grandes_solo_con_los_tramos_que_tienen_fotos() {
        let (_d, lib) = con_tamanos(&[20 * MIB, 5 * GIB, 30 * MIB]);
        let meses: Vec<(String, u64)> = lib
            .view_months(GRANDES)
            .unwrap()
            .into_iter()
            .map(|m| (m.month, m.photos))
            .collect();
        assert_eq!(meses, [("t3".into(), 1), ("t1".into(), 2)]);
    }

    #[test]
    fn las_demas_vistas_siguen_por_meses_y_llevan_el_tamano() {
        let (_d, lib) = con_tamanos(&[20 * MIB]);
        let foto = &lib.view_page(View::Photos, None, 10).unwrap().photos[0];
        assert_eq!(foto.month, "2026-10");
        assert_eq!(foto.size_bytes, 20 * MIB);
    }

    #[test]
    fn grandes_se_serializa_como_coleccion() {
        assert_eq!(
            serde_json::to_string(&GRANDES).unwrap(),
            r#"{"coleccion":"grandes"}"#
        );
        let v: View = serde_json::from_str(r#"{"coleccion":"grandes"}"#).unwrap();
        assert_eq!(v, GRANDES);
    }
}
