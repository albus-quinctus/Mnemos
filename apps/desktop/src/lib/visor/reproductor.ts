// Reproductor de vídeo del visor (spec 019): volumen y silencio que se
// recuerdan durante la sesión, teclas propias y vigilante de atascos.

import { invoke } from "@tauri-apps/api/core";

export const sonido = { volumen: 1, silencio: false };

/** Segundos que salta `Mayús` + flecha. */
export const SALTO_S = 5;

/** Qué hace una tecla con el vídeo, o `null` si no es suya. */
export function accionVideo(
  e: Pick<KeyboardEvent, "key" | "shiftKey">,
): "alternar" | "silenciar" | "atras" | "adelante" | null {
  if (e.key === " ") return "alternar";
  if ((e.key === "m" || e.key === "M") && !e.shiftKey) return "silenciar";
  if (e.shiftKey && e.key === "ArrowLeft") return "atras";
  if (e.shiftKey && e.key === "ArrowRight") return "adelante";
  return null;
}

/** Aplica la acción al `<video>`. */
export function aplicarAccion(video: HTMLVideoElement, accion: ReturnType<typeof accionVideo>) {
  switch (accion) {
    case "alternar":
      if (video.paused) void video.play().catch(() => {});
      else video.pause();
      break;
    case "silenciar":
      video.muted = !video.muted;
      break;
    case "atras":
      video.currentTime = Math.max(0, video.currentTime - SALTO_S);
      break;
    case "adelante":
      video.currentTime = Math.min(video.duration || Infinity, video.currentTime + SALTO_S);
      break;
  }
}

/**
 * Sigue reproduciendo al saltar en un vídeo que había terminado solo.
 *
 * Al llegar al final el motor web deja el vídeo en pausa; si luego se salta
 * a otro punto (barra nativa o `Mayús` + flecha) se quedaría parado ahí. Esto
 * lo arranca de nuevo, pero solo si terminó reproduciendo: un vídeo que el
 * usuario pausó a mano sigue en pausa aunque salte.
 *
 * Devuelve los manejadores para `onplay`, `onpause`, `onended` y `onseeked`
 * de un `<video>`.
 */
export function seguirTrasTerminar() {
  // ¿Se estaba reproduciendo? (no basta con `paused`: al terminar ya es true)
  let reproduciendo = false;
  // Terminó reproduciendo y aún no ha vuelto a arrancar.
  let terminado = false;
  return {
    alReproducir() {
      reproduciendo = true;
      terminado = false;
    },
    alPausar(video: HTMLVideoElement) {
      // La pausa que llega por terminar trae `ended`; la del usuario, no.
      if (!video.ended) {
        reproduciendo = false;
        terminado = false;
      }
    },
    alTerminar() {
      terminado = reproduciendo;
      reproduciendo = false;
    },
    alSaltar(video: HTMLVideoElement) {
      // Saltar al final mismo no lo arranca: volvería a empezar desde 0.
      if (terminado && video.paused && !video.ended) {
        terminado = false;
        void video.play().catch(() => {});
      }
    },
  };
}

/** Lo que mira el vigilante de un `<video>`. */
export type VideoVigilado = Pick<
  HTMLVideoElement,
  "paused" | "ended" | "seeking" | "currentTime" | "readyState" | "networkState"
>;

export const VIGILANTE = {
  /** Cada cuánto se mira el vídeo. */
  cadaMs: 1000,
  /** Tiempo parado reproduciendo que cuenta como atasco. */
  atascoMs: 4000,
  /** Reaperturas seguidas sin que avance antes de rendirse. */
  reintentos: 2,
};

/**
 * Vigila que un vídeo que se está reproduciendo avance.
 *
 * Con el GStreamer antiguo de la AppImage, un vídeo grande puede quedarse
 * parado tras un salto: sigue «reproduciendo», el tiempo no avanza y ni la
 * pausa ni otro salto lo sacan; cerrarlo y abrirlo sí. Si `currentTime` no
 * cambia en `atascoMs` mientras no está en pausa ni terminado, se llama a
 * `reabrir` con el punto en el que estaba. Tras `reintentos` reaperturas sin
 * que el vídeo avance, se llama a `rendirse` y se deja de vigilar.
 *
 * `video` da el elemento de ahora (cambia al reabrir), o `null`. Devuelve la
 * función que para el vigilante.
 */
export function vigilarAtascos(
  video: () => VideoVigilado | null,
  avisos: {
    reabrir: (segundos: number, estado: string) => void;
    rendirse: (estado: string) => void;
  },
  opciones = VIGILANTE,
): () => void {
  let ultimo = -1;
  let parado = 0;
  let seguidos = 0;
  const reloj = setInterval(() => {
    const v = video();
    if (!v || v.paused || v.ended) {
      ultimo = -1;
      parado = 0;
      return;
    }
    if (v.currentTime !== ultimo) {
      // Se mueve. Solo cuenta como avance el paso normal de la reproducción,
      // no un salto (al reabrir, el vídeo salta al punto en que estaba).
      const paso = v.currentTime - ultimo;
      if (ultimo >= 0 && !v.seeking && paso > 0 && paso <= (2 * opciones.cadaMs) / 1000) {
        seguidos = 0;
      }
      ultimo = v.currentTime;
      parado = 0;
      return;
    }
    parado += opciones.cadaMs;
    if (parado < opciones.atascoMs) return;
    const estado =
      `en ${v.currentTime.toFixed(2)} s, readyState ${v.readyState}, ` +
      `networkState ${v.networkState}${v.seeking ? ", buscando" : ""}`;
    ultimo = -1;
    parado = 0;
    if (seguidos >= opciones.reintentos) {
      clearInterval(reloj);
      avisos.rendirse(estado);
      return;
    }
    seguidos++;
    avisos.reabrir(v.currentTime, estado);
  }, opciones.cadaMs);
  return () => clearInterval(reloj);
}

/** Escribe en el registro de errores con `MNEMOS_REGISTRO_VIDEO`; si no, nada. */
export function registrarVideo(id: number, mensaje: string) {
  invoke("registro_video_visor", { id, mensaje }).catch(() => {});
}
