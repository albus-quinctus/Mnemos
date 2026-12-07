import { beforeEach, describe, expect, it, vi } from "vitest";

// Núcleo simulado: `recuentoPila` cuenta lo que tocaría el borrado con
// alcance «pila» (aquí, cada id arrastra una foto más de su pila).
vi.mock("../biblioteca", () => ({
  eliminarParaSiempre: vi.fn(async () => {}),
  recuentoPila: vi.fn(async (ids: number[]) => ids.length * 2),
  vaciadoAutomatico: vi.fn(),
  vaciarPapelera: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { eliminarParaSiempre, recuentoPila } from "../biblioteca";
import { cambiarAmbito } from "../seleccion/seleccion.svelte";
import {
  aceptarConfirmacion,
  borrado,
  confirmacion,
  pedirEliminar,
} from "./papelera.svelte";

describe("pedirEliminar", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    confirmacion.actual = null;
    borrado.enCurso = false;
    cambiarAmbito({ vista: "papelera" });
  });

  it("cuenta las fotos de las pilas enteras y borra con alcance por defecto", async () => {
    await pedirEliminar([1, 2]);
    expect(recuentoPila).toHaveBeenCalledWith([1, 2]);
    expect(confirmacion.actual?.titulo).toBe("¿Eliminar 4 fotos para siempre?");
    await aceptarConfirmacion();
    expect(eliminarParaSiempre).toHaveBeenCalledWith([1, 2], undefined);
  });

  it("dentro de la vista de una pila cuenta solo las elegidas y borra por foto", async () => {
    cambiarAmbito({ vista: { pila: 9 } });
    await pedirEliminar([1, 2]);
    expect(recuentoPila).not.toHaveBeenCalled();
    expect(confirmacion.actual?.titulo).toBe("¿Eliminar 2 fotos para siempre?");
    await aceptarConfirmacion();
    expect(eliminarParaSiempre).toHaveBeenCalledWith([1, 2], "foto");
  });

  it("no pide confirmación sin fotos", async () => {
    await pedirEliminar([]);
    expect(confirmacion.actual).toBeNull();
  });
});
