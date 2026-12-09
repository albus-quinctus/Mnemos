//! Los nombres que salen de la biblioteca se muestran con los caracteres de
//! control escapados: un nombre con secuencias ANSI no altera la terminal.

// Windows no admite caracteres de control en los nombres de archivo.
#[cfg(unix)]
mod terminal {
    use std::process::Command;

    use mnemos_core::Library;

    #[test]
    fn los_nombres_con_escapes_ansi_salen_escapados() {
        let dir = tempfile::tempdir().unwrap();
        Library::create(dir.path()).unwrap();
        // Archivos sin indexar: `verificar` los lista en «Que sobran».
        let originales = dir.path().join("Originales");
        std::fs::write(originales.join("borra\x1b[2J.jpg"), b"x").unwrap();
        std::fs::write(originales.join("Año nuevo 🎉.jpg"), b"y").unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(["verificar", dir.path().to_str().unwrap()])
            .output()
            .unwrap();
        assert!(!o.stdout.contains(&0x1b), "{:?}", o.stdout);
        let out = String::from_utf8(o.stdout).unwrap();
        assert!(out.contains("  Originales/borra\\u{1b}[2J.jpg\n"), "{out}");
        assert!(out.contains("  Originales/Año nuevo 🎉.jpg\n"), "{out}");
    }
}
