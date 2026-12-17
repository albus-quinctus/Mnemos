import { describe, expect, it } from "vitest";
import { accionVideo, aplicarAccion, seguirTrasTerminar } from "./reproductor";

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
