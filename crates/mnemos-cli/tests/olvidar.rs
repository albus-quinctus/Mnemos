//! `mnemos olvidar` (decisión 012, spec 029).

#[cfg(test)]
mod olvidar {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Output, Stdio};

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

    /// Biblioteca con «a.png» y «b.png» indexadas y «a.png» borrada a mano.
    fn library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        write_png(&dir.path().join("Originales/a.png"), b"a");
        write_png(&dir.path().join("Originales/b.png"), b"b");
        lib.index().unwrap();
        std::fs::remove_file(dir.path().join("Originales/a.png")).unwrap();
        dir
    }

    fn mnemos(args: &[&str], stdin: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn text(out: &Output) -> String {
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn fotos(dir: &Path) -> u64 {
        Library::open(dir).unwrap().info().unwrap().photos
    }

    #[test]
    fn sin_decir_que_si_no_olvida_nada() {
        let dir = library();
        let lib = dir.path().to_str().unwrap();
        let out = mnemos(&["olvidar", lib], "no\n");
        assert!(out.status.success());
        let text = text(&out);
        assert!(
            text.contains("No están en el disco: 1\n  Originales/a.png"),
            "{text}"
        );
        assert!(
            text.contains("¿Olvidar 1 foto que no está en el disco?"),
            "{text}"
        );
        assert!(text.contains("No se ha olvidado nada."), "{text}");
        assert_eq!(fotos(dir.path()), 2);
    }

    #[test]
    fn diciendo_que_si_olvida_solo_la_que_falta() {
        let dir = library();
        let lib = dir.path().to_str().unwrap();
        let out = mnemos(&["olvidar", lib], "sí\n");
        assert!(out.status.success(), "{}", text(&out));
        assert!(text(&out).contains("Olvidadas: 1"));
        assert_eq!(fotos(dir.path()), 1);
        assert!(dir.path().join("Originales/b.png").exists());
        let out = mnemos(&["olvidar", lib], "");
        assert!(text(&out).contains("No falta ninguna foto"));
    }

    #[test]
    fn con_confirmar_no_pregunta() {
        let dir = library();
        let lib = dir.path().to_str().unwrap();
        let out = mnemos(&["olvidar", lib, "--confirmar"], "");
        assert!(out.status.success());
        assert!(!text(&out).contains("Escribe «sí»"));
        assert_eq!(fotos(dir.path()), 1);
    }

    #[test]
    fn con_el_disco_desconectado_da_error_y_no_olvida() {
        let dir = library();
        std::fs::rename(
            dir.path().join("Originales"),
            dir.path().join("Originales-fuera"),
        )
        .unwrap();
        let lib = dir.path().to_str().unwrap();
        let out = mnemos(&["olvidar", lib, "--confirmar"], "");
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("¿está conectado el disco?"));
        std::fs::rename(
            dir.path().join("Originales-fuera"),
            dir.path().join("Originales"),
        )
        .unwrap();
        assert_eq!(fotos(dir.path()), 2);
    }
}
