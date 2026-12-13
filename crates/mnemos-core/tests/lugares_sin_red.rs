//! Lugares sin conexión (spec 026): la pasada de lugares no puede abrir
//! ninguna conexión de red.
//!
//! Se comprueba en dos niveles, sin depender de que la máquina de pruebas
//! tenga o no red:
//! - ni `mnemos-core` ni nada de lo que enlaza (según `Cargo.lock`) es un
//!   cliente de red o HTTP;
//! - el código de la pasada (núcleo, lectura de imágenes, la orden
//!   `mnemos lugares` y el hilo de la app) no usa `std::net`.
//!
//! La lista de ciudades va dentro del binario (`include_bytes!` en
//! `geodata.rs`), así que no hay nada que descargar.

#![cfg(test)]

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const RAIZ: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Paquetes que abren conexiones: clientes HTTP, sus pilas de red y TLS.
const DE_RED: [&str; 18] = [
    "reqwest",
    "ureq",
    "hyper",
    "h2",
    "h3",
    "curl",
    "curl-sys",
    "isahc",
    "attohttpc",
    "surf",
    "tokio",
    "mio",
    "socket2",
    "native-tls",
    "rustls",
    "openssl",
    "quinn",
    "tungstenite",
];

/// Lo que en el código delataría una conexión.
const USOS_DE_RED: [&str; 7] = [
    "std::net",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "ToSocketAddrs",
    "reqwest",
    "ureq",
];

/// Dependencias de cada paquete de `Cargo.lock`, por nombre.
fn grafo_del_lock() -> HashMap<String, Vec<String>> {
    let lock = fs::read_to_string(Path::new(RAIZ).join("Cargo.lock")).unwrap();
    let mut grafo: HashMap<String, Vec<String>> = HashMap::new();
    for bloque in lock.split("[[package]]").skip(1) {
        let mut nombre = None;
        let mut deps = Vec::new();
        let mut en_deps = false;
        for linea in bloque.lines().map(str::trim) {
            if let Some(n) = linea.strip_prefix("name = ") {
                nombre = Some(n.trim_matches('"').to_owned());
            } else if linea.starts_with("dependencies = [") {
                en_deps = true;
            } else if en_deps && linea == "]" {
                en_deps = false;
            } else if en_deps {
                // `"nombre"` o `"nombre versión"`.
                let dep = linea.trim_end_matches(',').trim_matches('"');
                deps.push(dep.split(' ').next().unwrap().to_owned());
            }
        }
        grafo
            .entry(nombre.expect("paquete sin nombre"))
            .or_default()
            .extend(deps);
    }
    grafo
}

/// `paquete` y todo lo que enlaza, también lo de las pruebas.
fn alcanzables(grafo: &HashMap<String, Vec<String>>, paquete: &str) -> BTreeSet<String> {
    let mut vistos = BTreeSet::new();
    let mut pendientes = vec![paquete.to_owned()];
    while let Some(p) = pendientes.pop() {
        if !vistos.insert(p.clone()) {
            continue;
        }
        pendientes.extend(grafo.get(&p).into_iter().flatten().cloned());
    }
    vistos
}

#[test]
fn el_nucleo_no_enlaza_ningun_cliente_de_red() {
    let grafo = grafo_del_lock();
    for paquete in ["mnemos-core", "mnemos-cli"] {
        let todos = alcanzables(&grafo, paquete);
        // El grafo se ha leído bien: llega a lo que sabemos que usa.
        assert!(
            todos.contains("rusqlite") && todos.contains("flate2"),
            "{todos:?}"
        );
        let de_red: Vec<&str> = DE_RED.into_iter().filter(|p| todos.contains(*p)).collect();
        assert!(de_red.is_empty(), "{paquete} enlaza {de_red:?}");
    }
    // Control: la app de escritorio (Tauri) sí enlaza `tokio`, así que la
    // lista no está vacía por un fallo al leer el grafo.
    assert!(alcanzables(&grafo, "mnemos-desktop").contains("tokio"));
}

/// Archivos `.rs` bajo `dir`.
fn fuentes(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entrada in fs::read_dir(dir).unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.is_dir() {
            out.extend(fuentes(&ruta));
        } else if ruta.extension().is_some_and(|e| e == "rs") {
            out.push(ruta);
        }
    }
    out
}

#[test]
fn el_codigo_de_la_pasada_de_lugares_no_usa_la_red() {
    let raiz = Path::new(RAIZ);
    let mut archivos = fuentes(&raiz.join("crates/mnemos-core/src"));
    archivos.extend(fuentes(&raiz.join("crates/mnemos-imaging/src")));
    archivos.push(raiz.join("crates/mnemos-cli/src/main.rs"));
    archivos.push(raiz.join("apps/desktop/src-tauri/src/lugares.rs"));
    assert!(
        archivos.iter().any(|a| a.ends_with("places.rs"))
            && archivos.iter().any(|a| a.ends_with("geodata.rs"))
            && archivos.iter().any(|a| a.ends_with("jobs.rs")),
        "faltan los archivos de la pasada: {archivos:?}"
    );
    for archivo in &archivos {
        let texto = fs::read_to_string(archivo).unwrap();
        for uso in USOS_DE_RED {
            assert!(!texto.contains(uso), "{} usa {uso}", archivo.display());
        }
    }
    // La lista de ciudades va dentro del binario.
    let geodata = fs::read_to_string(raiz.join("crates/mnemos-core/src/geodata.rs")).unwrap();
    assert!(geodata.contains("include_bytes!(\"../data/lugares.tsv.gz\")"));
}
