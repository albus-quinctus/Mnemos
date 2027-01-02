import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { abrirDialogo } from "#lib/dialogos.ts";
import { miniaturasVideoTrasImportar } from "#lib/miniaturas-video/generador.ts";

export type EventoImportacion = {
  estado: "en_curso" | "terminada" | "cancelada" | "fallida";
  total: number;
  procesadas: number;
  copiadas: number;
  videos: number; // de las copiadas, cuántas son vídeos (spec 019)
  duplicadas: number;
  en_papelera: number; // ya estaban, pero en la Papelera (spec 015)
  errores: number;
  mensaje: string | null;
};

// La importación que se muestra. `version` sube al terminar con fotos nuevas,
// para que la cuadrícula se vuelva a cargar.
export const importacion = $state<{ actual: EventoImportacion | null; version: number }>({
  actual: null,
  version: 0,
});

let escuchando = false;

// Recibe los avances del núcleo. Se llama una vez al arrancar la aplicación.
export function escucharImportacion(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoImportacion>("importacion", (e) => {
    importacion.actual = e.payload;
    if (e.payload.estado !== "en_curso" && e.payload.copiadas > 0) importacion.version++;
    // Sin mirar cuántos vídeos dice: una importación que falla a medias no
    // trae la cuenta, y pedir los pendientes sale barato si no hay ninguno.
    if (e.payload.estado !== "en_curso") miniaturasVideoTrasImportar();
  }).catch(() => (escuchando = false));
}

// Elige una carpeta y la importa a la biblioteca abierta. `inicio` es la
// carpeta con la que se abre el selector, si se quiere una concreta.
export async function importarCarpeta(inicio?: string): Promise<void> {
  const origen = await abrirDialogo({
    directory: true,
    multiple: false,
    defaultPath: inicio,
    title: "Elige la carpeta con las fotos a importar",
  });
  if (typeof origen !== "string") return;
  importacion.actual = {
    estado: "en_curso",
    total: 0,
    procesadas: 0,
    copiadas: 0,
    videos: 0,
    duplicadas: 0,
    en_papelera: 0,
    errores: 0,
    mensaje: null,
  };
  try {
    await invoke("importar", { origen });
  } catch (e) {
    importacion.actual = { ...importacion.actual, estado: "fallida", mensaje: String(e) };
  }
}

export function cancelarImportacion(): Promise<void> {
  return invoke("cancelar_importacion");
}

export function cerrarImportacion(): void {
  importacion.actual = null;
}

// «12 copiadas» o, si hay vídeos, «10 fotos y 2 vídeos copiados» (spec 019).
export function textoCopiadas(copiadas: number, videos: number): string {
  if (videos === 0) return `${copiadas} copiadas`;
  const fotos = copiadas - videos;
  const v = `${videos} ${videos === 1 ? "vídeo" : "vídeos"}`;
  if (fotos === 0) return `${v} ${videos === 1 ? "copiado" : "copiados"}`;
  return `${fotos} ${fotos === 1 ? "foto" : "fotos"} y ${v} copiados`;
}
