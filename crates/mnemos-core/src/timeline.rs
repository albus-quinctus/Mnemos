//! Fotos en orden cronológico para la cuadrícula (spec 002).
//!
//! La interfaz nunca pide todas las fotos: primero los meses con su número de
//! fotos, para reservar el alto de la cuadrícula, y después las fotos por
//! páginas. La paginación va por cursor (fecha e id de la última foto), así que
//! cada página cuesta lo mismo aunque la biblioteca tenga 100 000 fotos.

use rusqlite::types::Value;
use rusqlite::{OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::collections::Collection;
use crate::error::Result;
use crate::library::Library;
use crate::live::{LiveBadge, LiveKind};
use crate::stacks::StackKind;

/// Fotos por página como máximo, pida lo que pida la interfaz.
pub const MAX_PAGE: u32 = 1000;

/// Fecha por la que se ordena: la hora local de captura o, si falta, la de
/// modificación (spec 022). Son segundos de pared leídos como UTC: su día y
/// su mes salen sin 'localtime' (ver [`wall_sql`]).
pub(crate) const DATE: &str = "taken_local";

/// Expresión SQL con la hora de pared (segundos leídos como UTC) de la fecha
/// por la que ordena una vista: [`DATE`] ya lo es; un instante como
/// `trashed_at` se pasa a hora local con la zona del equipo.
pub(crate) fn wall_sql(order: &str) -> String {
    if order == DATE {
        DATE.to_owned()
    } else {
        format!("unixepoch({order}, 'unixepoch', 'localtime')")
    }
}

/// Cómo se agrupa la cuadrícula: las cabeceras de mes y día o los tramos de
/// tamaño de «Archivos grandes» (spec 028).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Sections {
    /// Por el mes y el día de la columna por la que se ordena (ver
    /// [`wall_sql`]).
    #[default]
    Date,
    /// Por tramos de `size_bytes`: `"t3"` (1 GiB o más), `"t2"` (100 MiB o
    /// más) y `"t1"` (el resto). Se ordenan bien como texto.
    Size,
}

/// Tramo de tamaño de una foto, en SQL: ver [`Sections::Size`].
const SIZE_SECTION: &str = "CASE WHEN size_bytes >= 1073741824 THEN 't3' \
     WHEN size_bytes >= 104857600 THEN 't2' ELSE 't1' END";

/// Condición extra sobre `photos` para una vista o la búsqueda: un trozo de
/// SQL que empieza por `AND`, con parámetros anónimos (`?`), sus valores, la
/// columna por la que se ordena y cómo se agrupa.
#[derive(Debug)]
pub(crate) struct Filter {
    pub sql: String,
    pub params: Vec<Value>,
    /// `DATE` en casi todas las vistas. La Papelera va por la fecha en que se
    /// envió cada foto (`trashed_at`), «Añadidas recientemente» por la de
    /// importación y «Archivos grandes» por `size_bytes`.
    pub order: &'static str,
    /// Del más antiguo al más reciente, con el cursor al revés: solo la vista
    /// de una pila ([`View::Stack`]). Las demás van de lo más reciente a lo
    /// más antiguo.
    pub ascending: bool,
    /// Qué son `GridPhoto::month` y `GridPhoto::day` y qué cuenta
    /// `view_months`.
    pub sections: Sections,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            sql: String::new(),
            params: Vec::new(),
            order: DATE,
            ascending: false,
            sections: Sections::Date,
        }
    }
}

impl Filter {
    /// Expresión SQL del grupo grande de la cuadrícula: el mes (`"2026-10"`)
    /// o el tramo de tamaño.
    pub(crate) fn month_sql(&self) -> String {
        match self.sections {
            Sections::Date => format!("strftime('%Y-%m', {}, 'unixepoch')", wall_sql(self.order)),
            Sections::Size => SIZE_SECTION.to_owned(),
        }
    }

    /// Expresión SQL de la cabecera de la cuadrícula: el día
    /// (`"2026-10-12"`) o el tramo de tamaño.
    pub(crate) fn day_sql(&self) -> String {
        match self.sections {
            Sections::Date => format!(
                "strftime('%Y-%m-%d', {}, 'unixepoch')",
                wall_sql(self.order)
            ),
            Sections::Size => SIZE_SECTION.to_owned(),
        }
    }

    /// Una tarjeta por pila: solo las portadas y las fotos sueltas (spec 023).
    /// Para Fotos, Archivo y Papelera, donde cada foto va con su pila. Sin
    /// los vídeos de las Live Photos, que van con su foto (spec 025).
    pub(crate) fn covers(mut self) -> Self {
        self.sql
            .push_str(" AND stack_hidden = 0 AND live_photo_id IS NULL");
        self
    }

    /// Una tarjeta por pila con alguna foto que cumpla la condición: sale la
    /// portada de cada pila (o la foto suelta) si cumple cualquier miembro. La
    /// condición previa se evalúa sobre las fotos (`m`), así que sus columnas
    /// van sin nombre de tabla y sus parámetros aparecen una sola vez. Como
    /// en [`Filter::covers`], sin los vídeos de las Live Photos.
    pub(crate) fn cards(mut self) -> Self {
        // El `+` delante de `id` evita que SQLite parta de la lista y busque
        // cada foto por su id: así la consulta sigue el índice de la vista y
        // conserva el orden sin ordenar aparte.
        self.sql = format!(
            " AND stack_hidden = 0 AND live_photo_id IS NULL AND +id IN (SELECT coalesce(\
             (SELECT cover_id FROM stacks s WHERE s.id = m.stack_id), m.id) \
             FROM photos m WHERE 1 {})",
            self.sql
        );
        self
    }
}

/// Vistas de la línea de tiempo (spec 006). Todas usan la misma cuadrícula,
/// el mismo orden y el mismo cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum View {
    /// La biblioteca sin las fotos archivadas. Ninguna vista incluye las
    /// fotos de la Papelera (spec 015).
    #[default]
    #[serde(rename = "fotos")]
    Photos,
    /// Las favoritas, archivadas o no.
    #[serde(rename = "favoritos")]
    Favorites,
    /// Solo las archivadas.
    #[serde(rename = "archivo")]
    Archive,
    /// Solo las de la Papelera (spec 015), por la fecha en que se enviaron:
    /// en esta vista, `GridPhoto::date` es esa fecha.
    #[serde(rename = "papelera")]
    Trash,
    /// Las fotos de una etiqueta, archivadas o no (spec 016).
    #[serde(rename = "etiqueta")]
    Tag(i64),
    /// Las fotos de un álbum, archivadas o no (spec 014).
    #[serde(rename = "album")]
    Album(i64),
    /// Una colección automática de Explorar, sin archivadas (spec 021).
    #[serde(rename = "coleccion")]
    Collection(Collection),
    /// Las fotos de un lugar (spec 026), sin archivadas ni Papelera.
    #[serde(rename = "lugar")]
    Place(i64),
    /// Las fotos con fecha de captura en `[desde, hasta)`, sin archivadas: un
    /// recuerdo de Explorar (spec 021). `desde` y `hasta` son instantes (las
    /// medianoches del equipo) y se comparan con la hora local de captura
    /// (spec 022). Las fotos sin fecha de captura no salen.
    #[serde(rename = "rango")]
    Range { desde: i64, hasta: i64 },
    /// Las fotos de una pila (spec 023): la portada primero y luego las demás
    /// por fecha, como [`Library::stack_members`]. Sin la regla de pilas ni
    /// filtro de archivadas o Papelera: enseña todos los miembros.
    #[serde(rename = "pila")]
    Stack(i64),
    /// Las fotos que están directamente en una carpeta de `Originales/` (spec
    /// 028), por su id en `folders`; archivadas o no, como Álbumes.
    #[serde(rename = "carpeta")]
    Folder(i64),
    /// Las fotos que estaban directamente en una carpeta del origen de una
    /// importación (spec 028), por su id en `source_folders`; archivadas o no.
    #[serde(rename = "carpeta_origen")]
    SourceFolder(i64),
}

impl View {
    /// Condición de la vista. Las de la spec 006 son SQL fijo, sin
    /// parámetros, y repiten la de su índice parcial (migración 0014) para que
    /// SQLite lo use. La de una etiqueta usa el índice `photo_tags_tag`. Ninguna
    /// enseña las fotos de la papelera.
    pub(crate) fn filter(self) -> Filter {
        match self {
            // Los miembros de una pila salen todos, sin la regla de pilas, y
            // en «Archivos grandes» cada archivo cuenta por separado.
            View::Stack(_) | View::Collection(Collection::Large) => self.base_filter(),
            View::Photos | View::Archive | View::Trash => self.base_filter().covers(),
            _ => self.base_filter().cards(),
        }
    }

    /// Condición de la vista sin la regla de pilas.
    fn base_filter(self) -> Filter {
        let (sql, order) = match self {
            View::Photos => (" AND archived_at IS NULL AND trashed_at IS NULL", DATE),
            View::Favorites => (" AND favorite = 1 AND trashed_at IS NULL", DATE),
            View::Archive => (" AND archived_at IS NOT NULL AND trashed_at IS NULL", DATE),
            View::Trash => (" AND trashed_at IS NOT NULL", "trashed_at"),
            View::Tag(tag) => {
                return Filter {
                    sql: " AND trashed_at IS NULL AND id IN (SELECT photo_id FROM photo_tags WHERE tag_id = ?)"
                        .to_owned(),
                    params: vec![Value::from(tag)],
                    order: DATE,
                    ascending: false,
                    sections: Sections::Date,
                };
            }
            View::Album(album) => {
                return Filter {
                    sql: " AND trashed_at IS NULL \
                          AND id IN (SELECT photo_id FROM album_photos WHERE album_id = ?)"
                        .to_owned(),
                    params: vec![Value::from(album)],
                    order: DATE,
                    ascending: false,
                    sections: Sections::Date,
                };
            }
            View::Stack(stack) => {
                return Filter {
                    sql: " AND stack_id = ? AND live_photo_id IS NULL".to_owned(),
                    params: vec![Value::from(stack)],
                    order: DATE,
                    ascending: true,
                    sections: Sections::Date,
                };
            }
            View::Folder(folder) => {
                return Filter {
                    sql: " AND trashed_at IS NULL AND folder_id = ?".to_owned(),
                    params: vec![Value::from(folder)],
                    ..Filter::default()
                };
            }
            View::SourceFolder(folder) => {
                return Filter {
                    sql: " AND trashed_at IS NULL AND source_folder_id = ?".to_owned(),
                    params: vec![Value::from(folder)],
                    ..Filter::default()
                };
            }
            View::Collection(collection) => return collection.filter(),
            View::Place(place) => {
                return Filter {
                    sql: " AND archived_at IS NULL AND trashed_at IS NULL AND place_id = ?"
                        .to_owned(),
                    params: vec![Value::from(place)],
                    order: DATE,
                    ascending: false,
                    sections: Sections::Date,
                };
            }
            View::Range { desde, hasta } => {
                return Filter {
                    sql:
                        " AND archived_at IS NULL AND trashed_at IS NULL AND taken_at IS NOT NULL \
                          AND taken_local >= unixepoch(?, 'unixepoch', 'localtime') \
                          AND taken_local < unixepoch(?, 'unixepoch', 'localtime')"
                            .to_owned(),
                    params: vec![Value::from(desde), Value::from(hasta)],
                    order: DATE,
                    ascending: false,
                    sections: Sections::Date,
                };
            }
        };
        Filter {
            sql: sql.to_owned(),
            params: Vec::new(),
            order,
            ascending: false,
            sections: Sections::Date,
        }
    }
}

/// Un mes con fotos, en hora local: `"2026-10"`. En «Archivos grandes»
/// (spec 028), un tramo de tamaño: `"t3"`, `"t2"` o `"t1"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Month {
    pub month: String,
    pub photos: u64,
}

/// Lo que la cuadrícula necesita de cada foto. Las dimensiones ya tienen en
/// cuenta la orientación; faltan si no se pudieron leer de la cabecera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GridPhoto {
    pub id: i64,
    /// Nombre del archivo, sin carpetas, para el marcador "Sin vista previa".
    pub name: String,
    /// Mes en que la agrupa la cuadrícula, `"2024-07"`, o su tramo de tamaño
    /// en «Archivos grandes» (ver `day`).
    pub month: String,
    /// Día en que la agrupa la cuadrícula, `"2024-07-14"`: el de la hora local
    /// de captura (spec 022) o, en la Papelera, el del envío en la zona del
    /// equipo. En «Archivos grandes» (spec 028) es el tramo de tamaño:
    /// `"t3"` (1 GiB o más), `"t2"` (100 MiB o más) o `"t1"` (el resto).
    pub day: String,
    /// Valor por el que se ordena la vista, para el cursor y los rangos de la
    /// selección: la hora local de captura en segundos leídos como UTC
    /// ([`DATE`]), en la Papelera el instante del envío y en «Archivos
    /// grandes» el tamaño en bytes. No es un instante que se pueda mostrar
    /// con la zona del equipo: para eso está `day`.
    pub date: i64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// La miniatura no se pudo generar: la cuadrícula muestra el marcador
    /// "Sin vista previa" en vez de esperarla.
    pub thumbnail_failed: bool,
    /// Está en Favoritos: la cuadrícula muestra la estrella.
    pub favorite: bool,
    /// Está archivada: en la búsqueda se marca con una caja.
    pub archived: bool,
    /// Versión de la edición que se ve (spec 009), o `None` si se ve el
    /// original. Con edición, `width` y `height` son los de la foto editada.
    pub edit_version: Option<u32>,
    /// `"foto"` o `"video"` (spec 019).
    pub media_kind: String,
    /// Duración de un vídeo en milisegundos, si se conoce.
    pub duration_ms: Option<u64>,
    /// Tamaño del original en bytes.
    pub size_bytes: u64,
    /// La tarjeta es la portada de una pila (spec 023).
    pub stack: Option<StackBadge>,
    /// Lo que encontró la última comprobación de la biblioteca (spec 022):
    /// `"danada"`, `"falta"` o `None`.
    pub verify_problem: Option<String>,
    /// La foto se mueve (spec 025): lleva un clip incrustado o un vídeo
    /// emparejado. `None` en las demás y en las que el usuario separó.
    pub live: Option<LiveBadge>,
}

/// La pila a la que representa una tarjeta: su número, cuántas fotos tiene y
/// de dónde salió.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StackBadge {
    pub id: i64,
    pub photos: u64,
    pub kind: StackKind,
}

/// Dónde sigue la página siguiente: justo después de esta foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineCursor {
    /// El valor por el que ordena la vista, como `GridPhoto::date`: una
    /// fecha o, en «Archivos grandes», el tamaño en bytes.
    pub date: i64,
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TimelinePage {
    pub photos: Vec<GridPhoto>,
    /// `None` cuando ya no quedan fotos.
    pub next: Option<TimelineCursor>,
}

impl Library {
    /// Meses con fotos de la vista Fotos (sin archivadas), del más reciente
    /// al más antiguo.
    pub fn timeline_months(&self) -> Result<Vec<Month>> {
        self.view_months(View::Photos)
    }

    /// Hasta `limit` fotos de la vista Fotos a partir de `after` (o desde la
    /// más reciente).
    pub fn timeline_page(&self, after: Option<TimelineCursor>, limit: u32) -> Result<TimelinePage> {
        self.view_page(View::Photos, after, limit)
    }

    /// Meses con fotos de `view`, del más reciente al más antiguo.
    pub fn view_months(&self, view: View) -> Result<Vec<Month>> {
        self.months_where(&view.filter())
    }

    /// Hasta `limit` fotos de `view` a partir de `after`.
    pub fn view_page(
        &self,
        view: View,
        after: Option<TimelineCursor>,
        limit: u32,
    ) -> Result<TimelinePage> {
        if let View::Stack(stack) = view {
            return self.stack_page(stack, after, limit);
        }
        self.page_where(&view.filter(), after, limit)
    }

    /// Página de la vista de una pila: la portada se antepone en la primera
    /// página y el resto (`stack_hidden = 1`) va por fecha ascendente. Como la
    /// portada no está entre las demás, un cursor con su id significa «la
    /// portada ya se ha enseñado: sigue desde la primera de las demás». Una
    /// pila que no existe no tiene fotos.
    fn stack_page(
        &self,
        stack: i64,
        after: Option<TimelineCursor>,
        limit: u32,
    ) -> Result<TimelinePage> {
        let empty = || TimelinePage {
            photos: Vec::new(),
            next: None,
        };
        let cover: Option<i64> = self
            .conn
            .query_row("SELECT cover_id FROM stacks WHERE id = ?1", [stack], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(cover) = cover else {
            return Ok(empty());
        };
        let rest = Filter {
            sql: " AND stack_id = ? AND stack_hidden = 1 AND live_photo_id IS NULL".to_owned(),
            params: vec![Value::from(stack)],
            order: DATE,
            ascending: true,
            sections: Sections::Date,
        };
        let limit = limit.clamp(1, MAX_PAGE);
        match after {
            Some(c) if c.id != cover => self.page_where(&rest, Some(c), limit),
            Some(_) => self.page_where(&rest, None, limit),
            None => {
                let first = Filter {
                    sql: " AND stack_id = ? AND stack_hidden = 0 AND live_photo_id IS NULL"
                        .to_owned(),
                    params: vec![Value::from(stack)],
                    order: DATE,
                    ascending: true,
                    sections: Sections::Date,
                };
                let mut page = self.page_where(&first, None, 1)?;
                if limit == 1 {
                    // Solo cabe la portada: sigue «después de la portada» si
                    // la pila tiene más fotos.
                    let more = self.page_where(&rest, None, 1)?;
                    page.next = page
                        .photos
                        .last()
                        .filter(|_| !more.photos.is_empty())
                        .map(|p| TimelineCursor {
                            date: p.date,
                            id: p.id,
                        });
                    return Ok(page);
                }
                let tail = self.page_where(&rest, None, limit - 1)?;
                page.photos.extend(tail.photos);
                page.next = tail.next;
                Ok(page)
            }
        }
    }

    pub(crate) fn months_where(&self, filter: &Filter) -> Result<Vec<Month>> {
        // Los tramos de tamaño se ordenan como texto igual que los meses.
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {month} AS month, count(*)
             FROM photos WHERE 1 {} GROUP BY month ORDER BY month {dir}",
            filter.sql,
            dir = if filter.ascending { "ASC" } else { "DESC" },
            month = filter.month_sql()
        ))?;
        let months = stmt
            .query_map(params_from_iter(&filter.params), |r| {
                Ok(Month {
                    month: r.get(0)?,
                    photos: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(months)
    }

    pub(crate) fn page_where(
        &self,
        filter: &Filter,
        after: Option<TimelineCursor>,
        limit: u32,
    ) -> Result<TimelinePage> {
        let limit = limit.clamp(1, MAX_PAGE);
        let (cmp, dir, start) = if filter.ascending {
            (">", "ASC", i64::MIN)
        } else {
            ("<", "DESC", i64::MAX)
        };
        let (date, id) = after.map_or((start, start), |c| (c.date, c.id));
        let order = filter.order;
        // Se pide una de más para saber si hay página siguiente.
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, {order}, {month},
                    width, height, coalesce(orientation, 1),
                    content_hash IN (SELECT content_hash FROM thumbnail_failures),
                    rel_path, favorite, archived_at IS NOT NULL, edit_version, content_hash,
                    media_kind, duration_ms, {day},
                    stack_id,
                    (SELECT count(*) FROM photos p WHERE p.stack_id = photos.stack_id),
                    (SELECT kind FROM stacks s WHERE s.id = photos.stack_id),
                    verify_problem,
                    motion_length IS NOT NULL AND live_manual = 0,
                    (SELECT v.id FROM photos v WHERE v.live_photo_id = photos.id LIMIT 1),
                    size_bytes
             FROM photos
             WHERE ({order}, id) {cmp} (?, ?) {}
             ORDER BY {order} {dir}, id {dir}
             LIMIT ?",
            filter.sql,
            month = filter.month_sql(),
            day = filter.day_sql()
        ))?;
        let params = [Value::from(date), Value::from(id)]
            .into_iter()
            .chain(filter.params.iter().cloned())
            .chain([Value::from(i64::from(limit) + 1)]);
        let mut photos = stmt
            .query_map(params_from_iter(params), |r| {
                let (w, h): (Option<u32>, Option<u32>) = (r.get(3)?, r.get(4)?);
                let orientation: u16 = r.get(5)?;
                let (width, height) = if mnemos_imaging::swaps_dimensions(orientation) {
                    (h, w)
                } else {
                    (w, h)
                };
                let rel_path: String = r.get(7)?;
                let edit_version: Option<u32> = r.get(10)?;
                let hash: Option<String> = r.get(11)?;
                let stack = match r.get::<_, Option<i64>>(15)? {
                    Some(id) => {
                        let kind: String = r.get(17)?;
                        Some(StackBadge {
                            id,
                            photos: r.get(16)?,
                            kind: StackKind::from_sql(&kind)?,
                        })
                    }
                    None => None,
                };
                let embedded: bool = r.get(19)?;
                let video_id: Option<i64> = r.get(20)?;
                let live = match (embedded, video_id) {
                    (true, _) => Some(LiveKind::Embedded),
                    (false, Some(_)) => Some(LiveKind::Paired),
                    (false, None) => None,
                }
                .map(|kind| LiveBadge { kind, video_id });
                let photo = GridPhoto {
                    id: r.get(0)?,
                    name: rel_path.rsplit('/').next().unwrap_or_default().to_owned(),
                    date: r.get(1)?,
                    month: r.get(2)?,
                    day: r.get(14)?,
                    width,
                    height,
                    thumbnail_failed: r.get(6)?,
                    favorite: r.get(8)?,
                    archived: r.get(9)?,
                    edit_version,
                    media_kind: r.get(12)?,
                    duration_ms: r.get(13)?,
                    stack,
                    verify_problem: r.get(18)?,
                    live,
                    size_bytes: r.get(21)?,
                };
                Ok((photo, hash.filter(|_| edit_version.is_some())))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|(photo, hash)| match hash {
                Some(hash) => self.with_edited_size(photo, &hash),
                None => photo,
            })
            .collect::<Vec<_>>();
        let next = if photos.len() > limit as usize {
            photos.truncate(limit as usize);
            photos.last().map(|p| TimelineCursor {
                date: p.date,
                id: p.id,
            })
        } else {
            None
        };
        Ok(TimelinePage { photos, next })
    }

    /// Tamaño de la foto editada, leído de su receta. Si la receta no se
    /// puede leer, la cuadrícula usa el de la foto sin editar: la miniatura
    /// sale igual, solo con otra proporción en la fila.
    fn with_edited_size(&self, mut photo: GridPhoto, hash: &str) -> GridPhoto {
        if let (Ok(recipe), Some(w), Some(h)) = (
            crate::edits::read_recipe(&self.root, hash),
            photo.width,
            photo.height,
        ) {
            let (w, h) = recipe.geometry().output_size(w, h);
            photo.width = Some(w);
            photo.height = Some(h);
        }
        photo
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::SearchQuery;
    use crate::selection::Scope;
    use rusqlite::params;

    // Mediados de mes, para que la zona horaria del equipo no cambie el mes.
    const OCT_2026: i64 = 1_791_892_800; // 2026-10-13 12:00 UTC
    const SEP_2026: i64 = 1_789_214_400; // 2026-09-12 12:00 UTC
    const MAY_2024: i64 = 1_715_774_400; // 2024-05-15 12:00 UTC

    fn library(rows: &[(&str, i64, Option<i64>, u16)]) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        for (rel, modified, taken, orientation) in rows {
            lib.conn
                .execute(
                    "INSERT INTO photos (rel_path, size_bytes, modified_at, taken_at, width,
                                         height, orientation, imported_at)
                     VALUES (?1, 1, ?2, ?3, 4000, 3000, ?4, 0)",
                    params![rel, modified, taken, orientation],
                )
                .unwrap();
        }
        (dir, lib)
    }

    fn rel_paths(lib: &Library, page: &TimelinePage) -> Vec<String> {
        page.photos
            .iter()
            .map(|p| {
                lib.photo_media(p.id)
                    .unwrap()
                    .unwrap()
                    .rel_path
                    .as_str()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn agrupa_por_mes_de_lo_mas_reciente_a_lo_mas_antiguo() {
        let (_dir, lib) = library(&[
            ("Originales/a.jpg", MAY_2024, None, 1),
            ("Originales/b.jpg", OCT_2026, None, 1),
            ("Originales/c.jpg", OCT_2026 + 60, None, 1),
            ("Originales/d.jpg", SEP_2026, None, 1),
        ]);
        let months = lib.timeline_months().unwrap();
        let months: Vec<_> = months
            .iter()
            .map(|m| (m.month.as_str(), m.photos))
            .collect();
        assert_eq!(months, [("2026-10", 2), ("2026-09", 1), ("2024-05", 1)]);

        let page = lib.timeline_page(None, 10).unwrap();
        assert_eq!(
            rel_paths(&lib, &page),
            [
                "Originales/c.jpg",
                "Originales/b.jpg",
                "Originales/d.jpg",
                "Originales/a.jpg"
            ]
        );
        assert_eq!(page.photos[0].month, "2026-10");
        assert_eq!(page.photos[0].name, "c.jpg");
        assert_eq!(page.next, None);
    }

    #[test]
    fn la_fecha_de_captura_manda_sobre_la_de_modificacion() {
        let (_dir, lib) = library(&[
            ("Originales/copiada-hoy.jpg", OCT_2026, Some(MAY_2024), 1),
            ("Originales/b.jpg", SEP_2026, None, 1),
        ]);
        let page = lib.timeline_page(None, 10).unwrap();
        assert_eq!(
            rel_paths(&lib, &page),
            ["Originales/b.jpg", "Originales/copiada-hoy.jpg"]
        );
        assert_eq!(page.photos[1].month, "2024-05");
    }

    #[test]
    fn pagina_sin_repetir_ni_saltar_fotos_con_la_misma_fecha() {
        let rows: Vec<_> = (0..25)
            .map(|i| (format!("Originales/{i:02}.jpg"), OCT_2026 + i / 10))
            .collect();
        let rows: Vec<_> = rows
            .iter()
            .map(|(r, d)| (r.as_str(), *d, None, 1))
            .collect();
        let (_dir, lib) = library(&rows);

        let mut seen = Vec::new();
        let mut after = None;
        let mut pages = 0;
        loop {
            let page = lib.timeline_page(after, 7).unwrap();
            assert!(page.photos.len() <= 7);
            seen.extend(page.photos.iter().map(|p| p.id));
            pages += 1;
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        assert_eq!(pages, 4);
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!((seen.len(), unique.len()), (25, 25));
    }

    #[test]
    fn la_ultima_pagina_exacta_no_deja_una_pagina_vacia() {
        let (_dir, lib) = library(&[
            ("Originales/a.jpg", OCT_2026, None, 1),
            ("Originales/b.jpg", SEP_2026, None, 1),
        ]);
        assert_eq!(lib.timeline_page(None, 2).unwrap().next, None);
    }

    #[test]
    fn las_dimensiones_tienen_en_cuenta_la_orientacion() {
        let (_dir, lib) = library(&[
            ("Originales/movil.jpg", OCT_2026, None, 6),
            ("Originales/camara.jpg", SEP_2026, None, 1),
        ]);
        let page = lib.timeline_page(None, 10).unwrap();
        let dims: Vec<_> = page.photos.iter().map(|p| (p.width, p.height)).collect();
        assert_eq!(dims, [(Some(3000), Some(4000)), (Some(4000), Some(3000))]);
    }

    #[test]
    fn marca_las_fotos_sin_miniatura_posible() {
        let (_dir, lib) = library(&[
            ("Originales/rota.jpg", OCT_2026, None, 1),
            ("Originales/buena.jpg", SEP_2026, None, 1),
        ]);
        lib.conn
            .execute_batch(
                "UPDATE photos SET content_hash = rel_path;
                 INSERT INTO thumbnail_failures VALUES ('Originales/rota.jpg', 'dañada', 0);",
            )
            .unwrap();
        let page = lib.timeline_page(None, 10).unwrap();
        let failed: Vec<_> = page.photos.iter().map(|p| p.thumbnail_failed).collect();
        assert_eq!(failed, [true, false]);
    }

    #[test]
    fn biblioteca_vacia() {
        let (_dir, lib) = library(&[]);
        assert!(lib.timeline_months().unwrap().is_empty());
        let page = lib.timeline_page(None, 0).unwrap();
        assert!(page.photos.is_empty());
        assert_eq!(page.next, None);
    }

    fn page_ids(lib: &Library, view: View) -> Vec<i64> {
        lib.view_page(view, None, 100)
            .unwrap()
            .photos
            .iter()
            .map(|p| p.id)
            .collect()
    }

    #[test]
    fn cada_vista_muestra_sus_fotos() {
        let (_dir, mut lib) = library(&[
            ("Originales/1.jpg", OCT_2026, None, 1),
            ("Originales/2.jpg", SEP_2026, None, 1),
            ("Originales/3.jpg", MAY_2024, None, 1),
        ]);
        lib.set_favorite(&[1, 2], true).unwrap();
        lib.set_archived(&[2, 3], true).unwrap();

        assert_eq!(page_ids(&lib, View::Photos), [1]);
        assert_eq!(page_ids(&lib, View::Favorites), [1, 2]);
        assert_eq!(page_ids(&lib, View::Archive), [2, 3]);

        let page = lib.view_page(View::Favorites, None, 10).unwrap();
        let flags: Vec<_> = page
            .photos
            .iter()
            .map(|p| (p.favorite, p.archived))
            .collect();
        assert_eq!(flags, [(true, false), (true, true)]);
    }

    #[test]
    fn archivar_un_mes_entero_lo_quita_de_la_barra_de_fotos() {
        let (_dir, mut lib) = library(&[
            ("Originales/1.jpg", OCT_2026, None, 1),
            ("Originales/2.jpg", SEP_2026, None, 1),
            ("Originales/3.jpg", SEP_2026 + 60, None, 1),
        ]);
        lib.set_archived(&[2, 3], true).unwrap();
        let months = |view| -> Vec<(String, u64)> {
            lib.view_months(view)
                .unwrap()
                .into_iter()
                .map(|m| (m.month, m.photos))
                .collect()
        };
        assert_eq!(months(View::Photos), [("2026-10".into(), 1)]);
        assert_eq!(months(View::Archive), [("2026-09".into(), 2)]);
        assert!(months(View::Favorites).is_empty());
        assert_eq!(
            lib.timeline_months().unwrap(),
            lib.view_months(View::Photos).unwrap()
        );
    }

    #[test]
    fn las_vistas_paginan_con_el_mismo_cursor() {
        let rows: Vec<_> = (0..7)
            .map(|i| (format!("Originales/{i}.jpg"), OCT_2026 - i * 60))
            .collect();
        let (_dir, mut lib) = library(
            &rows
                .iter()
                .map(|(r, d)| (r.as_str(), *d, None, 1))
                .collect::<Vec<_>>(),
        );
        lib.set_favorite(&[1, 2, 4, 5, 7], true).unwrap();
        let mut seen = Vec::new();
        let mut cursor = None;
        loop {
            let page = lib.view_page(View::Favorites, cursor, 2).unwrap();
            seen.extend(page.photos.iter().map(|p| p.id));
            match page.next {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        assert_eq!(seen, [1, 2, 4, 5, 7]);
    }

    #[test]
    fn la_vista_se_lee_con_su_nombre_en_espanol() {
        let views: Vec<View> =
            serde_json::from_str(r#"["fotos", "favoritos", "archivo"]"#).unwrap();
        assert_eq!(views, [View::Photos, View::Favorites, View::Archive]);
    }

    #[test]
    fn cada_vista_usa_su_indice_parcial() {
        let (_dir, lib) = library(&[]);
        for (view, index) in [
            (View::Photos, "photos_timeline_fotos"),
            (View::Favorites, "photos_timeline_favoritos"),
            (View::Archive, "photos_timeline_archivo"),
        ] {
            let plan: Vec<String> = lib
                .conn
                .prepare(&format!(
                    "EXPLAIN QUERY PLAN SELECT id FROM photos WHERE ({DATE}, id) < (1, 1) {}
                     ORDER BY {DATE} DESC, id DESC LIMIT 10",
                    view.filter().sql
                ))
                .unwrap()
                .query_map([], |r| r.get(3))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            let plan = plan.join(" ");
            assert!(plan.contains(index), "{view:?}: {plan}");
            assert!(!plan.contains("TEMP B-TREE"), "{view:?}: {plan}");
        }
    }

    #[test]
    fn la_consulta_usa_el_indice() {
        let (_dir, lib) = library(&[]);
        let plan: Vec<String> = lib
            .conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN SELECT id FROM photos WHERE ({DATE}, id) < (1, 1)
                 ORDER BY {DATE} DESC, id DESC LIMIT 10"
            ))
            .unwrap()
            .query_map([], |r| r.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let plan = plan.join(" ");
        assert!(plan.contains("photos_timeline"), "{plan}");
        assert!(!plan.contains("TEMP B-TREE"), "{plan}");
    }

    /// Plan de la consulta de `page_where` (sin las columnas) para `view`.
    fn plan_de_pagina(lib: &Library, view: View) -> String {
        let filter = view.filter();
        let order = filter.order;
        let plan: Vec<String> = lib
            .conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN SELECT id FROM photos WHERE ({order}, id) < (?, ?) {}
                 ORDER BY {order} DESC, id DESC LIMIT 10",
                filter.sql
            ))
            .unwrap()
            .query_map(
                params_from_iter(
                    [Value::from(i64::MAX), Value::from(i64::MAX)]
                        .into_iter()
                        .chain(filter.params),
                ),
                |r| r.get(3),
            )
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        plan.join(" ")
    }

    #[test]
    fn archivos_grandes_usa_el_indice_por_tamano() {
        let (_dir, lib) = library(&[]);
        let view = View::Collection(Collection::Large);
        assert_eq!(view.filter().order, "size_bytes");
        let plan = plan_de_pagina(&lib, view);
        assert!(plan.contains("photos_size"), "{plan}");
        assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        // Los tramos se cuentan recorriendo el mismo índice.
        let filter = view.filter();
        let plan: Vec<String> = lib
            .conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN SELECT count(*) FROM photos WHERE 1 {}",
                filter.sql
            ))
            .unwrap()
            .query_map([], |r| r.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let plan = plan.join(" ");
        assert!(plan.contains("photos_size"), "{plan}");
    }

    #[test]
    fn agrupa_por_la_hora_local_de_captura_y_no_por_la_zona_del_equipo() {
        let (_dir, lib) = library(&[("Originales/noche.jpg", 1, Some(1), 1)]);
        // 23:30 del 14 de julio en Nueva York (UTC−4): en UTC ya es día 15.
        lib.conn
            .execute(
                "UPDATE photos SET taken_at = 1721014200, taken_local = 1720999800,
                     taken_offset = -240",
                [],
            )
            .unwrap();
        let page = lib.timeline_page(None, 10).unwrap();
        let foto = &page.photos[0];
        assert_eq!(
            (foto.day.as_str(), foto.month.as_str()),
            ("2024-07-14", "2024-07")
        );
        assert_eq!(foto.date, 1_720_999_800);
        assert_eq!(
            lib.timeline_months().unwrap(),
            [Month {
                month: "2024-07".to_owned(),
                photos: 1
            }]
        );
        let scope = crate::selection::Scope::View(View::Photos);
        assert_eq!(lib.select_day(scope, "2024-07-14").unwrap(), [foto.id]);
        assert!(lib.select_day(scope, "2024-07-15").unwrap().is_empty());
        let julio = crate::search::SearchQuery::parse("2024-07-14");
        assert_eq!(lib.search_page(&julio, None, 10).unwrap().photos.len(), 1);
        let otro = crate::search::SearchQuery::parse("2024-07-15");
        assert!(lib.search_page(&otro, None, 10).unwrap().photos.is_empty());
        let dia = crate::search::SearchQuery::parse("14/07");
        assert_eq!(lib.search_page(&dia, None, 10).unwrap().photos.len(), 1);
    }

    #[test]
    fn la_papelera_agrupa_por_el_dia_del_envio_en_la_zona_del_equipo() {
        let (_dir, lib) = library(&[("Originales/a.jpg", 1, Some(1), 1)]);
        lib.conn
            .execute("UPDATE photos SET trashed_at = 1721014200", [])
            .unwrap();
        let dia: String = lib
            .conn
            .query_row(
                "SELECT strftime('%Y-%m-%d', 1721014200, 'unixepoch', 'localtime')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let page = lib.view_page(View::Trash, None, 10).unwrap();
        assert_eq!(page.photos[0].day, dia);
        assert_eq!(page.photos[0].date, 1_721_014_200);
    }

    // --- Regla de pilas (spec 023) ---

    /// Fotos 1 y 2 (pila A, `IMG_0001`), 3 suelta y 4 y 5 (pila B), todas con
    /// fecha de captura, la A en octubre, la 3 en octubre y la B en
    /// septiembre. Devuelve las portadas de A y B.
    fn con_pilas() -> (tempfile::TempDir, Library, i64, i64) {
        let (dir, mut lib) = library(&[
            (
                "Originales/IMG_0001.CR2",
                OCT_2026 + 60,
                Some(OCT_2026 + 60),
                1,
            ),
            (
                "Originales/IMG_0001.JPG",
                OCT_2026 + 50,
                Some(OCT_2026 + 50),
                1,
            ),
            ("Originales/IMG_0002.jpg", OCT_2026, Some(OCT_2026), 1),
            (
                "Originales/IMG_0003.jpg",
                SEP_2026 + 60,
                Some(SEP_2026 + 60),
                1,
            ),
            ("Originales/IMG_0003b.jpg", SEP_2026, Some(SEP_2026), 1),
        ]);
        lib.stack_photos(&[1, 2]).unwrap();
        lib.stack_photos(&[4, 5]).unwrap();
        assert!(crate::stacks::invariant_violations(&lib.conn).is_empty());
        for id in 1..=5 {
            lib.conn
                .execute(
                    "INSERT INTO photo_search (rowid, rel_path, tags)
                     SELECT id, rel_path, '' FROM photos WHERE id = ?1",
                    [id],
                )
                .unwrap();
        }
        let cover = |stack_of: i64| -> i64 {
            lib.conn
                .query_row(
                    "SELECT cover_id FROM stacks WHERE id = (SELECT stack_id FROM photos WHERE id = ?1)",
                    [stack_of],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let (a, b) = (cover(1), cover(4));
        (dir, lib, a, b)
    }

    /// El miembro escondido de la pila de `member`.
    fn escondida(lib: &Library, member: i64) -> i64 {
        lib.conn
            .query_row(
                "SELECT id FROM photos WHERE stack_hidden = 1
                 AND stack_id = (SELECT stack_id FROM photos WHERE id = ?1)",
                [member],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn sql(lib: &Library, sql: &str, id: i64) {
        lib.conn.execute(sql, [id]).unwrap();
    }

    fn meses(lib: &Library, view: View) -> Vec<(String, u64)> {
        lib.view_months(view)
            .unwrap()
            .into_iter()
            .map(|m| (m.month, m.photos))
            .collect()
    }

    #[test]
    fn fotos_ensena_una_tarjeta_por_pila() {
        let (_dir, lib, a, b) = con_pilas();
        assert_eq!(page_ids(&lib, View::Photos), [a, 3, b]);
        assert_eq!(
            meses(&lib, View::Photos),
            [("2026-10".to_owned(), 2), ("2026-09".to_owned(), 1)]
        );
    }

    #[test]
    fn archivo_y_papelera_enseñan_una_tarjeta_por_pila() {
        let (_dir, lib, a, b) = con_pilas();
        lib.conn
            .execute("UPDATE photos SET archived_at = 1 WHERE id IN (4, 5)", [])
            .unwrap();
        assert_eq!(page_ids(&lib, View::Archive), [b]);
        assert_eq!(meses(&lib, View::Archive), [("2026-09".to_owned(), 1)]);
        assert_eq!(page_ids(&lib, View::Photos), [a, 3]);
        lib.conn
            .execute("UPDATE photos SET trashed_at = 100 WHERE id IN (1, 2)", [])
            .unwrap();
        assert_eq!(page_ids(&lib, View::Trash), [a]);
        assert_eq!(lib.view_months(View::Trash).unwrap()[0].photos, 1);
    }

    #[test]
    fn la_tarjeta_lleva_su_pila_y_las_sueltas_no() {
        let (_dir, lib, a, _b) = con_pilas();
        let page = lib.view_page(View::Photos, None, 10).unwrap();
        let badge = page
            .photos
            .iter()
            .find(|p| p.id == a)
            .unwrap()
            .stack
            .unwrap();
        assert_eq!((badge.photos, badge.kind), (2, StackKind::Manual));
        assert!(
            page.photos
                .iter()
                .find(|p| p.id == 3)
                .unwrap()
                .stack
                .is_none()
        );
    }

    type VistaFiltrada = (&'static str, View, Box<dyn Fn(&Library, i64)>);

    /// Prepara una vista de las filtradas con las fotos `marcadas` cumpliendo
    /// su condición.
    fn vistas_filtradas() -> Vec<VistaFiltrada> {
        vec![
            (
                "favoritos",
                View::Favorites,
                Box::new(|l, id| sql(l, "UPDATE photos SET favorite = 1 WHERE id = ?1", id)),
            ),
            (
                "etiqueta",
                View::Tag(1),
                Box::new(|l, id| {
                    l.conn
                        .execute("INSERT OR IGNORE INTO tags (id, name) VALUES (1, 'x')", [])
                        .unwrap();
                    sql(l, "INSERT INTO photo_tags VALUES (?1, 1)", id);
                }),
            ),
            (
                "album",
                View::Album(1),
                Box::new(|l, id| {
                    l.conn
                        .execute("INSERT OR IGNORE INTO albums (id, name, created_at) VALUES (1, 'x', 0)", [])
                        .unwrap();
                    sql(l, "INSERT INTO album_photos VALUES (1, ?1, 0)", id);
                }),
            ),
            (
                "coleccion",
                View::Collection(Collection::Videos),
                Box::new(|l, id| {
                    sql(
                        l,
                        "UPDATE photos SET media_kind = 'video' WHERE id = ?1",
                        id,
                    )
                }),
            ),
            (
                "rango",
                View::Range {
                    desde: MAY_2024 - 86_400,
                    hasta: MAY_2024 + 86_400,
                },
                Box::new(|l, id| {
                    sql(
                        l,
                        "UPDATE photos SET taken_at = 1715774400 WHERE id = ?1",
                        id,
                    )
                }),
            ),
        ]
    }

    #[test]
    fn las_vistas_filtradas_enseñan_la_portada_una_sola_vez() {
        for (nombre, view, marca) in vistas_filtradas() {
            // Solo cumple una foto escondida.
            let (_d, lib, a, _b) = con_pilas();
            marca(&lib, escondida(&lib, 1));
            assert_eq!(page_ids(&lib, view), [a], "{nombre}: una escondida");
            assert_eq!(
                meses(&lib, view).iter().map(|m| m.1).sum::<u64>(),
                1,
                "{nombre}"
            );
            // Cumplen todas las fotos de la pila.
            let (_d, lib, a, _b) = con_pilas();
            marca(&lib, 1);
            marca(&lib, 2);
            assert_eq!(page_ids(&lib, view), [a], "{nombre}: todas");
            assert_eq!(
                meses(&lib, view).iter().map(|m| m.1).sum::<u64>(),
                1,
                "{nombre}"
            );
            // No cumple ninguna.
            let (_d, lib, _a, _b) = con_pilas();
            assert!(page_ids(&lib, view).is_empty(), "{nombre}: ninguna");
            // Una suelta sigue saliendo.
            marca(&lib, 3);
            assert_eq!(page_ids(&lib, view), [3], "{nombre}: suelta");
        }
    }

    #[test]
    fn la_coleccion_raw_enseña_la_portada_si_solo_cumple_una_escondida() {
        let (_d, lib, a, _b) = con_pilas();
        lib.conn
            .execute(
                "UPDATE photos SET rel_path = 'Originales/IMG_0001.jpg' WHERE id = 1",
                [],
            )
            .unwrap();
        lib.conn
            .execute(
                "UPDATE photos SET rel_path = 'Originales/IMG_0001.CR2' WHERE id = ?1",
                [escondida(&lib, 1)],
            )
            .unwrap();
        assert_eq!(page_ids(&lib, View::Collection(Collection::Raw)), [a]);
    }

    fn buscar(lib: &Library, text: &str) -> Vec<i64> {
        lib.search_page(&SearchQuery::parse(text), None, 100)
            .unwrap()
            .photos
            .iter()
            .map(|p| p.id)
            .collect()
    }

    #[test]
    fn la_busqueda_por_nombre_da_una_tarjeta_por_pila() {
        let (_d, lib, a, _b) = con_pilas();
        assert_eq!(buscar(&lib, "IMG_0001"), [a]);
        let meses = lib.search_months(&SearchQuery::parse("IMG_0001")).unwrap();
        assert_eq!(meses.iter().map(|m| m.photos).sum::<u64>(), 1);
    }

    #[test]
    fn los_filtros_que_solo_cumple_una_escondida_dan_la_portada() {
        use crate::filters::{KindFilter, SearchFilters};
        let casos: Vec<(&str, SearchFilters, &str)> = vec![
            (
                "raw",
                SearchFilters {
                    kind: Some(KindFilter::Raw),
                    ..Default::default()
                },
                "UPDATE photos SET rel_path = 'Originales/IMG_0001.CR2' WHERE id = ?1",
            ),
            (
                "camara",
                SearchFilters {
                    camera: Some("Canon".into()),
                    ..Default::default()
                },
                "UPDATE photos SET camera = 'Canon' WHERE id = ?1",
            ),
            (
                "fechas",
                SearchFilters {
                    from: Some("2024-05-01".into()),
                    to: Some("2024-05-31".into()),
                    ..Default::default()
                },
                "UPDATE photos SET taken_at = 1715774400 WHERE id = ?1",
            ),
        ];
        for (nombre, filters, update) in casos {
            let (_d, lib, a, _b) = con_pilas();
            // Un RAW cualquiera no debe colarse: la portada y la suelta
            // empiezan sin cumplir nada.
            lib.conn
                .execute(
                    "UPDATE photos SET rel_path = 'Originales/IMG_0001.jpg' WHERE id = 1",
                    [],
                )
                .unwrap();
            sql(&lib, update, escondida(&lib, 1));
            let query = SearchQuery {
                filters,
                ..Default::default()
            };
            let ids: Vec<i64> = lib
                .search_page(&query, None, 100)
                .unwrap()
                .photos
                .iter()
                .map(|p| p.id)
                .collect();
            assert_eq!(ids, [a], "{nombre}");
        }
    }

    #[test]
    fn la_seleccion_cuenta_tarjetas() {
        let (_d, lib, a, b) = con_pilas();
        let scope = Scope::View(View::Photos);
        assert_eq!(lib.select_all(scope).unwrap(), [a, 3, b]);
        let page = lib.view_page(View::Photos, None, 10).unwrap();
        let dia = page.photos[0].day.clone();
        assert_eq!(lib.select_day(scope, &dia).unwrap(), [a, 3]);
        let cursor = |p: &GridPhoto| TimelineCursor {
            date: p.date,
            id: p.id,
        };
        let (primera, ultima) = (&page.photos[0], &page.photos[2]);
        assert_eq!(
            lib.select_range(scope, cursor(primera), cursor(ultima))
                .unwrap(),
            [a, 3, b]
        );
        let query = SearchQuery::parse("IMG");
        assert_eq!(lib.select_all(Scope::Search(&query)).unwrap(), [a, 3, b]);
    }

    #[test]
    fn album_y_etiqueta_conservan_el_orden_del_indice() {
        let (_d, lib) = library(&[]);
        for view in [View::Album(1), View::Tag(1)] {
            let filter = view.filter();
            let plan: Vec<String> = lib
                .conn
                .prepare(&format!(
                    "EXPLAIN QUERY PLAN SELECT id FROM photos WHERE ({DATE}, id) < (1, 1) {}
                     ORDER BY {DATE} DESC, id DESC LIMIT 10",
                    filter.sql
                ))
                .unwrap()
                .query_map(params_from_iter(&filter.params), |r| r.get(3))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            let plan = plan.join(" ");
            assert!(!plan.contains("TEMP B-TREE"), "{view:?}: {plan}");
        }
    }

    // --- Vista de una pila (spec 023) ---

    /// Una pila de cinco fotos (ids 1 a 5, de la más antigua a la más
    /// reciente) con la 3 de portada, más una foto suelta (6). Devuelve el id
    /// de la pila.
    fn pila_de_cinco() -> (tempfile::TempDir, Library, i64) {
        let rows: Vec<(String, i64)> = (0..6)
            .map(|i| (format!("Originales/p{i}.jpg"), OCT_2026 + i * 60))
            .collect();
        let rows: Vec<_> = rows
            .iter()
            .map(|(r, d)| (r.as_str(), *d, Some(*d), 1))
            .collect();
        let (dir, mut lib) = library(&rows);
        lib.stack_photos(&[1, 2, 3, 4, 5]).unwrap();
        lib.set_stack_cover(3).unwrap();
        let stack = lib
            .conn
            .query_row("SELECT stack_id FROM photos WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        (dir, lib, stack)
    }

    fn ids(page: &TimelinePage) -> Vec<i64> {
        page.photos.iter().map(|p| p.id).collect()
    }

    #[test]
    fn la_pila_enseña_la_portada_y_luego_las_demas_por_fecha() {
        let (_d, lib, stack) = pila_de_cinco();
        let page = lib.view_page(View::Stack(stack), None, 100).unwrap();
        assert_eq!(ids(&page), [3, 1, 2, 4, 5]);
        assert_eq!(ids(&page), lib.stack_members(stack).unwrap());
        assert_eq!(page.next, None);
        // La portada lleva la insignia; las demás, no.
        assert_eq!(page.photos[0].stack.map(|s| s.photos), Some(5));
        assert!(page.photos[1..].iter().all(|p| p.stack.is_some()));
        // La foto suelta no sale.
        assert!(!ids(&page).contains(&6));
    }

    #[test]
    fn la_pila_pagina_sin_repetir_ni_saltar_con_limites_1_y_2() {
        let (_d, lib, stack) = pila_de_cinco();
        for limit in [1, 2, 3] {
            let mut seen = Vec::new();
            let mut after = None;
            let mut pages = 0;
            loop {
                let page = lib.view_page(View::Stack(stack), after, limit).unwrap();
                assert!(!page.photos.is_empty() && page.photos.len() <= limit as usize);
                seen.extend(ids(&page));
                pages += 1;
                match page.next {
                    Some(next) => after = Some(next),
                    None => break,
                }
            }
            assert_eq!(seen, [3, 1, 2, 4, 5], "límite {limit}");
            assert_eq!(pages, 5usize.div_ceil(limit as usize), "límite {limit}");
        }
    }

    #[test]
    fn la_pila_pagina_aunque_la_portada_sea_la_ultima_por_fecha() {
        let (_d, mut lib, stack) = pila_de_cinco();
        lib.set_stack_cover(5).unwrap();
        for limit in [1, 2] {
            let mut seen = Vec::new();
            let mut after = None;
            while {
                let page = lib.view_page(View::Stack(stack), after, limit).unwrap();
                seen.extend(ids(&page));
                after = page.next;
                after.is_some()
            } {}
            assert_eq!(seen, [5, 1, 2, 3, 4], "límite {limit}");
        }
    }

    #[test]
    fn una_pila_que_no_existe_da_una_vista_vacia() {
        let (_d, lib, _) = pila_de_cinco();
        let page = lib.view_page(View::Stack(999), None, 10).unwrap();
        assert!(page.photos.is_empty());
        assert_eq!(page.next, None);
        assert!(lib.view_months(View::Stack(999)).unwrap().is_empty());
        assert!(
            lib.select_all(Scope::View(View::Stack(999)))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn la_pila_cuenta_sus_fotos_por_meses_y_se_serializa_como_pila() {
        let (_d, lib, stack) = pila_de_cinco();
        assert_eq!(meses(&lib, View::Stack(stack)), [("2026-10".to_owned(), 5)]);
        assert_eq!(
            serde_json::to_string(&View::Stack(7)).unwrap(),
            r#"{"pila":7}"#
        );
        let v: View = serde_json::from_str(r#"{"pila":7}"#).unwrap();
        assert_eq!(v, View::Stack(7));
    }
}
