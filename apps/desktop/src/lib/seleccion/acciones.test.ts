import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Núcleo simulado con el estado de 6 fotos: devuelve los ids que cambian.
// `archivedAt` es la fecha de archivo; `HOY`, la que pone archivar.
const estado = new Map<
  number,
  { favorite: boolean; archived: boolean; archivedAt?: number | null; trashed?: boolean }
>();
let fallar = false;
const HOY = 9_999;

vi.mock("../biblioteca", () => ({
  marcarFavoritos: vi.fn(async (ids: number[], favorito: boolean) => {
    if (fallar) throw new Error("disco desconectado");
    const cambian = ids.filter((id) => estado.get(id)!.favorite !== favorito);
    for (const id of cambian) estado.get(id)!.favorite = favorito;
    return cambian;
  }),
  archivar: vi.fn(async (ids: number[], archivar: boolean) => {
    if (fallar) throw new Error("disco desconectado");
    const cambian = ids.filter((id) => estado.get(id)!.archived !== archivar);
    // Como el núcleo: al desarchivar apunta la fecha que se pierde.
    const fechas = archivar ? [] : cambian.map((id) => [id, estado.get(id)!.archivedAt]);
    for (const id of cambian) {
      estado.get(id)!.archived = archivar;
      estado.get(id)!.archivedAt = archivar ? HOY : null;
    }
    return {
      changed: cambian,
      pilas: null,
      movimiento: archivar ? "archivar" : "desarchivar",
      fechas,
    };
  }),
  enviarAPapelera: vi.fn(async (ids: number[]) => {
    if (fallar) throw new Error("disco desconectado");
    const cambian = ids.filter((id) => !estado.get(id)!.trashed);
    for (const id of cambian) estado.get(id)!.trashed = true;
    return { changed: cambian, pilas: null, movimiento: "papelera" };
  }),
  restaurar: vi.fn(async (ids: number[]) => {
    const cambian = ids.filter((id) => estado.get(id)!.trashed);
    for (const id of cambian) estado.get(id)!.trashed = false;
    return { changed: cambian, pilas: null, movimiento: "restaurar" };
  }),
  // Aplica el movimiento contrario a las fotos que cambiaron y, como el
  // núcleo, devuelve las fechas de `fechas`.
  deshacerMovidas: vi.fn(
    async (m: { changed: number[]; movimiento: string; fechas?: [number, number][] }) => {
      const fechas = new Map(m.fechas ?? []);
      for (const id of m.changed) {
        const e = estado.get(id)!;
        if (m.movimiento === "archivar") {
          e.archived = false;
          e.archivedAt = null;
        }
        if (m.movimiento === "desarchivar") {
          e.archived = true;
          e.archivedAt = fechas.get(id) ?? HOY;
        }
        if (m.movimiento === "papelera") e.trashed = false;
        if (m.movimiento === "restaurar") e.trashed = true;
      }
    },
  ),
  seleccionarTodo: vi.fn(),
  seleccionarDia: vi.fn(),
  seleccionarRango: vi.fn(),
}));

import { deshacerMovidas, type FotoCuadricula } from "../biblioteca";
import { cambios } from "../cambios.svelte";
import {
  archivarFoto,
  marcarFavorita,
  alternarArchivo,
  alternarFavoritos,
  avisos,
  cerrarAviso,
  deshacer,
  enPapelera,
  enviarFotoAPapelera,
  enviarSeleccionAPapelera,
  esTeclaPapelera,
  registrarFotos,
  todasFavoritas,
  tocaDesarchivar,
} from "./acciones.svelte";
import { alternar, cambiarAmbito, limpiarSeleccion, seleccion } from "./seleccion.svelte";

const marcar = (...ids: number[]) => ids.forEach((id) => alternar({ id, date: 0 }));
const favoritas = () => [...estado].filter(([, e]) => e.favorite).map(([id]) => id);
const archivadas = () => [...estado].filter(([, e]) => e.archived).map(([id]) => id);
const enLaPapelera = () => [...estado].filter(([, e]) => e.trashed).map(([id]) => id);

// La cuadrícula solo tiene cargadas las fotos 1 a 4.
const cargadas = (id: number) =>
  id <= 4
    ? ({ id, favorite: estado.get(id)!.favorite, archived: estado.get(id)!.archived } as FotoCuadricula)
    : undefined;
const quitarFuente = registrarFotos(cargadas);

describe("acciones de la selección", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    fallar = false;
    for (let id = 1; id <= 6; id++) estado.set(id, { favorite: false, archived: false });
    cambiarAmbito({ vista: "fotos" });
    limpiarSeleccion();
    cerrarAviso();
  });
  afterEach(() => vi.useRealTimers());

  it("la estrella marca todas aunque alguna ya fuera favorita", async () => {
    estado.get(1)!.favorite = true;
    marcar(1, 2, 3);
    expect(todasFavoritas()).toBe(false);
    await alternarFavoritos();
    expect(favoritas()).toEqual([1, 2, 3]);
    expect(avisos.actual?.texto).toBe("2 fotos añadidas a Favoritos");
    expect(seleccion.ids.size).toBe(0);
  });

  it("si todas eran favoritas, la estrella las quita", async () => {
    estado.get(1)!.favorite = estado.get(2)!.favorite = true;
    marcar(1, 2);
    expect(todasFavoritas()).toBe(true);
    await alternarFavoritos();
    expect(favoritas()).toEqual([]);
    expect(avisos.actual?.texto).toBe("2 fotos quitadas de Favoritos");
  });

  it("con fotos sin cargar que ya eran favoritas, también las quita", async () => {
    estado.get(5)!.favorite = estado.get(6)!.favorite = true;
    marcar(5, 6);
    await alternarFavoritos();
    expect(favoritas()).toEqual([]);
  });

  it("deshacer devuelve solo las que cambiaron a su estado anterior", async () => {
    estado.get(1)!.favorite = true;
    marcar(1, 2, 3);
    await alternarFavoritos();
    await deshacer();
    expect(favoritas()).toEqual([1]);
    expect(avisos.actual).toBeNull();
  });

  it("archivar y deshacer; en Archivo, desarchivar", async () => {
    marcar(2, 4);
    await alternarArchivo();
    expect(archivadas()).toEqual([2, 4]);
    expect(avisos.actual?.texto).toBe("2 fotos archivadas");
    await deshacer();
    expect(archivadas()).toEqual([]);

    estado.get(3)!.archived = true;
    cambiarAmbito({ vista: "archivo" });
    marcar(3);
    await alternarArchivo();
    expect(archivadas()).toEqual([]);
    expect(avisos.actual?.texto).toBe("1 foto desarchivada");
  });

  it("fuera de Archivo, si todas ya estaban archivadas, las desarchiva", async () => {
    estado.get(1)!.archived = estado.get(2)!.archived = true;
    cambiarAmbito({ busqueda: "playa" });
    marcar(1, 2);
    expect(tocaDesarchivar()).toBe(true);
    await alternarArchivo();
    expect(archivadas()).toEqual([]);
    expect(avisos.actual?.texto).toBe("2 fotos desarchivadas");
  });

  it("con alguna sin archivar, archiva las que faltan", async () => {
    estado.get(1)!.archived = true;
    cambiarAmbito({ busqueda: "playa" });
    marcar(1, 2);
    expect(tocaDesarchivar()).toBe(false);
    await alternarArchivo();
    expect(archivadas()).toEqual([1, 2]);
    expect(avisos.actual?.texto).toBe("1 foto archivada");
  });

  it("con fotos sin cargar que ya estaban archivadas, también las desarchiva", async () => {
    estado.get(5)!.archived = estado.get(6)!.archived = true;
    cambiarAmbito({ busqueda: "playa" });
    marcar(5, 6);
    await alternarArchivo();
    expect(archivadas()).toEqual([]);
    expect(avisos.actual?.texto).toBe("2 fotos desarchivadas");
  });

  it("deshacer «Desarchivar» pasa al núcleo la fecha de archivo que tenía", async () => {
    estado.set(3, { favorite: false, archived: true, archivedAt: 100 });
    cambiarAmbito({ vista: "archivo" });
    marcar(3);
    await alternarArchivo();
    expect(estado.get(3)!.archivedAt).toBeNull();
    await deshacer();
    expect(vi.mocked(deshacerMovidas)).toHaveBeenLastCalledWith(
      expect.objectContaining({ movimiento: "desarchivar", fechas: [[3, 100]] }),
    );
    expect(archivadas()).toEqual([3]);
    expect(estado.get(3)!.archivedAt).toBe(100);
  });

  it("deshacer «Archivar» deja la foto sin fecha de archivo", async () => {
    marcar(2);
    await alternarArchivo();
    expect(estado.get(2)!.archivedAt).toBe(HOY);
    await deshacer();
    expect(archivadas()).toEqual([]);
    expect(estado.get(2)!.archivedAt).toBeNull();
  });

  it("las cuadrículas recargan tras cada acción y tras deshacer", async () => {
    const antes = cambios.version;
    marcar(1);
    await alternarArchivo();
    await deshacer();
    expect(cambios.version).toBe(antes + 2);
  });

  it("el aviso desaparece a los 8 s", async () => {
    marcar(1);
    await alternarArchivo();
    vi.advanceTimersByTime(7999);
    expect(avisos.actual).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect(avisos.actual).toBeNull();
  });

  it("si el núcleo falla, la selección se conserva y sale un error", async () => {
    marcar(1, 2);
    fallar = true;
    await alternarArchivo();
    expect([...seleccion.ids]).toEqual([1, 2]);
    expect(archivadas()).toEqual([]);
    expect(avisos.actual?.error).toBe(true);
    expect(avisos.actual?.texto).toContain("disco desconectado");
  });

  it("visor: la estrella marca una sola foto y no toca la selección", async () => {
    marcar(2);
    expect(await marcarFavorita(1, true)).toBe(true);
    expect(favoritas()).toEqual([1]);
    expect([...seleccion.ids]).toEqual([2]);
  });

  it("visor: archivar una foto avisa y se puede deshacer", async () => {
    expect(await archivarFoto(3, true)).toBe(true);
    expect(archivadas()).toEqual([3]);
    expect(avisos.actual?.texto).toBe("1 foto archivada");
    await deshacer();
    expect(archivadas()).toEqual([]);
  });

  it("visor: deshacer «Desarchivar» devuelve la fecha de archivo que tenía", async () => {
    estado.set(3, { favorite: false, archived: true, archivedAt: 100 });
    expect(await archivarFoto(3, false)).toBe(true);
    expect(avisos.actual?.texto).toBe("1 foto desarchivada");
    await deshacer();
    expect(vi.mocked(deshacerMovidas)).toHaveBeenLastCalledWith(
      expect.objectContaining({ movimiento: "desarchivar", fechas: [[3, 100]] }),
    );
    expect(estado.get(3)!.archivedAt).toBe(100);
  });

  it("visor: si el núcleo falla, no cambia nada y sale el error", async () => {
    fallar = true;
    expect(await marcarFavorita(1, true)).toBe(false);
    expect(await archivarFoto(1, true)).toBe(false);
    expect(favoritas()).toEqual([]);
    expect(archivadas()).toEqual([]);
    expect(avisos.actual?.error).toBe(true);
  });
});

void quitarFuente;

describe("papelera (spec 015)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    fallar = false;
    for (let id = 1; id <= 6; id++) estado.set(id, { favorite: false, archived: false });
    cambiarAmbito({ vista: "fotos" });
    limpiarSeleccion();
    cerrarAviso();
  });
  afterEach(() => vi.useRealTimers());

  it("envía la selección sin pedir confirmación y se puede deshacer", async () => {
    estado.get(2)!.trashed = true;
    marcar(1, 2, 3);
    const antes = cambios.version;
    await enviarSeleccionAPapelera();
    expect(enLaPapelera()).toEqual([1, 2, 3]);
    // Solo cuenta las que cambiaron; la 2 ya estaba.
    expect(avisos.actual?.texto).toBe("2 fotos movidas a la papelera");
    expect(seleccion.ids.size).toBe(0);
    expect(cambios.version).toBeGreaterThan(antes);

    await deshacer();
    // Deshacer solo saca las que se enviaron ahora.
    expect(enLaPapelera()).toEqual([2]);
  });

  it("si falla, nada cambia y la selección se conserva", async () => {
    fallar = true;
    marcar(1, 2);
    await enviarSeleccionAPapelera();
    expect(enLaPapelera()).toEqual([]);
    expect(avisos.actual?.error).toBe(true);
    expect(seleccion.ids.size).toBe(2);
  });

  it("desde el visor, una foto con «Deshacer»", async () => {
    expect(await enviarFotoAPapelera(4)).toBe(true);
    expect(avisos.actual?.texto).toBe("1 foto movida a la papelera");
    await deshacer();
    expect(enLaPapelera()).toEqual([]);
  });

  it("sabe si la selección es de la Papelera", () => {
    expect(enPapelera()).toBe(false);
    cambiarAmbito({ vista: "papelera" });
    expect(enPapelera()).toBe(true);
  });

  it("Supr y Retroceso envían a la papelera", () => {
    const tecla = (key: string) => esTeclaPapelera({ key } as KeyboardEvent);
    expect(tecla("Delete")).toBe(true);
    expect(tecla("Backspace")).toBe(true);
    expect(tecla("d")).toBe(false);
  });
});
