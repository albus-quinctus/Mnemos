import { beforeEach, describe, expect, it, vi } from "vitest";

let pedidas: unknown[] = [];
let respuesta: { id: number; edit_version: null }[] = [];
let avisos: unknown[] = [];

vi.mock("../biblioteca", async (original) => ({
  ...(await original<typeof import("../biblioteca")>()),
  diapositivas: vi.fn(async (vista: unknown) => {
    pedidas.push({ vista });
    return respuesta;
  }),
  diapositivasBusqueda: vi.fn(async (consulta: unknown) => {
    pedidas.push({ busqueda: consulta });
    return respuesta;
  }),
}));

vi.mock("../seleccion/acciones.svelte", () => ({
  mostrarAviso: vi.fn((aviso: unknown) => avisos.push(aviso)),
}));

vi.mock("../ajustes/estado.svelte", () => ({ ajustes: { abierta: false } }));

import {
  abrirPase,
  cabeceraAtiendeF5,
  cerrarPase,
  empezarPase,
  esTeclaPase,
  indiceDeInicio,
  pase,
  SIN_FOTOS,
} from "./abrir.svelte";

const lista = (...ids: number[]) => ids.map((id) => ({ id, edit_version: null }));
const tecla = (key: string, mods: Partial<KeyboardEvent> = {}) =>
  ({
    key,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    shiftKey: false,
    defaultPrevented: false,
    target: null,
    ...mods,
  }) as KeyboardEvent;

beforeEach(() => {
  pedidas = [];
  avisos = [];
  respuesta = lista(1, 2, 3);
  pase.abierto = null;
  pase.visores = 0;
});

describe("esTeclaPase", () => {
  it("F5 sola", () => {
    expect(esTeclaPase(tecla("F5"))).toBe(true);
    expect(esTeclaPase(tecla("F5", { ctrlKey: true }))).toBe(false);
    expect(esTeclaPase(tecla("F5", { shiftKey: true }))).toBe(false);
    expect(esTeclaPase(tecla("F6"))).toBe(false);
  });
});

describe("indiceDeInicio", () => {
  it("empieza en la foto abierta", () => {
    expect(indiceDeInicio(lista(10, 11, 12), [10, 11, 12], 1)).toBe(1);
  });

  it("si la abierta es un vídeo, en la siguiente foto", () => {
    // 20 es un vídeo: no está en la lista del pase.
    expect(indiceDeInicio(lista(10, 11, 12), [10, 20, 11, 12], 1)).toBe(1);
    expect(indiceDeInicio(lista(10, 11), [10, 11, 20], 2)).toBe(0);
  });
});

describe("abrir y cerrar", () => {
  it("con fotos abre el pase por la primera de la vista", async () => {
    expect(await empezarPase({ vista: { album: 4 } })).toBe(true);
    expect(pedidas).toEqual([{ vista: { album: 4 } }]);
    expect(pase.abierto?.lista.map((d) => d.id)).toEqual([1, 2, 3]);
    expect(pase.abierto?.desde).toBeUndefined();
  });

  it("de una búsqueda usa diapositivasBusqueda", async () => {
    await empezarPase({ busqueda: { texto: "playa", filtros: { favoritas: true } } });
    expect(pedidas).toEqual([{ busqueda: { texto: "playa", filtros: { favoritas: true } } }]);
  });

  it("sin fotos avisa y no abre nada", async () => {
    respuesta = [];
    expect(await empezarPase({ vista: { etiqueta: 2 } })).toBe(false);
    expect(pase.abierto).toBeNull();
    expect(avisos).toEqual([{ texto: SIN_FOTOS }]);
  });

  it("al cerrar avisa de la última foto vista", () => {
    const alSalir = vi.fn();
    abrirPase(lista(5, 6), 1, alSalir);
    expect(abrirPase(lista(7))).toBe(false); // ya hay uno abierto
    cerrarPase(6);
    expect(pase.abierto).toBeNull();
    expect(alSalir).toHaveBeenCalledWith(6);
  });
});

describe("cabeceraAtiendeF5", () => {
  it("F5 vale si no hay nada encima", () => {
    expect(cabeceraAtiendeF5(tecla("F5"), false)).toBe(true);
  });

  it("no con un visor o un pase abiertos, ni tapada", () => {
    expect(cabeceraAtiendeF5(tecla("F5"), true)).toBe(false);
    pase.visores = 1;
    expect(cabeceraAtiendeF5(tecla("F5"), false)).toBe(false);
    pase.visores = 0;
    abrirPase(lista(1));
    expect(cabeceraAtiendeF5(tecla("F5"), false)).toBe(false);
  });

  it("no si otra tecla o ya atendida", () => {
    expect(cabeceraAtiendeF5(tecla("Enter"), false)).toBe(false);
    expect(cabeceraAtiendeF5(tecla("F5", { defaultPrevented: true }), false)).toBe(false);
  });
});
