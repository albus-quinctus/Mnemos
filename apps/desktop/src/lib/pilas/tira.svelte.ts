// Si la tira de la pila se ve en el visor (spec 023). Se recuerda mientras la
// app está abierta, no entre sesiones.
export const tiraPila = $state({ visible: true });

export function alternarTiraPila() {
  tiraPila.visible = !tiraPila.visible;
}
