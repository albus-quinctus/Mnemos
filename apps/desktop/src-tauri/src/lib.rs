mod acceso_directo;
mod albumes;
mod carpetas;
mod comprobar;
mod configuracion;
mod copiar;
mod copias;
mod desaparecidas;
mod diapositivas;
mod duplicados;
#[cfg(target_os = "linux")]
mod entorno_linux;
mod etiquetas;
mod explorar;
mod exportacion;
mod filtros;
mod lugares;
mod media;
mod metadatos;
mod movimiento;
mod organizacion;
mod papelera;
mod parecidas;
mod pilas;
mod portatil;
mod servidor_medios;
mod tiempos;
mod videos;
mod visionado;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use mnemos_core::thumbnails::{ThumbnailEvent, default_workers};
use mnemos_core::{
    EditSummary, ExportSize, ImportReport, Library, LibraryInfo, Month, PhotoDetails, Progreso,
    SearchFilters, SearchQuery, ThumbnailQueue, TimelineCursor, TimelinePage,
};
use mnemos_imaging::recipe::Geometry;
use serde::Serialize;
use tauri::http::{Method, StatusCode, header};
use tauri::{AppHandle, Emitter, Manager, State};

/// La biblioteca abierta. El protocolo `mnemos://` la consulta en cada petición.
#[derive(Default)]
struct OpenLibrary(Mutex<Option<Library>>);

/// La cola de miniaturas de la biblioteca abierta. Se para al cambiar de
/// biblioteca.
#[derive(Default)]
struct Thumbnails(Mutex<Option<Arc<ThumbnailQueue>>>);

/// La importación en marcha, si la hay. Guarda la señal para pararla.
#[derive(Default)]
struct Importacion(Mutex<Option<Arc<AtomicBool>>>);

/// Raíz del disco si la app se ejecuta en modo portátil (spec 005).
struct Portatil(Option<PathBuf>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
fn abrir_biblioteca(
    ruta: String,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<LibraryInfo, String> {
    let reloj = tiempos::empezar();
    let ruta = PathBuf::from(ruta);
    if ruta.join(".mnemos").is_dir() && !portatil::se_puede_escribir(&ruta) {
        return Err(format!(
            "No se puede escribir en {}. El disco está en solo lectura: macOS no \
             escribe en discos NTFS, y Windows o Linux montan así un disco con errores.",
            ruta.display()
        ));
    }
    let lib = Library::open(&ruta).map_err(error_de_apertura)?;
    // Copia diaria de la base (spec 022). Si falla, la biblioteca se abre igual.
    if let Err(err) = lib.daily_backup() {
        eprintln!("No se pudo guardar la copia diaria de la base: {err}");
    }
    let info = adoptar(lib, &app, &estado, &miniaturas)?;
    tiempos::biblioteca_abierta(reloj);
    Ok(info)
}

/// Lo que recibe la interfaz cuando la base está dañada: la pantalla de base
/// dañada (spec 022) se enseña en vez del mensaje.
const BASE_DANADA: &str = "base_danada";

fn error_de_apertura(e: mnemos_core::Error) -> String {
    match e {
        mnemos_core::Error::DatabaseDamaged(_) => BASE_DANADA.to_owned(),
        e => e.to_string(),
    }
}

/// Crea una biblioteca en la carpeta elegida y la abre.
#[tauri::command]
fn crear_biblioteca(
    ruta: String,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<LibraryInfo, String> {
    let reloj = tiempos::empezar();
    let lib = Library::create(&PathBuf::from(ruta)).map_err(|e| e.to_string())?;
    let info = adoptar(lib, &app, &estado, &miniaturas)?;
    tiempos::biblioteca_abierta(reloj);
    Ok(info)
}

/// Ruta de la última biblioteca abierta, si se recuerda. En modo portátil,
/// si no hay ninguna, la carpeta `MNEMOS/` del disco.
#[tauri::command]
fn ultima_biblioteca(app: AppHandle) -> Result<Option<String>, String> {
    let carpeta = carpeta_config(&app)?;
    let config = configuracion::Configuracion::leer(&carpeta);
    let raiz = app.state::<Portatil>().0.clone();
    let ruta = match (config.ultima_biblioteca, raiz) {
        (Some(ruta), Some(raiz)) => Some(portatil::resolver(&raiz, &ruta)),
        (None, Some(raiz)) => portatil::biblioteca_por_defecto(&raiz),
        (ruta, None) => ruta,
    };
    Ok(ruta.map(|ruta| ruta.display().to_string()))
}

/// Deja `lib` como biblioteca activa, arranca sus miniaturas y la recuerda.
fn adoptar(
    lib: Library,
    app: &AppHandle,
    estado: &OpenLibrary,
    miniaturas: &Thumbnails,
) -> Result<LibraryInfo, String> {
    let info = lib.info().map_err(|e| e.to_string())?;
    let root = lib.root().to_path_buf();
    // Primero se paran las colas anteriores, para no mezclar bibliotecas.
    lock(&miniaturas.0).take();
    lugares::cancelar(app);
    // Copias de visionado a medias de una sesión anterior (spec 031).
    lib.clean_partial_viewing();
    *lock(&estado.0) = Some(lib);
    start_thumbnails(app, &root, miniaturas)?;
    pilas::agrupar_al_abrir(app, &root);
    metadatos::leer_metadatos_pendientes(app, &root);
    lugares::procesar_lugares(app, &root);
    recordar(app, &root);
    Ok(info)
}

fn carpeta_config(app: &AppHandle) -> Result<PathBuf, String> {
    match &app.state::<Portatil>().0 {
        Some(raiz) => Ok(portatil::carpeta_config(raiz)),
        None => app.path().app_config_dir().map_err(|e| e.to_string()),
    }
}

/// Guarda la biblioteca como la última abierta. Si falla, la biblioteca sigue
/// abierta: solo se pierde el recuerdo para el próximo arranque.
fn recordar(app: &AppHandle, root: &Path) {
    let ruta = match &app.state::<Portatil>().0 {
        Some(raiz) => portatil::para_guardar(raiz, root),
        None => root.to_owned(),
    };
    if let Err(e) = cambiar_config(app, |config| config.ultima_biblioteca = Some(ruta)) {
        eprintln!("{e}");
    }
}

/// Cambia un campo de la configuración sin perder los demás.
fn cambiar_config(
    app: &AppHandle,
    cambio: impl FnOnce(&mut configuracion::Configuracion),
) -> Result<(), String> {
    let carpeta = carpeta_config(app)?;
    configuracion::Configuracion::cambiar(&carpeta, cambio)
        .map_err(|e| format!("no se pudo guardar la configuración: {e}"))
}

/// Alterna la pantalla completa de la ventana (spec 013, tecla F11) y
/// devuelve el estado pedido. En Wayland el compositor la concede después, así
/// que `is_fullscreen` justo ahora aún daría el anterior; el interruptor de
/// Ajustes vuelve a preguntar con `pantalla_completa` al abrirse.
#[tauri::command]
fn alternar_pantalla_completa(window: tauri::WebviewWindow) -> Result<bool, String> {
    let ahora = window.is_fullscreen().map_err(|e| e.to_string())?;
    window
        .set_fullscreen(!ahora)
        .map_err(|e| format!("no se pudo cambiar la pantalla completa: {e}"))?;
    Ok(!ahora)
}

/// ¿Está la ventana en pantalla completa? Para el interruptor de Ajustes.
#[tauri::command]
fn pantalla_completa(window: tauri::WebviewWindow) -> Result<bool, String> {
    window.is_fullscreen().map_err(|e| e.to_string())
}

/// Cambia el tema de la interfaz (spec 013): ajusta el tema nativo de la
/// ventana y lo guarda para el próximo arranque. La página ya lo ha aplicado.
#[tauri::command]
fn poner_tema(
    app: AppHandle,
    window: tauri::WebviewWindow,
    tema: configuracion::Tema,
) -> Result<(), String> {
    // Si el sistema no admite cambiar el tema nativo, la página sigue bien.
    let _ = window.set_theme(tema.nativo());
    pintar_fondo(&window, tema);
    cambiar_config(&app, |config| config.tema = tema)
}

/// Pone en la ventana y en el WebView el color de fondo del tema: es lo que se
/// ve antes de que la página pinte y en los huecos al redimensionar. Con
/// `Sistema` se pregunta a la ventana por la preferencia del equipo.
fn pintar_fondo(window: &tauri::WebviewWindow, tema: configuracion::Tema) {
    let sistema_oscuro = window.theme().is_ok_and(|t| t == tauri::Theme::Dark);
    // Si no se puede, queda el fondo por defecto.
    let _ = window.set_background_color(Some(tema.color_fondo(sistema_oscuro)));
}

/// Velocidad y orden del pase de diapositivas guardados (spec 028). Sin
/// configuración, 5 segundos y en orden.
#[tauri::command]
fn ajustes_diapositivas(app: AppHandle) -> Result<configuracion::Diapositivas, String> {
    let carpeta = carpeta_config(&app)?;
    Ok(configuracion::Configuracion::leer(&carpeta).diapositivas)
}

/// Guarda la velocidad (3, 5 o 10 segundos; otro valor se guarda como 5) y el
/// orden del pase para el próximo arranque. Devuelve lo que se ha guardado.
#[tauri::command]
fn guardar_diapositivas(
    app: AppHandle,
    segundos: u8,
    aleatorio: bool,
) -> Result<configuracion::Diapositivas, String> {
    let pase = configuracion::Diapositivas::nuevos(segundos, aleatorio);
    cambiar_config(&app, |config| config.diapositivas = pase)?;
    Ok(pase)
}

/// Arranca la cola de miniaturas y le pasa en segundo plano las que faltan:
/// buscarlas obliga a mirar el disco foto a foto. Antes, una sola vez por
/// biblioteca, se relee el EXIF de las fotos con un EXIF dañado (decisión
/// 010); si alguna recibe coordenadas, se procesa la cola de lugares. Con el
/// registro de tiempos (spec 030), el mismo hilo se queda después mirando
/// cuántas se hacen.
fn start_thumbnails(app: &AppHandle, root: &Path, miniaturas: &Thumbnails) -> Result<(), String> {
    let emitter = app.clone();
    let queue = ThumbnailQueue::start(root, default_workers(), move |event| {
        let _ = emitter.emit("miniaturas", event);
    })
    .map(Arc::new)
    .map_err(|e| e.to_string())?;
    *lock(&miniaturas.0) = Some(Arc::clone(&queue));
    let root = root.to_owned();
    let app = app.clone();
    std::thread::spawn(move || {
        match metadatos::exif_y_miniaturas(&root) {
            Ok((informe, jobs)) => {
                queue.push(jobs);
                metadatos::avisar(&app, informe.updated);
                let abierta = lock(&app.state::<OpenLibrary>().0)
                    .as_ref()
                    .is_some_and(|lib| lib.root() == root);
                if informe.located > 0 && abierta {
                    lugares::procesar_lugares(&app, &root);
                }
            }
            Err(e) => eprintln!("no se pudieron buscar las miniaturas que faltan: {e}"),
        }
        // Si entretanto se abrió otra biblioteca, esta es la última referencia
        // y la cola se para aquí. La vigilancia solo guarda una referencia
        // débil, para no retenerla.
        let cola = Arc::downgrade(&queue);
        drop(queue);
        if tiempos::activo() {
            tiempos::vigilar_cola(&cola);
        }
    });
    Ok(())
}

/// Adelanta las miniaturas de las fotos que se ven en pantalla. Las que no
/// están en la cola (por ejemplo, una que estaba a medias y se ha borrado al
/// servirla) se añaden.
#[tauri::command(async)]
fn priorizar_miniaturas(
    ids: Vec<i64>,
    miniaturas: State<'_, Thumbnails>,
    estado: State<'_, OpenLibrary>,
) {
    // La cola se toca sin soltar la biblioteca: al ser asíncrono, se podría
    // cambiar de biblioteca entre medias y dar a la cola nueva trabajos de la
    // anterior. El orden es siempre biblioteca y luego cola; nadie toma la
    // biblioteca teniendo la cola.
    let _ = with_library(&estado, |lib| {
        let faltan: mnemos_core::Result<Vec<_>> =
            ids.iter().map(|&id| lib.pending_thumbnail(id)).collect();
        if let Some(queue) = lock(&miniaturas.0).as_ref() {
            // Aunque falle la consulta, lo que ya está en la cola pasa delante.
            queue.push(faltan.unwrap_or_default().into_iter().flatten());
            queue.prioritize(&ids);
        }
        Ok(())
    });
}

/// Vídeos sin miniatura (spec 019). Los genera la interfaz, que es la que
/// sabe descodificar vídeo.
#[tauri::command]
fn miniaturas_video_pendientes(
    limite: u32,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<i64>, String> {
    with_library(&estado, |lib| lib.pending_video_thumbnails(limite))
}

/// Guarda la miniatura JPEG que la interfaz ha sacado de un vídeo. El JPEG
/// llega como cuerpo binario y el id en la cabecera `id`. Avisa a la
/// cuadrícula con el mismo evento que la cola de miniaturas.
#[tauri::command]
fn guardar_miniatura_video(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
    estado: State<'_, OpenLibrary>,
) -> Result<(), String> {
    let id: i64 = request
        .headers()
        .get("id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or("falta el id del vídeo")?;
    let tauri::ipc::InvokeBody::Raw(jpeg) = request.body() else {
        return Err("la miniatura debe llegar en binario".into());
    };
    let copias = with_library(&estado, |lib| lib.save_video_thumbnail(id, jpeg))?
        .ok_or("no es un vídeo de la biblioteca")?;
    let _ = app.emit("miniaturas", ThumbnailEvent::Ready { photo_ids: copias });
    Ok(())
}

/// El visor ha visto un vídeo atascado y lo ha reabierto, o se ha rendido.
/// Solo se escribe con `MNEMOS_REGISTRO_VIDEO`.
#[tauri::command]
fn registro_video_visor(id: i64, mensaje: String) {
    if registro_video() {
        eprintln!("MNEMOS vídeo {id}: {mensaje}");
    }
}

/// La interfaz no ha podido sacar la miniatura de un vídeo (códec que este
/// equipo no entiende, archivo dañado…). Solo avisa a la cuadrícula: no se
/// anota, y se vuelve a intentar en la siguiente sesión.
#[tauri::command]
fn miniatura_video_fallida(
    app: AppHandle,
    id: i64,
    motivo: String,
    estado: State<'_, OpenLibrary>,
) -> Result<(), String> {
    if registro_video() {
        eprintln!("MNEMOS vídeo {id}: miniatura fallida: {motivo}");
    }
    let copias = with_library(&estado, |lib| lib.video_copies(id))?;
    let _ = app.emit(
        "miniaturas",
        ThumbnailEvent::Failed {
            photo_ids: copias,
            message: motivo,
        },
    );
    Ok(())
}

/// Ejecuta `f` con la biblioteca abierta, o falla si no hay ninguna.
fn with_library<T>(
    estado: &OpenLibrary,
    f: impl FnOnce(&Library) -> mnemos_core::Result<T>,
) -> Result<T, String> {
    let guard = lock(&estado.0);
    let lib = guard.as_ref().ok_or("no hay ninguna biblioteca abierta")?;
    f(lib).map_err(|e| e.to_string())
}

/// Como `with_library`, para las operaciones que escriben en una transacción.
fn with_library_mut<T>(
    estado: &OpenLibrary,
    f: impl FnOnce(&mut Library) -> mnemos_core::Result<T>,
) -> Result<T, String> {
    let mut guard = lock(&estado.0);
    let lib = guard.as_mut().ok_or("no hay ninguna biblioteca abierta")?;
    f(lib).map_err(|e| e.to_string())
}

/// Meses con fotos y cuántas tiene cada uno, del más reciente al más antiguo.
#[tauri::command(async)]
fn meses(estado: State<'_, OpenLibrary>) -> Result<Vec<Month>, String> {
    with_library(&estado, Library::timeline_months)
}

/// Página de fotos para la cuadrícula, a partir de `despues` o desde la más
/// reciente.
#[tauri::command(async)]
fn fotos(
    despues: Option<TimelineCursor>,
    limite: u32,
    estado: State<'_, OpenLibrary>,
) -> Result<TimelinePage, String> {
    let reloj = tiempos::empezar();
    let pagina = with_library(&estado, |lib| lib.timeline_page(despues, limite))?;
    tiempos::pagina_servida(reloj, pagina.photos.len());
    Ok(pagina)
}

/// Meses con resultados para `texto` y cuántos tiene cada uno (spec 003).
#[tauri::command(async)]
fn buscar_meses(
    texto: String,
    filtros: Option<SearchFilters>,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<Month>, String> {
    let mut consulta = SearchQuery::parse(&texto);
    consulta.filters = filtros.unwrap_or_default();
    with_library(&estado, |lib| lib.search_months(&consulta))
}

/// Página de resultados para `texto`, con el mismo cursor que `fotos`.
#[tauri::command(async)]
fn buscar_fotos(
    texto: String,
    filtros: Option<SearchFilters>,
    despues: Option<TimelineCursor>,
    limite: u32,
    estado: State<'_, OpenLibrary>,
) -> Result<TimelinePage, String> {
    let reloj = tiempos::empezar();
    let mut consulta = SearchQuery::parse(&texto);
    consulta.filters = filtros.unwrap_or_default();
    let pagina = with_library(&estado, |lib| lib.search_page(&consulta, despues, limite))?;
    tiempos::pagina_servida(reloj, pagina.photos.len());
    Ok(pagina)
}

/// Detalles de una foto para el panel del visor.
#[tauri::command]
fn detalles(id: i64, estado: State<'_, OpenLibrary>) -> Result<Option<PhotoDetails>, String> {
    with_library(&estado, |lib| lib.photo_details(id))
}

/// Datos de cámara del EXIF de una foto (spec 011), o `None` si no tiene. Es
/// asíncrono para leer el disco fuera del hilo de la interfaz, y el archivo se
/// lee sin bloquear la biblioteca.
#[tauri::command]
async fn camara(
    id: i64,
    estado: State<'_, OpenLibrary>,
) -> Result<Option<mnemos_imaging::CameraInfo>, String> {
    let ruta = with_library(&estado, |lib| {
        Ok(lib
            .photo_media(id)?
            .map(|media| media.rel_path.to_path(lib.root())))
    })?;
    Ok(ruta.and_then(|ruta| mnemos_imaging::camera_info(&ruta)))
}

/// Pone a mano la fecha de captura (`AAAA-MM-DD hh:mm[:ss]`, hora local).
/// Devuelve `false` si la foto ya no existe.
#[tauri::command]
fn poner_fecha(id: i64, fecha: String, estado: State<'_, OpenLibrary>) -> Result<bool, String> {
    with_library(&estado, |lib| lib.set_manual_taken(id, &fecha))
}

/// Quita la fecha a mano y vuelve a la automática.
#[tauri::command]
fn quitar_fecha_manual(id: i64, estado: State<'_, OpenLibrary>) -> Result<bool, String> {
    with_library(&estado, |lib| lib.clear_manual_taken(id))
}

/// Versiones guardadas de la foto `id` para la sección «Ediciones» del
/// visor (spec 009).
#[tauri::command]
fn ediciones(id: i64, estado: State<'_, OpenLibrary>) -> Result<EditSummary, String> {
    with_library(&estado, |lib| lib.edit_summary(id))
}

/// «Guardar como original»: añade una versión con `geometria` a la receta y
/// la hace actual. Devuelve su número. El archivo original no se toca.
#[tauri::command]
fn guardar_edicion(
    id: i64,
    geometria: Geometry,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<u32, String> {
    let version = with_library_mut(&estado, |lib| lib.save_edit(id, geometria))?;
    encolar_miniatura(&estado, &miniaturas, id);
    Ok(version)
}

/// «Guardar como copia»: crea junto al original una foto nueva con
/// `geometria` aplicada y devuelve su id. Generar la copia a tamaño completo
/// lleva tiempo, así que se hace con una conexión propia, sin bloquear la
/// biblioteca abierta.
#[tauri::command(async)]
fn guardar_copia(
    id: i64,
    geometria: Geometry,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<i64, String> {
    let root = with_library(&estado, |lib| Ok(lib.root().to_path_buf()))?;
    let copia = Library::open(&root)
        .and_then(|mut lib| lib.save_edit_as_copy(id, &geometria))
        .map_err(|e| e.to_string())?;
    encolar_miniatura(&estado, &miniaturas, copia);
    Ok(copia)
}

/// Muestra la versión `version` de la foto `id`, o el original si es `None`
/// («Volver al original»). No borra ninguna versión.
#[tauri::command]
fn elegir_version(
    id: i64,
    version: Option<u32>,
    estado: State<'_, OpenLibrary>,
    miniaturas: State<'_, Thumbnails>,
) -> Result<(), String> {
    with_library_mut(&estado, |lib| lib.set_edit_version(id, version))?;
    encolar_miniatura(&estado, &miniaturas, id);
    Ok(())
}

/// Pone delante en la cola la miniatura que le falte a la foto `id` para lo
/// que se ve de ella. La cuadrícula la recibe con el evento `miniaturas`.
fn encolar_miniatura(estado: &OpenLibrary, miniaturas: &Thumbnails, id: i64) {
    let Some(queue) = lock(&miniaturas.0).clone() else {
        return;
    };
    match with_library(estado, |lib| lib.pending_thumbnail(id)) {
        Ok(Some(job)) => {
            queue.push([job]);
            queue.prioritize(&[id]);
        }
        Ok(None) => {}
        Err(e) => eprintln!("no se pudo encolar la miniatura de la foto {id}: {e}"),
    }
}

/// Exporta la foto `id` a la carpeta `carpeta` (spec 008) y devuelve la ruta
/// del archivo creado. La biblioteca solo se bloquea para traducir el id: la
/// copia o la reducción se hacen fuera, en un hilo aparte.
#[tauri::command(async)]
fn exportar(
    id: i64,
    carpeta: String,
    tamano: ExportSize,
    incluir_movimiento: Option<bool>,
    estado: State<'_, OpenLibrary>,
) -> Result<String, String> {
    let (root, media, movimiento) = with_library(&estado, |lib| {
        let media = lib
            .photo_media(id)?
            .ok_or(mnemos_core::Error::PhotoNotFound(id))?;
        // Sin el argumento, solo la foto, como antes de la spec 025.
        let movimiento = if incluir_movimiento.unwrap_or(false) {
            lib.motion_media(id)?
        } else {
            None
        };
        Ok((lib.root().to_path_buf(), media, movimiento))
    })?;
    let carpeta = Path::new(&carpeta);
    let ruta =
        mnemos_core::export::export(&root, &media, carpeta, tamano).map_err(|e| e.to_string())?;
    if let Some(movimiento) = &movimiento {
        mnemos_core::export::export_motion(&root, &media, movimiento, carpeta)
            .map_err(|e| e.to_string())?;
    }
    Ok(ruta.display().to_string())
}

/// Lo que la interfaz recibe sobre una importación. `estado` puede ser
/// `en_curso`, `terminada`, `cancelada` o `fallida`.
#[derive(Serialize, Clone, Default)]
struct EventoImportacion {
    estado: &'static str,
    total: u64,
    procesadas: u64,
    copiadas: u64,
    /// De las copiadas, cuántas son vídeos (spec 019).
    videos: u64,
    duplicadas: u64,
    /// Ya estaban en la biblioteca, pero en la Papelera (spec 015).
    en_papelera: u64,
    errores: usize,
    mensaje: Option<String>,
}

impl EventoImportacion {
    fn en_curso(progreso: Progreso, parcial: &ImportReport) -> Self {
        Self {
            estado: "en_curso",
            total: progreso.total,
            procesadas: progreso.procesadas,
            copiadas: parcial.copied,
            videos: parcial.videos,
            duplicadas: parcial.duplicates,
            en_papelera: parcial.in_trash,
            errores: parcial.errors.len(),
            mensaje: None,
        }
    }

    fn final_de(informe: &ImportReport) -> Self {
        Self {
            estado: if informe.cancelled {
                "cancelada"
            } else {
                "terminada"
            },
            copiadas: informe.copied,
            videos: informe.videos,
            duplicadas: informe.duplicates,
            en_papelera: informe.in_trash,
            errores: informe.errors.len(),
            ..Self::default()
        }
    }

    fn fallida(mensaje: String) -> Self {
        Self {
            estado: "fallida",
            mensaje: Some(mensaje),
            ..Self::default()
        }
    }
}

/// Importa `origen` a la biblioteca de `root` desde una conexión propia, para
/// no bloquear la biblioteca abierta mientras se copia.
fn ejecutar_importacion(
    app: &AppHandle,
    root: &Path,
    origen: &Path,
    cancelar: &AtomicBool,
) -> Result<ImportReport, String> {
    let mut lib = Library::open(root).map_err(|e| e.to_string())?;
    let informe = lib
        .import_from_with(origen, cancelar, |progreso, parcial| {
            let _ = app.emit(
                "importacion",
                EventoImportacion::en_curso(progreso, parcial),
            );
        })
        .map_err(|e| e.to_string())?;
    // Las fotos nuevas aún no tienen miniatura: se encolan.
    let queue = lock(&app.state::<Thumbnails>().0).clone();
    if let Some(queue) = queue {
        match lib.pending_thumbnails() {
            Ok(jobs) => queue.push(jobs),
            Err(e) => eprintln!("no se pudieron encolar las miniaturas nuevas: {e}"),
        }
    }
    Ok(informe)
}

/// Inicia la importación de `origen` en segundo plano. Los avances llegan como
/// eventos `importacion`; solo puede haber una a la vez.
#[tauri::command]
fn importar(
    origen: String,
    app: AppHandle,
    estado: State<'_, OpenLibrary>,
    importacion: State<'_, Importacion>,
) -> Result<(), String> {
    let root = with_library(&estado, |lib| Ok(lib.root().to_path_buf()))?;
    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let mut activa = lock(&importacion.0);
        if activa.is_some() {
            return Err("ya hay una importación en marcha".to_owned());
        }
        *activa = Some(Arc::clone(&cancelar));
    }
    let emisor = app.clone();
    let root_lugares = root.clone();
    std::thread::spawn(move || {
        let resultado = ejecutar_importacion(&emisor, &root, Path::new(&origen), &cancelar);
        let evento = match resultado {
            Ok(informe) => EventoImportacion::final_de(&informe),
            Err(mensaje) => EventoImportacion::fallida(mensaje),
        };
        let _ = emisor.emit("importacion", evento);
        lock(&emisor.state::<Importacion>().0).take();
        // Las fotos nuevas pueden traer coordenadas.
        lugares::procesar_lugares(&emisor, &root_lugares);
    });
    Ok(())
}

/// Pide parar la importación en marcha. Lo ya copiado se conserva.
#[tauri::command]
fn cancelar_importacion(importacion: State<'_, Importacion>) {
    if let Some(cancelar) = lock(&importacion.0).as_ref() {
        cancelar.store(true, Ordering::Relaxed);
    }
}

/// Con `MNEMOS_REGISTRO_VIDEO` en el entorno, cada petición de vídeo y cada
/// miniatura de vídeo fallida se escriben en la salida de errores, para
/// diagnosticar por qué el motor web no reproduce un vídeo.
fn registro_video() -> bool {
    static ACTIVO: OnceLock<bool> = OnceLock::new();
    *ACTIVO.get_or_init(|| std::env::var_os("MNEMOS_REGISTRO_VIDEO").is_some())
}

/// Atiende `mnemos://localhost/miniatura/<id>`, `…/foto/<id>`, `…/original/<id>`,
/// `…/video/<id>`, `…/movimiento/<id>` (spec 025) y `…/visionado/<id>` (spec 031).
fn serve(
    app: &AppHandle,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    if request.method() != Method::GET {
        if registro_video() {
            eprintln!(
                "MNEMOS petición {} {} -> 405",
                request.method(),
                request.uri().path()
            );
        }
        return media::status(StatusCode::METHOD_NOT_ALLOWED);
    }
    let Some((kind, id)) = media::parse(request.uri().path()) else {
        return media::status(StatusCode::NOT_FOUND);
    };
    // Solo se bloquea la biblioteca para traducir el id; los archivos se leen
    // fuera del bloqueo.
    let found = {
        let state = app.state::<OpenLibrary>();
        let guard = lock(&state.0);
        guard.as_ref().map(|lib| {
            let clip = if kind == media::Kind::Motion {
                lib.embedded_clip(id)
            } else {
                Ok(None)
            };
            (lib.root().to_path_buf(), lib.photo_media(id), clip)
        })
    };
    let (found, clip) = match found {
        Some((root, media, Ok(clip))) => (Some((root, media)), clip),
        Some((_, _, Err(_))) => return media::status(StatusCode::INTERNAL_SERVER_ERROR),
        None => (None, None),
    };
    let (root, media) = match found {
        Some((root, Ok(Some(media)))) => (root, media),
        Some((_, Err(_))) => return media::status(StatusCode::INTERNAL_SERVER_ERROR),
        _ => return media::status(StatusCode::NOT_FOUND),
    };
    let Some((kind, media)) = visionado::como_video(kind, media) else {
        return media::status(StatusCode::NOT_FOUND);
    };
    if matches!(kind, media::Kind::Video | media::Kind::Motion) {
        let range = request
            .headers()
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok());
        let origin = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok());
        return responder_video(app, kind, id, &root, &media, clip, range, origin, false).respuesta;
    }
    let if_none_match = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok());
    media::respond(&root, kind, &media, if_none_match)
}

/// El servidor de desarrollo (`build.devUrl`), que solo vale en depuración.
fn dev_origin(app: &AppHandle) -> Option<String> {
    if cfg!(debug_assertions) {
        app.config()
            .build
            .dev_url
            .as_ref()
            .map(|url| url.origin().ascii_serialization())
    } else {
        None
    }
}

/// Responde con el trozo de vídeo o de clip que se pide, con el origen
/// permitido. Lo usan `mnemos://` (`flujo` falso: trozos de 4 MiB en
/// memoria) y el servidor local (`flujo` cierto: el rango entero, copiado
/// del archivo al enviarlo; decisión 013).
#[allow(clippy::too_many_arguments)]
fn responder_video(
    app: &AppHandle,
    kind: media::Kind,
    id: i64,
    root: &Path,
    media: &mnemos_core::PhotoMedia,
    clip: Option<(u64, u64)>,
    range: Option<&str>,
    origin: Option<&str>,
    flujo: bool,
) -> servidor_medios::Salida {
    let path = media.rel_path.to_path(root);
    let mut salida: servidor_medios::Salida = match (kind, clip, flujo) {
        // Una foto sin clip, o separada de él (`live_manual`).
        (media::Kind::Motion, None, _) => return media::status(StatusCode::NOT_FOUND).into(),
        (media::Kind::Video, _, false) => media::respond_video(&path, range).into(),
        (_, Some((offset, length)), false) => {
            media::respond_clip(&path, offset, length, range).into()
        }
        (_, clip, true) => {
            let window = match clip {
                Some((offset, length)) if kind == media::Kind::Motion => {
                    media::clip_window(&path, offset, length)
                }
                _ => media::video_window(&path),
            };
            match window {
                Ok(window) => {
                    let (respuesta, flujo) = media::stream_window(window, range);
                    servidor_medios::Salida { respuesta, flujo }
                }
                Err(code) => media::status(code).into(),
            }
        }
        _ => return media::status(StatusCode::NOT_FOUND).into(),
    };
    let response = &mut salida.respuesta;
    media::allow_origin(response, origin, dev_origin(app).as_deref());
    if registro_video() {
        let cabecera = |nombre| {
            response
                .headers()
                .get(nombre)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("-")
                .to_owned()
        };
        eprintln!(
            "MNEMOS vídeo {id}: Range {} Origin {} -> {} Content-Range {} Content-Length {} Content-Type {} Access-Control-Allow-Origin {}",
            range.unwrap_or("-"),
            origin.unwrap_or("-"),
            response.status(),
            cabecera(header::CONTENT_RANGE),
            cabecera(header::CONTENT_LENGTH),
            cabecera(header::CONTENT_TYPE),
            cabecera(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        );
    }
    salida
}

/// Localiza un vídeo o un clip en la biblioteca abierta y lo sirve. Es lo que
/// atiende el servidor local (decisión 013).
fn servir_video_local(
    app: &AppHandle,
    peticion: &servidor_medios::Peticion,
) -> servidor_medios::Salida {
    let kind = peticion.kind;
    let id = peticion.id;
    let found = {
        let state = app.state::<OpenLibrary>();
        let guard = lock(&state.0);
        guard.as_ref().map(|lib| {
            let clip = if kind == media::Kind::Motion {
                lib.embedded_clip(id)
            } else {
                Ok(None)
            };
            (lib.root().to_path_buf(), lib.photo_media(id), clip)
        })
    };
    let (root, media, clip) = match found {
        Some((root, Ok(Some(media)), Ok(clip))) => (root, media, clip),
        Some((_, Err(_), _) | (_, _, Err(_))) => {
            return media::status(StatusCode::INTERNAL_SERVER_ERROR).into();
        }
        _ => return media::status(StatusCode::NOT_FOUND).into(),
    };
    let Some((kind, media)) = visionado::como_video(kind, media) else {
        return media::status(StatusCode::NOT_FOUND).into();
    };
    responder_video(
        app,
        kind,
        id,
        &root,
        &media,
        clip,
        peticion.range.as_deref(),
        peticion.origin.as_deref(),
        true,
    )
}

/// Arranca el servidor local de vídeos. Si no puede, la interfaz sigue
/// pidiéndolos por `mnemos://`, que funciona en Windows y macOS.
fn iniciar_servidor_medios(app: &AppHandle) -> Option<servidor_medios::Servidor> {
    let handle = app.clone();
    let atender: Arc<servidor_medios::Atender> =
        Arc::new(move |peticion: &servidor_medios::Peticion| servir_video_local(&handle, peticion));
    match servidor_medios::Servidor::iniciar(atender, dev_origin(app)) {
        Ok(servidor) => {
            if registro_video() {
                let puerto = servidor.base().split('/').nth(2).unwrap_or("-");
                eprintln!("MNEMOS servidor local de vídeos en {puerto}");
            }
            Some(servidor)
        }
        Err(err) => {
            eprintln!("MNEMOS: no se puede arrancar el servidor local de vídeos: {err}");
            None
        }
    }
}

/// Crea la ventana principal. En modo portátil, los datos del WebView (caché,
/// almacenamiento local) se guardan en el disco y no en el perfil del usuario.
/// El tema elegido en Ajustes se aplica antes de cargar la página y de enseñar
/// la ventana (spec 013).
fn crear_ventana(
    app: &AppHandle,
    raiz: Option<&Path>,
    medios: Option<&servidor_medios::Servidor>,
) -> tauri::Result<()> {
    let tema = carpeta_config(app)
        .map(|carpeta| configuracion::Configuracion::leer(&carpeta).tema)
        .unwrap_or_default();
    let origen_dev = dev_origin(app);
    let mut ventana = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
        // Nada de páginas ajenas en la ventana (ni la clave de los vídeos).
        .on_navigation(move |url| media::allowed_navigation(url, origen_dev.as_deref()))
        .title("MNEMOS")
        .inner_size(1200.0, 800.0)
        .min_inner_size(640.0, 480.0)
        .theme(tema.nativo())
        // Se enseña ya con su color de fondo: si no, con el tema oscuro se ve
        // blanca unas décimas mientras carga la página.
        .visible(false);
    if let Some(guion) = tema.guion_inicial() {
        ventana = ventana.initialization_script(guion);
    }
    if let Some(medios) = medios {
        ventana = ventana.initialization_script(medios.guion_inicial());
    }
    if let Some(raiz) = raiz {
        ventana = ventana.data_directory(portatil::carpeta_webview(raiz));
    }
    let ventana = ventana.build()?;
    pintar_fondo(&ventana, tema);
    ventana.show()?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tiempos::marcar_arranque();
    // Antes que nada: puede volver a ejecutar la app con otro entorno.
    #[cfg(target_os = "linux")]
    entorno_linux::preparar();
    let raiz = portatil::raiz();
    tauri::Builder::default()
        .setup(|app| {
            if registro_video() {
                #[cfg(target_os = "linux")]
                let decodificacion = entorno_linux::decodificacion_video();
                #[cfg(not(target_os = "linux"))]
                let decodificacion = "la decide el motor web del sistema";
                eprintln!("MNEMOS vídeo: decodificación: {decodificacion}");
            }
            let raiz = app.state::<Portatil>().0.clone();
            let medios = iniciar_servidor_medios(app.handle());
            crear_ventana(app.handle(), raiz.as_deref(), medios.as_ref())?;
            acceso_directo::corregir_al_arrancar(raiz.as_deref());
            Ok(())
        })
        .manage(Portatil(raiz))
        .manage(OpenLibrary::default())
        .manage(Thumbnails::default())
        .manage(Importacion::default())
        .manage(papelera::Borrado::default())
        .manage(exportacion::Exportacion::default())
        .manage(comprobar::Comprobacion::default())
        .manage(lugares::Lugares::default())
        .manage(parecidas::Parecidas::default())
        .manage(movimiento::ClipsTemporales::default())
        .manage(visionado::Visionado::default())
        .plugin(tauri_plugin_dialog::init())
        // Solo desde Rust (spec 020): ningún permiso suyo en `capabilities/`.
        .plugin(tauri_plugin_clipboard_manager::init())
        .register_asynchronous_uri_scheme_protocol("mnemos", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            // Decodificar un RAW o un TIFF lleva tiempo: fuera del hilo de la interfaz.
            std::thread::spawn(move || responder.respond(serve(&app, &request)));
        })
        .invoke_handler(tauri::generate_handler![
            abrir_biblioteca,
            comprobar::comprobacion_estado,
            comprobar::comprobar,
            comprobar::cancelar_comprobacion,
            visionado::visionado_disponible,
            visionado::hay_visionado,
            visionado::preparar_visionado,
            visionado::cancelar_visionado,
            visionado::uso_visionado,
            visionado::borrar_visionado,
            visionado::miniatura_con_ffmpeg,
            comprobar::incorporar_sobrantes,
            desaparecidas::olvidar_desaparecidas,
            copias::copias,
            copias::restaurar_copia,
            crear_biblioteca,
            ultima_biblioteca,
            meses,
            fotos,
            buscar_meses,
            buscar_fotos,
            detalles,
            camara,
            poner_fecha,
            quitar_fecha_manual,
            exportar,
            ediciones,
            guardar_edicion,
            guardar_copia,
            elegir_version,
            priorizar_miniaturas,
            miniaturas_video_pendientes,
            guardar_miniatura_video,
            miniatura_video_fallida,
            registro_video_visor,
            videos::datos_video,
            videos::abrir_con_otra_aplicacion,
            movimiento::separar_movimiento,
            movimiento::deshacer_movimiento,
            movimiento::datos_movimiento,
            movimiento::abrir_movimiento_fuera,
            importar,
            cancelar_importacion,
            exportacion::exportar_varias,
            exportacion::cancelar_exportacion,
            copiar::copiar_imagen,
            copiar::descargar,
            copiar::descargar_varias,
            copiar::guardar_como,
            copiar::carpeta_inicial,
            copiar::mostrar_en_carpeta,
            poner_tema,
            ajustes_diapositivas,
            guardar_diapositivas,
            alternar_pantalla_completa,
            pantalla_completa,
            acceso_directo::acceso_directo_estado,
            acceso_directo::crear_acceso_directo,
            acceso_directo::quitar_acceso_directo,
            duplicados::duplicados_resumen,
            duplicados::duplicados_grupos,
            duplicados::copias_identicas,
            parecidas::parecidas_estado,
            parecidas::parecidas_calcular,
            parecidas::parecidas_cancelar,
            parecidas::parecidas_grupos,
            parecidas::parecidas_descartar,
            parecidas::parecidas_restaurar,
            organizacion::vista_meses,
            organizacion::vista_fotos,
            organizacion::marcar_favoritos,
            organizacion::archivar,
            organizacion::seleccionar_todo,
            organizacion::seleccionar_dia,
            organizacion::seleccionar_rango,
            organizacion::titulos_dia,
            organizacion::poner_titulo_dia,
            albumes::albumes,
            albumes::album,
            albumes::crear_album,
            albumes::renombrar_album,
            albumes::eliminar_album,
            albumes::anadir_a_album,
            albumes::quitar_de_album,
            papelera::enviar_a_papelera,
            papelera::restaurar,
            papelera::eliminar_para_siempre,
            papelera::vaciar_papelera,
            papelera::vaciado_automatico,
            etiquetas::etiquetas,
            etiquetas::crear_etiqueta,
            etiquetas::renombrar_etiqueta,
            etiquetas::unir_etiquetas,
            etiquetas::borrar_etiqueta,
            etiquetas::poner_etiqueta,
            etiquetas::quitar_etiqueta,
            etiquetas::etiquetas_de_foto,
            etiquetas::uso_etiquetas,
            explorar::explorar,
            lugares::lugares,
            lugares::lugar_de_foto,
            lugares::estado_trabajos,
            pilas::apilar,
            pilas::desapilar,
            pilas::usar_como_portada,
            pilas::pila,
            pilas::deshacer_pila,
            pilas::deshacer_movidas,
            pilas::recuento_pila,
            filtros::opciones_filtros,
            carpetas::arbol_carpetas,
            diapositivas::diapositivas,
            diapositivas::diapositivas_busqueda,
            tiempos::registro_tiempos,
            tiempos::anotar_tiempo
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar MNEMOS")
        .run(|app, evento| {
            if let tauri::RunEvent::Exit = evento {
                lugares::cancelar(app);
                app.state::<movimiento::ClipsTemporales>().limpiar();
            }
        });
}

#[cfg(test)]
mod pruebas_apertura {
    use super::*;

    #[test]
    fn la_base_danada_llega_a_la_interfaz_como_marca() {
        let danada = mnemos_core::Error::DatabaseDamaged(PathBuf::from("mnemos.db"));
        assert_eq!(error_de_apertura(danada), BASE_DANADA);
        let otro = mnemos_core::Error::NotALibrary(PathBuf::from("/x"));
        assert_eq!(
            error_de_apertura(otro),
            "no hay ninguna biblioteca de MNEMOS en /x"
        );
    }
}
