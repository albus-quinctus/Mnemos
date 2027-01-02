// El menú contextual del motor web sale en inglés y no aporta nada a la app:
// solo se deja donde sirve para editar texto, y en desarrollo (inspector).

/** Lo mínimo del destino del clic, para poder probarlo sin DOM. */
interface Destino {
  isContentEditable?: boolean;
  closest?: (selector: string) => unknown;
}

const CAMPOS = "input, textarea, select";

/** ¿Hay que impedir el menú nativo sobre este destino? */
export function bloquearMenuNativo(destino: EventTarget | Destino | null, dev: boolean): boolean {
  if (dev) return false;
  const d = destino as Destino | null;
  if (d?.isContentEditable) return false;
  return !d?.closest?.(CAMPOS);
}
