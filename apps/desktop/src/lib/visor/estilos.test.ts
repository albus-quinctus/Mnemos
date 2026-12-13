// @ts-expect-error sin el paquete @types/node (como en vite.config.js)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// El visor es oscuro en los dos modos (decisión 003): sus estilos no pueden
// depender de los tokens que cambian con el tema, o en tema claro saldrían
// colores pensados para fondo claro sobre el fondo casi negro del visor.
const leer = (ruta: string): string => readFileSync(new URL(ruta, import.meta.url), "utf8");
const tokens = leer("../estilos/tokens.css");
const visor = leer("./Visor.svelte");
const estilo = visor.slice(visor.indexOf("<style>"));

const bloque = (selector: RegExp) => tokens.match(selector)?.[1] ?? "";
const oscuro = bloque(/:root\[data-tema="oscuro"\]\s*\{([^}]*)\}/);
const raiz = bloque(/:root\s*\{([^}]*)\}/);
const valor = (css: string, nombre: string) =>
  css.match(new RegExp(`${nombre}:\\s*([^;]+);`))?.[1].trim();

describe("estilos del visor", () => {
  it("--visor-acento es el acento del tema oscuro, igual en los dos modos", () => {
    expect(valor(oscuro, "--acento")).toBeDefined();
    expect(valor(raiz, "--visor-acento")).toBe(valor(oscuro, "--acento"));
    expect(valor(raiz, "--visor-acento-texto")).toBe(valor(oscuro, "--acento-texto"));
    expect(oscuro).not.toContain("--visor-");
  });

  it("no usa ningún token que cambie con el tema", () => {
    const delTema = [...oscuro.matchAll(/(--[\w-]+):/g)].map(([, nombre]) => nombre);
    expect(delTema).toContain("--acento");
    for (const nombre of delTema) {
      expect(estilo, `${nombre} en Visor.svelte`).not.toMatch(new RegExp(`var\\(${nombre}\\)`));
    }
  });

  it("los controles nativos (casillas, barras de desplazamiento) salen oscuros", () => {
    expect(estilo).toMatch(/\n {2}\.visor\s*\{[^}]*color-scheme:\s*dark;/);
  });

  it("la casilla «Incluir el movimiento» usa el acento del visor", () => {
    expect(estilo).toMatch(/\.casilla-menu input\s*\{[^}]*accent-color:\s*var\(--visor-acento\)/);
  });

  it("el anillo de foco de todos sus controles usa el acento del visor", () => {
    expect(estilo).toMatch(
      /\.visor :global\(:focus-visible\)\s*\{[^}]*outline-color:\s*var\(--visor-acento\)/,
    );
  });
});

// El visor, y el editor, las etiquetas de la foto y la tira de la pila que se
// abren sobre él, solo usan los tokens del visor, sin colores fijos, para que
// cambien todos a la vez.
describe.each([
  ["Visor.svelte", "./Visor.svelte"],
  ["TiraPila.svelte", "../pilas/TiraPila.svelte"],
  ["Editor.svelte", "../editor/Editor.svelte"],
  ["EtiquetasFoto.svelte", "../etiquetas/EtiquetasFoto.svelte"],
])("estilos de %s", (nombre, ruta) => {
  const fuente = leer(ruta);
  const css = fuente.slice(fuente.indexOf("<style>"));

  it("no tiene colores fijos", () => {
    expect(css).toContain("var(--visor-");
    expect(css, nombre).not.toMatch(/#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?)\(/i);
  });

  it("no usa ningún token que cambie con el tema", () => {
    for (const [, token] of oscuro.matchAll(/(--[\w-]+):/g)) {
      expect(css, `${token} en ${nombre}`).not.toMatch(new RegExp(`var\\(${token}\\)`));
    }
  });

  it("solo usa tokens --visor-* definidos", () => {
    for (const [, token] of css.matchAll(/var\((--visor-[\w-]+)\)/g)) {
      expect(valor(raiz, token), token).toBeDefined();
    }
  });
});
