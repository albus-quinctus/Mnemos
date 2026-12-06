// Pilas (spec 023): textos que comparten la cuadrícula, la barra de selección
// y los avisos.
import type { TipoPila } from "../biblioteca";

/** Cómo se dice de dónde salió una pila. */
export function nombreTipo(tipo: TipoPila): string {
  switch (tipo) {
    case "raw_jpeg":
      return "RAW + JPEG";
    case "editada":
      return "Editada";
    case "rafaga":
      return "Ráfaga";
    case "manual":
      return "Pila";
  }
}

/** «3 fotos», «1 foto». */
export function textoFotos(n: number): string {
  return `${n.toLocaleString("es")} ${n === 1 ? "foto" : "fotos"}`;
}

/** «1 pila», «2 pilas». */
export function textoPilas(n: number): string {
  return `${n.toLocaleString("es")} ${n === 1 ? "pila" : "pilas"}`;
}

/**
 * Lo que dice un aviso de archivar o enviar a la Papelera cuando la selección
 * son solo pilas: «Pila de 3 fotos archivada», «2 pilas (7 fotos) enviadas a
 * la Papelera». `participio` va en femenino singular y `resto` es lo que sigue.
 */
export function textoDePilas(pilas: number, fotos: number, participio: string, resto = ""): string {
  if (pilas === 1) return `Pila de ${textoFotos(fotos)} ${participio}${resto}`;
  return `${textoPilas(pilas)} (${textoFotos(fotos)}) ${participio}s${resto}`;
}
