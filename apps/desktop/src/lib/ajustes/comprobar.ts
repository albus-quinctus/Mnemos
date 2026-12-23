// Comprobar biblioteca (spec 022): comandos de Tauri y textos. Reflejan
// `src-tauri/src/comprobar.rs`.

import { invoke } from "@tauri-apps/api/core";
import { numero } from "./copias";

export interface Resumen {
  inicio: number; // segundos Unix
  fin: number | null; // `null`: la vuelta quedó a medias
  total: number;
  comprobadas: number;
  danadas: number;
  faltan: number;
  sobran: string[]; // rutas relativas
}

export interface EventoComprobacion {
  estado: "en_curso" | "terminada" | "cancelada" | "fallida";
  comprobadas: number;
  total: number;
  bytes_leidos: number;
  bytes_total: number;
  segundos_restantes: number | null;
  resumen: Resumen | null;
  /** Con `terminada`: las que faltaban y se han reubicado (decisión 012). */
  reubicadas: number;
  mensaje: string | null;
}

export interface EstadoComprobacion {
  en_curso: EventoComprobacion | null;
  ultima: Resumen | null;
}

export interface Incorporacion {
  anadidas: number;
  reubicadas: number;
  errores: number;
  resumen: Resumen | null;
}

export const incorporarSobrantes = (): Promise<Incorporacion> => invoke("incorporar_sobrantes");
export const comprobacionEstado = (): Promise<EstadoComprobacion> => invoke("comprobacion_estado");
export const comprobar = (reiniciar: boolean): Promise<void> => invoke("comprobar", { reiniciar });
export const cancelarComprobacion = (): Promise<void> => invoke("cancelar_comprobacion");

/** Fecha y hora local de unos segundos Unix: «20 nov a las 18:40». */
export function momento(segundos: number, hoy = new Date()): string {
  const d = new Date(segundos * 1000);
  const dia = d
    .toLocaleDateString("es", {
      day: "numeric",
      month: "short",
      year: d.getFullYear() === hoy.getFullYear() ? undefined : "numeric",
    })
    .replace(/\./g, "");
  const hora = d.toLocaleTimeString("es", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  return `${dia} a las ${hora}`;
}

/** Solo la fecha: «24 nov». */
export function diaCorto(segundos: number, hoy = new Date()): string {
  return momento(segundos, hoy).split(" a las ")[0];
}

const plural = (n: number, uno: string, varios: string) => `${numero(n)} ${n === 1 ? uno : varios}`;

/** «3 dañadas · 1 falta · 2 sobran», o `null` si todo está bien. */
export function textoProblemas(r: Pick<Resumen, "danadas" | "faltan" | "sobran">): string | null {
  const partes: string[] = [];
  if (r.danadas > 0) partes.push(plural(r.danadas, "dañada", "dañadas"));
  if (r.faltan > 0) partes.push(r.faltan === 1 ? "1 falta" : `${numero(r.faltan)} faltan`);
  if (r.sobran.length > 0) {
    partes.push(r.sobran.length === 1 ? "1 sobra" : `${numero(r.sobran.length)} sobran`);
  }
  return partes.length > 0 ? partes.join(" · ") : null;
}

/**
 * Tras una vuelta que ha reubicado fotos que faltaban: «2 fotos reubicadas:
 * estaban en otra carpeta de Originales/», o `null` si no hay ninguna.
 */
export function textoReubicadas(n: number): string | null {
  if (n <= 0) return null;
  return n === 1
    ? "1 foto reubicada: estaba en otra carpeta de Originales/"
    : `${numero(n)} fotos reubicadas: estaban en otra carpeta de Originales/`;
}

/** Hay algo que ver en la cuadrícula: dañadas o que faltan (las que sobran no están en ella). */
export const hayProblemas = (r: Pick<Resumen, "danadas" | "faltan">) => r.danadas + r.faltan > 0;

/** «Comprobando 612 de 1 547». */
export function textoAvance(e: Pick<EventoComprobacion, "comprobadas" | "total">): string {
  return `Comprobando ${numero(e.comprobadas)} de ${numero(e.total)}`;
}

/** «Quedan unos 6 min», «Quedan menos de un minuto» o `null` sin estimación. */
export function textoRestante(segundos: number | null): string | null {
  if (segundos === null) return null;
  if (segundos < 60) return "Quedan menos de un minuto";
  const minutos = Math.round(segundos / 60);
  if (minutos < 60) return `Quedan unos ${minutos} min`;
  const horas = Math.floor(minutos / 60);
  const resto = minutos % 60;
  return resto === 0 ? `Quedan unas ${horas} h` : `Quedan unas ${horas} h ${resto} min`;
}

/** Bytes en GB con coma decimal: «8,4 GB». Por debajo de 1 GB, en MB. */
export function gigas(bytes: number): string {
  if (bytes < 1_000_000_000) {
    return `${Math.round(bytes / 1_000_000).toLocaleString("es")} MB`;
  }
  return `${(bytes / 1_000_000_000).toLocaleString("es", { maximumFractionDigits: 1 })} GB`;
}

/** «8,4 GB leídos de 21,3 GB». */
export function textoLeido(e: Pick<EventoComprobacion, "bytes_leidos" | "bytes_total">): string {
  return `${gigas(e.bytes_leidos)} leídos de ${gigas(e.bytes_total)}`;
}

/** Porcentaje de 0 a 100 para la barra. */
export function porcentaje(e: Pick<EventoComprobacion, "comprobadas" | "total">): number {
  return e.total === 0 ? 0 : Math.min(100, Math.round((e.comprobadas / e.total) * 100));
}

/** «2 añadidas a la biblioteca», con las que no se pudieron leer. */
export function textoIncorporadas(anadidas: number, errores: number): string {
  const texto = `${plural(anadidas, "añadida", "añadidas")} a la biblioteca`;
  return errores > 0 ? `${texto} · ${numero(errores)} con error` : texto;
}
