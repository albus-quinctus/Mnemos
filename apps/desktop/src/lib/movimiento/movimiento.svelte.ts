// Fotos con movimiento (spec 025): de dónde sale el clip, el aviso del examen
// en segundo plano, los textos de Detalles y la casilla de exportar, sin
// componentes.

import { listen } from "@tauri-apps/api/event";
import { SvelteSet } from "svelte/reactivity";
import type { DatosMovimiento, FotoCuadricula, InsigniaMovimiento } from "#lib/biblioteca.ts";
import { avisarCambio } from "#lib/cambios.svelte.ts";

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

/** «2,8 s» o «1 s». */
export function segundos(ms: number): string {
  return `${(ms / 1000).toLocaleString("es", { maximumFractionDigits: 1 })} s`;
}

/**
 * La línea de Detalles: «Foto con movimiento · 1,5 s» (incrustada) o
 * «Live Photo · IMG_1234.MOV · 2,8 s» (emparejada).
 */
export function lineaMovimiento(m: DatosMovimiento): string {
  const partes =
    m.tipo === "emparejada" ? ["Live Photo", m.nombre_video] : ["Foto con movimiento"];
  if (m.duracion_ms) partes.push(segundos(m.duracion_ms));
  return partes.filter(Boolean).join(" · ");
}

/** «Incluir el movimiento» al exportar: marcada por defecto, recordada mientras la app está abierta. */
export const exportarMovimiento = $state({ incluir: true });

// Fotos con movimiento de las cuadrículas cargadas, para saber si la casilla
// «Incluir el movimiento» tiene sentido en la exportación de la selección.
const conMovimiento = new SvelteSet<number>();

/** La cuadrícula apunta qué fotos de sus páginas tienen movimiento y cuáles ya no. */
export function apuntarMovimiento(fotos: readonly FotoCuadricula[]): void {
  for (const f of fotos) {
    if (f.live) conMovimiento.add(f.id);
    else conMovimiento.delete(f.id);
  }
}

/** Si alguna de las fotos tiene movimiento, hasta donde lo sabe la interfaz. */
export function algunaConMovimiento(ids: Iterable<number>): boolean {
  for (const id of ids) if (conMovimiento.has(id)) return true;
  return false;
}
