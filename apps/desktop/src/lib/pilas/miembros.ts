// Las fotos de una pila para el visor (spec 023): se piden por la vista de la
// pila, con el mismo cursor que el resto, y se juntan por páginas para que una
// ráfaga de 200 fotos no se pida de golpe.
import { vistaFotos, type Cursor, type FotoCuadricula } from "../biblioteca";

const PAGINA = 200;

/** Todas las fotos de la pila: la portada primero y luego por fecha. */
export async function cargarMiembros(pila: number): Promise<FotoCuadricula[]> {
  const fotos: FotoCuadricula[] = [];
  let despues: Cursor | null = null;
  do {
    const pagina = await vistaFotos({ pila }, despues, PAGINA);
    fotos.push(...pagina.photos);
    despues = pagina.next;
  } while (despues);
  return fotos;
}

/**
 * La foto de la tira que queda `paso` posiciones después de `actual`, sin
 * salirse de los extremos. Sin foto actual en la tira, la primera.
 */
export function vecinoEnPila(miembros: FotoCuadricula[], actual: number | undefined, paso: number): FotoCuadricula | undefined {
  if (miembros.length === 0) return undefined;
  const i = miembros.findIndex((f) => f.id === actual);
  if (i < 0) return miembros[0];
  return miembros[Math.min(miembros.length - 1, Math.max(0, i + paso))];
}
