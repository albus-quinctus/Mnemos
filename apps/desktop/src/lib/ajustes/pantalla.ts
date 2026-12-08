// Pantalla completa (spec 013): F11 en cualquier pantalla y, en macOS, también
// Ctrl + Cmd + F, el atajo del sistema. Lo hace el núcleo (`set_fullscreen`).

import { alternarPantallaCompleta, estaEnPantallaCompleta } from "../biblioteca";

type Tecla = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey">;

/** ¿Es el atajo de pantalla completa? */
export function esTeclaPantallaCompleta(e: Tecla): boolean {
  if (e.key === "F11") return !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
  return e.ctrlKey && e.metaKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "f";
}

/** Alterna la pantalla completa y devuelve el estado pedido, o `null` si no
 *  se pudo (fuera de Tauri, por ejemplo). */
export async function pantallaCompleta(): Promise<boolean | null> {
  try {
    return await alternarPantallaCompleta();
  } catch {
    return null;
  }
}

/** Pone la ventana a pantalla completa si no lo está (pase de diapositivas,
 *  spec 028). Devuelve `true` si la ha puesto, para quitarla al salir. */
export async function entrarEnPantallaCompleta(): Promise<boolean> {
  try {
    if (await estaEnPantallaCompleta()) return false;
    return (await alternarPantallaCompleta()) === true;
  } catch {
    return false;
  }
}

/** Quita la pantalla completa que puso `entrarEnPantallaCompleta`, si sigue puesta. */
export async function salirDePantallaCompleta(): Promise<void> {
  try {
    if (await estaEnPantallaCompleta()) await alternarPantallaCompleta();
  } catch {
    // Fuera de Tauri: nada que hacer.
  }
}
