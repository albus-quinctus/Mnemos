import { describe, expect, it } from "vitest";
import type { OpcionesFiltros } from "#lib/biblioteca.ts";
import {
  conCamara,
  contarFiltros,
  diaLegible,
  normalizar,
  objetivosDe,
  pastillas,
  quitar,
  sinFiltros,
} from "./filtros";

const opciones: OpcionesFiltros = {
  camaras: [
    { nombre: "Canon EOS 80D", fotos: 1284 },
    { nombre: "Pixel 7", fotos: 1106 },
  ],
  objetivos: [
    { camara: "Canon EOS 80D", nombre: "EF 50mm", fotos: 10 },
    { camara: "Canon EOS 80D", nombre: "EF-S 18-55mm", fotos: 30 },
    { camara: "Pixel 7", nombre: "Pixel 7 back camera", fotos: 20 },
    { camara: "Pixel 7", nombre: "EF 50mm", fotos: 5 },
  ],
  albumes: [{ id: 3, nombre: "Verano", fotos: 4 }],
  etiquetas: [{ id: 9, nombre: "Playa", fotos: 7 }],
};

describe("filtros", () => {
  it("quita los campos vacíos", () => {
    expect(normalizar({ tipo: null, camara: "", desde: "", favoritas: false, album: null })).toEqual({});
    expect(sinFiltros({ objetivo: null })).toBe(true);
    expect(sinFiltros({ album: 0 })).toBe(false);
  });

  it("cuenta el rango de fechas como un filtro", () => {
    expect(contarFiltros({ desde: "2023-06-01", hasta: "2023-08-31" })).toBe(1);
    expect(contarFiltros({ desde: "2023-06-01", tipo: "videos", favoritas: true })).toBe(3);
    expect(contarFiltros({})).toBe(0);
  });

  it("los objetivos, sin cámara, suman las de todas las cámaras", () => {
    expect(objetivosDe(opciones, null)).toEqual([
      { nombre: "EF-S 18-55mm", fotos: 30 },
      { nombre: "Pixel 7 back camera", fotos: 20 },
      { nombre: "EF 50mm", fotos: 15 },
    ]);
  });

  it("con cámara, solo los usados con ella", () => {
    expect(objetivosDe(opciones, "Pixel 7").map((o) => o.nombre)).toEqual([
      "Pixel 7 back camera",
      "EF 50mm",
    ]);
  });

  it("al cambiar de cámara se quita el objetivo que ya no encaja", () => {
    const f = { camara: "Canon EOS 80D", objetivo: "EF-S 18-55mm" };
    expect(conCamara(f, "Pixel 7", opciones)).toEqual({ camara: "Pixel 7" });
    expect(conCamara({ ...f, objetivo: "EF 50mm" }, "Pixel 7", opciones)).toEqual({
      camara: "Pixel 7",
      objetivo: "EF 50mm",
    });
    expect(conCamara(f, null, opciones)).toEqual({ objetivo: "EF-S 18-55mm" });
  });

  it("escribe los días en español", () => {
    expect(diaLegible("2023-06-01")).toBe("1 jun 2023");
    expect(diaLegible("2023-12-31")).toBe("31 dic 2023");
  });

  it("hace una pastilla por filtro, con las fechas juntas", () => {
    const lista = pastillas(
      {
        tipo: "videos",
        camara: "Canon EOS 80D",
        desde: "2023-06-01",
        hasta: "2023-08-31",
        favoritas: true,
        album: 3,
        etiqueta: 9,
      },
      opciones,
    );
    expect(lista.map((p) => p.texto)).toEqual([
      "Vídeos",
      "Canon EOS 80D",
      "1 jun 2023 – 31 ago 2023",
      "Favoritas",
      "Álbum: Verano",
      "Etiqueta: Playa",
    ]);
  });

  it("un solo extremo de fechas dice desde o hasta", () => {
    expect(pastillas({ desde: "2023-06-01" }, null)[0].texto).toBe("Desde 1 jun 2023");
    expect(pastillas({ hasta: "2023-06-01" }, null)[0].texto).toBe("Hasta 1 jun 2023");
  });

  it("no hay pastillas sin filtros ni ninguna con estrellas", () => {
    expect(pastillas({}, null)).toEqual([]);
    const todas = pastillas({ tipo: "raw", favoritas: true }, null).map((p) => p.texto).join("");
    expect(todas).not.toMatch(/★|estrella/i);
  });

  it("quitar una pastilla deja el resto", () => {
    const f = { tipo: "fotos" as const, desde: "2023-06-01", hasta: "2023-08-31", favoritas: true };
    expect(quitar(f, "fechas")).toEqual({ tipo: "fotos", favoritas: true });
    expect(quitar(f, "tipo")).toEqual({ desde: "2023-06-01", hasta: "2023-08-31", favoritas: true });
  });
});
