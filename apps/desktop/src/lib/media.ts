import { convertFileSrc } from "@tauri-apps/api/core";

// URLs del protocolo `mnemos://` (spec 002). Siempre por id, nunca por ruta.
// `convertFileSrc` elige la forma de cada sistema: `mnemos://localhost/...`
// o, en Windows, `http://mnemos.localhost/...`.

// `version` cambia la URL tras guardar una edición (spec 009), para que el
// motor web no reutilice la imagen que ya tiene en memoria.
const conVersion = (url: string, version?: number) => (version ? `${url}?v=${version}` : url);

export function miniaturaUrl(id: number, version?: number): string {
  return conVersion(convertFileSrc(`miniatura/${id}`, "mnemos"), version);
}

export function fotoUrl(id: number, version?: number): string {
  return conVersion(convertFileSrc(`foto/${id}`, "mnemos"), version);
}

declare global {
  interface Window {
    /** Base del servidor local de vídeos (decisión 013), si ha arrancado. */
    __MNEMOS_MEDIOS__?: string;
  }
}

// Los vídeos y los clips van por el servidor local `http://127.0.0.1:<puerto>/<clave>`
// (decisión 013): el motor web de Linux no reproduce vídeos de `mnemos://`.
// Si el servidor no ha arrancado, se intenta por `mnemos://`.
function medioUrl(ruta: string): string {
  const base = typeof window === "undefined" ? undefined : window.__MNEMOS_MEDIOS__;
  return base ? `${base}/${ruta}` : convertFileSrc(ruta, "mnemos");
}

/** El vídeo tal cual, por trozos (spec 019). */
export function videoUrl(id: number): string {
  return medioUrl(`video/${id}`);
}

/** La foto sin la edición, sobre la que trabaja el editor. */
export function originalUrl(id: number): string {
  return convertFileSrc(`original/${id}`, "mnemos");
}

/** El clip incrustado de una foto con movimiento (spec 025); el vídeo emparejado va por `videoUrl`. */
export function movimientoUrl(id: number): string {
  return medioUrl(`movimiento/${id}`);
}
