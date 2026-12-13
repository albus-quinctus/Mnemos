// Pestaña «Parecidas» de Duplicados (spec 027): tipos, comandos de Tauri y
// textos. Reflejan los comandos `parecidas_*` del núcleo.
import { invoke } from "@tauri-apps/api/core";
import type { FotoCuadricula } from "#lib/biblioteca.ts";
import { textoFotos } from "#lib/pilas/pilas.ts";
import { tamano } from "#lib/visor/formato.ts";
import { separarRuta } from "./duplicados";

export interface EventoParecidas {
  estado: "en_curso" | "terminada" | "cancelada" | "error";
  hechas: number;
  total: number;
  mensaje?: string | null;
}

export interface EstadoParecidas {
  total: number;
  calculadas: number;
  planas: number;
  fallidas: number;
  pendientes: number;
  esperan_miniatura: number;
  en_curso: EventoParecidas | null;
}

export interface FotoParecida {
  id: number;
  content_hash: string;
  rel_path: string;
  width: number | null;
  height: number | null;
  size_bytes: number;
  date: number;
  day: string;
  format: string;
  favorite: boolean;
  archived: boolean;
  in_stack: boolean;
  exists: boolean;
}

export interface GrupoParecido {
  key: string;
  date: number;
  photos: FotoParecida[];
}

export interface ResumenParecidas {
  groups: number;
  photos: number;
}

/** Dónde sigue la página siguiente: justo después de este grupo. */
export interface CursorParecidas {
  date: number;
  key: string;
}

export interface PaginaParecidas {
  summary: ResumenParecidas;
  groups: GrupoParecido[];
  next: CursorParecidas | null;
}

/** Lo que devuelve `parecidas_descartar` y recibe `parecidas_restaurar`. */
export interface Descartadas {
  pairs: [string, string][];
}

export function parecidasCalcular(): Promise<void> {
  return invoke("parecidas_calcular");
}

export function parecidasEstado(): Promise<EstadoParecidas> {
  return invoke("parecidas_estado");
}

export function parecidasCancelar(): Promise<void> {
  return invoke("parecidas_cancelar");
}

export function parecidasGrupos(despues: CursorParecidas | null, limite: number): Promise<PaginaParecidas> {
  return invoke("parecidas_grupos", { despues, limite });
}

/**
 * «No son parecidas». Con fotos marcadas se separan del resto del grupo; sin
 * marcar, se descartan todas entre sí. `grupo` son los ids del grupo entero.
 */
export function parecidasDescartar(marcadas: number[], grupo: number[]): Promise<Descartadas> {
  return invoke("parecidas_descartar", { marcadas, grupo });
}

export function parecidasRestaurar(deshacer: Descartadas): Promise<void> {
  return invoke("parecidas_restaurar", { deshacer });
}

/** Miles con espacio fino sin separación, también en 4 cifras: «1 234». */
export function miles(n: number): string {
  return String(Math.trunc(n)).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

/** «4032 × 3024»; vacío si no se conocen las medidas. */
export function medidas(f: Pick<FotoParecida, "width" | "height">): string {
  return f.width && f.height ? `${f.width} × ${f.height}` : "";
}

/** «3,2 MB». */
export function tamanoFoto(f: Pick<FotoParecida, "size_bytes">): string {
  return tamano(f.size_bytes);
}

/** «12 grupos con 31 fotos parecidas». */
export function textoResumenParecidas(r: ResumenParecidas): string {
  const grupos = r.groups === 1 ? "1 grupo" : `${miles(r.groups)} grupos`;
  const fotos = r.photos === 1 ? "1 foto parecida" : `${miles(r.photos)} fotos parecidas`;
  return `${grupos} con ${fotos}`;
}

/** «Preparando la comparación: 1 234 de 10 000». */
export function textoProgreso(e: Pick<EventoParecidas, "hechas" | "total">): string {
  return `Preparando la comparación: ${miles(e.hechas)} de ${miles(e.total)}`;
}

/** Porcentaje de 0 a 100 para la barra. */
export function porcentaje(e: Pick<EventoParecidas, "hechas" | "total">): number {
  if (e.total <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((e.hechas / e.total) * 100)));
}

/** «Faltan 200 miniaturas; se compararán cuando estén». */
export function textoMiniaturas(n: number): string {
  if (n === 1) return "Falta 1 miniatura; se comparará cuando esté";
  return `Faltan ${miles(n)} miniaturas; se compararán cuando estén`;
}

/** Avisos de una foto, en el orden en que se enseñan. */
export function avisosFoto(f: Pick<FotoParecida, "favorite" | "archived" | "in_stack" | "exists">): string[] {
  const avisos: string[] = [];
  if (f.favorite) avisos.push("Favorita");
  if (f.archived) avisos.push("Archivada");
  if (f.in_stack) avisos.push("En una pila");
  if (!f.exists) avisos.push("Desaparecida");
  return avisos;
}

/** Texto del aviso tras apilar. */
export function textoApiladas(n: number): string {
  return `${textoFotos(n)} apiladas`;
}

/** Las fotos de un grupo como fotos para el visor. */
export function fotosDelGrupoParecido(g: GrupoParecido): FotoCuadricula[] {
  return g.photos.map((f) => ({
    id: f.id,
    name: separarRuta(f.rel_path).nombre,
    month: f.day.slice(0, 7),
    day: f.day,
    date: f.date,
    width: f.width,
    height: f.height,
    thumbnail_failed: false,
    favorite: f.favorite,
    archived: f.archived,
    edit_version: null,
    media_kind: "foto",
    verify_problem: null,
    duration_ms: null,
    stack: null,
    size_bytes: f.size_bytes,
  }));
}
