// Fotos con movimiento (spec 025): de dónde sale el clip y el aviso del
// examen en segundo plano, sin componentes.

import { listen } from "@tauri-apps/api/event";
import type { InsigniaMovimiento } from "$lib/biblioteca";
import { avisarCambio } from "$lib/cambios.svelte";

/**
 * Qué se reproduce para la foto `id`: su clip incrustado
 * (`mnemos://…/movimiento/<id>`) o, en una Live Photo, el vídeo emparejado
 * (`mnemos://…/video/<video_id>`, como cualquier vídeo).
 */
export function fuenteMovimiento(
  id: number,
  live: InsigniaMovimiento,
): { tipo: "movimiento" | "video"; id: number } {
  if (live.kind === "emparejada" && live.video_id != null) {
    return { tipo: "video", id: live.video_id };
  }
  return { tipo: "movimiento", id };
}

/** Lo que trae el evento `movimiento` (`mnemos_core::LiveReport`). */
export interface EventoMovimiento {
  incrustadas: number;
  emparejadas: number;
}

let escuchando = false;

/**
 * Se llama una vez al arrancar. Al abrir una biblioteca el núcleo busca en
 * segundo plano clips y Live Photos; si encuentra alguno, las vistas abiertas
 * se recargan sin perder su posición (aparecen las insignias y se ocultan los
 * vídeos emparejados).
 */
export function escucharMovimiento(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoMovimiento>("movimiento", (e) => alEvento(e.payload)).catch(
    () => (escuchando = false),
  );
}

export function alEvento(evento: EventoMovimiento): void {
  if (evento.incrustadas + evento.emparejadas > 0) avisarCambio();
}
