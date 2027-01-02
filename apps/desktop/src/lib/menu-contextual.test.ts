import { describe, expect, it } from "vitest";
import { campoDeTexto, entradas } from "./menu-contextual";

const campo = { value: "playa", selectionStart: 0, selectionEnd: 0, readOnly: false, type: "text" };
const activas = (c: Partial<typeof campo>) =>
  entradas({ ...campo, ...c })
    .filter((e) => e.activa)
    .map((e) => e.accion);

describe("campoDeTexto", () => {
  it("devuelve el campo del clic o nada", () => {
    const input = {};
    expect(campoDeTexto({ closest: () => input })).toBe(input);
    expect(campoDeTexto({ closest: () => null })).toBeNull();
    expect(campoDeTexto(null)).toBeNull();
  });
});

describe("entradas", () => {
  it("sin selección solo pega y selecciona", () => {
    expect(activas({})).toEqual(["pegar", "todo"]);
  });

  it("con selección también corta y copia", () => {
    expect(activas({ selectionEnd: 3 })).toEqual(["cortar", "copiar", "pegar", "todo"]);
  });

  it("en solo lectura no cambia el texto", () => {
    expect(activas({ selectionEnd: 3, readOnly: true })).toEqual(["copiar", "todo"]);
  });

  it("no copia una contraseña", () => {
    expect(activas({ selectionEnd: 3, type: "password" })).toEqual(["pegar", "todo"]);
  });

  it("con el campo vacío solo pega", () => {
    expect(activas({ value: "" })).toEqual(["pegar"]);
  });
});
