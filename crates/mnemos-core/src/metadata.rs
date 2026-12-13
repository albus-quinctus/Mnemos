//! Descripción, palabras clave, cámara y objetivo leídos de los archivos
//! (spec 024).
//!
//! Se leen una sola vez por foto (`metadata_at`), como el `.json` de Takeout:
//! si después el usuario quita una etiqueta, reindexar no lo deshace. Nada se
//! escribe en los archivos.
//!
//! Las columnas `rating` y `rating_source` de la migración 0019 ya no se usan.

use std::path::Path;

use mnemos_imaging::XmpData;
use rusqlite::{Connection, params};

use crate::error::Result;
use crate::library::Library;
use crate::paths::RelPath;
use crate::tags::{find_by_name, normalize_tag_name, refresh_search};

/// Lo que se guarda de un archivo. Cada campo falta si el archivo no lo trae.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileMeta {
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
}

impl FileMeta {
    /// Lee el XMP incrustado y la cámara de `path`. Solo lee el archivo.
    pub(crate) fn of_file(path: &Path) -> Self {
        let xmp = if mnemos_imaging::is_video(path) {
            XmpData::default()
        } else {
            mnemos_imaging::read_xmp(path).unwrap_or_default()
        };
        let camera = mnemos_imaging::camera_info(path).unwrap_or_default();
        FileMeta {
            description: xmp.description,
            keywords: xmp.keywords,
            camera: camera.camera,
            lens: camera.lens,
        }
    }

    /// Lo del `.xmp` junto al archivo de origen gana a lo del archivo, campo
    /// a campo, como en Lightroom o darktable. Las palabras clave se suman,
    /// primero las del `.xmp`.
    pub(crate) fn with_sidecar(mut self, sidecar: XmpData) -> Self {
        self.description = sidecar.description.or(self.description);
        let mut keywords = sidecar.keywords;
        for k in self.keywords {
            if !keywords
                .iter()
                .any(|o| o.to_lowercase() == k.to_lowercase())
            {
                keywords.push(k);
            }
        }
        self.keywords = keywords;
        self
    }
}

/// `.xmp` junto a `src`: `foto.CR2.xmp` (darktable, digiKam) y, si no existe,
/// `foto.xmp` (Lightroom, Bridge), con la extensión en minúsculas o
/// mayúsculas. Solo lee.
pub(crate) fn sidecar_of(src: &Path) -> Option<XmpData> {
    let dir = src.parent()?;
    let name = src.file_name()?.to_str()?;
    let stem = src.file_stem()?.to_str()?;
    [name, stem]
        .iter()
        .flat_map(|base| ["xmp", "XMP"].map(|ext| dir.join(format!("{base}.{ext}"))))
        .find(|p| p.is_file())
        .and_then(|p| mnemos_imaging::read_xmp_sidecar(&p))
}

/// Guarda `meta` en la foto `id` si todavía no se leyó (`metadata_at` es
/// NULL). La descripción solo se pone si estaba vacía (la de Takeout gana).
/// Las palabras clave se convierten en etiquetas. Devuelve si se aplicó.
pub(crate) fn apply(conn: &Connection, id: i64, meta: &FileMeta) -> Result<bool> {
    let applied = conn.execute(
        "UPDATE photos SET
             description = coalesce(description, ?2),
             camera      = coalesce(camera, ?3),
             lens        = coalesce(lens, ?4),
             metadata_at = unixepoch()
         WHERE id = ?1 AND metadata_at IS NULL",
        params![id, meta.description, meta.camera, meta.lens],
    )? > 0;
    if !applied || meta.keywords.is_empty() {
        return Ok(applied);
    }
    let mut tagged = false;
    for keyword in &meta.keywords {
        let Ok(name) = normalize_tag_name(keyword) else {
            continue;
        };
        let tag = match find_by_name(conn, &name)? {
            Some(tag) => tag,
            None => {
                conn.execute("INSERT INTO tags (name) VALUES (?1)", [&name])?;
                conn.last_insert_rowid()
            }
        };
        tagged |= conn.execute(
            "INSERT OR IGNORE INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
            params![id, tag],
        )? > 0;
    }
    if tagged {
        refresh_search(conn, &[id])?;
    }
    Ok(true)
}

/// Fotos de la base que aún no tienen los metadatos del archivo.
pub(crate) fn pending(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt =
        conn.prepare("SELECT id, rel_path FROM photos WHERE metadata_at IS NULL ORDER BY id")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

impl Library {
    /// Lee el XMP y la cámara de las fotos que todavía no
    /// los tienen, por ejemplo las importadas antes de la spec 024. Las fotos
    /// que no están en el disco se dejan para otra vez. Devuelve cuántas se
    /// leyeron. Solo lee los archivos.
    pub fn read_pending_metadata(&mut self) -> Result<u64> {
        let pending = pending(&self.conn)?;
        let mut done = 0;
        // Por lotes, para no tener la base bloqueada mucho rato.
        for chunk in pending.chunks(200) {
            let tx = self.conn.transaction()?;
            for (id, rel) in chunk {
                let path = RelPath::new(rel)?.to_path(&self.root);
                if !path.is_file() {
                    continue;
                }
                if apply(&tx, *id, &FileMeta::of_file(&path))? {
                    done += 1;
                }
            }
            tx.commit()?;
        }
        Ok(done)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use super::*;
    use crate::tags::tests::found;

    pub(crate) const NS: &str = r#"xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/""#;

    /// Paquete XMP con descripción y palabras clave.
    pub(crate) fn xmp(description: &str, keywords: &[&str]) -> String {
        let items: String = keywords
            .iter()
            .map(|k| format!("<rdf:li>{k}</rdf:li>"))
            .collect();
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF {NS}><rdf:Description><dc:description><rdf:Alt><rdf:li xml:lang="x-default">{description}</rdf:li></rdf:Alt></dc:description><dc:subject><rdf:Bag>{items}</rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#
        )
    }

    /// PNG mínimo (cabecera) con un XMP en un fragmento `iTXt`.
    pub(crate) fn write_png_with_xmp(path: &Path, salt: &[u8], packet: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8], data: &[u8]| {
            v.extend((data.len() as u32).to_be_bytes());
            v.extend(kind);
            v.extend(data);
            v.extend([0, 0, 0, 0]);
        };
        let mut ihdr = 4u32.to_be_bytes().to_vec();
        ihdr.extend(3u32.to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
        itxt.extend(packet.as_bytes());
        chunk(b"iTXt", &itxt);
        chunk(b"tEXt", salt);
        chunk(b"IEND", &[]);
        fs::write(path, v).unwrap();
    }

    fn row(lib: &Library, id: i64) -> (Option<String>, bool) {
        lib.conn
            .query_row(
                "SELECT description, metadata_at IS NOT NULL FROM photos WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    fn tag_names(lib: &Library, id: i64) -> Vec<String> {
        lib.photo_tags(id)
            .unwrap()
            .into_iter()
            .map(|t| t.name)
            .collect()
    }

    fn meta(keywords: &[&str]) -> FileMeta {
        FileMeta {
            description: Some("Del XMP".into()),
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            camera: Some("Canon EOS 80D".into()),
            lens: None,
        }
    }

    #[test]
    fn aplica_una_sola_vez() {
        let (_dir, mut lib) = crate::tags::tests::library(1);
        assert!(apply(&lib.conn, 1, &meta(&["Playa"])).unwrap());
        assert_eq!(row(&lib, 1), (Some("Del XMP".into()), true));
        assert_eq!(tag_names(&lib, 1), ["Playa"]);
        assert_eq!(found(&lib, "playa"), [1]);

        // El usuario quita la etiqueta: una segunda lectura no cambia nada.
        let tag = lib.tags().unwrap()[0].id;
        lib.remove_tag(&[1], tag).unwrap();
        assert!(!apply(&lib.conn, 1, &meta(&["Playa"])).unwrap());
        assert!(tag_names(&lib, 1).is_empty());
    }

    #[test]
    fn respeta_la_descripcion_que_ya_hay() {
        let (_dir, lib) = crate::tags::tests::library(1);
        lib.conn
            .execute(
                "UPDATE photos SET description = 'De Takeout' WHERE id = 1",
                [],
            )
            .unwrap();
        apply(&lib.conn, 1, &meta(&[])).unwrap();
        assert_eq!(row(&lib, 1), (Some("De Takeout".into()), true));
    }

    #[test]
    fn reutiliza_etiquetas_y_descarta_nombres_invalidos() {
        let (_dir, mut lib) = crate::tags::tests::library(1);
        lib.create_tag("Montaña").unwrap();
        apply(&lib.conn, 1, &meta(&["montaña", "\u{7}", "Gatos"])).unwrap();
        let mut names = tag_names(&lib, 1);
        names.sort();
        assert_eq!(names, ["Gatos", "Montaña"]);
        assert_eq!(lib.tags().unwrap().len(), 2);
    }

    #[test]
    fn lee_el_xmp_de_un_archivo() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.png");
        write_png_with_xmp(&p, b"a", &xmp("Hola", &["Uno", "Dos"]));
        let m = FileMeta::of_file(&p);
        assert_eq!(m.description.as_deref(), Some("Hola"));
        assert_eq!(m.keywords, ["Uno", "Dos"]);
        assert_eq!(m.camera, None);
    }

    /// Descripción de cada foto, por ruta.
    fn descriptions(lib: &Library) -> Vec<(String, Option<String>)> {
        let mut stmt = lib
            .conn
            .prepare("SELECT rel_path, description FROM photos ORDER BY rel_path")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn importar_lee_descripcion_y_palabras_clave() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        write_png_with_xmp(
            &src.join("a.png"),
            b"a",
            &xmp("Subida", &["Picos", "Montaña"]),
        );
        crate::index::tests::write_png(&src.join("b.png"), 4, 3, b"b");
        lib.import_from(&src).unwrap();

        let r = descriptions(&lib);
        assert_eq!(r.len(), 2);
        let a = r.iter().find(|x| x.0.ends_with("a.png")).unwrap();
        assert_eq!(a.1.as_deref(), Some("Subida"));
        let b = r.iter().find(|x| x.0.ends_with("b.png")).unwrap();
        assert_eq!(b.1, None);
        assert_eq!(found(&lib, "picos").len(), 1);
        let mut names: Vec<String> = lib.tags().unwrap().into_iter().map(|t| t.name).collect();
        names.sort();
        assert_eq!(names, ["Montaña", "Picos"]);
        // Todas leídas: no queda nada pendiente.
        assert!(pending(&lib.conn).unwrap().is_empty());
    }

    #[test]
    fn reindexar_rellena_una_biblioteca_antigua_una_sola_vez() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        write_png_with_xmp(&src.join("a.png"), b"a", &xmp("Hola", &["Playa"]));
        lib.import_from(&src).unwrap();
        // Como si se hubiera importado antes de la spec 024.
        lib.conn
            .execute_batch(
                "UPDATE photos SET description = NULL, metadata_at = NULL;
                 DELETE FROM photo_tags; DELETE FROM tags;
                 UPDATE photo_search SET tags = '';",
            )
            .unwrap();
        assert_eq!(found(&lib, "playa"), Vec::<i64>::new());

        lib.index().unwrap();
        assert_eq!(descriptions(&lib)[0].1.as_deref(), Some("Hola"));
        assert_eq!(found(&lib, "playa").len(), 1);

        // El usuario cambia la descripción y quita la etiqueta; reindexar no
        // lo deshace.
        let tag = lib.tags().unwrap()[0].id;
        let id = found(&lib, "playa")[0];
        lib.remove_tag(&[id], tag).unwrap();
        lib.conn
            .execute("UPDATE photos SET description = 'Mía'", [])
            .unwrap();
        lib.index().unwrap();
        assert_eq!(descriptions(&lib)[0].1.as_deref(), Some("Mía"));
        assert!(lib.photo_tags(id).unwrap().is_empty());
    }

    #[test]
    fn las_fotos_que_faltan_quedan_pendientes() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        write_png_with_xmp(&src.join("a.png"), b"a", &xmp("", &[]));
        lib.import_from(&src).unwrap();
        let rel: String = lib
            .conn
            .query_row("SELECT rel_path FROM photos", [], |r| r.get(0))
            .unwrap();
        lib.conn
            .execute("UPDATE photos SET metadata_at = NULL", [])
            .unwrap();
        let path = lib.root.join(&rel);
        let saved = dir.path().join("fuera.png");
        fs::rename(&path, &saved).unwrap();
        assert_eq!(lib.read_pending_metadata().unwrap(), 0);
        assert_eq!(pending(&lib.conn).unwrap().len(), 1);
        fs::rename(&saved, &path).unwrap();
        assert_eq!(lib.read_pending_metadata().unwrap(), 1);
    }

    #[test]
    fn el_xmp_suelto_gana() {
        let file = meta(&["Playa"]);
        let sidecar = XmpData {
            description: None,
            keywords: vec!["playa".into(), "Verano".into()],
        };
        let merged = file.with_sidecar(sidecar);
        assert_eq!(merged.description.as_deref(), Some("Del XMP"));
        assert_eq!(merged.keywords, ["playa", "Verano"]);
    }

    fn description_of(lib: &Library, name: &str) -> String {
        descriptions(lib)
            .into_iter()
            .find(|r| r.0.ends_with(name))
            .unwrap_or_else(|| panic!("falta {name}"))
            .1
            .unwrap_or_default()
    }

    #[test]
    fn importar_usa_el_xmp_junto_al_origen() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        // Incrustado y al lado: gana el de al lado.
        write_png_with_xmp(&src.join("a.png"), b"a", &xmp("Dentro", &["Dentro"]));
        fs::write(src.join("a.png.xmp"), xmp("Fuera", &["Fuera"])).unwrap();
        // foto.xmp de Lightroom para el RAW y el JPEG, salvo el que tiene el suyo.
        crate::index::tests::write_png(&src.join("b.png"), 4, 3, b"b");
        crate::index::tests::write_png(&src.join("b.webp"), 4, 3, b"c");
        fs::write(src.join("b.xmp"), xmp("Lightroom", &[])).unwrap();
        crate::index::tests::write_png(&src.join("c.png"), 4, 3, b"d");
        fs::write(src.join("c.xmp"), xmp("General", &[])).unwrap();
        fs::write(src.join("c.png.XMP"), xmp("Propio", &[])).unwrap();
        // Un .xmp mal formado se ignora.
        write_png_with_xmp(&src.join("d.png"), b"e", &xmp("Incrustada", &[]));
        fs::write(src.join("d.png.xmp"), "<x:xmpmeta><rdf:RDF>").unwrap();
        let report = lib.import_from(&src).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        assert_eq!(description_of(&lib, "a.png"), "Fuera");
        assert_eq!(description_of(&lib, "/b.png"), "Lightroom");
        assert_eq!(description_of(&lib, "/b.webp"), "Lightroom");
        assert_eq!(description_of(&lib, "c.png"), "Propio");
        assert_eq!(description_of(&lib, "d.png"), "Incrustada");
        let mut names: Vec<String> = lib.tags().unwrap().into_iter().map(|t| t.name).collect();
        names.sort();
        assert_eq!(names, ["Dentro", "Fuera"]);
        // Los .xmp no se copian a la biblioteca.
        let copied: Vec<_> = walkdir::WalkDir::new(lib.root.join(crate::library::ORIGINALS_DIR))
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("xmp"))
            })
            .collect();
        assert!(copied.is_empty());
    }

    /// Lo que escribe Lightroom Classic al guardar los metadatos en un JPEG:
    /// la valoración como atributo y todo en un solo `rdf:Description`.
    const LIGHTROOM: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000 1.000000, 0000/00/00-00:00:00">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:lr="http://ns.adobe.com/lightroom/1.0/"
   xmp:Rating="4">
   <dc:subject>
    <rdf:Bag>
     <rdf:li>Montaña</rdf:li>
     <rdf:li>Picos de Europa</rdf:li>
    </rdf:Bag>
   </dc:subject>
   <lr:hierarchicalSubject>
    <rdf:Bag>
     <rdf:li>Lugares|Picos de Europa</rdf:li>
    </rdf:Bag>
   </lr:hierarchicalSubject>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

    /// Lo que escribe darktable en una exportación o en su `.xmp`: otros
    /// prefijos y la valoración como elemento.
    const DARKTABLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="XMP Core 4.4.0-Exiv2">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:darktable="http://darktable.sf.net/"
    xmlns:d="http://purl.org/dc/elements/1.1/"
   darktable:xmp_version="5">
   <xmp:Rating>4</xmp:Rating>
   <d:subject>
    <rdf:Seq>
     <rdf:li>Gatos</rdf:li>
     <rdf:li>Nieve</rdf:li>
    </rdf:Seq>
   </d:subject>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    /// Lo que escriben el Explorador y Fotos de Windows al poner estrellas y
    /// etiquetas: un `rdf:Description` por espacio de nombres con el mismo
    /// `rdf:about`, la valoración también en porcentaje
    /// (`MicrosoftPhoto:Rating`), las etiquetas repetidas en
    /// `MicrosoftPhoto:LastKeywordXMP`, `xmlns:rdf` declarado otra vez en cada
    /// `rdf:Bag`, comillas simples en `xpacket` con el BOM dentro y relleno de
    /// espacios al final.
    fn windows() -> String {
        const ABOUT: &str = "uuid:faf5bdd5-ba3d-11da-ad31-d33d75182f1b";
        const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
        format!(
            "<?xpacket begin='\u{FEFF}' id='W5M0MpCehiHzreSzNTczkc9d'?>\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{RDF}\">\
<rdf:Description rdf:about=\"{ABOUT}\" xmlns:MicrosoftPhoto=\"http://ns.microsoft.com/photo/1.0/\">\
<MicrosoftPhoto:Rating>75</MicrosoftPhoto:Rating></rdf:Description>\
<rdf:Description rdf:about=\"{ABOUT}\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\
<xmp:Rating>4</xmp:Rating></rdf:Description>\
<rdf:Description rdf:about=\"{ABOUT}\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
<dc:subject><rdf:Bag xmlns:rdf=\"{RDF}\"><rdf:li>Vacaciones</rdf:li><rdf:li>Playa</rdf:li></rdf:Bag></dc:subject>\
<dc:title><rdf:Alt xmlns:rdf=\"{RDF}\"><rdf:li xml:lang=\"x-default\">Título de Windows</rdf:li></rdf:Alt></dc:title>\
</rdf:Description>\
<rdf:Description rdf:about=\"{ABOUT}\" xmlns:MicrosoftPhoto=\"http://ns.microsoft.com/photo/1.0/\">\
<MicrosoftPhoto:LastKeywordXMP><rdf:Bag xmlns:rdf=\"{RDF}\"><rdf:li>Vacaciones</rdf:li><rdf:li>Playa</rdf:li></rdf:Bag></MicrosoftPhoto:LastKeywordXMP>\
</rdf:Description></rdf:RDF></x:xmpmeta>{relleno}<?xpacket end='w'?>",
            relleno = " ".repeat(2048)
        )
    }

    /// JPEG de 8 × 8 de un color, con `paquete` en un APP1 de XMP justo
    /// después del SOI.
    fn write_jpeg_with_xmp(path: &Path, color: u8, paquete: Option<&str>) {
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(8, 8, image::Rgb([color, 90, 200]))
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        if let Some(paquete) = paquete {
            let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
            seg.extend(paquete.as_bytes());
            let mut app1 = vec![0xFF, 0xE1];
            app1.extend(((seg.len() + 2) as u16).to_be_bytes());
            app1.extend(seg);
            jpeg.splice(2..2, app1);
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, jpeg).unwrap();
    }

    /// Etiquetas de la foto importada cuyo `rel_path` acaba en `name`.
    fn tags_of(lib: &Library, name: &str) -> Vec<String> {
        let id: i64 = lib
            .conn
            .query_row(
                "SELECT id FROM photos WHERE rel_path LIKE '%/' || ?1",
                [name],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| panic!("falta {name}"));
        let mut names = tag_names(lib, id);
        names.sort();
        names
    }

    #[test]
    fn importar_lee_las_palabras_clave_de_lightroom_darktable_y_windows() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(&dir.path().join("Biblioteca")).unwrap();
        let src = dir.path().join("Camara");
        write_jpeg_with_xmp(&src.join("lightroom.jpg"), 10, Some(LIGHTROOM));
        write_jpeg_with_xmp(&src.join("darktable.jpg"), 60, Some(DARKTABLE));
        // darktable deja además su `.xmp` junto al original sin tocarlo.
        write_jpeg_with_xmp(&src.join("suelto.jpg"), 110, None);
        fs::write(src.join("suelto.jpg.xmp"), DARKTABLE).unwrap();
        write_jpeg_with_xmp(&src.join("windows.jpg"), 160, Some(&windows()));
        let report = lib.import_from(&src).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.copied, 4);

        assert_eq!(
            tags_of(&lib, "lightroom.jpg"),
            ["Montaña", "Picos de Europa"]
        );
        assert_eq!(tags_of(&lib, "darktable.jpg"), ["Gatos", "Nieve"]);
        assert_eq!(tags_of(&lib, "suelto.jpg"), ["Gatos", "Nieve"]);
        // Ni repetidas por `LastKeywordXMP` ni el título como etiqueta.
        assert_eq!(tags_of(&lib, "windows.jpg"), ["Playa", "Vacaciones"]);
        assert_eq!(description_of(&lib, "windows.jpg"), "");
        assert_eq!(found(&lib, "vacaciones").len(), 1);
        // Las estrellas se quitaron (nota del 6 dic en la spec 024): la
        // valoración del XMP no se guarda.
        let rated: i64 = lib
            .conn
            .query_row("SELECT count(*) FROM photos WHERE rating <> 0", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rated, 0);
    }
}
