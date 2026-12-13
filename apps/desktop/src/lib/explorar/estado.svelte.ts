// Estado de la pantalla Explorar (spec 021): las tres filas que calcula el
// núcleo. Solo se leen datos; nada cambia en la biblioteca.
import { listen } from "@tauri-apps/api/event";
import {
  estadoTrabajos,
  explorar as pedirExplorar,
  type Explorar,
  type EventoTrabajos,
} from "#lib/biblioteca.ts";
import { avisarCambio } from "#lib/cambios.svelte.ts";

export const estadoExplorar = $state({
  datos: null as Explorar | null,
  cargado: false,
  error: "",
});

/** Vuelve a pedir las filas (al entrar y después de cada cambio). */
export async function cargarExplorar() {
  try {
    estadoExplorar.datos = await pedirExplorar();
    estadoExplorar.error = "";
  } catch (e) {
    estadoExplorar.error = String(e);
  } finally {
    estadoExplorar.cargado = true;
  }
}

/** Ninguna fila tiene tarjetas. */
export function sinFilas(datos: Explorar): boolean {
  return (
    datos.memories.length === 0 &&
    datos.collections.length === 0 &&
    datos.tags.length === 0 &&
    datos.places.length === 0
  );
}

// Búsqueda de lugares en segundo plano (spec 026): `total` es 0 si no hay
// trabajo; si no, cuántos van hechos de cuántos.
export const trabajosLugar = $state({ hechos: 0, total: 0 });

/** Aplica un evento `trabajos`; al terminar, las vistas se recargan. */
export function alEventoTrabajos(e: EventoTrabajos): void {
  if (e.step !== "lugar") return;
  const terminado = e.total === 0 || e.done >= e.total;
  const habiaTrabajo = trabajosLugar.total > 0;
  trabajosLugar.hechos = terminado ? 0 : e.done;
  trabajosLugar.total = terminado ? 0 : e.total;
  if (terminado && habiaTrabajo) avisarCambio();
}

/** Pide cuántos trabajos hay pendientes (al entrar en Explorar). */
export async function cargarTrabajos(): Promise<void> {
  try {
    const { pending } = await estadoTrabajos();
    if (pending === 0) {
      trabajosLugar.hechos = 0;
      trabajosLugar.total = 0;
    } else if (trabajosLugar.total < pending) {
      // Sin evento todavía: se conoce lo pendiente, no lo hecho.
      trabajosLugar.hechos = 0;
      trabajosLugar.total = pending;
    }
  } catch {
    // Sin estado de la cola no se muestra aviso.
  }
}

let escuchando = false;

/** Se llama una vez al arrancar. */
export function escucharTrabajos(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoTrabajos>("trabajos", (e) => alEventoTrabajos(e.payload)).catch(
    () => (escuchando = false),
  );
}
