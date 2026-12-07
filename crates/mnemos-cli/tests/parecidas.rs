//! `mnemos parecidas` (spec 027).

#[cfg(test)]
mod parecidas {
    use std::path::Path;
    use std::process::{Command, Output};

    use image::{DynamicImage, Rgb, RgbImage};
    use mnemos_core::Library;

    /// Una «foto» sintética distinta para cada `seed`.
    fn foto(seed: u32, width: u32, height: u32) -> DynamicImage {
        let s = seed as f32;
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let a = ((u * (3.0 + s) + s).sin() * (v * (2.0 + s * 0.7) - s).cos() + 1.0) * 0.5;
            let l = (a * 255.0) as u8;
            Rgb([l, l / 2, 255 - l])
        }))
    }

    fn guarda(img: &DynamicImage, path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        img.save(path).unwrap();
    }

    fn mnemos(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(args)
            .output()
            .unwrap()
    }

    fn out(o: &Output) -> String {
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    #[test]
    fn lista_las_parecidas_sin_tocar_los_originales() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let o = dir.path().join("Originales");
        guarda(&foto(1, 640, 480), &o.join("grande.png"));
        guarda(&foto(1, 320, 240), &o.join("pequena.png"));
        guarda(&foto(9, 640, 480), &o.join("otra.png"));
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        drop(lib);
        let antes: Vec<Vec<u8>> = ["grande.png", "pequena.png", "otra.png"]
            .iter()
            .map(|n| std::fs::read(o.join(n)).unwrap())
            .collect();

        let r = mnemos(&["parecidas", dir.path().to_str().unwrap()]);
        assert!(r.status.success());
        let texto = out(&r);
        assert!(texto.contains("Grupos:  1"), "{texto}");
        assert!(texto.contains("2 fotos parecidas"), "{texto}");
        assert!(
            texto.contains("Originales/grande.png · 640 × 480"),
            "{texto}"
        );
        assert!(!texto.contains("otra.png"), "{texto}");

        let despues: Vec<Vec<u8>> = ["grande.png", "pequena.png", "otra.png"]
            .iter()
            .map(|n| std::fs::read(o.join(n)).unwrap())
            .collect();
        assert_eq!(antes, despues);
    }

    #[test]
    fn sin_parecidas_y_distancia_invalida() {
        let dir = tempfile::tempdir().unwrap();
        Library::create(dir.path()).unwrap();
        let ruta = dir.path().to_str().unwrap();
        let r = mnemos(&["parecidas", ruta]);
        assert!(r.status.success());
        assert!(out(&r).contains("No hay fotos parecidas."));
        assert!(
            mnemos(&["parecidas", ruta, "--distancia", "0"])
                .status
                .success()
        );
        assert_eq!(
            mnemos(&["parecidas", ruta, "--distancia", "17"])
                .status
                .code(),
            Some(2)
        );
    }
}
