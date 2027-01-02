import { describe, expect, it } from "vitest";
import { bloquearMenuNativo } from "./menu-contextual";

function destino({ editable = false, dentroDe = "" } = {}) {
  return {
    isContentEditable: editable,
    closest: (selector: string) =>
      selector.split(", ").includes(dentroDe) ? { tagName: dentroDe } : null,
  };
}

describe("bloquearMenuNativo", () => {
  it("bloquea fuera de los campos de texto", () => {
    expect(bloquearMenuNativo(destino(), false)).toBe(true);
    expect(bloquearMenuNativo(destino({ dentroDe: "button" }), false)).toBe(true);
    expect(bloquearMenuNativo(null, false)).toBe(true);
  });

  it("lo deja en los campos de texto y en lo editable", () => {
    for (const dentroDe of ["input", "textarea", "select"])
      expect(bloquearMenuNativo(destino({ dentroDe }), false)).toBe(false);
    expect(bloquearMenuNativo(destino({ editable: true }), false)).toBe(false);
  });

  it("en desarrollo no bloquea nunca", () => {
    expect(bloquearMenuNativo(destino(), true)).toBe(false);
  });
});
