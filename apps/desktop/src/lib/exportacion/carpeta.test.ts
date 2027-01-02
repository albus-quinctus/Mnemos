import { describe, expect, it, vi } from "vitest";
import { carpetaPropuesta } from "./carpeta";

describe("carpeta propuesta al guardar o exportar", () => {
  it("la última usada, sin preguntar por la de por defecto", async () => {
    const porDefecto = vi.fn(async () => "/home/ana/Imágenes");
    expect(await carpetaPropuesta("/media/FOTOS/para-ana", porDefecto)).toBe("/media/FOTOS/para-ana");
    expect(porDefecto).not.toHaveBeenCalled();
  });

  it("la primera vez, la de por defecto", async () => {
    expect(await carpetaPropuesta(undefined, async () => "/home/ana/Imágenes")).toBe("/home/ana/Imágenes");
  });

  it("si no hay ninguna o falla, no propone carpeta", async () => {
    expect(await carpetaPropuesta(undefined, async () => null)).toBeUndefined();
    expect(await carpetaPropuesta(undefined, async () => Promise.reject("fallo"))).toBeUndefined();
  });
});
