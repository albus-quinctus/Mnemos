import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  accionVideo,
  aplicarAccion,
  seguirTrasTerminar,
  vigilarAtascos,
  type VideoVigilado,
} from "./reproductor";

describe("accionVideo", () => {
  it("reconoce las teclas del vídeo", () => {
    expect(accionVideo({ key: " ", shiftKey: false })).toBe("alternar");
    expect(accionVideo({ key: "m", shiftKey: false })).toBe("silenciar");
    expect(accionVideo({ key: "ArrowLeft", shiftKey: true })).toBe("atras");
    expect(accionVideo({ key: "ArrowRight", shiftKey: true })).toBe("adelante");
  });
  it("las flechas solas siguen pasando de elemento", () => {
    expect(accionVideo({ key: "ArrowRight", shiftKey: false })).toBeNull();
    expect(accionVideo({ key: "M", shiftKey: true })).toBeNull();
  });
});

describe("aplicarAccion", () => {
  function video(currentTime: number, duration: number) {
    return { currentTime, duration, muted: false, paused: true } as HTMLVideoElement;
  }
  it("salta 5 s sin salirse del vídeo", () => {
    const v = video(3, 10);
    aplicarAccion(v, "atras");
    expect(v.currentTime).toBe(0);
    aplicarAccion(v, "adelante");
    aplicarAccion(v, "adelante");
    aplicarAccion(v, "adelante");
    expect(v.currentTime).toBe(10);
  });
  it("silencia y vuelve a dar sonido", () => {
    const v = video(0, 10);
    aplicarAccion(v, "silenciar");
    expect(v.muted).toBe(true);
    aplicarAccion(v, "silenciar");
    expect(v.muted).toBe(false);
  });
});

describe("seguirTrasTerminar", () => {
  type Video = HTMLVideoElement & { plays: number };
  type Seguimiento = ReturnType<typeof seguirTrasTerminar>;
  function video(): Video {
    const v = { paused: true, ended: false, plays: 0 } as unknown as Video;
    v.play = () => {
      v.plays++;
      return Promise.resolve();
    };
    return v;
  }
  // Lo que hace el motor web al llegar al final: pausa (ya con `ended`) y avisa.
  function terminar(v: Video, t: Seguimiento) {
    Object.assign(v, { paused: true, ended: true });
    t.alPausar(v);
    t.alTerminar();
  }
  function saltar(v: Video, t: Seguimiento, alFinal = false) {
    Object.assign(v, { ended: alFinal });
    t.alSaltar(v);
  }

  it("terminado reproduciendo y saltar: sigue reproduciendo", () => {
    const v = video();
    const t = seguirTrasTerminar();
    t.alReproducir();
    terminar(v, t);
    saltar(v, t);
    expect(v.plays).toBe(1);
  });

  it("pausado a mano y saltar: sigue en pausa", () => {
    const v = video();
    const t = seguirTrasTerminar();
    t.alReproducir();
    t.alPausar(v);
    saltar(v, t);
    expect(v.plays).toBe(0);
  });

  it("pausado a mano y saltar al final: no arranca al saltar después", () => {
    const v = video();
    const t = seguirTrasTerminar();
    t.alReproducir();
    t.alPausar(v);
    // Algún motor avisa `ended` aunque se llegue al final en pausa.
    Object.assign(v, { ended: true });
    t.alTerminar();
    saltar(v, t);
    expect(v.plays).toBe(0);
  });

  it("saltar al final mismo no vuelve a empezar", () => {
    const v = video();
    const t = seguirTrasTerminar();
    t.alReproducir();
    terminar(v, t);
    saltar(v, t, true);
    expect(v.plays).toBe(0);
    saltar(v, t);
    expect(v.plays).toBe(1);
  });

  it("solo arranca una vez: el siguiente fin vuelve a mirar cómo terminó", () => {
    const v = video();
    const t = seguirTrasTerminar();
    t.alReproducir();
    terminar(v, t);
    saltar(v, t);
    t.alReproducir();
    Object.assign(v, { paused: false });
    saltar(v, t);
    expect(v.plays).toBe(1);
  });
});

describe("vigilarAtascos", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  function reproduciendo(currentTime = 182): VideoVigilado {
    return {
      paused: false,
      ended: false,
      seeking: false,
      currentTime,
      readyState: 4,
      networkState: 2,
    };
  }
  function vigilar(v: () => VideoVigilado | null) {
    const reabierto: number[] = [];
    let rendido = 0;
    const parar = vigilarAtascos(v, {
      reabrir: (s) => reabierto.push(s),
      rendirse: () => rendido++,
    });
    return { reabierto, rendido: () => rendido, parar };
  }

  it("atascado reproduciendo: reabre en el mismo punto", () => {
    const v = reproduciendo(182.4);
    const r = vigilar(() => v);
    vi.advanceTimersByTime(3000);
    expect(r.reabierto).toEqual([]);
    vi.advanceTimersByTime(2000);
    expect(r.reabierto).toEqual([182.4]);
    r.parar();
  });

  it("en pausa o terminado: nada", () => {
    const v = { ...reproduciendo(), paused: true };
    const r = vigilar(() => v);
    vi.advanceTimersByTime(20_000);
    Object.assign(v, { paused: true, ended: true });
    vi.advanceTimersByTime(20_000);
    expect(r.reabierto).toEqual([]);
    expect(r.rendido()).toBe(0);
    r.parar();
  });

  it("avance lento pero avance: nada", () => {
    const v = reproduciendo(10);
    const r = vigilar(() => v);
    for (let i = 0; i < 30; i++) {
      v.currentTime += 0.05;
      vi.advanceTimersByTime(1000);
    }
    expect(r.reabierto).toEqual([]);
    r.parar();
  });

  it("sin elemento (cambiando de vídeo): nada", () => {
    const r = vigilar(() => null);
    vi.advanceTimersByTime(20_000);
    expect(r.reabierto).toEqual([]);
    r.parar();
  });

  it("dos reaperturas sin avanzar y se rinde; el salto al reabrir no cuenta como avance", () => {
    let v = reproduciendo(182);
    const r = vigilar(() => v);
    vi.advanceTimersByTime(5000);
    expect(r.reabierto).toEqual([182]);
    // El `<video>` nuevo empieza en 0, salta a 182 y se vuelve a quedar parado.
    v = { ...reproduciendo(0) };
    vi.advanceTimersByTime(1000);
    v.currentTime = 182;
    vi.advanceTimersByTime(5000);
    expect(r.reabierto).toEqual([182, 182]);
    v = reproduciendo(182);
    vi.advanceTimersByTime(5000);
    expect(r.rendido()).toBe(1);
    vi.advanceTimersByTime(20_000);
    expect(r.reabierto).toHaveLength(2);
    expect(r.rendido()).toBe(1);
  });

  it("si tras reabrir avanza, vuelve a tener sus reintentos", () => {
    let v = reproduciendo(182);
    const r = vigilar(() => v);
    vi.advanceTimersByTime(5000);
    v = reproduciendo(182);
    vi.advanceTimersByTime(1000);
    for (let i = 0; i < 5; i++) {
      v.currentTime += 1;
      vi.advanceTimersByTime(1000);
    }
    // Más tarde, dos atascos más: se reabre en los dos, sin rendirse.
    vi.advanceTimersByTime(5000);
    v = reproduciendo(v.currentTime);
    vi.advanceTimersByTime(5000);
    expect(r.reabierto).toHaveLength(3);
    expect(r.rendido()).toBe(0);
    r.parar();
  });

  it("parar quita el reloj", () => {
    const v = reproduciendo();
    const r = vigilar(() => v);
    r.parar();
    vi.advanceTimersByTime(20_000);
    expect(r.reabierto).toEqual([]);
  });
});
