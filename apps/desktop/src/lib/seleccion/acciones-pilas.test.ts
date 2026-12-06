import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const llamadas: string[] = [];

vi.mock("../biblioteca", () => ({
  apilar: vi.fn(async (ids: number[]) => {
    llamadas.push(`apilar ${ids.join(",")}`);
    return "antes-apilar";
  }),
  desapilar: vi.fn(async (pilas: number[]) => {
    llamadas.push(`desapilar ${pilas.join(",")}`);
    return "antes-desapilar";
  }),
  deshacerPila: vi.fn(async (d: unknown) => {
    llamadas.push(`deshacer ${String(d)}`);
  }),
  archivar: vi.fn(async (ids: number[]) => ({ changed: [1, 2, 3, 4, 5, 6, 7], pilas: null, ids })),
  enviarAPapelera: vi.fn(async () => ({ changed: [1, 2, 3, 4, 5, 6, 7], pilas: null })),
  deshacerMovidas: vi.fn(),
  marcarFavoritos: vi.fn(),
  anadirAAlbum: vi.fn(),
  crearAlbum: vi.fn(),
  quitarDeAlbum: vi.fn(),
  restaurar: vi.fn(),
  seleccionarTodo: vi.fn(),
  seleccionarDia: vi.fn(),
  seleccionarRango: vi.fn(),
}));

import type { FotoCuadricula, InsigniaPila } from "../biblioteca";
import {
  alternarArchivo,
  apilarSeleccion,
  avisos,
  cerrarAviso,
  deshacer,
  desapilarSeleccion,
  enviarSeleccionAPapelera,
  fotosSeleccionadas,
  pilasSeleccionadas,
  pistaApilar,
  registrarFotos,
} from "./acciones.svelte";
import { alternar, cambiarAmbito, limpiarSeleccion, seleccion } from "./seleccion.svelte";

// 1: pila de 7 (id 10); 2: suelta; 3: pila de 3 (id 11); 4: suelta archivada.
const pilas: Record<number, InsigniaPila> = {
  1: { id: 10, photos: 7, kind: "rafaga" },
  3: { id: 11, photos: 3, kind: "raw_jpeg" },
};
const cargadas = (id: number) =>
  id <= 4
    ? ({ id, favorite: false, archived: id === 4, stack: pilas[id] ?? null } as FotoCuadricula)
    : undefined;
registrarFotos(cargadas);

const marcar = (...ids: number[]) => ids.forEach((id) => alternar({ id, date: 0 }));

describe("pilas en la selección", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    llamadas.length = 0;
    cambiarAmbito({ vista: "fotos" });
    limpiarSeleccion();
    cerrarAviso();
  });
  afterEach(() => vi.useRealTimers());

  it("cuenta las fotos de verdad tras las tarjetas", () => {
    marcar(1, 2, 3);
    expect(seleccion.ids.size).toBe(3);
    expect(fotosSeleccionadas()).toBe(11);
    expect(pilasSeleccionadas()).toEqual([10, 11]);
  });

  it("apilar pide dos tarjetas y no mezcla archivadas con las que no", () => {
    marcar(1);
    expect(pistaApilar()).toMatch(/dos o más/);
    marcar(2);
    expect(pistaApilar()).toBeNull();
    marcar(4);
    expect(pistaApilar()).toMatch(/archivadas/);
  });

  it("apilar manda los ids de las tarjetas y avisa con Deshacer", async () => {
    marcar(1, 2);
    await apilarSeleccion();
    expect(llamadas).toEqual(["apilar 1,2"]);
    expect(avisos.actual?.texto).toBe("8 fotos apiladas");
    expect(seleccion.ids.size).toBe(0);
    await deshacer();
    expect(llamadas).toContain("deshacer antes-apilar");
  });

  it("no apila con una sola tarjeta", async () => {
    marcar(1);
    await apilarSeleccion();
    expect(llamadas).toEqual([]);
  });

  it("desapilar manda los ids de las pilas, no de las fotos", async () => {
    marcar(1, 2, 3);
    await desapilarSeleccion();
    expect(llamadas).toEqual(["desapilar 10,11"]);
    expect(avisos.actual?.texto).toBe("2 pilas deshechas: 10 fotos sueltas");
    await deshacer();
    expect(llamadas).toContain("deshacer antes-desapilar");
  });

  it("archivar y tirar pilas dicen cuántas pilas y fotos son", async () => {
    marcar(1);
    await alternarArchivo();
    expect(avisos.actual?.texto).toBe("Pila de 7 fotos archivada");
    marcar(1, 3);
    await enviarSeleccionAPapelera();
    expect(avisos.actual?.texto).toBe("2 pilas (7 fotos) enviadas a la Papelera");
  });

  it("con pilas y fotos sueltas mezcladas habla de fotos", async () => {
    marcar(1, 2);
    await alternarArchivo();
    expect(avisos.actual?.texto).toBe("7 fotos archivadas");
  });
});
