//! Servidor HTTP local para los vídeos (decisión 013).
//!
//! El motor web de Linux (WebKitGTK) reproduce los vídeos con GStreamer, que
//! solo sabe leer `http`, `https` y `blob`: con `mnemos://` ningún vídeo se
//! reproduce ni da miniatura. Por eso los vídeos (spec 019) y los clips de
//! las fotos con movimiento (spec 025) se sirven desde aquí, en los tres
//! sistemas, y el resto de imágenes sigue por `mnemos://`.
//!
//! Para que nadie más que la ventana de la app pueda usarlo:
//!
//! - Escucha solo en `127.0.0.1`, en un puerto que elige el sistema.
//! - Cada arranque genera una clave aleatoria de 128 bits que va en la ruta:
//!   `http://127.0.0.1:<puerto>/<clave>/video/<id>`. Sin ella, 404.
//! - La cabecera `Host` tiene que ser exactamente `127.0.0.1:<puerto>`, para
//!   que una página de internet no lo alcance con un nombre propio que apunte
//!   a `127.0.0.1` (*DNS rebinding*).
//! - Solo atiende `GET`, `HEAD` y `OPTIONS` de `video/<id>` y
//!   `movimiento/<id>`, por id, nunca por ruta: el archivo lo localiza la
//!   biblioteca, como en `mnemos://`.
//! - Limita el tamaño de la cabecera, el tiempo para enviarla, la espera
//!   entre peticiones y las conexiones abiertas a la vez.

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tauri::http::{Response, StatusCode, header};

use crate::media::{self, Kind};

/// Mayor cabecera de petición que se acepta. Las del motor web ocupan menos
/// de 1 KiB.
const MAX_CABECERA: usize = 8 * 1024;

/// Conexiones abiertas a la vez. El motor web abre unas pocas por vídeo.
const MAX_CONEXIONES: usize = 64;

/// Cada cuánto se mira si sigue ahí un cliente que ha dejado de leer el
/// vídeo. Dejar de leer no es un fallo: con el vídeo en pausa, o con su
/// búfer lleno, el motor web no pide más hasta que lo necesita, a veces
/// durante minutos. Cortar entonces deja el vídeo parado donde se acabaron
/// los datos (antes se cortaba a los 60 s).
const ESPERA_ESCRITURA: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(30)
};

/// Lo más que puede durar una pausa sin leer nada. Solo es un tope para que
/// una conexión olvidada no tenga el archivo abierto para siempre. No se
/// aplica en Windows (ver `espera_escritura`).
const PAUSA_MAXIMA: Duration = if cfg!(test) {
    Duration::from_secs(2)
} else {
    Duration::from_secs(12 * 60 * 60)
};

/// Tiempo que una conexión puede estar sin pedir nada, antes de la primera
/// petición y entre una y otra. El motor web vuelve a conectar si la necesita.
const ESPERA_ENTRE_PETICIONES: Duration = if cfg!(test) {
    Duration::from_secs(1)
} else {
    Duration::from_secs(15)
};

/// Tiempo total para enviar una cabecera entera desde su primer byte. Sin él,
/// un cliente que manda un byte cada pocos segundos tendría la conexión
/// ocupada para siempre.
const PLAZO_CABECERA: Duration = if cfg!(test) {
    Duration::from_secs(1)
} else {
    Duration::from_secs(10)
};

/// Líneas vacías que se toleran antes de la petición (RFC 9112 §2.2).
const MAX_LINEAS_VACIAS: usize = 2;

/// Pausa tras un fallo de `accept` (por ejemplo, sin descriptores libres),
/// para no girar en vacío mientras dura.
const PAUSA_ACCEPT: Duration = Duration::from_millis(50);

/// Lo que se pide, ya comprobado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peticion {
    pub kind: Kind,
    pub id: i64,
    /// Cabecera `Range`, tal cual.
    pub range: Option<String>,
    /// Cabecera `Origin`, tal cual.
    pub origin: Option<String>,
}

/// La respuesta a una petición válida: la cabecera y, si hay vídeo que
/// enviar, de dónde sale. `Content-Length` es el de `flujo` si lo hay, y si
/// no, el del cuerpo de `respuesta`.
pub struct Salida {
    pub respuesta: Response<Vec<u8>>,
    pub flujo: Option<media::Stream>,
}

impl From<Response<Vec<u8>>> for Salida {
    fn from(respuesta: Response<Vec<u8>>) -> Self {
        Self {
            respuesta,
            flujo: None,
        }
    }
}

/// Quien responde a una petición válida.
pub type Atender = dyn Fn(&Peticion) -> Salida + Send + Sync;

/// El servidor ya en marcha. Vive hasta que se cierra la app.
#[derive(Debug, Clone)]
pub struct Servidor {
    base: String,
}

impl Servidor {
    /// Arranca el servidor en un hilo propio. `atender` recibe solo las
    /// peticiones que han pasado todas las comprobaciones.
    ///
    /// `dev_origin` es el origen del servidor de desarrollo, que solo se pasa
    /// en las compilaciones de depuración (como en `mnemos://`).
    pub fn iniciar(atender: Arc<Atender>, dev_origin: Option<String>) -> io::Result<Self> {
        let clave = clave_aleatoria()?;
        let escucha = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let puerto = escucha.local_addr()?.port();
        let base = format!("http://127.0.0.1:{puerto}/{clave}");
        let config = Arc::new(Config {
            host: format!("127.0.0.1:{puerto}"),
            clave,
            atender,
            dev_origin,
            abiertas: AtomicUsize::new(0),
        });
        std::thread::Builder::new()
            .name("mnemos-medios".to_owned())
            .spawn(move || aceptar(&escucha, &config))?;
        Ok(Self { base })
    }

    /// `http://127.0.0.1:<puerto>/<clave>`: la interfaz le añade
    /// `/video/<id>` o `/movimiento/<id>`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Guion que se carga antes que la página y le dice a `media.ts` dónde
    /// pedir los vídeos.
    pub fn guion_inicial(&self) -> String {
        // La base solo lleva dígitos, letras hexadecimales, `:`, `/` y `.`:
        // no hace falta escaparla, pero JSON lo deja a salvo igualmente.
        let base = serde_json::to_string(&self.base).unwrap_or_else(|_| "null".to_owned());
        format!("window.__MNEMOS_MEDIOS__ = {base};")
    }
}

struct Config {
    host: String,
    clave: String,
    atender: Arc<Atender>,
    dev_origin: Option<String>,
    abiertas: AtomicUsize,
}

/// 128 bits del generador del sistema, en hexadecimal.
fn clave_aleatoria() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|err| io::Error::other(err.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Una conexión abierta en la cuenta de `Config::abiertas`. Se descuenta al
/// soltarla, también si el hilo que la atiende entra en pánico o no llega a
/// arrancar: si no, tras `MAX_CONEXIONES` fallos el servidor dejaría de
/// atender para siempre.
struct Abierta(Arc<Config>);

impl Abierta {
    /// Cuenta una conexión más, o `None` si ya hay demasiadas.
    fn contar(config: &Arc<Config>) -> Option<Self> {
        if config.abiertas.fetch_add(1, Ordering::SeqCst) >= MAX_CONEXIONES {
            config.abiertas.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(Arc::clone(config)))
    }
}

impl Drop for Abierta {
    fn drop(&mut self) {
        self.0.abiertas.fetch_sub(1, Ordering::SeqCst);
    }
}

fn aceptar(escucha: &TcpListener, config: &Arc<Config>) {
    for conexion in escucha.incoming() {
        let Ok(conexion) = conexion else {
            std::thread::sleep(PAUSA_ACCEPT);
            continue;
        };
        // Demasiadas a la vez: se cierra sin leerla.
        let Some(abierta) = Abierta::contar(config) else {
            continue;
        };
        // Si el hilo no arranca, el cierre se lleva `abierta` y la descuenta.
        let _ = std::thread::Builder::new()
            .name("mnemos-medios-conexion".to_owned())
            .spawn(move || {
                let _ = atender_conexion(conexion, &abierta.0);
                drop(abierta);
            });
    }
}

/// Lee de la conexión sin pasar de `limite`: antes de cada lectura ajusta el
/// tiempo de espera a lo que queda. Así el plazo cuenta para toda la
/// cabecera, no para cada trozo.
struct ConPlazo {
    conexion: TcpStream,
    limite: Instant,
}

impl ConPlazo {
    fn plazo(&mut self, espera: Duration) {
        self.limite = Instant::now() + espera;
    }
}

impl Read for ConPlazo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let queda = self.limite.saturating_duration_since(Instant::now());
        if queda.is_zero() {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.conexion.set_read_timeout(Some(queda))?;
        self.conexion.read(buf)
    }
}

/// Atiende las peticiones de una conexión, una detrás de otra, hasta que el
/// cliente la cierra o hay un error.
fn atender_conexion(conexion: TcpStream, config: &Config) -> io::Result<()> {
    conexion.set_write_timeout(espera_escritura())?;
    let _ = conexion.set_nodelay(true);
    let mut lector = BufReader::new(ConPlazo {
        conexion: conexion.try_clone()?,
        limite: Instant::now(),
    });
    let mut escritor = Paciente::new(&conexion);
    loop {
        // Sin pedir nada durante un rato: se cierra.
        lector.get_mut().plazo(ESPERA_ENTRE_PETICIONES);
        if lector.fill_buf()?.is_empty() {
            return Ok(());
        }
        // Ya ha empezado una petición: tiene un plazo para acabar la cabecera.
        lector.get_mut().plazo(PLAZO_CABECERA);
        let cabecera = match leer_cabecera(&mut lector)? {
            Lectura::Cerrada => return Ok(()),
            Lectura::Mala => {
                escribir(
                    &mut escritor,
                    media::status(StatusCode::BAD_REQUEST).into(),
                    true,
                    false,
                )?;
                return Ok(());
            }
            Lectura::Grande => {
                escribir(
                    &mut escritor,
                    media::status(StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE).into(),
                    true,
                    false,
                )?;
                return Ok(());
            }
            Lectura::Lista(cabecera) => cabecera,
        };
        let (salida, cuerpo, seguir) = responder(&cabecera, config);
        escribir(&mut escritor, salida, !seguir, cuerpo)?;
        if !seguir {
            return Ok(());
        }
    }
}

/// El tiempo de espera de escritura de las conexiones. En Windows, ninguno:
/// allí un `send` que vence deja la conexión en un estado indefinido y no se
/// puede seguir usando, así que se espera sin tope. Un cliente que cierra
/// hace fallar la escritura igualmente.
fn espera_escritura() -> Option<Duration> {
    (!cfg!(windows)).then_some(ESPERA_ESCRITURA)
}

/// Escribe en la conexión sin rendirse porque el cliente deje de leer un
/// rato: mientras la conexión siga abierta, espera (hasta `PAUSA_MAXIMA`).
/// Si el cliente la cierra, la escritura falla sola: en `127.0.0.1` el
/// sistema avisa enseguida.
struct Paciente<'a> {
    conexion: &'a TcpStream,
    /// Desde cuándo no sale ni un byte.
    parada: Option<Instant>,
}

impl<'a> Paciente<'a> {
    fn new(conexion: &'a TcpStream) -> Self {
        Self {
            conexion,
            parada: None,
        }
    }
}

impl Write for Paciente<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        loop {
            match (&*self.conexion).write(buf) {
                Ok(n) => {
                    self.parada = None;
                    return Ok(n);
                }
                // Venció `ESPERA_ESCRITURA` sin poder escribir nada.
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    let parada = *self.parada.get_or_insert_with(Instant::now);
                    if parada.elapsed() >= PAUSA_MAXIMA || !sigue_abierta(self.conexion) {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.conexion).flush()
    }
}

/// Si el cliente no ha cerrado la conexión. Mira sin esperar ni consumir
/// nada: si ha cerrado, hay un fin de lectura pendiente.
fn sigue_abierta(conexion: &TcpStream) -> bool {
    if conexion.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0u8; 1];
    let abierta = match conexion.peek(&mut byte) {
        Ok(0) => false,
        // Ya ha mandado la petición siguiente: sigue ahí.
        Ok(_) => true,
        Err(err) => err.kind() == io::ErrorKind::WouldBlock,
    };
    conexion.set_nonblocking(false).is_ok() && abierta
}

enum Lectura {
    Cerrada,
    /// Más líneas vacías de la cuenta antes de la petición.
    Mala,
    Grande,
    Lista(String),
}

/// Lee una cabecera de petición, hasta la línea en blanco.
fn leer_cabecera<R: BufRead>(lector: &mut R) -> io::Result<Lectura> {
    let mut cabecera = Vec::new();
    let mut vacias = 0;
    loop {
        let mut linea = Vec::new();
        let limite = (MAX_CABECERA + 1 - cabecera.len()) as u64;
        let leidos = lector.by_ref().take(limite).read_until(b'\n', &mut linea)?;
        if leidos == 0 {
            return Ok(if cabecera.is_empty() {
                Lectura::Cerrada
            } else {
                Lectura::Grande
            });
        }
        cabecera.extend_from_slice(&linea);
        if cabecera.len() > MAX_CABECERA {
            return Ok(Lectura::Grande);
        }
        if linea == b"\r\n" || linea == b"\n" {
            // Líneas vacías antes de la petición: se ignoran (RFC 9112 §2.2).
            if cabecera.len() == linea.len() {
                vacias += 1;
                if vacias > MAX_LINEAS_VACIAS {
                    return Ok(Lectura::Mala);
                }
                cabecera.clear();
                continue;
            }
            return Ok(match String::from_utf8(cabecera) {
                Ok(texto) => Lectura::Lista(texto),
                Err(_) => Lectura::Grande,
            });
        }
    }
}

/// Decide la respuesta a una cabecera. Devuelve también si se envía el
/// cuerpo (no en `HEAD`) y si la conexión sigue abierta.
fn responder(cabecera: &str, config: &Config) -> (Salida, bool, bool) {
    let cerrar = |code| (media::status(code).into(), true, false);
    let mut lineas = cabecera.lines();
    let Some(primera) = lineas.next() else {
        return cerrar(StatusCode::BAD_REQUEST);
    };
    let mut partes = primera.split(' ');
    let (Some(metodo), Some(destino), Some(version), None) =
        (partes.next(), partes.next(), partes.next(), partes.next())
    else {
        return cerrar(StatusCode::BAD_REQUEST);
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return cerrar(StatusCode::HTTP_VERSION_NOT_SUPPORTED);
    }

    let mut host = None;
    let mut range = None;
    let mut origin = None;
    let mut con_cuerpo = false;
    let mut cerrar_despues = version == "HTTP/1.0";
    for linea in lineas {
        if linea.is_empty() {
            continue;
        }
        let Some((nombre, valor)) = linea.split_once(':') else {
            return cerrar(StatusCode::BAD_REQUEST);
        };
        // El nombre es un token: sin espacios ni nada raro (RFC 9110 §5.1).
        if nombre.is_empty()
            || !nombre
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        {
            return cerrar(StatusCode::BAD_REQUEST);
        }
        let valor = valor.trim();
        match nombre.to_ascii_lowercase().as_str() {
            // Dos `Host` es una petición mal formada (RFC 9112 §3.2).
            "host" if host.is_some() => return cerrar(StatusCode::BAD_REQUEST),
            "host" => host = Some(valor),
            "range" => range = Some(valor.to_owned()),
            "origin" => origin = Some(valor.to_owned()),
            "content-length" => con_cuerpo |= valor != "0",
            "transfer-encoding" => con_cuerpo = true,
            "connection" => {
                let valor = valor.to_ascii_lowercase();
                if valor.split(',').any(|v| v.trim() == "close") {
                    cerrar_despues = true;
                }
            }
            _ => {}
        }
    }
    // Contra el DNS rebinding: solo vale la dirección tal cual.
    if host != Some(config.host.as_str()) {
        return cerrar(StatusCode::MISDIRECTED_REQUEST);
    }
    // Ninguna petición válida lleva cuerpo; leerlo no sirve de nada.
    if con_cuerpo {
        return cerrar(StatusCode::BAD_REQUEST);
    }
    let Some((kind, id)) = ruta(destino, &config.clave) else {
        return cerrar(StatusCode::NOT_FOUND);
    };
    let seguir = !cerrar_despues;
    match metodo {
        "GET" | "HEAD" => {
            let peticion = Peticion {
                kind,
                id,
                range,
                origin,
            };
            ((config.atender)(&peticion), metodo == "GET", seguir)
        }
        // El motor web no suele preguntar antes de pedir un vídeo, pero si lo
        // hace se le contesta con el mismo origen que tendrá el vídeo.
        "OPTIONS" => {
            let mut respuesta = media::status(StatusCode::NO_CONTENT);
            let permitido = media::allowed_origin(origin.as_deref(), config.dev_origin.as_deref())
                .and_then(|o| header::HeaderValue::from_str(o).ok());
            let cabeceras = respuesta.headers_mut();
            cabeceras.insert(header::VARY, header::HeaderValue::from_static("origin"));
            if let Some(permitido) = permitido {
                cabeceras.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, permitido);
                cabeceras.insert(
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                    header::HeaderValue::from_static("GET, HEAD"),
                );
                cabeceras.insert(
                    header::ACCESS_CONTROL_ALLOW_HEADERS,
                    header::HeaderValue::from_static("range"),
                );
            }
            (respuesta.into(), false, seguir)
        }
        _ => {
            let mut respuesta = media::status(StatusCode::METHOD_NOT_ALLOWED);
            respuesta.headers_mut().insert(
                header::ALLOW,
                header::HeaderValue::from_static("GET, HEAD, OPTIONS"),
            );
            (respuesta.into(), false, false)
        }
    }
}

/// `/<clave>/video/<id>` o `/<clave>/movimiento/<id>`. Cualquier otra cosa,
/// también con la clave, es `None`.
fn ruta(destino: &str, clave: &str) -> Option<(Kind, i64)> {
    let resto = destino.strip_prefix('/')?;
    let (dada, resto) = resto.split_once('/')?;
    if !misma_clave(dada, clave) {
        return None;
    }
    // Sin `%2F` ni consultas: la interfaz pide siempre la forma limpia.
    if resto.contains('%') || resto.contains('?') {
        return None;
    }
    match media::parse(resto)? {
        (kind @ (Kind::Video | Kind::Motion | Kind::Viewing), id) => Some((kind, id)),
        _ => None,
    }
}

/// Compara la clave sin cortar en el primer byte distinto, para no dar pistas
/// por el tiempo de respuesta.
fn misma_clave(dada: &str, clave: &str) -> bool {
    dada.len() == clave.len()
        && dada
            .bytes()
            .zip(clave.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// Escribe la respuesta en HTTP/1.1. `Content-Length` siempre va, también
/// en `HEAD` y en las respuestas vacías, para que el cliente sepa dónde
/// acaba. El vídeo se copia del archivo a la conexión por partes.
fn escribir(
    salida: &mut impl Write,
    Salida { respuesta, flujo }: Salida,
    cerrar: bool,
    con_cuerpo: bool,
) -> io::Result<()> {
    let status = respuesta.status();
    let longitud = flujo
        .as_ref()
        .map_or(respuesta.body().len() as u64, |f| f.len);
    let mut texto = format!(
        "HTTP/1.1 {} {}\r\n",
        status.as_u16(),
        status.canonical_reason().unwrap_or("")
    );
    for (nombre, valor) in respuesta.headers() {
        if nombre == header::CONTENT_LENGTH || nombre == header::CONNECTION {
            continue;
        }
        let Ok(valor) = valor.to_str() else { continue };
        texto.push_str(&format!("{nombre}: {valor}\r\n"));
    }
    texto.push_str(&format!(
        "content-length: {longitud}\r\nconnection: {}\r\n\r\n",
        if cerrar { "close" } else { "keep-alive" }
    ));
    salida.write_all(texto.as_bytes())?;
    if con_cuerpo {
        match flujo {
            Some(media::Stream {
                mut file,
                from,
                len,
            }) => {
                file.seek(SeekFrom::Start(from))?;
                let copiados = io::copy(&mut file.take(len), salida)?;
                // El disco se ha quitado o el archivo ha encogido: ya se ha
                // prometido la longitud, así que solo queda cortar.
                if copiados < len {
                    return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
                }
            }
            None => salida.write_all(respuesta.body())?,
        }
    }
    salida.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// Un servidor que responde con `video/<id>` en el cuerpo, como si fuera
    /// el vídeo, y guarda la última petición.
    fn servidor() -> (Servidor, Arc<std::sync::Mutex<Option<Peticion>>>) {
        let ultima = Arc::new(std::sync::Mutex::new(None));
        let guardada = Arc::clone(&ultima);
        let atender: Arc<Atender> = Arc::new(move |p: &Peticion| {
            *guardada.lock().unwrap() = Some(p.clone());
            let mut r = Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, "video/mp4")
                .header(header::CONTENT_RANGE, "bytes 0-4/5")
                .body(b"video".to_vec())
                .unwrap();
            media::allow_origin(&mut r, p.origin.as_deref(), None);
            r.into()
        });
        (Servidor::iniciar(atender, None).unwrap(), ultima)
    }

    fn host(s: &Servidor) -> String {
        s.base()
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap()
            .to_owned()
    }

    fn clave(s: &Servidor) -> String {
        s.base().rsplit('/').next().unwrap().to_owned()
    }

    /// Envía `peticion` y lee hasta que el servidor cierra.
    fn enviar(s: &Servidor, peticion: &str) -> String {
        let mut c = TcpStream::connect(host(s)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(peticion.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        out
    }

    fn get(s: &Servidor, ruta: &str, extra: &str) -> String {
        enviar(
            s,
            &format!(
                "GET {ruta} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{extra}\r\n",
                host(s)
            ),
        )
    }

    #[test]
    fn escucha_solo_en_127_0_0_1_con_clave_de_128_bits() {
        let (s, _) = servidor();
        assert!(s.base().starts_with("http://127.0.0.1:"), "{}", s.base());
        let k = clave(&s);
        assert_eq!(k.len(), 32);
        assert!(k.bytes().all(|b| b.is_ascii_hexdigit()));
        // Cada arranque, otra clave.
        let (otro, _) = servidor();
        assert_ne!(clave(&otro), k);
        assert_eq!(
            s.guion_inicial(),
            format!("window.__MNEMOS_MEDIOS__ = \"{}\";", s.base())
        );
    }

    #[test]
    fn sirve_un_video_con_su_rango_y_origen() {
        let (s, ultima) = servidor();
        let r = get(
            &s,
            &format!("/{}/video/42", clave(&s)),
            "Range: bytes=0-\r\nOrigin: tauri://localhost\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 206 Partial Content\r\n"), "{r}");
        assert!(r.contains("content-type: video/mp4\r\n"), "{r}");
        assert!(r.contains("content-length: 5\r\n"), "{r}");
        assert!(
            r.contains("access-control-allow-origin: tauri://localhost\r\n"),
            "{r}"
        );
        assert!(r.ends_with("\r\n\r\nvideo"), "{r}");
        assert_eq!(
            ultima.lock().unwrap().clone(),
            Some(Peticion {
                kind: Kind::Video,
                id: 42,
                range: Some("bytes=0-".into()),
                origin: Some("tauri://localhost".into()),
            })
        );

        let r = get(&s, &format!("/{}/movimiento/7", clave(&s)), "");
        assert!(r.starts_with("HTTP/1.1 206"), "{r}");
        assert_eq!(ultima.lock().unwrap().as_ref().unwrap().kind, Kind::Motion);
    }

    #[test]
    fn un_origen_ajeno_no_puede_leer_el_video() {
        let (s, _) = servidor();
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Origin: https://ejemplo.com\r\n",
        );
        assert!(!r.contains("access-control-allow-origin"), "{r}");
    }

    #[test]
    fn sin_la_clave_no_hay_nada() {
        let (s, ultima) = servidor();
        let mut mala = clave(&s);
        mala.replace_range(0..1, if mala.starts_with('0') { "1" } else { "0" });
        for ruta in [
            "/video/1".to_owned(),
            format!("/{mala}/video/1"),
            format!("/{}0/video/1", clave(&s)),
            "/".to_owned(),
            format!("/{}", clave(&s)),
            format!("/{}/", clave(&s)),
        ] {
            let r = get(&s, &ruta, "");
            assert!(r.starts_with("HTTP/1.1 404"), "{ruta}: {r}");
        }
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn solo_sirve_videos_y_clips_por_id() {
        let (s, ultima) = servidor();
        let k = clave(&s);
        for ruta in [
            format!("/{k}/foto/1"),
            format!("/{k}/miniatura/1"),
            format!("/{k}/original/1"),
            format!("/{k}/video/"),
            format!("/{k}/video/-1"),
            format!("/{k}/video/1/2"),
            format!("/{k}/video/../../etc/passwd"),
            format!("/{k}/video%2F1"),
            format!("/{k}/video/1?x=1"),
            format!("/{k}/Originales/a.mp4"),
        ] {
            let r = get(&s, &ruta, "");
            assert!(r.starts_with("HTTP/1.1 404"), "{ruta}: {r}");
        }
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn rechaza_otro_host() {
        let (s, ultima) = servidor();
        let ruta = format!("/{}/video/1", clave(&s));
        let puerto = host(&s).split(':').nth(1).unwrap().to_owned();
        for h in [
            format!("localhost:{puerto}"),
            format!("atacante.example:{puerto}"),
            "127.0.0.1".to_owned(),
            format!("127.0.0.1:{puerto}.evil"),
        ] {
            let r = enviar(&s, &format!("GET {ruta} HTTP/1.1\r\nHost: {h}\r\n\r\n"));
            assert!(r.starts_with("HTTP/1.1 421"), "{h}: {r}");
        }
        // Sin Host, o con dos.
        let r = enviar(&s, &format!("GET {ruta} HTTP/1.1\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 421"), "{r}");
        let r = enviar(
            &s,
            &format!(
                "GET {ruta} HTTP/1.1\r\nHost: {0}\r\nHost: {0}\r\n\r\n",
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 400"), "{r}");
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn solo_lectura() {
        let (s, ultima) = servidor();
        let ruta = format!("/{}/video/1", clave(&s));
        for metodo in ["POST", "PUT", "DELETE", "PATCH"] {
            let r = enviar(
                &s,
                &format!("{metodo} {ruta} HTTP/1.1\r\nHost: {}\r\n\r\n", host(&s)),
            );
            assert!(r.starts_with("HTTP/1.1 405"), "{metodo}: {r}");
            assert!(r.contains("allow: GET, HEAD, OPTIONS\r\n"), "{r}");
        }
        // Un GET con cuerpo tampoco.
        let r = enviar(
            &s,
            &format!(
                "GET {ruta} HTTP/1.1\r\nHost: {}\r\nContent-Length: 3\r\n\r\nabc",
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 400"), "{r}");
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn head_da_las_cabeceras_sin_el_video() {
        let (s, _) = servidor();
        let r = enviar(
            &s,
            &format!(
                "HEAD /{}/video/1 HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                clave(&s),
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 206"), "{r}");
        assert!(r.contains("content-length: 5\r\n"), "{r}");
        assert!(r.ends_with("\r\n\r\n"), "{r}");
    }

    #[test]
    fn options_contesta_al_origen_de_la_app() {
        let (s, ultima) = servidor();
        let r = enviar(
            &s,
            &format!(
                "OPTIONS /{}/video/1 HTTP/1.1\r\nHost: {}\r\nOrigin: tauri://localhost\r\nConnection: close\r\n\r\n",
                clave(&s),
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 204"), "{r}");
        assert!(
            r.contains("access-control-allow-origin: tauri://localhost\r\n"),
            "{r}"
        );
        assert!(r.contains("access-control-allow-headers: range\r\n"), "{r}");
        // No se pide ningún vídeo de verdad.
        assert!(ultima.lock().unwrap().is_none());
        let r = enviar(
            &s,
            &format!(
                "OPTIONS /{}/video/1 HTTP/1.1\r\nHost: {}\r\nOrigin: https://ejemplo.com\r\nConnection: close\r\n\r\n",
                clave(&s),
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 204"), "{r}");
        assert!(!r.contains("access-control-allow-origin"), "{r}");
    }

    #[test]
    fn varias_peticiones_por_la_misma_conexion() {
        let (s, _) = servidor();
        let ruta = format!("/{}/video/1", clave(&s));
        let h = host(&s);
        let r = enviar(
            &s,
            &format!(
                "GET {ruta} HTTP/1.1\r\nHost: {h}\r\n\r\nGET {ruta} HTTP/1.1\r\nHost: {h}\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(r.matches("HTTP/1.1 206").count(), 2, "{r}");
        assert!(r.contains("connection: keep-alive\r\n"), "{r}");
        assert!(r.contains("connection: close\r\n"), "{r}");
    }

    #[test]
    fn corta_una_cabecera_demasiado_grande() {
        let (s, ultima) = servidor();
        let relleno = "a".repeat(MAX_CABECERA);
        let r = enviar(
            &s,
            &format!(
                "GET /{}/video/1 HTTP/1.1\r\nHost: {}\r\nX: {relleno}\r\n\r\n",
                clave(&s),
                host(&s)
            ),
        );
        assert!(r.starts_with("HTTP/1.1 431"), "{r}");
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn peticiones_mal_formadas() {
        let (s, _) = servidor();
        let k = clave(&s);
        let h = host(&s);
        for (peticion, codigo) in [
            (format!("GET /{k}/video/1\r\nHost: {h}\r\n\r\n"), "400"),
            (
                format!("GET /{k}/video/1 HTTP/2.0\r\nHost: {h}\r\n\r\n"),
                "505",
            ),
            (
                format!("GET /{k}/video/1 HTTP/1.1\r\nHost {h}\r\n\r\n"),
                "400",
            ),
        ] {
            let r = enviar(&s, &peticion);
            assert!(
                r.starts_with(&format!("HTTP/1.1 {codigo}")),
                "{peticion}: {r}"
            );
        }
    }

    /// Un servidor que sirve el archivo `path` como el vídeo de cualquier id,
    /// igual que la app.
    fn servidor_de_archivo(path: std::path::PathBuf) -> Servidor {
        let atender: Arc<Atender> =
            Arc::new(move |p: &Peticion| match media::video_window(&path) {
                Ok(w) => {
                    let (respuesta, flujo) = media::stream_window(w, p.range.as_deref());
                    Salida { respuesta, flujo }
                }
                Err(code) => media::status(code).into(),
            });
        Servidor::iniciar(atender, None).unwrap()
    }

    /// Un vídeo de más de un trozo de `mnemos://`, en letras para poder leer
    /// la respuesta como texto.
    fn video_grande() -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("VID_0001.mp4");
        let len = media::VIDEO_CHUNK as usize + 300_000;
        let data: Vec<u8> = (0..len).map(|i| b'a' + (i % 26) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        (dir, path, data)
    }

    fn cuerpo(r: &str) -> &[u8] {
        r.split_once("\r\n\r\n").unwrap().1.as_bytes()
    }

    /// De punta a punta con un vídeo de verdad en el disco: un rango cerrado
    /// llega tal cual.
    #[test]
    fn sirve_un_rango_cerrado_del_archivo() {
        let (_dir, path, data) = video_grande();
        let s = servidor_de_archivo(path);
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Range: bytes=1000-1999\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 206"), "{}", &r[..200]);
        let total = data.len();
        assert!(r.contains(&format!("content-range: bytes 1000-1999/{total}\r\n")));
        assert!(r.contains("content-length: 1000\r\n"));
        assert!(r.contains("accept-ranges: bytes\r\n"));
        assert_eq!(cuerpo(&r), &data[1000..2000]);
    }

    /// GStreamer pide el vídeo sin `Range` y espera recibirlo entero. Con el
    /// tope de 4 MiB de `mnemos://` se quedaba en el primer segundo.
    #[test]
    fn sin_range_envia_el_video_entero() {
        let (_dir, path, data) = video_grande();
        let s = servidor_de_archivo(path);
        let r = get(&s, &format!("/{}/video/1", clave(&s)), "");
        assert!(r.starts_with("HTTP/1.1 200 OK\r\n"), "{}", &r[..200]);
        assert!(r.contains(&format!("content-length: {}\r\n", data.len())));
        assert!(!r.contains("content-range"));
        assert_eq!(cuerpo(&r), &data[..]);
    }

    /// Al saltar en la barra, `bytes=N-` envía desde N hasta el final.
    #[test]
    fn un_rango_abierto_llega_hasta_el_final() {
        let (_dir, path, data) = video_grande();
        let s = servidor_de_archivo(path);
        let total = data.len();
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Range: bytes=100-\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 206"), "{}", &r[..200]);
        assert!(r.contains(&format!(
            "content-range: bytes 100-{}/{total}\r\n",
            total - 1
        )));
        assert!(r.contains(&format!("content-length: {}\r\n", total - 100)));
        assert_eq!(cuerpo(&r), &data[100..]);
        // Los últimos bytes y un rango imposible.
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Range: bytes=-10\r\n",
        );
        assert_eq!(cuerpo(&r), &data[total - 10..]);
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            &format!("Range: bytes={total}-\r\n"),
        );
        assert!(r.starts_with("HTTP/1.1 416"), "{r}");
        assert!(r.contains(&format!("content-range: bytes */{total}\r\n")));
    }

    /// El motor web corta la conexión a mitad cuando salta o cambia de vídeo.
    /// El servidor sigue atendiendo.
    #[test]
    fn un_corte_a_mitad_no_rompe_el_servidor() {
        let (_dir, path, data) = video_grande();
        let s = servidor_de_archivo(path);
        for _ in 0..5 {
            let mut c = TcpStream::connect(host(&s)).unwrap();
            c.write_all(
                format!(
                    "GET /{}/video/1 HTTP/1.1\r\nHost: {}\r\n\r\n",
                    clave(&s),
                    host(&s)
                )
                .as_bytes(),
            )
            .unwrap();
            let mut poco = [0u8; 1024];
            c.read_exact(&mut poco).unwrap();
            drop(c);
        }
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Range: bytes=0-9\r\n",
        );
        assert_eq!(cuerpo(&r), &data[..10]);
    }

    /// Un fallo inesperado al atender una petición cierra esa conexión, pero
    /// no se queda contada como abierta: después de más fallos que
    /// `MAX_CONEXIONES`, el servidor sigue atendiendo.
    #[test]
    fn un_panico_al_atender_no_agota_las_conexiones() {
        let atender: Arc<Atender> = Arc::new(|p: &Peticion| {
            assert_ne!(p.id, 666, "fallo provocado");
            Response::builder()
                .status(StatusCode::OK)
                .body(b"video".to_vec())
                .unwrap()
                .into()
        });
        let s = Servidor::iniciar(atender, None).unwrap();
        for _ in 0..MAX_CONEXIONES + 6 {
            let r = get(&s, &format!("/{}/video/666", clave(&s)), "");
            assert!(r.is_empty(), "{r}");
        }
        let r = get(&s, &format!("/{}/video/1", clave(&s)), "");
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    }

    #[test]
    fn la_cuenta_de_conexiones_baja_al_soltarlas() {
        let config = Arc::new(Config {
            host: String::new(),
            clave: String::new(),
            atender: Arc::new(|_: &Peticion| media::status(StatusCode::OK).into()),
            dev_origin: None,
            abiertas: AtomicUsize::new(0),
        });
        let abiertas: Vec<_> = (0..MAX_CONEXIONES)
            .map(|_| Abierta::contar(&config).unwrap())
            .collect();
        assert!(Abierta::contar(&config).is_none());
        assert_eq!(config.abiertas.load(Ordering::SeqCst), MAX_CONEXIONES);
        drop(abiertas);
        assert_eq!(config.abiertas.load(Ordering::SeqCst), 0);
        // También si el hilo que la tiene entra en pánico.
        let abierta = Abierta::contar(&config).unwrap();
        let _ = std::thread::spawn(move || {
            let _abierta = abierta;
            panic!("fallo provocado");
        })
        .join();
        assert_eq!(config.abiertas.load(Ordering::SeqCst), 0);
    }

    /// Un cliente que no pide nada no ocupa la conexión para siempre.
    #[test]
    fn cierra_una_conexion_que_no_pide_nada() {
        let (s, _) = servidor();
        let mut c = TcpStream::connect(host(&s)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let inicio = Instant::now();
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        assert!(out.is_empty());
        assert!(inicio.elapsed() < ESPERA_ENTRE_PETICIONES * 3);
    }

    /// Una cabecera que llega byte a byte, sin acabar nunca, se corta al
    /// pasar el plazo aunque cada byte llegue a tiempo.
    #[test]
    fn corta_una_cabecera_que_no_acaba() {
        let (s, ultima) = servidor();
        let mut c = TcpStream::connect(host(&s)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut goteo = c.try_clone().unwrap();
        let k = clave(&s);
        std::thread::spawn(move || {
            let _ = goteo.write_all(format!("GET /{k}/video/1 HTTP/1.1\r\nX: ").as_bytes());
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(100));
                if goteo.write_all(b"a").is_err() {
                    break;
                }
            }
        });
        let inicio = Instant::now();
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        assert!(out.is_empty());
        assert!(
            inicio.elapsed() < PLAZO_CABECERA * 3,
            "{:?}",
            inicio.elapsed()
        );
        assert!(ultima.lock().unwrap().is_none());
    }

    #[test]
    fn tolera_pocas_lineas_vacias_antes_de_la_peticion() {
        let (s, _) = servidor();
        let peticion = format!(
            "GET /{}/video/1 HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            clave(&s),
            host(&s)
        );
        let r = enviar(&s, &format!("\r\n\r\n{peticion}"));
        assert!(r.starts_with("HTTP/1.1 206"), "{r}");
        let r = enviar(&s, &format!("\r\n\r\n\r\n{peticion}"));
        assert!(r.starts_with("HTTP/1.1 400"), "{r}");
    }

    #[test]
    fn un_rango_al_reves_no_envia_el_video_entero() {
        let (_dir, path, data) = video_grande();
        let s = servidor_de_archivo(path);
        let total = data.len();
        let r = get(
            &s,
            &format!("/{}/video/1", clave(&s)),
            "Range: bytes=5-3\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 416"), "{r}");
        assert!(r.contains(&format!("content-range: bytes */{total}\r\n")));
        assert!(r.contains("content-length: 0\r\n"));
    }

    /// Un vídeo mayor que lo que cabe en los búferes del sistema, para que
    /// el servidor tenga que esperar de verdad a que el cliente lea.
    fn video_enorme() -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("VID_0002.mp4");
        let data: Vec<u8> = (0..48 << 20)
            .map(|i: usize| b'a' + (i % 26) as u8)
            .collect();
        std::fs::write(&path, &data).unwrap();
        (dir, path, data)
    }

    /// Pide `range` (o nada), lee un poco, se para más de `ESPERA_ESCRITURA`
    /// y luego lee el resto: tiene que llegar todo.
    fn pausa_y_sigue(range: &str, desde: usize) {
        let (_dir, path, data) = video_enorme();
        let s = servidor_de_archivo(path);
        let mut c = TcpStream::connect(host(&s)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        c.write_all(
            format!(
                "GET /{}/video/1 HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{range}\r\n",
                clave(&s),
                host(&s)
            )
            .as_bytes(),
        )
        .unwrap();
        let mut leido = vec![0u8; 1 << 20];
        c.read_exact(&mut leido).unwrap();
        // En pausa: el servidor se queda sin poder escribir varias veces
        // seguidas, pero menos que `PAUSA_MAXIMA`.
        std::thread::sleep(ESPERA_ESCRITURA * 5);
        c.read_to_end(&mut leido).unwrap();
        let cabecera = leido.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(leido.len() - cabecera, data.len() - desde);
        assert!(leido[cabecera..] == data[desde..]);
    }

    /// Con 200 y el vídeo entero (GStreamer sin `Range`), una pausa larga no
    /// corta la conexión: antes se cortaba a los 60 s y el vídeo se quedaba
    /// parado donde se acababan los datos.
    #[test]
    fn una_pausa_larga_no_corta_el_video_entero() {
        pausa_y_sigue("", 0);
    }

    /// Lo mismo tras saltar en la barra (`bytes=N-`).
    #[test]
    fn una_pausa_larga_no_corta_un_rango_abierto() {
        pausa_y_sigue("Range: bytes=1000-\r\n", 1000);
    }

    /// Una conexión con el servidor esperando y otra punta conectada.
    fn par_en_espera() -> (TcpStream, TcpStream) {
        let escucha = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let cliente = TcpStream::connect(escucha.local_addr().unwrap()).unwrap();
        let (servidor, _) = escucha.accept().unwrap();
        servidor.set_write_timeout(espera_escritura()).unwrap();
        (servidor, cliente)
    }

    /// Si el cliente se va mientras está en pausa, la escritura falla en
    /// cuanto lo nota y la conexión se libera.
    #[test]
    fn un_cliente_que_se_va_en_pausa_libera_la_conexion() {
        let (servidor, cliente) = par_en_espera();
        let hilo = std::thread::spawn(move || {
            let inicio = Instant::now();
            // Por trozos, como `io::copy`: en Windows un solo `send` enorme
            // se acepta entero aunque nadie lea.
            let mut escritor = Paciente::new(&servidor);
            let trozo = [b'x'; 64 << 10];
            let r = loop {
                if let Err(err) = escritor.write_all(&trozo) {
                    break Err::<(), _>(err);
                }
                if inicio.elapsed() > PAUSA_MAXIMA * 5 {
                    break Ok(());
                }
            };
            (r, inicio.elapsed())
        });
        std::thread::sleep(ESPERA_ESCRITURA * 2);
        drop(cliente);
        let (r, tardado) = hilo.join().unwrap();
        assert!(r.is_err());
        assert!(tardado < PAUSA_MAXIMA, "{tardado:?}");
    }

    /// Un cliente que sigue conectado pero no lee nunca no retiene la conexión
    /// más de `PAUSA_MAXIMA`. En Windows no hay tope (ver `espera_escritura`).
    #[cfg(not(windows))]
    #[test]
    fn una_pausa_eterna_acaba_cortandose() {
        let (servidor, _cliente) = par_en_espera();
        let inicio = Instant::now();
        let r = Paciente::new(&servidor).write_all(&vec![b'x'; 64 << 20]);
        assert!(r.is_err());
        assert!(inicio.elapsed() >= PAUSA_MAXIMA, "{:?}", inicio.elapsed());
        assert!(
            inicio.elapsed() < PAUSA_MAXIMA * 3,
            "{:?}",
            inicio.elapsed()
        );
    }

    #[test]
    fn sigue_abierta_distingue_un_cierre() {
        let (servidor, mut cliente) = par_en_espera();
        assert!(sigue_abierta(&servidor));
        cliente.write_all(b"GET").unwrap();
        assert!(sigue_abierta(&servidor));
        // Mirar no consume nada ni deja la conexión sin bloqueo.
        let mut leido = [0u8; 3];
        (&servidor).read_exact(&mut leido).unwrap();
        assert_eq!(&leido, b"GET");
        drop(cliente);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!sigue_abierta(&servidor));
    }

    #[test]
    fn compara_la_clave_entera() {
        assert!(misma_clave("abc", "abc"));
        assert!(!misma_clave("abd", "abc"));
        assert!(!misma_clave("ab", "abc"));
        assert!(!misma_clave("", "abc"));
    }
}
