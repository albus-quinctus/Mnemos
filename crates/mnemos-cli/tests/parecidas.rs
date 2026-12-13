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

    /// Las tablas de la spec 027: las únicas en las que pueden escribir.
    const TABLAS_PROPIAS: [&str; 2] = ["perceptual_hashes", "similar_dismissed"];

    /// Esquema y contenido de todas las tablas de la base, salvo las de
    /// [`TABLAS_PROPIAS`]: por tabla, sus filas como texto (`quote` de cada
    /// columna), ordenadas.
    fn otras_tablas(lib: &Library) -> Vec<(String, Vec<String>)> {
        let conn = lib.connection();
        let mut esquema = conn
            .prepare("SELECT type || ' ' || name || ' ' || coalesce(sql, '') FROM sqlite_master ORDER BY type, name")
            .unwrap();
        let esquema: Vec<String> = esquema
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut out = vec![("sqlite_master".to_owned(), esquema)];
        let mut tablas = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        let tablas: Vec<String> = tablas
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .filter(|t: &String| !TABLAS_PROPIAS.contains(&t.as_str()))
            .collect();
        assert!(tablas.iter().any(|t| t == "photos"), "{tablas:?}");
        for tabla in tablas {
            let mut columnas = conn
                .prepare("SELECT name FROM pragma_table_info(?1)")
                .unwrap();
            let columnas: Vec<String> = columnas
                .query_map([&tabla], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let fila = columnas
                .iter()
                .map(|c| format!("quote(\"{}\")", c.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" || ',' || ");
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {fila} FROM \"{}\"",
                    tabla.replace('"', "\"\"")
                ))
                .unwrap();
            let mut filas: Vec<String> = stmt
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            filas.sort();
            out.push((tabla, filas));
        }
        out
    }

    fn filas_de(lib: &Library, tabla: &str) -> i64 {
        lib.connection()
            .query_row(&format!("SELECT count(*) FROM {tabla}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn calcular_buscar_y_la_cli_solo_escriben_en_sus_tablas() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let o = dir.path().join("Originales");
        guarda(&foto(1, 640, 480), &o.join("grande.png"));
        guarda(&foto(1, 320, 240), &o.join("pequena.png"));
        guarda(&foto(9, 640, 480), &o.join("otra.png"));
        lib.index().unwrap();
        lib.generate_thumbnails().unwrap();
        let antes = otras_tablas(&lib);
        assert_eq!(filas_de(&lib, "perceptual_hashes"), 0);

        // El cálculo de las huellas, cancelado tras la primera y retomado.
        let cancelar = std::sync::atomic::AtomicBool::new(false);
        lib.compute_perceptual_hashes(&cancelar, |p| {
            if p.done == 1 {
                cancelar.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        })
        .unwrap();
        lib.compute_perceptual_hashes(&std::sync::atomic::AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(lib.perceptual_status().unwrap().pending, 0);
        assert_eq!(filas_de(&lib, "perceptual_hashes"), 3);
        assert_eq!(
            otras_tablas(&lib),
            antes,
            "el cálculo escribió fuera de sus tablas"
        );

        // La búsqueda de grupos y «No son parecidas» con su deshacer.
        let mut grupo = Vec::new();
        for distancia in [0, 8, 16] {
            lib.similar_summary(distancia).unwrap();
            let pagina = lib.similar_groups(None, 100, distancia).unwrap();
            if distancia == 8 {
                assert_eq!(pagina.groups.len(), 1);
                grupo = pagina.groups[0].photos.iter().map(|p| p.id).collect();
            }
        }
        let deshacer = lib.dismiss_similar(&[], &grupo).unwrap();
        assert_eq!(filas_de(&lib, "similar_dismissed"), 1);
        lib.restore_similar(&deshacer).unwrap();
        assert_eq!(filas_de(&lib, "similar_dismissed"), 0);
        assert_eq!(
            otras_tablas(&lib),
            antes,
            "la búsqueda escribió fuera de sus tablas"
        );

        // La CLI, sobre una base sin huellas: las vuelve a calcular.
        lib.connection()
            .execute("DELETE FROM perceptual_hashes", [])
            .unwrap();
        drop(lib);
        let r = mnemos(&["parecidas", dir.path().to_str().unwrap()]);
        assert!(r.status.success(), "{}", out(&r));
        assert!(out(&r).contains("Grupos:  1"), "{}", out(&r));
        let lib = Library::open(dir.path()).unwrap();
        assert_eq!(filas_de(&lib, "perceptual_hashes"), 3);
        assert_eq!(
            otras_tablas(&lib),
            antes,
            "la CLI escribió fuera de sus tablas"
        );
    }
}
