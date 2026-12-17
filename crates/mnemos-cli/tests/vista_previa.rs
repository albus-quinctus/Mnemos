//! `mnemos vista-previa` (spec 002): guarda la vista previa de un RAW sin
//! tocar el original, sin pisar nada y nunca dentro de una biblioteca.
//!
//! `tests/fixtures/` no trae RAW, así que cada prueba crea un DNG mínimo:
//! un TIFF con la orientación y un JPEG como `JPEGInterchangeFormat`.

#[cfg(test)]
mod vista_previa {
    use std::path::Path;
    use std::process::{Command, Output};

    use image::{Rgb, RgbImage};
    use mnemos_core::Library;

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let img = RgbImage::from_pixel(width, height, Rgb([200, 100, 50]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut out)
            .encode_image(&img)
            .unwrap();
        out
    }

    /// TIFF little endian con un IFD0 de tres entradas (orientación,
    /// desplazamiento y longitud del JPEG) y el JPEG detrás.
    fn dng(orientation: u16, preview: &[u8]) -> Vec<u8> {
        let entries: [(u16, u16, u32); 3] = [
            (0x0112, 3, u32::from(orientation)),
            (0x0201, 4, 8 + 2 + 3 * 12 + 4),
            (0x0202, 4, preview.len() as u32),
        ];
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for (tag, kind, value) in entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(preview);
        out
    }

    fn mnemos(args: &[&Path]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .arg("vista-previa")
            .args(args)
            .output()
            .unwrap()
    }

    fn out(o: &Output) -> String {
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    fn err(o: &Output) -> String {
        String::from_utf8_lossy(&o.stderr).into_owned()
    }

    #[test]
    fn guarda_la_vista_previa_entera_sin_tocar_el_raw() {
        let dir = tempfile::tempdir().unwrap();
        let preview = jpeg(64, 48);
        let raw = dir.path().join("cámara.dng");
        std::fs::write(&raw, dng(6, &preview)).unwrap();
        let antes = std::fs::read(&raw).unwrap();
        let fecha = std::fs::metadata(&raw).unwrap().modified().unwrap();
        let destino = dir.path().join("salida.jpg");

        let r = mnemos(&[&raw, &destino]);
        assert!(r.status.success(), "{}", err(&r));
        let texto = out(&r);
        assert!(texto.contains("Formato:      JPEG"), "{texto}");
        assert!(texto.contains("Tamaño:       64 × 48 px"), "{texto}");
        assert!(
            texto.contains("Orientación:  6 (se gira 90° a la derecha"),
            "{texto}"
        );
        assert_eq!(std::fs::read(&destino).unwrap(), preview);
        assert_eq!(std::fs::read(&raw).unwrap(), antes);
        assert_eq!(std::fs::metadata(&raw).unwrap().modified().unwrap(), fecha);
    }

    #[test]
    fn no_sobrescribe_un_destino_que_ya_existe() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("foto.nef");
        std::fs::write(&raw, dng(1, &jpeg(16, 16))).unwrap();
        let destino = dir.path().join("ya-esta.jpg");
        std::fs::write(&destino, b"no me pises").unwrap();

        let r = mnemos(&[&raw, &destino]);
        assert!(!r.status.success());
        assert!(err(&r).contains("ya existe"), "{}", err(&r));
        assert_eq!(std::fs::read(&destino).unwrap(), b"no me pises");

        // Tampoco con el propio RAW como destino.
        let antes = std::fs::read(&raw).unwrap();
        let r = mnemos(&[&raw, &raw]);
        assert!(!r.status.success());
        assert_eq!(std::fs::read(&raw).unwrap(), antes);
    }

    #[test]
    fn no_escribe_en_originales_ni_en_mnemos() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("Biblioteca");
        Library::create(&lib).unwrap();
        let raw = dir.path().join("foto.cr2");
        std::fs::write(&raw, dng(1, &jpeg(16, 16))).unwrap();

        for destino in [
            lib.join("Originales").join("vista.jpg"),
            lib.join(".mnemos").join("vista.jpg"),
        ] {
            let r = mnemos(&[&raw, &destino]);
            assert!(!r.status.success(), "{}", destino.display());
            assert!(
                err(&r).contains("dentro de Originales o .mnemos"),
                "{}",
                err(&r)
            );
            assert!(!destino.exists(), "{}", destino.display());
        }

        // Con una carpeta: ni la salida ni sus carpetas se crean.
        let raws = dir.path().join("raws");
        std::fs::create_dir(&raws).unwrap();
        std::fs::write(raws.join("a.arw"), dng(1, &jpeg(16, 16))).unwrap();
        let salida = lib.join("Originales").join("nueva").join("sub");
        let r = mnemos(&[&raws, &salida]);
        assert!(!r.status.success());
        assert!(
            err(&r).contains("dentro de Originales o .mnemos"),
            "{}",
            err(&r)
        );
        assert!(!lib.join("Originales").join("nueva").exists());

        // Ni dando la vuelta con `..` por una carpeta que aún no existe.
        let salida = lib.join("Nueva").join("..").join("Originales").join("x");
        let r = mnemos(&[&raws, &salida]);
        assert!(!r.status.success());
        assert!(!lib.join("Nueva").exists());
        assert!(!lib.join("Originales").join("x").exists());
    }

    #[test]
    fn escribe_en_la_carpeta_de_la_biblioteca_fuera_de_originales() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("Biblioteca");
        Library::create(&lib).unwrap();
        let raw = dir.path().join("foto.cr2");
        std::fs::write(&raw, dng(1, &jpeg(16, 16))).unwrap();

        let destino = lib.join("vista.jpg");
        let r = mnemos(&[&raw, &destino]);
        assert!(r.status.success(), "{}", err(&r));
        assert!(destino.is_file());

        let raws = dir.path().join("raws");
        std::fs::create_dir(&raws).unwrap();
        std::fs::write(raws.join("a.arw"), dng(1, &jpeg(16, 16))).unwrap();
        let salida = lib.join("Exportadas").join("RAW");
        let r = mnemos(&[&raws, &salida]);
        assert!(r.status.success(), "{}", err(&r));
        assert!(salida.join("a.arw.jpg").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn no_escribe_en_una_biblioteca_a_traves_de_un_enlace() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("Biblioteca");
        Library::create(&lib).unwrap();
        let enlace = dir.path().join("atajo");
        std::os::unix::fs::symlink(lib.join("Originales"), &enlace).unwrap();
        let raw = dir.path().join("foto.dng");
        std::fs::write(&raw, dng(1, &jpeg(16, 16))).unwrap();

        let r = mnemos(&[&raw, &enlace.join("vista.jpg")]);
        assert!(!r.status.success());
        assert!(
            err(&r).contains("dentro de Originales o .mnemos"),
            "{}",
            err(&r)
        );
        assert!(!lib.join("Originales").join("vista.jpg").exists());
    }

    #[test]
    fn rechaza_lo_que_no_es_un_raw() {
        let dir = tempfile::tempdir().unwrap();
        let foto = dir.path().join("foto.jpg");
        std::fs::write(&foto, jpeg(16, 16)).unwrap();
        let destino = dir.path().join("vista.jpg");
        let r = mnemos(&[&foto, &destino]);
        assert!(!r.status.success());
        assert!(err(&r).contains("no es un RAW"), "{}", err(&r));
        assert!(!destino.exists());

        // Extensión de RAW, pero sin estructura que se reconozca.
        let falso = dir.path().join("falso.dng");
        std::fs::write(&falso, b"esto no es un raw").unwrap();
        let r = mnemos(&[&falso, &destino]);
        assert!(!r.status.success());
        assert!(
            err(&r).contains("no trae ninguna vista previa"),
            "{}",
            err(&r)
        );
        assert!(!destino.exists());
    }

    #[test]
    fn con_una_carpeta_guarda_la_de_cada_raw_sin_subcarpetas() {
        let dir = tempfile::tempdir().unwrap();
        let raws = dir.path().join("raws");
        std::fs::create_dir_all(raws.join("dentro")).unwrap();
        std::fs::write(raws.join("a.dng"), dng(8, &jpeg(40, 30))).unwrap();
        std::fs::write(raws.join("b.NEF"), dng(1, &jpeg(20, 10))).unwrap();
        std::fs::write(raws.join("roto.cr3"), b"nada").unwrap();
        std::fs::write(raws.join("nota.txt"), b"no es un raw").unwrap();
        std::fs::write(raws.join("dentro").join("c.dng"), dng(1, &jpeg(8, 8))).unwrap();
        let salida = dir.path().join("vistas");
        std::fs::create_dir(&salida).unwrap();
        // Ya existe: no se pisa y cuenta como error, los demás siguen.
        std::fs::write(salida.join("b.NEF.jpg"), b"anterior").unwrap();

        let r = mnemos(&[&raws, &salida]);
        assert!(!r.status.success());
        let texto = out(&r);
        assert!(
            texto.contains("a.dng · JPEG · 40 × 30 px · orientación 8 (se gira 90° a la izquierda"),
            "{texto}"
        );
        assert!(texto.contains("Guardadas:  1"), "{texto}");
        assert!(texto.contains("Con error:  2"), "{texto}");
        assert!(err(&r).contains("b.NEF: ya existe"), "{}", err(&r));
        assert!(err(&r).contains("roto.cr3:"), "{}", err(&r));
        assert_eq!(
            std::fs::read(salida.join("a.dng.jpg")).unwrap(),
            jpeg(40, 30)
        );
        assert_eq!(
            std::fs::read(salida.join("b.NEF.jpg")).unwrap(),
            b"anterior"
        );
        let mut nombres: Vec<String> = std::fs::read_dir(&salida)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        assert_eq!(nombres, ["a.dng.jpg", "b.NEF.jpg"]);

        // Una carpeta de salida que no existe se crea.
        let nueva = dir.path().join("nueva").join("vistas");
        let r = mnemos(&[&raws, &nueva]);
        assert!(!r.status.success());
        assert!(nueva.join("b.NEF.jpg").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn los_nombres_raros_salen_escapados() {
        let dir = tempfile::tempdir().unwrap();
        let raws = dir.path().join("raws");
        std::fs::create_dir(&raws).unwrap();
        std::fs::write(raws.join("borra\x1b[2J.dng"), dng(1, &jpeg(8, 8))).unwrap();
        let r = mnemos(&[&raws, &dir.path().join("vistas")]);
        assert!(r.status.success(), "{}", err(&r));
        assert!(!r.stdout.contains(&0x1b), "{:?}", r.stdout);
        assert!(
            out(&r).contains("borra\\u{1b}[2J.dng · JPEG"),
            "{}",
            out(&r)
        );
    }
}
