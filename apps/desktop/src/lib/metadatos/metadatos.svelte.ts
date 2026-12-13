// Lectura de metadatos en segundo plano (spec 024). Al abrir una biblioteca, el
// núcleo lee la descripción, las palabras clave, la cámara y el objetivo de las
// fotos que aún no se habían leído y emite `metadatos` con cuántas leyó.
// Las palabras clave se convierten en etiquetas y la cámara y el objetivo
// llenan Detalles y el panel de filtros: se avisa a las vistas abiertas para
// que se recarguen sin perder su posición.

import { listen } from "@tauri-apps/api/event";
import type { EventoMetadatos } from "#lib/biblioteca.ts";
import { avisarCambio } from "#lib/cambios.svelte.ts";

let escuchando = false;

/** Se llama una vez al arrancar. */
export function escucharMetadatos(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoMetadatos>("metadatos", (e) => alEvento(e.payload)).catch(
    () => (escuchando = false),
  );
}

/** Si se leyó alguna foto, las vistas abiertas se recargan. */
export function alEvento(evento: EventoMetadatos): void {
  if (evento.leidas > 0) avisarCambio();
}
