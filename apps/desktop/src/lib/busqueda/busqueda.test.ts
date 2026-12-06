import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  borrarFiltros,
  buscando,
  busqueda,
  escribir,
  limpiarBusqueda,
  ponerFiltros,
} from "./busqueda.svelte";

describe("campo de búsqueda", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    limpiarBusqueda();
    vi.useRealTimers();
  });

  it("busca 200 ms después de la última tecla", () => {
    escribir("p");
    vi.advanceTimersByTime(150);
    escribir("pl");
    vi.advanceTimersByTime(150);
    expect(busqueda.texto).toBe("pl");
    expect(busqueda.consulta).toBe("");
    vi.advanceTimersByTime(50);
    expect(busqueda.consulta).toBe("pl");
  });

  it("los espacios solos no buscan", () => {
    escribir("   ");
    vi.advanceTimersByTime(200);
    expect(busqueda.consulta).toBe("");
  });

  it("limpiar vuelve a la biblioteca entera y cancela lo pendiente", () => {
    escribir("playa");
    vi.advanceTimersByTime(200);
    escribir("playa 2024");
    limpiarBusqueda();
    vi.advanceTimersByTime(500);
    expect(busqueda.texto).toBe("");
    expect(busqueda.consulta).toBe("");
  });
});

describe("filtros", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    limpiarBusqueda();
    vi.useRealTimers();
  });

  it("se aplican 200 ms después del último cambio", () => {
    ponerFiltros({ tipo: "videos" });
    vi.advanceTimersByTime(150);
    ponerFiltros({ tipo: "videos", favoritas: true });
    vi.advanceTimersByTime(150);
    expect(busqueda.filtros).toEqual({ tipo: "videos", favoritas: true });
    expect(busqueda.aplicados).toEqual({});
    expect(buscando()).toBe(false);
    vi.advanceTimersByTime(50);
    expect(busqueda.aplicados).toEqual({ tipo: "videos", favoritas: true });
    expect(buscando()).toBe(true);
  });

  it("con filtros y sin texto también se busca", () => {
    ponerFiltros({ camara: "Pixel 7" });
    vi.advanceTimersByTime(200);
    expect(busqueda.consulta).toBe("");
    expect(buscando()).toBe(true);
  });

  it("borrar filtros no espera y deja el texto", () => {
    escribir("playa");
    ponerFiltros({ tipo: "raw" });
    vi.advanceTimersByTime(200);
    borrarFiltros();
    expect(busqueda.filtros).toEqual({});
    expect(busqueda.aplicados).toEqual({});
    expect(busqueda.consulta).toBe("playa");
  });

  it("limpiar borra texto y filtros, cierra el panel y cancela lo pendiente", () => {
    busqueda.panelAbierto = true;
    ponerFiltros({ favoritas: true });
    limpiarBusqueda();
    vi.advanceTimersByTime(500);
    expect(busqueda.filtros).toEqual({});
    expect(busqueda.aplicados).toEqual({});
    expect(busqueda.panelAbierto).toBe(false);
    expect(buscando()).toBe(false);
  });
});

