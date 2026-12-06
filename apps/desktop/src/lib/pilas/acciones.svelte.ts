// «Usar como portada» (spec 023), desde la barra de selección o desde el
// visor abierto en la vista de una pila. Con aviso y «Deshacer».
import { deshacerPila, usarComoPortada } from "../biblioteca";
import { avisarCambio } from "../cambios.svelte";
import { ejecutar, mostrarAviso } from "../seleccion/acciones.svelte";
import { limpiarSeleccion, seleccion } from "../seleccion/seleccion.svelte";

async function cambiarPortada(foto: number, alSalir?: () => void): Promise<boolean> {
  try {
    const antes = await usarComoPortada(foto);
    alSalir?.();
    avisarCambio();
    mostrarAviso({
      texto: "Portada cambiada",
      deshacer: async () => {
        await deshacerPila(antes);
        avisarCambio();
      },
    });
    return true;
  } catch (e) {
    mostrarAviso({ texto: `No se ha podido completar: ${String(e)}`, error: true });
    return false;
  }
}

/** Barra de selección: con una sola foto elegida, esa es la portada. */
export function usarSeleccionComoPortada() {
  if (seleccion.ids.size !== 1) return;
  const [foto] = seleccion.ids;
  return ejecutar(async () => {
    await cambiarPortada(foto, limpiarSeleccion);
  });
}

/** Visor: la foto que se ve pasa a ser la portada. */
export function usarFotoComoPortada(foto: number): Promise<boolean> {
  return cambiarPortada(foto);
}

