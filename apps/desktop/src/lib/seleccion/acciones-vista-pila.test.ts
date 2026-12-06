import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const llamadas: unknown[][] = [];

vi.mock("../biblioteca", () => ({
  marcarFavoritos: vi.fn(async (ids: number[], favorito: boolean, alcance?: string) => {
    llamadas.push(["favoritos", ids, favorito, alcance]);
    return ids;
  }),
  archivar: vi.fn(async (ids: number[], archivada: boolean, alcance?: string) => {
    llamadas.push(["archivar", ids, archivada, alcance]);
    return { changed: ids, pilas: null, movimiento: "archivar" };
  }),
  enviarAPapelera: vi.fn(async (ids: number[], alcance?: string) => {
    llamadas.push(["papelera", ids, alcance]);
    return { changed: ids, pilas: null, movimiento: "papelera" };
  }),
  anadirAAlbum: vi.fn(async (album: number, ids: number[], alcance?: string) => {
    llamadas.push(["album", album, ids, alcance]);
    return ids;
  }),
  usarComoPortada: vi.fn(async (foto: number) => {
    llamadas.push(["portada", foto]);
    return "antes-portada";
  }),
  deshacerPila: vi.fn(async (d: unknown) => {
    llamadas.push(["deshacer-pila", d]);
  }),
  deshacerMovidas: vi.fn(),
  quitarDeAlbum: vi.fn(),
  crearAlbum: vi.fn(),
  restaurar: vi.fn(),
  apilar: vi.fn(),
  desapilar: vi.fn(),
  seleccionarTodo: vi.fn(),
  seleccionarDia: vi.fn(),
  seleccionarRango: vi.fn(),
}));

import type { FotoCuadricula } from "../biblioteca";
import { alcanceDeLaSeleccion, pilaDeLaSeleccion } from "../pilas/alcance";
import { usarFotoComoPortada, usarSeleccionComoPortada } from "../pilas/acciones.svelte";
import {
  alternarArchivo,
  alternarFavoritos,
  anadirSeleccionAAlbum,
  avisos,
  cerrarAviso,
  deshacer,
  enviarSeleccionAPapelera,
  registrarFotos,
} from "./acciones.svelte";
import { alternar, cambiarAmbito, limpiarSeleccion } from "./seleccion.svelte";

registrarFotos((id) => ({ id, favorite: false, archived: false, stack: null }) as FotoCuadricula);
const marcar = (...ids: number[]) => ids.forEach((id) => alternar({ id, date: 0 }));

describe("acciones en la vista de una pila", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    llamadas.length = 0;
    cambiarAmbito({ vista: { pila: 10 } });
    limpiarSeleccion();
    cerrarAviso();
  });
  afterEach(() => vi.useRealTimers());

  it("dentro de la pila el alcance es la foto; fuera, el de la pila", () => {
    expect(pilaDeLaSeleccion()).toBe(10);
    expect(alcanceDeLaSeleccion()).toBe("foto");
    cambiarAmbito({ vista: "fotos" });
    expect(pilaDeLaSeleccion()).toBeNull();
    expect(alcanceDeLaSeleccion()).toBeUndefined();
    cambiarAmbito({ busqueda: "playa" });
    expect(alcanceDeLaSeleccion()).toBeUndefined();
  });

  it("favoritos, archivo, Papelera y álbum van con alcance foto", async () => {
    marcar(4);
    await alternarFavoritos();
    marcar(4);
    await alternarArchivo();
    marcar(4);
    await enviarSeleccionAPapelera();
    marcar(4);
    await anadirSeleccionAAlbum(2, "Viaje");
    expect(llamadas).toEqual([
      ["favoritos", [4], true, "foto"],
      ["archivar", [4], true, "foto"],
      ["papelera", [4], "foto"],
      ["album", 2, [4], "foto"],
    ]);
  });

  it("fuera de la pila las acciones usan el alcance por defecto", async () => {
    cambiarAmbito({ vista: "fotos" });
    marcar(4);
    await alternarArchivo();
    expect(llamadas).toEqual([["archivar", [4], true, undefined]]);
  });

  it("deshacer favoritos no amplía a las pilas de las fotos que cambiaron", async () => {
    cambiarAmbito({ vista: "fotos" });
    marcar(4);
    await alternarFavoritos();
    await deshacer();
    expect(llamadas).toEqual([
      ["favoritos", [4], true, undefined],
      ["favoritos", [4], false, "foto"],
    ]);
  });

  it("usar como portada pide la foto elegida y avisa con Deshacer", async () => {
    marcar(5);
    await usarSeleccionComoPortada();
    expect(llamadas).toEqual([["portada", 5]]);
    expect(avisos.actual?.texto).toBe("Portada cambiada");
    await deshacer();
    expect(llamadas).toContainEqual(["deshacer-pila", "antes-portada"]);
  });

  it("con dos fotos elegidas no cambia la portada", async () => {
    marcar(5, 6);
    await usarSeleccionComoPortada();
    expect(llamadas).toEqual([]);
  });

  it("desde el visor, la foto que se ve pasa a ser la portada", async () => {
    expect(await usarFotoComoPortada(7)).toBe(true);
    expect(llamadas).toEqual([["portada", 7]]);
    expect(avisos.actual?.texto).toBe("Portada cambiada");
  });
});
