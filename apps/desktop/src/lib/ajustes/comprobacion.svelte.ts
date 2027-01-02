// Estado de «Comprobar biblioteca» en Ajustes (spec 022). La comprobación
// sigue en segundo plano aunque se cierre la ventana: al abrirla se vuelve a
// preguntar y se sigue con los eventos `comprobacion`.

import { listen } from "@tauri-apps/api/event";
import { avisarCambio } from "../cambios.svelte";
import { miniaturasVideoTrasImportar } from "../miniaturas-video/generador.ts";
import { abrirEnExplorar } from "../navegacion.svelte";
import {
  cancelarComprobacion,
  comprobacionEstado,
  comprobar,
  diaCorto,
  type EventoComprobacion,
  hayProblemas,
  incorporarSobrantes,
  textoIncorporadas,
  type Resumen,
} from "./comprobar";
import { cerrarAjustes } from "./estado.svelte";

export const comprobacion = $state({
  /** Lo último que avisó la comprobación en marcha; `null` si no hay ninguna. */
  evento: null as EventoComprobacion | null,
  /** La última vuelta guardada, terminada o a medias. */
  ultima: null as Resumen | null,
  /** «Importar» de los que sobran, en marcha. */
  incorporando: false,
  /** Lo que dejó el último «Importar», o "". */
  incorporadas: "",
  error: "",
  /** Fotos reubicadas por la última vuelta terminada en esta sesión. */
  reubicadas: 0,
});

export const enMarcha = () => comprobacion.evento?.estado === "en_curso";

let escuchando = false;

function alEvento(e: EventoComprobacion) {
  if (e.estado === "en_curso") {
    comprobacion.evento = e;
    return;
  }
  comprobacion.evento = null;
  if (e.resumen) comprobacion.ultima = e.resumen;
  if (e.estado === "terminada") comprobacion.reubicadas = e.reubicadas;
  if (e.estado === "fallida")
    comprobacion.error = e.mensaje ?? "No se pudo comprobar la biblioteca.";
  // Las fotos marcadas cambian: las cuadrículas abiertas se recargan.
  avisarCambio();
}

/** Escucha los avisos de la comprobación; una sola vez. */
export function escucharComprobacion(): void {
  if (escuchando) return;
  escuchando = true;
  listen<EventoComprobacion>("comprobacion", (e) => alEvento(e.payload)).catch(
    () => (escuchando = false),
  );
}

/** Lee qué pasa y cómo quedó la última vuelta. Sin Tauri, no hace nada. */
export async function cargarComprobacion(): Promise<void> {
  escucharComprobacion();
  try {
    const estado = await comprobacionEstado();
    comprobacion.evento = estado.en_curso;
    comprobacion.ultima = estado.ultima;
  } catch {
    // Fuera de Tauri o sin biblioteca: la sección se queda como está.
  }
}

/** «Comprobar», «Continuar» (`reiniciar` falso) o «Empezar de nuevo». */
export async function empezarComprobacion(reiniciar: boolean): Promise<void> {
  comprobacion.error = "";
  comprobacion.reubicadas = 0;
  comprobacion.incorporadas = "";
  try {
    await comprobar(reiniciar);
    comprobacion.evento ??= {
      estado: "en_curso",
      comprobadas: comprobacion.ultima?.comprobadas ?? 0,
      total: comprobacion.ultima?.total ?? 0,
      bytes_leidos: 0,
      bytes_total: 0,
      segundos_restantes: null,
      resumen: null,
      reubicadas: 0,
      mensaje: null,
    };
  } catch (e) {
    comprobacion.error = String(e);
  }
}

export function cancelar(): Promise<void> {
  return cancelarComprobacion().catch((e) => {
    comprobacion.error = String(e);
  });
}

/** Subtítulo de la vista «Con problemas»: «3 dañados · 1 falta · comprobación del 24 nov». */
export function detalleProblemas(r: Resumen): string {
  const partes: string[] = [];
  if (r.danadas > 0) partes.push(r.danadas === 1 ? "1 dañado" : `${r.danadas} dañados`);
  if (r.faltan > 0) partes.push(r.faltan === 1 ? "1 falta" : `${r.faltan} faltan`);
  if (r.fin !== null) partes.push(`comprobación del ${diaCorto(r.fin)}`);
  return partes.join(" · ");
}

/** «Ver en la cuadrícula»: abre las fotos con problemas, con la cabecera «Con problemas». */
export function verProblemas(): void {
  const r = comprobacion.ultima;
  if (!r || !hayProblemas(r)) return;
  cerrarAjustes();
  abrirEnExplorar({
    vista: { coleccion: "con_problemas" },
    titulo: "Con problemas",
    detalle: detalleProblemas(r),
    origen: "ajustes",
  });
}

/** «Importar» lo que sobra: se registra donde está, en `Originales/`. */
export async function importarSobrantes(): Promise<void> {
  if (comprobacion.incorporando) return;
  comprobacion.incorporando = true;
  comprobacion.error = "";
  comprobacion.incorporadas = "";
  try {
    const hecho = await incorporarSobrantes();
    if (hecho.resumen) comprobacion.ultima = hecho.resumen;
    comprobacion.reubicadas = hecho.reubicadas;
    comprobacion.incorporadas = textoIncorporadas(hecho.anadidas, hecho.errores);
    // Las cuadrículas abiertas se recargan.
    avisarCambio();
    // Entre las añadidas puede haber vídeos: sus miniaturas las saca la interfaz.
    if (hecho.anadidas > 0) miniaturasVideoTrasImportar();
  } catch (e) {
    comprobacion.error = String(e);
  } finally {
    comprobacion.incorporando = false;
  }
}
