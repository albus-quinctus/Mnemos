import { describe, expect, it } from "vitest";
import type { CarpetaOrigen, NodoCarpeta } from "#lib/biblioteca.ts";
import {
  cadena,
  detalleTarjeta,
  importadaEl,
  nombreCarpeta,
  posicionDeCarpetaOrigen,
  posicionDeOrigen,
  posicionHijo,
  raizBiblioteca,
  resumen,
  rutaOrigen,
  textoCarpetas,
  vistaCarpeta,
  type Posicion,
} from "./carpetas";

function nodo(name: string, path: string, extra: Partial<NodoCarpeta> = {}): NodoCarpeta {
  const children = extra.children ?? [];
  const photos = extra.photos ?? 0;
  return {
    name,
    path,
    folder: null,
    photos,
    photos_total: photos + children.reduce((s, h) => s + h.photos_total, 0),
    cover: null,
    cover_edit_version: null,
    import: null,
    ...extra,
    children,
  };
}

const julio = nodo("07", "Originales/2024/07", { folder: 7, photos: 312 });
const agosto = nodo("08", "Originales/2024/08", { folder: 8, photos: 512 });
const y2024 = nodo("2024", "Originales/2024", { children: [agosto, julio] });
const y2023 = nodo("2023", "Originales/2023", {
  children: [nodo("13", "Originales/2023/13", { folder: 13, photos: 2 })],
});
const originales = nodo("Originales", "Originales", { children: [y2024, y2023] });
const biblioteca = [originales];

const canon = nodo("100CANON", "100CANON", { folder: 21, photos: 400 });
const dia = (m: number, d: number) => Date.UTC(2026, m - 1, d, 12) / 1000;
const dcim = nodo("DCIM", "", {
  folder: 20,
  photos: 12,
  children: [canon],
  import: { id: 5, source_name: "DCIM", started_at: dia(11, 14), copied: 412 },
});
const takeout = nodo("Takeout", "", {
  children: [
    nodo("Google Fotos", "Google Fotos", {
      children: [nodo("Viaje", "Google Fotos/Viaje", { folder: 31, photos: 3 })],
    }),
  ],
  import: { id: 4, source_name: "Takeout", started_at: dia(10, 20), copied: 3 },
});
const origen = [dcim, takeout];

const enBiblioteca = (ruta: string): Posicion => ({ tipo: "biblioteca", importacion: null, ruta });

describe("nombreCarpeta", () => {
  it("pone el nombre del mes a 01-12 dentro de un año", () => {
    expect(nombreCarpeta("07", "2024")).toBe("07 · julio");
    expect(nombreCarpeta("01", "1999")).toBe("01 · enero");
    expect(nombreCarpeta("12", "2024")).toBe("12 · diciembre");
  });

  it("deja igual lo que no es un mes de un año", () => {
    expect(nombreCarpeta("13", "2024")).toBe("13");
    expect(nombreCarpeta("00", "2024")).toBe("00");
    expect(nombreCarpeta("7", "2024")).toBe("7");
    expect(nombreCarpeta("07", "Viajes")).toBe("07");
    expect(nombreCarpeta("07")).toBe("07");
  });

  it("llama «Biblioteca» a la raíz", () => {
    expect(nombreCarpeta("")).toBe("Biblioteca");
  });
});

describe("raizBiblioteca", () => {
  it("salta Originales y enseña los años", () => {
    const raiz = raizBiblioteca(biblioteca);
    expect(raiz.children.map((n) => n.name)).toEqual(["2024", "2023"]);
    expect(raiz.folder).toBeNull();
    expect(raiz.photos_total).toBe(826);
  });

  it("usa las fotos de la raíz de la biblioteca como fotos directas", () => {
    const suelta = nodo("", "", { folder: 1, photos: 4 });
    const raiz = raizBiblioteca([suelta, originales]);
    expect(raiz.folder).toBe(1);
    expect(raiz.photos).toBe(4);
    expect(raiz.children.map((n) => n.name)).toEqual(["2024", "2023"]);
    expect(raiz.photos_total).toBe(830);
  });

  it("no mezcla las fotos sueltas de Originales con las de la raíz", () => {
    const conFotos = { ...originales, folder: 2, photos: 1 };
    const suelta = nodo("", "", { folder: 1, photos: 4 });
    expect(raizBiblioteca([conFotos]).folder).toBe(2);
    const raiz = raizBiblioteca([suelta, conFotos]);
    expect(raiz.folder).toBe(1);
    expect(raiz.children.map((n) => n.name)).toEqual(["Originales"]);
  });
});

describe("cadena y migas", () => {
  it("va de Biblioteca al mes", () => {
    const pasos = cadena(biblioteca, enBiblioteca("Originales/2024/07"));
    expect(pasos.map((p) => p.nombre)).toEqual(["Biblioteca", "2024", "07 · julio"]);
    expect(pasos[1].posicion).toEqual(enBiblioteca("Originales/2024"));
    expect(pasos[2].nodo).toBe(julio);
  });

  it("no confunde carpetas con el mismo principio", () => {
    const a = nodo("Viaje", "Originales/Viaje", { folder: 1, photos: 1 });
    const b = nodo("Viaje 2", "Originales/Viaje 2", { folder: 2, photos: 1 });
    const arbol = [nodo("Originales", "Originales", { children: [a, b] })];
    expect(cadena(arbol, enBiblioteca("Originales/Viaje 2")).at(-1)?.nodo).toBe(b);
  });

  it("se para en la carpeta más honda que sigue", () => {
    const pasos = cadena(biblioteca, enBiblioteca("Originales/2024/03"));
    expect(pasos.map((p) => p.nombre)).toEqual(["Biblioteca", "2024"]);
    expect(cadena(biblioteca, enBiblioteca("Otra/cosa"))).toHaveLength(1);
  });

  it("en Origen pasa por la importación", () => {
    const pasos = cadena(origen, { tipo: "origen", importacion: 4, ruta: "Google Fotos/Viaje" });
    expect(pasos.map((p) => p.nombre)).toEqual(["Origen", "Takeout", "Google Fotos", "Viaje"]);
    const viaje: Posicion = { tipo: "origen", importacion: 4, ruta: "Google Fotos/Viaje" };
    expect(pasos[3].posicion).toEqual(viaje);
    expect(cadena(origen, { tipo: "origen", importacion: 99, ruta: "" })).toHaveLength(1);
  });
});

describe("posicionHijo y vistaCarpeta", () => {
  it("abre una importación desde la raíz de Origen", () => {
    const raiz: Posicion = { tipo: "origen", importacion: null, ruta: "" };
    expect(posicionHijo(raiz, dcim)).toEqual({ tipo: "origen", importacion: 5, ruta: "" });
    const dentro = posicionHijo(raiz, dcim);
    const canonEn: Posicion = { tipo: "origen", importacion: 5, ruta: "100CANON" };
    expect(posicionHijo(dentro, canon)).toEqual(canonEn);
  });

  it("da la vista de las fotos directas", () => {
    expect(vistaCarpeta(julio, "biblioteca")).toEqual({ carpeta: 7 });
    expect(vistaCarpeta(canon, "origen")).toEqual({ carpeta_origen: 21 });
    expect(vistaCarpeta(y2024, "biblioteca")).toBeNull();
  });
});

describe("recuentos", () => {
  it("resume carpetas y fotos con las subcarpetas", () => {
    const pasos = cadena(biblioteca, enBiblioteca("Originales/2024"));
    expect(resumen(pasos[1])).toBe("2 carpetas · 824 fotos");
    expect(resumen(cadena(biblioteca, enBiblioteca("Originales/2024/07"))[2])).toBe("312 fotos");
    expect(resumen(cadena(biblioteca, enBiblioteca(""))[0])).toBe("2 carpetas · 826 fotos");
  });

  it("cuenta importaciones en la raíz de Origen", () => {
    const raiz = cadena(origen, { tipo: "origen", importacion: null, ruta: "" })[0];
    expect(resumen(raiz)).toBe("2 importaciones");
    const enDcim = cadena(origen, { tipo: "origen", importacion: 5, ruta: "" })[1];
    expect(resumen(enDcim)).toBe("14 nov 2026 · 1 carpeta · 412 fotos");
    expect(resumen(cadena([dcim], { tipo: "origen", importacion: null, ruta: "" })[0])).toBe(
      "1 importación",
    );
  });

  it("escribe las tarjetas", () => {
    expect(textoCarpetas(1)).toBe("1 carpeta");
    expect(detalleTarjeta(y2024)).toBe("824 fotos");
    expect(detalleTarjeta(nodo("x", "x", { folder: 1, photos: 1 }))).toBe("1 foto");
    expect(detalleTarjeta(dcim)).toBe("14 nov 2026 · 412 fotos");
  });
});

describe("carpeta de origen en Detalles", () => {
  const origenDe = (path: string): CarpetaOrigen => ({
    id: 21,
    import_id: 5,
    source_name: "DCIM",
    path,
    imported_at: Date.UTC(2026, 10, 14, 12) / 1000,
  });

  it("une el nombre de la importación y la ruta, sin «/» final", () => {
    expect(rutaOrigen(origenDe("100CANON"))).toBe("DCIM/100CANON");
    expect(rutaOrigen(origenDe("a/b"))).toBe("DCIM/a/b");
    expect(rutaOrigen(origenDe(""))).toBe("DCIM");
  });

  it("dice cuándo se importó", () => {
    expect(importadaEl(origenDe(""))).toBe("Importada el 14 nov 2026");
  });

  it("lleva a Carpetas › Origen en esa carpeta", () => {
    const posicion = posicionDeOrigen(origenDe("100CANON"));
    expect(posicion).toEqual({ tipo: "origen", importacion: 5, ruta: "100CANON" });
    expect(cadena(origen, posicion).map((p) => p.nombre)).toEqual(["Origen", "DCIM", "100CANON"]);
  });

  it("encuentra una carpeta de origen por su id", () => {
    expect(posicionDeCarpetaOrigen(origen, 21)).toEqual({
      tipo: "origen",
      importacion: 5,
      ruta: "100CANON",
    });
    const raizDcim: Posicion = { tipo: "origen", importacion: 5, ruta: "" };
    expect(posicionDeCarpetaOrigen(origen, 20)).toEqual(raizDcim);
    expect(posicionDeCarpetaOrigen(origen, 31)?.ruta).toBe("Google Fotos/Viaje");
    expect(posicionDeCarpetaOrigen(origen, 999)).toBeNull();
  });
});
