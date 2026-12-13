//! Registro de tiempos (spec 030). Con `MNEMOS_REGISTRO_TIEMPOS` en el
//! entorno, la app escribe en la salida de errores cuánto tarda en abrir la
//! biblioteca, en servir y pintar la primera cuadrícula, en enseñar nítida una
//! foto del visor y en generar las miniaturas de la cola. Sin la variable no
//! escribe nada ni arranca ningún hilo. Nunca escribe en un archivo ni manda
//! nada fuera del equipo; las rutas que escribe son relativas a la biblioteca.

use std::borrow::Cow;
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use mnemos_core::ThumbnailQueue;
use mnemos_core::thumbnails::ThumbnailEvent;
use serde::Deserialize;
use tauri::State;

use crate::{OpenLibrary, lock, with_library};

/// Variable de entorno que activa el registro.
const VARIABLE: &str = "MNEMOS_REGISTRO_TIEMPOS";

/// Cada cuánto se mira la cola de miniaturas.
const CADA: Duration = Duration::from_secs(1);
const MINUTO: Duration = Duration::from_secs(60);

/// Si el registro está activo. Se lee el entorno una sola vez.
pub fn activo() -> bool {
    static ACTIVO: OnceLock<bool> = OnceLock::new();
    *ACTIVO.get_or_init(|| activado(std::env::var_os(VARIABLE)))
}

/// Como `MNEMOS_REGISTRO_VIDEO`: basta con que la variable exista.
fn activado(valor: Option<OsString>) -> bool {
    valor.is_some()
}

static ARRANQUE: OnceLock<Instant> = OnceLock::new();

/// Apunta el arranque del proceso. Va lo primero en `run()`.
pub fn marcar_arranque() {
    if activo() {
        ARRANQUE.get_or_init(Instant::now);
    }
}

/// Empieza a medir algo, solo si el registro está activo.
pub fn empezar() -> Option<Instant> {
    activo().then(Instant::now)
}

fn escribir(texto: &str) {
    let desde = ARRANQUE.get().map(Instant::elapsed).unwrap_or_default();
    eprintln!("{}", linea(desde, texto));
}

fn linea(desde_arranque: Duration, texto: &str) -> String {
    format!("MNEMOS tiempos {:>7} ms · {texto}", ms(desde_arranque))
}

fn ms(duracion: Duration) -> u128 {
    duracion.as_millis()
}

/// La última apertura de una biblioteca y qué primeras marcas ya se han escrito.
struct Apertura {
    cuando: Instant,
    pagina: bool,
    cuadricula: bool,
}

static APERTURA: Mutex<Option<Apertura>> = Mutex::new(None);

/// Si es la primera marca de este tipo desde la última apertura, la apunta y
/// devuelve el tiempo desde la apertura.
fn primera_desde_apertura(marca: impl FnOnce(&mut Apertura) -> &mut bool) -> Option<Duration> {
    let mut apertura = lock(&APERTURA);
    let apertura = apertura.as_mut()?;
    let cuando = apertura.cuando;
    let escrita = marca(apertura);
    if *escrita {
        return None;
    }
    *escrita = true;
    Some(cuando.elapsed())
}

/// La biblioteca ya está abierta y su cola de miniaturas en marcha.
pub fn biblioteca_abierta(reloj: Option<Instant>) {
    let Some(inicio) = reloj else { return };
    *lock(&APERTURA) = Some(Apertura {
        cuando: Instant::now(),
        pagina: false,
        cuadricula: false,
    });
    escribir(&format!(
        "biblioteca abierta (abrirla: {} ms)",
        ms(inicio.elapsed())
    ));
}

/// Se ha servido una página de la cuadrícula; solo se escribe la primera.
pub fn pagina_servida(reloj: Option<Instant>, fotos: usize) {
    let Some(inicio) = reloj else { return };
    let tarda = inicio.elapsed();
    if let Some(desde) = primera_desde_apertura(|a| &mut a.pagina) {
        escribir(&texto_pagina(fotos, tarda, desde));
    }
}

fn texto_pagina(fotos: usize, tarda: Duration, desde_apertura: Duration) -> String {
    format!(
        "primera página de la cuadrícula: {fotos} fotos en {} ms ({} ms desde la apertura)",
        ms(tarda),
        ms(desde_apertura)
    )
}

fn texto_cuadricula(miniaturas: u32, desde_apertura: Duration) -> String {
    format!(
        "primera cuadrícula con miniaturas pintadas: {miniaturas} miniaturas ({} ms desde la apertura)",
        ms(desde_apertura)
    )
}

/// `ruta` es la relativa a la biblioteca, tal y como está en la base.
fn texto_visor(ruta: &str, ms_visor: u64) -> String {
    let tipo = if mnemos_imaging::is_raw(Path::new(ruta)) {
        " (RAW)"
    } else {
        ""
    };
    format!("visor: {}{tipo} nítida en {ms_visor} ms", mostrar(ruta))
}

/// `s` con los caracteres de control y los de dirección del texto (bidi)
/// escapados de forma visible (`\u{1b}`, `\u{202e}`), para que un nombre de
/// archivo no pueda mover el cursor, borrar la pantalla ni darle la vuelta a
/// lo que se lee en la terminal. Como `mostrar` de `mnemos-cli` (S-10), más
/// los bidi. Las tildes y los emoji salen tal cual.
fn mostrar(s: &str) -> Cow<'_, str> {
    let peligroso = |c: char| c.is_control() || es_bidi(c);
    if !s.contains(peligroso) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if peligroso(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// Marcas e incrustaciones de dirección: LRE…RLO, LRI…PDI, LRM, RLM y ALM.
fn es_bidi(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}')
}

/// Lo que mide la interfaz.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Marca {
    /// Todas las celdas de la primera pantalla tienen su miniatura pintada.
    Cuadricula { miniaturas: u32 },
    /// La foto `id` se ve nítida en el visor `ms` después de enseñarla.
    Visor { id: i64, ms: u64 },
}

/// Si el registro está activo. La interfaz lo pregunta una vez y, si no lo
/// está, no vuelve a llamar a `anotar_tiempo`.
#[tauri::command]
pub fn registro_tiempos() -> bool {
    activo()
}

/// Escribe una marca de la interfaz. La hora la pone el núcleo, para que
/// todo se mida desde el mismo arranque.
#[tauri::command]
pub fn anotar_tiempo(marca: Marca, estado: State<'_, OpenLibrary>) -> Result<(), String> {
    if !activo() {
        return Ok(());
    }
    match marca {
        Marca::Cuadricula { miniaturas } => {
            if let Some(desde) = primera_desde_apertura(|a| &mut a.cuadricula) {
                escribir(&texto_cuadricula(miniaturas, desde));
            }
        }
        Marca::Visor { id, ms } => {
            if let Some(media) = with_library(&estado, |lib| lib.photo_media(id))? {
                escribir(&texto_visor(media.rel_path.as_str(), ms));
            }
        }
    }
    Ok(())
}

/// Miniaturas terminadas por la cola desde que arrancó.
#[derive(Debug, Default)]
pub struct Recuento {
    hechas: AtomicUsize,
    fallidas: AtomicUsize,
}

impl Recuento {
    /// Un recuento nuevo, solo si el registro está activo.
    pub fn nuevo() -> Option<Self> {
        activo().then(Self::default)
    }

    /// Cuenta un evento de la cola. Se llama desde sus hilos.
    pub fn contar(&self, evento: &ThumbnailEvent) {
        match evento {
            ThumbnailEvent::Ready { .. } => self.hechas.fetch_add(1, Ordering::Relaxed),
            ThumbnailEvent::Failed { .. } => self.fallidas.fetch_add(1, Ordering::Relaxed),
            ThumbnailEvent::Stopped { .. } => return,
        };
    }
}

/// La relectura única del EXIF de las fotos ya indexadas (decisión 010),
/// medida desde `inicio`. Escribe su línea solo si `fotos` dice cuántas se
/// han releído: si ya estaba hecha o ha fallado, no escribe nada. Devuelve
/// `reloj` corrido lo que ha tardado, para que «buscarlas» no la cuente.
pub fn relectura_exif(
    reloj: Option<Instant>,
    inicio: Option<Instant>,
    fotos: Option<u64>,
) -> Option<Instant> {
    let (Some(reloj), Some(inicio)) = (reloj, inicio) else {
        return reloj;
    };
    let tarda = inicio.elapsed();
    if let Some(fotos) = fotos {
        escribir(&texto_relectura(fotos, tarda));
    }
    Some(reloj + tarda)
}

fn texto_relectura(fotos: u64, tarda: Duration) -> String {
    format!("relectura del EXIF: {fotos} fotos en {} ms", ms(tarda))
}

/// Las miniaturas que faltaban al abrir, ya en la cola.
pub fn por_hacer(reloj: Option<Instant>, cuantas: usize) {
    if let Some(inicio) = reloj {
        escribir(&format!(
            "miniaturas: {cuantas} por hacer (buscarlas: {} ms)",
            ms(inicio.elapsed())
        ));
    }
}

/// Mira la cola cada segundo y escribe cuántas miniaturas se hacen por
/// minuto y cuándo se vacía. Vuelve cuando se suelta la cola (al abrir otra
/// biblioteca). Solo se llama con el registro activo.
pub fn vigilar_cola(recuento: &Recuento, cola: &Weak<ThumbnailQueue>) {
    let mut vigilancia = Vigilancia::new(Instant::now());
    loop {
        // Primero lo que queda: la cola descuenta un trabajo después de
        // avisar de su evento, así que el recuento leído después ya lo tiene.
        let Some(sin_terminar) = cola.upgrade().map(|cola| cola.unfinished()) else {
            return;
        };
        let hechas = recuento.hechas.load(Ordering::Relaxed);
        let fallidas = recuento.fallidas.load(Ordering::Relaxed);
        for texto in vigilancia.paso(Instant::now(), hechas, fallidas, sin_terminar) {
            escribir(&texto);
        }
        std::thread::sleep(CADA);
    }
}

/// Lo que se recuerda entre una mirada a la cola y la siguiente. Un tramo
/// empieza cuando hay trabajo y acaba cuando la cola se vacía.
struct Vigilancia {
    /// Terminadas al empezar el tramo.
    base: usize,
    /// Cuándo empezó el tramo, si hay uno en marcha.
    desde: Option<Instant>,
    /// Cuándo empezó el minuto y cuántas había terminadas entonces.
    minuto: Instant,
    al_empezar_minuto: usize,
}

impl Vigilancia {
    fn new(ahora: Instant) -> Self {
        Self {
            base: 0,
            desde: None,
            minuto: ahora,
            al_empezar_minuto: 0,
        }
    }

    fn paso(
        &mut self,
        ahora: Instant,
        hechas: usize,
        fallidas: usize,
        sin_terminar: usize,
    ) -> Vec<String> {
        let total = hechas + fallidas;
        let mut textos = Vec::new();
        match self.desde {
            None => {
                if sin_terminar > 0 || total > self.base {
                    self.desde = Some(ahora);
                    self.minuto = ahora;
                    self.al_empezar_minuto = self.base;
                }
            }
            Some(desde) => {
                if ahora.duration_since(self.minuto) >= MINUTO {
                    textos.push(format!(
                        "miniaturas: {} en el último minuto ({hechas} hechas, {fallidas} fallidas, {sin_terminar} por hacer)",
                        total - self.al_empezar_minuto
                    ));
                    self.minuto = ahora;
                    self.al_empezar_minuto = total;
                }
                // Nada en cola ni en curso: los hilos han terminado.
                if sin_terminar == 0 && total > self.base {
                    textos.push(texto_cola_vacia(
                        total - self.base,
                        ahora.duration_since(desde),
                    ));
                    self.base = total;
                    self.desde = None;
                }
            }
        }
        textos
    }
}

fn texto_cola_vacia(cuantas: usize, tarda: Duration) -> String {
    format!(
        "miniaturas: cola vacía, {cuantas} en {} s ({} por minuto)",
        tarda.as_secs(),
        por_minuto(cuantas, tarda)
    )
}

fn por_minuto(cuantas: usize, tarda: Duration) -> u128 {
    cuantas as u128 * 60_000 / ms(tarda).max(1)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_activa_si_la_variable_existe() {
        assert!(!activado(None));
        assert!(activado(Some(OsString::from("1"))));
        assert!(activado(Some(OsString::new())));
    }

    #[test]
    fn sin_registro_no_se_cuenta_ni_se_mide() {
        // Solo tiene sentido si las pruebas corren sin la variable.
        if std::env::var_os(VARIABLE).is_some() {
            return;
        }
        assert!(!activo());
        assert!(empezar().is_none());
        assert!(Recuento::nuevo().is_none());
    }

    #[test]
    fn la_linea_lleva_los_milisegundos_desde_el_arranque() {
        assert_eq!(
            linea(Duration::from_millis(1234), "biblioteca abierta"),
            "MNEMOS tiempos    1234 ms · biblioteca abierta"
        );
        assert_eq!(
            linea(Duration::from_micros(1_530_000_900), "x"),
            "MNEMOS tiempos 1530000 ms · x"
        );
    }

    #[test]
    fn primera_pagina_y_cuadricula() {
        assert_eq!(
            texto_pagina(500, Duration::from_millis(9), Duration::from_millis(43)),
            "primera página de la cuadrícula: 500 fotos en 9 ms (43 ms desde la apertura)"
        );
        assert_eq!(
            texto_cuadricula(24, Duration::from_millis(568)),
            "primera cuadrícula con miniaturas pintadas: 24 miniaturas (568 ms desde la apertura)"
        );
    }

    #[test]
    fn la_relectura_del_exif_va_aparte_de_buscar_las_miniaturas() {
        assert_eq!(
            texto_relectura(10_000, Duration::from_millis(95)),
            "relectura del EXIF: 10000 fotos en 95 ms"
        );
        // Sin el registro activo no hay reloj que correr.
        assert_eq!(relectura_exif(None, None, Some(3)), None);
        // El reloj de «buscarlas» avanza lo que tardó la relectura, la
        // escriba o no (ya hecha o fallida).
        let reloj = Instant::now();
        let tarda = Duration::from_millis(50);
        let Some(inicio) = Instant::now().checked_sub(tarda) else {
            return;
        };
        let corrido = relectura_exif(Some(reloj), Some(inicio), None).unwrap();
        assert!(corrido >= reloj + tarda);
    }

    #[test]
    fn el_visor_dice_la_ruta_relativa_y_si_es_raw() {
        assert_eq!(
            texto_visor("Originales/2024/07/IMG_0001.CR2", 850),
            "visor: Originales/2024/07/IMG_0001.CR2 (RAW) nítida en 850 ms"
        );
        assert_eq!(
            texto_visor("Originales/2024/07/IMG_0002.jpg", 120),
            "visor: Originales/2024/07/IMG_0002.jpg nítida en 120 ms"
        );
    }

    #[test]
    fn el_visor_escapa_los_caracteres_que_mueven_la_terminal() {
        assert_eq!(
            texto_visor("Originales/borra\x1b[2J.jpg", 5),
            "visor: Originales/borra\\u{1b}[2J.jpg nítida en 5 ms"
        );
        // U+202E daría la vuelta al texto: «gpj.exe» se leería «exe.jpg».
        assert_eq!(
            texto_visor("Originales/foto\u{202e}gpj.exe", 5),
            "visor: Originales/foto\\u{202e}gpj.exe nítida en 5 ms"
        );
        assert_eq!(
            mostrar("a\nb\u{2066}c\u{200f}\u{61c}"),
            "a\\u{a}b\\u{2066}c\\u{200f}\\u{61c}"
        );
        for s in ["Año nuevo 🎉.jpg", "家族 👨‍👩‍👧.png", ""] {
            assert!(matches!(mostrar(s), Cow::Borrowed(b) if b == s), "{s}");
        }
    }

    #[test]
    fn la_cola_vacia_da_la_media_por_minuto() {
        assert_eq!(
            texto_cola_vacia(3012, Duration::from_secs(1529)),
            "miniaturas: cola vacía, 3012 en 1529 s (118 por minuto)"
        );
        assert_eq!(por_minuto(1, Duration::ZERO), 60_000);
        assert_eq!(por_minuto(0, Duration::from_secs(5)), 0);
    }

    #[test]
    fn el_recuento_separa_hechas_y_fallidas() {
        let recuento = Recuento::default();
        recuento.contar(&ThumbnailEvent::Ready {
            photo_ids: vec![1, 2],
        });
        recuento.contar(&ThumbnailEvent::Failed {
            photo_ids: vec![3],
            message: "dañada".into(),
        });
        recuento.contar(&ThumbnailEvent::Stopped {
            message: "sin disco".into(),
        });
        assert_eq!(recuento.hechas.load(Ordering::Relaxed), 1);
        assert_eq!(recuento.fallidas.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn la_vigilancia_escribe_cada_minuto_y_al_vaciarse() {
        let t0 = Instant::now();
        let s = |n| t0 + Duration::from_secs(n);
        let mut v = Vigilancia::new(t0);
        // Sin trabajo no escribe nada.
        assert!(v.paso(t0, 0, 0, 0).is_empty());
        // Llegan 200 trabajos: empieza el tramo.
        assert!(v.paso(s(1), 0, 0, 200).is_empty());
        assert!(v.paso(s(30), 50, 0, 150).is_empty());
        assert_eq!(
            v.paso(s(61), 99, 1, 100),
            ["miniaturas: 100 en el último minuto (99 hechas, 1 fallidas, 100 por hacer)"]
        );
        // Ya no queda nada en cola, pero una sigue en curso: no está vacía.
        assert!(v.paso(s(109), 198, 1, 1).is_empty());
        assert_eq!(
            v.paso(s(110), 199, 1, 0),
            ["miniaturas: cola vacía, 200 en 109 s (110 por minuto)"]
        );
        // Ya no se repite.
        assert!(v.paso(s(111), 199, 1, 0).is_empty());
        // Una edición encola otra más tarde: tramo nuevo, contado desde ahí.
        assert!(v.paso(s(500), 199, 1, 1).is_empty());
        assert_eq!(
            v.paso(s(502), 200, 1, 0),
            ["miniaturas: cola vacía, 1 en 2 s (30 por minuto)"]
        );
    }
}
