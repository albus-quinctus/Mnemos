// Copias de la base de datos (spec 022): comandos de Tauri y textos de la
// sección «Biblioteca» de Ajustes. Reflejan `src-tauri/src/copias.rs`.

import { invoke } from "@tauri-apps/api/core";

/** Lo que devuelve restaurar: la biblioteca reabierta. */
export interface InfoBiblioteca {
  root: string;
  schema_version: number;
  photos: number;
  albums: number;
  tags: number;
}

export type TipoCopia = "diaria" | "antes_de_migrar" | "antes_de_restaurar";

export interface Copia {
  nombre: string;
  tipo: TipoCopia;
  /** `AAAA-MM-DD` en las diarias; `AAAA-MM-DD hh:mm:ss` en las demás. */
  fecha: string;
  bytes: number;
  esquema: number | null;
  fotos: number | null;
  buena: boolean;
}

/** Copias de la más reciente a la más antigua. Con la base dañada hay que dar la ruta. */
export function copias(ruta?: string): Promise<Copia[]> {
  return invoke("copias", { ruta: ruta ?? null });
}

/** Restaura la copia y devuelve la biblioteca ya reabierta. */
export function restaurarCopia(
  nombre: string,
  ruta?: string,
): Promise<InfoBiblioteca> {
  return invoke("restaurar_copia", { nombre, ruta: ruta ?? null });
}

export const NOMBRE_TIPO: Record<TipoCopia, string> = {
  diaria: "Diaria",
  antes_de_migrar: "Antes de actualizar",
  antes_de_restaurar: "Antes de restaurar",
};

/** 1547 -> «1 547» (espacio duro, como en el diseño). */
export function numero(n: number): string {
  return String(Math.round(n)).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

/** Tamaño en MB con coma decimal: «9,8 MB». Por debajo de 0,1 MB, «< 0,1 MB». */
export function megas(bytes: number): string {
  const mb = bytes / 1_000_000;
  if (mb > 0 && mb < 0.1) return "< 0,1 MB";
  return `${mb.toLocaleString("es", { maximumFractionDigits: mb < 100 ? 1 : 0 })} MB`;
}

interface Partes {
  dia: Date;
  hora: string | null;
}

function partes(fecha: string): Partes | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?: (\d{2}):(\d{2}))?/.exec(fecha);
  if (!m) return null;
  return {
    dia: new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])),
    hora: m[4] ? `${m[4]}:${m[5]}` : null,
  };
}

function corta(dia: Date, hoy: Date): string {
  return dia
    .toLocaleDateString("es", {
      day: "numeric",
      month: "short",
      year: dia.getFullYear() === hoy.getFullYear() ? undefined : "numeric",
    })
    .replace(/\./g, "");
}

function diasEntre(dia: Date, hoy: Date): number {
  const inicio = new Date(hoy.getFullYear(), hoy.getMonth(), hoy.getDate());
  return Math.round((inicio.getTime() - dia.getTime()) / 86_400_000);
}

/**
 * Fecha de una copia para la lista: «Hoy, 24 nov · 10:02», «Ayer, 23 nov»,
 * «22 nov · 09:15». Las diarias solo guardan el día, así que no llevan hora.
 */
export function fechaCopia(fecha: string, hoy = new Date()): string {
  const p = partes(fecha);
  if (!p) return fecha;
  const dia = corta(p.dia, hoy);
  const atras = diasEntre(p.dia, hoy);
  const prefijo = atras === 0 ? "Hoy, " : atras === 1 ? "Ayer, " : "";
  return `${prefijo}${dia}${p.hora ? ` · ${p.hora}` : ""}`;
}

/** Para los textos: «22 nov a las 09:12» o «22 nov» si no hay hora. */
export function momentoCopia(fecha: string, hoy = new Date()): string {
  const p = partes(fecha);
  if (!p) return fecha;
  const dia = corta(p.dia, hoy);
  return p.hora ? `${dia} a las ${p.hora}` : dia;
}

/** «Hoy a las 10:02», «ayer» o «22 nov»: la última copia en la fila de Ajustes. */
export function ultimaCopia(fecha: string, hoy = new Date()): string {
  const p = partes(fecha);
  if (!p) return fecha;
  const atras = diasEntre(p.dia, hoy);
  const hora = p.hora ? ` a las ${p.hora}` : "";
  if (atras === 0) return `hoy${hora}`;
  if (atras === 1) return `ayer${hora}`;
  return `${corta(p.dia, hoy)}${hora}`;
}

/** «Última: hoy · 9 copias · 142 MB», o «Todavía no hay copias». */
export function resumenCopias(lista: Copia[], hoy = new Date()): string {
  if (lista.length === 0) return "Todavía no hay copias";
  const total = lista.reduce((suma, c) => suma + c.bytes, 0);
  const n = lista.length;
  return `Última: ${ultimaCopia(lista[0].fecha, hoy)} · ${n} ${n === 1 ? "copia" : "copias"} · ${megas(total)}`;
}

/** «versión 16 · 9,8 MB · 1 547 fotos». */
export function datosCopia(c: Copia): string {
  const partes = [
    c.esquema === null ? "versión desconocida" : `versión ${c.esquema}`,
    megas(c.bytes),
  ];
  if (c.fotos !== null)
    partes.push(`${numero(c.fotos)} ${c.fotos === 1 ? "foto" : "fotos"}`);
  return partes.join(" · ");
}
