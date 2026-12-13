import { beforeEach, describe, expect, it, vi } from "vitest";

const manejadores: Record<string, (e: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (nombre: string, f: (e: { payload: unknown }) => void) => {
    manejadores[nombre] = f;
    return () => {};
  }),
}));

import { listen } from "@tauri-apps/api/event";
import { cambios } from "#lib/cambios.svelte.ts";
import { alEvento, escucharMetadatos } from "./metadatos.svelte";

describe("metadatos leídos en segundo plano", () => {
  beforeEach(() => {
    cambios.version = 0;
  });

  it("si se leyó alguna foto, avisa a las vistas", () => {
    alEvento({ leidas: 12 });
    expect(cambios.version).toBe(1);
  });

  it("si no se leyó ninguna, no avisa", () => {
    alEvento({ leidas: 0 });
    expect(cambios.version).toBe(0);
  });

  it("escucha el evento `metadatos` una sola vez", () => {
    escucharMetadatos();
    escucharMetadatos();
    expect(listen).toHaveBeenCalledTimes(1);
    expect(listen).toHaveBeenCalledWith("metadatos", expect.any(Function));
    manejadores["metadatos"]({ payload: { leidas: 3 } });
    expect(cambios.version).toBe(1);
  });
});
