// Diálogos de elegir carpeta o archivo. En Linux el diálogo no queda como
// hijo de la ventana (en Wayland no se le puede dar la ventana madre), así que
// en pantalla completa se abre detrás y no se ve. Por eso, en Linux, se sale
// de la pantalla completa mientras está abierto y se vuelve al cerrarlo.

import {
  open,
  save,
  type OpenDialogOptions,
  type SaveDialogOptions,
} from "@tauri-apps/plugin-dialog";
import { alternarPantallaCompleta, estaEnPantallaCompleta } from "./biblioteca";

function enLinux(): boolean {
  return typeof navigator !== "undefined" && /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
}

/** Ejecuta `pedir` fuera de la pantalla completa y la devuelve al terminar. */
export async function fueraDePantallaCompleta<T>(pedir: () => Promise<T>): Promise<T> {
  let volver = false;
  if (enLinux()) {
    try {
      if (await estaEnPantallaCompleta()) volver = (await alternarPantallaCompleta()) === false;
    } catch {
      volver = false;
    }
  }
  try {
    return await pedir();
  } finally {
    if (volver) {
      try {
        if (!(await estaEnPantallaCompleta())) await alternarPantallaCompleta();
      } catch {
        // Si no se puede volver, la ventana se queda como está.
      }
    }
  }
}

/** Como `open` del plugin de diálogos, visible también en pantalla completa. */
export function abrirDialogo(opciones: OpenDialogOptions): Promise<string | string[] | null> {
  return fueraDePantallaCompleta(() => open(opciones));
}

/** Como `save` del plugin de diálogos, visible también en pantalla completa. */
export function guardarDialogo(opciones: SaveDialogOptions): Promise<string | null> {
  return fueraDePantallaCompleta(() => save(opciones));
}
