// Textos de la pantalla Explorar (spec 021), sin estado, para probarlos solos.
import type { Coleccion, Lugar, TarjetaLugar, Vista } from "#lib/biblioteca.ts";
import type { NombreIcono } from "#lib/componentes/Icono.svelte";
import { tamano } from "#lib/visor/formato.ts";

// «always»: en español los números de cuatro cifras no se agrupan por defecto.
const numero = (n: number) => n.toLocaleString("es", { useGrouping: "always" });

/** «Hace 1 año» o «Hace 3 años». */
export function haceAnios(n: number): string {
  return n === 1 ? "Hace 1 año" : `Hace ${numero(n)} años`;
}

/** «42 elementos» o «1 elemento». */
export function textoElementos(n: number): string {
  return `${numero(n)} ${n === 1 ? "elemento" : "elementos"}`;
}

/** «86 archivos» o «1 archivo». */
export function textoArchivos(n: number): string {
  return `${numero(n)} ${n === 1 ? "archivo" : "archivos"}`;
}

/** Tarjeta y cabecera de «Archivos grandes» (spec 028): «86 archivos · 23,4 GB». */
export function textoGrandes(archivos: number, bytes: number): string {
  return `${textoArchivos(archivos)} · ${tamano(bytes)}`;
}

const TRAMOS: Record<string, string> = {
  t3: "1 GB o más",
  t2: "100 MB a 1 GB",
  t1: "10 a 100 MB",
};

/** Cabecera de un tramo de «Archivos grandes»: "t3" → «1 GB o más». */
export function nombreTramo(tramo: string): string {
  return TRAMOS[tramo] ?? tramo;
}

/** Etiqueta de cada miniatura de «Archivos grandes»: «2,3 GB». */
export function etiquetaTamano(bytes: number): string {
  return tamano(bytes);
}

const mesCorto = (d: Date) => d.toLocaleDateString("es", { month: "short" }).replace(/\./g, "");

/**
 * Días de un recuerdo, `[desde, hasta)` en segundos Unix: «12–18 nov 2025»,
 * «28 oct – 3 nov 2025» o «29 dic 2024 – 4 ene 2025».
 */
export function textoRango(desde: number, hasta: number): string {
  const a = new Date(desde * 1000);
  // `hasta` es la medianoche del día siguiente al último.
  const b = new Date((hasta - 1) * 1000);
  if (a.getFullYear() !== b.getFullYear()) {
    return `${a.getDate()} ${mesCorto(a)} ${a.getFullYear()} – ${b.getDate()} ${mesCorto(b)} ${b.getFullYear()}`;
  }
  if (a.getMonth() !== b.getMonth()) {
    return `${a.getDate()} ${mesCorto(a)} – ${b.getDate()} ${mesCorto(b)} ${b.getFullYear()}`;
  }
  return `${a.getDate()}–${b.getDate()} ${mesCorto(b)} ${b.getFullYear()}`;
}

function corta(fecha: Date, hoy: Date): string {
  return fecha
    .toLocaleDateString("es", {
      day: "numeric",
      month: "short",
      year: fecha.getFullYear() === hoy.getFullYear() ? undefined : "numeric",
    })
    .replace(/\./g, "");
}

/** «Última importación: 14 nov» (con el año si no es el actual). */
export function ultimaImportacion(segundos: number, hoy = new Date()): string {
  return `Última importación: ${corta(new Date(segundos * 1000), hoy)}`;
}

/** Cabecera de un día en Añadidas recientemente: «Importadas el 14 nov». */
export function importadasEl(dia: string, hoy = new Date()): string {
  const [anio, mes, d] = dia.split("-").map(Number);
  return `Importadas el ${corta(new Date(anio, mes - 1, d), hoy)}`;
}

export const COLECCIONES: Record<Coleccion, { nombre: string; icono: NombreIcono }> = {
  videos: { nombre: "Vídeos", icono: "video" },
  movimiento: { nombre: "Con movimiento", icono: "movimiento" },
  capturas: { nombre: "Capturas de pantalla", icono: "captura" },
  panoramicas: { nombre: "Panorámicas", icono: "panoramica" },
  editadas: { nombre: "Editadas", icono: "editar" },
  raw: { nombre: "RAW", icono: "raw" },
  recientes: { nombre: "Añadidas recientemente", icono: "reciente" },
  con_problemas: { nombre: "Con problemas", icono: "aviso" },
  faltan: { nombre: "Faltan", icono: "aviso" },
  danadas: { nombre: "Dañadas", icono: "aviso" },
  grandes: { nombre: "Archivos grandes", icono: "grandes" },
};

/** La colección de una vista, o `null` si no es una colección. */
export function coleccionDe(vista: Vista): Coleccion | null {
  return typeof vista === "object" && "coleccion" in vista ? vista.coleccion : null;
}

/** Filtros de «Con problemas» (decisión 012): cada uno es su propia vista. */
export const FILTROS_PROBLEMAS = [
  { coleccion: "con_problemas", texto: "Todas" },
  { coleccion: "faltan", texto: "Faltan" },
  { coleccion: "danadas", texto: "Dañadas" },
] as const satisfies readonly { coleccion: Coleccion; texto: string }[];

/** La colección «Con problemas» (spec 022), con o sin filtro. */
export function esConProblemas(vista: Vista): boolean {
  return FILTROS_PROBLEMAS.some((f) => f.coleccion === coleccionDe(vista));
}

/** Qué decir cuando «Con problemas» (o uno de sus filtros) queda vacía. */
export function vacioProblemas(vista: Vista): { titulo: string; texto: string } {
  switch (coleccionDe(vista)) {
    case "faltan":
      return {
        titulo: "No falta ningún archivo",
        texto: "Las fotos olvidadas o encontradas en otra carpeta ya no salen aquí.",
      };
    case "danadas":
      return {
        titulo: "No hay archivos dañados",
        texto: "La última comprobación no encontró ningún archivo dañado.",
      };
    default:
      return {
        titulo: "No hay archivos con problemas",
        texto: "La última comprobación no encontró nada dañado ni que falte.",
      };
  }
}

/** Vistas que se abren desde Explorar: una colección, un recuerdo o un lugar. */
export function esVistaExplorar(vista: Vista): boolean {
  return typeof vista === "object" && ("coleccion" in vista || "rango" in vista || "lugar" in vista);
}

// Lugares (spec 026).

/** «Asturias, España»; sin región, solo el país. */
export function subtituloLugar(lugar: Lugar): string {
  return [lugar.region, lugar.country].filter((t) => t !== "").join(", ");
}

/** Bajo el nombre de una tarjeta: «Asturias, España · 128». */
export function detalleTarjetaLugar(t: TarjetaLugar): string {
  return `${subtituloLugar(t.place)} · ${numero(t.photos)}`;
}

/** «Oviedo, Asturias, España», para el panel Detalles. */
export function lugarCompleto(lugar: Lugar): string {
  return [lugar.name, subtituloLugar(lugar)].filter((t) => t !== "").join(", ");
}

/** Aviso bajo el título de la fila: «Buscando lugares… 1 200 de 10 000». */
export function avisoBuscandoLugares(hechos: number, total: number): string {
  return `Buscando lugares… ${numero(Math.min(hechos, total))} de ${numero(total)}`;
}

/** Tarjeta final de la fila: «27 lugares más»; sirve también para el botón. */
export function textoLugares(n: number): string {
  return `${numero(n)} ${n === 1 ? "lugar" : "lugares"}`;
}

export interface GrupoPais {
  code: string;
  country: string;
  photos: number;
  places: TarjetaLugar[];
}

/**
 * Agrupa los lugares por país: países de más a menos fotos y, dentro, ciudades
 * de más a menos (a igualdad, por nombre).
 */
export function agruparPorPais(tarjetas: TarjetaLugar[]): GrupoPais[] {
  const grupos = new Map<string, GrupoPais>();
  for (const t of tarjetas) {
    const g = grupos.get(t.place.country_code) ?? {
      code: t.place.country_code,
      country: t.place.country,
      photos: 0,
      places: [],
    };
    g.photos += t.photos;
    g.places.push(t);
    grupos.set(t.place.country_code, g);
  }
  const porNombre = (a: string, b: string) => a.localeCompare(b, "es");
  const lista = [...grupos.values()];
  for (const g of lista) {
    g.places.sort((a, b) => b.photos - a.photos || porNombre(a.place.name, b.place.name));
  }
  return lista.sort((a, b) => b.photos - a.photos || porNombre(a.country, b.country));
}

/** Cita de los datos de lugares, para Ajustes (CC BY 4.0). */
export const CREDITO_LUGARES = "Datos de lugares: GeoNames (geonames.org), licencia CC BY 4.0";
