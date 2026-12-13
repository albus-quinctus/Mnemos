// «Olvidar» las fotos desaparecidas (decisión 012, spec 029): textos y qué
// fotos de la selección se pueden olvidar. Sin Svelte ni Tauri, para probarlo
// con vitest.

import type { FotoCuadricula, InformeOlvido } from "../biblioteca";

const fotos = (n: number) => (n === 1 ? "1 foto" : `${n.toLocaleString("es")} fotos`);

/**
 * Las fotos de la selección que se pueden olvidar: las que la última
 * comprobación marcó como «falta». Con `todasFaltan` (el filtro «Faltan»)
 * cuentan también las que aún no están cargadas. El núcleo vuelve a mirar el
 * disco antes de olvidar.
 */
export function idsOlvidables(
  ids: Iterable<number>,
  conocida: (id: number) => Pick<FotoCuadricula, "verify_problem"> | undefined,
  todasFaltan: boolean,
): number[] {
  const out: number[] = [];
  for (const id of ids) {
    const foto = conocida(id);
    if (foto ? foto.verify_problem === "falta" : todasFaltan) out.push(id);
  }
  return out;
}

/** El diálogo de confirmación, con las palabras de la decisión 012. */
export function confirmacionOlvidar(n: number): { titulo: string; texto: string; boton: string } {
  return {
    titulo: `¿Olvidar ${fotos(n)} que no ${n === 1 ? "está" : "están"} en el disco?`,
    texto:
      "Se quitan de la biblioteca con sus álbumes y etiquetas. No se borra ningún archivo.",
    boton: "Olvidar",
  };
}

/** El aviso al terminar: «3 fotos olvidadas» y, si alguna no, por qué. */
export function avisoOlvidadas(informe: InformeOlvido): { texto: string; error: boolean } {
  const n = informe.forgotten.length;
  let texto = n === 1 ? "1 foto olvidada" : `${fotos(n)} olvidadas`;
  const kept = informe.kept.length;
  if (kept > 0) {
    texto += `. ${fotos(kept)} no se ${kept === 1 ? "ha" : "han"} olvidado: ${informe.kept[0].reason}`;
  }
  return { texto, error: kept > 0 };
}
