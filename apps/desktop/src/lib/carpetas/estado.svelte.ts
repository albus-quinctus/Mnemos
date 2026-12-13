// Estado de la vista Carpetas (spec 028): el árbol de cada pestaña. Se pide
// entero al abrir la pestaña y otra vez cuando cambian las fotos.
import { arbolCarpetas, type NodoCarpeta, type TipoCarpeta, type Vista } from "#lib/biblioteca.ts";
import { navegacion } from "#lib/navegacion.svelte.ts";
import { cadena, vistaCarpeta } from "./carpetas";

export const estadoCarpetas = $state({
  arboles: { biblioteca: null, origen: null } as Record<TipoCarpeta, NodoCarpeta[] | null>,
  error: "",
});

// Una respuesta que llega tarde no pisa a otra más nueva.
const turnos: Record<TipoCarpeta, number> = { biblioteca: 0, origen: 0 };

export async function cargarArbol(tipo: TipoCarpeta) {
  const turno = ++turnos[tipo];
  try {
    const arbol = await arbolCarpetas(tipo);
    if (turno !== turnos[tipo]) return;
    estadoCarpetas.arboles[tipo] = arbol;
    estadoCarpetas.error = "";
  } catch (e) {
    if (turno === turnos[tipo]) estadoCarpetas.error = String(e);
  }
}

/** Al cambiar de biblioteca los árboles de la anterior no valen. */
export function olvidarArboles() {
  estadoCarpetas.arboles = { biblioteca: null, origen: null };
  estadoCarpetas.error = "";
}

/** La vista de las fotos directas de la carpeta abierta, o `null`. */
export function vistaCarpetaAbierta(): Vista | null {
  const posicion = navegacion.carpeta;
  const arbol = estadoCarpetas.arboles[posicion.tipo];
  if (!arbol) return null;
  const pasos = cadena(arbol, posicion);
  return vistaCarpeta(pasos[pasos.length - 1].nodo, posicion.tipo);
}
