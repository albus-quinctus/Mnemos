// Sobre qué fotos actúan las acciones por lotes (spec 023). Fuera de la vista
// de una pila, una pila es una sola cosa y las acciones tocan todas sus fotos
// (alcance por defecto). Dentro de ella, cada acción afecta solo a las fotos
// elegidas.
import type { Alcance } from "../biblioteca";
import { seleccion } from "../seleccion/seleccion.svelte";

/** La pila abierta en la vista que tiene la selección, si es una. */
export function pilaDeLaSeleccion(): number | null {
  const ambito = seleccion.ambito;
  if (!("vista" in ambito)) return null;
  const vista = ambito.vista;
  return typeof vista === "object" && "pila" in vista ? vista.pila : null;
}

/** `"foto"` dentro de la vista de una pila; `undefined` (pila) en el resto. */
export function alcanceDeLaSeleccion(): Alcance | undefined {
  return pilaDeLaSeleccion() === null ? undefined : "foto";
}
