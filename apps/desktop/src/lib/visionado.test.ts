import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { porcentaje, sePuedePreparar } from "./visionado";

describe("copias de visionado (spec 031)", () => {
  it("solo se preparan cuando el motor web no entiende el vídeo", () => {
    expect(sePuedePreparar(4, false)).toBe(true);
    expect(sePuedePreparar(3, false)).toBe(true);
    // Un fallo de red o de lectura no se arregla convirtiendo.
    expect(sePuedePreparar(2, false)).toBe(false);
    expect(sePuedePreparar(null, false)).toBe(false);
    // Si ya falla la copia, no se vuelve a preparar.
    expect(sePuedePreparar(4, true)).toBe(false);
  });

  it("el porcentaje no llega a 100 hasta terminar", () => {
    expect(porcentaje(0)).toBe(0);
    expect(porcentaje(Number.NaN)).toBe(0);
    expect(porcentaje(0.345)).toBe(34);
    expect(porcentaje(0.999)).toBe(99);
    expect(porcentaje(1)).toBe(100);
  });
});
