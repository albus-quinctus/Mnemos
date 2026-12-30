import { invoke } from "@tauri-apps/api/core";

// Copias de visionado (spec 031): en Windows, los vídeos que WebView2 no
// reproduce (HEVC) se convierten con el ffmpeg que va junto a MNEMOS.

/** Lo que llega en el evento `visionado`. */
export interface EventoVisionado {
  id: number;
  estado: "en_curso" | "lista" | "cancelada" | "fallida";
  /** Fracción hecha, de 0 a 1. */
  fraccion: number;
  error: string | null;
}

/** Cuántas copias hay y cuánto ocupan. */
export interface UsoVisionado {
  videos: number;
  bytes: number;
}

let disponible: Promise<boolean> | null = null;

/** Si en este equipo se pueden preparar copias (hay ffmpeg). Se pregunta una vez. */
export function visionadoDisponible(): Promise<boolean> {
  disponible ??= invoke<boolean>("visionado_disponible").catch(() => false);
  return disponible;
}

export function hayVisionado(id: number): Promise<boolean> {
  return invoke("hay_visionado", { id });
}

export function prepararVisionado(id: number): Promise<void> {
  return invoke("preparar_visionado", { id });
}

export function cancelarVisionado(id: number): Promise<void> {
  return invoke("cancelar_visionado", { id });
}

export function usoVisionado(): Promise<UsoVisionado> {
  return invoke("uso_visionado");
}

export function borrarVisionado(): Promise<UsoVisionado> {
  return invoke("borrar_visionado");
}

/**
 * Si un fallo del `<video>` se arregla con una copia: el motor web no sabe
 * leer el formato (4) o no puede decodificarlo (3). Un fallo de red o de
 * lectura (2), o uno de la propia copia, no.
 */
export function sePuedePreparar(codigo: number | null | undefined, conCopia: boolean): boolean {
  return !conCopia && (codigo === 3 || codigo === 4);
}

/** El porcentaje que se enseña, de 0 a 99 hasta que termina. */
export function porcentaje(fraccion: number): number {
  if (!Number.isFinite(fraccion) || fraccion <= 0) return 0;
  return fraccion >= 1 ? 100 : Math.min(99, Math.floor(fraccion * 100));
}
