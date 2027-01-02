// El menú contextual del motor web es distinto en cada sistema (spec 032): en
// los campos de texto lo cambia el menú propio y en el resto no sale ninguno,
// salvo en desarrollo (inspector).

/** Lo mínimo del destino del clic, para poder probarlo sin DOM. */
interface Destino {
  closest?: (selector: string) => unknown;
}

const CAMPOS =
  'textarea, input:not([type]), input[type="text"], input[type="search"], input[type="url"], input[type="password"]';

/** El campo de texto del clic, o `null` si no es uno. */
export function campoDeTexto(destino: EventTarget | Destino | null): HTMLInputElement | HTMLTextAreaElement | null {
  const d = destino as Destino | null;
  return (d?.closest?.(CAMPOS) ?? null) as HTMLInputElement | HTMLTextAreaElement | null;
}

export type Accion = "cortar" | "copiar" | "pegar" | "todo";

/** Las entradas del menú y cuáles se pueden usar en este campo. */
export function entradas(campo: {
  value: string;
  selectionStart: number | null;
  selectionEnd: number | null;
  readOnly: boolean;
  type: string;
}): { accion: Accion; nombre: string; activa: boolean }[] {
  // De una contraseña no se copia.
  const hay = campo.selectionStart !== campo.selectionEnd && campo.type !== "password";
  return [
    { accion: "cortar", nombre: "Cortar", activa: hay && !campo.readOnly },
    { accion: "copiar", nombre: "Copiar", activa: hay },
    { accion: "pegar", nombre: "Pegar", activa: !campo.readOnly },
    { accion: "todo", nombre: "Seleccionar todo", activa: campo.value !== "" },
  ];
}
