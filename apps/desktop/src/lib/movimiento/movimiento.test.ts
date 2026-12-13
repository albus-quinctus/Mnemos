import { beforeEach, describe, expect, it, vi } from "vitest";

const manejadores: Record<string, (e: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (nombre: string, f: (e: { payload: unknown }) => void) => {
    manejadores[nombre] = f;
    return () => {};
  }),
}));

import { cambios } from "#lib/cambios.svelte.ts";
import type { DatosMovimiento, FotoCuadricula } from "#lib/biblioteca.ts";
import {
  alEvento,
  algunaConMovimiento,
  apuntarMovimiento,
  escucharMovimiento,
  exportarMovimiento,
  fuenteMovimiento,
  lineaMovimiento,
  segundos,
} from "./movimiento.svelte";

function datos(d: Partial<DatosMovimiento>): DatosMovimiento {
  return {
    tipo: "incrustada",
    video_id: null,
    nombre_video: null,
    duracion_ms: null,
    ancho: null,
    alto: null,
    codec_video: null,
    codec_audio: null,
    frame_us: null,
    ...d,
  };
}

function foto(id: number, live: FotoCuadricula["live"]): FotoCuadricula {
  return { id, live } as FotoCuadricula;
}

describe("fotos con movimiento", () => {
  beforeEach(() => {
    cambios.version = 0;
  });

  it("reproduce el clip incrustado de la propia foto", () => {
    expect(fuenteMovimiento(7, { kind: "incrustada", video_id: null })).toEqual({
      tipo: "movimiento",
      id: 7,
    });
  });

  it("en una incrustada con vídeo al lado, sigue mandando el clip", () => {
    expect(fuenteMovimiento(7, { kind: "incrustada", video_id: 9 })).toEqual({
      tipo: "movimiento",
      id: 7,
    });
  });

  it("en una Live Photo reproduce el vídeo emparejado", () => {
    expect(fuenteMovimiento(7, { kind: "emparejada", video_id: 9 })).toEqual({
      tipo: "video",
      id: 9,
    });
  });

  it("recarga las vistas si el examen encontró algo", () => {
    alEvento({ incrustadas: 0, emparejadas: 0 });
    expect(cambios.version).toBe(0);
    alEvento({ incrustadas: 1, emparejadas: 0 });
    expect(cambios.version).toBe(1);
  });

  it("escucha el evento una sola vez", async () => {
    escucharMovimiento();
    escucharMovimiento();
    await Promise.resolve();
    manejadores.movimiento({ payload: { incrustadas: 0, emparejadas: 2 } });
    expect(cambios.version).toBe(1);
  });

  it("escribe los segundos con coma decimal", () => {
    expect(segundos(2800)).toBe("2,8 s");
    expect(segundos(1000)).toBe("1 s");
  });

  it("compone la línea de Detalles", () => {
    expect(lineaMovimiento(datos({ duracion_ms: 1500 }))).toBe("Foto con movimiento · 1,5 s");
    expect(
      lineaMovimiento(
        datos({ tipo: "emparejada", video_id: 9, nombre_video: "IMG_1234.MOV", duracion_ms: 2800 }),
      ),
    ).toBe("Live Photo · IMG_1234.MOV · 2,8 s");
    expect(lineaMovimiento(datos({}))).toBe("Foto con movimiento");
  });

  it("la casilla de exportar empieza marcada", () => {
    expect(exportarMovimiento.incluir).toBe(true);
  });

  it("sabe si alguna foto de la selección tiene movimiento", () => {
    apuntarMovimiento([foto(1, null), foto(2, { kind: "incrustada", video_id: null })]);
    expect(algunaConMovimiento([1])).toBe(false);
    expect(algunaConMovimiento(new Set([1, 2]))).toBe(true);
    // Separada: la cuadrícula la vuelve a cargar sin movimiento.
    apuntarMovimiento([foto(2, null)]);
    expect(algunaConMovimiento([1, 2])).toBe(false);
  });
});
