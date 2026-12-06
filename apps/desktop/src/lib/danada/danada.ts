// Pantalla de base dañada (spec 022): qué copia se propone y cómo se reconoce
// el aviso del núcleo.

import type { Copia } from "../ajustes/copias";

/** Lo que devuelve `abrir_biblioteca` cuando la base no pasa `quick_check`. */
export const BASE_DANADA = "base_danada";

export const esBaseDanada = (e: unknown): boolean => String(e) === BASE_DANADA;

/** La copia más reciente que pasa `quick_check`; `copias` va de más nueva a más antigua. */
export function propuesta(copias: Copia[]): Copia | null {
  return copias.find((c) => c.buena) ?? null;
}
