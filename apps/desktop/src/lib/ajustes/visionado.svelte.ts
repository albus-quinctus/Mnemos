// Ajustes → Vídeos (spec 031): cuánto ocupan las copias de visionado y
// borrarlas. Solo se enseña donde hay ffmpeg (Windows).
import { tamano } from "../visor/formato";
import {
  borrarVisionado,
  usoVisionado,
  visionadoDisponible,
  type UsoVisionado,
} from "../visionado";

export const visionado = $state({
  disponible: false,
  uso: null as UsoVisionado | null,
  confirmando: false,
  borrando: false,
  error: "",
});

/** «23 vídeos, 1,2 GB», o «Ninguna» si no hay. */
export function resumenVisionado(uso: UsoVisionado | null): string {
  if (!uso) return "Calculando…";
  if (uso.videos === 0) return "Ninguna";
  const videos = uso.videos === 1 ? "1 vídeo" : `${uso.videos.toLocaleString("es")} vídeos`;
  return `${videos}, ${tamano(uso.bytes)}`;
}

export async function cargarVisionado(): Promise<void> {
  visionado.disponible = await visionadoDisponible();
  if (!visionado.disponible) return;
  try {
    visionado.uso = await usoVisionado();
  } catch (e) {
    visionado.error = String(e);
  }
}

export function pedirBorrarVisionado(): void {
  visionado.error = "";
  visionado.confirmando = true;
}

export function cancelarBorrarVisionado(): void {
  if (!visionado.borrando) visionado.confirmando = false;
}

export async function confirmarBorrarVisionado(): Promise<void> {
  visionado.borrando = true;
  try {
    await borrarVisionado();
    visionado.uso = await usoVisionado();
  } catch (e) {
    visionado.error = String(e);
  } finally {
    visionado.borrando = false;
    visionado.confirmando = false;
  }
}
