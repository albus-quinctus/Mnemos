import { describe, expect, it } from "vitest";
import {
  type Copia,
  datosCopia,
  fechaCopia,
  megas,
  momentoCopia,
  numero,
  resumenCopias,
  ultimaCopia,
} from "./copias";

const hoy = new Date(2026, 10, 24, 12, 0);

function copia(extra: Partial<Copia> = {}): Copia {
  return {
    nombre: "mnemos-2026-11-24.db",
    tipo: "diaria",
    fecha: "2026-11-24",
    bytes: 9_800_000,
    esquema: 16,
    fotos: 1547,
    buena: true,
    ...extra,
  };
}

describe("formato de copias", () => {
  it("agrupa miles con espacio duro y usa coma decimal", () => {
    expect(numero(1547)).toBe("1 547");
    expect(numero(12)).toBe("12");
    expect(megas(9_800_000)).toBe("9,8 MB");
    expect(megas(142_000_000)).toBe("142 MB");
    expect(megas(20_000)).toBe("< 0,1 MB");
  });

  it("la fecha usa Hoy y Ayer, y la hora solo si la hay", () => {
    expect(fechaCopia("2026-11-24 10:02:11", hoy)).toBe("Hoy, 24 nov · 10:02");
    expect(fechaCopia("2026-11-23", hoy)).toBe("Ayer, 23 nov");
    expect(fechaCopia("2026-11-22 09:15:00", hoy)).toBe("22 nov · 09:15");
    expect(fechaCopia("2025-03-02", hoy)).toBe("2 mar 2025");
  });

  it("los textos de confirmación y de resumen", () => {
    expect(momentoCopia("2026-11-22 09:12:00", hoy)).toBe("22 nov a las 09:12");
    expect(momentoCopia("2026-11-22", hoy)).toBe("22 nov");
    expect(ultimaCopia("2026-11-24 10:02:00", hoy)).toBe("hoy a las 10:02");
    expect(ultimaCopia("2026-11-23", hoy)).toBe("ayer");
  });

  it("el resumen cuenta copias y tamaño", () => {
    expect(resumenCopias([], hoy)).toBe("Todavía no hay copias");
    const lista = [
      copia(),
      copia({ nombre: "b", fecha: "2026-11-23", bytes: 200_000 }),
    ];
    expect(resumenCopias(lista, hoy)).toBe("Última: hoy · 2 copias · 10 MB");
  });

  it("los datos de una copia", () => {
    expect(datosCopia(copia())).toBe("versión 16 · 9,8 MB · 1 547 fotos");
    expect(datosCopia(copia({ esquema: null, fotos: null }))).toBe(
      "versión desconocida · 9,8 MB",
    );
  });
});
