import { invoke } from "@tauri-apps/api/core";

// Registro de tiempos (spec 030). Solo con `MNEMOS_REGISTRO_TIEMPOS` en el
// entorno de la app: la interfaz pregunta una vez al núcleo si está activo y,
// si no lo está, no vuelve a llamarlo. Los tiempos los escribe el núcleo en
// la salida de errores, con su reloj; aquí no se guarda nada.

export type Marca =
  /** Toda la primera pantalla de la cuadrícula tiene su miniatura pintada. */
  | { tipo: "cuadricula"; miniaturas: number }
  /** La foto `id` se ve nítida en el visor `ms` después de enseñarla. */
  | { tipo: "visor"; id: number; ms: number };

let activo: Promise<boolean> | undefined;

/** Si el registro está activo. Se pregunta al núcleo una sola vez. */
export function registroActivo(): Promise<boolean> {
  activo ??= invoke<boolean>("registro_tiempos").catch(() => false);
  return activo;
}

/** Manda la marca al núcleo si el registro está activo. Nunca falla. */
export async function anotarTiempo(marca: Marca): Promise<void> {
  if (!(await registroActivo())) return;
  await invoke("anotar_tiempo", { marca }).catch(() => {});
}

/** Solo para las pruebas: la próxima vez se vuelve a preguntar. */
export function olvidarRegistro(): void {
  activo = undefined;
}

/** Si hay celdas en pantalla y todas tienen ya su miniatura (o no pueden tenerla). */
export function pantallaPintada<T>(celdas: T[], pintada: (celda: T) => boolean): boolean {
  return celdas.length > 0 && celdas.every(pintada);
}
