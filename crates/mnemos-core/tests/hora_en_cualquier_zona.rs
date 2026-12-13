//! Hora local de captura con distintas zonas del equipo (spec 022).
//!
//! La zona del equipo sale de la variable `TZ`, que se lee al empezar el
//! proceso. Cambiarla dentro de las pruebas no es seguro (corren en paralelo
//! y `setenv` no lo es entre hilos), así que cada paso se hace en un
//! subproceso: este mismo binario de pruebas, filtrado a la prueba auxiliar
//! `auxiliar_en_una_zona` (con `#[ignore]`, que no corre sola) y con `TZ` en
//! su entorno.
//!
//! Solo en Unix: en Windows la biblioteca de C no entiende los nombres IANA
//! de `TZ` (`America/New_York`) y toma la zona del sistema, así que la prueba
//! no cambiaría de zona.

#![cfg(test)]
#![cfg(unix)]

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use mnemos_core::{Library, SearchQuery};

/// 2024-07-14 23:30:00 leído como UTC: la hora de pared de las dos fotos.
const PARED: i64 = 1_720_999_800;

/// Zonas de la prueba: sin desfase, al oeste, al este y la más adelantada.
const ZONAS: [&str; 4] = [
    "UTC",
    "America/New_York",
    "Asia/Tokyo",
    "Pacific/Kiritimati",
];

/// Raíz de la biblioteca y paso que hace la prueba auxiliar.
const VAR_RAIZ: &str = "MNEMOS_PRUEBA_ZONA_RAIZ";
const VAR_PASO: &str = "MNEMOS_PRUEBA_ZONA_PASO";

/// JPEG de 16 × 16 con `DateTimeOriginal` y, si se da, `OffsetTimeOriginal`
/// en la sub-IFD Exif.
fn jpeg_con_fecha(fecha: &str, desfase: Option<&str>) -> Vec<u8> {
    let mut campos = vec![(0x9003u16, fecha)];
    if let Some(d) = desfase {
        campos.push((0x9011, d));
    }
    // TIFF little-endian: IFD0 con un puntero a la sub-IFD Exif.
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend(1u16.to_le_bytes());
    tiff.extend(0x8769u16.to_le_bytes());
    tiff.extend(4u16.to_le_bytes());
    tiff.extend(1u32.to_le_bytes());
    let exif_ifd = 8 + 2 + 12 + 4;
    tiff.extend((exif_ifd as u32).to_le_bytes());
    tiff.extend(0u32.to_le_bytes());
    let mut datos_en = exif_ifd + 2 + 12 * campos.len() + 4;
    let mut datos = Vec::new();
    tiff.extend((campos.len() as u16).to_le_bytes());
    for (etiqueta, texto) in &campos {
        let mut bytes = texto.as_bytes().to_vec();
        bytes.push(0);
        tiff.extend(etiqueta.to_le_bytes());
        tiff.extend(2u16.to_le_bytes()); // ASCII
        tiff.extend((bytes.len() as u32).to_le_bytes());
        // Las dos etiquetas ocupan más de 4 bytes: van detrás.
        tiff.extend((datos_en as u32).to_le_bytes());
        datos_en += bytes.len();
        datos.extend(bytes);
    }
    tiff.extend(0u32.to_le_bytes());
    tiff.extend(datos);

    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let mut segmento = vec![0xFF, 0xE1];
    segmento.extend(((app1.len() + 2) as u16).to_be_bytes());
    segmento.extend(app1);

    let mut jpeg = Vec::new();
    image::DynamicImage::new_rgb8(16, 16)
        .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
        .unwrap();
    // El APP1 va justo después del SOI.
    jpeg.splice(2..2, segmento);
    jpeg
}

/// Biblioteca nueva con `con.jpg` (desfase `-04:00`) y `sin.jpg` (sin
/// desfase), las dos de las 23:30 del 14 de julio de 2024. Se crea sin
/// indexar: el primer indexado es el de la zona que se prueba.
fn biblioteca() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    Library::create(dir.path()).unwrap();
    let originales = dir.path().join("Originales");
    fs::write(
        originales.join("con.jpg"),
        jpeg_con_fecha("2024:07:14 23:30:00", Some("-04:00")),
    )
    .unwrap();
    fs::write(
        originales.join("sin.jpg"),
        jpeg_con_fecha("2024:07:14 23:30:00", None),
    )
    .unwrap();
    dir
}

/// Lo que se ve de una foto: día y valor de orden de la cuadrícula, y lo
/// guardado en la base.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Foto {
    dia: String,
    fecha: i64,
    local: Option<i64>,
    desfase: Option<i16>,
    instante: Option<i64>,
}

/// Informe de un paso hecho en una zona.
#[derive(Debug)]
struct Informe {
    /// Segundos que hay que sumar a la hora del equipo para tener UTC el
    /// 14 de julio de 2024, según SQLite: comprueba que `TZ` llegó.
    a_utc: i64,
    meses: Vec<String>,
    con: Foto,
    sin: Foto,
    /// Fotos que encuentra la búsqueda «2024-07-14».
    del_dia: usize,
}

/// Hace `paso` sobre la biblioteca de `raiz` en un subproceso con `TZ=zona`.
fn en_zona(zona: &str, raiz: &Path, paso: &str) -> Informe {
    let salida = Command::new(std::env::current_exe().unwrap())
        .args([
            "auxiliar_en_una_zona",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("TZ", zona)
        .env(VAR_RAIZ, raiz)
        .env(VAR_PASO, paso)
        .output()
        .unwrap();
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert!(
        salida.status.success(),
        "{paso} en {zona}: {texto}\n{}",
        String::from_utf8_lossy(&salida.stderr)
    );
    leer_informe(&texto).unwrap_or_else(|| panic!("{paso} en {zona} sin informe: {texto}"))
}

fn leer_informe(texto: &str) -> Option<Informe> {
    let linea = texto
        .lines()
        .find_map(|l| Some(l.split_once("INFORME ")?.1))?;
    let mut campos = linea.split(' ');
    let mut siguiente = || campos.next().map(str::to_owned);
    let num = |s: String| -> Option<i64> { (s != "-").then(|| s.parse().unwrap()) };
    let a_utc = siguiente()?.parse().ok()?;
    let meses = siguiente()?.split(',').map(str::to_owned).collect();
    let del_dia = siguiente()?.parse().ok()?;
    let mut foto = || -> Option<Foto> {
        Some(Foto {
            dia: siguiente()?,
            fecha: siguiente()?.parse().ok()?,
            local: num(siguiente()?),
            desfase: num(siguiente()?).map(|d| d as i16),
            instante: num(siguiente()?),
        })
    };
    let con = foto()?;
    let sin = foto()?;
    Some(Informe {
        a_utc,
        meses,
        con,
        sin,
        del_dia,
    })
}

/// Lo que debe verse en cualquier zona: las dos fotos el 14 de julio a las
/// 23:30, en el mes de julio, y la búsqueda por ese día las encuentra.
fn comprueba_la_hora_de_la_camara(i: &Informe, que: &str) {
    assert_eq!(i.meses, ["2024-07"], "{que}");
    assert_eq!(i.del_dia, 2, "{que}");
    for (nombre, foto) in [("con", &i.con), ("sin", &i.sin)] {
        assert_eq!(foto.dia, "2024-07-14", "{que}: {nombre}");
        assert_eq!(foto.fecha, PARED, "{que}: {nombre}");
        assert_eq!(foto.local, Some(PARED), "{que}: {nombre}");
    }
    // Con desfase, el instante es el mismo en cualquier zona.
    assert_eq!(i.con.desfase, Some(-240), "{que}");
    assert_eq!(i.con.instante, Some(PARED + 4 * 3600), "{que}");
    assert_eq!(i.sin.desfase, None, "{que}");
}

#[test]
fn la_hora_de_la_camara_no_depende_de_la_zona_del_equipo() {
    // Desfase de cada zona respecto a UTC el 14 de julio de 2024.
    let esperado = [0, 4 * 3600, -9 * 3600, -14 * 3600];
    for (n, (zona, a_utc)) in ZONAS.iter().zip(esperado).enumerate() {
        // La siguiente zona de la lista, para reindexar en otra.
        let otra = ZONAS[(n + 1) % ZONAS.len()];
        let otra_a_utc = esperado[(n + 1) % ZONAS.len()];
        let dir = biblioteca();
        let raiz = dir.path();

        let i = en_zona(zona, raiz, "indexar");
        assert_eq!(i.a_utc, a_utc, "TZ={zona} no llegó al subproceso");
        comprueba_la_hora_de_la_camara(&i, &format!("indexada en {zona}"));
        // Sin desfase, el instante se calcula con la zona que indexó.
        assert_eq!(i.sin.instante, Some(PARED + a_utc), "{zona}");

        // Reindexar en otra zona no la mueve.
        let i = en_zona(otra, raiz, "indexar");
        assert_eq!(i.a_utc, otra_a_utc);
        comprueba_la_hora_de_la_camara(&i, &format!("{zona} y reindexada en {otra}"));

        // Tampoco si en la otra zona se vuelve a leer el original (por
        // ejemplo, porque cambió su fecha de modificación): el instante sin
        // desfase pasa a ser el de esa zona, la hora de pared no cambia.
        let i = en_zona(otra, raiz, "releer");
        comprueba_la_hora_de_la_camara(&i, &format!("{zona} y releída en {otra}"));
        assert_eq!(i.sin.instante, Some(PARED + otra_a_utc), "{otra}");

        // Una biblioteca de antes de la migración 0016 migrada en una zona
        // tiene la hora de reserva de esa zona; al reindexar en otra, sale la
        // de la cámara.
        en_zona(zona, raiz, "migrada");
        let i = en_zona(otra, raiz, "indexar");
        comprueba_la_hora_de_la_camara(&i, &format!("migrada en {zona} y reindexada en {otra}"));
    }
}

/// Prueba auxiliar: hace en la zona de `TZ` el paso de [`VAR_PASO`] sobre la
/// biblioteca de [`VAR_RAIZ`] e imprime el informe. Solo la lanza
/// `la_hora_de_la_camara_no_depende_de_la_zona_del_equipo`.
#[test]
#[ignore = "auxiliar: la lanza otra prueba en un subproceso con TZ"]
fn auxiliar_en_una_zona() {
    let raiz = std::env::var_os(VAR_RAIZ).expect("falta la biblioteca");
    let paso = std::env::var(VAR_PASO).expect("falta el paso");
    let mut lib = Library::open(Path::new(&raiz)).unwrap();
    let conn = lib.connection();
    match paso.as_str() {
        "indexar" => {}
        // La fecha de modificación guardada ya no coincide: se vuelve a leer.
        "releer" => {
            conn.execute("UPDATE photos SET modified_at = 0", [])
                .unwrap();
        }
        // Lo que deja la migración 0016 en una biblioteca antigua: la hora
        // de reserva con la zona del equipo y pendiente de afinar.
        "migrada" => {
            conn.execute(
                "UPDATE photos SET
                     taken_local = unixepoch(taken_at, 'unixepoch', 'localtime'),
                     taken_offset = NULL, taken_local_pending = 1",
                [],
            )
            .unwrap();
        }
        otro => panic!("paso desconocido: {otro}"),
    }
    if paso != "migrada" {
        lib.index().unwrap();
    }

    let conn = lib.connection();
    let a_utc: i64 = conn
        .query_row(
            "SELECT unixepoch('2024-07-14 23:30:00', 'utc') - unixepoch('2024-07-14 23:30:00')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let meses: Vec<String> = lib
        .timeline_months()
        .unwrap()
        .into_iter()
        .map(|m| m.month)
        .collect();
    let del_dia = lib
        .search_page(&SearchQuery::parse("2024-07-14"), None, 100)
        .unwrap()
        .photos
        .len();
    let pagina = lib.timeline_page(None, 100).unwrap().photos;
    let opcion = |v: Option<i64>| v.map_or("-".to_owned(), |v| v.to_string());
    let mut linea = format!("INFORME {a_utc} {} {del_dia}", meses.join(","));
    for nombre in ["con.jpg", "sin.jpg"] {
        let foto = pagina.iter().find(|p| p.name == nombre).unwrap();
        let d = lib.photo_details(foto.id).unwrap().unwrap();
        linea.push_str(&format!(
            " {} {} {} {} {}",
            foto.day,
            foto.date,
            opcion(d.taken_local),
            opcion(d.taken_offset.map(i64::from)),
            opcion(d.taken_at)
        ));
    }
    println!("{linea}");
}
