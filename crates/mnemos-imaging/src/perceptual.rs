//! Huella perceptual de una imagen (spec 027).
//!
//! Es un dHash de 64 bits: la imagen en escala de grises reducida a 9 × 8
//! píxeles y un bit por cada par de vecinos de la misma fila. Dos imágenes que
//! se ven igual se diferencian en pocos bits aunque cambien el tamaño, la
//! compresión o el formato. Se calcula desde la miniatura, nunca desde el
//! original.

use std::io::Cursor;
use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits};

use crate::ThumbnailError;

/// Diferencia mínima entre el píxel más claro y el más oscuro de la imagen
/// reducida para que la huella tenga sentido. Por debajo, la imagen es plana
/// (un cielo, una foto negra) y su huella se parecería a la de cualquier otra
/// imagen lisa.
pub const FLAT_RANGE: u8 = 8;

/// Memoria máxima para decodificar una miniatura.
const MAX_DECODE_ALLOC: u64 = 64 * 1024 * 1024;

/// Huella perceptual de una imagen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerceptualHash {
    /// Los 64 bits del dHash. El bit `8 * fila + columna` vale 1 si el píxel
    /// de esa columna es más claro que el de su derecha.
    pub bits: u64,
    /// `true` si la imagen casi no tiene contraste: no se compara.
    pub flat: bool,
}

/// Calcula la huella perceptual de una imagen ya decodificada.
pub fn perceptual_hash(img: &DynamicImage) -> PerceptualHash {
    // `Triangle` ensancha su núcleo al reducir, así que promedia la zona de
    // cada píxel en vez de quedarse con unos pocos.
    let small = img.to_luma8();
    let small = image::imageops::resize(&small, 9, 8, FilterType::Triangle);
    let mut bits = 0u64;
    let (mut min, mut max) = (u8::MAX, u8::MIN);
    for y in 0..8 {
        for x in 0..9 {
            let v = small.get_pixel(x, y).0[0];
            min = min.min(v);
            max = max.max(v);
            if x < 8 && v > small.get_pixel(x + 1, y).0[0] {
                bits |= 1 << (8 * y + x);
            }
        }
    }
    PerceptualHash {
        bits,
        flat: max - min < FLAT_RANGE,
    }
}

/// Calcula la huella perceptual de una miniatura guardada en disco.
pub fn perceptual_hash_file(path: &Path) -> Result<PerceptualHash, ThumbnailError> {
    perceptual_hash_bytes(crate::read_regular_limited(
        path,
        crate::MAX_THUMBNAIL_FILE,
    )?)
}

/// Calcula la huella perceptual de una imagen codificada en memoria, por
/// ejemplo una miniatura recién hecha que no se guarda.
pub fn perceptual_hash_bytes(bytes: Vec<u8>) -> Result<PerceptualHash, ThumbnailError> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    Ok(perceptual_hash(&reader.decode()?))
}

/// Número de bits en que se diferencian dos huellas (distancia de Hamming).
pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{Rgb, RgbImage};

    /// Una «foto» sintética con formas y degradados que dependen de `seed`.
    fn foto(seed: u32, width: u32, height: u32) -> DynamicImage {
        let s = seed as f32;
        let img = RgbImage::from_fn(width, height, |x, y| {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let a = ((u * (3.0 + s) + s).sin() * (v * (2.0 + s * 0.7) - s).cos() + 1.0) * 0.5;
            let cx = 0.3 + 0.4 * (s * 1.3).sin().abs();
            let cy = 0.3 + 0.4 * (s * 0.9).cos().abs();
            let blob = if (u - cx).powi(2) + (v - cy).powi(2) < 0.04 {
                0.6
            } else {
                0.0
            };
            let l = ((a * 0.7 + blob) * 255.0).clamp(0.0, 255.0) as u8;
            Rgb([l, l.saturating_sub(30), 255 - l / 2])
        });
        DynamicImage::ImageRgb8(img)
    }

    fn recomprime(img: &DynamicImage, quality: u8) -> DynamicImage {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, quality)
            .encode_image(&img.to_rgb8())
            .unwrap();
        image::load_from_memory(&out).unwrap()
    }

    fn distancia(a: &DynamicImage, b: &DynamicImage) -> u32 {
        hamming(perceptual_hash(a).bits, perceptual_hash(b).bits)
    }

    #[test]
    fn la_recompresion_y_la_reduccion_casi_no_cambian_la_huella() {
        let original = foto(1, 480, 360);
        let peor = recomprime(&original, 50);
        let mitad = original.resize_exact(240, 180, FilterType::Lanczos3);
        assert!(distancia(&original, &peor) <= 2);
        assert!(distancia(&original, &mitad) <= 2);
        assert!(distancia(&original, &recomprime(&mitad, 50)) <= 2);
    }

    #[test]
    fn un_recorte_leve_sigue_cerca() {
        let original = foto(2, 480, 360);
        let recorte = original.crop_imm(14, 10, 452, 340);
        assert!(distancia(&original, &recorte) <= 8);
    }

    #[test]
    fn fotos_distintas_quedan_lejos() {
        let fotos: Vec<_> = (1..=6).map(|s| foto(s * 3, 480, 360)).collect();
        for (i, a) in fotos.iter().enumerate() {
            for b in &fotos[i + 1..] {
                assert!(distancia(a, b) > 16, "{}", distancia(a, b));
            }
        }
    }

    #[test]
    fn una_imagen_lisa_es_plana() {
        let lisa = DynamicImage::ImageRgb8(RgbImage::from_pixel(400, 300, Rgb([20, 40, 200])));
        let h = perceptual_hash(&lisa);
        assert!(h.flat);
        assert_eq!(h.bits, 0);
        assert!(!perceptual_hash(&foto(4, 400, 300)).flat);
    }

    #[test]
    fn el_bit_dice_que_el_pixel_es_mas_claro_que_su_vecino() {
        // De claro a oscuro de izquierda a derecha: todos los bits a 1.
        let img = image::GrayImage::from_fn(90, 80, |x, _| image::Luma([255 - (x * 2) as u8]));
        let h = perceptual_hash(&DynamicImage::ImageLuma8(img));
        assert_eq!(h.bits, u64::MAX);
        assert!(!h.flat);
    }

    #[test]
    fn lee_la_huella_de_un_archivo() {
        let dir = std::env::temp_dir().join(format!("mnemos-perceptual-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = foto(5, 480, 360);
        let path = dir.join("miniatura.jpg");
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 80)
            .encode_image(&img.to_rgb8())
            .unwrap();
        std::fs::write(&path, out).unwrap();
        let h = perceptual_hash_file(&path).unwrap();
        assert!(hamming(h.bits, perceptual_hash(&img).bits) <= 2);

        std::fs::write(dir.join("rota.jpg"), b"no es una imagen").unwrap();
        assert!(perceptual_hash_file(&dir.join("rota.jpg")).is_err());
        assert!(perceptual_hash_file(&dir.join("no_existe.jpg")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hamming_cuenta_los_bits_distintos() {
        assert_eq!(hamming(0, 0), 0);
        assert_eq!(hamming(0b1011, 0b0001), 2);
        assert_eq!(hamming(0, u64::MAX), 64);
    }
}
