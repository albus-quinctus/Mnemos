import { describe, expect, it } from "vitest";
import { numero } from "./copias";
import {
  diaCorto,
  gigas,
  hayProblemas,
  momento,
  porcentaje,
  textoAvance,
  textoLeido,
  textoProblemas,
  textoReubicadas,
  textoRestante,
} from "./comprobar";

const hoy = new Date(2026, 10, 24, 12, 0);

describe("textos de la comprobación", () => {
  it("resume los problemas como en el diseño", () => {
    expect(textoProblemas({ danadas: 3, faltan: 1, sobran: ["a", "b"] })).toBe(
      "3 dañadas · 1 falta · 2 sobran",
    );
    expect(textoProblemas({ danadas: 1, faltan: 2, sobran: ["a"] })).toBe(
      "1 dañada · 2 faltan · 1 sobra",
    );
    expect(textoProblemas({ danadas: 0, faltan: 0, sobran: [] })).toBeNull();
  });

  it("solo las dañadas y las que faltan se ven en la cuadrícula", () => {
    expect(hayProblemas({ danadas: 0, faltan: 1 })).toBe(true);
    expect(hayProblemas({ danadas: 0, faltan: 0 })).toBe(false);
  });

  it("avance, tiempo restante y bytes", () => {
    const e = {
      comprobadas: 612,
      total: 1547,
      bytes_leidos: 8_400_000_000,
      bytes_total: 21_300_000_000,
    };
    expect(textoAvance(e)).toBe("Comprobando 612 de 1 547");
    expect(textoLeido(e)).toBe("8,4 GB leídos de 21,3 GB");
    expect(porcentaje(e)).toBe(40);
    expect(porcentaje({ comprobadas: 0, total: 0 })).toBe(0);
    expect(textoRestante(null)).toBeNull();
    expect(textoRestante(20)).toBe("Quedan menos de un minuto");
    expect(textoRestante(360)).toBe("Quedan unos 6 min");
    expect(textoRestante(3600)).toBe("Quedan unas 1 h");
    expect(textoRestante(5400)).toBe("Quedan unas 1 h 30 min");
    expect(gigas(500_000_000)).toBe("500 MB");
  });

  it("fecha y hora de una vuelta", () => {
    const t = new Date(2026, 10, 24, 17, 15).getTime() / 1000;
    expect(momento(t, hoy)).toBe("24 nov a las 17:15");
    expect(diaCorto(t, hoy)).toBe("24 nov");
  });
});

describe("fotos reubicadas (decisión 012)", () => {
  it("dice cuántas, en singular o plural, y nada si no hay", () => {
    expect(textoReubicadas(0)).toBeNull();
    expect(textoReubicadas(1)).toBe("1 foto reubicada: estaba en otra carpeta de Originales/");
    expect(textoReubicadas(1200)).toBe(
      `${numero(1200)} fotos reubicadas: estaban en otra carpeta de Originales/`,
    );
  });
});
