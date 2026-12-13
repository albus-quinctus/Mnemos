import { describe, expect, it } from "vitest";
import type { Lugar, TarjetaLugar } from "#lib/biblioteca.ts";
import {
  agruparPorPais,
  avisoBuscandoLugares,
  coleccionDe,
  COLECCIONES,
  detalleTarjetaLugar,
  esConProblemas,
  FILTROS_PROBLEMAS,
  vacioProblemas,
  lugarCompleto,
  subtituloLugar,
  textoLugares,
  esVistaExplorar,
  etiquetaTamano,
  haceAnios,
  importadasEl,
  nombreTramo,
  textoArchivos,
  textoElementos,
  textoGrandes,
  textoRango,
  ultimaImportacion,
} from "./explorar";

/** Segundos Unix de una medianoche local. */
const medianoche = (a: number, m: number, d: number) => new Date(a, m - 1, d).getTime() / 1000;

describe("textos de Explorar", () => {
  it("dice hace cuántos años", () => {
    expect(haceAnios(1)).toBe("Hace 1 año");
    expect(haceAnios(7)).toBe("Hace 7 años");
  });

  it("cuenta elementos", () => {
    expect(textoElementos(1)).toBe("1 elemento");
    expect(textoElementos(42)).toBe("42 elementos");
  });

  it("escribe el rango de un recuerdo", () => {
    expect(textoRango(medianoche(2025, 11, 12), medianoche(2025, 11, 19))).toBe("12–18 nov 2025");
    expect(textoRango(medianoche(2025, 10, 28), medianoche(2025, 11, 4))).toBe(
      "28 oct – 3 nov 2025",
    );
    expect(textoRango(medianoche(2024, 12, 29), medianoche(2025, 1, 5))).toBe(
      "29 dic 2024 – 4 ene 2025",
    );
  });

  it("dice cuándo fue la última importación", () => {
    const hoy = new Date(2026, 10, 16);
    expect(ultimaImportacion(medianoche(2026, 11, 14) + 3600, hoy)).toBe(
      "Última importación: 14 nov",
    );
    expect(ultimaImportacion(medianoche(2025, 3, 2), hoy)).toBe("Última importación: 2 mar 2025");
  });

  it("titula los días de Añadidas recientemente", () => {
    const hoy = new Date(2026, 10, 16);
    expect(importadasEl("2026-11-14", hoy)).toBe("Importadas el 14 nov");
    expect(importadasEl("2025-01-02", hoy)).toBe("Importadas el 2 ene 2025");
  });

  it("reconoce las vistas de Explorar", () => {
    expect(coleccionDe({ coleccion: "videos" })).toBe("videos");
    expect(coleccionDe({ album: 3 })).toBeNull();
    expect(coleccionDe("fotos")).toBeNull();
    expect(esVistaExplorar({ rango: { desde: 1, hasta: 2 } })).toBe(true);
    expect(esVistaExplorar({ coleccion: "raw" })).toBe(true);
    expect(esVistaExplorar({ etiqueta: 1 })).toBe(false);
  });
});

describe("Archivos grandes (spec 028)", () => {
  it("cuenta archivos y suma su tamaño", () => {
    expect(textoArchivos(1)).toBe("1 archivo");
    expect(textoArchivos(86)).toBe("86 archivos");
    expect(textoGrandes(86, 23_400_000_000)).toBe("86 archivos · 23,4 GB");
  });

  it("nombra cada tramo", () => {
    expect(nombreTramo("t3")).toBe("1 GB o más");
    expect(nombreTramo("t2")).toBe("100 MB a 1 GB");
    expect(nombreTramo("t1")).toBe("10 a 100 MB");
  });

  it("escribe la etiqueta de tamaño de cada miniatura", () => {
    expect(etiquetaTamano(2_300_000_000)).toBe("2,3 GB");
    expect(etiquetaTamano(842_000_000)).toBe("842 MB");
    expect(etiquetaTamano(15_400_000)).toBe("15,4 MB");
  });
});

const lugar = (id: number, name: string, region: string, code: string, country: string): Lugar => ({
  id,
  name,
  region,
  country_code: code,
  country,
  latitude: 0,
  longitude: 0,
});
const tarjeta = (l: Lugar, photos: number): TarjetaLugar => ({
  place: l,
  photos,
  cover: 1,
  cover_edit_version: null,
  cover_duration_ms: null,
});

describe("lugares", () => {
  const oviedo = lugar(1, "Oviedo", "Asturias", "ES", "España");
  const gijon = lugar(2, "Gijón", "Asturias", "ES", "España");
  const roma = lugar(3, "Roma", "Lazio", "IT", "Italia");
  const florencia = lugar(4, "Florencia", "Toscana", "IT", "Italia");
  const monaco = lugar(5, "Mónaco", "", "MC", "Mónaco");

  it("escribe el subtítulo y el texto de la tarjeta", () => {
    expect(subtituloLugar(oviedo)).toBe("Asturias, España");
    expect(subtituloLugar(monaco)).toBe("Mónaco");
    expect(detalleTarjetaLugar(tarjeta(oviedo, 128))).toBe("Asturias, España · 128");
    expect(detalleTarjetaLugar(tarjeta(oviedo, 1280))).toBe("Asturias, España · 1.280");
    expect(lugarCompleto(oviedo)).toBe("Oviedo, Asturias, España");
    expect(lugarCompleto(monaco)).toBe("Mónaco, Mónaco");
  });

  it("avisa del avance de la búsqueda", () => {
    expect(avisoBuscandoLugares(1200, 10000)).toBe("Buscando lugares… 1.200 de 10.000");
    expect(avisoBuscandoLugares(0, 40)).toBe("Buscando lugares… 0 de 40");
    expect(avisoBuscandoLugares(50, 40)).toBe("Buscando lugares… 40 de 40");
  });

  it("cuenta lugares", () => {
    expect(textoLugares(1)).toBe("1 lugar");
    expect(textoLugares(27)).toBe("27 lugares");
  });

  it("agrupa por país, de más a menos fotos", () => {
    const grupos = agruparPorPais([
      tarjeta(roma, 50),
      tarjeta(gijon, 90),
      tarjeta(florencia, 60),
      tarjeta(oviedo, 128),
      tarjeta(monaco, 3),
    ]);
    expect(grupos.map((g) => [g.country, g.photos])).toEqual([
      ["España", 218],
      ["Italia", 110],
      ["Mónaco", 3],
    ]);
    expect(grupos[0].places.map((t) => t.place.name)).toEqual(["Oviedo", "Gijón"]);
    expect(grupos[1].places.map((t) => t.place.name)).toEqual(["Florencia", "Roma"]);
    expect(agruparPorPais([])).toEqual([]);
  });

  it("reconoce un lugar como vista de Explorar", () => {
    expect(esVistaExplorar({ lugar: 4 })).toBe(true);
  });
});

describe("filtros de «Con problemas» (decisión 012)", () => {
  it("«Todas», «Faltan» y «Dañadas» son la misma colección con filtro", () => {
    expect(FILTROS_PROBLEMAS.map((f) => f.texto)).toEqual(["Todas", "Faltan", "Dañadas"]);
    for (const f of FILTROS_PROBLEMAS) {
      expect(esConProblemas({ coleccion: f.coleccion })).toBe(true);
      expect(COLECCIONES[f.coleccion].icono).toBe("aviso");
    }
    expect(esConProblemas({ coleccion: "videos" })).toBe(false);
    expect(esConProblemas("fotos")).toBe(false);
  });

  it("cada filtro dice lo suyo cuando queda vacío", () => {
    expect(vacioProblemas({ coleccion: "con_problemas" }).titulo).toBe(
      "No hay archivos con problemas",
    );
    expect(vacioProblemas({ coleccion: "faltan" }).titulo).toBe("No falta ningún archivo");
    expect(vacioProblemas({ coleccion: "danadas" }).titulo).toBe("No hay archivos dañados");
  });
});
