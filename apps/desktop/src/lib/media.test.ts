import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (ruta: string, protocolo: string) => `${protocolo}://localhost/${ruta}`,
}));

import { fotoUrl, miniaturaUrl, movimientoUrl, originalUrl, videoUrl, visionadoUrl } from "./media";

const BASE = "http://127.0.0.1:41234/0123456789abcdef0123456789abcdef";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("URLs de medios (decisión 013)", () => {
  it("con el servidor local, los vídeos y clips van por él", () => {
    vi.stubGlobal("window", { __MNEMOS_MEDIOS__: BASE });
    expect(videoUrl(7)).toBe(`${BASE}/video/7`);
    expect(movimientoUrl(9)).toBe(`${BASE}/movimiento/9`);
    expect(visionadoUrl(4)).toBe(`${BASE}/visionado/4`);
  });

  it("las imágenes siguen por mnemos://", () => {
    vi.stubGlobal("window", { __MNEMOS_MEDIOS__: BASE });
    expect(miniaturaUrl(1)).toBe("mnemos://localhost/miniatura/1");
    expect(fotoUrl(1, 3)).toBe("mnemos://localhost/foto/1?e=3");
    expect(originalUrl(1)).toBe("mnemos://localhost/original/1");
  });

  it("sin servidor, los vídeos vuelven a mnemos://", () => {
    vi.stubGlobal("window", {});
    expect(videoUrl(7)).toBe("mnemos://localhost/video/7");
    expect(movimientoUrl(9)).toBe("mnemos://localhost/movimiento/9");
  });
});

describe("URLs de imágenes con edición (spec 009)", () => {
  it("la versión editada y los cambios de la sesión cambian la URL", () => {
    expect(fotoUrl(1)).toBe("mnemos://localhost/foto/1");
    expect(fotoUrl(1, null, 0)).toBe("mnemos://localhost/foto/1");
    expect(fotoUrl(1, 2, 1)).toBe("mnemos://localhost/foto/1?e=2&v=1");
    expect(fotoUrl(1, null, 1)).toBe("mnemos://localhost/foto/1?v=1");
    expect(miniaturaUrl(4, 2)).toBe("mnemos://localhost/miniatura/4?e=2");
    expect(miniaturaUrl(4, undefined, 3)).toBe("mnemos://localhost/miniatura/4?v=3");
  });
});
