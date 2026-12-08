import { beforeEach, describe, expect, it, vi } from "vitest";

const manejadores: Record<string, (e: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (nombre: string, f: (e: { payload: unknown }) => void) => {
    manejadores[nombre] = f;
    return () => {};
  }),
}));

import { cambios } from "$lib/cambios.svelte";
import { alEvento, escucharMovimiento, fuenteMovimiento } from "./movimiento.svelte";

describe("fotos con movimiento", () => {
  beforeEach(() => {
    cambios.version = 0;
  });

  it("reproduce el clip incrustado de la propia foto", () => {
    expect(fuenteMovimiento(7, { kind: "incrustada", video_id: null })).toEqual({
      tipo: "movimiento",
      id: 7,
    });
  });

  it("en una incrustada con vídeo al lado, sigue mandando el clip", () => {
    expect(fuenteMovimiento(7, { kind: "incrustada", video_id: 9 })).toEqual({
      tipo: "movimiento",
      id: 7,
    });
  });

  it("en una Live Photo reproduce el vídeo emparejado", () => {
    expect(fuenteMovimiento(7, { kind: "emparejada", video_id: 9 })).toEqual({
      tipo: "video",
      id: 9,
    });
  });

  it("recarga las vistas si el examen encontró algo", () => {
    alEvento({ incrustadas: 0, emparejadas: 0 });
    expect(cambios.version).toBe(0);
    alEvento({ incrustadas: 1, emparejadas: 0 });
    expect(cambios.version).toBe(1);
  });

  it("escucha el evento una sola vez", async () => {
    escucharMovimiento();
    escucharMovimiento();
    await Promise.resolve();
    manejadores.movimiento({ payload: { incrustadas: 0, emparejadas: 2 } });
    expect(cambios.version).toBe(1);
  });
});
