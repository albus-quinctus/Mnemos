//! Indexado e importación de los archivos de `tests/fixtures`: PNG,
//! orientación EXIF girada, nombre con espacios, tildes y emoji, y EXIF roto.
//! Se copian a carpetas temporales; nada escribe dentro de `tests/fixtures`.

#![cfg(test)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mnemos_core::Library;
use mnemos_core::library::ORIGINALS_DIR;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");
const NOMBRE_RARO: &str = "foto de año 🌅.jpg";
const NUEVOS: [&str; 4] = [
    "degradado.png",
    "orientacion-6.jpg",
    NOMBRE_RARO,
    "exif-roto.jpg",
];

/// Huella, tamaño y fecha de modificación de cada archivo de `dir`, sin
/// entrar en `.mnemos/`.
fn estado(dir: &Path) -> BTreeMap<PathBuf, (String, u64, SystemTime)> {
    let mut estado = BTreeMap::new();
    let mut pendientes = vec![dir.to_path_buf()];
    while let Some(actual) = pendientes.pop() {
        for entrada in fs::read_dir(&actual).unwrap() {
            let ruta = entrada.unwrap().path();
            if ruta.file_name().is_some_and(|n| n == ".mnemos") {
                continue;
            }
            if ruta.is_dir() {
                pendientes.push(ruta);
                continue;
            }
            let datos = fs::metadata(&ruta).unwrap();
            let huella = blake3::hash(&fs::read(&ruta).unwrap()).to_hex().to_string();
            estado.insert(
                ruta.strip_prefix(dir).unwrap().to_path_buf(),
                (huella, datos.len(), datos.modified().unwrap()),
            );
        }
    }
    estado
}

/// Ancho, alto y orientación guardados de una foto.
type Guardado = (Option<u32>, Option<u32>, Option<u16>);

/// Lo guardado de cada foto, por `rel_path`.
fn fotos(lib: &Library) -> BTreeMap<String, Guardado> {
    let mut stmt = lib
        .connection()
        .prepare("SELECT rel_path, width, height, orientation FROM photos")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Comprueba que una ruta guardada es relativa a la raíz `root`.
fn es_relativa(rel: &str, root: &Path) {
    assert!(!Path::new(rel).is_absolute(), "ruta absoluta: {rel}");
    assert!(!rel.contains('\\'), "separador de Windows: {rel}");
    assert!(!rel.starts_with('/'), "ruta absoluta: {rel}");
    let root = root.to_str().unwrap().trim_start_matches('/');
    assert!(!rel.contains(root), "lleva la raíz dentro: {rel}");
}

#[test]
fn indexa_los_fixtures_nuevos_sin_tocarlos() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::create(dir.path()).unwrap();
    let destino = dir.path().join(ORIGINALS_DIR).join("2026").join("Año ñ");
    fs::create_dir_all(&destino).unwrap();
    for nombre in NUEVOS {
        fs::copy(Path::new(FIXTURES).join(nombre), destino.join(nombre)).unwrap();
    }
    let antes = estado(dir.path());
    assert_eq!(antes.len(), NUEVOS.len());

    let report = lib.index().unwrap();
    assert_eq!(report.added, 4, "{report:?}");
    assert!(report.errors.is_empty(), "{:?}", report.errors);

    let fotos = fotos(&lib);
    let ruta = |nombre: &str| format!("{ORIGINALS_DIR}/2026/Año ñ/{nombre}");
    for rel in fotos.keys() {
        es_relativa(rel, dir.path());
    }
    // Ancho y alto sin girar; la orientación aparte.
    assert_eq!(
        fotos,
        BTreeMap::from([
            (ruta("degradado.png"), (Some(16), Some(16), Some(1))),
            (ruta("orientacion-6.jpg"), (Some(32), Some(16), Some(6))),
            (ruta(NOMBRE_RARO), (Some(16), Some(16), Some(1))),
            // Del EXIF roto se conserva la orientación, que llegó entera
            // (decisión 010).
            (ruta("exif-roto.jpg"), (Some(16), Some(16), Some(6))),
        ])
    );
    // El nombre se guarda tal cual, en UTF-8 y sin escapar.
    assert!(
        fotos
            .keys()
            .any(|rel| rel.as_bytes().ends_with(NOMBRE_RARO.as_bytes()))
    );

    let miniaturas = lib.generate_thumbnails().unwrap();
    assert_eq!(miniaturas.written, 4, "{miniaturas:?}");
    assert!(miniaturas.failed.is_empty(), "{:?}", miniaturas.failed);

    // Al volver a abrir, las rutas guardadas siguen encontrando los archivos.
    drop(lib);
    let mut lib = Library::open(dir.path()).unwrap();
    let report = lib.index().unwrap();
    assert_eq!((report.unchanged, report.missing), (4, 0), "{report:?}");

    assert_eq!(estado(dir.path()), antes, "los originales cambiaron");
}

#[test]
fn importa_el_nombre_raro_sin_perderlo() {
    let origen = tempfile::tempdir().unwrap();
    let subcarpeta = origen.path().join("Vacaciones ñandú 🏖");
    fs::create_dir_all(&subcarpeta).unwrap();
    fs::copy(
        Path::new(FIXTURES).join(NOMBRE_RARO),
        subcarpeta.join(NOMBRE_RARO),
    )
    .unwrap();
    let origen_antes = estado(origen.path());

    let raiz = tempfile::tempdir().unwrap();
    let mut lib = Library::create(raiz.path()).unwrap();
    let report = lib.import_from(origen.path()).unwrap();
    assert_eq!(report.copied, 1, "{report:?}");
    assert!(report.errors.is_empty(), "{:?}", report.errors);

    let fotos = fotos(&lib);
    let [rel] = fotos.keys().collect::<Vec<_>>()[..] else {
        panic!("debería haber una foto: {fotos:?}");
    };
    es_relativa(rel, raiz.path());
    assert!(rel.starts_with(&format!("{ORIGINALS_DIR}/")), "{rel}");
    assert_eq!(Path::new(rel).file_name().unwrap(), NOMBRE_RARO);
    // La copia es idéntica al archivo de origen.
    assert_eq!(
        fs::read(raiz.path().join(rel)).unwrap(),
        fs::read(Path::new(FIXTURES).join(NOMBRE_RARO)).unwrap()
    );
    let miniaturas = lib.generate_thumbnails().unwrap();
    assert_eq!(miniaturas.written, 1, "{miniaturas:?}");

    // Importar solo lee el origen.
    assert_eq!(estado(origen.path()), origen_antes);
}
