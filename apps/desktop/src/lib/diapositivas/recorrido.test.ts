// Recorrido del pase de diapositivas (spec 028) a través de `abrir` y
// `estado`: desde cada sitio que lo empieza hasta que se sale. Lo que hacen
// los componentes (pulsar el botón, `Esc`, mover el visor) no se prueba aquí:
// estas pruebas corren sin DOM.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodoCarpeta, Vista } from "../biblioteca";

// Fotos de cada vista, y los ajustes del pase como los guarda la app.
let porVista = new Map<string, number[]>();
let configuracion: { segundos: number; aleatorio: boolean } | null = null;

vi.mock("../biblioteca", async (original) => ({
  ...(await original<typeof import("../biblioteca")>()),
  diapositivas: vi.fn(async (vista: unknown) =>
    (porVista.get(JSON.stringify(vista)) ?? []).map((id) => ({ id, edit_version: null })),
  ),
  ajustesDiapositivas: vi.fn(async () => {
    if (!configuracion) throw new Error("sin configuración");
    return configuracion;
  }),
  guardarDiapositivas: vi.fn(async (segundos: number, aleatorio: boolean) => {
    configuracion = { segundos, aleatorio };
    return configuracion;
  }),
}));

vi.mock("../seleccion/acciones.svelte", () => ({ mostrarAviso: vi.fn() }));
vi.mock("../ajustes/estado.svelte", () => ({ ajustes: { abierta: false } }));

import { vistaCarpeta } from "../carpetas/carpetas";
import {
  abrirPase,
  cabeceraAtiendeF5,
  cerrarPase,
  empezarPase,
  indiceDeInicio,
  pase,
  pedirLista,
} from "./abrir.svelte";
import { leerAjustes, Pase } from "./estado.svelte";

const F5 = {
  key: "F5",
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  shiftKey: false,
  defaultPrevented: false,
  target: null,
} as unknown as KeyboardEvent;

const carpeta = (folder: number): NodoCarpeta => ({
  name: "07",
  path: "Originales/2024/07",
  folder,
  photos: 3,
  photos_total: 3,
  cover: null,
  cover_edit_version: null,
  import: null,
  children: [],
});

function fotosDe(vista: Vista, ids: number[]) {
  porVista.set(JSON.stringify(vista), ids);
  return vista;
}

beforeEach(() => {
  vi.useFakeTimers();
  porVista = new Map();
  configuracion = null;
  pase.abierto = null;
  pase.visores = 0;
});

afterEach(() => {
  vi.useRealTimers();
});

describe("empezar desde las cabeceras", () => {
  const sitios: [string, Vista][] = [
    ["un álbum", { album: 4 }],
    ["una etiqueta", { etiqueta: 2 }],
    ["un recuerdo", { rango: { desde: 1_720_000_000, hasta: 1_720_999_999 } }],
    ["una carpeta de la biblioteca", vistaCarpeta(carpeta(7), "biblioteca")!],
    ["una carpeta de origen", vistaCarpeta(carpeta(8), "origen")!],
  ];

  for (const [sitio, vista] of sitios) {
    it(`desde ${sitio}, con F5 o el botón, por la primera foto`, async () => {
      fotosDe(vista, [31, 32, 33]);
      // F5 es de la cabecera mientras no haya un pase ni un visor encima.
      expect(cabeceraAtiendeF5(F5, false)).toBe(true);
      expect(await empezarPase({ vista })).toBe(true);
      expect(pase.abierto?.lista.map((d) => d.id)).toEqual([31, 32, 33]);
      expect(pase.abierto?.desde).toBeUndefined();
      expect(cabeceraAtiendeF5(F5, false)).toBe(false);

      // El pase empieza por la primera y al salir no hay visor que mover.
      const p = new Pase({ guardar: async () => {} });
      p.iniciar(pase.abierto!.lista, await leerAjustes(), pase.abierto!.desde);
      expect(p.actual?.id).toBe(31);
      cerrarPase(p.actual?.id ?? null);
      expect(pase.abierto).toBeNull();
      expect(cabeceraAtiendeF5(F5, false)).toBe(true);
      p.detener();
    });
  }
});

describe("empezar desde el visor", () => {
  it("empieza en la foto abierta y al salir devuelve la última que se vio", async () => {
    const vista = fotosDe({ album: 4 }, [10, 11, 12, 13]);
    // El visor tiene un vídeo (20) que no entra en el pase; está en 11.
    const tarjetas = [10, 20, 11, 12, 13];
    const lista = await pedirLista({ vista });
    const alSalir = vi.fn();
    expect(abrirPase(lista, indiceDeInicio(lista, tarjetas, 2), alSalir)).toBe(true);
    expect(pase.abierto?.desde).toBe(1);

    const p = new Pase({ guardar: async () => {} });
    p.iniciar(pase.abierto!.lista, await leerAjustes(), pase.abierto!.desde);
    expect(p.actual?.id).toBe(11);
    p.alCargar(11);
    vi.advanceTimersByTime(5000);
    expect(p.actual?.id).toBe(12);
    p.alCargar(12);
    // Pasa a la 13, pero se sale antes de que cargue: vuelve a la 12.
    p.siguiente();
    expect(p.actual?.id).toBe(13);
    cerrarPase(p.vista ?? p.actual?.id ?? null);
    p.detener();
    expect(alSalir).toHaveBeenCalledExactlyOnceWith(12);
    expect(pase.abierto).toBeNull();
  });
});

describe("ajustes del pase", () => {
  it("la velocidad y el aleatorio se recuerdan para el pase siguiente", async () => {
    const lista = [1, 2, 3, 4].map((id) => ({ id, edit_version: null }));
    // Primera vez: sin configuración, 5 s en orden.
    const primero = new Pase();
    primero.iniciar(lista, await leerAjustes());
    expect([primero.segundos, primero.aleatorio]).toEqual([5, false]);
    primero.cambiarSegundos(10);
    primero.alternarAleatorio();
    primero.detener();
    await vi.runAllTimersAsync();

    // Al volver a empezar (o tras reiniciar la app), se leen los guardados.
    const segundo = new Pase();
    segundo.iniciar(lista, await leerAjustes());
    expect([segundo.segundos, segundo.aleatorio]).toEqual([10, true]);
    segundo.detener();
  });
});
