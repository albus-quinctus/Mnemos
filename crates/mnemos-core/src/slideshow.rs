//! Lista de fotos para el pase de diapositivas (spec 028).
//!
//! El pase no pide páginas: recibe de una vez las fotos de la vista o de la
//! búsqueda, en el mismo orden que la cuadrícula, con lo justo para pedir
//! cada imagen. Los vídeos se saltan.

use rusqlite::params_from_iter;
use rusqlite::types::Value;
use serde::Serialize;

use crate::error::Result;
use crate::library::Library;
use crate::search::SearchQuery;
use crate::timeline::{Filter, View};

/// Diapositivas como máximo en un pase.
pub const MAX_SLIDES: usize = 100_000;

/// Una foto del pase: su id y la versión de la edición que se ve (spec 009),
/// o `None` si se ve el original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Slide {
    pub id: i64,
    pub edit_version: Option<u32>,
}

impl Library {
    /// Fotos de `view` para el pase: las mismas tarjetas que
    /// [`Library::view_page`], en su orden, sin vídeos y como mucho
    /// [`MAX_SLIDES`].
    pub fn slides(&self, view: View) -> Result<Vec<Slide>> {
        if let View::Stack(stack) = view {
            // Como la vista de una pila: la portada (la única con
            // `stack_hidden = 0`) primero y luego las demás por fecha.
            let filter = Filter {
                sql: " AND stack_id = ?".to_owned(),
                params: vec![Value::from(stack)],
                ascending: true,
                ..Filter::default()
            };
            return self.query_slides(&filter, "stack_hidden ASC, ", MAX_SLIDES);
        }
        self.slides_where(&view.filter())
    }

    /// Resultados de la búsqueda para el pase, en el orden de
    /// [`Library::search_page`], sin vídeos y como mucho [`MAX_SLIDES`].
    pub fn search_slides(&self, query: &SearchQuery) -> Result<Vec<Slide>> {
        match self.search_filter(query)? {
            Some(filter) => self.slides_where(&filter),
            None => Ok(Vec::new()),
        }
    }

    /// Fotos que cumplen `filter`, en su orden, sin vídeos y como mucho
    /// [`MAX_SLIDES`], en una sola consulta.
    pub(crate) fn slides_where(&self, filter: &Filter) -> Result<Vec<Slide>> {
        self.query_slides(filter, "", MAX_SLIDES)
    }

    /// Como [`Library::slides_where`], con un orden previo (`prefix`, que
    /// acaba en coma) y un límite a elegir.
    fn query_slides(&self, filter: &Filter, prefix: &str, limit: usize) -> Result<Vec<Slide>> {
        let dir = if filter.ascending { "ASC" } else { "DESC" };
        let order = filter.order;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, edit_version FROM photos
             WHERE media_kind = 'foto' {}
             ORDER BY {prefix}{order} {dir}, id {dir}
             LIMIT ?",
            filter.sql
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let params = filter.params.iter().cloned().chain([Value::from(limit)]);
        let slides = stmt
            .query_map(params_from_iter(params), |r| {
                Ok(Slide {
                    id: r.get(0)?,
                    edit_version: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(slides)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use super::*;
    use crate::timeline::TimelineCursor;

    /// 2026-10-13 12:00 en hora de pared.
    const BASE: i64 = 1_791_892_800;

    /// Biblioteca con `n` fotos, de la más antigua (id 1) a la más reciente,
    /// separadas una hora. Las fotos con id múltiplo de 5 son vídeos; las de
    /// id múltiplo de 7, editadas (versión 2). Las fotos 3 y 4 tienen la misma
    /// fecha, para comprobar el desempate por id.
    fn library(n: i64) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for i in 1..=n {
            let fecha = BASE + if i == 4 { 3 } else { i } * 3600;
            let rel = format!("Originales/2026/10/IMG_{i:04}.jpg");
            lib.conn
                .execute(
                    "INSERT INTO photos (id, rel_path, size_bytes, modified_at, taken_at,
                                         taken_local, imported_at, media_kind, edit_version)
                     VALUES (?1, ?2, 1, ?3, ?3, ?3, 0, ?4, ?5)",
                    params![
                        i,
                        rel,
                        fecha,
                        if i % 5 == 0 { "video" } else { "foto" },
                        (i % 7 == 0).then_some(2),
                    ],
                )
                .unwrap();
            lib.conn
                .execute(
                    "INSERT INTO photo_search (rowid, rel_path, tags) VALUES (?1, ?2, '')",
                    params![i, rel],
                )
                .unwrap();
        }
        (dir, lib)
    }

    /// Las fotos (sin vídeos) de `view` recorriendo `view_page` página a
    /// página, de 3 en 3.
    fn por_paginas(lib: &Library, view: View) -> Vec<Slide> {
        let mut slides = Vec::new();
        let mut after: Option<TimelineCursor> = None;
        loop {
            let page = lib.view_page(view, after, 3).unwrap();
            slides.extend(
                page.photos
                    .iter()
                    .filter(|p| p.media_kind == "foto")
                    .map(|p| Slide {
                        id: p.id,
                        edit_version: p.edit_version,
                    }),
            );
            match page.next {
                Some(next) => after = Some(next),
                None => return slides,
            }
        }
    }

    fn ids(slides: &[Slide]) -> Vec<i64> {
        slides.iter().map(|s| s.id).collect()
    }

    fn pila(lib: &mut Library, ids: &[i64]) -> i64 {
        lib.stack_photos(ids).unwrap();
        lib.conn
            .query_row("SELECT stack_id FROM photos WHERE id = ?1", [ids[0]], |r| {
                r.get(0)
            })
            .unwrap()
    }

    #[test]
    fn fotos_en_el_orden_de_la_vista_sin_videos() {
        let (_dir, lib) = library(20);
        let slides = lib.slides(View::Photos).unwrap();
        assert_eq!(slides, por_paginas(&lib, View::Photos));
        assert_eq!(
            ids(&slides),
            [19, 18, 17, 16, 14, 13, 12, 11, 9, 8, 7, 6, 4, 3, 2, 1]
        );
        assert_eq!(slides[4].edit_version, Some(2));
        assert_eq!(slides[0].edit_version, None);
    }

    #[test]
    fn album_y_rango_en_el_orden_de_la_vista() {
        let (_dir, mut lib) = library(20);
        let album = lib.create_album("Viaje").unwrap();
        lib.add_to_album(album, &[2, 3, 4, 5, 10, 14, 15, 18])
            .unwrap();
        let vista = View::Album(album);
        let slides = lib.slides(vista).unwrap();
        assert_eq!(slides, por_paginas(&lib, vista));
        assert_eq!(ids(&slides), [18, 14, 4, 3, 2]);

        // Rango de la foto 6 a la 12 (sin la 12): `desde` y `hasta` son
        // instantes que se pasan a hora local.
        let instante = |wall: i64| -> i64 {
            lib.conn
                .query_row(
                    "SELECT ?1 - (unixepoch(?1, 'unixepoch', 'localtime') - ?1)",
                    [wall],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let vista = View::Range {
            desde: instante(BASE + 6 * 3600),
            hasta: instante(BASE + 12 * 3600),
        };
        let slides = lib.slides(vista).unwrap();
        assert_eq!(slides, por_paginas(&lib, vista));
        assert_eq!(ids(&slides), [11, 9, 8, 7, 6]);
    }

    #[test]
    fn pila_portada_primero_y_solo_la_portada_en_fotos() {
        let (_dir, mut lib) = library(20);
        let stack = pila(&mut lib, &[6, 8, 9, 11]);
        // La portada se cambia a una que no es la más antigua, para que el
        // orden de la vista de la pila se note.
        lib.conn
            .execute_batch(&format!(
                "UPDATE stacks SET cover_id = 9 WHERE id = {stack};
                 UPDATE photos SET stack_hidden = (id <> 9) WHERE stack_id = {stack};"
            ))
            .unwrap();

        let vista = View::Stack(stack);
        let slides = lib.slides(vista).unwrap();
        assert_eq!(slides, por_paginas(&lib, vista));
        assert_eq!(ids(&slides), [9, 6, 8, 11]);

        let fotos = lib.slides(View::Photos).unwrap();
        assert_eq!(fotos, por_paginas(&lib, View::Photos));
        assert!(ids(&fotos).contains(&9));
        for oculta in [6, 8, 11] {
            assert!(!ids(&fotos).contains(&oculta), "{oculta}");
        }
        // Una pila que no existe no tiene fotos.
        assert!(lib.slides(View::Stack(999)).unwrap().is_empty());
    }

    #[test]
    fn la_papelera_no_sale() {
        let (_dir, mut lib) = library(10);
        let album = lib.create_album("Viaje").unwrap();
        lib.add_to_album(album, &[1, 2, 3]).unwrap();
        lib.send_to_trash(&[2, 8]).unwrap();
        for vista in [View::Photos, View::Album(album)] {
            let slides = ids(&lib.slides(vista).unwrap());
            assert!(!slides.contains(&2) && !slides.contains(&8), "{vista:?}");
        }
        assert_eq!(ids(&lib.slides(View::Album(album)).unwrap()), [3, 1]);
        let busqueda = ids(&lib.search_slides(&SearchQuery::parse("img")).unwrap());
        assert!(!busqueda.contains(&2) && !busqueda.contains(&8));
    }

    #[test]
    fn busqueda_en_el_orden_de_los_resultados() {
        let (_dir, lib) = library(20);
        let query = SearchQuery::parse("img_001");
        let slides = lib.search_slides(&query).unwrap();
        let mut esperado = Vec::new();
        let mut after = None;
        loop {
            let page = lib.search_page(&query, after, 3).unwrap();
            esperado.extend(
                page.photos
                    .iter()
                    .filter(|p| p.media_kind == "foto")
                    .map(|p| p.id),
            );
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        assert_eq!(ids(&slides), esperado);
        assert_eq!(ids(&slides), [19, 18, 17, 16, 14, 13, 12, 11]);

        // Un mes sin año del que no hay fotos: sin filtro, lista vacía.
        assert!(
            lib.search_slides(&SearchQuery::parse("febrero"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn como_mucho_el_limite() {
        let (_dir, lib) = library(20);
        let filter = View::Photos.filter();
        let slides = lib.query_slides(&filter, "", 5).unwrap();
        assert_eq!(ids(&slides), [19, 18, 17, 16, 14]);
        assert_eq!(MAX_SLIDES, 100_000);
    }
}
