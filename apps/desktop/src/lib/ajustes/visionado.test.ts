import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { resumenVisionado } from "./visionado.svelte";

describe("resumen de las copias de visionado (spec 031)", () => {
  it("cuenta vídeos y espacio", () => {
    expect(resumenVisionado(null)).toBe("Calculando…");
    expect(resumenVisionado({ videos: 0, bytes: 0 })).toBe("Ninguna");
    expect(resumenVisionado({ videos: 1, bytes: 42_000_000 })).toBe("1 vídeo, 42 MB");
    expect(resumenVisionado({ videos: 23, bytes: 1_200_000_000 })).toBe("23 vídeos, 1,2 GB");
  });
});
