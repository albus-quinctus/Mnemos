import { describe, expect, it } from "vitest";
import { nombreTipo, textoDePilas, textoFotos, textoPilas } from "./pilas";

describe("textos de pilas", () => {
  it("dice de dónde salió cada pila", () => {
    expect(nombreTipo("raw_jpeg")).toBe("RAW + JPEG");
    expect(nombreTipo("editada")).toBe("Editada");
    expect(nombreTipo("rafaga")).toBe("Ráfaga");
    expect(nombreTipo("manual")).toBe("Pila");
  });

  it("cuenta fotos y pilas en singular y plural", () => {
    expect(textoFotos(1)).toBe("1 foto");
    expect(textoFotos(7)).toBe("7 fotos");
    expect(textoPilas(1)).toBe("1 pila");
    expect(textoPilas(2)).toBe("2 pilas");
  });

  it("redacta los avisos de las acciones sobre pilas", () => {
    expect(textoDePilas(1, 3, "archivada")).toBe("Pila de 3 fotos archivada");
    expect(textoDePilas(2, 7, "enviada", " a la Papelera")).toBe(
      "2 pilas (7 fotos) enviadas a la Papelera",
    );
  });
});
