// «Olvidar» en la colección «Con problemas» (decisión 012, spec 029): con
// fotos que faltan seleccionadas, la barra ofrece «Olvidar», que pide
// confirmación con el diálogo de la Papelera (el foco empieza en «Cancelar»).

import { olvidarDesaparecidas } from "../biblioteca";
import { avisarCambio } from "../cambios.svelte";
import { coleccionDe, esConProblemas } from "../explorar/explorar";
import { confirmacion } from "../papelera/papelera.svelte";
import { conocida, ejecutar, mostrarAviso } from "../seleccion/acciones.svelte";
import { limpiarSeleccion, seleccion } from "../seleccion/seleccion.svelte";
import { avisoOlvidadas, confirmacionOlvidar, idsOlvidables } from "./olvidar";

/**
 * Las fotos seleccionadas que se pueden olvidar; vacío fuera de «Con
 * problemas». En el filtro «Faltan» todas lo son, también las no cargadas.
 */
export function olvidables(): number[] {
  const ambito = seleccion.ambito;
  if (!("vista" in ambito) || !esConProblemas(ambito.vista)) return [];
  return idsOlvidables(seleccion.ids, conocida, coleccionDe(ambito.vista) === "faltan");
}

/** «Olvidar»: pide confirmación y, si se acepta, quita las filas. */
export function pedirOlvidar(): void {
  const ids = olvidables();
  if (ids.length === 0) return;
  confirmacion.actual = {
    ...confirmacionOlvidar(ids.length),
    aceptar: () =>
      ejecutar(async () => {
        const informe = await olvidarDesaparecidas(ids);
        if (informe.forgotten.length > 0) {
          limpiarSeleccion();
          avisarCambio();
        }
        mostrarAviso(avisoOlvidadas(informe));
      }),
  };
}
