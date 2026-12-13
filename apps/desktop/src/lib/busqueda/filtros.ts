// Funciones puras del panel de filtros (spec 024): sin estado ni interfaz.

import type { Filtros, OpcionesFiltros } from "#lib/biblioteca.ts";

export const TIPOS = [
  { valor: null, texto: "Todo" },
  { valor: "fotos", texto: "Fotos" },
  { valor: "videos", texto: "Vídeos" },
  { valor: "raw", texto: "RAW" },
] as const;

/** Quita los campos vacíos: `{}` es «sin filtros». */
export function normalizar(f: Filtros): Filtros {
  const limpio: Filtros = {};
  if (f.tipo) limpio.tipo = f.tipo;
  if (f.camara) limpio.camara = f.camara;
  if (f.objetivo) limpio.objetivo = f.objetivo;
  if (f.desde) limpio.desde = f.desde;
  if (f.hasta) limpio.hasta = f.hasta;
  if (f.favoritas) limpio.favoritas = true;
  if (f.album != null) limpio.album = f.album;
  if (f.etiqueta != null) limpio.etiqueta = f.etiqueta;
  return limpio;
}

export function sinFiltros(f: Filtros): boolean {
  return Object.keys(normalizar(f)).length === 0;
}

/** Cuántos filtros hay activos: el rango de fechas cuenta como uno. */
export function contarFiltros(f: Filtros): number {
  const n = normalizar(f);
  return (
    Object.keys(n).length - (n.desde && n.hasta ? 1 : 0)
  );
}

/** Los objetivos que se ofrecen: con cámara elegida, solo los de esa cámara. */
export function objetivosDe(
  opciones: OpcionesFiltros,
  camara: string | null | undefined,
): { nombre: string; fotos: number }[] {
  const suma = new Map<string, number>();
  for (const o of opciones.objetivos) {
    if (camara && o.camara !== camara) continue;
    suma.set(o.nombre, (suma.get(o.nombre) ?? 0) + o.fotos);
  }
  return [...suma]
    .map(([nombre, fotos]) => ({ nombre, fotos }))
    .sort((a, b) => b.fotos - a.fotos || a.nombre.localeCompare(b.nombre, "es"));
}

const MESES = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];

/** «2023-06-01» como «1 jun 2023». */
export function diaLegible(dia: string): string {
  const [a, m, d] = dia.split("-").map(Number);
  if (!a || !m || !d) return dia;
  return `${d} ${MESES[m - 1]} ${a}`;
}

export type Pastilla = { clave: keyof Filtros | "fechas"; texto: string };

/** Una pastilla por filtro activo, en el orden del panel. */
export function pastillas(f: Filtros, opciones: OpcionesFiltros | null): Pastilla[] {
  const n = normalizar(f);
  const lista: Pastilla[] = [];
  if (n.tipo) lista.push({ clave: "tipo", texto: TIPOS.find((t) => t.valor === n.tipo)!.texto });
  if (n.camara) lista.push({ clave: "camara", texto: n.camara });
  if (n.objetivo) lista.push({ clave: "objetivo", texto: n.objetivo });
  if (n.desde || n.hasta) {
    const texto =
      n.desde && n.hasta
        ? `${diaLegible(n.desde)} – ${diaLegible(n.hasta)}`
        : n.desde
          ? `Desde ${diaLegible(n.desde)}`
          : `Hasta ${diaLegible(n.hasta!)}`;
    lista.push({ clave: "fechas", texto });
  }
  if (n.favoritas) lista.push({ clave: "favoritas", texto: "Favoritas" });
  if (n.album != null) {
    const album = opciones?.albumes.find((a) => a.id === n.album);
    lista.push({ clave: "album", texto: `Álbum: ${album?.nombre ?? "…"}` });
  }
  if (n.etiqueta != null) {
    const etiqueta = opciones?.etiquetas.find((e) => e.id === n.etiqueta);
    lista.push({ clave: "etiqueta", texto: `Etiqueta: ${etiqueta?.nombre ?? "…"}` });
  }
  return lista;
}

/** Quita el filtro de una pastilla. Quitar la cámara quita también un objetivo que ya no encaja. */
export function quitar(f: Filtros, clave: Pastilla["clave"]): Filtros {
  const n = normalizar(f);
  if (clave === "fechas") {
    delete n.desde;
    delete n.hasta;
  } else {
    delete n[clave];
  }
  return n;
}

/** Con otra cámara, el objetivo elegido se mantiene solo si esa cámara lo ha usado. */
export function conCamara(
  f: Filtros,
  camara: string | null,
  opciones: OpcionesFiltros,
): Filtros {
  const n = normalizar({ ...f, camara });
  if (n.objetivo && !objetivosDe(opciones, n.camara).some((o) => o.nombre === n.objetivo)) {
    delete n.objetivo;
  }
  return n;
}
