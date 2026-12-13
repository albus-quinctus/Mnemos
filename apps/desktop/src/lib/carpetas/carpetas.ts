// Lógica de la vista Carpetas (spec 028), sin estado, para probarla sola.
// El árbol llega entero de `arbolCarpetas(tipo)`; navegar es buscar en él.
import type { CarpetaOrigen, NodoCarpeta, TipoCarpeta, Vista } from "#lib/biblioteca.ts";
import { textoFotos } from "#lib/albumes/albumes.ts";

/** Dónde se está en la vista Carpetas. */
export interface Posicion {
  tipo: TipoCarpeta;
  /** En Origen, la importación abierta; `null` en la lista de importaciones. */
  importacion: number | null;
  /** `path` del nodo abierto; `""` es la raíz de la pestaña o de la importación. */
  ruta: string;
}

/** Un paso de las migas: el nodo y cómo volver a él. */
export interface Paso {
  nodo: NodoCarpeta;
  nombre: string;
  posicion: Posicion;
}

export const MESES = [
  "enero",
  "febrero",
  "marzo",
  "abril",
  "mayo",
  "junio",
  "julio",
  "agosto",
  "septiembre",
  "octubre",
  "noviembre",
  "diciembre",
];

const esAnio = (nombre: string) => /^\d{4}$/.test(nombre);

/**
 * Nombre que se enseña de una carpeta: un mes de 01 a 12 dentro de un año
 * lleva su nombre («07 · julio»); la raíz de la biblioteca es «Biblioteca».
 */
export function nombreCarpeta(nombre: string, padre?: string): string {
  if (nombre === "") return "Biblioteca";
  if (padre !== undefined && esAnio(padre) && /^\d{2}$/.test(nombre)) {
    const mes = Number(nombre);
    if (mes >= 1 && mes <= 12) return `${nombre} · ${MESES[mes - 1]}`;
  }
  return nombre;
}

const vacio = (name: string): NodoCarpeta => ({
  name,
  path: "",
  folder: null,
  photos: 0,
  photos_total: 0,
  cover: null,
  cover_edit_version: null,
  import: null,
  children: [],
});

const suma = (nodos: NodoCarpeta[]) => nodos.reduce((s, n) => s + n.photos_total, 0);

/**
 * Raíz de la pestaña Biblioteca. Sus fotos directas son las de la raíz de la
 * biblioteca (nodo con nombre `""`). `Originales` no se enseña como carpeta:
 * sus subcarpetas (los años) salen directamente, salvo que tenga fotos
 * sueltas y además haya fotos en la raíz, para no mezclarlas.
 */
export function raizBiblioteca(arbol: NodoCarpeta[]): NodoCarpeta {
  const raiz = arbol.find((n) => n.name === "" && n.path === "");
  const resto = arbol.filter((n) => n !== raiz);
  const originales = resto.find((n) => n.path === "Originales");
  const hijos: NodoCarpeta[] = [];
  let propia = raiz;
  for (const n of resto) {
    if (n === originales && (n.folder === null || !raiz)) {
      hijos.push(...n.children);
      if (!raiz && n.folder !== null) propia = n;
    } else {
      hijos.push(n);
    }
  }
  return {
    ...vacio("Biblioteca"),
    folder: propia?.folder ?? null,
    photos: propia?.photos ?? 0,
    photos_total: suma(arbol),
    cover: arbol[0]?.cover ?? null,
    cover_edit_version: arbol[0]?.cover_edit_version ?? null,
    children: hijos,
  };
}

/** Raíz de la pestaña Origen: una carpeta por importación. */
export function raizOrigen(arbol: NodoCarpeta[]): NodoCarpeta {
  return { ...vacio("Origen"), photos_total: suma(arbol), children: arbol };
}

const dentro = (ruta: string, path: string) => ruta === path || ruta.startsWith(`${path}/`);

/**
 * Los pasos desde la raíz de la pestaña hasta la carpeta de `posicion`. Si la
 * carpeta ya no está (se quedó sin fotos), se para en la más honda que sigue.
 */
export function cadena(arbol: NodoCarpeta[], posicion: Posicion): Paso[] {
  const { tipo } = posicion;
  const raiz = tipo === "biblioteca" ? raizBiblioteca(arbol) : raizOrigen(arbol);
  const pasos: Paso[] = [
    { nodo: raiz, nombre: raiz.name, posicion: { tipo, importacion: null, ruta: "" } },
  ];
  let actual = raiz;
  if (tipo === "origen") {
    const imp = arbol.find((n) => n.import?.id === posicion.importacion);
    if (!imp?.import) return pasos;
    pasos.push({
      nodo: imp,
      nombre: imp.name,
      posicion: { tipo, importacion: imp.import.id, ruta: "" },
    });
    actual = imp;
  }
  const ruta = posicion.ruta;
  if (ruta === "") return pasos;
  for (;;) {
    const siguiente = actual.children.find((h) => dentro(ruta, h.path));
    if (!siguiente) return pasos;
    pasos.push({
      nodo: siguiente,
      nombre: nombreCarpeta(siguiente.name, actual.name),
      posicion: { tipo, importacion: posicion.importacion, ruta: siguiente.path },
    });
    if (siguiente.path === ruta) return pasos;
    actual = siguiente;
  }
}

/** Posición al abrir la tarjeta `hijo` desde `desde`. */
export function posicionHijo(desde: Posicion, hijo: NodoCarpeta): Posicion {
  if (hijo.import && desde.importacion === null && desde.tipo === "origen") {
    return { tipo: "origen", importacion: hijo.import.id, ruta: "" };
  }
  return { ...desde, ruta: hijo.path };
}

/** La vista de las fotos directas de una carpeta, o `null` si no tiene. */
export function vistaCarpeta(nodo: NodoCarpeta, tipo: TipoCarpeta): Vista | null {
  if (nodo.folder === null || nodo.photos === 0) return null;
  return tipo === "biblioteca" ? { carpeta: nodo.folder } : { carpeta_origen: nodo.folder };
}

const numero = (n: number) => n.toLocaleString("es");

/** «10 carpetas», «1 carpeta». */
export function textoCarpetas(n: number): string {
  return `${numero(n)} ${n === 1 ? "carpeta" : "carpetas"}`;
}

/** «5 importaciones», «1 importación». */
export function textoImportaciones(n: number): string {
  return `${numero(n)} ${n === 1 ? "importación" : "importaciones"}`;
}

/**
 * Resumen bajo las migas: «10 carpetas · 1983 fotos», «312 fotos» si no
 * hay subcarpetas, «5 importaciones» en la raíz de Origen y, en una
 * importación, su fecha delante («14 nov 2026 · 1 carpeta · 412 fotos»).
 */
export function resumen(paso: Paso): string {
  const { nodo, posicion } = paso;
  if (posicion.tipo === "origen" && posicion.importacion === null) {
    return textoImportaciones(nodo.children.length);
  }
  const fotos = textoFotos(nodo.photos_total);
  const texto =
    nodo.children.length > 0 ? `${textoCarpetas(nodo.children.length)} · ${fotos}` : fotos;
  // Dentro de una importación, su fecha: puede haber varias «DCIM».
  return nodo.import ? `${fechaCorta(nodo.import.started_at)} · ${texto}` : texto;
}

/** Fecha corta local: «14 nov 2026». */
export function fechaCorta(segundos: number): string {
  return new Date(segundos * 1000)
    .toLocaleDateString("es", { day: "numeric", month: "short", year: "numeric" })
    .replace(/\./g, "");
}

/** Lo que va bajo el nombre de una tarjeta: «412 fotos» o «14 nov 2026 · 412 fotos». */
export function detalleTarjeta(nodo: NodoCarpeta): string {
  const fotos = textoFotos(nodo.photos_total);
  return nodo.import ? `${fechaCorta(nodo.import.started_at)} · ${fotos}` : fotos;
}

/** «DCIM/100CANON», o «DCIM» si la foto estaba en la carpeta elegida. */
export function rutaOrigen(origen: CarpetaOrigen): string {
  const path = origen.path.replace(/\/+$/, "");
  return path ? `${origen.source_name}/${path}` : origen.source_name;
}

/** «Importada el 14 nov 2026». */
export function importadaEl(origen: CarpetaOrigen): string {
  return `Importada el ${fechaCorta(origen.imported_at)}`;
}

/** Dónde abrir Carpetas › Origen para la carpeta de origen de una foto. */
export function posicionDeOrigen(origen: CarpetaOrigen): Posicion {
  return { tipo: "origen", importacion: origen.import_id, ruta: origen.path };
}

/** Busca en el árbol de Origen la carpeta con id `id` (de `source_folders`). */
export function posicionDeCarpetaOrigen(arbol: NodoCarpeta[], id: number): Posicion | null {
  const buscar = (nodo: NodoCarpeta): NodoCarpeta | null => {
    if (nodo.folder === id) return nodo;
    for (const h of nodo.children) {
      const hallado = buscar(h);
      if (hallado) return hallado;
    }
    return null;
  };
  for (const imp of arbol) {
    const hallado = buscar(imp);
    if (hallado && imp.import) {
      return { tipo: "origen", importacion: imp.import.id, ruta: hallado.path };
    }
  }
  return null;
}
