import { convertFileSrc } from "@tauri-apps/api/core";

// URLs del protocolo `mnemos://` (spec 002). Siempre por id, nunca por ruta.
// `convertFileSrc` elige la forma de cada sistema: `mnemos://localhost/...`
// o, en Windows, `http://mnemos.localhost/...`.

// La URL de una imagen lleva lo que cambia lo que se ve, para que el motor web
// no reutilice la que ya tiene en memoria (spec 009):
// - `edicion`: la versión editada que se ve (`e=`), según la biblioteca.
// - `recarga`: cuántas veces se ha cambiado en esta sesión de la aplicación
//   (`v=`), porque los datos que trae la vista pueden ir por detrás.
function conVersion(url: string, edicion?: number | null, recarga?: number): string {
  const parametros = [
    edicion != null ? `e=${edicion}` : null,
    recarga ? `v=${recarga}` : null,
  ].filter((p) => p !== null);
  return parametros.length ? `${url}?${parametros.join("&")}` : url;
}

export function miniaturaUrl(id: number, edicion?: number | null, recarga?: number): string {
  return conVersion(convertFileSrc(`miniatura/${id}`, "mnemos"), edicion, recarga);
}

export function fotoUrl(id: number, edicion?: number | null, recarga?: number): string {
  return conVersion(convertFileSrc(`foto/${id}`, "mnemos"), edicion, recarga);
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

/** La copia de visionado de un vídeo (spec 031), por el mismo camino que el vídeo. */
export function visionadoUrl(id: number): string {
  return medioUrl(`visionado/${id}`);
}

/** La foto sin la edición, sobre la que trabaja el editor. */
export function originalUrl(id: number): string {
  return convertFileSrc(`original/${id}`, "mnemos");
}

/** El clip incrustado de una foto con movimiento (spec 025); el vídeo emparejado va por `videoUrl`. */
export function movimientoUrl(id: number): string {
  return medioUrl(`movimiento/${id}`);
}
