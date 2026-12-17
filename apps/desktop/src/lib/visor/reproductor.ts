// Reproductor de vídeo del visor (spec 019): volumen y silencio que se
// recuerdan durante la sesión, y teclas propias.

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
