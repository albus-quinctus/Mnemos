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
 * de un `<video>`. `alPedirPlay` recibe la promesa de cada `play()` que se
 * pide, para que el vigilante compruebe que de verdad arranca.
 */
export function seguirTrasTerminar(alPedirPlay?: (promesa: Promise<void>) => void) {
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
        const promesa = video.play();
        alPedirPlay?.(promesa);
        void promesa.catch(() => {});
      }
    },
  };
}

/** Lo que mira el vigilante de un `<video>`. */
export type VideoVigilado = Pick<
  HTMLVideoElement,
  "paused" | "ended" | "seeking" | "currentTime" | "duration" | "readyState" | "networkState"
>;

export const VIGILANTE = {
  /** Cada cuánto se mira el vídeo. */
  cadaMs: 1000,
  /** Tiempo parado (reproduciendo, o en pausa tras pedir `play()`) que cuenta como atasco. */
  atascoMs: 4000,
  /** Reaperturas seguidas sin que avance antes de rendirse. */
  reintentos: 2,
  /** A menos de esto del final, el vídeo cuenta como terminado: no se reabre. */
  finalS: 1,
};

/** Lo que devuelve `vigilarAtascos`. */
export interface Vigilante {
  /** Para el vigilante. */
  parar(): void;
  /** Se ha pedido `play()` (no el usuario): debe arrancar en `atascoMs`. */
  arranque(promesa: Promise<void>): void;
  /** Manejador de `onpause` del `<video>`. */
  alPausar(): void;
}

/**
 * Vigila que un vídeo que se está reproduciendo avance.
 *
 * Con el GStreamer antiguo de la AppImage, un vídeo grande puede quedarse
 * parado tras un salto: sigue «reproduciendo», el tiempo no avanza y ni la
 * pausa ni otro salto lo sacan; cerrarlo y abrirlo sí. También puede quedarse
 * en pausa aunque se le haya pedido `play()`. Cuenta como atasco:
 *
 * - `currentTime` no cambia en `atascoMs` sin estar en pausa ni terminado;
 * - tras un `play()` pedido por el visor (`arranque`), sigue en pausa en
 *   `atascoMs` o el `play()` se rechaza, sin que el usuario haya pausado.
 *
 * Entonces se llama a `reabrir` con el punto en el que estaba. A menos de
 * `finalS` del final no se hace nada: es que ha terminado. Tras `reintentos`
 * reaperturas sin que el vídeo avance, se llama a `rendirse` y se deja de
 * vigilar.
 *
 * `video` da el elemento de ahora (cambia al reabrir), o `null`.
 */
export function vigilarAtascos(
  video: () => VideoVigilado | null,
  avisos: {
    reabrir: (segundos: number, estado: string) => void;
    rendirse: (estado: string) => void;
  },
  opciones = VIGILANTE,
): Vigilante {
  let ultimo = -1;
  let parado = 0;
  let seguidos = 0;
  let detenido = false;
  // `play()` pedido por el visor que aún no se ha visto avanzar.
  let pedido: { elemento: VideoVigilado; desde: number; rechazado: boolean } | null = null;

  const alFinal = (v: VideoVigilado) =>
    v.ended || (Number.isFinite(v.duration) && v.duration - v.currentTime < opciones.finalS);

  function atasco(v: VideoVigilado, motivo: string) {
    const estado =
      `${motivo} en ${v.currentTime.toFixed(2)} s, readyState ${v.readyState}, ` +
      `networkState ${v.networkState}${v.seeking ? ", buscando" : ""}`;
    ultimo = -1;
    parado = 0;
    pedido = null;
    if (seguidos >= opciones.reintentos) {
      parar();
      avisos.rendirse(estado);
      return;
    }
    seguidos++;
    avisos.reabrir(v.currentTime, estado);
  }

  function mirar() {
    const v = video();
    if (!v || alFinal(v)) {
      ultimo = -1;
      parado = 0;
      pedido = null;
      return;
    }
    if (pedido && pedido.elemento !== v) pedido = null;
    if (v.paused) {
      ultimo = -1;
      if (!pedido) {
        parado = 0;
        return;
      }
      parado += opciones.cadaMs;
      if (pedido.rechazado) atasco(v, "play() rechazado");
      else if (parado >= opciones.atascoMs) atasco(v, "en pausa tras pedir play()");
      return;
    }
    if (v.currentTime !== ultimo) {
      // Se mueve. Solo cuenta como avance el paso normal de la reproducción,
      // no un salto (al reabrir, el vídeo salta al punto en que estaba).
      const paso = v.currentTime - ultimo;
      if (ultimo >= 0 && !v.seeking && paso > 0 && paso <= (2 * opciones.cadaMs) / 1000) {
        seguidos = 0;
        pedido = null;
      }
      ultimo = v.currentTime;
      parado = 0;
      return;
    }
    parado += opciones.cadaMs;
    if (parado >= opciones.atascoMs) atasco(v, "atascado");
  }

  const reloj = setInterval(mirar, opciones.cadaMs);
  function parar() {
    detenido = true;
    clearInterval(reloj);
  }

  return {
    parar,
    arranque(promesa) {
      const v = video();
      if (!v || detenido) return;
      const este = { elemento: v, desde: v.currentTime, rechazado: false };
      pedido = este;
      ultimo = -1;
      parado = 0;
      promesa.catch(() => {
        if (pedido === este) este.rechazado = true;
      });
    },
    alPausar() {
      // Una pausa tras haber avanzado desde el `play()` es del usuario: se
      // respeta. Sin avance, puede ser el propio atasco y se sigue mirando.
      const v = video();
      if (pedido && v && Math.abs(v.currentTime - pedido.desde) > 0.25) pedido = null;
    },
  };
}

/** Escribe en el registro de errores con `MNEMOS_REGISTRO_VIDEO`; si no, nada. */
export function registrarVideo(id: number, mensaje: string) {
  invoke("registro_video_visor", { id, mensaje }).catch(() => {});
}
