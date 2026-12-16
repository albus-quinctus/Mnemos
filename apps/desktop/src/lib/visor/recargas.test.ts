import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (ruta: string, protocolo: string) =>
    `${protocolo}://localhost/${ruta}`,
}));

import { fotoUrl } from "#lib/media.ts";
import {
  anotarRecarga,
  olvidarRecargas,
  recargaDe,
} from "./recargas.svelte.ts";

afterEach(() => olvidarRecargas());

describe("cambios de lo que se ve de una foto (spec 009)", () => {
  it("sin cambios, la cuenta es 0", () => {
    expect(recargaDe(5)).toBe(0);
  });

  it("cada cambio sube la cuenta de esa foto y no la de otras", () => {
    anotarRecarga(5);
    anotarRecarga(5);
    anotarRecarga(6);
    expect(recargaDe(5)).toBe(2);
    expect(recargaDe(6)).toBe(1);
    expect(recargaDe(7)).toBe(0);
  });

  it("al volver a abrir el visor tras editar, la URL no es la de antes", () => {
    // Primera vez en el visor: la foto sin editar.
    const antes = fotoUrl(5, null, recargaDe(5));
    // Se guarda la edición en el visor y se cierra; la cuenta vive fuera de él.
    anotarRecarga(5);
    // Se vuelve a abrir con los datos de la vista aún sin recargar...
    expect(fotoUrl(5, null, recargaDe(5))).not.toBe(antes);
    // ...o ya recargados, con la versión editada.
    expect(fotoUrl(5, 1, recargaDe(5))).not.toBe(antes);
  });
});
