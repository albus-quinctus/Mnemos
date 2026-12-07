import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []) }));

import { invoke } from "@tauri-apps/api/core";
import {
  ajustesDiapositivas,
  arbolCarpetas,
  diapositivas,
  diapositivasBusqueda,
  guardarDiapositivas,
} from "./biblioteca";

const llamada = vi.mocked(invoke);

beforeEach(() => llamada.mockClear());

describe("comandos de la spec 028", () => {
  it("pide el árbol de carpetas por tipo", async () => {
    await arbolCarpetas("origen");
    expect(llamada).toHaveBeenCalledWith("arbol_carpetas", { tipo: "origen" });
  });

  it("pide el pase de una vista o de una búsqueda", async () => {
    await diapositivas({ carpeta: 4 });
    expect(llamada).toHaveBeenCalledWith("diapositivas", {
      vista: { carpeta: 4 },
    });
    await diapositivasBusqueda("playa");
    expect(llamada).toHaveBeenCalledWith("diapositivas_busqueda", {
      consulta: "playa",
    });
    await diapositivasBusqueda({ texto: "", filtros: { tipo: "fotos" } });
    expect(llamada).toHaveBeenLastCalledWith("diapositivas_busqueda", {
      consulta: { texto: "", filtros: { tipo: "fotos" } },
    });
  });

  it("lee y guarda los ajustes del pase", async () => {
    await ajustesDiapositivas();
    expect(llamada).toHaveBeenCalledWith("ajustes_diapositivas");
    await guardarDiapositivas(10, true);
    expect(llamada).toHaveBeenCalledWith("guardar_diapositivas", {
      segundos: 10,
      aleatorio: true,
    });
  });
});
