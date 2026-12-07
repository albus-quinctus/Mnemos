//! Fotos con movimiento (spec 025): dónde está el vídeo incrustado al final
//! de un JPEG o un HEIC.
//!
//! Se reconocen cuatro formas, en este orden: el XMP de Motion Photo 1.0
//! (Pixel y Samsung recientes), el XMP antiguo de MicroVideo (`MVIMG_`), la
//! caja `mpvd` de los HEIC de Samsung y el remolque SEF de Samsung. Solo se
//! leen la cabecera XMP, el final del archivo y unas pocas cajas o entradas
//! con `seek`: nunca el archivo entero. Nunca se escribe.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;

use crate::video::{VideoInfo, header, read_info};

/// Extensiones en las que se busca un clip.
const JPEG_EXTENSIONS: &[&str] = &["jpg", "jpeg", "jpe", "jfif"];
const HEIF_EXTENSIONS: &[&str] = &["heic", "heif"];

/// Un clip más pequeño no es un vídeo de verdad.
const MIN_CLIP: u64 = 1024;

/// Como mucho se leen estos bytes del final del archivo (directorio SEF).
const TAIL_MAX: u64 = 64 * 1024;

/// Tope de cajas recorridas al buscar `mpvd`, por si el archivo está dañado.
const MAX_TOP_BOXES: usize = 1000;

/// Tope de entradas de un directorio SEF y de la longitud de sus nombres.
const SEF_MAX_ENTRIES: u32 = 1000;
const SEF_MAX_NAME: u32 = 256;

const NS_CAMERA: &str = "http://ns.google.com/photos/1.0/camera/";
const NS_CONTAINER: &str = "http://ns.google.com/photos/1.0/container/";
const NS_ITEM: &str = "http://ns.google.com/photos/1.0/container/item/";

/// Dónde está el vídeo dentro del archivo de la foto.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MotionClip {
    /// Bytes desde el principio del archivo hasta el comienzo del vídeo.
    pub offset: u64,
    /// Bytes que ocupa el vídeo.
    pub length: u64,
    /// Instante del vídeo que coincide con la foto, en microsegundos.
    pub frame_us: Option<i64>,
    /// `video/mp4`, o `video/quicktime` si la marca de `ftyp` es `qt  `.
    pub mime: &'static str,
}

/// Clip incrustado en una foto JPEG o HEIC, o `None` si no lleva ninguno
/// válido. Un clip solo vale si cabe en el archivo, ocupa al menos 1 KB y
/// empieza con una caja `ftyp`. Solo lee el archivo.
pub fn motion_clip(path: &Path) -> Option<MotionClip> {
    let jpeg = crate::has_extension(path, JPEG_EXTENSIONS);
    let heif = crate::has_extension(path, HEIF_EXTENSIONS);
    if !jpeg && !heif {
        return None;
    }
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut r = BufReader::new(file);

    if jpeg && let Some(clip) = from_xmp(path, &mut r, len) {
        return Some(clip);
    }
    if heif
        && let Some((offset, length)) = mpvd(&mut r, len)
        && let Some(clip) = validate(&mut r, len, offset, length, None, true)
    {
        return Some(clip);
    }
    let (offset, length) = sef(&mut r, len)?;
    validate(&mut r, len, offset, length, None, false)
}

/// Datos del vídeo (spec 019) de un clip incrustado, leyendo solo su `moov`.
pub fn video_info_at(path: &Path, offset: u64, length: u64) -> Option<VideoInfo> {
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if offset.checked_add(length)? > len {
        return None;
    }
    let mut w = Window::new(BufReader::new(file), offset, length).ok()?;
    read_info(&mut w, length)
}

/// Lector que ve solo los bytes `offset..offset + length` de otro, como si
/// fueran un archivo entero.
struct Window<R> {
    inner: R,
    offset: u64,
    length: u64,
    pos: u64,
}

impl<R: Read + Seek> Window<R> {
    fn new(mut inner: R, offset: u64, length: u64) -> io::Result<Self> {
        inner.seek(SeekFrom::Start(offset))?;
        Ok(Self {
            inner,
            offset,
            length,
            pos: 0,
        })
    }
}

impl<R: Read + Seek> Read for Window<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.length.saturating_sub(self.pos);
        let max = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        if max == 0 {
            return Ok(0);
        }
        let n = self.inner.read(&mut buf[..max])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for Window<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.length.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        let target = target.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "posición fuera de la ventana")
        })?;
        let real = self
            .offset
            .checked_add(target)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "posición enorme"))?;
        self.inner.seek(SeekFrom::Start(real))?;
        self.pos = target;
        Ok(target)
    }
}

/// Comprueba un clip y le pone su tipo. `exact`: el clip tiene que acabar
/// justo al final del archivo (reglas 1 a 3).
fn validate(
    r: &mut (impl Read + Seek),
    file_len: u64,
    offset: u64,
    length: u64,
    frame_us: Option<i64>,
    exact: bool,
) -> Option<MotionClip> {
    let end = offset.checked_add(length)?;
    if end > file_len || (exact && end != file_len) || length < MIN_CLIP {
        return None;
    }
    r.seek(SeekFrom::Start(offset)).ok()?;
    let mut head = [0u8; 12];
    r.read_exact(&mut head).ok()?;
    if &head[4..8] != b"ftyp" {
        return None;
    }
    let mime = if &head[8..12] == b"qt  " {
        "video/quicktime"
    } else {
        "video/mp4"
    };
    Some(MotionClip {
        offset,
        length,
        frame_us,
        mime,
    })
}

/// Reglas 1 y 2: el XMP de la cabecera del JPEG.
fn from_xmp(path: &Path, r: &mut (impl Read + Seek), len: u64) -> Option<MotionClip> {
    let packet = crate::xmp::xmp_packet(path)?;
    let text = std::str::from_utf8(packet.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&packet)).ok()?;
    let m = parse_motion_xmp(text).ok()?;

    let flag = |v: &Option<String>| v.as_deref().map(str::trim) == Some("1");
    let number = |v: &Option<String>| v.as_deref().and_then(|s| s.trim().parse::<i64>().ok());
    let frame = |v: &Option<String>| number(v).filter(|&us| us >= 0);

    if flag(&m.motion_photo) {
        let length = m
            .items
            .iter()
            .find(|i| i.semantic.as_deref().map(str::trim) == Some("MotionPhoto"))
            .and_then(|i| i.length.as_deref())
            .and_then(|s| s.trim().parse::<u64>().ok());
        if let Some(length) = length
            && let Some(offset) = len.checked_sub(length)
            && let Some(clip) = validate(r, len, offset, length, frame(&m.motion_frame), true)
        {
            return Some(clip);
        }
    }
    if flag(&m.micro_video)
        && let Some(length) = number(&m.micro_offset).and_then(|n| u64::try_from(n).ok())
        && let Some(offset) = len.checked_sub(length)
        && let Some(clip) = validate(r, len, offset, length, frame(&m.micro_frame), true)
    {
        return Some(clip);
    }
    None
}

/// Lo que interesa del XMP de una foto con movimiento.
#[derive(Default)]
struct MotionXmp {
    motion_photo: Option<String>,
    motion_frame: Option<String>,
    micro_video: Option<String>,
    micro_offset: Option<String>,
    micro_frame: Option<String>,
    items: Vec<Item>,
}

/// Un `Container:Item` del directorio.
#[derive(Default)]
struct Item {
    semantic: Option<String>,
    length: Option<String>,
}

impl MotionXmp {
    fn camera(&mut self, local: &str, value: String) {
        let slot = match local {
            "MotionPhoto" => &mut self.motion_photo,
            "MotionPhotoPresentationTimestampUs" => &mut self.motion_frame,
            "MicroVideo" => &mut self.micro_video,
            "MicroVideoOffset" => &mut self.micro_offset,
            "MicroVideoPresentationTimestampUs" => &mut self.micro_frame,
            _ => return,
        };
        slot.get_or_insert(value);
    }
}

impl Item {
    fn set(&mut self, local: &str, value: String) {
        let slot = match local {
            "Semantic" => &mut self.semantic,
            "Length" => &mut self.length,
            _ => return,
        };
        slot.get_or_insert(value);
    }
}

/// Propiedad cuyo texto se está leyendo.
enum Target {
    Camera(String),
    Item(String),
}

/// Fallo al leer el XML: el paquete se ignora entero.
struct Malformed;

impl From<quick_xml::Error> for Malformed {
    fn from(_: quick_xml::Error) -> Self {
        Malformed
    }
}

impl From<quick_xml::events::attributes::AttrError> for Malformed {
    fn from(_: quick_xml::events::attributes::AttrError) -> Self {
        Malformed
    }
}

/// Lee las propiedades por su espacio de nombres, no por su prefijo
/// (`Camera:` y `GCamera:` son el mismo). Valen como atributo o como
/// elemento hijo. Como en `xmp.rs`, no se resuelven DTD ni entidades propias.
fn parse_motion_xmp(text: &str) -> Result<MotionXmp, Malformed> {
    let mut reader = NsReader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut out = MotionXmp::default();
    let mut depth = 0usize;
    // Profundidad del `Container:Item` abierto.
    let mut item: Option<(Item, usize)> = None;
    // Propiedad abierta, su texto y su profundidad.
    let mut target: Option<(Target, String, usize)> = None;

    loop {
        let (ns, event) = reader.read_resolved_event()?;
        let ns = namespace(&ns);
        match event {
            Event::Start(e) => {
                depth += 1;
                let local: &str = e.local_name().into_inner();
                let local = local.to_owned();
                let is_item = ns.as_deref() == Some(NS_CONTAINER) && local == "Item";
                if is_item {
                    item = Some((Item::default(), depth));
                }
                attributes(&reader, &e, &mut out, item.as_mut().map(|(i, _)| i))?;
                if target.is_none() && !is_item {
                    target = match ns.as_deref() {
                        Some(NS_CAMERA) => Some((Target::Camera(local), String::new(), depth)),
                        Some(NS_ITEM) if item.is_some() => {
                            Some((Target::Item(local), String::new(), depth))
                        }
                        _ => None,
                    };
                }
            }
            Event::Text(e) => {
                if let Some((_, buf, _)) = target.as_mut() {
                    buf.push_str(&e.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::CData(e) => {
                if let Some((_, buf, _)) = target.as_mut() {
                    buf.push_str(&e);
                }
            }
            Event::GeneralRef(e) => {
                let c = match e.resolve_char_ref()? {
                    Some(c) => c.to_string(),
                    None => {
                        let name: &str = &e;
                        resolve_predefined_entity(name).ok_or(Malformed)?.to_owned()
                    }
                };
                if let Some((_, buf, _)) = target.as_mut() {
                    buf.push_str(&c);
                }
            }
            Event::End(_) => {
                if target.as_ref().is_some_and(|(_, _, d)| *d == depth)
                    && let Some((t, text, _)) = target.take()
                {
                    match t {
                        Target::Camera(local) => out.camera(&local, text),
                        Target::Item(local) => {
                            if let Some((i, _)) = item.as_mut() {
                                i.set(&local, text);
                            }
                        }
                    }
                }
                if item.as_ref().is_some_and(|(_, d)| *d == depth)
                    && let Some((i, _)) = item.take()
                {
                    out.items.push(i);
                }
                depth = depth.checked_sub(1).ok_or(Malformed)?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(Malformed);
    }
    Ok(out)
}

fn namespace(ns: &ResolveResult<'_>) -> Option<String> {
    match ns {
        ResolveResult::Bound(n) => Some(n.0.to_owned()),
        _ => None,
    }
}

/// Atributos de la cámara y, dentro de un `Container:Item`, los del elemento.
fn attributes(
    reader: &NsReader<&[u8]>,
    e: &BytesStart<'_>,
    out: &mut MotionXmp,
    item: Option<&mut Item>,
) -> Result<(), Malformed> {
    let mut item = item;
    for attr in e.attributes() {
        let attr = attr?;
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let ns = namespace(&ns);
        let local: &str = local.as_ref();
        match ns.as_deref() {
            Some(NS_CAMERA) => {
                let value = attr.normalized_value(XmlVersion::Implicit1_0)?.into_owned();
                out.camera(local, value);
            }
            Some(NS_ITEM) => {
                if let Some(i) = item.as_deref_mut() {
                    let value = attr.normalized_value(XmlVersion::Implicit1_0)?.into_owned();
                    i.set(local, value);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Regla 3: caja `mpvd` al nivel superior, la última del archivo. Devuelve su
/// contenido como (posición, longitud).
fn mpvd(r: &mut (impl Read + Seek), len: u64) -> Option<(u64, u64)> {
    let mut pos = 0;
    let mut last = None;
    for _ in 0..MAX_TOP_BOXES {
        if pos + 8 > len {
            break;
        }
        let h = header(r, pos, len)?;
        if h.end <= pos {
            return None;
        }
        last = Some(h);
        pos = last.as_ref()?.end;
    }
    let last = last?;
    (pos == len && &last.kind == b"mpvd").then(|| (last.start, last.end - last.start))
}

/// Regla 4: remolque SEF de Samsung. El archivo acaba en la longitud del
/// directorio (u32 LE) y `SEFT`. El directorio empieza en `SEFH`, versión
/// (u32), número de entradas (u32) y entradas de 12 bytes: u16 reservado, u16
/// tipo, u32 distancia hacia atrás desde `SEFH` hasta el bloque y u32 longitud
/// del bloque. Cada bloque empieza con u16 reservado, u16 tipo, u32 longitud
/// del nombre y el nombre; después van los datos. Todo en little endian.
fn sef(r: &mut (impl Read + Seek), len: u64) -> Option<(u64, u64)> {
    if len < 8 {
        return None;
    }
    r.seek(SeekFrom::Start(len - 8)).ok()?;
    let mut tail = [0u8; 8];
    r.read_exact(&mut tail).ok()?;
    if &tail[4..8] != b"SEFT" {
        return None;
    }
    let dir_len = u64::from(le32(&tail, 0)?);
    if dir_len < 12 || dir_len + 8 > TAIL_MAX.min(len) {
        return None;
    }
    let dir_pos = len - 8 - dir_len;
    r.seek(SeekFrom::Start(dir_pos)).ok()?;
    let mut dir = vec![0u8; usize::try_from(dir_len).ok()?];
    r.read_exact(&mut dir).ok()?;
    if &dir[0..4] != b"SEFH" {
        return None;
    }
    let count = le32(&dir, 8)?;
    if count > SEF_MAX_ENTRIES || 12 + 12 * u64::from(count) > dir_len {
        return None;
    }
    for i in 0..count as usize {
        let entry = 12 + 12 * i;
        let back = u64::from(le32(&dir, entry + 4)?);
        let size = u64::from(le32(&dir, entry + 8)?);
        if back > dir_pos || size > back || size < 8 {
            return None;
        }
        let block = dir_pos - back;
        r.seek(SeekFrom::Start(block)).ok()?;
        let mut head = [0u8; 8];
        r.read_exact(&mut head).ok()?;
        let name_len = le32(&head, 4)?;
        if name_len > SEF_MAX_NAME || 8 + u64::from(name_len) > size {
            continue;
        }
        let mut name = vec![0u8; name_len as usize];
        r.read_exact(&mut name).ok()?;
        if name != b"MotionPhoto_Data" {
            continue;
        }
        let data = block + 8 + u64::from(name_len);
        let data_len = size - 8 - u64::from(name_len);
        // Algunos móviles guardan aquí solo la posición y la longitud
        // absolutas del vídeo: `mpv2` y dos u32 en big endian.
        if data_len == 12 {
            let mut d = [0u8; 12];
            r.read_exact(&mut d).ok()?;
            if &d[0..4] == b"mpv2" {
                let offset = u64::from(u32::from_be_bytes([d[4], d[5], d[6], d[7]]));
                let length = u64::from(u32::from_be_bytes([d[8], d[9], d[10], d[11]]));
                return Some((offset, length));
            }
        }
        return Some((data, data_len));
    }
    None
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    /// MP4 pequeño (`ftyp`, `moov` de 2,5 s y relleno) de al menos 1 KB.
    fn mp4(brand: &[u8; 4]) -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&2500u32.to_be_bytes());
        [
            bx(b"ftyp", &[&brand[..], &[0, 0, 0, 0], b"isom"].concat()),
            bx(b"moov", &bx(b"mvhd", &mvhd)),
            bx(b"free", &[0; 1200]),
        ]
        .concat()
    }

    /// JPEG mínimo con el XMP dado en un APP1, sin datos de imagen.
    fn jpeg(xmp: &str) -> Vec<u8> {
        let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        seg.extend_from_slice(xmp.as_bytes());
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(((seg.len() + 2) as u16).to_be_bytes());
        out.extend(seg);
        out.extend([0xFF, 0xDA, 0x00, 0x02, 0x00, 0x00, 0xFF, 0xD9]);
        out
    }

    fn motion_photo_xmp(length: usize, timestamp: i64) -> String {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:GCamera="{NS_CAMERA}"
    xmlns:Container="{NS_CONTAINER}"
    xmlns:Item="{NS_ITEM}"
    GCamera:MotionPhoto="1"
    GCamera:MotionPhotoVersion="1"
    GCamera:MotionPhotoPresentationTimestampUs="{timestamp}">
   <Container:Directory>
    <rdf:Seq>
     <rdf:li rdf:parseType="Resource">
      <Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0" Item:Padding="0"/>
     </rdf:li>
     <rdf:li rdf:parseType="Resource">
      <Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{length}" Item:Padding="0"/>
     </rdf:li>
    </rdf:Seq>
   </Container:Directory>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#
        )
    }

    fn escribe(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn lee_un_motion_photo_de_pixel() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let foto = jpeg(&motion_photo_xmp(video.len(), 1_234_567));
        let p = escribe(
            dir.path(),
            "PXL_1.MP.jpg",
            &[foto.clone(), video.clone()].concat(),
        );
        assert_eq!(
            motion_clip(&p),
            Some(MotionClip {
                offset: foto.len() as u64,
                length: video.len() as u64,
                frame_us: Some(1_234_567),
                mime: "video/mp4",
            })
        );
    }

    #[test]
    fn lee_propiedades_como_elementos_y_con_otro_prefijo() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"qt  ");
        let xmp = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
 <rdf:Description xmlns:Camera="{NS_CAMERA}" xmlns:C="{NS_CONTAINER}" xmlns:I="{NS_ITEM}">
  <Camera:MotionPhoto>1</Camera:MotionPhoto>
  <Camera:MotionPhotoPresentationTimestampUs>-1</Camera:MotionPhotoPresentationTimestampUs>
  <C:Directory><rdf:Seq>
   <rdf:li rdf:parseType="Resource"><C:Item rdf:parseType="Resource">
    <I:Semantic>Primary</I:Semantic><I:Length>0</I:Length>
   </C:Item></rdf:li>
   <rdf:li rdf:parseType="Resource"><C:Item rdf:parseType="Resource">
    <I:Semantic>MotionPhoto</I:Semantic><I:Length>{}</I:Length>
   </C:Item></rdf:li>
  </rdf:Seq></C:Directory>
 </rdf:Description>
</rdf:RDF>"#,
            video.len()
        );
        let foto = jpeg(&xmp);
        let p = escribe(
            dir.path(),
            "a.JPEG",
            &[foto.clone(), video.clone()].concat(),
        );
        let clip = motion_clip(&p).unwrap();
        assert_eq!(clip.offset, foto.len() as u64);
        assert_eq!(clip.length, video.len() as u64);
        assert_eq!(clip.frame_us, None, "-1 es «no se sabe»");
        assert_eq!(clip.mime, "video/quicktime");
    }

    #[test]
    fn lee_un_microvideo_antiguo() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"isom");
        let xmp = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:GCamera="{NS_CAMERA}" GCamera:MicroVideo="1" GCamera:MicroVideoVersion="1" GCamera:MicroVideoOffset="{}" GCamera:MicroVideoPresentationTimestampUs="733000"/></rdf:RDF>"#,
            video.len()
        );
        let foto = jpeg(&xmp);
        let p = escribe(
            dir.path(),
            "MVIMG_1.jpg",
            &[foto.clone(), video.clone()].concat(),
        );
        assert_eq!(
            motion_clip(&p),
            Some(MotionClip {
                offset: foto.len() as u64,
                length: video.len() as u64,
                frame_us: Some(733_000),
                mime: "video/mp4",
            })
        );
    }

    fn heic(video: &[u8], largesize: bool) -> (Vec<u8>, u64) {
        let mut out = [
            bx(b"ftyp", b"heic\0\0\0\0mif1heic"),
            bx(b"meta", &[0; 40]),
            bx(b"mdat", &[9; 300]),
        ]
        .concat();
        if largesize {
            out.extend(1u32.to_be_bytes());
            out.extend(b"mpvd");
            out.extend(((video.len() + 16) as u64).to_be_bytes());
            let start = out.len() as u64;
            out.extend_from_slice(video);
            (out, start)
        } else {
            let start = out.len() as u64 + 8;
            out.extend(bx(b"mpvd", video));
            (out, start)
        }
    }

    #[test]
    fn lee_la_caja_mpvd_de_un_heic() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        for largesize in [false, true] {
            let (bytes, start) = heic(&video, largesize);
            let p = escribe(dir.path(), "20230101_120000.heic", &bytes);
            assert_eq!(
                motion_clip(&p),
                Some(MotionClip {
                    offset: start,
                    length: video.len() as u64,
                    frame_us: None,
                    mime: "video/mp4",
                }),
                "largesize: {largesize}"
            );
        }
        // Si `mpvd` no es la última caja, no vale.
        let (mut bytes, _) = heic(&video, false);
        bytes.extend(bx(b"free", &[0; 16]));
        let p = escribe(dir.path(), "b.heic", &bytes);
        assert_eq!(motion_clip(&p), None);
    }

    /// Imagen seguida de un remolque SEF con dos bloques: uno cualquiera y el
    /// del vídeo. Devuelve el archivo y dónde empieza el vídeo.
    fn samsung(image: &[u8], video: &[u8]) -> (Vec<u8>, u64) {
        let block = |kind: u16, name: &[u8], data: &[u8]| {
            let mut b = 0u16.to_le_bytes().to_vec();
            b.extend(kind.to_le_bytes());
            b.extend((name.len() as u32).to_le_bytes());
            b.extend_from_slice(name);
            b.extend_from_slice(data);
            b
        };
        let otro = block(0x0001, b"Image_UTC_Data", b"1672574400000");
        let clip = block(0x0a30, b"MotionPhoto_Data", video);
        let mut out = image.to_vec();
        let otro_pos = out.len();
        out.extend(&otro);
        let clip_pos = out.len();
        out.extend(&clip);
        let sefh = out.len();
        let mut dir = b"SEFH".to_vec();
        dir.extend(106u32.to_le_bytes());
        dir.extend(2u32.to_le_bytes());
        for (kind, pos, len) in [
            (0x0001u16, otro_pos, otro.len()),
            (0x0a30, clip_pos, clip.len()),
        ] {
            dir.extend(0u16.to_le_bytes());
            dir.extend(kind.to_le_bytes());
            dir.extend(((sefh - pos) as u32).to_le_bytes());
            dir.extend((len as u32).to_le_bytes());
        }
        out.extend(&dir);
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(b"SEFT");
        (out, (clip_pos + 8 + b"MotionPhoto_Data".len()) as u64)
    }

    #[test]
    fn lee_el_remolque_sef_de_samsung() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let (bytes, start) = samsung(&jpeg("<x/>"), &video);
        let p = escribe(dir.path(), "20230101_120000.jpg", &bytes);
        assert_eq!(
            motion_clip(&p),
            Some(MotionClip {
                offset: start,
                length: video.len() as u64,
                frame_us: None,
                mime: "video/mp4",
            })
        );
        // También en un HEIC sin `mpvd`.
        let (bytes, start) = samsung(&bx(b"ftyp", b"heic"), &video);
        let p = escribe(dir.path(), "b.heif", &bytes);
        assert_eq!(motion_clip(&p).map(|c| c.offset), Some(start));
        // Un directorio dañado no se busca por el resto del archivo.
        let (mut bytes, _) = samsung(&jpeg("<x/>"), &video);
        let n = bytes.len();
        bytes[n - 8..n - 4].copy_from_slice(&5_000_000u32.to_le_bytes());
        let p = escribe(dir.path(), "c.jpg", &bytes);
        assert_eq!(motion_clip(&p), None);
    }

    #[test]
    fn marca_sin_video_es_none() {
        let dir = tempfile::tempdir().unwrap();
        // Una app quitó el vídeo pero dejó el XMP.
        let p = escribe(dir.path(), "a.jpg", &jpeg(&motion_photo_xmp(3000, 0)));
        assert_eq!(motion_clip(&p), None);
    }

    #[test]
    fn longitud_mayor_que_el_archivo_es_none() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let foto = jpeg(&motion_photo_xmp(1_000_000, 0));
        let p = escribe(dir.path(), "a.jpg", &[foto, video].concat());
        assert_eq!(motion_clip(&p), None);
    }

    #[test]
    fn sin_ftyp_o_demasiado_pequeno_es_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut video = mp4(b"mp42");
        video[4..8].copy_from_slice(b"free");
        let foto = jpeg(&motion_photo_xmp(video.len(), 0));
        let p = escribe(dir.path(), "a.jpg", &[foto, video].concat());
        assert_eq!(motion_clip(&p), None);

        let pequeno = bx(b"ftyp", b"mp42");
        let foto = jpeg(&motion_photo_xmp(pequeno.len(), 0));
        let p = escribe(dir.path(), "b.jpg", &[foto, pequeno].concat());
        assert_eq!(motion_clip(&p), None);
    }

    #[test]
    fn otras_extensiones_son_none() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let bytes = [jpeg(&motion_photo_xmp(video.len(), 0)), video].concat();
        let p = escribe(dir.path(), "a.png", &bytes);
        assert_eq!(motion_clip(&p), None);
        let p = escribe(dir.path(), "a.jpg", &bytes);
        assert!(motion_clip(&p).is_some());
        assert_eq!(motion_clip(&dir.path().join("no-existe.jpg")), None);
    }

    #[test]
    fn lee_los_datos_del_clip() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let foto = jpeg(&motion_photo_xmp(video.len(), 0));
        let p = escribe(dir.path(), "a.jpg", &[foto, video].concat());
        let clip = motion_clip(&p).unwrap();
        let info = video_info_at(&p, clip.offset, clip.length).unwrap();
        assert_eq!(info.duration_ms, Some(2500));
        assert_eq!(video_info_at(&p, clip.offset, clip.length + 1), None);
        assert_eq!(video_info_at(&p, 0, 100), None, "el JPEG no es un vídeo");
    }

    #[test]
    fn la_ventana_no_sale_de_sus_limites() {
        let data: Vec<u8> = (0..100u8).collect();
        let mut w = Window::new(io::Cursor::new(&data), 10, 20).unwrap();
        let mut buf = Vec::new();
        w.read_to_end(&mut buf).unwrap();
        assert_eq!(buf, (10..30u8).collect::<Vec<_>>());
        assert_eq!(w.seek(SeekFrom::End(-5)).unwrap(), 15);
        let mut b = [0u8; 2];
        w.read_exact(&mut b).unwrap();
        assert_eq!(b, [25, 26]);
        assert!(w.seek(SeekFrom::Current(-100)).is_err());
    }

    #[test]
    fn no_modifica_el_archivo() {
        let dir = tempfile::tempdir().unwrap();
        let video = mp4(b"mp42");
        let bytes = [jpeg(&motion_photo_xmp(video.len(), 5)), video].concat();
        let p = escribe(dir.path(), "a.jpg", &bytes);
        let antes = fs::metadata(&p).unwrap().modified().unwrap();
        let clip = motion_clip(&p).unwrap();
        video_info_at(&p, clip.offset, clip.length).unwrap();
        assert_eq!(fs::read(&p).unwrap(), bytes);
        assert_eq!(fs::metadata(&p).unwrap().modified().unwrap(), antes);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
