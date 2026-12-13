//! `mnemos verificar` (spec 022).

#[cfg(test)]
mod verificar {
    use std::path::Path;
    use std::process::{Command, Output};

    use mnemos_core::Library;

    /// PNG mínimo (solo cabecera), distinto según `salt`.
    fn write_png(path: &Path, salt: &[u8]) {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&10u32.to_be_bytes());
        v.extend_from_slice(&10u32.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        v.extend_from_slice(salt);
        std::fs::write(path, v).unwrap();
    }

    /// Biblioteca con tres fotos indexadas: «a.png», «b.png» y «c.png».
    fn library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        for name in ["a", "b", "c"] {
            write_png(
                &dir.path().join(format!("Originales/{name}.png")),
                name.as_bytes(),
            );
        }
        lib.index().unwrap();
        dir
    }

    fn mnemos(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(args)
            .output()
            .unwrap()
    }

    fn verificar(dir: &Path, extra: &[&str]) -> Output {
        let mut args = vec!["verificar", dir.to_str().unwrap()];
        args.extend_from_slice(extra);
        mnemos(&args)
    }

    fn out(o: &Output) -> String {
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    fn err(o: &Output) -> String {
        String::from_utf8_lossy(&o.stderr).into_owned()
    }

    #[test]
    fn biblioteca_sana() {
        let dir = library();
        let o = verificar(dir.path(), &[]);
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        assert!(out(&o).contains("Todo en orden: 3 fotos comprobadas."));
    }

    #[test]
    fn danado_y_que_falta() {
        let dir = library();
        let a = dir.path().join("Originales/a.png");
        let mut bytes = std::fs::read(&a).unwrap();
        bytes.push(0xFF);
        std::fs::write(&a, bytes).unwrap();
        std::fs::remove_file(dir.path().join("Originales/b.png")).unwrap();

        let o = verificar(dir.path(), &[]);
        assert_eq!(o.status.code(), Some(1), "{}", err(&o));
        let text = out(&o);
        assert!(text.contains("Dañados: 1\n  Originales/a.png"), "{text}");
        assert!(text.contains("Que faltan: 1\n  Originales/b.png"), "{text}");
        assert!(!text.contains("Todo en orden"));
        // No toca los originales.
        assert!(!dir.path().join("Originales/b.png").exists());
        assert!(dir.path().join("Originales/c.png").exists());
    }

    #[test]
    fn de_nuevo_vuelve_a_comprobarlo_todo() {
        let dir = library();
        assert_eq!(verificar(dir.path(), &[]).status.code(), Some(0));
        // Se reabre la vuelta como si se hubiera cancelado al final y se
        // estropea una foto que ya contaba como comprobada.
        let round = dir.path().join(".mnemos/comprobacion.json");
        let text = std::fs::read_to_string(&round).unwrap();
        let cut = text.find("\"finished_at\":").unwrap();
        std::fs::write(&round, format!("{}\"finished_at\":null}}", &text[..cut])).unwrap();
        let a = dir.path().join("Originales/a.png");
        let mut bytes = std::fs::read(&a).unwrap();
        bytes.push(0xFF);
        std::fs::write(&a, bytes).unwrap();

        // Sin la opción continúa la vuelta y no vuelve a leer lo comprobado.
        let o = verificar(dir.path(), &[]);
        assert!(err(&o).contains("Continuando"), "{}", err(&o));
        assert_eq!(o.status.code(), Some(0), "{}", out(&o));

        // Con ella empieza de cero y lo encuentra.
        let o = verificar(dir.path(), &["--de-nuevo"]);
        assert_eq!(o.status.code(), Some(1), "{}", err(&o));
        assert!(out(&o).contains("Originales/a.png"));
    }

    #[test]
    fn uso_incorrecto() {
        let dir = library();
        let p = dir.path().to_str().unwrap();
        for args in [
            vec!["verificar"],
            vec!["verificar", p, "--otra"],
            vec!["verificar", p, "--de-nuevo", "sobra"],
        ] {
            let o = mnemos(&args);
            assert_eq!(o.status.code(), Some(2), "{args:?}");
            assert!(err(&o).contains("mnemos verificar"));
        }
    }

    #[test]
    fn reubica_la_que_se_movio() {
        let dir = library();
        let o = dir.path().join("Originales");
        std::fs::create_dir_all(o.join("sub")).unwrap();
        std::fs::rename(o.join("b.png"), o.join("sub/b.png")).unwrap();

        let r = verificar(dir.path(), &[]);
        assert_eq!(r.status.code(), Some(0), "{}", err(&r));
        let text = out(&r);
        assert!(
            text.contains(
                "1 foto estaba en otra ruta y se ha reubicado:\n  Originales/b.png -> Originales/sub/b.png"
            ),
            "{text}"
        );
        assert!(
            text.contains("Todo en orden: 3 fotos comprobadas."),
            "{text}"
        );
    }
}
