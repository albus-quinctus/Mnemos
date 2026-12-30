import { invoke } from "@tauri-apps/api/core";
import { visionadoDisponible } from "#lib/visionado.ts";
import { videoUrl } from "#lib/media.ts";

// Miniaturas de vídeo (spec 019). El núcleo no descodifica vídeo: la interfaz
// carga cada vídeo en un `<video>` oculto, va a un fotograma, lo pinta en un
// `<canvas>` y manda el JPEG al núcleo, que lo guarda como cualquier
// miniatura. Lo que el motor web no sabe reproducir tampoco tiene miniatura:
// la cuadrícula lo enseña con la genérica.

/** Medidas de las miniaturas, como las de `mnemos_imaging`. */
export const ALTO_MINIATURA = 360;
export const ANCHO_MAX_MINIATURA = 1080;
const CALIDAD = 0.8;
/** Un vídeo que no carga en este tiempo cuenta como fallido. */
const ESPERA_MS = 15_000;
/** Vídeos que se piden al núcleo de una vez. */
const LOTE = 20;

/** Tamaño de la miniatura: 360 px de alto (o menos si el vídeo es más bajo). */
export function medidasMiniatura(
  ancho: number,
  alto: number,
): { ancho: number; alto: number } {
  if (!(ancho > 0 && alto > 0)) return { ancho: 0, alto: 0 };
  const escala = Math.min(
    1,
    ALTO_MINIATURA / alto,
    ANCHO_MAX_MINIATURA / ancho,
  );
  return {
    ancho: Math.max(1, Math.round(ancho * escala)),
    alto: Math.max(1, Math.round(alto * escala)),
  };
}

/** Nombres de los códigos de `MediaError` del estándar HTML. */
const CODIGOS_ERROR_VIDEO: Record<number, string> = {
  1: "MEDIA_ERR_ABORTED",
  2: "MEDIA_ERR_NETWORK",
  3: "MEDIA_ERR_DECODE",
  4: "MEDIA_ERR_SRC_NOT_SUPPORTED",
};

/** Por qué el motor web no puede leer un vídeo, con el código y su mensaje. */
export function describirErrorVideo(
  error: Pick<MediaError, "code" | "message"> | null,
): string {
  if (!error) return "el motor web no puede leer este vídeo";
  const codigo = CODIGOS_ERROR_VIDEO[error.code] ?? `código ${error.code}`;
  return error.message ? `${codigo}: ${error.message}` : codigo;
}

/** Segundo del fotograma: el 1, o la mitad si dura menos de 2 s. */
export function momentoFotograma(duracion: number): number {
  if (!Number.isFinite(duracion) || duracion <= 0) return 0;
  return duracion < 2 ? duracion / 2 : 1;
}

function esperar(video: HTMLVideoElement, evento: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const limpiar = () => {
      clearTimeout(reloj);
      video.removeEventListener(evento, bien);
      video.removeEventListener("error", mal);
    };
    const bien = () => {
      limpiar();
      resolve();
    };
    const mal = () => {
      limpiar();
      reject(new Error(describirErrorVideo(video.error)));
    };
    const reloj = setTimeout(() => {
      limpiar();
      reject(new Error("el vídeo tarda demasiado en cargar"));
    }, ESPERA_MS);
    video.addEventListener(evento, bien);
    video.addEventListener("error", mal);
  });
}

/**
 * Brillo (0–255) por debajo del cual un píxel cuenta como negro. Deja pasar el
 * ruido de compresión de un fotograma oscuro, pero no un fotograma con imagen.
 */
const UMBRAL_NEGRO = 8;

/**
 * Si un dibujo RGBA (como el de `getImageData`) está todo negro o vacío. Un
 * lienzo en el que el motor web no ha llegado a pintar nada queda transparente,
 * y en JPEG sale negro: para la miniatura es lo mismo.
 */
export function esTodoNegro(
  rgba: ArrayLike<number>,
  umbral = UMBRAL_NEGRO,
): boolean {
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    if (rgba[i + 3] === 0) continue;
    if (rgba[i] > umbral || rgba[i + 1] > umbral || rgba[i + 2] > umbral)
      return false;
  }
  return true;
}

/**
 * Diferencia máxima (0–255) entre el píxel más claro y el más oscuro de cada
 * canal para que un fotograma cuente como liso. Un vídeo real, aunque sea de
 * una pared o de un cielo, tiene más variación que esto, y el ruido de
 * compresión de un fotograma oscuro también.
 */
const TOLERANCIA_LISO = 6;

/**
 * Si todos los píxeles opacos de un dibujo RGBA son casi del mismo color. Es
 * lo que sale cuando el motor web lee un fotograma que aún no está listo: con
 * VA-API, un HEVC 4K salía verde liso, que es un fotograma NV12 lleno de
 * ceros. Un dibujo sin ningún píxel opaco también cuenta como liso.
 */
export function esLiso(
  rgba: ArrayLike<number>,
  tolerancia = TOLERANCIA_LISO,
): boolean {
  const min = [255, 255, 255];
  const max = [0, 0, 0];
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    if (rgba[i + 3] === 0) continue;
    for (let c = 0; c < 3; c++) {
      const v = rgba[i + c];
      if (v < min[c]) min[c] = v;
      if (v > max[c]) max[c] = v;
      if (max[c] - min[c] > tolerancia) return false;
    }
  }
  return true;
}

/**
 * Si un dibujo RGBA no sirve como miniatura: todo negro, sin pintar o liso
 * (todo casi del mismo color).
 */
export function esFotogramaVacio(rgba: ArrayLike<number>): boolean {
  return esTodoNegro(rgba) || esLiso(rgba);
}

/**
 * Segundos que se prueban, en orden, si el fotograma sale negro o vacío: el habitual
 * y, si el vídeo dura, el 25 % y la mitad (por si empieza en negro de verdad).
 */
export function momentosFotograma(duracion: number): number[] {
  const momentos = [momentoFotograma(duracion)];
  if (Number.isFinite(duracion) && duracion > 0) {
    for (const parte of [0.25, 0.5]) {
      const s = duracion * parte;
      if (momentos.every((m) => Math.abs(m - s) > 0.2)) momentos.push(s);
    }
  }
  return momentos;
}

/** Lo que necesita `buscarFotogramaConImagen` del `<video>` y del lienzo. */
export interface Fotograma {
  /** Salta al segundo dado. */
  ir: (segundo: number) => Promise<void>;
  /** Espera a que el motor web tenga el fotograma listo para dibujar. */
  esperarImagen: () => Promise<void>;
  /** Reproduce un instante y vuelve a pausar. */
  reproducirUnMomento: () => Promise<void>;
  /** Dibuja el fotograma actual en el lienzo; `true` si tiene imagen. */
  pintar: () => boolean;
}

/** Veces que se vuelve a dibujar el mismo momento antes de pasar a otro. */
const INTENTOS_POR_MOMENTO = 3;

/**
 * Deja en el lienzo un fotograma con imagen. Si el motor web lo dibuja negro,
 * liso o no lo dibuja, se espera al fotograma, se reintenta, se prueba en
 * otros momentos y, al final, reproduciendo un instante. Si todo sale negro o
 * vacío, falla: una miniatura así no se guarda, para que se vuelva a intentar
 * en la siguiente sesión.
 */
export async function buscarFotogramaConImagen(
  momentos: number[],
  f: Fotograma,
): Promise<void> {
  for (const momento of momentos) {
    await f.ir(momento);
    for (let intento = 0; intento < INTENTOS_POR_MOMENTO; intento++) {
      if (intento > 0) await f.esperarImagen();
      if (f.pintar()) return;
    }
  }
  await f.reproducirUnMomento();
  if (f.pintar()) return;
  throw new Error(
    `el fotograma sale negro o vacío (probados ${momentos.map((m) => m.toFixed(1)).join(", ")} s y reproduciendo)`,
  );
}

/** Espera al siguiente fotograma que pinte el motor web, o un rato si no avisa. */
function siguienteFotograma(video: HTMLVideoElement): Promise<void> {
  return new Promise((resolve) => {
    const reloj = setTimeout(resolve, 250);
    const listo = () => {
      clearTimeout(reloj);
      resolve();
    };
    if ("requestVideoFrameCallback" in video)
      video.requestVideoFrameCallback(listo);
    else requestAnimationFrame(() => requestAnimationFrame(listo));
  });
}

/** Saca el fotograma del vídeo `id` como JPEG. Falla si no se puede leer. */
export async function sacarFotograma(id: number): Promise<Uint8Array> {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.preload = "auto";
  // Sin esto el `<canvas>` queda bloqueado y no se puede leer.
  video.crossOrigin = "anonymous";
  // WebKitGTK no descodifica fotogramas de un `<video>` que no está en la
  // página, y el lienzo sale negro: se pone en ella, de 1 px y casi
  // transparente, solo mientras se saca el fotograma.
  video.setAttribute("aria-hidden", "true");
  Object.assign(video.style, {
    position: "fixed",
    left: "0",
    top: "0",
    width: "1px",
    height: "1px",
    opacity: "0.01",
    pointerEvents: "none",
  });
  document.body.append(video);
  try {
    const cargado = esperar(video, "loadeddata");
    video.src = videoUrl(id);
    await cargado;
    // El motor web ya aplica el giro del vídeo a `videoWidth` y al dibujo.
    const { ancho, alto } = medidasMiniatura(
      video.videoWidth,
      video.videoHeight,
    );
    if (!ancho) throw new Error("el vídeo no tiene imagen");
    const lienzo = document.createElement("canvas");
    lienzo.width = ancho;
    lienzo.height = alto;
    const ctx = lienzo.getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("no se puede pintar el fotograma");
    await buscarFotogramaConImagen(momentosFotograma(video.duration), {
      ir: async (segundo) => {
        if (video.currentTime === segundo && video.readyState >= 2) return;
        const saltado = esperar(video, "seeked");
        video.currentTime = segundo;
        await saltado;
      },
      esperarImagen: () => siguienteFotograma(video),
      reproducirUnMomento: async () => {
        await video.play().catch(() => {});
        await siguienteFotograma(video);
        await siguienteFotograma(video);
        video.pause();
      },
      pintar: () => {
        ctx.clearRect(0, 0, ancho, alto);
        ctx.drawImage(video, 0, 0, ancho, alto);
        return !esFotogramaVacio(ctx.getImageData(0, 0, ancho, alto).data);
      },
    });
    const jpeg = await new Promise<Blob | null>((r) =>
      lienzo.toBlob(r, "image/jpeg", CALIDAD),
    );
    if (!jpeg) throw new Error("no se puede guardar el fotograma");
    return new Uint8Array(await jpeg.arrayBuffer());
  } finally {
    video.removeAttribute("src");
    video.load();
    video.remove();
  }
}

export interface Dependencias {
  pendientes: (limite: number) => Promise<number[]>;
  sacar: (id: number) => Promise<Uint8Array>;
  guardar: (id: number, jpeg: Uint8Array) => Promise<void>;
  fallida: (id: number, motivo: string) => Promise<void>;
  /**
   * Si la interfaz no puede, que la saque y guarde el núcleo con ffmpeg
   * (spec 031, solo en Windows). Devuelve si lo ha hecho.
   */
  respaldo?: (id: number) => Promise<boolean>;
}

/**
 * Generador de una biblioteca: hace las miniaturas que faltan de una en una.
 * `arrancar` se puede llamar cuando se quiera (al abrir, al importar): si ya
 * está en marcha, da otra vuelta al terminar. Los vídeos que fallan no se
 * vuelven a intentar en esta sesión.
 */
export function crearGenerador(deps: Dependencias) {
  const fallidas = new Set<number>();
  let enMarcha = false;
  let otraVuelta = false;
  let parado = false;

  async function vuelta(): Promise<void> {
    for (;;) {
      const ids = (await deps.pendientes(LOTE + fallidas.size)).filter(
        (id) => !fallidas.has(id),
      );
      if (ids.length === 0 || parado) return;
      for (const id of ids) {
        if (parado) return;
        try {
          await deps.guardar(id, await deps.sacar(id));
        } catch (e) {
          if (await (deps.respaldo?.(id) ?? Promise.resolve(false)).catch(() => false)) continue;
          fallidas.add(id);
          await deps
            .fallida(id, e instanceof Error ? e.message : String(e))
            .catch(() => {});
        }
      }
    }
  }

  return {
    async arrancar(): Promise<void> {
      if (parado) return;
      if (enMarcha) {
        otraVuelta = true;
        return;
      }
      enMarcha = true;
      try {
        do {
          otraVuelta = false;
          await vuelta();
        } while (otraVuelta && !parado);
      } catch {
        // Biblioteca cerrada o disco quitado: se reintenta al volver a abrir.
      } finally {
        enMarcha = false;
      }
    },
    parar(): void {
      parado = true;
    },
    fallidas,
  };
}

const deTauri: Dependencias = {
  pendientes: (limite) => invoke("miniaturas_video_pendientes", { limite }),
  sacar: sacarFotograma,
  guardar: (id, jpeg) =>
    invoke("guardar_miniatura_video", jpeg, { headers: { id: String(id) } }),
  fallida: (id, motivo) => invoke("miniatura_video_fallida", { id, motivo }),
  respaldo: async (id) => {
    if (!(await visionadoDisponible())) return false;
    await invoke("miniatura_con_ffmpeg", { id });
    return true;
  },
};

let actual: ReturnType<typeof crearGenerador> | null = null;

/** Empieza de cero con la biblioteca que se acaba de abrir. */
export function miniaturasVideoAlAbrir(): void {
  actual?.parar();
  actual = crearGenerador(deTauri);
  void actual.arrancar();
}

/** Tras importar vídeos nuevos. */
export function miniaturasVideoTrasImportar(): void {
  void actual?.arrancar();
}
