// Exportar la selección (spec 017). El núcleo exporta foto a foto en un hilo
// aparte y avisa con el evento `exportacion`.

import { listen } from "@tauri-apps/api/event";
import { abrirDialogo } from "#lib/dialogos.ts";
import {
  cancelarExportacion as cancelar,
  carpetaInicial,
  descargarVarias,
  exportarVarias as empezar,
  type EventoExportacion,
  type TamanoExportacion,
} from "../biblioteca";
import { alcanceDeLaSeleccion } from "../pilas/alcance";
import { carpetaPropuesta } from "./carpeta";

export const exportacion = $state<{ actual: EventoExportacion | null; descarga: boolean }>({
  actual: null,
  descarga: false,
});

// Última carpeta a la que se exportó en esta sesión, desde la barra o desde
// el visor: el selector la propone.
export const destino: { ultima: string | undefined } = { ultima: undefined };

let escuchando = false;

// Recibe los avances del núcleo. Se llama una vez al arrancar la aplicación.
export function escucharExportacion(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoExportacion>("exportacion", (e) => {
    exportacion.actual = e.payload;
  }).catch(() => (escuchando = false));
}

export const enCurso = () => exportacion.actual?.estado === "en_curso";

function tituloSelector(n: number): string {
  return n === 1
    ? "Elige dónde guardar la foto"
    : `Elige dónde guardar las ${n.toLocaleString("es")} fotos`;
}

// Pide la carpeta y exporta `ids` a ella. Si se cancela el selector, nada.
// `incluirMovimiento` (spec 025): junto a cada foto con movimiento, su vídeo.
export async function exportarVarias(
  ids: number[],
  tamano: TamanoExportacion,
  incluirMovimiento = false,
): Promise<void> {
  if (ids.length === 0 || enCurso()) return;
  const carpeta = await abrirDialogo({
    directory: true,
    multiple: false,
    title: tituloSelector(ids.length),
    defaultPath: await carpetaPropuesta(destino.ultima, carpetaInicial),
  });
  if (typeof carpeta !== "string") return;
  destino.ultima = carpeta;
  exportacion.descarga = false;
  exportacion.actual = {
    estado: "en_curso",
    total: ids.length,
    hechas: 0,
    guardadas: 0,
    carpeta,
    ruta: null,
    saltadas: [],
    mensaje: null,
  };
  try {
    await empezar(ids, carpeta, tamano, alcanceDeLaSeleccion(), incluirMovimiento);
  } catch (e) {
    const texto = String(e);
    exportacion.actual = {
      ...exportacion.actual,
      estado: "detenida",
      mensaje: texto.charAt(0).toUpperCase() + texto.slice(1),
    };
  }
}

// Descargar la selección (spec 020): el mismo lote, en tamaño original y a la
// carpeta de Descargas, sin preguntar.
export async function descargarSeleccion(ids: number[]): Promise<void> {
  if (ids.length === 0 || enCurso()) return;
  exportacion.descarga = true;
  exportacion.actual = {
    estado: "en_curso",
    total: ids.length,
    hechas: 0,
    guardadas: 0,
    carpeta: "Descargas",
    ruta: null,
    saltadas: [],
    mensaje: null,
  };
  try {
    const carpeta = await descargarVarias(ids, alcanceDeLaSeleccion());
    if (exportacion.actual?.carpeta === "Descargas") exportacion.actual.carpeta = carpeta;
  } catch (e) {
    const texto = String(e);
    exportacion.actual = {
      ...exportacion.actual,
      estado: "detenida",
      mensaje: texto.charAt(0).toUpperCase() + texto.slice(1),
    };
  }
}

export function cancelarExportacion(): Promise<void> {
  return cancelar();
}

// La tarjeta se cierra a mano, pero no mientras exporta.
export function cerrarExportacion(): void {
  if (!enCurso()) exportacion.actual = null;
}
