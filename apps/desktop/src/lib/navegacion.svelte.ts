// Sección que se ve en el panel principal. El menú lateral la cambia.
import type { Lugar, Vista } from "$lib/biblioteca";
import { limpiarBusqueda } from "$lib/busqueda/busqueda.svelte";
import { subtituloLugar } from "$lib/explorar/explorar";
import { limpiarSeleccion } from "$lib/seleccion/seleccion.svelte";

export type Seccion =
  | "fotos"
  | "explorar"
  | "albumes"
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
  // «Todos los lugares» (spec 026), dentro de Explorar.
  todosLugares: false,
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
  /** Pone `detalle` delante del número de elementos (un lugar: «Asturias, España · 128 elementos»). */
  detalleDelante?: boolean;
}

/** Cambia de sección. Una búsqueda en marcha y la selección se pierden. */
export function irA(seccion: Seccion) {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = seccion;
  navegacion.album = null;
  navegacion.etiqueta = null;
  navegacion.explorar = null;
  navegacion.todosLugares = false;
  navegacion.pila = null;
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
  navegacion.todosLugares = false;
  navegacion.explorar = abierto;
}

/** Abre las fotos de un lugar dentro de Explorar (spec 026). */
export function abrirLugar(lugar: Lugar) {
  abrirEnExplorar({
    vista: { lugar: lugar.id },
    titulo: lugar.name,
    detalle: subtituloLugar(lugar),
    detalleDelante: true,
  });
}

/** Abre «Todos los lugares» dentro de Explorar (spec 026). */
export function abrirTodosLosLugares() {
  limpiarBusqueda();
  limpiarSeleccion();
  navegacion.seccion = "explorar";
  navegacion.album = null;
  navegacion.etiqueta = null;
  navegacion.explorar = null;
  navegacion.todosLugares = true;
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
