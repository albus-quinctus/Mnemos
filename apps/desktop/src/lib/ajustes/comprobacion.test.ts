import { beforeEach, describe, expect, it, vi } from "vitest";

let enMarchaSimulada = false;
let falla = "";
const llamadas: unknown[][] = [];
let alEvento: ((e: { payload: unknown }) => void) | null = null;

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_n: string, f: (e: { payload: unknown }) => void) => {
    alEvento = f;
    return () => {};
  }),
}));

vi.mock("./comprobar", async (original) => ({
  ...(await original<typeof import("./comprobar")>()),
  incorporarSobrantes,
  comprobacionEstado: vi.fn(async () => ({
    en_curso: null,
    ultima: null,
  })),
  comprobar: vi.fn(async (...a: unknown[]) => {
    llamadas.push(a);
    if (falla) throw falla;
    enMarchaSimulada = true;
  }),
  cancelarComprobacion: vi.fn(async () => {}),
}));

const { abrirEnExplorar, importarCarpeta, incorporarSobrantes, miniaturasVideo } = vi.hoisted(() => ({
  miniaturasVideo: vi.fn(),
  incorporarSobrantes: vi.fn(),
  abrirEnExplorar: vi.fn(),
  importarCarpeta: vi.fn(async () => {}),
}));
vi.mock("../miniaturas-video/generador.ts", () => ({
  miniaturasVideoTrasImportar: miniaturasVideo,
}));
vi.mock("../navegacion.svelte", () => ({ abrirEnExplorar }));
vi.mock("../importacion/importacion.svelte", () => ({ importarCarpeta }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.stubGlobal("document", { documentElement: { dataset: {} } });

import { cambios } from "../cambios.svelte";
import {
  cargarComprobacion,
  comprobacion,
  detalleProblemas,
  empezarComprobacion,
  enMarcha,
  importarSobrantes,
  verProblemas,
} from "./comprobacion.svelte";
import { abrirAjustes, ajustes } from "./estado.svelte";
import type { EventoComprobacion, Resumen } from "./comprobar";

const resumen: Resumen = {
  inicio: 1_700_000_000,
  fin: 1_700_000_600,
  total: 10,
  comprobadas: 10,
  danadas: 3,
  faltan: 1,
  sobran: ["Originales/x.jpg"],
};

function evento(extra: Partial<EventoComprobacion>): EventoComprobacion {
  return {
    estado: "en_curso",
    comprobadas: 1,
    total: 10,
    bytes_leidos: 0,
    bytes_total: 0,
    segundos_restantes: null,
    resumen: null,
    reubicadas: 0,
    mensaje: null,
    ...extra,
  };
}

beforeEach(() => {
  falla = "";
  enMarchaSimulada = false;
  llamadas.length = 0;
  abrirEnExplorar.mockClear();
  importarCarpeta.mockClear();
  comprobacion.evento = null;
  comprobacion.ultima = null;
  comprobacion.error = "";
  comprobacion.incorporando = false;
  comprobacion.incorporadas = "";
  comprobacion.reubicadas = 0;
});

describe("comprobar la biblioteca desde Ajustes", () => {
  it("empezar pasa a «en marcha» y pide continuar o empezar de nuevo", async () => {
    await empezarComprobacion(false);
    await empezarComprobacion(true);
    expect(llamadas).toEqual([[false], [true]]);
    expect(enMarchaSimulada).toBe(true);
    expect(enMarcha()).toBe(true);
  });

  it("si no puede empezar, enseña el error y no queda en marcha", async () => {
    falla = "ya hay una comprobación en marcha";
    await empezarComprobacion(false);
    expect(comprobacion.error).toContain("en marcha");
    expect(enMarcha()).toBe(false);
  });

  it("los eventos mueven la barra y el final guarda el resultado y recarga las vistas", async () => {
    await cargarComprobacion();
    alEvento?.({ payload: evento({ comprobadas: 4 }) });
    expect(comprobacion.evento?.comprobadas).toBe(4);
    const antes = cambios.version;
    alEvento?.({ payload: evento({ estado: "terminada", resumen }) });
    expect(comprobacion.evento).toBeNull();
    expect(comprobacion.ultima).toEqual(resumen);
    expect(cambios.version).toBe(antes + 1);
  });

  it("guarda las reubicadas de la vuelta terminada y las olvida al empezar otra", async () => {
    await cargarComprobacion();
    alEvento?.({ payload: evento({ estado: "terminada", resumen, reubicadas: 2 }) });
    expect(comprobacion.reubicadas).toBe(2);
    await empezarComprobacion(true);
    expect(comprobacion.reubicadas).toBe(0);
  });

  it("una comprobación fallida enseña su mensaje", async () => {
    await cargarComprobacion();
    alEvento?.({
      payload: evento({ estado: "fallida", mensaje: "disco desenchufado" }),
    });
    expect(comprobacion.error).toBe("disco desenchufado");
  });

  it("«Ver en la cuadrícula» cierra Ajustes y abre «Con problemas» con vuelta a Ajustes", async () => {
    await abrirAjustes();
    comprobacion.ultima = resumen;
    verProblemas();
    expect(ajustes.abierta).toBe(false);
    expect(abrirEnExplorar).toHaveBeenCalledWith({
      vista: { coleccion: "con_problemas" },
      titulo: "Con problemas",
      detalle: expect.stringMatching(/^3 dañados · 1 falta · comprobación del /),
      origen: "ajustes",
    });
  });

  it("sin dañadas ni que falten, «Ver en la cuadrícula» no hace nada", () => {
    comprobacion.ultima = { ...resumen, danadas: 0, faltan: 0 };
    verProblemas();
    expect(abrirEnExplorar).not.toHaveBeenCalled();
  });

  it("«Importar» registra los que sobran, sin abrir ningún diálogo", async () => {
    const despues = { ...resumen, sobran: [] };
    incorporarSobrantes.mockResolvedValueOnce({
      anadidas: 2,
      reubicadas: 0,
      errores: 0,
      resumen: despues,
    });
    const antes = cambios.version;
    await importarSobrantes();
    expect(importarCarpeta).not.toHaveBeenCalled();
    expect(comprobacion.ultima).toEqual(despues);
    expect(comprobacion.incorporadas).toBe("2 añadidas a la biblioteca");
    expect(comprobacion.incorporando).toBe(false);
    expect(cambios.version).toBe(antes + 1);
    // Los vídeos añadidos no esperan a reabrir la biblioteca.
    expect(miniaturasVideo).toHaveBeenCalledOnce();
  });

  it("si «Importar» falla, enseña el error", async () => {
    incorporarSobrantes.mockRejectedValueOnce("ya hay una importación en marcha");
    await importarSobrantes();
    expect(comprobacion.error).toBe("ya hay una importación en marcha");
    expect(comprobacion.incorporando).toBe(false);
  });

  it("el subtítulo de la vista cuenta lo dañado y lo que falta", () => {
    expect(detalleProblemas({ ...resumen, danadas: 1, faltan: 2 })).toMatch(
      /^1 dañado · 2 faltan · comprobación del /,
    );
    expect(detalleProblemas({ ...resumen, fin: null, faltan: 0 })).toBe("3 dañados");
  });
});
