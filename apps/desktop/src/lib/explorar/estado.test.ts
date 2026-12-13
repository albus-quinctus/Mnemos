import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { cambios } from "#lib/cambios.svelte.ts";
import { alEventoTrabajos, trabajosLugar } from "./estado.svelte";

describe("avance de la búsqueda de lugares", () => {
  beforeEach(() => {
    trabajosLugar.hechos = 0;
    trabajosLugar.total = 0;
  });

  it("guarda el avance mientras queda trabajo", () => {
    alEventoTrabajos({ step: "lugar", done: 1200, total: 10000 });
    expect(trabajosLugar).toEqual({ hechos: 1200, total: 10000 });
  });

  it("al terminar quita el aviso y recarga las vistas una vez", () => {
    alEventoTrabajos({ step: "lugar", done: 5, total: 10 });
    const antes = cambios.version;
    alEventoTrabajos({ step: "lugar", done: 10, total: 10 });
    expect(trabajosLugar).toEqual({ hechos: 0, total: 0 });
    expect(cambios.version).toBe(antes + 1);
    alEventoTrabajos({ step: "lugar", done: 0, total: 0 });
    expect(cambios.version).toBe(antes + 1);
  });
});
