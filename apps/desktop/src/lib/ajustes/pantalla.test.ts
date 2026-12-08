import { beforeEach, describe, expect, it, vi } from "vitest";

// Núcleo simulado: la ventana está o no en pantalla completa.
let completa = false;
let sinTauri = false;
vi.mock("../biblioteca", async (original) => ({
  ...(await original<typeof import("../biblioteca")>()),
  estaEnPantallaCompleta: vi.fn(async () => {
    if (sinTauri) throw new Error("sin Tauri");
    return completa;
  }),
  alternarPantallaCompleta: vi.fn(async () => {
    if (sinTauri) throw new Error("sin Tauri");
    completa = !completa;
    return completa;
  }),
}));

import {
  entrarEnPantallaCompleta,
  esTeclaPantallaCompleta,
  salirDePantallaCompleta,
} from "./pantalla";

const tecla = (
  key: string,
  mods: Partial<Record<"ctrlKey" | "altKey" | "metaKey" | "shiftKey", boolean>> = {},
) => ({
  key,
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  shiftKey: false,
  ...mods,
});

describe("esTeclaPantallaCompleta", () => {
  it("F11 sola alterna la pantalla completa", () => {
    expect(esTeclaPantallaCompleta(tecla("F11"))).toBe(true);
  });

  it("F11 con modificadores no", () => {
    expect(esTeclaPantallaCompleta(tecla("F11", { ctrlKey: true }))).toBe(false);
    expect(esTeclaPantallaCompleta(tecla("F11", { shiftKey: true }))).toBe(false);
    expect(esTeclaPantallaCompleta(tecla("F11", { altKey: true }))).toBe(false);
  });

  it("Ctrl + Cmd + F, el atajo de macOS, también", () => {
    expect(esTeclaPantallaCompleta(tecla("f", { ctrlKey: true, metaKey: true }))).toBe(true);
    expect(esTeclaPantallaCompleta(tecla("F", { ctrlKey: true, metaKey: true }))).toBe(true);
  });

  it("la F suelta o con un solo modificador no (favorita, buscar)", () => {
    expect(esTeclaPantallaCompleta(tecla("f"))).toBe(false);
    expect(esTeclaPantallaCompleta(tecla("f", { ctrlKey: true }))).toBe(false);
    expect(esTeclaPantallaCompleta(tecla("f", { metaKey: true }))).toBe(false);
    expect(esTeclaPantallaCompleta(tecla("F10"))).toBe(false);
  });
});

describe("pantalla completa del pase (spec 028)", () => {
  beforeEach(() => {
    completa = false;
    sinTauri = false;
  });

  it("la pone si no está y avisa de que la ha puesto", async () => {
    expect(await entrarEnPantallaCompleta()).toBe(true);
    expect(completa).toBe(true);
    await salirDePantallaCompleta();
    expect(completa).toBe(false);
  });

  it("si ya estaba, no la toca", async () => {
    completa = true;
    expect(await entrarEnPantallaCompleta()).toBe(false);
    expect(completa).toBe(true);
  });

  it("sin Tauri no falla", async () => {
    sinTauri = true;
    expect(await entrarEnPantallaCompleta()).toBe(false);
    await expect(salirDePantallaCompleta()).resolves.toBeUndefined();
  });
});
