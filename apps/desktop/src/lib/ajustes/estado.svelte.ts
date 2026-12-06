// Ventana de Ajustes (spec 013): se abre desde el menú lateral, sin cambiar de
// sección. Los cambios se aplican al momento; no hay botón «Guardar».

import { estaEnPantallaCompleta, type Tema } from "../biblioteca";
import { avisarCambio } from "../cambios.svelte";
import { type Copia, copias, restaurarCopia } from "./copias";
import { pantallaCompleta } from "./pantalla";
import { elegirTema, temaActual } from "./tema.svelte";

export const ajustes = $state({
  abierta: false,
  tema: "sistema" as Tema,
  pantallaCompleta: false,
  /** Qué se ve dentro de la ventana: lo de siempre o la lista de copias. */
  vista: "principal" as "principal" | "copias",
  /** Copias de la base, de la más reciente a la más antigua; `null` sin cargar. */
  copias: null as Copia[] | null,
  errorCopias: "",
  /** Copia que espera confirmación para restaurarse. */
  pendiente: null as Copia | null,
  restaurando: false,
});

/** Abre la ventana con el tema de ahora y el estado real de la ventana. */
export async function abrirAjustes() {
  ajustes.tema = temaActual();
  ajustes.abierta = true;
  ajustes.vista = "principal";
  ajustes.pendiente = null;
  void cargarCopias();
  try {
    ajustes.pantallaCompleta = await estaEnPantallaCompleta();
  } catch {
    // Fuera de Tauri: el interruptor se queda como está.
  }
}

export function cerrarAjustes() {
  ajustes.abierta = false;
}

export async function cambiarTema(tema: Tema) {
  ajustes.tema = tema;
  await elegirTema(tema);
}

/** El interruptor; F11 la alterna también desde `+layout.svelte`. */
export async function cambiarPantallaCompleta() {
  const estado = await pantallaCompleta();
  if (estado !== null) ajustes.pantallaCompleta = estado;
}

/** Lee las copias para el resumen y la lista. Sin Tauri, el resumen queda vacío. */
export async function cargarCopias() {
  try {
    ajustes.copias = await copias();
    ajustes.errorCopias = "";
  } catch (e) {
    ajustes.errorCopias = String(e);
  }
}

export function verCopias() {
  ajustes.vista = "copias";
  void cargarCopias();
}

export function volverDeCopias() {
  ajustes.pendiente = null;
  ajustes.vista = "principal";
}

export function pedirRestaurar(copia: Copia) {
  ajustes.errorCopias = "";
  ajustes.pendiente = copia;
}

export function cancelarRestaurar() {
  if (!ajustes.restaurando) ajustes.pendiente = null;
}

/** Restaura la copia pendiente y avisa a las vistas de que recarguen. */
export async function confirmarRestaurar() {
  const copia = ajustes.pendiente;
  if (!copia || ajustes.restaurando) return;
  ajustes.restaurando = true;
  try {
    await restaurarCopia(copia.nombre);
    ajustes.pendiente = null;
    avisarCambio();
    await cargarCopias();
  } catch (e) {
    ajustes.pendiente = null;
    ajustes.errorCopias = String(e);
  } finally {
    ajustes.restaurando = false;
  }
}
