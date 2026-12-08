// Estado del pase de diapositivas (spec 028): la lista, la posición, el
// temporizador, la pausa, la velocidad y el orden aleatorio. No sabe nada de
// la pantalla: `Diapositivas.svelte` le dice si cada foto carga o falla.

import {
  ajustesDiapositivas,
  guardarDiapositivas,
  type AjustesDiapositivas,
  type Diapositiva,
  type SegundosDiapositiva,
} from "../biblioteca";

export const VELOCIDADES: readonly SegundosDiapositiva[] = [3, 5, 10];
export const AJUSTES_POR_DEFECTO: AjustesDiapositivas = { segundos: 5, aleatorio: false };
/** Fallos seguidos (disco desconectado) tras los que el pase se para. */
export const FALLOS_PARA_PARAR = 3;

/** Baraja `0..n` (Fisher-Yates) con `aleatorio` en `[0, 1)`. */
export function barajar(n: number, aleatorio: () => number = Math.random): number[] {
  const orden = Array.from({ length: n }, (_, i) => i);
  for (let i = n - 1; i > 0; i--) {
    const j = Math.floor(aleatorio() * (i + 1));
    [orden[i], orden[j]] = [orden[j], orden[i]];
  }
  return orden;
}

/** Una vuelta aleatoria que empieza por `primera`: cada foto sale una vez. */
export function vueltaDesde(
  n: number,
  primera: number,
  aleatorio: () => number = Math.random,
): number[] {
  const resto = barajar(n, aleatorio).filter((i) => i !== primera);
  return [primera, ...resto];
}

/** Lee los ajustes guardados; sin Tauri o si falla, los de por defecto. */
export async function leerAjustes(): Promise<AjustesDiapositivas> {
  try {
    const a = await ajustesDiapositivas();
    return {
      segundos: VELOCIDADES.includes(a.segundos) ? a.segundos : 5,
      aleatorio: a.aleatorio === true,
    };
  } catch {
    return { ...AJUSTES_POR_DEFECTO };
  }
}

export class Pase {
  /** Las fotos en el orden de la vista. */
  lista = $state.raw<Diapositiva[]>([]);
  /** La vuelta actual: índices de `lista` en el orden en que salen. */
  orden = $state.raw<number[]>([]);
  /** Dónde va el pase dentro de `orden`. */
  posicion = $state(0);
  pausado = $state(false);
  segundos = $state<SegundosDiapositiva>(5);
  aleatorio = $state(false);
  /** Aviso con el que se paró tras varios fallos seguidos; `null` si sigue. */
  parado = $state<string | null>(null);
  /** La última foto que se llegó a ver (la que cargó), para volver a ella. */
  vista: number | null = null;

  private fallos = 0;
  private temporizador: ReturnType<typeof setTimeout> | undefined;
  private azar: () => number;
  private guardar: (s: SegundosDiapositiva, a: boolean) => Promise<unknown>;

  constructor(
    opciones: {
      azar?: () => number;
      guardar?: (s: SegundosDiapositiva, a: boolean) => Promise<unknown>;
    } = {},
  ) {
    this.azar = opciones.azar ?? Math.random;
    this.guardar = opciones.guardar ?? guardarDiapositivas;
  }

  /** La foto que se ve. */
  get actual(): Diapositiva | null {
    const i = this.orden[this.posicion];
    return i === undefined ? null : (this.lista[i] ?? null);
  }

  /** La que sale después, para cargarla de antemano. */
  get siguienteFoto(): Diapositiva | null {
    if (this.orden.length < 2) return null;
    const i = this.orden[(this.posicion + 1) % this.orden.length];
    return this.lista[i] ?? null;
  }

  get total(): number {
    return this.lista.length;
  }

  /** Empieza el pase. `desde` es el índice de la foto con la que empieza
   *  (la abierta en el visor); sin él, la primera, o cualquiera en aleatorio. */
  iniciar(lista: Diapositiva[], ajustes: AjustesDiapositivas, desde?: number) {
    this.detener();
    this.lista = lista;
    this.segundos = ajustes.segundos;
    this.aleatorio = ajustes.aleatorio;
    this.pausado = false;
    this.parado = null;
    this.fallos = 0;
    this.vista = null;
    const n = lista.length;
    const inicio = desde !== undefined && desde >= 0 && desde < n ? desde : 0;
    if (this.aleatorio) {
      this.orden = desde === undefined ? barajar(n, this.azar) : vueltaDesde(n, inicio, this.azar);
      this.posicion = 0;
    } else {
      this.orden = Array.from({ length: n }, (_, i) => i);
      this.posicion = inicio;
    }
    this.programar();
  }

  /** Para el temporizador (al salir del pase). */
  detener() {
    clearTimeout(this.temporizador);
    this.temporizador = undefined;
  }

  siguiente() {
    if (this.orden.length < 2 || this.parado) return;
    if (this.posicion + 1 < this.orden.length) {
      this.posicion++;
    } else {
      // Fin de la vuelta: vuelve a empezar; en aleatorio, con otra vuelta
      // que no repite la última foto al principio.
      if (this.aleatorio) {
        const ultima = this.orden[this.posicion];
        let nueva = barajar(this.orden.length, this.azar);
        if (nueva[0] === ultima) nueva = [...nueva.slice(1), ultima];
        this.orden = nueva;
      }
      this.posicion = 0;
    }
    this.programar();
  }

  anterior() {
    if (this.orden.length < 2 || this.parado) return;
    this.posicion = (this.posicion - 1 + this.orden.length) % this.orden.length;
    this.programar();
  }

  alternarPausa() {
    if (this.parado) return;
    this.pausado = !this.pausado;
    this.programar();
  }

  cambiarSegundos(segundos: SegundosDiapositiva) {
    if (!VELOCIDADES.includes(segundos)) return;
    this.segundos = segundos;
    this.programar();
    this.recordar();
  }

  alternarAleatorio() {
    const actual = this.orden[this.posicion];
    this.aleatorio = !this.aleatorio;
    if (actual !== undefined) {
      if (this.aleatorio) {
        this.orden = vueltaDesde(this.lista.length, actual, this.azar);
        this.posicion = 0;
      } else {
        this.orden = Array.from({ length: this.lista.length }, (_, i) => i);
        this.posicion = actual;
      }
    }
    this.recordar();
  }

  /** La foto `id` se ve: los fallos seguidos vuelven a cero. */
  alCargar(id: number) {
    if (this.actual?.id !== id) return;
    this.fallos = 0;
    this.vista = id;
  }

  /** La foto `id` no carga (el archivo no está): se salta y, tras
   *  `FALLOS_PARA_PARAR` seguidas, el pase se para con `aviso`. */
  alFallar(id: number, aviso: string) {
    if (this.actual?.id !== id || this.parado) return;
    this.fallos++;
    if (this.fallos >= FALLOS_PARA_PARAR) {
      this.parado = aviso;
      this.pausado = true;
      this.detener();
      return;
    }
    this.siguiente();
  }

  /** Vuelve a contar el tiempo de la foto que se ve (si no está en pausa). */
  private programar() {
    this.detener();
    if (this.pausado || this.parado || this.orden.length < 2) return;
    this.temporizador = setTimeout(() => this.siguiente(), this.segundos * 1000);
  }

  private recordar() {
    this.guardar(this.segundos, this.aleatorio).catch(() => {
      // Sin Tauri o sin poder escribir la configuración: vale para este pase.
    });
  }
}
