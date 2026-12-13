// Estado del campo de búsqueda (spec 003) y de los filtros (spec 024).
// `texto` y `filtros` es lo que hay escrito o elegido; `consulta` y
// `aplicados`, lo que se está buscando: llegan 200 ms después del último cambio.

import { opcionesFiltros, type Filtros, type OpcionesFiltros } from "#lib/biblioteca.ts";
import { normalizar, sinFiltros } from "./filtros";

const ESPERA = 200;

export const busqueda = $state({
  texto: "",
  consulta: "",
  filtros: {} as Filtros,
  aplicados: {} as Filtros,
  panelAbierto: false,
  // Cuántos resultados tiene lo que se ve; lo pone la cuadrícula de resultados.
  resultados: null as number | null,
  // Cámaras, objetivos, álbumes y etiquetas para el panel; `null` hasta cargarlas.
  opciones: null as OpcionesFiltros | null,
  // Sin biblioteca abierta no hay nada que buscar.
  disponible: false,
});

let temporizador: ReturnType<typeof setTimeout> | undefined;
let temporizadorFiltros: ReturnType<typeof setTimeout> | undefined;

/** Hay texto o filtros aplicados: se ven resultados en vez de la vista. */
export function buscando(): boolean {
  return busqueda.consulta !== "" || !sinFiltros(busqueda.aplicados);
}

export function escribir(texto: string) {
  busqueda.texto = texto;
  clearTimeout(temporizador);
  temporizador = setTimeout(() => (busqueda.consulta = texto.trim()), ESPERA);
}

/** Cambia los filtros; se aplican 200 ms después del último cambio. */
export function ponerFiltros(filtros: Filtros) {
  busqueda.filtros = normalizar(filtros);
  clearTimeout(temporizadorFiltros);
  temporizadorFiltros = setTimeout(() => {
    busqueda.aplicados = busqueda.filtros;
  }, ESPERA);
}

/** «Borrar filtros»: sin esperar. */
export function borrarFiltros() {
  clearTimeout(temporizadorFiltros);
  busqueda.filtros = {};
  busqueda.aplicados = {};
}

export function alternarPanel(abierto = !busqueda.panelAbierto) {
  busqueda.panelAbierto = abierto;
}

/** Vuelve a la biblioteca entera: sin texto y sin filtros. */
export function limpiarBusqueda() {
  clearTimeout(temporizador);
  busqueda.texto = "";
  busqueda.consulta = "";
  busqueda.panelAbierto = false;
  busqueda.resultados = null;
  busqueda.opciones = null;
  borrarFiltros();
}

/** Lee las opciones del panel; se repite al abrirlo por si la biblioteca ha cambiado. */
export async function cargarOpciones() {
  try {
    busqueda.opciones = await opcionesFiltros();
  } catch {
    // Sin opciones el panel sigue sirviendo para el resto de filtros.
  }
}
