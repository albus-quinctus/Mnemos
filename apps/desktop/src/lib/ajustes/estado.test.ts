import { beforeEach, describe, expect, it, vi } from "vitest";

// Núcleo simulado: la ventana está o no en pantalla completa.
let completa = false;
let sinTauri = false;
let temaGuardado: string | null = null;

let restauradas: string[] = [];
let fallaRestaurar = false;
vi.mock("./copias", async (original) => ({
  ...(await original<typeof import("./copias")>()),
  copias: vi.fn(async () => []),
  restaurarCopia: vi.fn(async (nombre: string) => {
    if (fallaRestaurar) throw "la copia no pasa la comprobación";
    restauradas.push(nombre);
    return {};
  }),
}));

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
  ponerTema: vi.fn(async (tema: string) => {
    temaGuardado = tema;
  }),
}));

// Sin DOM en las pruebas: un `<html>` con su `dataset`.
const html = { dataset: {} as DOMStringMap };
vi.stubGlobal("document", { documentElement: html });

import {
  abrirAjustes,
  ajustes,
  cambiarPantallaCompleta,
  cambiarTema,
  cerrarAjustes,
  cancelarRestaurar,
  confirmarRestaurar,
  pedirRestaurar,
  verCopias,
  volverDeCopias,
} from "./estado.svelte";
import { cambios } from "../cambios.svelte";

beforeEach(() => {
  completa = false;
  sinTauri = false;
  temaGuardado = null;
  restauradas = [];
  fallaRestaurar = false;
  html.dataset = {};
  cerrarAjustes();
  ajustes.pantallaCompleta = false;
});

describe("ventana de Ajustes", () => {
  it("al abrirse muestra el tema de ahora y el estado real de la ventana", async () => {
    html.dataset.tema = "oscuro";
    completa = true;
    await abrirAjustes();
    expect(ajustes.abierta).toBe(true);
    expect(ajustes.tema).toBe("oscuro");
    expect(ajustes.pantallaCompleta).toBe(true);
    cerrarAjustes();
    expect(ajustes.abierta).toBe(false);
  });

  it("sin data-tema, el tema es Sistema", async () => {
    await abrirAjustes();
    expect(ajustes.tema).toBe("sistema");
  });

  it("cambiar el tema lo aplica en <html> y lo guarda", async () => {
    await abrirAjustes();
    await cambiarTema("claro");
    expect(ajustes.tema).toBe("claro");
    expect(html.dataset.tema).toBe("claro");
    expect(temaGuardado).toBe("claro");
    await cambiarTema("sistema");
    expect(html.dataset.tema).toBeUndefined();
    expect(temaGuardado).toBe("sistema");
  });

  it("el interruptor alterna la pantalla completa", async () => {
    await abrirAjustes();
    await cambiarPantallaCompleta();
    expect(ajustes.pantallaCompleta).toBe(true);
    await cambiarPantallaCompleta();
    expect(ajustes.pantallaCompleta).toBe(false);
  });

  it("fuera de Tauri se abre igual y el interruptor no cambia", async () => {
    sinTauri = true;
    await abrirAjustes();
    expect(ajustes.abierta).toBe(true);
    await cambiarPantallaCompleta();
    expect(ajustes.pantallaCompleta).toBe(false);
  });
});

describe("copias de la base en Ajustes", () => {
  const copia = {
    nombre: "mnemos-2026-11-22.db",
    tipo: "diaria" as const,
    fecha: "2026-11-22",
    bytes: 1,
    esquema: 16,
    fotos: 3,
    buena: true,
  };

  it("Ver copias abre la lista y la flecha vuelve", async () => {
    await abrirAjustes();
    expect(ajustes.vista).toBe("principal");
    verCopias();
    expect(ajustes.vista).toBe("copias");
    pedirRestaurar(copia);
    volverDeCopias();
    expect(ajustes.vista).toBe("principal");
    expect(ajustes.pendiente).toBeNull();
  });

  it("restaurar pide confirmación y no hace nada hasta confirmar", async () => {
    await abrirAjustes();
    pedirRestaurar(copia);
    expect(ajustes.pendiente).toEqual(copia);
    cancelarRestaurar();
    expect(ajustes.pendiente).toBeNull();
    expect(restauradas).toEqual([]);
  });

  it("confirmar restaura y recarga las vistas", async () => {
    await abrirAjustes();
    const antes = cambios.version;
    pedirRestaurar(copia);
    await confirmarRestaurar();
    expect(restauradas).toEqual(["mnemos-2026-11-22.db"]);
    expect(ajustes.pendiente).toBeNull();
    expect(ajustes.restaurando).toBe(false);
    expect(cambios.version).toBe(antes + 1);
  });

  it("si restaurar falla, enseña el error y no recarga", async () => {
    await abrirAjustes();
    const antes = cambios.version;
    fallaRestaurar = true;
    pedirRestaurar(copia);
    await confirmarRestaurar();
    expect(ajustes.errorCopias).toContain("no pasa la comprobación");
    expect(ajustes.pendiente).toBeNull();
    expect(cambios.version).toBe(antes);
  });
});
