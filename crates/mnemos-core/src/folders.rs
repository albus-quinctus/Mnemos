//! Árbol de carpetas (spec 028): las de `Originales/` tal y como están en el
//! disco y las del origen de cada importación.
//!
//! Se sacan con dos consultas agregadas por carpeta (recuento y portada) más
//! la lista de rutas; el árbol, los totales y el orden se hacen en Rust. Con
//! miles de fotos son unas pocas decenas de carpetas.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::library::Library;

/// Qué árbol se pide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderKind {
    /// Las carpetas de la biblioteca (`folders`).
    Biblioteca,
    /// Las carpetas del origen de cada importación (`source_folders`).
    Origen,
}

/// Una carpeta del árbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderNode {
    /// Último componente de la ruta; en Origen, el primer nivel lleva el
    /// nombre de la carpeta importada.
    pub name: String,
    /// Ruta completa con `/`, relativa a la raíz de la biblioteca o a la
    /// carpeta importada (`""` para el nodo de una importación).
    pub path: String,
    /// Id en `folders` o en `source_folders` si la carpeta tiene fotos
    /// directamente (para `View::Folder` / `View::SourceFolder`); `None` en
    /// los nodos intermedios.
    pub folder: Option<i64>,
    /// Tarjetas que están directamente en la carpeta.
    pub photos: u64,
    /// Tarjetas de la carpeta y de todas sus subcarpetas (suma de las de
    /// cada carpeta).
    pub photos_total: u64,
    /// Foto de portada: la más reciente de la carpeta o, si no tiene fotos
    /// directamente, la de su primera subcarpeta.
    pub cover: Option<i64>,
    /// Versión de la edición que se ve de la portada (spec 009).
    pub cover_edit_version: Option<u32>,
    /// Solo en Origen, en el nodo de primer nivel: la importación.
    pub import: Option<ImportInfo>,
    pub children: Vec<FolderNode>,
}

/// Una importación anotada (tabla `imports`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportInfo {
    pub id: i64,
    /// Nombre de la carpeta elegida, sin su ruta.
    pub source_name: String,
    /// Segundos Unix.
    pub started_at: i64,
    /// Fotos que copió.
    pub copied: u64,
}

/// Recuento y portada de una carpeta con fotos directamente.
#[derive(Debug, Clone, Copy)]
struct Stats {
    photos: u64,
    cover: Option<i64>,
    cover_edit_version: Option<u32>,
}

/// Nodo a medio construir: sus fotos directas y sus hijos por nombre.
#[derive(Default)]
struct Builder {
    own: Option<(i64, Stats)>,
    children: BTreeMap<String, Builder>,
}

impl Builder {
    /// Cuelga la carpeta `path` (con `/`) con sus datos.
    fn insert(&mut self, path: &str, id: i64, stats: Stats) {
        let mut node = self;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            node = node.children.entry(part.to_owned()).or_default();
        }
        node.own = Some((id, stats));
    }

    /// Nodos hijos ya ordenados, con `prefix` como ruta del padre.
    fn children_nodes(&mut self, prefix: &str) -> Vec<FolderNode> {
        let mut nodes: Vec<FolderNode> = std::mem::take(&mut self.children)
            .into_iter()
            .map(|(name, child)| {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                child.into_node(name, path, None)
            })
            .collect();
        sort_siblings(&mut nodes);
        nodes
    }

    fn into_node(mut self, name: String, path: String, import: Option<ImportInfo>) -> FolderNode {
        let children = self.children_nodes(&path);
        let (folder, photos, cover, cover_edit_version) = match self.own {
            Some((id, s)) => (Some(id), s.photos, s.cover, s.cover_edit_version),
            None => (None, 0, None, None),
        };
        // Sin portada propia, la de la primera subcarpeta.
        let (cover, cover_edit_version) = match (cover, children.first()) {
            (None, Some(first)) => (first.cover, first.cover_edit_version),
            _ => (cover, cover_edit_version),
        };
        FolderNode {
            photos_total: photos + children.iter().map(|c| c.photos_total).sum::<u64>(),
            name,
            path,
            folder,
            photos,
            cover,
            cover_edit_version,
            import,
            children,
        }
    }
}

/// Ordena hermanos: si todos los nombres son números (años, meses), del mayor
/// al menor; si no, en orden natural ascendente sin distinguir mayúsculas.
fn sort_siblings(nodes: &mut [FolderNode]) {
    let numeric = nodes
        .iter()
        .all(|n| !n.name.is_empty() && n.name.bytes().all(|b| b.is_ascii_digit()));
    if numeric {
        nodes.sort_by(|a, b| natural_cmp(&b.name, &a.name));
    } else {
        nodes.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    }
}

/// Orden natural: los tramos de cifras se comparan por su valor (`2` antes
/// que `10`) y el texto sin distinguir mayúsculas. A igualdad, por el texto
/// tal cual, para que el orden sea total.
pub(crate) fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (ta, tb) = (chunks(a), chunks(b));
    for (x, y) in ta.iter().zip(&tb) {
        let ord = match (x, y) {
            (Chunk::Num(x), Chunk::Num(y)) => {
                let (vx, vy) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                // Mismo valor: antes el que lleva menos ceros delante.
                vx.len()
                    .cmp(&vy.len())
                    .then_with(|| vx.cmp(vy))
                    .then_with(|| x.len().cmp(&y.len()))
            }
            (Chunk::Num(_), Chunk::Text(_)) => Ordering::Less,
            (Chunk::Text(_), Chunk::Num(_)) => Ordering::Greater,
            (Chunk::Text(x), Chunk::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    ta.len().cmp(&tb.len()).then_with(|| a.cmp(b))
}

enum Chunk<'a> {
    Num(&'a str),
    Text(&'a str),
}

/// Parte un nombre en tramos de cifras ASCII y de lo demás.
fn chunks(s: &str) -> Vec<Chunk<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut digit = None;
    for (i, c) in s.char_indices() {
        let d = c.is_ascii_digit();
        if digit.is_some_and(|prev| prev != d) {
            let part = &s[start..i];
            out.push(if digit == Some(true) {
                Chunk::Num(part)
            } else {
                Chunk::Text(part)
            });
            start = i;
        }
        digit = Some(d);
    }
    if start < s.len() {
        let part = &s[start..];
        out.push(if digit == Some(true) {
            Chunk::Num(part)
        } else {
            Chunk::Text(part)
        });
    }
    out
}

impl Library {
    /// El árbol completo de carpetas de `kind`, en una llamada.
    ///
    /// Cuentan las fotos como en Álbumes: archivadas sí, Papelera no y una
    /// tarjeta por pila. Una carpeta sin fotos fuera de la Papelera no sale,
    /// salvo como nodo intermedio de otra que sí tiene.
    ///
    /// - **Biblioteca**: los nodos de primer nivel de las rutas de `folders`
    ///   (normalmente solo `Originales`). Las fotos que están en la raíz de la
    ///   biblioteca (ruta `""`, que el indexado no produce) salen en un nodo
    ///   de primer nivel con nombre y ruta `""`, el primero de la lista.
    /// - **Origen**: un nodo por importación, de la más reciente a la más
    ///   antigua, con `name` = el nombre de la carpeta importada, `path` = `""`
    ///   e `import`; sus fotos directas son las de la raíz del origen y sus
    ///   hijos, las subcarpetas del origen.
    pub fn folder_tree(&self, kind: FolderKind) -> Result<Vec<FolderNode>> {
        match kind {
            FolderKind::Biblioteca => self.library_tree(),
            FolderKind::Origen => self.source_tree(),
        }
    }

    /// Recuento de tarjetas y portada de cada carpeta con fotos fuera de la
    /// Papelera, por la columna `column` de `photos`.
    fn folder_stats(&self, column: &str) -> Result<HashMap<i64, Stats>> {
        let mut stats = HashMap::new();
        let mut count = self.conn.prepare(&format!(
            "SELECT {column}, count(DISTINCT coalesce(-stack_id, id)) FROM photos
              WHERE trashed_at IS NULL AND {column} IS NOT NULL
              GROUP BY {column}"
        ))?;
        let mut rows = count.query([])?;
        while let Some(r) = rows.next()? {
            stats.insert(
                r.get::<_, i64>(0)?,
                Stats {
                    photos: r.get(1)?,
                    cover: None,
                    cover_edit_version: None,
                },
            );
        }
        // La más reciente entre portadas y sueltas; si la carpeta solo tiene
        // fotos escondidas en pilas, la portada de la pila de la más reciente.
        let mut cover = self.conn.prepare(&format!(
            "SELECT g, c.id, c.edit_version FROM (
                 SELECT p.{column} AS g, coalesce(s.cover_id, p.id) AS card,
                        row_number() OVER (PARTITION BY p.{column}
                            ORDER BY p.stack_hidden, p.taken_local DESC, p.id DESC) AS n
                   FROM photos p LEFT JOIN stacks s ON s.id = p.stack_id
                  WHERE p.trashed_at IS NULL AND p.{column} IS NOT NULL
             ) JOIN photos c ON c.id = card
             WHERE n = 1"
        ))?;
        let mut rows = cover.query([])?;
        while let Some(r) = rows.next()? {
            if let Some(s) = stats.get_mut(&r.get::<_, i64>(0)?) {
                s.cover = r.get(1)?;
                s.cover_edit_version = r.get(2)?;
            }
        }
        Ok(stats)
    }

    fn library_tree(&self) -> Result<Vec<FolderNode>> {
        let stats = self.folder_stats("folder_id")?;
        let mut root = Builder::default();
        let mut stmt = self.conn.prepare("SELECT id, path FROM folders")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let path: String = r.get(1)?;
            if let Some(s) = stats.get(&id) {
                root.insert(&path, id, *s);
            }
        }
        let own = root.own.take();
        let mut nodes = root.children_nodes("");
        if let Some((id, s)) = own {
            let raiz = Builder {
                own: Some((id, s)),
                ..Default::default()
            };
            nodes.insert(0, raiz.into_node(String::new(), String::new(), None));
        }
        Ok(nodes)
    }

    fn source_tree(&self) -> Result<Vec<FolderNode>> {
        let stats = self.folder_stats("source_folder_id")?;
        let mut imports: Vec<(ImportInfo, Builder)> = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT i.id, i.source_name, i.started_at, i.copied, sf.id, sf.path
               FROM imports i JOIN source_folders sf ON sf.import_id = i.id
              ORDER BY i.started_at DESC, i.id DESC",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let folder: i64 = r.get(4)?;
            let Some(s) = stats.get(&folder) else {
                continue;
            };
            let id: i64 = r.get(0)?;
            if imports.last().is_none_or(|(i, _)| i.id != id) {
                imports.push((
                    ImportInfo {
                        id,
                        source_name: r.get(1)?,
                        started_at: r.get(2)?,
                        copied: r.get(3)?,
                    },
                    Builder::default(),
                ));
            }
            let path: String = r.get(5)?;
            if let Some((_, b)) = imports.last_mut() {
                b.insert(&path, folder, *s);
            }
        }
        Ok(imports
            .into_iter()
            .map(|(info, b)| b.into_node(info.source_name.clone(), String::new(), Some(info)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::View;
    use rusqlite::params;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        (dir, lib)
    }

    /// Da de alta una foto con `id`, ruta y fecha.
    fn foto(lib: &Library, id: i64, rel: &str, fecha: i64) {
        lib.conn
            .execute(
                "INSERT INTO photos (id, rel_path, size_bytes, modified_at, imported_at)
                 VALUES (?1, ?2, 1, ?3, 0)",
                params![id, rel, fecha],
            )
            .unwrap();
    }

    fn pila(lib: &Library, stack: i64, cover: i64, members: &[i64]) {
        lib.conn
            .execute(
                "INSERT INTO stacks (id, cover_id, kind, created_at) VALUES (?1, ?2, 'manual', 0)",
                (stack, cover),
            )
            .unwrap();
        for &m in members {
            lib.conn
                .execute(
                    "UPDATE photos SET stack_id = ?1, stack_hidden = (id <> ?2) WHERE id = ?3",
                    (stack, cover, m),
                )
                .unwrap();
        }
    }

    fn folder_id(lib: &Library, path: &str) -> i64 {
        lib.conn
            .query_row("SELECT id FROM folders WHERE path = ?1", [path], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn nombres(nodes: &[FolderNode]) -> Vec<&str> {
        nodes.iter().map(|n| n.name.as_str()).collect()
    }

    fn ids(lib: &Library, view: View) -> Vec<i64> {
        let page = lib.view_page(view, None, 100).unwrap();
        page.photos.iter().map(|p| p.id).collect()
    }

    #[test]
    fn orden_natural() {
        let mut v = vec!["img10", "IMG2", "img1", "Fotos", "fotos b", "2", "10"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["2", "10", "Fotos", "fotos b", "img1", "IMG2", "img10"]);
        assert_eq!(natural_cmp("007", "7"), Ordering::Greater);
        assert_eq!(natural_cmp("Año 2", "año 10"), Ordering::Less);
    }

    #[test]
    fn arbol_de_biblioteca_con_anos_y_meses() {
        let (_dir, lib) = library();
        foto(&lib, 1, "Originales/2023/12/a.jpg", 100);
        foto(&lib, 2, "Originales/2024/07/b.jpg", 200);
        foto(&lib, 3, "Originales/2024/07/c.jpg", 300);
        foto(&lib, 4, "Originales/2024/10/d.jpg", 250);
        foto(&lib, 5, "Originales/2024/9/e.jpg", 50);
        foto(&lib, 6, "Originales/Varios/x.jpg", 10);
        foto(&lib, 7, "Originales/varios 2/y.jpg", 20);
        foto(&lib, 8, "Originales/z.jpg", 5);

        let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
        assert_eq!(nombres(&tree), ["Originales"]);
        let orig = &tree[0];
        assert_eq!(orig.path, "Originales");
        assert_eq!(orig.folder, Some(folder_id(&lib, "Originales")));
        assert_eq!((orig.photos, orig.photos_total), (1, 8));
        // Años y texto mezclados: orden natural ascendente sin mayúsculas.
        assert_eq!(
            nombres(&orig.children),
            ["2023", "2024", "Varios", "varios 2"]
        );

        // Nodo intermedio: sin fotos directas, portada de su primer hijo.
        let y2024 = &orig.children[1];
        assert_eq!(y2024.path, "Originales/2024");
        assert_eq!(
            (y2024.folder, y2024.photos, y2024.photos_total),
            (None, 0, 4)
        );
        // Meses: todos números, del mayor al menor y en orden natural.
        assert_eq!(nombres(&y2024.children), ["10", "9", "07"]);
        assert_eq!(y2024.cover, Some(4));
        let julio = &y2024.children[2];
        assert_eq!(julio.path, "Originales/2024/07");
        assert_eq!(julio.folder, Some(folder_id(&lib, "Originales/2024/07")));
        assert_eq!((julio.photos, julio.cover), (2, Some(3)));
        assert!(julio.children.is_empty());
        assert!(julio.import.is_none());
    }

    #[test]
    fn hermanos_solo_numericos_de_mayor_a_menor() {
        let (_dir, lib) = library();
        for (i, y) in ["2", "10", "2024", "1999"].iter().enumerate() {
            foto(&lib, i as i64 + 1, &format!("Originales/{y}/a.jpg"), 1);
        }
        let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
        assert_eq!(nombres(&tree[0].children), ["2024", "1999", "10", "2"]);
        assert_eq!(tree[0].folder, None);
    }

    #[test]
    fn recuentos_sin_papelera_y_con_pilas() {
        let (_dir, lib) = library();
        foto(&lib, 1, "Originales/2024/a.jpg", 100);
        foto(&lib, 2, "Originales/2024/b.jpg", 200);
        foto(&lib, 3, "Originales/2024/c.jpg", 300);
        foto(&lib, 4, "Originales/2024/d.jpg", 400);
        foto(&lib, 5, "Originales/2025/e.jpg", 500);
        foto(&lib, 6, "Originales/2025/f.jpg", 600);
        // 2 y 3 en una pila con portada 2; la 4, archivada; la 6, en la
        // Papelera; 2025 se queda con la 5, escondida en una pila cuya
        // portada (1) está en 2024.
        pila(&lib, 1, 2, &[2, 3]);
        pila(&lib, 2, 1, &[1, 5]);
        lib.conn
            .execute_batch(
                "UPDATE photos SET archived_at = 1 WHERE id = 4;
                 UPDATE photos SET trashed_at = 1 WHERE id = 6;
                 UPDATE photos SET edit_version = 3 WHERE id = 2;",
            )
            .unwrap();

        let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
        let orig = &tree[0];
        assert_eq!(nombres(&orig.children), ["2025", "2024"]);
        let y2024 = &orig.children[1];
        // Pila {2, 3}, pila {1}, la 4 archivada: tres tarjetas.
        assert_eq!(y2024.photos, 3);
        // La más reciente entre portadas y sueltas: la 4 (archivada cuenta).
        assert_eq!(y2024.cover, Some(4));
        let y2025 = &orig.children[0];
        assert_eq!((y2025.photos, y2025.cover), (1, Some(1)));
        assert_eq!(orig.photos_total, 4);

        let f2024 = folder_id(&lib, "Originales/2024");
        assert_eq!(ids(&lib, View::Folder(f2024)), [4, 2, 1]);
        let f2025 = folder_id(&lib, "Originales/2025");
        assert_eq!(ids(&lib, View::Folder(f2025)), [1]);
        assert_eq!(
            lib.view_months(View::Folder(f2024)).unwrap()[0].photos,
            3,
            "los meses cuentan tarjetas"
        );

        // Portada editada y carpeta que solo tiene fotos en la Papelera.
        lib.conn
            .execute_batch("UPDATE photos SET trashed_at = 1 WHERE id IN (4, 5)")
            .unwrap();
        let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
        let orig = &tree[0];
        assert_eq!(nombres(&orig.children), ["2024"]);
        let y2024 = &orig.children[0];
        assert_eq!((y2024.cover, y2024.cover_edit_version), (Some(2), Some(3)));
        assert!(ids(&lib, View::Folder(f2025)).is_empty());
    }

    #[test]
    fn biblioteca_vacia_y_raiz() {
        let (_dir, lib) = library();
        assert!(lib.folder_tree(FolderKind::Biblioteca).unwrap().is_empty());
        assert!(lib.folder_tree(FolderKind::Origen).unwrap().is_empty());
        foto(&lib, 1, "suelta.jpg", 1);
        foto(&lib, 2, "Originales/a.jpg", 2);
        let tree = lib.folder_tree(FolderKind::Biblioteca).unwrap();
        assert_eq!(nombres(&tree), ["", "Originales"]);
        assert_eq!(tree[0].folder, Some(folder_id(&lib, "")));
        assert_eq!((tree[0].photos, tree[0].cover), (1, Some(1)));
    }

    /// Una importación con sus carpetas de origen; devuelve sus ids por ruta.
    fn importacion(lib: &Library, id: i64, nombre: &str, fecha: i64, rutas: &[&str]) -> Vec<i64> {
        lib.conn
            .execute(
                "INSERT INTO imports (id, source_name, started_at, copied) VALUES (?1, ?2, ?3, 9)",
                params![id, nombre, fecha],
            )
            .unwrap();
        rutas
            .iter()
            .map(|r| {
                lib.conn
                    .query_row(
                        "INSERT INTO source_folders (import_id, path) VALUES (?1, ?2) RETURNING id",
                        params![id, r],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect()
    }

    fn origen(lib: &Library, photo: i64, source_folder: i64) {
        lib.conn
            .execute(
                "UPDATE photos SET source_folder_id = ?2 WHERE id = ?1",
                (photo, source_folder),
            )
            .unwrap();
    }

    #[test]
    fn arbol_de_origen() {
        let (_dir, lib) = library();
        for i in 1..=7 {
            foto(&lib, i, &format!("Originales/2024/{i}.jpg"), i * 100);
        }
        let dcim = importacion(&lib, 1, "DCIM", 1_000, &["", "100CANON", "101CANON"]);
        let takeout = importacion(
            &lib,
            2,
            "Takeout",
            2_000,
            &["Google Fotos/Vacaciones 2019", "Google Fotos/vacaciones 2"],
        );
        // Importación sin fotos fuera de la Papelera: no sale.
        let vacia = importacion(&lib, 3, "USB", 3_000, &[""]);
        origen(&lib, 1, dcim[0]);
        origen(&lib, 2, dcim[1]);
        origen(&lib, 3, dcim[1]);
        origen(&lib, 4, takeout[0]);
        origen(&lib, 5, takeout[1]);
        origen(&lib, 6, vacia[0]);
        lib.conn
            .execute("UPDATE photos SET trashed_at = 1 WHERE id = 6", [])
            .unwrap();
        // La 7 se importó antes de la spec 028: sin origen.

        let tree = lib.folder_tree(FolderKind::Origen).unwrap();
        assert_eq!(nombres(&tree), ["Takeout", "DCIM"]);

        let t = &tree[0];
        assert_eq!(
            t.import,
            Some(ImportInfo {
                id: 2,
                source_name: "Takeout".to_owned(),
                started_at: 2_000,
                copied: 9
            })
        );
        assert_eq!(
            (t.path.as_str(), t.folder, t.photos, t.photos_total),
            ("", None, 0, 2)
        );
        assert_eq!(nombres(&t.children), ["Google Fotos"]);
        let gf = &t.children[0];
        assert_eq!((gf.path.as_str(), gf.folder), ("Google Fotos", None));
        assert_eq!(nombres(&gf.children), ["vacaciones 2", "Vacaciones 2019"]);
        assert_eq!(gf.children[1].path, "Google Fotos/Vacaciones 2019");
        assert_eq!(gf.children[1].folder, Some(takeout[0]));
        // Portada del nodo de la importación: la de su primer hijo.
        assert_eq!(t.cover, Some(5));

        let d = &tree[1];
        assert_eq!((d.folder, d.photos, d.photos_total), (Some(dcim[0]), 1, 3));
        assert_eq!(d.cover, Some(1));
        assert_eq!(nombres(&d.children), ["100CANON"]);
        assert_eq!(d.children[0].path, "100CANON");
        assert_eq!(d.children[0].cover, Some(3));

        assert_eq!(ids(&lib, View::SourceFolder(dcim[1])), [3, 2]);
        assert_eq!(ids(&lib, View::SourceFolder(dcim[0])), [1]);
        assert!(ids(&lib, View::SourceFolder(vacia[0])).is_empty());
    }

    #[test]
    fn serializa_vistas_y_tipo() {
        assert_eq!(
            serde_json::to_string(&View::Folder(3)).unwrap(),
            r#"{"carpeta":3}"#
        );
        assert_eq!(
            serde_json::to_string(&View::SourceFolder(4)).unwrap(),
            r#"{"carpeta_origen":4}"#
        );
        let v: View = serde_json::from_str(r#"{"carpeta_origen":4}"#).unwrap();
        assert_eq!(v, View::SourceFolder(4));
        let k: FolderKind = serde_json::from_str(r#""origen""#).unwrap();
        assert_eq!(k, FolderKind::Origen);
        assert_eq!(
            serde_json::to_string(&FolderKind::Biblioteca).unwrap(),
            r#""biblioteca""#
        );
    }
}
