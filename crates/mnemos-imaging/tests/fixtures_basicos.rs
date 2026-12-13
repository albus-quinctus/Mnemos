//! Lectura de los archivos de `tests/fixtures`: PNG, orientación EXIF girada,
//! nombre con caracteres especiales y EXIF roto. Solo se leen; nada escribe
//! junto a ellos.

#![cfg(test)]

use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbImage};
use mnemos_imaging::{
    Thumbnail, camera_info, capture_time, dimensions, display_image, is_supported_image,
    orientation, swaps_dimensions, thumbnail,
};

fn fixture(nombre: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(nombre)
}

fn decodificar(miniatura: &Thumbnail) -> RgbImage {
    let img = image::load_from_memory_with_format(&miniatura.jpeg, ImageFormat::Jpeg)
        .unwrap()
        .to_rgb8();
    assert_eq!(
        (img.width(), img.height()),
        (miniatura.width, miniatura.height)
    );
    img
}

#[test]
fn el_png_da_su_tamano_y_su_miniatura() {
    let png = fixture("degradado.png");
    assert!(is_supported_image(&png));
    assert_eq!(dimensions(&png), Some((16, 16)));
    assert_eq!(orientation(&png), None);
    assert_eq!(capture_time(&png), None);
    assert_eq!(camera_info(&png), None);
    let img = decodificar(&thumbnail(&png, 1).unwrap());
    assert_eq!(img.dimensions(), (16, 16));
    // Degradado: el rojo crece hacia la derecha y el verde hacia abajo.
    let [r0, g0, _] = img.get_pixel(1, 1).0;
    let [r1, g1, _] = img.get_pixel(14, 14).0;
    assert!(r1 > r0 + 100 && g1 > g0 + 100, "{r0},{g0} → {r1},{g1}");
}

#[test]
fn la_orientacion_6_gira_la_miniatura_y_el_visor() {
    let jpeg = fixture("orientacion-6.jpg");
    // La cabecera trae el tamaño sin girar.
    assert_eq!(dimensions(&jpeg), Some((32, 16)));
    assert_eq!(orientation(&jpeg), Some(6));
    assert!(swaps_dimensions(6));
    assert_eq!(capture_time(&jpeg), None);
    assert_eq!(camera_info(&jpeg), None);

    for imagen in [
        thumbnail(&jpeg, 6).unwrap(),
        display_image(&jpeg, 6).unwrap(),
    ] {
        let img = decodificar(&imagen);
        // Girada 90° a la derecha: vertical, con la mitad roja (la izquierda
        // del original) arriba y la azul abajo.
        assert_eq!(img.dimensions(), (16, 32));
        let [r, _, b] = img.get_pixel(8, 4).0;
        assert!(r > 200 && b < 60, "arriba debería ser rojo: {r},{b}");
        let [r, _, b] = img.get_pixel(8, 27).0;
        assert!(b > 200 && r < 60, "abajo debería ser azul: {r},{b}");
    }

    // Sin aplicar la orientación sale tal cual: apaisada, rojo a la izquierda.
    let img = decodificar(&thumbnail(&jpeg, 1).unwrap());
    assert_eq!(img.dimensions(), (32, 16));
    assert!(img.get_pixel(4, 8).0[0] > 200);
    assert!(img.get_pixel(27, 8).0[2] > 200);
}

#[test]
fn el_nombre_con_espacios_tildes_y_emoji_se_lee() {
    let raro = fixture("foto de año 🌅.jpg");
    assert!(raro.is_file());
    assert!(is_supported_image(&raro));
    assert_eq!(dimensions(&raro), Some((16, 16)));
    assert_eq!(orientation(&raro), None);
    assert_eq!(capture_time(&raro), None);
    let img = decodificar(&thumbnail(&raro, 1).unwrap());
    assert_eq!(img.dimensions(), (16, 16));
    let [r, g, b] = img.get_pixel(8, 8).0;
    assert!(g > r + 60 && g > b + 30, "debería ser verde: {r},{g},{b}");
}

#[test]
fn el_exif_roto_conserva_lo_que_se_leyo_sin_romper_nada() {
    let roto = fixture("exif-roto.jpg");
    // El IFD0 anuncia tres entradas y el segmento se acaba en la segunda: se
    // conserva la orientación 6, que llegó entera (decisión 010). El puntero
    // al ExifIFD está en la entrada cortada, así que no hay fecha ni cámara.
    assert_eq!(orientation(&roto), Some(6));
    assert_eq!(capture_time(&roto), None);
    assert_eq!(camera_info(&roto), None);
    // La imagen en sí está bien: tamaño y miniatura salen igual, ya girada.
    assert_eq!(dimensions(&roto), Some((16, 16)));
    let img = decodificar(&thumbnail(&roto, orientation(&roto).unwrap_or(1)).unwrap());
    assert_eq!(img.dimensions(), (16, 16));
    let [r, g, b] = img.get_pixel(8, 8).0;
    assert!(r.abs_diff(120) < 20 && g.abs_diff(120) < 20 && b.abs_diff(120) < 20);
}
