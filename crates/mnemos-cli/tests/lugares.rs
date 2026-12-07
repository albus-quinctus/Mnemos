//! `mnemos lugares` (spec 026).

#[cfg(test)]
mod lugares {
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

    /// Biblioteca con tres fotos indexadas; «a» y «b» con coordenadas de
    /// Oviedo (como las de Takeout) y «c» sin ellas.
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
        lib.connection()
            .execute(
                "UPDATE photos SET latitude = 43.3614, longitude = -5.8494
                  WHERE rel_path IN ('Originales/a.png', 'Originales/b.png')",
                [],
            )
            .unwrap();
        dir
    }

    fn lugares(dir: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(["lugares", dir.to_str().unwrap()])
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
    fn calcula_los_lugares_y_resume() {
        let dir = library();
        let o = lugares(dir.path());
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        let text = out(&o);
        assert!(text.contains("Hechas:         3"), "{text}");
        assert!(text.contains("Fallidas:       0"), "{text}");
        assert!(text.contains("Fotos con lugar: 2"), "{text}");
        assert!(text.contains("Lugares:        1"), "{text}");

        // Una segunda vez no queda nada por hacer.
        let o = lugares(dir.path());
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        assert!(out(&o).contains("Hechas:         0"), "{}", out(&o));
        assert!(out(&o).contains("Fotos con lugar: 2"), "{}", out(&o));
    }

    #[test]
    fn sin_la_carpeta_de_originales_sale_con_error() {
        let dir = library();
        std::fs::rename(
            dir.path().join("Originales"),
            dir.path().join("Originales-fuera"),
        )
        .unwrap();
        let o = lugares(dir.path());
        assert_ne!(o.status.code(), Some(0), "{}", out(&o));
        assert!(err(&o).contains("Originales"), "{}", err(&o));
        // Nada cuenta intentos: al volver el disco, se hace todo.
        std::fs::rename(
            dir.path().join("Originales-fuera"),
            dir.path().join("Originales"),
        )
        .unwrap();
        let o = lugares(dir.path());
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        assert!(out(&o).contains("Hechas:         3"), "{}", out(&o));
    }

    #[test]
    fn la_ayuda_incluye_la_orden() {
        let o = Command::new(env!("CARGO_BIN_EXE_mnemos")).output().unwrap();
        assert_eq!(o.status.code(), Some(2));
        assert!(
            err(&o).contains("mnemos lugares <biblioteca>"),
            "{}",
            err(&o)
        );
    }
}
