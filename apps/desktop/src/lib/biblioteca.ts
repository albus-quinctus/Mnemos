import { invoke } from "@tauri-apps/api/core";

// Tipos y comandos de la cuadrícula (spec 002). Reflejan `mnemos_core::timeline`.

export interface Mes {
  month: string; // "2026-10", en hora local; en «Archivos grandes», el tramo "t3", "t2" o "t1"
  photos: number;
}

export interface FotoCuadricula {
  id: number;
  name: string; // nombre del archivo, sin carpetas
  month: string; // "2024-07", o el tramo de tamaño en «Archivos grandes» (como day)
  day: string; // "2024-07-14": día de la hora local de captura (spec 022), o del envío en la Papelera; en «Archivos grandes», el tramo "t3" (≥ 1 GiB), "t2" (≥ 100 MiB) o "t1" (spec 028)
  date: number; // valor por el que ordena la vista (cursor y rangos): no se muestra; en «Archivos grandes», el tamaño
  width: number | null; // ya girada según la orientación
  height: number | null;
  thumbnail_failed: boolean; // sin miniatura posible: se muestra el marcador
  favorite: boolean; // en Favoritos: estrella (spec 006)
  archived: boolean; // archivada: caja en la búsqueda (spec 006)
  edit_version: number | null; // versión editada que se ve (spec 009); con ella, width y height son los de la editada
  media_kind: "foto" | "video"; // spec 019
  duration_ms: number | null; // duración de un vídeo, si se conoce
  size_bytes: number; // tamaño del original (spec 028)
  stack: InsigniaPila | null; // pila a la que representa la tarjeta (spec 023)
  verify_problem: "danada" | "falta" | null; // lo que encontró la última comprobación (spec 022)
  live?: InsigniaMovimiento | null; // la foto se mueve (spec 025)
}

// Movimiento de una tarjeta (spec 025): clip incrustado o vídeo emparejado.
// Refleja `mnemos_core::LiveBadge`.
export interface InsigniaMovimiento {
  kind: "incrustada" | "emparejada";
  video_id: number | null;
}

// De dónde salió una pila (spec 023).
export type TipoPila = "raw_jpeg" | "editada" | "rafaga" | "manual";

// La pila que representa una tarjeta: su número, cuántas fotos tiene y de
// dónde salió. Refleja `mnemos_core::StackBadge`.
export interface InsigniaPila {
  id: number;
  photos: number;
  kind: TipoPila;
}

export interface Cursor {
  date: number;
  id: number;
}

export interface PaginaFotos {
  photos: FotoCuadricula[];
  next: Cursor | null; // null cuando no quedan más
}

export function meses(): Promise<Mes[]> {
  return invoke("meses");
}

export function fotos(
  despues: Cursor | null,
  limite: number,
): Promise<PaginaFotos> {
  return invoke("fotos", { despues, limite });
}

// Vistas, selección, favoritos, archivo y títulos de día (spec 006). Reflejan
// `mnemos_core::{View, Scope, DayTitle}`.
// En la Papelera (spec 015), `date` de cada foto es la fecha en que se envió.
export type Vista =
  | "fotos"
  | "favoritos"
  | "archivo"
  | "papelera"
  | { etiqueta: number }
  | { album: number }
  | { coleccion: Coleccion }
  | { rango: { desde: number; hasta: number } }
  | { pila: number }
  | { carpeta: number } // carpeta de Originales/ (spec 028)
  | { carpeta_origen: number } // carpeta del origen de una importación
  | { lugar: number }; // spec 026

/** Colecciones automáticas de Explorar (spec 021). */
export type Coleccion =
  | "videos"
  | "movimiento" // fotos con movimiento (spec 025)
  | "capturas"
  | "panoramicas"
  | "editadas"
  | "raw"
  | "recientes"
  | "con_problemas" // dañadas o que faltan según la última comprobación (spec 022)
  | "faltan" // filtro «Faltan» de «Con problemas» (decisión 012)
  | "danadas" // filtro «Dañadas» de «Con problemas» (decisión 012)
  | "grandes"; // archivos de 10 MB o más, por tamaño y sin pilas (spec 028)

// Filtros del panel de la búsqueda (`mnemos_core::SearchFilters`); todos son
// opcionales y vacío es «sin filtros».
export interface Filtros {
  tipo?: "fotos" | "videos" | "raw" | null;
  camara?: string | null;
  objetivo?: string | null;
  desde?: string | null; // "2024-10-12", incluido
  hasta?: string | null; // "2024-10-12", incluido
  favoritas?: boolean;
  album?: number | null;
  etiqueta?: number | null;
}

// Lo que llena el panel de filtros (`mnemos_core::FilterOptions`).
export interface OpcionesFiltros {
  camaras: { nombre: string; fotos: number }[];
  objetivos: { camara: string | null; nombre: string; fotos: number }[];
  albumes: { id: number; nombre: string; fotos: number }[];
  etiquetas: { id: number; nombre: string; fotos: number }[];
}

// Dónde se selecciona: una vista o los resultados de una búsqueda, solo con el
// texto o con el texto y los filtros.
export type Ambito =
  | { vista: Vista }
  | { busqueda: string | { texto: string; filtros: Filtros } };

export interface TituloDia {
  day: string; // "2024-10-12", en hora local
  title: string;
}

export function vistaMeses(vista: Vista): Promise<Mes[]> {
  return invoke("vista_meses", { vista });
}

export function vistaFotos(
  vista: Vista,
  despues: Cursor | null,
  limite: number,
): Promise<PaginaFotos> {
  return invoke("vista_fotos", { vista, despues, limite });
}

// Sobre qué fotos actúa una acción por lotes cuando alguna está en una pila
// (spec 023): «pila» (por defecto) toca todas las de sus pilas; «foto», solo
// las recibidas.
export type Alcance = "pila" | "foto";

// Lo que devuelven archivar, enviar a la Papelera y restaurar: la interfaz lo
// guarda y lo entrega a `deshacerMovidas`. Solo `changed` es legible; `pilas`
// y `fechas` son opacos. `fechas` solo viene al restaurar o desarchivar: la
// fecha de envío a la Papelera o de archivo de cada foto, para que «Deshacer»
// la devuelva tal cual (y no reinicie los 30 días de la Papelera).
export type Movimiento = "archivar" | "desarchivar" | "papelera" | "restaurar";

export interface Movidas {
  changed: number[];
  pilas: unknown;
  movimiento: Movimiento;
  fechas?: unknown;
}

// Marcar favoritos devuelve los ids que han cambiado de verdad: aplicar lo
// contrario solo a esos es «Deshacer».
export function marcarFavoritos(
  ids: number[],
  favorito: boolean,
  alcance?: Alcance,
): Promise<number[]> {
  return invoke("marcar_favoritos", {
    ids,
    favorito,
    alcance: alcance ?? null,
  });
}

export function archivar(
  ids: number[],
  archivar: boolean,
  alcance?: Alcance,
): Promise<Movidas> {
  return invoke("archivar", { ids, archivar, alcance: alcance ?? null });
}

// Ids en el orden de la cuadrícula, sin cargar páginas.
export function seleccionarTodo(ambito: Ambito): Promise<number[]> {
  return invoke("seleccionar_todo", { ambito });
}

export function seleccionarDia(ambito: Ambito, dia: string): Promise<number[]> {
  return invoke("seleccionar_dia", { ambito, dia });
}

export function seleccionarRango(
  ambito: Ambito,
  desde: Cursor,
  hasta: Cursor,
): Promise<number[]> {
  return invoke("seleccionar_rango", { ambito, desde, hasta });
}

export function titulosDia(): Promise<TituloDia[]> {
  return invoke("titulos_dia");
}

// Devuelve el título como ha quedado (limpio y cortado a 100 caracteres), o
// null si se ha borrado.
export function ponerTituloDia(
  dia: string,
  titulo: string,
): Promise<string | null> {
  return invoke("poner_titulo_dia", { dia, titulo });
}

// Búsqueda (spec 003): los mismos tipos que la cuadrícula, solo con los
// resultados de `texto`. El núcleo interpreta el texto; un texto vacío da la
// biblioteca entera.
export function buscarMeses(texto: string, filtros?: Filtros): Promise<Mes[]> {
  return invoke("buscar_meses", { texto, filtros: filtros ?? null });
}

export function buscarFotos(
  texto: string,
  despues: Cursor | null,
  limite: number,
  filtros?: Filtros,
): Promise<PaginaFotos> {
  return invoke("buscar_fotos", {
    texto,
    filtros: filtros ?? null,
    despues,
    limite,
  });
}

// Cámaras, objetivos, álbumes y etiquetas para el panel de filtros.
export function opcionesFiltros(): Promise<OpcionesFiltros> {
  return invoke("opciones_filtros");
}

// Lo que emite la cola de miniaturas (`mnemos_core::ThumbnailEvent`).
export type EventoMiniaturas =
  | { tipo: "ready"; photo_ids: number[] }
  | { tipo: "failed"; photo_ids: number[]; message: string }
  | { tipo: "stopped"; message: string };

export function priorizarMiniaturas(ids: number[]): Promise<void> {
  return invoke("priorizar_miniaturas", { ids });
}

// Detalles de una foto para el panel del visor (`mnemos_core::PhotoDetails`).
export interface Detalles {
  rel_path: string;
  width: number | null; // ya girada según la orientación
  height: number | null;
  size_bytes: number;
  modified_at: number; // segundos desde la época Unix
  taken_at: number | null; // fecha de captura (spec 004)
  taken_source: string | null; // "exif", "nombre", "takeout", "nombre_dia", "manual", "ninguna" o null
  taken_auto_at: number | null; // con fecha a mano, la automática (spec 011)
  taken_auto_source: string | null;
  taken_local: number | null; // hora que marcaba la cámara, en segundos leídos como UTC (spec 022)
  taken_offset: number | null; // su desfase en minutos, si se sabe
  taken_auto_local: number | null; // lo mismo para la fecha automática
  taken_auto_offset: number | null;
  format: string; // "JPEG", "PNG", "DNG"…
  media_kind: "foto" | "video"; // spec 019
  duration_ms: number | null;
  source_folder: CarpetaOrigen | null; // spec 028; null en fotos importadas antes
}

// Carpeta de origen de una foto importada (`mnemos_core::SourceFolderInfo`, spec 028).
export interface CarpetaOrigen {
  id: number; // fila de `source_folders`
  import_id: number;
  source_name: string; // nombre de la carpeta elegida al importar, nunca su ruta
  path: string; // dentro del origen, con '/'; "" si es la carpeta elegida
  imported_at: number; // segundos desde la época Unix
}

export function detalles(id: number): Promise<Detalles | null> {
  return invoke("detalles", { id });
}

// Fotos con movimiento (spec 025).

/** Lo que Detalles enseña del movimiento de una foto (`DatosMovimiento` de Tauri). */
export interface DatosMovimiento {
  tipo: "incrustada" | "emparejada";
  video_id: number | null; // el vídeo emparejado, si lo hay
  nombre_video: string | null; // «IMG_1234.MOV», sin carpetas
  duracion_ms: number | null;
  ancho: number | null;
  alto: number | null;
  codec_video: string | null;
  codec_audio: string | null;
  frame_us: number | null; // instante del clip que es la foto
}

export function datosMovimiento(id: number): Promise<DatosMovimiento | null> {
  return invoke("datos_movimiento", { id });
}

/** Lo que devuelve Separar para deshacerlo (`mnemos_core::LiveUndo`); la interfaz no lo mira. */
export type DeshacerMovimiento = unknown;

/** Separa la foto de su vídeo (emparejada) o deja de enseñarla con movimiento (incrustada). */
export function separarMovimiento(id: number): Promise<DeshacerMovimiento> {
  return invoke("separar_movimiento", { id });
}

export function deshacerMovimiento(undo: DeshacerMovimiento): Promise<void> {
  return invoke("deshacer_movimiento", { undo });
}

/** Escribe el clip de una foto con movimiento en la carpeta temporal del sistema y lo abre con su aplicación (spec 025). */
export function abrirMovimientoFuera(id: number): Promise<void> {
  return invoke("abrir_movimiento_fuera", { id });
}

// Datos de cámara del EXIF (`mnemos_imaging::CameraInfo`, spec 011).
export interface Camara {
  camera: string | null;
  lens: string | null;
  exposure_s: number | null;
  f_number: number | null;
  iso: number | null;
  focal_mm: number | null;
  focal_35mm: number | null;
  flash: boolean | null;
  gps: [number, number] | null; // latitud y longitud en grados
}

export function camara(id: number): Promise<Camara | null> {
  return invoke("camara", { id });
}

// Datos del contenedor de un vídeo (`mnemos_imaging::VideoInfo`, spec 019).
export interface DatosVideo {
  duration_ms: number | null;
  width: number | null; // ya girado
  height: number | null;
  rotation: number;
  fps: number | null;
  video_codec: string | null;
  audio_codec: string | null;
  make: string | null;
  model: string | null;
  gps: [number, number] | null;
}

export function datosVideo(id: number): Promise<DatosVideo | null> {
  return invoke("datos_video", { id });
}

/** Abre el vídeo con el programa del sistema (el original, sin copiarlo). */
export function abrirConOtraAplicacion(id: number): Promise<void> {
  return invoke("abrir_con_otra_aplicacion", { id });
}

// Fecha de captura a mano: `fecha` es la hora local "AAAA-MM-DD hh:mm[:ss]".
// Devuelven false si la foto ya no existe.
export function ponerFecha(id: number, fecha: string): Promise<boolean> {
  return invoke("poner_fecha", { id, fecha });
}

export function quitarFechaManual(id: number): Promise<boolean> {
  return invoke("quitar_fecha_manual", { id });
}

// Acceso directo en el equipo (spec 012). Solo se ofrece en modo portátil, en
// Linux y Windows (`disponible`). "ajeno" es un archivo con el mismo nombre
// que no creó MNEMOS: no se toca.
export type EstadoAccesoDirecto = "no" | "si" | "ajeno";

export type SistemaAccesoDirecto = "linux" | "windows" | "otro";

export interface InformeAccesoDirecto {
  disponible: boolean;
  estado: EstadoAccesoDirecto;
  sistema: SistemaAccesoDirecto;
}

export function estadoAccesoDirecto(): Promise<InformeAccesoDirecto> {
  return invoke("acceso_directo_estado");
}

export function crearAccesoDirecto(): Promise<InformeAccesoDirecto> {
  return invoke("crear_acceso_directo");
}

export function quitarAccesoDirecto(): Promise<InformeAccesoDirecto> {
  return invoke("quitar_acceso_directo");
}

// Exportar una foto (spec 008). "original" copia el archivo tal cual;
// "reducida" guarda un JPEG de 2048 px como mucho, sin metadatos. Devuelve la
// ruta del archivo creado; nunca sobrescribe nada en `carpeta`.
export type TamanoExportacion = "original" | "reducida";

export function exportar(
  id: number,
  carpeta: string,
  tamano: TamanoExportacion,
  incluirMovimiento = false,
): Promise<string> {
  // `incluirMovimiento` (spec 025): junto a la foto, su clip o su vídeo emparejado.
  return invoke("exportar", { id, carpeta, tamano, incluirMovimiento });
}

// Exportar varias fotos (spec 017). Empieza en segundo plano y avisa con el
// evento `exportacion`; solo puede haber una a la vez.
export interface Saltada {
  nombre: string;
  motivo: string;
}

export interface EventoExportacion {
  estado: "en_curso" | "terminada" | "cancelada" | "detenida";
  total: number;
  hechas: number;
  guardadas: number;
  carpeta: string;
  ruta: string | null; // archivo creado, solo cuando el lote es de una foto
  saltadas: Saltada[];
  mensaje: string | null;
}

export function exportarVarias(
  ids: number[],
  carpeta: string,
  tamano: TamanoExportacion,
  alcance?: Alcance,
  incluirMovimiento = false,
): Promise<void> {
  return invoke("exportar_varias", {
    ids,
    carpeta,
    tamano,
    alcance: alcance ?? null,
    incluirMovimiento,
  });
}

export function cancelarExportacion(): Promise<void> {
  return invoke("cancelar_exportacion");
}

// Copiar, descargar y «Guardar como…» (spec 020). Copiar devuelve `false`
// si mientras tanto se pidió otra copia, que es la que queda. Descargar y
// guardar devuelven la ruta del archivo creado.
export function copiarImagen(id: number): Promise<boolean> {
  return invoke("copiar_imagen", { id });
}

export function descargar(id: number): Promise<string> {
  return invoke("descargar", { id });
}

/** Lote de la spec 017 hacia Descargas; devuelve la carpeta. */
export function descargarVarias(
  ids: number[],
  alcance?: Alcance,
): Promise<string> {
  return invoke("descargar_varias", { ids, alcance: alcance ?? null });
}

export function guardarComo(id: number, ruta: string): Promise<string> {
  return invoke("guardar_como", { id, ruta });
}

// Imágenes o, si no existe, la carpeta de inicio.
export function carpetaInicial(): Promise<string | null> {
  return invoke("carpeta_inicial");
}

export function mostrarEnCarpeta(ruta: string): Promise<void> {
  return invoke("mostrar_en_carpeta", { ruta });
}

// Editor no destructivo (spec 009). La geometría es la de la receta
// (`mnemos_imaging::recipe::Geometry`): giro en grados en sentido horario
// sobre la foto ya girada según el EXIF, volteo después del giro y recorte en
// fracciones (0 a 1) de la imagen ya girada y volteada.
export interface Recorte {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Geometria {
  rotate: 0 | 90 | 180 | 270;
  flip_horizontal: boolean;
  crop: Recorte | null;
}

// Una versión guardada (`mnemos_core::EditVersion`).
export interface VersionEdicion {
  id: number;
  created_at: number; // segundos desde la época Unix
  rotate: number;
  flip_horizontal: boolean;
  cropped: boolean;
  crop: Recorte | null;
  width: number | null; // tamaño de la foto con esta versión
  height: number | null;
}

// Ediciones de una foto (`mnemos_core::EditSummary`).
export interface Ediciones {
  current: number | null; // versión que se ve, o null si se ve el original
  versions: VersionEdicion[]; // de la más antigua a la más nueva
  damaged: string | null; // por qué no se puede usar la receta
  writable: boolean; // false si la receta es de una versión más nueva
}

export function ediciones(id: number): Promise<Ediciones> {
  return invoke("ediciones", { id });
}

// «Guardar como original»: añade una versión y la hace actual. Devuelve su
// número. El archivo original no se toca.
export function guardarEdicion(
  id: number,
  geometria: Geometria,
): Promise<number> {
  return invoke("guardar_edicion", { id, geometria });
}

// «Guardar como copia»: crea `nombre (N).ext` junto al original con la
// edición aplicada y devuelve el id de la foto nueva.
export function guardarCopia(
  id: number,
  geometria: Geometria,
): Promise<number> {
  return invoke("guardar_copia", { id, geometria });
}

// Muestra una versión, o el original con `null` («Volver al original»).
export function elegirVersion(
  id: number,
  version: number | null,
): Promise<void> {
  return invoke("elegir_version", { id, version });
}

// Duplicados exactos (spec 010). Reflejan `mnemos_core::duplicates`. Solo
// consultan: nada se borra ni se mueve.
export interface ResumenDuplicados {
  groups: number;
  extra_copies: number; // en cada grupo, todas las copias menos una
  extra_bytes: number;
}

export interface CopiaDuplicada {
  id: number;
  rel_path: string;
  size_bytes: number;
  date: number; // valor por el que se ordena (hora local de captura o de modificación): no se muestra
  day: string; // "2024-08-17": su día (spec 022)
  favorite: boolean;
  archived: boolean;
  exists: boolean; // false: foto desaparecida del disco
  media_kind: "foto" | "video"; // spec 019
  duration_ms: number | null;
  in_stack: boolean; // la copia está en una pila (spec 023)
}

export interface GrupoDuplicado {
  content_hash: string;
  date: number;
  copies: CopiaDuplicada[]; // por orden de llegada a la biblioteca
}

export interface CursorDuplicados {
  date: number;
  content_hash: string;
}

export interface PaginaDuplicados {
  groups: GrupoDuplicado[];
  next: CursorDuplicados | null;
}

export function duplicadosResumen(): Promise<ResumenDuplicados> {
  return invoke("duplicados_resumen");
}

export function duplicadosGrupos(
  despues: CursorDuplicados | null,
  limite: number,
): Promise<PaginaDuplicados> {
  return invoke("duplicados_grupos", { despues, limite });
}

// Papelera (spec 015). Refleja `mnemos_core::trash` y los comandos de
// `src-tauri/src/papelera.rs`.

// Días que pasa una foto en la Papelera antes de eliminarse para siempre.
export const DIAS_PAPELERA = 30;

// Enviar y restaurar no tocan los archivos y devuelven `Movidas`, para
// «Deshacer» con `deshacerMovidas`.
export function enviarAPapelera(
  ids: number[],
  alcance?: Alcance,
): Promise<Movidas> {
  return invoke("enviar_a_papelera", { ids, alcance: alcance ?? null });
}

export function restaurar(ids: number[], alcance?: Alcance): Promise<Movidas> {
  return invoke("restaurar", { ids, alcance: alcance ?? null });
}

// Borran originales: la interfaz pide confirmación antes. Vuelven enseguida;
// el avance y el resultado llegan como eventos `papelera`.
export function eliminarParaSiempre(
  ids: number[],
  alcance?: Alcance,
): Promise<void> {
  return invoke("eliminar_para_siempre", { ids, alcance: alcance ?? null });
}

export function vaciarPapelera(): Promise<void> {
  return invoke("vaciar_papelera");
}

// Elimina lo que lleva 30 días. Se pide al abrir la biblioteca y cada hora.
// Con el reloj adelantado avisa con `reloj_adelantado` y no borra; si el
// usuario confirma, se vuelve a pedir con `confiarReloj`.
export function vaciadoAutomatico(confiarReloj = false): Promise<void> {
  return invoke("vaciado_automatico", { confiarReloj });
}

export interface EventoPapelera {
  estado: "en_curso" | "terminado" | "reloj_adelantado" | "fallido";
  motivo: "seleccion" | "vaciar" | "automatico";
  hechas: number;
  total: number;
  eliminadas: number[]; // ids que ya no existen
  fallidas: { ruta: string; motivo: string }[]; // siguen en la Papelera
  caducadas: number; // con `reloj_adelantado`
  mensaje: string | null; // con `fallido`
}

// Fotos desaparecidas (decisión 012): «Olvidar» quita sus filas de la base,
// con sus álbumes y etiquetas, sin tocar ningún archivo. La interfaz pide
// confirmación antes; el núcleo vuelve a mirar el disco y no olvida las que
// tienen archivo (`kept`).
export interface InformeOlvido {
  forgotten: number[];
  kept: { id: number; rel_path: string; reason: string }[];
}

export function olvidarDesaparecidas(ids: number[]): Promise<InformeOlvido> {
  return invoke("olvidar_desaparecidas", { ids });
}

// Ajustes (spec 013): tema de la interfaz. La página lo aplica con
// `data-tema`; el núcleo ajusta la ventana y lo guarda para el próximo arranque.
export type Tema = "sistema" | "claro" | "oscuro";

export function ponerTema(tema: Tema): Promise<void> {
  return invoke("poner_tema", { tema });
}

// Pase de diapositivas (spec 028): velocidad y orden, guardados en la
// configuración de la aplicación como el tema (`configuracion::Diapositivas`).
export type SegundosDiapositiva = 3 | 5 | 10;

export interface AjustesDiapositivas {
  segundos: SegundosDiapositiva; // por defecto 5
  aleatorio: boolean; // por defecto false
}

/** Ajustes guardados del pase; sin configuración, 5 s y en orden. */
export function ajustesDiapositivas(): Promise<AjustesDiapositivas> {
  return invoke("ajustes_diapositivas");
}

/** Guarda los ajustes del pase y devuelve lo guardado (otros segundos → 5). */
export function guardarDiapositivas(
  segundos: SegundosDiapositiva,
  aleatorio: boolean,
): Promise<AjustesDiapositivas> {
  return invoke("guardar_diapositivas", { segundos, aleatorio });
}

// Una foto del pase (`mnemos_core::Slide`).
export interface Diapositiva {
  id: number;
  edit_version: number | null; // versión de la edición que se ve (spec 009)
}

/** Fotos de una vista para el pase, en su orden y sin vídeos. */
export function diapositivas(vista: Vista): Promise<Diapositiva[]> {
  return invoke("diapositivas", { vista });
}

/** Resultados de una búsqueda para el pase: solo texto o texto con filtros. */
export function diapositivasBusqueda(
  consulta: string | { texto: string; filtros: Filtros },
): Promise<Diapositiva[]> {
  return invoke("diapositivas_busqueda", { consulta });
}

// Vista de carpetas (spec 028): el árbol de `Originales/` o el de los orígenes
// de cada importación (`mnemos_core::FolderNode`).
export type TipoCarpeta = "biblioteca" | "origen";

// Una importación anotada (`mnemos_core::ImportInfo`).
export interface ImportacionInfo {
  id: number;
  source_name: string; // nombre de la carpeta elegida, nunca su ruta
  started_at: number; // segundos desde la época Unix
  copied: number; // fotos que copió
}

export interface NodoCarpeta {
  name: string; // último componente; en Origen, primer nivel = carpeta importada
  path: string; // con '/', relativa a la biblioteca o al origen ("" en una importación)
  folder: number | null; // id para { carpeta } o { carpeta_origen }; null si no tiene fotos directamente
  photos: number; // tarjetas directamente en la carpeta
  photos_total: number; // con las de las subcarpetas
  cover: number | null;
  cover_edit_version: number | null;
  import: ImportacionInfo | null; // solo en Origen, en el primer nivel
  children: NodoCarpeta[];
}

export function arbolCarpetas(tipo: TipoCarpeta): Promise<NodoCarpeta[]> {
  return invoke("arbol_carpetas", { tipo });
}

/** Alterna la pantalla completa de la ventana y devuelve el estado nuevo. */
export function alternarPantallaCompleta(): Promise<boolean> {
  return invoke("alternar_pantalla_completa");
}

export function estaEnPantallaCompleta(): Promise<boolean> {
  return invoke("pantalla_completa");
}

// Etiquetas (spec 016). Solo cambian la base de datos.

export interface Etiqueta {
  id: number;
  name: string;
  photos: number;
  /** Id de la foto más reciente, para la portada. */
  cover: number | null;
  cover_edit_version: number | null;
}

export interface UsoEtiqueta {
  tag: number;
  /** Cuántas fotos de la selección la tienen. */
  photos: number;
}

/** Al renombrar: hecho, o ya existe otra con ese nombre (para ofrecer unir). */
export type Renombrado = { hecho: Etiqueta } | { existe: Etiqueta };

export function etiquetas(): Promise<Etiqueta[]> {
  return invoke("etiquetas");
}

export function crearEtiqueta(nombre: string): Promise<Etiqueta> {
  return invoke("crear_etiqueta", { nombre });
}

export function renombrarEtiqueta(
  id: number,
  nombre: string,
): Promise<Renombrado> {
  return invoke("renombrar_etiqueta", { id, nombre });
}

export function unirEtiquetas(desde: number, en: number): Promise<Etiqueta> {
  return invoke("unir_etiquetas", { desde, en });
}

/** Devuelve las fotos que tenía, para «Deshacer». */
export function borrarEtiqueta(id: number): Promise<number[]> {
  return invoke("borrar_etiqueta", { id });
}

/** Devuelve las fotos que no la tenían, para «Deshacer». */
export function ponerEtiqueta(
  ids: number[],
  etiqueta: number,
  alcance?: Alcance,
): Promise<number[]> {
  return invoke("poner_etiqueta", { ids, etiqueta, alcance: alcance ?? null });
}

/** Devuelve las fotos que la tenían, para «Deshacer». */
export function quitarEtiqueta(
  ids: number[],
  etiqueta: number,
  alcance?: Alcance,
): Promise<number[]> {
  return invoke("quitar_etiqueta", { ids, etiqueta, alcance: alcance ?? null });
}

export function etiquetasDeFoto(id: number): Promise<Etiqueta[]> {
  return invoke("etiquetas_de_foto", { id });
}

export function usoEtiquetas(
  ids: number[],
  alcance?: Alcance,
): Promise<UsoEtiqueta[]> {
  return invoke("uso_etiquetas", { ids, alcance: alcance ?? null });
}

// Las otras fotos con la misma huella (spec 018). Comparten la receta de
// edición: el editor avisa antes de guardar como original.
export function copiasIdenticas(id: number): Promise<CopiaDuplicada[]> {
  return invoke("copias_identicas", { id });
}

// Álbumes (spec 014). Solo cambian la base de datos: ninguno borra fotos.

export interface Album {
  id: number;
  name: string;
  /** Número de fotos, archivadas incluidas. */
  photos: number;
  /** La foto más reciente, que hace de portada; `null` si está vacío. */
  cover: number | null;
  cover_edit_version: number | null;
  /** Fechas (segundos Unix) de la foto más antigua y la más reciente. */
  first: number | null;
  last: number | null;
  updated_at: number;
}

/** Del modificado más recientemente al más antiguo. */
export function albumes(): Promise<Album[]> {
  return invoke("albumes");
}

export function album(id: number): Promise<Album> {
  return invoke("album", { id });
}

/** Crea un álbum con las fotos `ids` (o vacío). */
export function crearAlbum(
  nombre: string,
  ids: number[] = [],
  alcance?: Alcance,
): Promise<Album> {
  return invoke("crear_album", { nombre, ids, alcance: alcance ?? null });
}

/** Devuelve el nombre tal como ha quedado. */
export function renombrarAlbum(id: number, nombre: string): Promise<string> {
  return invoke("renombrar_album", { id, nombre });
}

/** Elimina el álbum; sus fotos siguen en la biblioteca. */
export function eliminarAlbum(id: number): Promise<void> {
  return invoke("eliminar_album", { id });
}

/** Devuelve las fotos que no estaban en el álbum. */
export function anadirAAlbum(
  album: number,
  ids: number[],
  alcance?: Alcance,
): Promise<number[]> {
  return invoke("anadir_a_album", { album, ids, alcance: alcance ?? null });
}

/** Devuelve las fotos que estaban, para «Deshacer». */
export function quitarDeAlbum(
  album: number,
  ids: number[],
  alcance?: Alcance,
): Promise<number[]> {
  return invoke("quitar_de_album", { album, ids, alcance: alcance ?? null });
}

// Explorar (spec 021).

/** Tarjeta de Recuerdos: fotos de esta semana de hace `years_ago` años. */
export interface Recuerdo {
  years_ago: number;
  /** Rango `[desde, hasta)` en segundos Unix, para la vista `{ rango }`. */
  desde: number;
  hasta: number;
  photos: number;
  cover: number;
  cover_edit_version: number | null;
}

export interface TarjetaColeccion {
  collection: Coleccion;
  photos: number;
  cover: number;
  cover_edit_version: number | null;
  /** Duración de la portada si es un vídeo. */
  cover_duration_ms: number | null;
  /** Solo en «Añadidas recientemente»: segundos Unix de la última importación. */
  last_import: number | null;
  /** Solo en «Archivos grandes»: la suma de sus tamaños en bytes. */
  total_bytes: number | null;
}

export interface Explorar {
  memories: Recuerdo[];
  collections: TarjetaColeccion[];
  /** Las 10 etiquetas con más fotos. */
  tags: Etiqueta[];
  tags_total: number;
  /** Los 12 lugares con más fotos (spec 026). */
  places: TarjetaLugar[];
  places_total: number;
}

export function explorar(): Promise<Explorar> {
  return invoke("explorar");
}

// Lugares sin conexión (spec 026).

/** Ciudad de la lista de GeoNames que tiene alguna foto en la biblioteca. */
export interface Lugar {
  id: number;
  name: string;
  region: string;
  country_code: string;
  /** Nombre del país en español. */
  country: string;
  latitude: number;
  longitude: number;
}

export interface TarjetaLugar {
  place: Lugar;
  photos: number;
  cover: number;
  cover_edit_version: number | null;
  /** Duración de la portada si es un vídeo. */
  cover_duration_ms: number | null;
}

/** Todos los lugares, de más a menos fotos. */
export function lugares(): Promise<TarjetaLugar[]> {
  return invoke("lugares");
}

/** El lugar de una foto, o `null` si no tiene. */
export function lugarDeFoto(id: number): Promise<Lugar | null> {
  return invoke("lugar_de_foto", { id });
}

/** Trabajos pendientes y fallidos de la cola en segundo plano. */
export interface EstadoTrabajos {
  pending: number;
  failed: number;
}

export function estadoTrabajos(): Promise<EstadoTrabajos> {
  return invoke("estado_trabajos");
}

// Evento `trabajos`: avance de un paso de la cola (hoy solo `lugar`).
export interface EventoTrabajos {
  step: "lugar";
  done: number;
  total: number;
}

// Lo que emite la lectura en segundo plano de los metadatos al abrir (evento
// `metadatos`): cuántas fotos se han leído.
export interface EventoMetadatos {
  leidas: number;
}

// Pilas (spec 023). Reflejan `mnemos_core::stacks` y los comandos de
// `src-tauri/src/pilas.rs`.

// Lo que hace falta para deshacer un cambio de pilas. La interfaz lo guarda
// tal cual y lo devuelve a `deshacerPila`; no necesita entenderlo.
export type DeshacerPila = unknown;

// Evento `pilas`: la agrupación automática al abrir la biblioteca ha creado o
// ampliado `agrupadas` pilas (solo se emite si son más de cero).
export interface EventoPilas {
  agrupadas: number;
}

export function apilar(ids: number[]): Promise<DeshacerPila> {
  return invoke("apilar", { ids });
}

export function desapilar(pilas: number[]): Promise<DeshacerPila> {
  return invoke("desapilar", { pilas });
}

export function usarComoPortada(foto: number): Promise<DeshacerPila> {
  return invoke("usar_como_portada", { foto });
}

// Ids de las fotos de una pila: la portada primero y luego por fecha.
export function fotosDePila(pila: number): Promise<number[]> {
  return invoke("pila", { pila });
}

export function deshacerPila(deshacer: DeshacerPila): Promise<void> {
  return invoke("deshacer_pila", { deshacer });
}

// Deshace un archivado, un envío a la Papelera o una restauración con lo que
// devolvió el comando: las fotos vuelven a su estado y a sus pilas.
export function deshacerMovidas(movidas: Movidas): Promise<void> {
  return invoke("deshacer_movidas", { movidas });
}

// Cuántas fotos toca una acción con alcance «pila» sobre estos ids, para
// avisos como «Se eliminarán N fotos para siempre».
export function recuentoPila(ids: number[]): Promise<number> {
  return invoke("recuento_pila", { ids });
}
