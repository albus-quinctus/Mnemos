// Sección que se ve en el panel principal. El menú lateral la cambia.
import type { Vista } from "$lib/biblioteca";
import type { Posicion } from "$lib/carpetas/carpetas";
import { limpiarBusqueda } from "$lib/busqueda/busqueda.svelte";
import { limpiarSeleccion } from "$lib/seleccion/seleccion.svelte";

export type Seccion =
  | "fotos"
  | "explorar"
  | "albumes"
  | "carpetas"
  | "etiquetas"
  | "favoritos"
  | "archivo"
  | "papelera"
  | "duplicados";

// En la sección Álbumes, `album` es el álbum abierto, o `null` para ver la
// lista (spec 014). Lo mismo con `etiqueta` en la sección Etiquetas (spec 016)
// y con `explorar` en Explorar (spec 021): la colección o el recuerdo abierto.
export const navegacion = $state({
  seccion: "fotos" as Seccion,
  album: null as number | null,
  etiqueta: null as number | null,
  explorar: null as AbiertoEnExplorar | null,
  // En Carpetas (spec 028): la pestaña y la carpeta abierta dentro del árbol.
  carpeta: { tipo: "biblioteca", importacion: null, ruta: "" } as Posicion,
  // La pila abierta (spec 023), encima de cualquier sección; `null` si no hay.
  pila: null as number | null,
});

/** Lo abierto desde Explorar: su vista y el título de su cabecera. */
export interface AbiertoEnExplorar {
  vista: Vista;
  titulo: string;
  /** Texto tras el número de elementos, como el rango de un recuerdo. */
  detalle?: string;
  /** Desde dónde se abrió, para el botón de volver de la cabecera. */
  origen?: "ajustes";
}

/** Cambia de sección. Una búsqueda en marcha y la selección se pierden. */
export function irA(seccion: Seccion) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = seccion;
  navegacion.album = null;
  navegacion.etiqueta = null;
  navegacion.explorar = null;
  navegacion.pila = null;
  // Carpetas se abre en la raíz de la última pestaña vista.
  navegacion.carpeta = { tipo: navegacion.carpeta.tipo, importacion: null, ruta: "" };
}

/** Abre una pila encima de lo que se ve (spec 023). La selección se pierde. */
export function abrirPila(id: number) {
  limpiarSeleccion();
  navegacion.pila = id;
}

/** Vuelve de la pila a donde se estaba. */
export function cerrarPila() {
  limpiarSeleccion();
  navegacion.pila = null;
}

/** Abre una colección o un recuerdo dentro de la sección Explorar. */
export function abrirEnExplorar(abierto: AbiertoEnExplorar) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = "explorar";
  navegacion.album = null;
  navegacion.etiqueta = null;
  navegacion.explorar = abierto;
}

/** Abre un álbum dentro de la sección Álbumes. */
export function abrirAlbum(id: number) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = "albumes";
  navegacion.album = id;
  navegacion.etiqueta = null;
  navegacion.explorar = null;
}

/** Abre las fotos de una etiqueta dentro de la sección Etiquetas. */
export function abrirEtiqueta(id: number) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = "etiquetas";
  navegacion.album = null;
  navegacion.etiqueta = id;
  navegacion.explorar = null;
}

/** Abre una carpeta de la vista Carpetas (spec 028), encima de lo que haya. */
export function abrirCarpeta(posicion: Posicion) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = "carpetas";
  navegacion.album = null;
  navegacion.etiqueta = null;
  navegacion.explorar = null;
  navegacion.pila = null;
  navegacion.carpeta = posicion;
}
