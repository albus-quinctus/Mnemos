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

    /// Biblioteca con muchas fotos de 128 KB: la comprobación dura unos
    /// 200 ms en un equipo de desarrollo, cien veces lo que tarda en llegar
    /// la señal.
    #[cfg(unix)]
    fn big_library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::create(dir.path()).unwrap();
        let padding = vec![0_u8; 128 * 1024];
        for i in 0..1_500 {
            let mut salt = i.to_string().into_bytes();
            salt.extend_from_slice(&padding);
            write_png(&dir.path().join(format!("Originales/{i}.png")), &salt);
        }
        lib.index().unwrap();
        dir
    }

    /// Lanza `mnemos verificar` y le manda `SIGINT` en cuanto empieza la
    /// vuelta.
    #[cfg(unix)]
    fn verificar_con_ctrl_c(dir: &Path) -> Output {
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        let mut child = Command::new(env!("CARGO_BIN_EXE_mnemos"))
            .args(["verificar", dir.to_str().unwrap()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // La orden instala el manejador antes de empezar la vuelta, y la
        // vuelta escribe este archivo al empezar: si existe, `SIGINT` ya no
        // mata el proceso.
        let round = dir.join(".mnemos/comprobacion.json");
        let start = Instant::now();
        while !round.exists() {
            assert!(child.try_wait().unwrap().is_none(), "terminó sin empezar");
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(1));
        }
        let kill = Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        child.wait_with_output().unwrap()
    }

    /// `Ctrl+C` a mitad (decisión 005): para limpio con el aviso y código 1,
    /// y la vuelta siguiente continúa con lo que faltaba.
    #[cfg(unix)]
    #[test]
    fn ctrl_c_detiene_y_guarda_lo_hecho() {
        const INTENTOS: u32 = 3;
        for intento in 1..=INTENTOS {
            let dir = big_library();
            let o = verificar_con_ctrl_c(dir.path());
            match o.status.code() {
                Some(1) => {}
                // En un equipo muy cargado la señal puede llegar con la
                // comprobación ya terminada (0) o imprimiendo el resumen
                // (130, como un segundo `Ctrl+C`): no prueba nada, se repite.
                Some(0 | 130) if intento < INTENTOS => {
                    eprintln!("Intento {intento}: la señal llegó tarde; se repite.");
                    continue;
                }
                _ => panic!("{:?}\n{}{}", o.status, out(&o), err(&o)),
            }
            assert!(
                err(&o).contains("Comprobación detenida. Vuelve a lanzar la orden para continuar."),
                "{}",
                err(&o)
            );
            assert!(!out(&o).contains("Todo en orden"), "{}", out(&o));

            // Lo hecho queda guardado y la vuelta sigue donde se quedó.
            let o = verificar(dir.path(), &[]);
            assert!(err(&o).contains("Continuando"), "{}", err(&o));
            assert_eq!(o.status.code(), Some(0), "{}", err(&o));
            assert!(
                out(&o).contains("Todo en orden: 1 500 fotos comprobadas."),
                "{}",
                out(&o)
            );
            return;
        }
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
