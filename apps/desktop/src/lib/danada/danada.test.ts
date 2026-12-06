import { describe, expect, it } from "vitest";
import type { Copia } from "../ajustes/copias";
import { esBaseDanada, propuesta } from "./danada";

const copia = (nombre: string, buena: boolean): Copia => ({
  nombre,
  tipo: "diaria",
  fecha: "2026-11-24",
  bytes: 1,
  esquema: 16,
  fotos: 1,
  buena,
});

describe("pantalla de base dañada", () => {
  it("propone la copia más reciente que pasa la comprobación", () => {
    const lista = [copia("a", false), copia("b", true), copia("c", true)];
    expect(propuesta(lista)?.nombre).toBe("b");
  });

  it("sin copias buenas no propone nada", () => {
    expect(propuesta([copia("a", false)])).toBeNull();
    expect(propuesta([])).toBeNull();
  });

  it("reconoce la marca del núcleo y no otros errores", () => {
    expect(esBaseDanada("base_danada")).toBe(true);
    expect(esBaseDanada(new Error("base_danada"))).toBe(false);
    expect(esBaseDanada("No se puede escribir en /x")).toBe(false);
  });
});
