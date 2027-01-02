//! Arranque de la AppImage: entorno que GTK y GStreamer necesitan.
//!
//! **GSettings.** La GTK que va dentro de la AppImage aborta al arrancar en
//! Sway, Hyprland y parecidos cuando el tema de cursor de GSettings está vacío.
//! Allí GSettings no guarda ajustes que MNEMOS necesite, así que la app se
//! vuelve a ejecutar a sí misma con `GSETTINGS_BACKEND=memory` antes de que GTK
//! arranque. En GNOME, KDE y demás escritorios que sí usan GSettings no se toca
//! nada, y si el usuario ya ha fijado la variable, se respeta.
//!
//! **Registro de GStreamer.** La AppImage lleva su GStreamer (spec 019). Su
//! arranque fija `GST_REGISTRY_REUSE_PLUGIN_SCANNER=no` y apunta a los plugins
//! dentro de la carpeta donde se monta, que cambia en cada ejecución
//! (`/tmp/.mount_MNEMOS…`). GStreamer guarda en su registro la ruta de cada
//! plugin, así que su caché nunca valía: la primera vez que se usaba un vídeo
//! en cada sesión reescaneaba los ~244 plugins, con un proceso por plugin, y la
//! interfaz se congelaba unos 4 s. Además escribía en la caché del GStreamer
//! del sistema (`~/.cache/gstreamer-1.0`), lo que deja rastro en modo portátil.
//!
//! Ahora la app se relanza con:
//! - `GST_PLUGIN_SYSTEM_PATH_1_0` y `GST_PLUGIN_PATH_1_0` apuntando a un enlace
//!   simbólico de ruta fija (`$XDG_RUNTIME_DIR/mnemos/gst-<clave>`) que lleva a
//!   los plugins de la AppImage montada, para que el registro siga valiendo;
//! - `GST_REGISTRY_1_0` en una caché propia: `.mnemos-portatil/gstreamer/` en el
//!   disco en modo portátil y `~/.cache/mnemos/gstreamer/` si no;
//! - `GST_REGISTRY_REUSE_PLUGIN_SCANNER=yes`, para que, si hay que escanear
//!   (primera vez o versión nueva), lo haga un solo proceso.
//!
//! La clave sale del tamaño y la fecha del archivo `.AppImage`: una versión
//! nueva usa otro enlace y otro registro, y el registro de la anterior se borra.
//! Si el usuario ha fijado `GST_REGISTRY_1_0`, no se toca GStreamer.
//!
//! **Decodificación por hardware.** Los vídeos HEVC 4K no llegan a tiempo
//! real decodificados por software en equipos como un ThinkPad T480: van a
//! tirones y el audio se descuadra. GStreamer trae decodificadores VA-API
//! (`vah264dec`, `vah265dec`…), pero no siempre con rango suficiente para que
//! se elijan (en la 1.20 que llevaba la AppImage montada en Ubuntu 22.04
//! venían con rango `NONE`). Además, la `libva` que va dentro es la de la
//! distribución donde se monta la AppImage (hoy Ubuntu 24.04) y puede ser más
//! vieja que los drivers del sistema; con la de Ubuntu 22.04 fallaba
//! («iHD_drv_video.so has no function __vaDriverInit_1_0»).
//!
//! Por eso el CI saca `libva` de `usr/lib` y la deja en `usr/lib/libva-respaldo`
//! (`empaquetado/appimage-libva.sh`), y aquí:
//! - si el sistema tiene su `libva`, se usa esa y se suben los decodificadores
//!   VA con `GST_PLUGIN_FEATURE_RANK`. Si el equipo no tiene GPU compatible, el
//!   plugin no registra ningún decodificador y todo sigue por software; si la
//!   GPU no admite un perfil (por ejemplo HEVC de 10 bits en una más vieja),
//!   GStreamer elige el decodificador por software para ese vídeo;
//! - si el sistema no tiene `libva`, se añade la carpeta de respaldo a
//!   `LD_LIBRARY_PATH`, porque la `libavcodec` que decodifica por software la
//!   necesita para cargar. Sin aceleración, como antes.
//!
//! Con `MNEMOS_SIN_ACELERACION_VIDEO=1` (por si el driver de algún equipo
//! falla) se vuelve a lo de antes: `libva` de la AppImage y nada por hardware.
//! Si el usuario ya ha fijado el rango de algún decodificador VA en
//! `GST_PLUGIN_FEATURE_RANK`, no se toca esa variable.
//!
//! Con la decodificación por hardware se fija también
//! `WEBKIT_GST_DISABLE_GL_SINK=1`: con el sumidero GL de WebKitGTK los
//! fotogramas llegan como DMA-BUF y el lienzo de las miniaturas sale con ruido
//! gris. Sin él siguen por hardware, en memoria normal. Si el usuario ya ha
//! fijado la variable, se respeta.
//!
//! Todo se hace en una sola nueva ejecución. Fuera de la AppImage no se hace
//! nada.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::portatil;

/// Escritorios que guardan sus ajustes en GSettings (valores de
/// `XDG_CURRENT_DESKTOP`, que puede llevar varios separados por `:`).
const ESCRITORIOS_CON_GSETTINGS: &[&str] = &[
    "GNOME", "KDE", "Cinnamon", "XFCE", "MATE", "Budgie", "Unity", "Pantheon", "Deepin", "COSMIC",
    "LXQt", "LXDE",
];

/// Variables de GStreamer que fija el arranque de la AppImage
/// (`apprun-hooks/linuxdeploy-plugin-gstreamer.sh`) y la que se añade aquí.
const GST_SISTEMA: &str = "GST_PLUGIN_SYSTEM_PATH_1_0";
const GST_PLUGINS: &str = "GST_PLUGIN_PATH_1_0";
const GST_REGISTRO: &str = "GST_REGISTRY_1_0";
const GST_REUTILIZAR: &str = "GST_REGISTRY_REUSE_PLUGIN_SCANNER";

/// Rango de cada elemento de GStreamer, y variable para no acelerar vídeos.
const GST_RANGOS: &str = "GST_PLUGIN_FEATURE_RANK";
const SIN_ACELERACION: &str = "MNEMOS_SIN_ACELERACION_VIDEO";
const LIBRERIAS: &str = "LD_LIBRARY_PATH";
/// Variable de WebKitGTK para no usar el sumidero GL de GStreamer.
const SIN_SUMIDERO_GL: &str = "WEBKIT_GST_DISABLE_GL_SINK";

/// Decodificadores VA-API de GStreamer que se suben a rango `MAX`. Los que no
/// existan en el equipo (según su GPU) se ignoran.
const DECODIFICADORES_VA: &[&str] = &[
    "vah264dec",
    "vah265dec",
    "vavp8dec",
    "vavp9dec",
    "vaav1dec",
    "vampeg2dec",
];

/// Carpeta, dentro de `APPDIR`, donde el CI deja la `libva` de la AppImage.
const CARPETA_RESPALDO_LIBVA: &str = "usr/lib/libva-respaldo";

/// Librerías de `libva` que usan GStreamer y `libavcodec`.
const LIBRERIAS_LIBVA: &[&str] = &["libva.so.2", "libva-drm.so.2", "libva-x11.so.2"];

/// Carpetas de librerías de 64 bits de las distribuciones habituales.
const CARPETAS_DEL_SISTEMA: &[&str] = &[
    "/usr/lib/x86_64-linux-gnu",
    "/lib/x86_64-linux-gnu",
    "/usr/lib64",
    "/lib64",
    "/usr/lib",
    "/lib",
];

/// Prefijo y extensión de los registros guardados en la caché propia.
const PREFIJO_REGISTRO: &str = "registro-";
const EXTENSION_REGISTRO: &str = ".bin";
/// Nombres que se prueban, en orden, para la carpeta del enlace a los plugins
/// dentro de `XDG_RUNTIME_DIR`.
const NOMBRES_CARPETA_ENLACES: &[&str] = &["mnemos", "mnemos-gst"];

/// Decide si hay que forzar `GSETTINGS_BACKEND=memory`, leyendo las variables
/// de entorno con `var`.
fn necesita_gsettings_en_memoria(var: impl Fn(&str) -> Option<OsString>) -> bool {
    let definida = |nombre: &str| var(nombre).is_some_and(|v| !v.is_empty());
    if !definida("APPIMAGE") || !definida("WAYLAND_DISPLAY") || definida("GSETTINGS_BACKEND") {
        return false;
    }
    let escritorio = var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let escritorio = escritorio.to_string_lossy();
    !escritorio
        .split(':')
        .any(|e| ESCRITORIOS_CON_GSETTINGS.iter().any(|c| e.contains(c)))
}

/// Carpeta de plugins del GStreamer que lleva la AppImage, si hay que preparar
/// su registro: dentro de la AppImage, con sus plugins dentro de `APPDIR` y sin
/// un `GST_REGISTRY_1_0` fijado (por el usuario o por un relanzamiento previo).
fn plugins_de_la_appimage(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let definida = |nombre: &str| var(nombre).filter(|v| !v.is_empty());
    definida("APPIMAGE")?;
    let appdir = PathBuf::from(definida("APPDIR")?);
    if definida(GST_REGISTRO).is_some() {
        return None;
    }
    // Es una lista de rutas: el arranque de la AppImage puede dejarla como
    // `…/gstreamer-1.0:`, con un separador al final.
    std::env::split_paths(&definida(GST_SISTEMA)?)
        .find(|ruta| ruta.is_absolute() && ruta.starts_with(&appdir))
}

/// La lista de rutas `lista` con cada entrada igual a `de` cambiada por `a`,
/// o `None` si no hay ninguna así. Las demás entradas, también las vacías, se
/// dejan como estaban.
fn cambiar_ruta(lista: &OsStr, de: &Path, a: &Path) -> Option<OsString> {
    let mut cambiada = false;
    let rutas: Vec<PathBuf> = std::env::split_paths(lista)
        .map(|ruta| {
            if ruta == de {
                cambiada = true;
                a.to_owned()
            } else {
                ruta
            }
        })
        .collect();
    if !cambiada {
        return None;
    }
    std::env::join_paths(rutas).ok()
}

/// Carpeta donde se guarda el registro de GStreamer: en el disco en modo
/// portátil y en la caché del usuario si no.
fn carpeta_registro(
    raiz: Option<&Path>,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    if let Some(raiz) = raiz {
        return Some(portatil::carpeta_config(raiz).join("gstreamer"));
    }
    let absoluta = |nombre: &str| {
        var(nombre)
            .map(PathBuf::from)
            .filter(|ruta| ruta.is_absolute())
    };
    let cache =
        absoluta("XDG_CACHE_HOME").or_else(|| absoluta("HOME").map(|h| h.join(".cache")))?;
    Some(cache.join("mnemos").join("gstreamer"))
}

/// Clave de una versión de la AppImage: su tamaño y su fecha de modificación.
fn clave(tamano: u64, fecha: i64) -> String {
    let mut hasher = DefaultHasher::new();
    (tamano, fecha).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Nombre del registro de una versión. Con aceleración se guarda aparte: el
/// plugin VA solo registra decodificadores si carga el driver, y en modo
/// portátil el mismo disco pasa por equipos con y sin aceleración.
fn nombre_registro(clave: &str, acelerado: bool) -> String {
    let modo = if acelerado { "-va" } else { "" };
    format!("{PREFIJO_REGISTRO}{clave}{modo}{EXTENSION_REGISTRO}")
}

/// Borra los registros de otras versiones de la AppImage.
fn borrar_registros_viejos(carpeta: &Path, clave: &str) {
    let Ok(entradas) = fs::read_dir(carpeta) else {
        return;
    };
    let de_esta_version = [false, true].map(|acelerado| nombre_registro(clave, acelerado));
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name();
        let nombre = nombre.to_string_lossy();
        if nombre.starts_with(PREFIJO_REGISTRO)
            && nombre.ends_with(EXTENSION_REGISTRO)
            && !de_esta_version.iter().any(|n| *n == nombre)
        {
            let _ = fs::remove_file(entrada.path());
        }
    }
}

/// Si `ruta` es una carpeta de verdad (no un enlace), absoluta, del usuario
/// que ejecuta la app y sin permisos para nadie más. Es lo que la
/// especificación XDG exige a `XDG_RUNTIME_DIR`; si no se cumple, el enlace a
/// los plugins podría cambiarlo otro usuario y hacer que la app cargue los
/// suyos.
fn carpeta_privada(ruta: &Path) -> bool {
    ruta.is_absolute()
        && fs::symlink_metadata(ruta).is_ok_and(|datos| {
            datos.file_type().is_dir()
                && datos.uid() == rustix::process::geteuid().as_raw()
                && datos.mode() & 0o077 == 0
        })
}

/// `carpeta` dentro de una carpeta privada: la crea solo para el usuario si
/// no existe y la devuelve si cumple [`carpeta_privada`].
///
/// Versiones anteriores de MNEMOS la creaban con los permisos por defecto
/// (775). Si es una carpeta de verdad del usuario pero con permisos de más, se
/// le quitan: como la carpeta de arriba es privada, nadie más ha podido
/// cambiarla entre la comprobación y el cambio. Si es un enlace, un archivo o
/// de otro usuario, no se toca y se devuelve `None`.
fn carpeta_propia(carpeta: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match fs::DirBuilder::new().mode(0o700).create(carpeta) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => {
            eprintln!("MNEMOS: no se pudo crear {}: {e}", carpeta.display());
            return None;
        }
    }
    let abierta = carpeta.is_absolute()
        && fs::symlink_metadata(carpeta).is_ok_and(|datos| {
            datos.file_type().is_dir()
                && datos.uid() == rustix::process::geteuid().as_raw()
                && datos.mode() & 0o077 != 0
        });
    if abierta && let Err(e) = fs::set_permissions(carpeta, fs::Permissions::from_mode(0o700)) {
        eprintln!(
            "MNEMOS: no se pudo dejar privada {}: {e}",
            carpeta.display()
        );
    }
    carpeta_privada(carpeta).then(|| carpeta.to_owned())
}

/// Carpeta para el enlace a los plugins dentro de `XDG_RUNTIME_DIR`. Si
/// `mnemos` no sirve (es un enlace, un archivo o de otro usuario), se prueba
/// con otro nombre.
fn carpeta_de_enlaces(runtime: &Path) -> Option<PathBuf> {
    if !carpeta_privada(runtime) {
        return None;
    }
    NOMBRES_CARPETA_ENLACES
        .iter()
        .find_map(|nombre| carpeta_propia(&runtime.join(nombre)))
}

/// Deja `enlace` apuntando a `destino` y lo devuelve. Si el enlace ya lleva a
/// otra carpeta que sigue existiendo, es de otra ventana de MNEMOS abierta con
/// la misma AppImage: no se cambia, porque esa ventana carga sus plugins a
/// través de él, y se devuelve `None`.
fn enlace_estable(enlace: &Path, destino: &Path) -> io::Result<Option<PathBuf>> {
    match fs::read_link(enlace) {
        Ok(actual) if actual == destino => return Ok(Some(enlace.to_owned())),
        Ok(actual) if actual.is_dir() => return Ok(None),
        Ok(_) => fs::remove_file(enlace)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if let Some(carpeta) = enlace.parent() {
        fs::create_dir_all(carpeta)?;
    }
    std::os::unix::fs::symlink(destino, enlace)?;
    Ok(Some(enlace.to_owned()))
}

/// Variables de GStreamer para relanzar la AppImage, o ninguna si no hace
/// falta. Crea la carpeta del registro y el enlace a los plugins.
fn variables_gstreamer(
    var: impl Fn(&str) -> Option<OsString>,
    acelerado: bool,
) -> Vec<(&'static str, OsString)> {
    let Some(plugins) = plugins_de_la_appimage(&var) else {
        return Vec::new();
    };
    let Some(appimage) = var("APPIMAGE") else {
        return Vec::new();
    };
    let Ok(datos) = fs::metadata(&appimage) else {
        return Vec::new();
    };
    let clave = clave(datos.size(), datos.mtime());
    let raiz = portatil::raiz();
    let Some(carpeta) = carpeta_registro(raiz.as_deref(), &var) else {
        return Vec::new();
    };
    if let Err(e) = fs::create_dir_all(&carpeta) {
        eprintln!(
            "MNEMOS: no se pudo crear la caché de GStreamer en {}: {e}",
            carpeta.display()
        );
        return Vec::new();
    }
    let registro = nombre_registro(&clave, acelerado);
    borrar_registros_viejos(&carpeta, &clave);

    let mut variables = vec![
        (GST_REUTILIZAR, OsString::from("yes")),
        (GST_REGISTRO, carpeta.join(&registro).into_os_string()),
    ];
    let enlace = var("XDG_RUNTIME_DIR")
        .and_then(|r| carpeta_de_enlaces(Path::new(&r)))
        .map(|carpeta| carpeta.join(format!("gst-{clave}")));
    let estable = match enlace.map(|e| enlace_estable(&e, &plugins)) {
        Some(Ok(estable)) => estable,
        Some(Err(e)) => {
            eprintln!("MNEMOS: no se pudo enlazar los plugins de GStreamer: {e}");
            None
        }
        None => None,
    };
    if let Some(estable) = estable {
        for nombre in [GST_SISTEMA, GST_PLUGINS] {
            if let Some(lista) = var(nombre).and_then(|l| cambiar_ruta(&l, &plugins, &estable)) {
                variables.push((nombre, lista));
            }
        }
    }
    variables
}

/// Si el sistema tiene las librerías de `libva` en alguna de sus carpetas.
fn libva_en_el_sistema() -> bool {
    LIBRERIAS_LIBVA.iter().all(|libreria| {
        CARPETAS_DEL_SISTEMA
            .iter()
            .any(|carpeta| Path::new(carpeta).join(libreria).exists())
    })
}

/// Si `lista` (de `GST_PLUGIN_FEATURE_RANK`, `nombre:rango` separados por
/// comas) fija el rango de algún decodificador VA.
fn fija_rango_va(lista: &OsStr) -> bool {
    lista.to_string_lossy().split(',').any(|entrada| {
        let nombre = entrada.split(':').next().unwrap_or_default().trim();
        DECODIFICADORES_VA.contains(&nombre)
    })
}

/// Variables para decodificar vídeo por hardware o, si no se puede, para que
/// GStreamer encuentre la `libva` de la AppImage, y si se acelera.
///
/// `respaldo` es la carpeta con la `libva` de la AppImage, si existe, y
/// `libva_del_sistema`, si el sistema tiene la suya. Tras relanzar ya no
/// devuelve ninguna variable: `LD_LIBRARY_PATH` lleva el respaldo, o
/// `GST_PLUGIN_FEATURE_RANK` los decodificadores VA y
/// `WEBKIT_GST_DISABLE_GL_SINK` está fijada.
fn variables_aceleracion(
    var: impl Fn(&str) -> Option<OsString>,
    respaldo: Option<&Path>,
    libva_del_sistema: bool,
) -> (Vec<(&'static str, OsString)>, bool) {
    let definida = |nombre: &str| var(nombre).filter(|v| !v.is_empty());
    if definida("APPIMAGE").is_none() || definida("APPDIR").is_none() {
        return (Vec::new(), false);
    }
    let desactivada = definida(SIN_ACELERACION).is_some_and(|v| v != "0");
    let acelerado = !desactivada && libva_del_sistema;
    let mut variables = Vec::new();

    if !acelerado {
        if let Some(respaldo) = respaldo {
            let actual = definida(LIBRERIAS).unwrap_or_default();
            if !std::env::split_paths(&actual).any(|ruta| ruta == respaldo) {
                let rutas = std::iter::once(respaldo.to_owned())
                    .chain(std::env::split_paths(&actual).filter(|r| !r.as_os_str().is_empty()));
                if let Ok(lista) = std::env::join_paths(rutas) {
                    variables.push((LIBRERIAS, lista));
                }
            }
        }
        return (variables, false);
    }

    let actual = definida(GST_RANGOS);
    if !actual.as_deref().is_some_and(fija_rango_va) {
        let mut lista = OsString::from(
            DECODIFICADORES_VA
                .iter()
                .map(|d| format!("{d}:MAX"))
                .collect::<Vec<_>>()
                .join(","),
        );
        // Lo que fije el usuario va detrás: GStreamer aplica la última.
        if let Some(actual) = actual {
            lista.push(",");
            lista.push(actual);
        }
        variables.push((GST_RANGOS, lista));
    }
    // Con DMA-BUF el lienzo de las miniaturas de vídeo sale con ruido.
    if definida(SIN_SUMIDERO_GL).is_none() {
        variables.push((SIN_SUMIDERO_GL, OsString::from("1")));
    }
    (variables, true)
}

/// Cómo se decodificará el vídeo en esta ejecución, para el registro de
/// vídeo. Es lo que ha quedado configurado: qué decodificador elige GStreamer
/// para cada vídeo solo lo sabe el motor web. Se lee tras [`preparar`].
pub fn decodificacion_video() -> String {
    describir_decodificacion(|n| std::env::var_os(n), libva_en_el_sistema())
}

fn describir_decodificacion(
    var: impl Fn(&str) -> Option<OsString>,
    libva_del_sistema: bool,
) -> String {
    let definida = |nombre: &str| var(nombre).filter(|v| !v.is_empty());
    if definida("APPIMAGE").is_none() || definida("APPDIR").is_none() {
        return "la decide el GStreamer del sistema (fuera de la AppImage no se cambia)".to_owned();
    }
    if definida(SIN_ACELERACION).is_some_and(|v| v != "0") {
        return format!("por software ({SIN_ACELERACION})");
    }
    if !libva_del_sistema {
        return "por software (el sistema no tiene libva)".to_owned();
    }
    let rangos = definida(GST_RANGOS).unwrap_or_default();
    let rangos = rangos.to_string_lossy();
    let va: Vec<&str> = rangos
        .split(',')
        .map(str::trim)
        .filter(|entrada| fija_rango_va(OsStr::new(entrada)))
        .collect();
    if va.is_empty() {
        return "sin preparar VA-API (ningún decodificador VA en GST_PLUGIN_FEATURE_RANK)"
            .to_owned();
    }
    format!(
        "VA-API con {}: por hardware si la GPU admite el códec, si no por software",
        va.join(",")
    )
}

/// Si hace falta, vuelve a ejecutar MNEMOS con el entorno que GTK y GStreamer
/// necesitan. Hay que llamarla lo primero, antes de que arranque GTK. Si la
/// nueva ejecución no se puede lanzar, sigue como si nada.
pub fn preparar() {
    let var = |n: &str| std::env::var_os(n);
    let respaldo = var("APPDIR")
        .filter(|v| !v.is_empty())
        .map(|appdir| PathBuf::from(appdir).join(CARPETA_RESPALDO_LIBVA))
        .filter(|carpeta| carpeta.is_dir());
    let (mut variables, acelerado) =
        variables_aceleracion(var, respaldo.as_deref(), libva_en_el_sistema());
    variables.extend(variables_gstreamer(var, acelerado));
    if necesita_gsettings_en_memoria(var) {
        variables.push(("GSETTINGS_BACKEND", OsString::from("memory")));
    }
    if variables.is_empty() {
        return;
    }
    let Ok(ejecutable) = std::env::current_exe() else {
        return;
    };
    let nombres: Vec<&str> = variables.iter().map(|(n, _)| *n).collect();
    let error = Command::new(ejecutable)
        .args(std::env::args_os().skip(1))
        .envs(variables.iter().map(|(n, v)| (OsStr::new(n), v)))
        .exec();
    eprintln!(
        "MNEMOS: no se pudo relanzar con {}: {error}",
        nombres.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entorno(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |n| {
            vars.iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| OsString::from(v))
        }
    }

    fn decide(vars: &[(&str, &str)]) -> bool {
        necesita_gsettings_en_memoria(entorno(vars))
    }

    const APPIMAGE: (&str, &str) = ("APPIMAGE", "/media/u/FOTOS/MNEMOS-linux.AppImage");
    const WAYLAND: (&str, &str) = ("WAYLAND_DISPLAY", "wayland-1");
    const APPDIR: (&str, &str) = ("APPDIR", "/tmp/.mount_MNEMOSab12cd");
    const PLUGINS: &str = "/tmp/.mount_MNEMOSab12cd/usr/lib/gstreamer-1.0";

    #[test]
    fn el_registro_de_video_dice_si_va_por_hardware_o_por_software() {
        let dice = |vars: &[(&str, &str)], libva| describir_decodificacion(entorno(vars), libva);
        let rangos = (GST_RANGOS, "vah264dec:MAX,avdec_h264:NONE,vah265dec:MAX");
        assert_eq!(
            dice(&[APPIMAGE, APPDIR, rangos], true),
            "VA-API con vah264dec:MAX,vah265dec:MAX: por hardware si la GPU admite el códec, si no por software"
        );
        assert_eq!(
            dice(&[APPIMAGE, APPDIR, rangos, (SIN_ACELERACION, "1")], true),
            "por software (MNEMOS_SIN_ACELERACION_VIDEO)"
        );
        assert!(
            dice(&[APPIMAGE, APPDIR, rangos, (SIN_ACELERACION, "0")], true).starts_with("VA-API")
        );
        assert_eq!(
            dice(&[APPIMAGE, APPDIR, rangos], false),
            "por software (el sistema no tiene libva)"
        );
        assert!(dice(&[APPIMAGE, APPDIR], true).starts_with("sin preparar VA-API"));
        assert!(dice(&[rangos], true).starts_with("la decide el GStreamer del sistema"));
    }

    #[test]
    fn en_sway_desde_la_appimage_se_fuerza() {
        assert!(decide(&[
            APPIMAGE,
            WAYLAND,
            ("XDG_CURRENT_DESKTOP", "sway")
        ]));
        assert!(decide(&[
            APPIMAGE,
            WAYLAND,
            ("XDG_CURRENT_DESKTOP", "Hyprland")
        ]));
        assert!(decide(&[APPIMAGE, WAYLAND]));
    }

    #[test]
    fn en_escritorios_con_gsettings_no() {
        for escritorio in ["ubuntu:GNOME", "KDE", "X-Cinnamon", "Budgie:GNOME", "XFCE"] {
            assert!(
                !decide(&[APPIMAGE, WAYLAND, ("XDG_CURRENT_DESKTOP", escritorio)]),
                "{escritorio}"
            );
        }
    }

    #[test]
    fn sin_appimage_sin_wayland_o_con_la_variable_no() {
        assert!(!decide(&[WAYLAND, ("XDG_CURRENT_DESKTOP", "sway")]));
        assert!(!decide(&[
            APPIMAGE,
            ("DISPLAY", ":0"),
            ("XDG_CURRENT_DESKTOP", "i3")
        ]));
        assert!(!decide(&[APPIMAGE, ("WAYLAND_DISPLAY", "")]));
        assert!(!decide(&[
            APPIMAGE,
            WAYLAND,
            ("GSETTINGS_BACKEND", "dconf")
        ]));
        assert!(!decide(&[
            APPIMAGE,
            WAYLAND,
            ("GSETTINGS_BACKEND", "memory")
        ]));
    }

    #[test]
    fn el_gstreamer_de_la_appimage_se_prepara() {
        assert_eq!(
            plugins_de_la_appimage(entorno(&[APPIMAGE, APPDIR, (GST_SISTEMA, PLUGINS)])),
            Some(PathBuf::from(PLUGINS))
        );
    }

    #[test]
    fn la_carpeta_de_plugins_se_busca_en_la_lista_de_rutas() {
        // Así la deja el arranque de la AppImage del CI: con `:` al final.
        let con_separador = format!("{PLUGINS}:");
        assert_eq!(
            plugins_de_la_appimage(entorno(&[APPIMAGE, APPDIR, (GST_SISTEMA, &con_separador)])),
            Some(PathBuf::from(PLUGINS))
        );
        let con_otras = format!("/usr/lib/gstreamer-1.0:{PLUGINS}");
        assert_eq!(
            plugins_de_la_appimage(entorno(&[APPIMAGE, APPDIR, (GST_SISTEMA, &con_otras)])),
            Some(PathBuf::from(PLUGINS))
        );
    }

    #[test]
    fn en_la_lista_solo_se_cambia_la_carpeta_de_la_appimage() {
        let enlace = Path::new("/run/user/1000/mnemos/gst-clave");
        let plugins = Path::new(PLUGINS);
        assert_eq!(
            cambiar_ruta(OsStr::new(&format!("{PLUGINS}:")), plugins, enlace),
            Some(OsString::from("/run/user/1000/mnemos/gst-clave:"))
        );
        assert_eq!(
            cambiar_ruta(
                OsStr::new(&format!("/home/u/plugins:{PLUGINS}")),
                plugins,
                enlace
            ),
            Some(OsString::from(
                "/home/u/plugins:/run/user/1000/mnemos/gst-clave"
            ))
        );
        assert_eq!(
            cambiar_ruta(OsStr::new("/usr/lib/gstreamer-1.0"), plugins, enlace),
            None
        );
    }

    #[test]
    fn gstreamer_fuera_de_la_appimage_o_con_registro_fijado_no() {
        // Fuera de la AppImage.
        assert_eq!(
            plugins_de_la_appimage(entorno(&[APPDIR, (GST_SISTEMA, PLUGINS)])),
            None
        );
        // AppImage sin GStreamer dentro.
        assert_eq!(plugins_de_la_appimage(entorno(&[APPIMAGE, APPDIR])), None);
        // Plugins del sistema, no de la AppImage.
        assert_eq!(
            plugins_de_la_appimage(entorno(&[
                APPIMAGE,
                APPDIR,
                (GST_SISTEMA, "/usr/lib/gstreamer-1.0")
            ])),
            None
        );
        // Registro fijado por el usuario o por un relanzamiento anterior.
        assert_eq!(
            plugins_de_la_appimage(entorno(&[
                APPIMAGE,
                APPDIR,
                (GST_SISTEMA, PLUGINS),
                (GST_REGISTRO, "/home/u/mi-registro.bin")
            ])),
            None
        );
    }

    #[test]
    fn el_registro_va_al_disco_en_modo_portatil_y_a_la_cache_si_no() {
        let sin_variables = entorno(&[]);
        assert_eq!(
            carpeta_registro(Some(Path::new("/media/u/FOTOS")), &sin_variables),
            Some(PathBuf::from("/media/u/FOTOS/.mnemos-portatil/gstreamer"))
        );
        assert_eq!(
            carpeta_registro(None, entorno(&[("HOME", "/home/u")])),
            Some(PathBuf::from("/home/u/.cache/mnemos/gstreamer"))
        );
        assert_eq!(
            carpeta_registro(
                None,
                entorno(&[("HOME", "/home/u"), ("XDG_CACHE_HOME", "/datos/cache")])
            ),
            Some(PathBuf::from("/datos/cache/mnemos/gstreamer"))
        );
        assert_eq!(
            carpeta_registro(None, entorno(&[("HOME", "relativa")])),
            None
        );
        assert_eq!(carpeta_registro(None, sin_variables), None);
    }

    #[test]
    fn la_clave_cambia_con_la_version_de_la_appimage() {
        assert_eq!(clave(100, 5), clave(100, 5));
        assert_ne!(clave(100, 5), clave(101, 5));
        assert_ne!(clave(100, 5), clave(100, 6));
        assert_eq!(clave(100, 5).len(), 16);
    }

    #[test]
    fn se_borran_solo_los_registros_de_otras_versiones() {
        let dir = tempfile::tempdir().unwrap();
        for nombre in [
            "registro-aaaa.bin",
            "registro-aaaa-va.bin",
            "registro-bbbb.bin",
            "registro-bbbb-va.bin",
            "otro.bin",
            "registro-cccc.txt",
        ] {
            fs::write(dir.path().join(nombre), b"").unwrap();
        }
        borrar_registros_viejos(dir.path(), "aaaa");
        let mut quedan: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        quedan.sort();
        assert_eq!(
            quedan,
            [
                "otro.bin",
                "registro-aaaa-va.bin",
                "registro-aaaa.bin",
                "registro-cccc.txt"
            ]
        );
    }

    #[test]
    fn con_aceleracion_el_registro_va_aparte() {
        assert_eq!(nombre_registro("aaaa", false), "registro-aaaa.bin");
        assert_eq!(nombre_registro("aaaa", true), "registro-aaaa-va.bin");
    }

    const RESPALDO: &str = "/tmp/.mount_MNEMOSab12cd/usr/lib/libva-respaldo";

    fn aceleracion(
        vars: &[(&str, &str)],
        libva_del_sistema: bool,
    ) -> (Vec<(&'static str, OsString)>, bool) {
        variables_aceleracion(entorno(vars), Some(Path::new(RESPALDO)), libva_del_sistema)
    }

    fn rangos_va() -> String {
        "vah264dec:MAX,vah265dec:MAX,vavp8dec:MAX,vavp9dec:MAX,vaav1dec:MAX,vampeg2dec:MAX"
            .to_owned()
    }

    /// `WEBKIT_GST_DISABLE_GL_SINK=1`, que se fija con la aceleración.
    const SIN_GL: (&str, &str) = (SIN_SUMIDERO_GL, "1");

    fn sin_sumidero_gl() -> (&'static str, OsString) {
        (SIN_SUMIDERO_GL, OsString::from("1"))
    }

    #[test]
    fn con_libva_en_el_sistema_se_suben_los_decodificadores_va() {
        assert_eq!(
            aceleracion(&[APPIMAGE, APPDIR], true),
            (
                vec![(GST_RANGOS, OsString::from(rangos_va())), sin_sumidero_gl()],
                true
            )
        );
    }

    #[test]
    fn con_aceleracion_se_desactiva_el_sumidero_gl() {
        // Rangos ya fijados: solo falta la variable de WebKitGTK.
        assert_eq!(
            aceleracion(&[APPIMAGE, APPDIR, (GST_RANGOS, &rangos_va())], true),
            (vec![sin_sumidero_gl()], true)
        );
        // Ya relanzado: no hay nada que fijar.
        assert_eq!(
            aceleracion(
                &[APPIMAGE, APPDIR, (GST_RANGOS, &rangos_va()), SIN_GL],
                true
            ),
            (Vec::new(), true)
        );
    }

    #[test]
    fn sin_aceleracion_no_se_toca_el_sumidero_gl() {
        let sin_gl = |(variables, _): (Vec<(&'static str, OsString)>, bool)| {
            !variables.iter().any(|(n, _)| *n == SIN_SUMIDERO_GL)
        };
        assert!(sin_gl(aceleracion(&[APPIMAGE, APPDIR], false)));
        assert!(sin_gl(aceleracion(
            &[APPIMAGE, APPDIR, (SIN_ACELERACION, "1")],
            true
        )));
        assert!(sin_gl(aceleracion(&[APPDIR], true)));
    }

    #[test]
    fn el_sumidero_gl_del_usuario_se_respeta() {
        for valor in ["0", "1"] {
            assert_eq!(
                aceleracion(
                    &[
                        APPIMAGE,
                        APPDIR,
                        (GST_RANGOS, &rangos_va()),
                        (SIN_SUMIDERO_GL, valor)
                    ],
                    true
                ),
                (Vec::new(), true),
                "{valor}"
            );
        }
        assert_eq!(
            aceleracion(&[APPIMAGE, APPDIR, (SIN_SUMIDERO_GL, "0")], true),
            (vec![(GST_RANGOS, OsString::from(rangos_va()))], true)
        );
    }

    #[test]
    fn los_rangos_del_usuario_se_respetan() {
        // Otros elementos: se añaden detrás, para que ganen los suyos.
        assert_eq!(
            aceleracion(
                &[APPIMAGE, APPDIR, (GST_RANGOS, "avdec_h264:NONE"), SIN_GL],
                true
            ),
            (
                vec![(
                    GST_RANGOS,
                    OsString::from(format!("{},avdec_h264:NONE", rangos_va()))
                )],
                true
            )
        );
        // Algún decodificador VA: no se toca. Así tampoco se relanza en bucle.
        assert_eq!(
            aceleracion(
                &[APPIMAGE, APPDIR, (GST_RANGOS, "vah265dec:NONE"), SIN_GL],
                true
            ),
            (Vec::new(), true)
        );
        assert_eq!(
            aceleracion(
                &[APPIMAGE, APPDIR, (GST_RANGOS, &rangos_va()), SIN_GL],
                true
            ),
            (Vec::new(), true)
        );
    }

    #[test]
    fn sin_libva_en_el_sistema_se_usa_la_de_la_appimage() {
        assert_eq!(
            aceleracion(&[APPIMAGE, APPDIR], false),
            (vec![(LIBRERIAS, OsString::from(RESPALDO))], false)
        );
        assert_eq!(
            aceleracion(
                &[
                    APPIMAGE,
                    APPDIR,
                    (LIBRERIAS, "/tmp/.mount_MNEMOSab12cd/usr/lib:")
                ],
                false
            ),
            (
                vec![(
                    LIBRERIAS,
                    OsString::from(format!("{RESPALDO}:/tmp/.mount_MNEMOSab12cd/usr/lib"))
                )],
                false
            )
        );
        // Ya relanzado.
        assert_eq!(
            aceleracion(&[APPIMAGE, APPDIR, (LIBRERIAS, RESPALDO)], false),
            (Vec::new(), false)
        );
    }

    #[test]
    fn la_aceleracion_se_desactiva_con_la_variable() {
        for valor in ["1", "si"] {
            assert_eq!(
                aceleracion(&[APPIMAGE, APPDIR, (SIN_ACELERACION, valor)], true),
                (vec![(LIBRERIAS, OsString::from(RESPALDO))], false),
                "{valor}"
            );
        }
        assert!(aceleracion(&[APPIMAGE, APPDIR, (SIN_ACELERACION, "0")], true).1);
    }

    #[test]
    fn fuera_de_la_appimage_o_sin_respaldo_no_se_toca_libva() {
        assert_eq!(aceleracion(&[APPDIR], true), (Vec::new(), false));
        assert_eq!(aceleracion(&[APPIMAGE], false), (Vec::new(), false));
        // AppImage hecha sin el paso del CI que aparta su `libva`.
        assert_eq!(
            variables_aceleracion(entorno(&[APPIMAGE, APPDIR]), None, false),
            (Vec::new(), false)
        );
    }

    #[test]
    fn la_carpeta_del_enlace_tiene_que_ser_privada() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        fs::create_dir(&runtime).unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(carpeta_privada(&runtime));

        // Se crea solo para el usuario.
        let propia = carpeta_propia(&runtime.join("mnemos")).unwrap();
        assert_eq!(fs::metadata(&propia).unwrap().mode() & 0o777, 0o700);
        // Ya existe: vale igual.
        assert_eq!(carpeta_propia(&propia), Some(propia.clone()));

        // Con permisos para el grupo o los demás no es privada, pero si es
        // del usuario (versiones anteriores la creaban con 775) se arregla.
        for modo in [0o750, 0o705, 0o775, 0o777, 0o1777] {
            fs::set_permissions(&propia, fs::Permissions::from_mode(modo)).unwrap();
            assert!(!carpeta_privada(&propia), "{modo:o}");
            assert_eq!(carpeta_propia(&propia), Some(propia.clone()), "{modo:o}");
            assert_eq!(
                fs::symlink_metadata(&propia).unwrap().mode() & 0o7777,
                0o700,
                "{modo:o}"
            );
        }

        // Un enlace a una carpeta privada tampoco: podría cambiar de destino.
        let enlace = dir.path().join("enlace");
        std::os::unix::fs::symlink(&runtime, &enlace).unwrap();
        assert!(!carpeta_privada(&enlace));
        assert_eq!(carpeta_propia(&enlace), None);

        // Ni un archivo, ni una ruta relativa, ni algo que no existe.
        let archivo = runtime.join("archivo");
        fs::write(&archivo, b"").unwrap();
        assert!(!carpeta_privada(&archivo));
        assert_eq!(carpeta_propia(&archivo), None);
        assert!(!carpeta_privada(Path::new("runtime")));
        assert!(!carpeta_privada(&dir.path().join("no-existe")));
    }

    #[test]
    fn el_enlace_se_crea_se_reutiliza_y_se_cambia_si_el_montaje_ya_no_existe() {
        let dir = tempfile::tempdir().unwrap();
        let enlace = dir.path().join("mnemos").join("gst-clave");
        let montaje1 = dir.path().join("montaje1");
        let montaje2 = dir.path().join("montaje2");
        fs::create_dir(&montaje1).unwrap();
        fs::create_dir(&montaje2).unwrap();

        assert_eq!(
            enlace_estable(&enlace, &montaje1).unwrap(),
            Some(enlace.clone())
        );
        assert_eq!(fs::read_link(&enlace).unwrap(), montaje1);
        // Misma ejecución relanzada: el enlace ya está bien.
        assert_eq!(
            enlace_estable(&enlace, &montaje1).unwrap(),
            Some(enlace.clone())
        );

        // Otra ventana abierta con la misma AppImage: no se le quita el enlace.
        assert_eq!(enlace_estable(&enlace, &montaje2).unwrap(), None);
        assert_eq!(fs::read_link(&enlace).unwrap(), montaje1);

        // La ejecución anterior ya cerró y su montaje desapareció.
        fs::remove_dir(&montaje1).unwrap();
        assert_eq!(
            enlace_estable(&enlace, &montaje2).unwrap(),
            Some(enlace.clone())
        );
        assert_eq!(fs::read_link(&enlace).unwrap(), montaje2);
    }

    #[test]
    fn la_carpeta_de_enlaces_se_arregla_o_se_busca_otra() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        fs::create_dir(&runtime).unwrap();

        // XDG_RUNTIME_DIR que no es privada: nada.
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(carpeta_de_enlaces(&runtime), None);
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();

        // Carpeta de una versión anterior con 775: se queda privada.
        let mnemos = runtime.join("mnemos");
        fs::create_dir(&mnemos).unwrap();
        fs::set_permissions(&mnemos, fs::Permissions::from_mode(0o775)).unwrap();
        assert_eq!(carpeta_de_enlaces(&runtime), Some(mnemos.clone()));
        assert_eq!(fs::metadata(&mnemos).unwrap().mode() & 0o777, 0o700);

        // Si `mnemos` es un enlace, no se sigue ni se cambia: se usa otra.
        fs::remove_dir(&mnemos).unwrap();
        let fuera = dir.path().join("fuera");
        fs::create_dir(&fuera).unwrap();
        fs::set_permissions(&fuera, fs::Permissions::from_mode(0o777)).unwrap();
        std::os::unix::fs::symlink(&fuera, &mnemos).unwrap();
        let otra = runtime.join("mnemos-gst");
        assert_eq!(carpeta_de_enlaces(&runtime), Some(otra.clone()));
        assert_eq!(fs::metadata(&fuera).unwrap().mode() & 0o777, 0o777);
        assert_eq!(fs::metadata(&otra).unwrap().mode() & 0o777, 0o700);

        // Si es un archivo, igual.
        fs::remove_file(&mnemos).unwrap();
        fs::write(&mnemos, b"").unwrap();
        assert_eq!(carpeta_de_enlaces(&runtime), Some(otra));

        // Si ningún nombre sirve, no hay enlace.
        fs::remove_dir(runtime.join("mnemos-gst")).unwrap();
        fs::write(runtime.join("mnemos-gst"), b"").unwrap();
        assert_eq!(carpeta_de_enlaces(&runtime), None);
    }
}
