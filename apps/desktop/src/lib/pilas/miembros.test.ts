import { beforeEach, describe, expect, it, vi } from "vitest";

const paginas: { photos: { id: number }[]; next: { date: number; leidas: number } | null }[] = [];
const pedidas: unknown[] = [];

vi.mock("../biblioteca", () => ({
  vistaFotos: vi.fn(async (vista: unknown, despues: unknown) => {
    pedidas.push([vista, despues]);
    return paginas[pedidas.length - 1];
  }),
}));

import type { FotoCuadricula } from "../biblioteca";
import { cargarMiembros, vecinoEnPila } from "./miembros";
import { alternarTiraPila, tiraPila } from "./tira.svelte";

const f = (id: number) => ({ id }) as FotoCuadricula;

describe("miembros de una pila", () => {
  beforeEach(() => {
    paginas.length = 0;
    pedidas.length = 0;
  });

  it("junta las páginas de la vista de la pila hasta que no quedan", async () => {
    paginas.push(
      { photos: [{ id: 1 }, { id: 2 }], next: { date: 5, leidas: 2 } },
      { photos: [{ id: 3 }], next: null },
    );
    const fotos = await cargarMiembros(9);
    expect(fotos.map((x) => x.id)).toEqual([1, 2, 3]);
    expect(pedidas).toEqual([
      [{ pila: 9 }, null],
      [{ pila: 9 }, { date: 5, leidas: 2 }],
    ]);
  });

  it("Mayús + flechas recorren la tira sin salirse de los extremos", () => {
    const m = [f(1), f(2), f(3)];
    expect(vecinoEnPila(m, 1, 1)?.id).toBe(2);
    expect(vecinoEnPila(m, 3, 1)?.id).toBe(3);
    expect(vecinoEnPila(m, 1, -1)?.id).toBe(1);
    expect(vecinoEnPila(m, 2, -1)?.id).toBe(1);
    expect(vecinoEnPila(m, undefined, 1)?.id).toBe(1);
    expect(vecinoEnPila([], 1, 1)).toBeUndefined();
  });

  it("la tira se muestra al empezar y la tecla S la oculta y la vuelve a mostrar", () => {
    expect(tiraPila.visible).toBe(true);
    alternarTiraPila();
    expect(tiraPila.visible).toBe(false);
    alternarTiraPila();
    expect(tiraPila.visible).toBe(true);
  });
});
