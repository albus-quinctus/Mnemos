import { describe, expect, it, vi } from "vitest";

const { avisos, miniaturasVideo } = vi.hoisted(() => ({
  avisos: [] as ((e: { payload: unknown }) => void)[],
  miniaturasVideo: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_n: string, f: (e: { payload: unknown }) => void) => {
    avisos.push(f);
    return () => {};
  }),
}));
vi.mock("#lib/miniaturas-video/generador.ts", () => ({
  miniaturasVideoTrasImportar: miniaturasVideo,
}));

import { escucharImportacion, textoCopiadas } from "./importacion.svelte";

describe("escucharImportacion", () => {
  it("al acabar, aunque falle a medias, se piden las miniaturas de vídeo", () => {
    escucharImportacion();
    const avisar = (estado: string) =>
      avisos[0]({ payload: { estado, copiadas: 0, videos: 0 } });
    avisar("en_curso");
    expect(miniaturasVideo).not.toHaveBeenCalled();
    avisar("fallida");
    expect(miniaturasVideo).toHaveBeenCalledOnce();
  });
});

describe("textoCopiadas", () => {
  it("sin vídeos cuenta copiadas, como antes", () => {
    expect(textoCopiadas(0, 0)).toBe("0 copiadas");
    expect(textoCopiadas(12, 0)).toBe("12 copiadas");
  });

  it("con vídeos cuenta fotos y vídeos aparte", () => {
    expect(textoCopiadas(134, 14)).toBe("120 fotos y 14 vídeos copiados");
    expect(textoCopiadas(2, 1)).toBe("1 foto y 1 vídeo copiados");
  });

  it("solo vídeos", () => {
    expect(textoCopiadas(1, 1)).toBe("1 vídeo copiado");
    expect(textoCopiadas(3, 3)).toBe("3 vídeos copiados");
  });
});
