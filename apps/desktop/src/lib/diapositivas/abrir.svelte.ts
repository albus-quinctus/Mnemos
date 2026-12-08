// Empezar y terminar el pase de diapositivas (spec 028) desde el visor y
// desde las cabeceras de álbum, etiqueta, recuerdo y carpeta. El pase se
// pinta una sola vez, en `+layout.svelte`, encima de todo.

import {
  diapositivas,
  diapositivasBusqueda,
  type Diapositiva,
  type Filtros,
  type Vista,
} from "../biblioteca";
import { ajustes } from "../ajustes/estado.svelte";
import { mostrarAviso } from "../seleccion/acciones.svelte";

export const SIN_FOTOS = "No hay fotos para el pase";

/** De dónde salen las fotos: una vista o una búsqueda. */
export type OrigenPase =
  | { vista: Vista }
  | { busqueda: string | { texto: string; filtros: Filtros } };

export interface PaseAbierto {
  lista: Diapositiva[];
  desde?: number;
  alSalir?: (ultima: number | null) => void;
}

export const pase = $state({
  /** El pase que se ve, o `null`. */
  abierto: null as PaseAbierto | null,
  /** Visores abiertos: mientras haya uno, F5 es suyo y no de la cabecera. */
  visores: 0,
});

/** Las fotos del pase, en el orden de la vista o de la búsqueda. */
export function pedirLista(origen: OrigenPase): Promise<Diapositiva[]> {
  return "vista" in origen ? diapositivas(origen.vista) : diapositivasBusqueda(origen.busqueda);
}

type Tecla = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey">;

/** ¿Es el atajo del pase? F5 sola. */
export function esTeclaPase(e: Tecla): boolean {
  return e.key === "F5" && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
}

/** Dónde empieza el pase abierto desde el visor: en la foto `indice` de
 *  `ids` (las tarjetas del visor) o, si no está en la lista (un vídeo), en
 *  la primera que sí esté después de ella. Sin ninguna, en la primera. */
export function indiceDeInicio(lista: Diapositiva[], ids: number[], indice: number): number {
  const posiciones = new Map(lista.map((d, i) => [d.id, i]));
  for (let k = Math.max(0, indice); k < ids.length; k++) {
    const pos = posiciones.get(ids[k]);
    if (pos !== undefined) return pos;
  }
  return 0;
}

/** Abre el pase con `lista`; vacía, avisa «No hay fotos para el pase». */
export function abrirPase(
  lista: Diapositiva[],
  desde?: number,
  alSalir?: (ultima: number | null) => void,
): boolean {
  if (pase.abierto) return false;
  if (lista.length === 0) {
    mostrarAviso({ texto: SIN_FOTOS });
    return false;
  }
  pase.abierto = { lista, desde, alSalir };
  return true;
}

/** Pide las fotos de `origen` y abre el pase por la primera. */
export async function empezarPase(origen: OrigenPase): Promise<boolean> {
  if (pase.abierto) return false;
  try {
    return abrirPase(await pedirLista(origen));
  } catch (e) {
    mostrarAviso({ texto: String(e), error: true });
    return false;
  }
}

/** Al salir del pase, con la última foto que se vio. */
export function cerrarPase(ultima: number | null) {
  const abierto = pase.abierto;
  pase.abierto = null;
  abierto?.alSalir?.(ultima);
}

/** ¿Puede una cabecera atender F5? No si la tecla es de un campo de texto,
 *  de un visor abierto o del propio pase. */
export function cabeceraAtiendeF5(e: KeyboardEvent, tapada: boolean): boolean {
  if (!esTeclaPase(e) || e.defaultPrevented || tapada) return false;
  if (pase.abierto !== null || pase.visores > 0 || ajustes.abierta) return false;
  const t = e.target;
  if (
    typeof HTMLElement !== "undefined" &&
    t instanceof HTMLElement &&
    (t.isContentEditable || t.closest("input, textarea, select"))
  )
    return false;
  return true;
}
