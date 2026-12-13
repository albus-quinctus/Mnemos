import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { anotarTiempo, olvidarRegistro, pantallaPintada, registroActivo } from "./tiempos";

const llamada = vi.mocked(invoke);

function conRegistro(activo: boolean) {
  llamada.mockImplementation(async (comando) =>
    comando === "registro_tiempos" ? activo : undefined,
  );
}

const comandos = () => llamada.mock.calls.map(([comando]) => comando);

beforeEach(() => {
  llamada.mockReset();
  olvidarRegistro();
});

describe("registro de tiempos (spec 030)", () => {
  it("sin la variable no llama a anotar_tiempo y pregunta una sola vez", async () => {
    conRegistro(false);
    await anotarTiempo({ tipo: "cuadricula", miniaturas: 24 });
    await anotarTiempo({ tipo: "visor", id: 7, ms: 850 });
    expect(comandos()).toEqual(["registro_tiempos"]);
  });

  it("con la variable manda cada marca al núcleo", async () => {
    conRegistro(true);
    await anotarTiempo({ tipo: "cuadricula", miniaturas: 24 });
    await anotarTiempo({ tipo: "visor", id: 7, ms: 850 });
    expect(comandos()).toEqual(["registro_tiempos", "anotar_tiempo", "anotar_tiempo"]);
    expect(llamada).toHaveBeenLastCalledWith("anotar_tiempo", {
      marca: { tipo: "visor", id: 7, ms: 850 },
    });
  });

  it("si el núcleo no responde, se da por apagado y no falla", async () => {
    llamada.mockRejectedValue(new Error("sin núcleo"));
    expect(await registroActivo()).toBe(false);
    await expect(anotarTiempo({ tipo: "visor", id: 1, ms: 1 })).resolves.toBeUndefined();
    expect(comandos()).toEqual(["registro_tiempos"]);
  });

  it("la pantalla está pintada cuando todas sus celdas lo están", () => {
    const listas = new Set([1, 2]);
    const pintada = (id: number) => listas.has(id);
    expect(pantallaPintada([], pintada)).toBe(false);
    expect(pantallaPintada([1, 3], pintada)).toBe(false);
    expect(pantallaPintada([1, 2], pintada)).toBe(true);
  });
});
