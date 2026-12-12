import { beforeEach, describe, expect, it, vi } from "vitest";

// Núcleo simulado: olvida las que no están en `enDisco`, como el de verdad.
const enDisco = new Set<number>();
vi.mock("../biblioteca", () => ({
  olvidarDesaparecidas: vi.fn(async (ids: number[]) => ({
    forgotten: ids.filter((id) => !enDisco.has(id)),
    kept: ids
      .filter((id) => enDisco.has(id))
      .map((id) => ({ id, rel_path: `Originales/${id}.jpg`, reason: "el archivo está en el disco" })),
  })),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import type { FotoCuadricula } from "../biblioteca";
import { olvidarDesaparecidas } from "../biblioteca";
import { cambios } from "../cambios.svelte";
import { aceptarConfirmacion, cancelarConfirmacion, confirmacion } from "../papelera/papelera.svelte";
import { avisos, registrarFotos } from "../seleccion/acciones.svelte";
import { cambiarAmbito, limpiarSeleccion, seleccion } from "../seleccion/seleccion.svelte";
import { avisoOlvidadas, confirmacionOlvidar, idsOlvidables } from "./olvidar";
import { olvidables, pedirOlvidar } from "./olvidar.svelte";

type Problema = FotoCuadricula["verify_problem"];
const problemas = new Map<number, Problema>([
  [1, "falta"],
  [2, "danada"],
  [3, "falta"],
]);
const conocida = (id: number) =>
  problemas.has(id) ? { verify_problem: problemas.get(id)! } : undefined;

describe("qué se puede olvidar", () => {
  it("solo las que faltan según lo cargado", () => {
    expect(idsOlvidables([1, 2, 3, 4], conocida, false)).toEqual([1, 3]);
  });

  it("en el filtro «Faltan» cuentan también las que no están cargadas", () => {
    expect(idsOlvidables([1, 2, 4], conocida, true)).toEqual([1, 4]);
  });
});

describe("textos", () => {
  it("el diálogo dice cuántas y que no se borra ningún archivo", () => {
    expect(confirmacionOlvidar(1).titulo).toBe("¿Olvidar 1 foto que no está en el disco?");
    expect(confirmacionOlvidar(3)).toEqual({
      titulo: "¿Olvidar 3 fotos que no están en el disco?",
      texto: "Se quitan de la biblioteca con sus álbumes y etiquetas. No se borra ningún archivo.",
      boton: "Olvidar",
    });
  });

  it("el aviso cuenta las olvidadas y explica las que no", () => {
    expect(avisoOlvidadas({ forgotten: [1, 3], kept: [] })).toEqual({
      texto: "2 fotos olvidadas",
      error: false,
    });
    expect(
      avisoOlvidadas({
        forgotten: [1],
        kept: [{ id: 3, rel_path: "Originales/c.jpg", reason: "el archivo está en el disco" }],
      }),
    ).toEqual({
      texto: "1 foto olvidada. 1 foto no se ha olvidado: el archivo está en el disco",
      error: true,
    });
  });
});

describe("«Olvidar» en «Con problemas»", () => {
  const fotos = new Map<number, FotoCuadricula>();
  registrarFotos((id) => fotos.get(id));
  const foto = (id: number, verify_problem: Problema) =>
    ({ id, verify_problem }) as unknown as FotoCuadricula;

  beforeEach(() => {
    vi.clearAllMocks();
    enDisco.clear();
    confirmacion.actual = null;
    fotos.clear();
    for (const [id, p] of problemas) fotos.set(id, foto(id, p));
    cambiarAmbito({ vista: { coleccion: "con_problemas" } });
    limpiarSeleccion();
    for (const id of [1, 2, 3]) seleccion.ids.add(id);
  });

  it("en el filtro «Faltan» cuentan también las no cargadas; en «Dañadas», ninguna", () => {
    cambiarAmbito({ vista: { coleccion: "faltan" } });
    for (const id of [1, 3, 7]) seleccion.ids.add(id);
    expect(olvidables()).toEqual([1, 3, 7]);
    cambiarAmbito({ vista: { coleccion: "danadas" } });
    for (const id of [2, 7]) seleccion.ids.add(id);
    expect(olvidables()).toEqual([]);
  });

  it("fuera de «Con problemas» no se ofrece", () => {
    cambiarAmbito({ vista: "fotos" });
    seleccion.ids.add(1);
    expect(olvidables()).toEqual([]);
    pedirOlvidar();
    expect(confirmacion.actual).toBeNull();
  });

  it("pide confirmación y cancelar no olvida nada", () => {
    pedirOlvidar();
    expect(confirmacion.actual?.titulo).toBe("¿Olvidar 2 fotos que no están en el disco?");
    cancelarConfirmacion();
    expect(olvidarDesaparecidas).not.toHaveBeenCalled();
    expect(seleccion.ids.size).toBe(3);
  });

  it("al aceptar olvida solo las que faltan, recarga y avisa", async () => {
    const antes = cambios.version;
    pedirOlvidar();
    await aceptarConfirmacion();
    expect(olvidarDesaparecidas).toHaveBeenCalledWith([1, 3]);
    expect(seleccion.ids.size).toBe(0);
    expect(cambios.version).toBe(antes + 1);
    expect(avisos.actual?.texto).toBe("2 fotos olvidadas");
  });

  it("si el archivo ha vuelto, el núcleo no la olvida y el aviso lo dice", async () => {
    enDisco.add(3);
    pedirOlvidar();
    await aceptarConfirmacion();
    expect(avisos.actual).toMatchObject({
      texto: "1 foto olvidada. 1 foto no se ha olvidado: el archivo está en el disco",
      error: true,
    });
  });
});
