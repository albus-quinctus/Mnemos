import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

let guardados: [number, boolean][] = [];
let leidos: unknown = { segundos: 10, aleatorio: true };
let sinTauri = false;

vi.mock("../biblioteca", async (original) => ({
  ...(await original<typeof import("../biblioteca")>()),
  ajustesDiapositivas: vi.fn(async () => {
    if (sinTauri) throw new Error("sin Tauri");
    return leidos;
  }),
  guardarDiapositivas: vi.fn(async (segundos: number, aleatorio: boolean) => {
    guardados.push([segundos, aleatorio]);
    return { segundos, aleatorio };
  }),
}));

import { barajar, leerAjustes, Pase, vueltaDesde } from "./estado.svelte";

const fotos = (n: number) => Array.from({ length: n }, (_, i) => ({ id: 100 + i, edit_version: null }));
const EN_ORDEN = { segundos: 5, aleatorio: false } as const;

// Azar fijo y repetible para las pruebas.
function azarFijo() {
  let s = 7;
  return () => {
    s = (s * 9301 + 49297) % 233280;
    return s / 233280;
  };
}

beforeEach(() => {
  vi.useFakeTimers();
  guardados = [];
  sinTauri = false;
  leidos = { segundos: 10, aleatorio: true };
});

afterEach(() => {
  vi.useRealTimers();
});

describe("temporizador", () => {
  it("pasa a la siguiente al cumplirse el tiempo y vuelve a empezar al final", () => {
    const pase = new Pase();
    pase.iniciar(fotos(3), EN_ORDEN);
    expect(pase.actual?.id).toBe(100);
    vi.advanceTimersByTime(4999);
    expect(pase.actual?.id).toBe(100);
    vi.advanceTimersByTime(1);
    expect(pase.actual?.id).toBe(101);
    vi.advanceTimersByTime(10_000);
    expect(pase.actual?.id).toBe(100); // en bucle
    pase.detener();
  });

  it("empieza en la foto pedida", () => {
    const pase = new Pase();
    pase.iniciar(fotos(5), EN_ORDEN, 3);
    expect(pase.actual?.id).toBe(103);
    expect(pase.posicion).toBe(3);
    expect(pase.siguienteFoto?.id).toBe(104);
    pase.detener();
  });

  it("la pausa para el tiempo y seguir lo vuelve a contar entero", () => {
    const pase = new Pase();
    pase.iniciar(fotos(3), EN_ORDEN);
    vi.advanceTimersByTime(4000);
    pase.alternarPausa();
    vi.advanceTimersByTime(60_000);
    expect(pase.actual?.id).toBe(100);
    pase.alternarPausa();
    vi.advanceTimersByTime(4999);
    expect(pase.actual?.id).toBe(100);
    vi.advanceTimersByTime(1);
    expect(pase.actual?.id).toBe(101);
    pase.detener();
  });

  it("anterior y siguiente reinician el tiempo", () => {
    const pase = new Pase();
    pase.iniciar(fotos(4), EN_ORDEN);
    vi.advanceTimersByTime(4000);
    pase.siguiente();
    expect(pase.actual?.id).toBe(101);
    vi.advanceTimersByTime(4000);
    expect(pase.actual?.id).toBe(101);
    pase.anterior();
    expect(pase.actual?.id).toBe(100);
    vi.advanceTimersByTime(4999);
    expect(pase.actual?.id).toBe(100);
    pase.anterior();
    expect(pase.actual?.id).toBe(103); // de la primera a la última
    pase.detener();
  });

  it("en pausa, anterior y siguiente cambian de foto sin seguir el pase", () => {
    const pase = new Pase();
    pase.iniciar(fotos(3), EN_ORDEN);
    pase.alternarPausa();
    pase.siguiente();
    vi.advanceTimersByTime(30_000);
    expect(pase.actual?.id).toBe(101);
    pase.detener();
  });

  it("cambia la velocidad, reinicia el tiempo y la guarda", () => {
    const pase = new Pase();
    pase.iniciar(fotos(3), EN_ORDEN);
    vi.advanceTimersByTime(2000);
    pase.cambiarSegundos(3);
    expect(guardados).toEqual([[3, false]]);
    vi.advanceTimersByTime(2999);
    expect(pase.actual?.id).toBe(100);
    vi.advanceTimersByTime(1);
    expect(pase.actual?.id).toBe(101);
    pase.cambiarSegundos(10);
    vi.advanceTimersByTime(9999);
    expect(pase.actual?.id).toBe(101);
    vi.advanceTimersByTime(1);
    expect(pase.actual?.id).toBe(102);
    pase.cambiarSegundos(7 as 5);
    expect(pase.segundos).toBe(10);
    pase.detener();
  });

  it("con una sola foto la enseña fija", () => {
    const pase = new Pase();
    pase.iniciar(fotos(1), EN_ORDEN);
    pase.siguiente();
    pase.anterior();
    vi.advanceTimersByTime(60_000);
    expect(pase.actual?.id).toBe(100);
    expect(pase.siguienteFoto).toBeNull();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("detener no deja temporizadores", () => {
    const pase = new Pase();
    pase.iniciar(fotos(3), EN_ORDEN);
    pase.detener();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("sin fotos no hay actual", () => {
    const pase = new Pase();
    pase.iniciar([], EN_ORDEN);
    expect(pase.actual).toBeNull();
    expect(pase.total).toBe(0);
  });
});

describe("orden aleatorio", () => {
  it("barajar da cada índice una vez", () => {
    const orden = barajar(50, azarFijo());
    expect([...orden].sort((a, b) => a - b)).toEqual(Array.from({ length: 50 }, (_, i) => i));
  });

  it("vueltaDesde empieza por la foto pedida", () => {
    const orden = vueltaDesde(20, 7, azarFijo());
    expect(orden[0]).toBe(7);
    expect(new Set(orden).size).toBe(20);
  });

  it("cada foto sale una vez por vuelta, vuelta tras vuelta", () => {
    const pase = new Pase({ azar: azarFijo() });
    const n = 12;
    pase.iniciar(fotos(n), { segundos: 3, aleatorio: true });
    let anterior: number | undefined;
    for (let vuelta = 0; vuelta < 4; vuelta++) {
      const vistas = new Set<number>();
      for (let i = 0; i < n; i++) {
        const id = pase.actual!.id;
        expect(id).not.toBe(anterior); // nunca la misma dos veces seguidas
        anterior = id;
        vistas.add(id);
        vi.advanceTimersByTime(3000);
      }
      expect(vistas.size).toBe(n);
    }
    pase.detener();
  });

  it("empezando en el visor, la primera es la abierta", () => {
    const pase = new Pase({ azar: azarFijo() });
    pase.iniciar(fotos(10), { segundos: 5, aleatorio: true }, 6);
    expect(pase.actual?.id).toBe(106);
    expect(pase.posicion).toBe(0);
    pase.detener();
  });

  it("al activarlo sigue la foto que se ve y al quitarlo vuelve al orden de la vista", () => {
    const pase = new Pase({ azar: azarFijo() });
    pase.iniciar(fotos(10), EN_ORDEN, 4);
    pase.alternarAleatorio();
    expect(pase.aleatorio).toBe(true);
    expect(pase.actual?.id).toBe(104);
    expect(guardados).toEqual([[5, true]]);
    pase.siguiente();
    const id = pase.actual!.id;
    pase.alternarAleatorio();
    expect(pase.actual?.id).toBe(id);
    expect(pase.posicion).toBe(id - 100);
    pase.siguiente();
    expect(pase.actual?.id).toBe(id === 109 ? 100 : id + 1);
    expect(guardados).toEqual([
      [5, true],
      [5, false],
    ]);
    pase.detener();
  });
});

describe("fotos que no cargan", () => {
  it("salta la que falla y sigue", () => {
    const pase = new Pase();
    pase.iniciar(fotos(5), EN_ORDEN);
    pase.alFallar(100, "aviso");
    expect(pase.actual?.id).toBe(101);
    expect(pase.parado).toBeNull();
    // El tiempo de la siguiente empieza de cero.
    vi.advanceTimersByTime(4999);
    expect(pase.actual?.id).toBe(101);
    pase.detener();
  });

  it("se para con el aviso tras 3 fallos seguidos", () => {
    const pase = new Pase();
    pase.iniciar(fotos(6), EN_ORDEN);
    pase.alFallar(100, "sin disco");
    pase.alFallar(101, "sin disco");
    expect(pase.parado).toBeNull();
    pase.alFallar(102, "sin disco");
    expect(pase.parado).toBe("sin disco");
    expect(pase.pausado).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
    pase.siguiente();
    pase.alternarPausa();
    expect(pase.actual?.id).toBe(102);
  });

  it("una foto que carga pone los fallos a cero", () => {
    const pase = new Pase();
    pase.iniciar(fotos(8), EN_ORDEN);
    pase.alFallar(100, "x");
    pase.alFallar(101, "x");
    pase.alCargar(102);
    pase.alFallar(102, "x");
    pase.alFallar(103, "x");
    expect(pase.parado).toBeNull();
    pase.alFallar(104, "x");
    expect(pase.parado).toBe("x");
    // Se vuelve a la última que se vio, no a la que falló.
    expect(pase.vista).toBe(102);
  });

  it("no hace caso de avisos de una foto que ya no se ve", () => {
    const pase = new Pase();
    pase.iniciar(fotos(4), EN_ORDEN);
    pase.alFallar(103, "x");
    expect(pase.actual?.id).toBe(100);
  });
});

describe("ajustes guardados", () => {
  it("lee la velocidad y el orden", async () => {
    expect(await leerAjustes()).toEqual({ segundos: 10, aleatorio: true });
  });

  it("sin Tauri, 5 s en orden", async () => {
    sinTauri = true;
    expect(await leerAjustes()).toEqual({ segundos: 5, aleatorio: false });
  });

  it("una velocidad desconocida vale 5 s", async () => {
    leidos = { segundos: 4, aleatorio: false };
    expect(await leerAjustes()).toEqual({ segundos: 5, aleatorio: false });
  });
});
