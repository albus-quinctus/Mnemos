import { describe, expect, it } from "vitest";
import {
  buscarFotogramaConImagen,
  crearGenerador,
  describirErrorVideo,
  esFotogramaVacio,
  esLiso,
  esTodoNegro,
  medidasMiniatura,
  momentoFotograma,
  momentosFotograma,
  type Fotograma,
} from "./generador";

describe("medidasMiniatura", () => {
  it("deja 360 px de alto y respeta la proporción", () => {
    expect(medidasMiniatura(1920, 1080)).toEqual({ ancho: 640, alto: 360 });
    expect(medidasMiniatura(1080, 1920)).toEqual({ ancho: 203, alto: 360 });
  });
  it("no amplía vídeos pequeños y limita los muy anchos", () => {
    expect(medidasMiniatura(320, 180)).toEqual({ ancho: 320, alto: 180 });
    expect(medidasMiniatura(6000, 400)).toEqual({ ancho: 1080, alto: 72 });
  });
  it("sin imagen, cero", () => {
    expect(medidasMiniatura(0, 0)).toEqual({ ancho: 0, alto: 0 });
  });
});

describe("momentoFotograma", () => {
  it("el segundo 1, o la mitad si el vídeo es corto", () => {
    expect(momentoFotograma(42)).toBe(1);
    expect(momentoFotograma(1)).toBe(0.5);
    expect(momentoFotograma(NaN)).toBe(0);
    expect(momentoFotograma(Infinity)).toBe(0);
  });
});

describe("crearGenerador", () => {
  function biblioteca(
    ids: number[],
    rotos: number[] = [],
    respaldo?: (id: number) => Promise<boolean>,
  ) {
    const sinMiniatura = new Set(ids);
    const guardadas: number[] = [];
    const fallidas: number[] = [];
    let pedidas = 0;
    const gen = crearGenerador({
      pendientes: async (limite) => {
        pedidas++;
        return [...sinMiniatura].slice(0, limite);
      },
      sacar: async (id) => {
        if (rotos.includes(id)) throw new Error("códec desconocido");
        return new Uint8Array([0xff, 0xd8, id]);
      },
      guardar: async (id) => {
        sinMiniatura.delete(id);
        guardadas.push(id);
      },
      fallida: async (id) => {
        fallidas.push(id);
      },
      respaldo: respaldo
        ? async (id) => {
            const hecho = await respaldo(id);
            if (hecho) sinMiniatura.delete(id);
            return hecho;
          }
        : undefined,
    });
    return { gen, guardadas, fallidas, pedidas: () => pedidas };
  }

  it("hace todas las que faltan, en lotes", async () => {
    const ids = Array.from({ length: 45 }, (_, i) => i + 1);
    const b = biblioteca(ids);
    await b.gen.arrancar();
    expect(b.guardadas).toEqual(ids);
    expect(b.fallidas).toEqual([]);
  });

  it("tras terminar, arrancar vuelve a pedir la lista y hace las nuevas", async () => {
    const nuevas: number[] = [];
    const guardadas: number[] = [];
    const gen = crearGenerador({
      pendientes: async () => nuevas.filter((id) => !guardadas.includes(id)),
      sacar: async () => new Uint8Array([0xff, 0xd8]),
      guardar: async (id) => void guardadas.push(id),
      fallida: async () => {},
    });
    await gen.arrancar();
    nuevas.push(5); // recién importado
    await gen.arrancar();
    expect(guardadas).toEqual([5]);
  });

  it("avisa de las que fallan y no se atasca con ellas", async () => {
    const rotos = Array.from({ length: 25 }, (_, i) => i + 1);
    const b = biblioteca([...rotos, 100], rotos);
    await b.gen.arrancar();
    expect(b.guardadas).toEqual([100]);
    expect(b.fallidas).toEqual(rotos);
    // Otra vuelta no las repite.
    await b.gen.arrancar();
    expect(b.fallidas).toEqual(rotos);
  });

  it("lo que la interfaz no puede lo intenta el núcleo con ffmpeg (spec 031)", async () => {
    const b = biblioteca([1, 2, 3], [1, 2], async (id) => {
      if (id === 2) throw new Error("ffmpeg ha fallado");
      return true;
    });
    await b.gen.arrancar();
    expect(b.guardadas).toEqual([3]);
    // El 1 lo hizo el respaldo; el 2 falló también con él.
    expect(b.fallidas).toEqual([2]);
  });

  it("si se arranca mientras trabaja, da otra vuelta al terminar", async () => {
    const b = biblioteca([1, 2]);
    const primera = b.gen.arrancar();
    void b.gen.arrancar();
    await primera;
    expect(b.guardadas).toEqual([1, 2]);
    expect(b.pedidas()).toBeGreaterThanOrEqual(3);
  });

  it("parado no hace nada más", async () => {
    const b = biblioteca([1, 2, 3]);
    b.gen.parar();
    await b.gen.arrancar();
    expect(b.guardadas).toEqual([]);
  });
});

describe("describirErrorVideo", () => {
  it("nombra el código y añade el mensaje del motor web", () => {
    expect(
      describirErrorVideo({ code: 4, message: "Unsupported source" }),
    ).toBe("MEDIA_ERR_SRC_NOT_SUPPORTED: Unsupported source");
    expect(describirErrorVideo({ code: 3, message: "" })).toBe(
      "MEDIA_ERR_DECODE",
    );
  });
  it("un código desconocido o sin error", () => {
    expect(describirErrorVideo({ code: 9, message: "" })).toBe("código 9");
    expect(describirErrorVideo(null)).toBe(
      "el motor web no puede leer este vídeo",
    );
  });
});

describe("esTodoNegro", () => {
  const pixel = (r: number, g: number, b: number, a = 255) => [r, g, b, a];
  it("negro, casi negro o sin pintar cuenta como negro", () => {
    expect(esTodoNegro([...pixel(0, 0, 0), ...pixel(5, 8, 3)])).toBe(true);
    expect(
      esTodoNegro([...pixel(200, 200, 200, 0), ...pixel(0, 0, 0, 0)]),
    ).toBe(true);
    expect(esTodoNegro([])).toBe(true);
  });
  it("un solo píxel con imagen basta", () => {
    expect(esTodoNegro([...pixel(0, 0, 0), ...pixel(0, 0, 40)])).toBe(false);
    expect(esTodoNegro([...pixel(9, 0, 0)])).toBe(false);
  });
});

/** Dibujo RGBA de `ancho`×`alto` con el color que dé `color(x, y)`. */
function dibujo(
  ancho: number,
  alto: number,
  color: (x: number, y: number) => [number, number, number],
): Uint8ClampedArray {
  const rgba = new Uint8ClampedArray(ancho * alto * 4);
  for (let y = 0; y < alto; y++)
    for (let x = 0; x < ancho; x++) {
      const i = (y * ancho + x) * 4;
      rgba.set([...color(x, y), 255], i);
    }
  return rgba;
}

/** Números pseudoaleatorios repetibles, para el ruido de las pruebas. */
function aleatorio(semilla: number): () => number {
  return () => {
    semilla = (semilla * 1103515245 + 12345) % 2147483648;
    return semilla / 2147483648;
  };
}

describe("esFotogramaVacio", () => {
  it("verde liso (un fotograma NV12 lleno de ceros) cuenta como vacío", () => {
    const verde = dibujo(64, 36, () => [0, 135, 0]);
    expect(esTodoNegro(verde)).toBe(false);
    expect(esLiso(verde)).toBe(true);
    expect(esFotogramaVacio(verde)).toBe(true);
  });
  it("gris liso, con o sin un poco de variación, cuenta como vacío", () => {
    expect(esFotogramaVacio(dibujo(64, 36, () => [128, 128, 128]))).toBe(true);
    const azar = aleatorio(1);
    const casi = dibujo(64, 36, () => {
      const v = 126 + Math.floor(azar() * 5);
      return [v, v, v];
    });
    expect(esFotogramaVacio(casi)).toBe(true);
  });
  it("negro o sin pintar cuenta como vacío", () => {
    expect(esFotogramaVacio(dibujo(64, 36, () => [0, 0, 0]))).toBe(true);
    expect(esFotogramaVacio(new Uint8ClampedArray(64 * 36 * 4))).toBe(true);
    expect(esFotogramaVacio([])).toBe(true);
  });
  it("un fotograma con imagen no", () => {
    const degradado = dibujo(64, 36, (x) => [x * 4, 80, 255 - x * 4]);
    expect(esFotogramaVacio(degradado)).toBe(false);
    const mitades = dibujo(64, 36, (x) =>
      x < 32 ? [30, 90, 200] : [200, 180, 40],
    );
    expect(esFotogramaVacio(mitades)).toBe(false);
  });
  it("un fotograma oscuro con ruido de compresión no", () => {
    const azar = aleatorio(7);
    const oscuro = dibujo(64, 36, () => {
      const v = 10 + Math.floor(azar() * 30);
      return [v, v + 2, v + 4];
    });
    expect(esFotogramaVacio(oscuro)).toBe(false);
  });
});

describe("momentosFotograma", () => {
  it("prueba el habitual, el 25 % y la mitad, sin repetir", () => {
    expect(momentosFotograma(20)).toEqual([1, 5, 10]);
    expect(momentosFotograma(4)).toEqual([1, 2]);
    expect(momentosFotograma(1)).toEqual([0.5, 0.25]);
  });
  it("sin duración, solo el principio", () => {
    expect(momentosFotograma(NaN)).toEqual([0]);
    expect(momentosFotograma(0)).toEqual([0]);
  });
});

describe("buscarFotogramaConImagen", () => {
  /** Vídeo falso que sale negro las primeras `negros` veces que se pinta. */
  function video(negros: number, conImagenSoloAlReproducir = false) {
    const pasos: string[] = [];
    let pintados = 0;
    let reproducido = false;
    const f: Fotograma = {
      ir: async (s) => void pasos.push(`ir ${s}`),
      esperarImagen: async () => void pasos.push("esperar"),
      reproducirUnMomento: async () => {
        reproducido = true;
        pasos.push("reproducir");
      },
      pintar: () => {
        pintados++;
        pasos.push("pintar");
        return conImagenSoloAlReproducir ? reproducido : pintados > negros;
      },
    };
    return { f, pasos };
  }

  it("si sale bien a la primera, no espera ni reintenta", async () => {
    const v = video(0);
    await buscarFotogramaConImagen([1, 5], v.f);
    expect(v.pasos).toEqual(["ir 1", "pintar"]);
  });

  it("un negro pasajero se arregla esperando al fotograma", async () => {
    const v = video(1);
    await buscarFotogramaConImagen([1, 5], v.f);
    expect(v.pasos).toEqual(["ir 1", "pintar", "esperar", "pintar"]);
  });

  it("si un momento es negro de verdad, prueba el siguiente", async () => {
    const v = video(3);
    await buscarFotogramaConImagen([1, 5], v.f);
    expect(v.pasos.filter((p) => p.startsWith("ir"))).toEqual(["ir 1", "ir 5"]);
    expect(v.pasos.at(-1)).toBe("pintar");
  });

  it("como último recurso, reproduce un instante", async () => {
    const v = video(0, true);
    await buscarFotogramaConImagen([1], v.f);
    expect(v.pasos.slice(-2)).toEqual(["reproducir", "pintar"]);
  });

  it("todo negro es un fallo, no una miniatura", async () => {
    const v = video(Infinity);
    await expect(buscarFotogramaConImagen([1, 2.5], v.f)).rejects.toThrow(
      "el fotograma sale negro o vacío (probados 1.0, 2.5 s y reproduciendo)",
    );
  });

  it("un primer dibujo liso se reintenta como uno negro", async () => {
    const verde = dibujo(16, 9, () => [0, 135, 0]);
    const imagen = dibujo(16, 9, (x) => [x * 15, 100, 200 - x * 10]);
    const dibujos = [verde, imagen];
    const pasos: string[] = [];
    let lienzo = verde;
    await buscarFotogramaConImagen([1, 5], {
      ir: async (s) => void pasos.push(`ir ${s}`),
      esperarImagen: async () => void pasos.push("esperar"),
      reproducirUnMomento: async () => void pasos.push("reproducir"),
      pintar: () => {
        pasos.push("pintar");
        lienzo = dibujos.shift() ?? imagen;
        return !esFotogramaVacio(lienzo);
      },
    });
    expect(pasos).toEqual(["ir 1", "pintar", "esperar", "pintar"]);
    expect(lienzo).toBe(imagen);
  });
});

describe("crearGenerador con fotogramas negros", () => {
  it("no guarda la negra y la vuelve a intentar en otra sesión", async () => {
    let negro = true;
    const guardadas: number[] = [];
    const fallidas: string[] = [];
    const deps = {
      pendientes: async () => (guardadas.includes(7) ? [] : [7]),
      sacar: async () => {
        if (negro) throw new Error("el fotograma sale negro");
        return new Uint8Array([0xff, 0xd8]);
      },
      guardar: async (id: number) => void guardadas.push(id),
      fallida: async (_id: number, motivo: string) =>
        void fallidas.push(motivo),
    };
    await crearGenerador(deps).arrancar();
    expect(guardadas).toEqual([]);
    expect(fallidas).toEqual(["el fotograma sale negro"]);
    // Siguiente sesión (biblioteca abierta de nuevo): ya sale con imagen.
    negro = false;
    await crearGenerador(deps).arrancar();
    expect(guardadas).toEqual([7]);
  });
});
