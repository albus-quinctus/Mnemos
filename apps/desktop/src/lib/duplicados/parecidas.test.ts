import { describe, expect, it } from "vitest";
import {
  avisosFoto,
  medidas,
  miles,
  porcentaje,
  tamanoFoto,
  textoMiniaturas,
  textoProgreso,
  textoResumenParecidas,
} from "./parecidas";

describe("textos de Parecidas", () => {
  it("agrupa miles también con cuatro cifras", () => {
    expect(miles(999)).toBe("999");
    expect(miles(1234)).toBe("1 234");
    expect(miles(10000)).toBe("10 000");
  });

  it("da medidas y tamaño", () => {
    expect(medidas({ width: 4032, height: 3024 })).toBe("4032 × 3024");
    expect(medidas({ width: null, height: null })).toBe("");
    expect(tamanoFoto({ size_bytes: 3_200_000 })).toBe("3,2 MB");
  });

  it("resume grupos y fotos", () => {
    expect(textoResumenParecidas({ groups: 12, photos: 31 })).toBe("12 grupos con 31 fotos parecidas");
    expect(textoResumenParecidas({ groups: 1, photos: 1 })).toBe("1 grupo con 1 foto parecida");
  });

  it("cuenta el progreso", () => {
    expect(textoProgreso({ hechas: 1234, total: 10000 })).toBe(
      "Preparando la comparación: 1 234 de 10 000",
    );
    expect(porcentaje({ hechas: 1234, total: 10000 })).toBe(12);
    expect(porcentaje({ hechas: 0, total: 0 })).toBe(0);
    expect(porcentaje({ hechas: 12, total: 10 })).toBe(100);
  });

  it("avisa de las miniaturas que faltan", () => {
    expect(textoMiniaturas(200)).toBe("Faltan 200 miniaturas; se compararán cuando estén");
    expect(textoMiniaturas(1)).toBe("Falta 1 miniatura; se comparará cuando esté");
  });

  it("lista los avisos de una foto en orden", () => {
    expect(avisosFoto({ favorite: false, archived: false, in_stack: false, exists: true })).toEqual([]);
    expect(avisosFoto({ favorite: true, archived: true, in_stack: true, exists: false })).toEqual([
      "Favorita",
      "Archivada",
      "En una pila",
      "Desaparecida",
    ]);
  });
});
