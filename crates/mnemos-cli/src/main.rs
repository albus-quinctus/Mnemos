//! `mnemos`: herramienta de línea de órdenes para gestionar bibliotecas.
//!
//! Todo nombre o ruta que sale de la biblioteca o de un archivo se imprime
//! con [`mostrar`]: un nombre con secuencias de escape no altera la terminal.

use std::borrow::Cow;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod vista_previa;

use mnemos_core::duplicates::MAX_GROUPS_PAGE;
use mnemos_core::similar::{DEFAULT_MAX_DISTANCE, MAX_DISTANCE, MAX_SIMILAR_PAGE};
use mnemos_core::{
    BackupInfo, BackupKind, DeleteReport, FileError, ForgetReport, ImportReport, IndexReport,
    JobProgress, JobStop, Library, LibraryInfo, Result, ThumbnailReport, VerifyOptions,
    VerifyProgress, VerifyReport, list_backups, restore_backup,
};

const USAGE: &str = "Uso:
  mnemos init <biblioteca>            Crea una biblioteca vacía
  mnemos info <biblioteca>            Muestra el resumen de la biblioteca
  mnemos index <biblioteca>           Registra las fotos que hay en Originales/
  mnemos import <biblioteca> <origen> Copia las fotos de <origen> a la biblioteca
  mnemos verificar <biblioteca> [--de-nuevo]
                                      Lee los originales y busca archivos dañados, que
                                      faltan o que sobran (no cambia nada). Continúa la
                                      comprobación a medias salvo con --de-nuevo
  mnemos lugares <biblioteca>         Calcula el lugar de cada foto con coordenadas (sin
                                      conexión; continúa donde se quedó)
  mnemos miniaturas <biblioteca>      Genera las miniaturas que faltan
  mnemos duplicados <biblioteca>      Lista las fotos repetidas (no borra nada)
  mnemos parecidas <biblioteca> [--distancia N]
                                      Lista las fotos parecidas (no borra nada). N de 0
                                      a 16 bits; por defecto 8
  mnemos etiquetas <biblioteca>       Lista las etiquetas y cuántas fotos tienen
  mnemos papelera <biblioteca>        Lista la papelera y cuándo se elimina cada foto
  mnemos papelera vaciar <biblioteca> [--confirmar]
                                      Elimina PARA SIEMPRE las fotos de la papelera
  mnemos olvidar <biblioteca> [--confirmar]
                                      Quita de la biblioteca las fotos que ya no están en
                                      el disco, con sus álbumes y etiquetas (no borra
                                      ningún archivo)
  mnemos copias <biblioteca>          Lista las copias de la base de datos
  mnemos restaurar <biblioteca> <copia> [--confirmar]
                                      Restaura la base desde una copia (sin --confirmar solo informa)
  mnemos vista-previa <raw> <destino.jpg>
                                      Guarda entera la vista previa JPEG del RAW (no lo
                                      modifica; no sobrescribe ni escribe en una biblioteca)
  mnemos vista-previa <carpeta> <carpeta-salida>
                                      Lo mismo con cada RAW de la carpeta, sin subcarpetas";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["init", lib] => Library::create(Path::new(lib)).and_then(|lib| print_info(&lib.info()?)),
        ["info", lib] => abrir(lib).and_then(|lib| print_info(&lib.info()?)),
        ["index", lib] => abrir(lib)
            .and_then(|mut lib| lib.index())
            .map(|r| print_index(&r)),
        ["import", lib, source] => abrir(lib)
            .and_then(|mut lib| lib.import_from(Path::new(source)))
            .map(|r| print_import(&r)),
        ["verificar", lib] => verify(lib, false),
        ["verificar", lib, "--de-nuevo"] => verify(lib, true),
        ["lugares", lib] => places(lib),
        ["miniaturas", lib] => abrir(lib)
            .and_then(|lib| lib.generate_thumbnails())
            .map(|r| print_thumbnails(&r)),
        ["duplicados", lib] => abrir(lib).and_then(|lib| print_duplicates(&lib)),
        ["parecidas", lib] => similar(lib, DEFAULT_MAX_DISTANCE),
        ["parecidas", lib, "--distancia", n] => match n.parse::<u32>() {
            Ok(n) if n <= MAX_DISTANCE => similar(lib, n),
            _ => {
                eprintln!("--distancia va de 0 a {MAX_DISTANCE}");
                return ExitCode::from(2);
            }
        },
        ["etiquetas", lib] => abrir(lib).and_then(|lib| print_tags(&lib)),
        ["papelera", "vaciar", lib] => empty_trash(Path::new(lib), false),
        ["papelera", "vaciar", lib, "--confirmar"] => empty_trash(Path::new(lib), true),
        ["olvidar", lib] => forget(Path::new(lib), false),
        ["olvidar", lib, "--confirmar"] => forget(Path::new(lib), true),
        ["copias", lib] => print_backups(Path::new(lib)),
        ["restaurar", lib, name] => restore(Path::new(lib), name, false),
        ["restaurar", lib, name, "--confirmar"] => restore(Path::new(lib), name, true),
        ["papelera", lib] => abrir(lib).and_then(|lib| print_trash(&lib)),
        ["vista-previa", origen, destino] => {
            return vista_previa::orden(Path::new(origen), Path::new(destino));
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        // La operación terminó, pero algunos archivos no se pudieron procesar.
        Ok(false) => ExitCode::FAILURE,
        Err(err @ mnemos_core::Error::DatabaseDamaged(_)) => {
            eprintln!("Error: {}.", mostrar(&err.to_string()));
            eprintln!(
                "Hay copias de la base en la carpeta .mnemos/copias/ de la biblioteca. \
                 MNEMOS no ha tocado la base dañada."
            );
            eprintln!(
                "Mira las copias con `mnemos copias <biblioteca>` y restaura una con \
                 `mnemos restaurar <biblioteca> <copia>`."
            );
            ExitCode::from(3)
        }
        Err(err) => {
            eprintln!("Error: {}", mostrar(&err.to_string()));
            ExitCode::FAILURE
        }
    }
}

/// Abre la biblioteca y hace la copia diaria de la base si aún no hay copia
/// de hoy (spec 022). Si la copia falla, avisa y sigue.
fn abrir(ruta: impl AsRef<Path>) -> Result<Library> {
    let lib = Library::open(ruta.as_ref())?;
    if let Err(err) = lib.daily_backup() {
        eprintln!(
            "Aviso: no se pudo guardar la copia diaria de la base: {}",
            mostrar(&err.to_string())
        );
    }
    Ok(lib)
}

fn print_info(info: &LibraryInfo) -> Result<bool> {
    println!("Biblioteca: {}", mostrar(&info.root));
    println!("Esquema:    v{}", info.schema_version);
    println!("Fotos:      {}", info.photos);
    println!("Álbumes:    {}", info.albums);
    println!("Etiquetas:  {}", info.tags);
    Ok(true)
}

fn print_index(r: &IndexReport) -> bool {
    println!("Nuevas:        {}", r.added);
    println!("Actualizadas:  {}", r.updated);
    println!("Sin cambios:   {}", r.unchanged);
    println!("Desaparecidas: {}", r.missing);
    if r.relocated > 0 {
        println!("Reubicadas:    {}", r.relocated);
    }
    if r.movimiento > 0 || r.live_photos > 0 {
        println!(
            "{} fotos con movimiento, {} Live Photos emparejadas",
            r.movimiento, r.live_photos
        );
    }
    print_errors(&r.errors)
}

fn print_import(r: &ImportReport) -> bool {
    println!("Copiadas:   {}", r.copied);
    println!("Duplicadas: {}", r.duplicates);
    if r.in_trash > 0 {
        println!("Ya estaban en la papelera: {}", r.in_trash);
    }
    if r.movimiento > 0 || r.live_photos > 0 {
        println!(
            "{} fotos con movimiento, {} Live Photos emparejadas",
            r.movimiento, r.live_photos
        );
    }
    print_errors(&r.errors)
}

fn print_thumbnails(r: &ThumbnailReport) -> bool {
    println!("Generadas:      {}", r.written);
    println!("Sin miniatura:  {}", r.failed.len());
    for (path, message) in &r.failed {
        eprintln!("  {}: {}", mostrar(path), mostrar(message));
    }
    // Un formato sin miniatura no es un error de la orden.
    true
}

/// Lista los grupos de fotos repetidas. Solo consulta: no toca nada.
fn print_tags(lib: &Library) -> Result<bool> {
    let tags = lib.tags()?;
    if tags.is_empty() {
        println!("No hay etiquetas.");
        return Ok(true);
    }
    for tag in &tags {
        let fotos = if tag.photos == 1 { "foto" } else { "fotos" };
        println!("{:>7} {fotos:<5}  {}", tag.photos, mostrar(&tag.name));
    }
    Ok(true)
}

fn print_duplicates(lib: &Library) -> Result<bool> {
    let s = lib.duplicate_summary()?;
    if s.groups == 0 {
        println!("No hay fotos repetidas.");
        return Ok(true);
    }
    println!("Grupos:          {}", s.groups);
    println!("Copias de más:   {}", s.extra_copies);
    println!("Espacio de más:  {}", human_bytes(s.extra_bytes));
    let mut cursor = None;
    loop {
        let page = lib.duplicate_groups(cursor.as_ref(), MAX_GROUPS_PAGE)?;
        for g in &page.groups {
            let size = g.copies.first().map_or(0, |c| c.size_bytes);
            println!();
            println!(
                "{} copias · {} · {}",
                g.copies.len(),
                human_bytes(size),
                mostrar(huella_corta(&g.content_hash))
            );
            for c in &g.copies {
                let mut notes = Vec::new();
                if c.favorite {
                    notes.push("favorita");
                }
                if c.archived {
                    notes.push("archivada");
                }
                if !c.exists {
                    notes.push("desaparecida");
                }
                if notes.is_empty() {
                    println!("  {}", mostrar(&c.rel_path));
                } else {
                    println!("  {} ({})", mostrar(&c.rel_path), notes.join(", "));
                }
            }
        }
        match page.next {
            Some(next) => cursor = Some(next),
            None => return Ok(true),
        }
    }
}

/// `mnemos parecidas`: calcula las huellas que faltan y lista los grupos.
/// `Ctrl+C` detiene el cálculo y deja guardadas las huellas hechas.
fn similar(root: &str, max_distance: u32) -> Result<bool> {
    let lib = abrir(root)?;
    let terminal = io::stderr().is_terminal();
    let mut last: Option<Instant> = None;
    let ctrl_c = CtrlC::install();
    let report = lib.compute_perceptual_hashes(ctrl_c.cancel(), |p| {
        if !terminal
            || p.total == 0
            || last.is_some_and(|t| t.elapsed() < Duration::from_millis(200))
        {
            return;
        }
        last = Some(Instant::now());
        eprint!("\rPreparando la comparación: {} de {}", p.done, p.total);
    })?;
    drop(ctrl_c);
    if terminal && last.is_some() {
        eprintln!();
    }
    if report.cancelled {
        eprintln!("Comparación detenida. Vuelve a lanzar la orden para continuar.");
        return Ok(false);
    }
    if report.failed > 0 {
        eprintln!(
            "{} imágenes sin miniatura legible no se comparan.",
            report.failed
        );
    }
    if report.waiting_thumbnails > 0 {
        eprintln!(
            "Faltan {} miniaturas; se compararán cuando estén (mnemos miniaturas).",
            report.waiting_thumbnails
        );
    }
    let mut cursor = None;
    let mut first = true;
    loop {
        let page = lib.similar_groups(cursor.as_ref(), MAX_SIMILAR_PAGE, max_distance)?;
        if first {
            first = false;
            if page.summary.groups == 0 {
                println!("No hay fotos parecidas.");
                return Ok(true);
            }
            println!("Grupos:  {}", page.summary.groups);
            println!("Fotos:   {}", page.summary.photos);
        }
        for g in &page.groups {
            println!();
            println!("{} fotos parecidas", g.photos.len());
            for p in &g.photos {
                let size = match (p.width, p.height) {
                    (Some(w), Some(h)) => format!("{w} × {h}"),
                    _ => "? × ?".to_owned(),
                };
                let mut notes = Vec::new();
                if p.favorite {
                    notes.push("favorita");
                }
                if p.archived {
                    notes.push("archivada");
                }
                if p.in_stack {
                    notes.push("en pila");
                }
                if !p.exists {
                    notes.push("desaparecida");
                }
                let notes = if notes.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", notes.join(", "))
                };
                println!(
                    "  {} · {} · {}{}",
                    mostrar(&p.rel_path),
                    size,
                    human_bytes(p.size_bytes),
                    notes
                );
            }
        }
        match page.next {
            Some(next) => cursor = Some(next),
            None => return Ok(true),
        }
    }
}

/// Comprueba los originales (spec 022). Solo lee: no repara nada.
fn verify(root: &str, restart: bool) -> Result<bool> {
    let mut lib = abrir(root)?;
    match lib.verify_status()? {
        Some(round) if round.finished_at.is_none() => {
            if restart {
                eprintln!("Empezando una comprobación nueva.");
            } else {
                eprintln!("Continuando la comprobación que quedó a medias.");
            }
        }
        _ => {}
    }
    let ctrl_c = CtrlC::install();
    let mut line = ProgressLine::new();
    let mut total = None;
    let report = lib.verify(VerifyOptions { restart }, ctrl_c.cancel(), |p| {
        total = Some(p.total);
        line.show(p);
    })?;
    drop(ctrl_c);
    line.finish();
    let total = match total {
        Some(t) => t,
        None => lib
            .connection()
            .query_row("SELECT COUNT(*) FROM photos", [], |r| r.get::<_, u64>(0))
            .map_err(mnemos_core::Error::from)?,
    };
    Ok(print_verify(&report, total))
}

/// Procesa la cola de lugares (spec 026) con progreso y resumen. Devuelve
/// `false` si se paró antes de terminar (falta la biblioteca) o si algún
/// trabajo falló.
fn places(root: &str) -> Result<bool> {
    let mut lib = abrir(root)?;
    let ctrl_c = CtrlC::install();
    let mut line = ProgressLine::new();
    let run = lib.run_place_jobs(ctrl_c.cancel(), |p: JobProgress| {
        line.show_text(&format!(
            "Lugares: {} de {}",
            group_thousands(p.done),
            group_thousands(p.total)
        ));
    })?;
    drop(ctrl_c);
    line.finish();
    let conn = lib.connection();
    let with_place: u64 = conn
        .query_row(
            "SELECT count(*) FROM photos WHERE place_id IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .map_err(mnemos_core::Error::from)?;
    let place_count = lib.places()?.len();
    println!("Hechas:         {}", group_thousands(run.done));
    println!("Fallidas:       {}", group_thousands(run.failed));
    println!("Fotos con lugar: {}", group_thousands(with_place));
    println!("Lugares:        {}", group_thousands(place_count as u64));
    match run.stop {
        JobStop::Finished => Ok(run.failed == 0),
        JobStop::Cancelled => {
            eprintln!("Detenido. Vuelve a lanzar la orden para continuar.");
            Ok(false)
        }
        JobStop::LibraryMissing => {
            eprintln!(
                "No se encuentra la carpeta Originales/ de la biblioteca (¿disco desconectado?). \
                 Conéctalo y vuelve a lanzar la orden: sigue donde se quedó."
            );
            Ok(false)
        }
    }
}

/// Atiende `Ctrl+C` mientras dura una tarea larga que se puede cancelar
/// (decisión 005).
///
/// El primer `Ctrl+C` activa [`CtrlC::cancel`]: la tarea para tras la foto o
/// el bloque en curso, con lo hecho guardado, y la orden imprime el aviso y
/// el resumen parcial. Con el indicador ya activo, el siguiente `Ctrl+C` sale
/// en el acto con código 130, por si la tarea está atascada en una lectura.
///
/// Al soltarlo, el indicador queda activo: pasada la tarea, `Ctrl+C` vuelve a
/// salir en el acto, como sin manejador. Por eso se instala una sola vez por
/// proceso: la tarea de un segundo `CtrlC` ya no se podría detener limpia.
struct CtrlC {
    cancel: Arc<AtomicBool>,
}

impl CtrlC {
    /// Código de salida del segundo `Ctrl+C` (128 + `SIGINT`), el habitual
    /// de un proceso cortado con `Ctrl+C`.
    const EXIT_CODE: i32 = 130;

    fn install() -> Self {
        use signal_hook::consts::SIGINT;
        use signal_hook::flag;

        let cancel = Arc::new(AtomicBool::new(false));
        // Los manejadores corren en el orden en que se registran: el de salir
        // va primero para que mire el indicador antes de que el segundo lo
        // active, y así el primer `Ctrl+C` no sale. El segundo registro solo
        // añade una entrada a la tabla del primero: no falla si este no falló.
        let installed =
            flag::register_conditional_shutdown(SIGINT, Self::EXIT_CODE, Arc::clone(&cancel))
                .and_then(|_| flag::register(SIGINT, Arc::clone(&cancel)));
        if let Err(err) = installed {
            eprintln!(
                "Aviso: Ctrl+C cortará la orden sin el resumen ({}). Lo hecho queda guardado.",
                mostrar(&err.to_string())
            );
        }
        Self { cancel }
    }

    /// Indicador que mira la tarea entre foto y foto.
    fn cancel(&self) -> &AtomicBool {
        &self.cancel
    }
}

impl Drop for CtrlC {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// Línea de progreso que se reescribe en stderr, solo si es un terminal.
struct ProgressLine {
    enabled: bool,
    last: Option<Instant>,
    shown: bool,
}

impl ProgressLine {
    /// Como mucho cuatro reescrituras por segundo.
    const EVERY: Duration = Duration::from_millis(250);

    fn new() -> Self {
        Self {
            enabled: io::stderr().is_terminal(),
            last: None,
            shown: false,
        }
    }

    fn show(&mut self, p: &VerifyProgress) {
        self.show_text(&progress_text(p));
    }

    fn show_text(&mut self, text: &str) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        if self
            .last
            .is_some_and(|t| now.duration_since(t) < Self::EVERY)
        {
            return;
        }
        self.last = Some(now);
        self.shown = true;
        eprint!("\r\x1b[K{text}");
        let _ = io::stderr().flush();
    }

    /// Borra la línea para que el resumen salga limpio.
    fn finish(&mut self) {
        if self.shown {
            eprint!("\r\x1b[K");
            let _ = io::stderr().flush();
        }
    }
}

fn progress_text(p: &VerifyProgress) -> String {
    let mut text = format!(
        "Comprobadas {} de {} · {} de {}",
        group_thousands(p.checked),
        group_thousands(p.total),
        human_bytes(p.bytes_read),
        human_bytes(p.bytes_total)
    );
    if let Some(eta) = p.eta {
        text.push_str(&format!(" · quedan ~{}", human_duration(eta)));
    }
    text
}

fn human_duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        format!("{} s", secs.max(1))
    } else if secs < 3600 {
        format!("{} min", secs.div_ceil(60))
    } else {
        format!("{} h {} min", secs / 3600, (secs % 3600).div_ceil(60) % 60)
    }
}

/// «1234567» pasa a «1 234 567».
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Rutas que se enseñan como mucho por lista.
const MAX_LISTED: usize = 20;

fn print_verify_list(title: &str, paths: &[mnemos_core::RelPath]) {
    if paths.is_empty() {
        return;
    }
    println!("{title}: {}", paths.len());
    for p in paths.iter().take(MAX_LISTED) {
        println!("  {}", mostrar(p.as_str()));
    }
    if paths.len() > MAX_LISTED {
        println!("  y {} más", paths.len() - MAX_LISTED);
    }
}

/// Resumen de la comprobación. Devuelve `true` si todo está en orden.
fn print_verify(r: &VerifyReport, total: u64) -> bool {
    if r.cancelled {
        eprintln!("Comprobación detenida. Vuelve a lanzar la orden para continuar.");
    }
    if !r.relocated.is_empty() {
        let n = r.relocated.len();
        println!(
            "{n} {} en otra ruta y {}:",
            if n == 1 {
                "foto estaba"
            } else {
                "fotos estaban"
            },
            if n == 1 {
                "se ha reubicado"
            } else {
                "se han reubicado"
            }
        );
        for m in r.relocated.iter().take(MAX_LISTED) {
            println!("  {} -> {}", m.from, m.to);
        }
        if n > MAX_LISTED {
            println!("  y {} más", n - MAX_LISTED);
        }
    }
    print_verify_list("Dañados", &r.damaged);
    print_verify_list("Que faltan", &r.missing);
    print_verify_list("Que sobran", &r.extra);
    let clean = print_errors(&r.errors)
        && r.damaged.is_empty()
        && r.missing.is_empty()
        && r.extra.is_empty();
    if r.cancelled {
        return false;
    }
    if clean {
        let (fotos, comprobadas) = if total == 1 {
            ("foto", "comprobada")
        } else {
            ("fotos", "comprobadas")
        };
        println!(
            "Todo en orden: {} {fotos} {comprobadas}.",
            group_thousands(total)
        );
    }
    // Que sobren archivos se cuenta, pero no es un fallo de la biblioteca.
    r.damaged.is_empty() && r.missing.is_empty() && r.errors.is_empty()
}

/// Lista la Papelera (spec 015). Solo consulta.
fn print_trash(lib: &Library) -> Result<bool> {
    let entries = lib.trash_entries()?;
    if entries.is_empty() {
        println!("La papelera está vacía.");
        return Ok(true);
    }
    println!("En la papelera: {}", entries.len());
    for e in &entries {
        println!(
            "  {}  se elimina el {}",
            mostrar(&e.rel_path),
            mostrar(&e.deletes_on)
        );
    }
    Ok(true)
}

/// Vacía la Papelera: borra del disco sus fotos. Pide escribir «sí» salvo
/// con `--confirmar`.
fn empty_trash(root: &Path, confirmed: bool) -> Result<bool> {
    let mut lib = abrir(root)?;
    let ids = lib.trash_ids()?;
    if ids.is_empty() {
        println!("La papelera está vacía.");
        return Ok(true);
    }
    if !confirmed {
        print!(
            "Se borrarán del disco {} fotos y no se podrán recuperar. Escribe «sí» para seguir: ",
            ids.len()
        );
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "sí" | "si") {
            println!("No se ha borrado nada.");
            return Ok(true);
        }
    }
    let report = lib.delete_permanently(&ids, |_, _| {})?;
    Ok(print_delete(&report))
}

fn print_delete(r: &DeleteReport) -> bool {
    println!("Eliminadas: {}", r.deleted.len());
    if r.failed.is_empty() {
        return true;
    }
    println!(
        "No se pudieron eliminar (siguen en la papelera): {}",
        r.failed.len()
    );
    for f in &r.failed {
        eprintln!("  {}: {}", mostrar(&f.rel_path), mostrar(&f.reason));
    }
    false
}

/// «Olvidar» las fotos desaparecidas (decisión 012): lista las que no están
/// en el disco y, tras escribir «sí» (o con `--confirmar`), quita sus filas.
/// No borra ningún archivo ni las recetas.
fn forget(root: &Path, confirmed: bool) -> Result<bool> {
    let mut lib = abrir(root)?;
    let missing = lib.missing_photos()?;
    if missing.is_empty() {
        println!("No falta ninguna foto: no hay nada que olvidar.");
        return Ok(true);
    }
    let n = missing.len();
    let fotos = if n == 1 {
        "1 foto".to_owned()
    } else {
        format!("{} fotos", group_thousands(n as u64))
    };
    println!("No están en el disco: {n}");
    for m in missing.iter().take(MAX_LISTED) {
        println!("  {}", m.rel_path);
    }
    if n > MAX_LISTED {
        println!("  y {} más", n - MAX_LISTED);
    }
    if !confirmed {
        print!(
            "¿Olvidar {fotos} que no {} en el disco? Se quitan de la biblioteca con sus álbumes y \
             etiquetas. No se borra ningún archivo. Escribe «sí» para seguir: ",
            if n == 1 { "está" } else { "están" }
        );
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "sí" | "si") {
            println!("No se ha olvidado nada.");
            return Ok(true);
        }
    }
    let ids: Vec<i64> = missing.iter().map(|m| m.id).collect();
    let report = lib.forget_missing(&ids)?;
    Ok(print_forget(&report))
}

fn print_forget(r: &ForgetReport) -> bool {
    println!("Olvidadas: {}", r.forgotten.len());
    if r.kept.is_empty() {
        return true;
    }
    println!("No se han olvidado: {}", r.kept.len());
    for k in &r.kept {
        eprintln!("  {}: {}", k.rel_path, k.reason);
    }
    false
}

/// Lista las copias de la base (spec 022). No abre la biblioteca, así que
/// sirve también con la base dañada.
fn print_backups(root: &Path) -> Result<bool> {
    let backups = list_backups(root)?;
    if backups.is_empty() {
        println!("No hay copias de la base.");
        return Ok(true);
    }
    println!("Copias de la base: {}", backups.len());
    for b in &backups {
        let mut line = format!(
            "  {}  {}  {}",
            b.name,
            fecha_legible(&b.fecha),
            tipo_copia(b.kind)
        );
        if let Some(v) = b.schema {
            line.push_str(&format!("  v{v}"));
        }
        line.push_str(&format!("  {}", human_bytes(b.bytes)));
        if let Some(n) = b.photos {
            line.push_str(&format!("  {n} {}", if n == 1 { "foto" } else { "fotos" }));
        }
        if !b.ok {
            line.push_str(" (dañada)");
        }
        println!("{}", mostrar(&line));
    }
    Ok(true)
}

fn tipo_copia(kind: BackupKind) -> String {
    match kind {
        BackupKind::Daily => "diaria".to_owned(),
        BackupKind::BeforeMigration(v) => format!("antes de migrar (v{v})"),
        BackupKind::BeforeRestore => "antes de restaurar".to_owned(),
    }
}

/// «2026-11-24 10:32:05» -> «24 nov 2026 10:32»; «2026-11-24» -> «24 nov 2026».
fn fecha_legible(fecha: &str) -> String {
    const MESES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let (dia, hora) = match fecha.split_once(' ') {
        Some((d, h)) => (d, Some(h)),
        None => (fecha, None),
    };
    let mut partes = dia.split('-');
    let (Some(y), Some(m), Some(d)) = (partes.next(), partes.next(), partes.next()) else {
        return fecha.to_owned();
    };
    let Some(mes) = m
        .parse::<usize>()
        .ok()
        .and_then(|m| MESES.get(m.wrapping_sub(1)))
    else {
        return fecha.to_owned();
    };
    let dia = d.trim_start_matches('0');
    match hora.and_then(|h| h.get(..5)) {
        Some(hm) => format!("{dia} {mes} {y} {hm}"),
        None => format!("{dia} {mes} {y}"),
    }
}

/// Restaura la base desde una copia. Sin `--confirmar` solo informa. No usa
/// `abrir`: no hace copia diaria, para no tocar nada antes de restaurar.
fn restore(root: &Path, name: &str, confirmed: bool) -> Result<bool> {
    if !confirmed {
        let backups = list_backups(root)?;
        let Some(b) = backups.iter().find(|b| b.name == name) else {
            return Err(mnemos_core::Error::BackupNotFound(name.to_owned()));
        };
        if !b.ok {
            return Err(mnemos_core::Error::RestoreBackupDamaged(name.to_owned()));
        }
        describe_restore(b);
        return Ok(true);
    }
    let report = restore_backup(root, name)?;
    println!("Restaurada: {}.", mostrar(&report.restored));
    if let Some(safety) = &report.safety {
        let shown = safety.file_name().map_or_else(
            || safety.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        println!("Copia de la base anterior: {}.", mostrar(&shown));
    }
    if let Some(v) = report.migrated_from {
        println!("La copia era del esquema v{v} y se ha actualizado.");
    }
    println!("Si la app está abierta, recárgala.");
    Ok(true)
}

fn describe_restore(b: &BackupInfo) {
    let fotos = b
        .photos
        .map_or(String::new(), |n| format!(" con {n} fotos"));
    println!(
        "Se restaurará la copia {} ({}){fotos}.",
        mostrar(&b.name),
        mostrar(&fecha_legible(&b.fecha))
    );
    println!("La base actual se guardará antes en .mnemos/copias/. Tus fotos no se tocan.");
    println!("No se ha cambiado nada. Para restaurar de verdad, añade --confirmar.");
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

/// Muestra los errores por archivo. Devuelve `true` si no hubo ninguno.
fn print_errors(errors: &[FileError]) -> bool {
    if !errors.is_empty() {
        eprintln!("Errores:    {}", errors.len());
        for e in errors {
            eprintln!("  {}: {}", mostrar(&e.path), mostrar(&e.message));
        }
    }
    errors.is_empty()
}

/// Los 12 primeros caracteres de la huella, para mostrarla. La huella viene
/// de la base, que no es de fiar: se corta por caracteres, no por bytes, para
/// no partir uno por la mitad.
fn huella_corta(hash: &str) -> &str {
    match hash.char_indices().nth(12) {
        Some((fin, _)) => &hash[..fin],
        None => hash,
    }
}

/// Caracteres invisibles que se escapan además de los de control.
///
/// - Formato bidireccional (U+202A–U+202E, U+2066–U+2069) y marcas de
///   dirección (U+200E, U+200F, U+061C): reordenan lo que se ve, y
///   `foto<U+202E>gpj.exe` aparece como `fotoexe.jpg`.
/// - Espacio de anchura cero (U+200B) y BOM (U+FEFF): no se ven y hacen que
///   dos rutas distintas parezcan la misma. En un nombre de archivo no
///   cumplen ninguna función.
///
/// No se escapan U+200C (ZWNJ) ni U+200D (ZWJ): forman parte del texto en
/// persa o en las escrituras índicas y de los emoji compuestos (👨‍👩‍👧), y no
/// reordenan nada.
fn es_invisible_peligroso(c: char) -> bool {
    matches!(
        c,
        '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{61c}'
            | '\u{200b}'
            | '\u{feff}'
    )
}

/// `s` con los caracteres de control escapados (`\u{1b}`, `\n`, `\t`…), para
/// que un nombre no pueda mover el cursor, borrar la pantalla ni cambiar el
/// título de la terminal, y con los invisibles de [`es_invisible_peligroso`]
/// escapados igual (`\u{202e}`), para que no pueda disfrazarse. Las tildes y
/// los emoji, también los compuestos, salen tal cual.
fn mostrar(s: &str) -> Cow<'_, str> {
    let escapar = |c: char| c.is_control() || es_invisible_peligroso(c);
    if !s.contains(escapar) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_debug());
        } else if es_invisible_peligroso(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Las pruebas de `Ctrl+C` mandan `SIGINT` a su propio proceso: corren en
    /// un proceso hijo (este mismo ejecutable de pruebas) para que el segundo
    /// `Ctrl+C`, que sale con 130, no corte las demás pruebas. La variable
    /// dice al hijo qué hacer.
    #[cfg(unix)]
    const CTRL_C_HIJO: &str = "MNEMOS_PRUEBA_CTRL_C";

    /// Parte del hijo. Sin la variable no hace nada.
    #[cfg(unix)]
    #[test]
    fn ctrl_c_hijo() {
        use signal_hook::consts::SIGINT;
        use signal_hook::low_level::raise;

        let Some(modo) = std::env::var_os(CTRL_C_HIJO) else {
            return;
        };
        let ctrl_c = CtrlC::install();
        assert!(!ctrl_c.cancel().load(Ordering::SeqCst));
        if modo == "tras-la-tarea" {
            drop(ctrl_c);
        } else {
            // `raise` atiende la señal antes de volver.
            raise(SIGINT).unwrap();
            assert!(ctrl_c.cancel().load(Ordering::SeqCst));
            println!("primer Ctrl+C: tarea cancelada");
            io::stdout().flush().unwrap();
        }
        raise(SIGINT).unwrap();
        panic!("Ctrl+C no ha salido");
    }

    #[cfg(unix)]
    fn ctrl_c_en_un_hijo(modo: &str) -> std::process::Output {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::ctrl_c_hijo", "--nocapture"])
            .env(CTRL_C_HIJO, modo)
            .output()
            .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn el_primer_ctrl_c_cancela_y_el_segundo_sale_con_130() {
        let o = ctrl_c_en_un_hijo("dos-veces");
        let out = String::from_utf8_lossy(&o.stdout);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(out.contains("primer Ctrl+C: tarea cancelada"), "{out}{err}");
        assert_eq!(o.status.code(), Some(CtrlC::EXIT_CODE), "{out}{err}");
    }

    #[cfg(unix)]
    #[test]
    fn pasada_la_tarea_ctrl_c_sale_con_130() {
        let o = ctrl_c_en_un_hijo("tras-la-tarea");
        let out = String::from_utf8_lossy(&o.stdout);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!out.contains("primer Ctrl+C"), "{out}{err}");
        assert_eq!(o.status.code(), Some(CtrlC::EXIT_CODE), "{out}{err}");
    }

    #[test]
    fn los_caracteres_de_control_salen_escapados() {
        assert_eq!(mostrar("borra\x1b[2J.jpg"), "borra\\u{1b}[2J.jpg");
        assert_eq!(mostrar("a\nb\tc\rd"), "a\\nb\\tc\\rd");
        // C1: CSI de un byte y fin de cadena OSC.
        assert_eq!(mostrar("x\u{9b}31m\u{7}"), "x\\u{9b}31m\\u{7}");
        assert_eq!(mostrar("\u{7f}"), "\\u{7f}");
    }

    #[test]
    fn las_tildes_y_los_emoji_no_cambian() {
        for s in ["Año nuevo 🎉.jpg", "Ñandú/çà ü.heic", "家族 👨‍👩‍👧.png", ""]
        {
            assert!(matches!(mostrar(s), Cow::Borrowed(b) if b == s), "{s}");
        }
    }

    #[test]
    fn los_caracteres_bidireccionales_salen_escapados() {
        // «foto<U+202E>gpj.exe» se vería como «fotoexe.jpg».
        assert_eq!(mostrar("foto\u{202e}gpj.exe"), "foto\\u{202e}gpj.exe");
        for c in [
            '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}', '\u{200e}', '\u{200f}', '\u{61c}', '\u{200b}', '\u{feff}',
        ] {
            let esperado = format!("a\\u{{{:x}}}b", u32::from(c));
            assert_eq!(mostrar(&format!("a{c}b")), esperado);
        }
    }

    #[test]
    fn los_unidores_de_emoji_y_de_escrituras_no_cambian() {
        // ZWJ en emoji compuestos y ZWNJ en persa: forman parte del texto.
        for s in [
            "👨\u{200d}👩\u{200d}👧.jpg",
            "🏳️\u{200d}🌈",
            "می\u{200c}خواهم.png",
        ] {
            assert!(matches!(mostrar(s), Cow::Borrowed(b) if b == s), "{s}");
        }
    }

    #[test]
    fn la_huella_corta_no_corta_un_caracter_por_la_mitad() {
        // La huella viene de la base, que no es de fiar.
        // El byte 12 cae en medio de una «ñ».
        let rara = format!("a{}", "ñ".repeat(20));
        assert_eq!(huella_corta(&rara), format!("a{}", "ñ".repeat(11)));
        assert_eq!(
            huella_corta("👨\u{200d}👩\u{200d}👧"),
            "👨\u{200d}👩\u{200d}👧"
        );
        assert_eq!(huella_corta("0123456789abcdef"), "0123456789ab");
        assert_eq!(huella_corta("ab"), "ab");
        assert_eq!(huella_corta(""), "");
    }
}
