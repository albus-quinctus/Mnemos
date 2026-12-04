//! `mnemos copias` y `mnemos restaurar` (spec 022).

#[cfg(test)]
mod copias {
    use std::path::Path;
    use std::process::{Command, Output};

    use mnemos_core::Library;

    fn mnemos(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(args)
            .output()
            .unwrap()
    }

    fn texto(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    fn copias_dir(root: &Path) -> std::path::PathBuf {
        let dir = root.join(".mnemos").join("copias");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Biblioteca con un álbum «Viaje» y la copia `name` hecha con él.
    fn con_copia(name: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        lib.create_album("Viaje").unwrap();
        drop(lib);
        let db = dir.path().join(".mnemos").join("mnemos.db");
        std::fs::copy(&db, copias_dir(dir.path()).join(name)).unwrap();
        dir
    }

    fn albumes(root: &Path) -> usize {
        Library::open(root).unwrap().albums().unwrap().len()
    }

    #[test]
    fn sin_copias_lo_dice() {
        let dir = tempfile::tempdir().unwrap();
        Library::create(dir.path()).unwrap();
        for e in std::fs::read_dir(copias_dir(dir.path())).unwrap() {
            std::fs::remove_file(e.unwrap().path()).unwrap();
        }
        let out = mnemos(&["copias", dir.path().to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(0));
        assert!(texto(&out.stdout).contains("No hay copias de la base."));
    }

    #[test]
    fn lista_con_fecha_tipo_esquema_y_fotos() {
        let dir = con_copia("mnemos-2026-11-24-103205-antes-v14.db");
        let copias = copias_dir(dir.path());
        std::fs::copy(
            copias.join("mnemos-2026-11-24-103205-antes-v14.db"),
            copias.join("mnemos-2026-11-23.db"),
        )
        .unwrap();
        std::fs::copy(
            copias.join("mnemos-2026-11-24-103205-antes-v14.db"),
            copias.join("mnemos-2026-11-25-081500-antes-de-restaurar.db"),
        )
        .unwrap();
        std::fs::write(copias.join("mnemos-2026-11-20.db"), b"basura").unwrap();
        std::fs::write(copias.join("notas.txt"), b"ajeno").unwrap();

        let out = mnemos(&["copias", dir.path().to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(0));
        let s = texto(&out.stdout);
        assert!(s.contains("Copias de la base: 4"), "{s}");
        assert!(
            s.contains("24 nov 2026 10:32  antes de migrar (v14)"),
            "{s}"
        );
        assert!(s.contains("25 nov 2026 08:15  antes de restaurar"), "{s}");
        assert!(
            s.contains("mnemos-2026-11-23.db  23 nov 2026  diaria"),
            "{s}"
        );
        assert!(s.contains("0 fotos"), "{s}");
        assert!(!s.contains("23 nov 2026 00"), "{s}");
        assert!(!s.contains("notas.txt"), "{s}");
        let danada = s.lines().find(|l| l.contains("2026-11-20")).unwrap();
        assert!(danada.ends_with("(dañada)"), "{s}");
        // Más reciente primero.
        let pos = |t: &str| s.find(t).unwrap();
        assert!(pos("25 nov") < pos("24 nov") && pos("24 nov") < pos("23 nov"));
    }

    #[test]
    fn restaurar_sin_confirmar_no_cambia_nada() {
        let dir = con_copia("mnemos-2026-11-24.db");
        let lib = Library::open(dir.path()).unwrap();
        lib.create_album("Después").unwrap();
        drop(lib);
        let db = dir.path().join(".mnemos").join("mnemos.db");
        let antes = std::fs::read(&db).unwrap();
        let n_copias = std::fs::read_dir(copias_dir(dir.path())).unwrap().count();

        let out = mnemos(&[
            "restaurar",
            dir.path().to_str().unwrap(),
            "mnemos-2026-11-24.db",
        ]);
        assert_eq!(out.status.code(), Some(0));
        assert!(texto(&out.stdout).contains("--confirmar"));
        assert_eq!(std::fs::read(&db).unwrap(), antes);
        assert_eq!(
            std::fs::read_dir(copias_dir(dir.path())).unwrap().count(),
            n_copias
        );
    }

    #[test]
    fn restaurar_con_confirmar_devuelve_los_datos() {
        let dir = con_copia("mnemos-2026-11-24.db");
        let lib = Library::open(dir.path()).unwrap();
        lib.create_album("Después").unwrap();
        drop(lib);

        let out = mnemos(&[
            "restaurar",
            dir.path().to_str().unwrap(),
            "mnemos-2026-11-24.db",
            "--confirmar",
        ]);
        assert_eq!(out.status.code(), Some(0), "{}", texto(&out.stderr));
        let s = texto(&out.stdout);
        assert!(s.contains("Restaurada: mnemos-2026-11-24.db."), "{s}");
        assert!(s.contains("Copia de la base anterior: mnemos-"), "{s}");
        assert!(s.contains("Si la app está abierta, recárgala."), "{s}");
        assert_eq!(albumes(dir.path()), 1);
        let copias = std::fs::read_dir(copias_dir(dir.path()))
            .unwrap()
            .filter_map(|e| e.unwrap().file_name().into_string().ok())
            .any(|n| n.ends_with("-antes-de-restaurar.db"));
        assert!(copias);
    }

    #[test]
    fn copia_inexistente_o_con_ruta_sale_con_1() {
        let dir = con_copia("mnemos-2026-11-24.db");
        let lib = dir.path().to_str().unwrap();
        for nombre in ["mnemos-2026-01-01.db", "../x.db", "a/b.db"] {
            for extra in [None, Some("--confirmar")] {
                let mut args = vec!["restaurar", lib, nombre];
                args.extend(extra);
                let out = mnemos(&args);
                assert_eq!(out.status.code(), Some(1), "{nombre}");
                let err = texto(&out.stderr);
                assert!(err.contains("no hay ninguna copia de la base"), "{err}");
            }
        }
    }

    #[test]
    fn copia_danada_sale_con_1_y_no_cambia_nada() {
        let dir = con_copia("mnemos-2026-11-24.db");
        let copia = copias_dir(dir.path()).join("mnemos-2026-11-24.db");
        let basura = vec![0x5a_u8; std::fs::metadata(&copia).unwrap().len() as usize];
        std::fs::write(&copia, &basura).unwrap();
        let db = dir.path().join(".mnemos").join("mnemos.db");
        let antes = std::fs::read(&db).unwrap();

        for extra in [None, Some("--confirmar")] {
            let mut args = vec![
                "restaurar",
                dir.path().to_str().unwrap(),
                "mnemos-2026-11-24.db",
            ];
            args.extend(extra);
            let out = mnemos(&args);
            assert_eq!(out.status.code(), Some(1));
            assert!(texto(&out.stderr).contains("está dañada"));
        }
        assert_eq!(std::fs::read(&db).unwrap(), antes);
    }

    #[test]
    fn con_la_base_danada_se_puede_restaurar() {
        let dir = con_copia("mnemos-2026-11-24.db");
        let db = dir.path().join(".mnemos").join("mnemos.db");
        std::fs::write(&db, b"basura de base").unwrap();
        let lib = dir.path().to_str().unwrap();

        let out = mnemos(&["copias", lib]);
        assert_eq!(out.status.code(), Some(0));
        assert!(texto(&out.stdout).contains("mnemos-2026-11-24.db"));

        let out = mnemos(&["restaurar", lib, "mnemos-2026-11-24.db", "--confirmar"]);
        assert_eq!(out.status.code(), Some(0), "{}", texto(&out.stderr));
        assert!(texto(&out.stdout).contains("-danada.db."));
        assert_eq!(albumes(dir.path()), 1);
    }
}
