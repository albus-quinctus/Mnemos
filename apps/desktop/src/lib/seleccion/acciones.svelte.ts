// Acciones sobre la selección (spec 006): favoritos y archivo, con un aviso
// de 8 s para deshacer. Cada acción va al núcleo en una sola transacción: si
// falla, nada cambia y la selección se conserva para reintentar.

import {
  anadirAAlbum,
  apilar,
  archivar,
  crearAlbum,
  desapilar,
  deshacerMovidas,
  deshacerPila,
  enviarAPapelera,
  marcarFavoritos,
  quitarDeAlbum,
  restaurar,
  type Alcance,
  type FotoCuadricula,
} from "../biblioteca";
import { avisarCambio } from "../cambios.svelte";
import { abrirAlbum } from "../navegacion.svelte";
import { alcanceDeLaSeleccion } from "../pilas/alcance";
import { textoDePilas, textoFotos, textoPilas } from "../pilas/pilas";
import { alFallar, limpiarSeleccion, seleccion } from "./seleccion.svelte";

export const DURACION_AVISO = 8000;

export interface Aviso {
  texto: string;
  /** Acción del botón del aviso. Por defecto se llama «Deshacer». */
  deshacer?: () => Promise<void>;
  etiqueta?: string;
  error?: boolean;
}

export const avisos = $state({ actual: null as Aviso | null, ocupado: false });

let temporizador: ReturnType<typeof setTimeout> | undefined;

export function mostrarAviso(aviso: Aviso) {
  clearTimeout(temporizador);
  avisos.actual = aviso;
  temporizador = setTimeout(cerrarAviso, DURACION_AVISO);
}

export function cerrarAviso() {
  clearTimeout(temporizador);
  avisos.actual = null;
}

// Los fallos de seleccionar (rango, día, Ctrl + A) también salen en el aviso.
alFallar((e) => mostrarAviso({ texto: mensajeDeError(e), error: true }));

function mensajeDeError(e: unknown): string {
  return `No se ha podido completar: ${String(e)}`;
}

// Las cuadrículas montadas dicen lo que saben de sus fotos cargadas, para que
// la barra sepa si la estrella añade o quita.
const fuentes = new Set<(id: number) => FotoCuadricula | undefined>();

export function registrarFotos(fuente: (id: number) => FotoCuadricula | undefined) {
  fuentes.add(fuente);
  return () => fuentes.delete(fuente);
}

/** Lo que las cuadrículas montadas saben de la foto `id`, si la tienen cargada. */
export function conocida(id: number): FotoCuadricula | undefined {
  for (const fuente of fuentes) {
    const foto = fuente(id);
    if (foto) return foto;
  }
  return undefined;
}

/** Si todas las fotos seleccionadas son favoritas según lo que hay cargado. */
export function todasFavoritas(): boolean {
  if (seleccion.ids.size === 0) return false;
  for (const id of seleccion.ids) if (!conocida(id)?.favorite) return false;
  return true;
}

/**
 * Fotos de verdad que hay tras las tarjetas seleccionadas: cada pila cuenta
 * todas las suyas (spec 023). Las tarjetas sin cargar cuentan como una foto.
 */
export function fotosSeleccionadas(): number {
  let n = 0;
  for (const id of seleccion.ids) n += conocida(id)?.stack?.photos ?? 1;
  return n;
}

/** Ids de las pilas que hay en la selección (spec 023). */
export function pilasSeleccionadas(): number[] {
  const pilas: number[] = [];
  for (const id of seleccion.ids) {
    const pila = conocida(id)?.stack;
    if (pila) pilas.push(pila.id);
  }
  return pilas;
}

/** Si todas las tarjetas seleccionadas son pilas (spec 023). */
function sonTodasPilas(): boolean {
  return seleccion.ids.size > 0 && pilasSeleccionadas().length === seleccion.ids.size;
}

/**
 * «Apilar» pide dos o más tarjetas y no mezcla archivadas con las que no lo
 * están (la búsqueda enseña las dos). Devuelve la pista cuando no se puede.
 */
export function pistaApilar(): string | null {
  if (seleccion.ids.size < 2) return "Elige dos o más fotos para apilarlas";
  let archivadas = 0;
  let sueltas = 0;
  for (const id of seleccion.ids) {
    const foto = conocida(id);
    if (!foto) continue;
    if (foto.archived) archivadas++;
    else sueltas++;
  }
  if (archivadas > 0 && sueltas > 0) return "No se pueden apilar fotos archivadas con otras que no lo están";
  return null;
}

/** Si se está en la vista Archivo. */
export function enArchivo(): boolean {
  return "vista" in seleccion.ambito && seleccion.ambito.vista === "archivo";
}

/**
 * La barra desarchiva en Archivo y, en el resto (búsqueda, álbumes…), cuando
 * todas las fotos seleccionadas ya están archivadas; si no, archiva.
 */
export function tocaDesarchivar(): boolean {
  if (enArchivo()) return true;
  if (seleccion.ids.size === 0) return false;
  for (const id of seleccion.ids) if (!conocida(id)?.archived) return false;
  return true;
}

/** En la Papelera (spec 015) la barra restaura y elimina para siempre. */
export function enPapelera(): boolean {
  return "vista" in seleccion.ambito && seleccion.ambito.vista === "papelera";
}

/** El álbum abierto (spec 014), donde la barra ofrece «Quitar del álbum». */
export function albumAbierto(): number | null {
  const ambito = seleccion.ambito;
  if (!("vista" in ambito)) return null;
  const vista = ambito.vista;
  return typeof vista === "object" && "album" in vista ? vista.album : null;
}

// «1 foto archivada», «3 fotos archivadas».
export function fotosTexto(n: number, participio: string): string {
  return n === 1 ? `1 foto ${participio}` : `${n.toLocaleString("es")} fotos ${participio}s`;
}

export async function ejecutar(accion: () => Promise<void>) {
  if (avisos.ocupado) return;
  avisos.ocupado = true;
  try {
    await accion();
  } catch (e) {
    mostrarAviso({ texto: mensajeDeError(e), error: true });
  } finally {
    avisos.ocupado = false;
  }
}

/**
 * Estrella de la barra: marca todas como favoritas; solo quita si todas lo
 * eran ya. Las fotos sin cargar no se conocen: si al marcar no cambia
 * ninguna, es que todas lo eran y se quitan.
 */
export function alternarFavoritos() {
  return ejecutar(async () => {
    const ids = [...seleccion.ids];
    let favorito = !todasFavoritas();
    const alcance = alcanceDeLaSeleccion();
    let cambiadas = await marcarFavoritos(ids, favorito, alcance);
    if (favorito && cambiadas.length === 0) {
      favorito = false;
      cambiadas = await marcarFavoritos(ids, false, alcance);
    }
    terminar(
      favorito
        ? `${fotosTexto(cambiadas.length, "añadida")} a Favoritos`
        : `${fotosTexto(cambiadas.length, "quitada")} de Favoritos`,
      // Las fotos que cambiaron, tal cual: sin ampliar a sus pilas, para no
      // tocar las que ya estaban como estaban.
      () => marcarFavoritos(cambiadas, !favorito, "foto"),
    );
  });
}

/** Archivar o, si ya lo están (o dentro de Archivo), desarchivar. */
export function alternarArchivo() {
  return ejecutar(async () => {
    let archivada = !tocaDesarchivar();
    const pilas = sonTodasPilas() ? seleccion.ids.size : 0;
    const ids = [...seleccion.ids];
    const alcance = alcanceDeLaSeleccion();
    let movidas = await archivar(ids, archivada, alcance);
    // Como la estrella: si al archivar no cambia ninguna, es que ya lo
    // estaban todas (alguna sin cargar) y se desarchivan.
    if (archivada && movidas.changed.length === 0) {
      archivada = false;
      movidas = await archivar(ids, false, alcance);
    }
    const participio = archivada ? "archivada" : "desarchivada";
    terminar(
      pilas > 0
        ? textoDePilas(pilas, movidas.changed.length, participio)
        : fotosTexto(movidas.changed.length, participio),
      () => deshacerMovidas(movidas),
    );
  });
}

/**
 * Envía la selección a la Papelera (spec 015). No toca los archivos, así
 * que no pide confirmación: el aviso permite deshacer.
 */
export function enviarSeleccionAPapelera() {
  return ejecutar(async () => {
    const pilas = sonTodasPilas() ? seleccion.ids.size : 0;
    const movidas = await enviarAPapelera([...seleccion.ids], alcanceDeLaSeleccion());
    terminar(
      pilas > 0
        ? textoDePilas(pilas, movidas.changed.length, "enviada", " a la Papelera")
        : `${fotosTexto(movidas.changed.length, "movida")} a la papelera`,
      () => deshacerMovidas(movidas),
    );
  });
}

/** «Apilar» de la barra (spec 023): las tarjetas elegidas pasan a ser una pila. */
export function apilarSeleccion() {
  if (pistaApilar() !== null) return;
  return ejecutar(async () => {
    const fotos = fotosSeleccionadas();
    const antes = await apilar([...seleccion.ids]);
    terminar(`${textoFotos(fotos)} apiladas`, () => deshacerPila(antes));
  });
}

/** «Desapilar» de la barra: las fotos de las pilas elegidas vuelven a ir sueltas. */
export function desapilarSeleccion() {
  const pilas = [...new Set(pilasSeleccionadas())];
  if (pilas.length === 0) return;
  return ejecutar(async () => {
    const fotos = pilas.reduce((n, id) => n + (pilaPorId(id)?.photos ?? 0), 0);
    const antes = await desapilar(pilas);
    terminar(
      pilas.length === 1
        ? `Pila deshecha: ${textoFotos(fotos)} sueltas`
        : `${textoPilas(pilas.length)} deshechas: ${textoFotos(fotos)} sueltas`,
      () => deshacerPila(antes),
    );
  });
}

function pilaPorId(id: number) {
  for (const sel of seleccion.ids) {
    const pila = conocida(sel)?.stack;
    if (pila?.id === id) return pila;
  }
  return undefined;
}

/**
 * Añade la selección a un álbum (spec 014). Las que ya estaban no cuentan.
 * El aviso ofrece «Ver álbum» en lugar de «Deshacer».
 */
export function anadirSeleccionAAlbum(album: number, nombre: string) {
  return ejecutar(async () => {
    const cambiadas = await anadirAAlbum(album, [...seleccion.ids], alcanceDeLaSeleccion());
    avisarAnadidas(cambiadas.length, album, nombre);
  });
}

/**
 * «Nuevo álbum…» de la barra: crea el álbum con la selección. Devuelve el
 * error para el diálogo, o null.
 */
export async function crearAlbumConSeleccion(nombre: string): Promise<string | null> {
  try {
    const album = await crearAlbum(nombre, [...seleccion.ids], alcanceDeLaSeleccion());
    avisarAnadidas(album.photos, album.id, album.name);
    return null;
  } catch (e) {
    return String(e);
  }
}

function avisarAnadidas(n: number, album: number, nombre: string) {
  limpiarSeleccion();
  avisarCambio();
  mostrarAviso({
    texto:
      n === 0
        ? `Ya estaban en «${nombre}»`
        : `${fotosTexto(n, "añadida")} a «${nombre}»`,
    etiqueta: "Ver álbum",
    deshacer: async () => abrirAlbum(album),
  });
}

/** Dentro de un álbum: quita la selección del álbum, no de la biblioteca. */
export function quitarSeleccionDeAlbum() {
  const album = albumAbierto();
  if (album === null) return;
  return ejecutar(async () => {
    const cambiadas = await quitarDeAlbum(album, [...seleccion.ids], alcanceDeLaSeleccion());
    terminar(`${fotosTexto(cambiadas.length, "quitada")} del álbum`, () =>
      anadirAAlbum(album, cambiadas, "foto"),
    );
  });
}

/** Saca la selección de la Papelera, con «Deshacer». */
export function restaurarSeleccion() {
  return ejecutar(async () => {
    const movidas = await restaurar([...seleccion.ids]);
    terminar(fotosTexto(movidas.changed.length, "restaurada"), () =>
      deshacerMovidas(movidas),
    );
  });
}

/** Restaurar desde el visor de la Papelera, con «Deshacer». */
export async function restaurarFoto(id: number): Promise<boolean> {
  let movidas;
  try {
    movidas = await restaurar([id]);
  } catch (e) {
    mostrarAviso({ texto: mensajeDeError(e), error: true });
    return false;
  }
  mostrarAviso({
    texto: fotosTexto(1, "restaurada"),
    deshacer: async () => {
      await deshacerMovidas(movidas);
      avisarCambio();
    },
  });
  return true;
}

// Tras una acción correcta se quita la selección y las cuadrículas recargan.
export function terminar(texto: string, revertir: () => Promise<unknown>) {
  limpiarSeleccion();
  avisarCambio();
  mostrarAviso({
    texto,
    deshacer: async () => {
      await revertir();
      avisarCambio();
    },
  });
}

/** Botón «Deshacer» del aviso. */
export function deshacer() {
  const aviso = avisos.actual;
  if (!aviso?.deshacer) return;
  cerrarAviso();
  return ejecutar(aviso.deshacer);
}

// Una sola foto, desde el visor (spec 006, tarea 11). Devuelven si se ha
// aplicado; si falla, sale el error en el aviso y nada cambia.

/** Estrella o tecla F del visor. */
export async function marcarFavorita(
  id: number,
  favorito: boolean,
  alcance?: Alcance,
): Promise<boolean> {
  try {
    await marcarFavoritos([id], favorito, alcance);
    return true;
  } catch (e) {
    mostrarAviso({ texto: mensajeDeError(e), error: true });
    return false;
  }
}

/** Archivar o desarchivar desde el visor, con «Deshacer» en el aviso. */
export async function archivarFoto(
  id: number,
  archivada: boolean,
  alcance?: Alcance,
): Promise<boolean> {
  let movidas;
  try {
    movidas = await archivar([id], archivada, alcance);
  } catch (e) {
    mostrarAviso({ texto: mensajeDeError(e), error: true });
    return false;
  }
  mostrarAviso({
    texto: fotosTexto(1, archivada ? "archivada" : "desarchivada"),
    deshacer: async () => {
      await deshacerMovidas(movidas);
      avisarCambio();
    },
  });
  return true;
}

/** Enviar a la Papelera desde el visor (spec 015), con «Deshacer». */
export async function enviarFotoAPapelera(id: number, alcance?: Alcance): Promise<boolean> {
  let movidas;
  try {
    movidas = await enviarAPapelera([id], alcance);
  } catch (e) {
    mostrarAviso({ texto: mensajeDeError(e), error: true });
    return false;
  }
  mostrarAviso({
    texto: `${fotosTexto(1, "movida")} a la papelera`,
    deshacer: async () => {
      await deshacerMovidas(movidas);
      avisarCambio();
    },
  });
  return true;
}

/** Tecla de enviar a la Papelera: `Supr`, o `Retroceso` (macOS no tiene `Supr`). */
export function esTeclaPapelera(e: KeyboardEvent): boolean {
  return e.key === "Delete" || e.key === "Backspace";
}
