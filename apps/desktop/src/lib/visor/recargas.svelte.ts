import { SvelteMap } from "svelte/reactivity";

// Cambios de lo que se ve de cada foto (guardar una edición, elegir otra
// versión o el original) en esta sesión de la aplicación. Entran en la URL de
// la foto y de su miniatura para que el motor web no muestre la imagen de
// antes. Viven fuera del visor: al cerrarlo y volver a abrirlo, la foto se
// sigue pidiendo con la URL nueva aunque la vista aún no se haya recargado.
const recargas = new SvelteMap<number, number>();

/** Cuántas veces ha cambiado lo que se ve de la foto en esta sesión (0 si ninguna). */
export function recargaDe(id: number): number {
  return recargas.get(id) ?? 0;
}

/** Anota que lo que se ve de la foto acaba de cambiar. */
export function anotarRecarga(id: number): void {
  recargas.set(id, recargaDe(id) + 1);
}

/** Solo para las pruebas. */
export function olvidarRecargas(): void {
  recargas.clear();
}
