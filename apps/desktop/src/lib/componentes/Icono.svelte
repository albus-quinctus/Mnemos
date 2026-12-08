<script lang="ts" module>
  // Iconos de trazo en SVG en línea (decisión 003): sin fuentes de iconos.
  const trazos = {
    fotos:
      "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Zm-1 11 5-5 4 4 3-3 6 6M15.5 9.5h.01",
    explorar: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm3.5-12.5-2 5-5 2 2-5 5-2Z",
    albumes: "M4 7h16v12H4zM7 4h10M6 7V5.5M18 7V5.5",
    // Vista de carpetas (spec 028).
    carpetas:
      "M3 7.5A1.5 1.5 0 0 1 4.5 6H9l2 2h8.5A1.5 1.5 0 0 1 21 9.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z",
    etiquetas: "M3 12V4h8l10 10-8 8L3 12Zm5-4.5h.01",
    papelera: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
    buscar: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm9 3-4-4",
    importar: "M12 4v11m0 0-4-4m4 4 4-4M5 20h14",
    exportar: "M12 15V4m0 0-4 4m4-4 4 4M5 14v6h14v-6",
    cerrar: "M6 6l12 12M18 6 6 18",
    mas: "M12 5v14M5 12h14",
    puntos: "M12 5.5h.01M12 12h.01M12 18.5h.01",
    "album-mas": "M4 7h16v12H4zM7 4h10M12 10v6M9 13h6",
    "album-menos": "M4 7h16v12H4zM7 4h10M9 13h6",
    anterior: "M15 5l-7 7 7 7",
    siguiente: "M9 5l7 7-7 7",
    duplicados: "M8 8h11v11H8zM5 16V5h11",
    info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-10v6m0-9.5h.01",
    estrella:
      "m12 3.5 2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.9L12 3.5Z",
    archivo: "M3 5h18v4H3zM5 9v10h14V9M10 13h4",
    desarchivar: "M3 5h18v4H3zM5 9v10h14V9M12 17v-5m0 0-2.5 2.5M12 12l2.5 2.5",
    marca: "m7 12.5 3.2 3.2L17 9",
    menos: "M7 12h10",
    "etiqueta-menos": "M3 12V4h8l10 10-8 8L3 12Zm5-4.5h.01M10 13l5 5",
    editar: "M4 20h4L19 9l-4-4L4 16v4ZM13.5 6.5l4 4",
    girar: "M4 9a8 8 0 1 1 1.6 7.4M4 4v5h5",
    restaurar: "M4 9a8 8 0 1 1 1.6 7.4M4 4v5h5",
    voltear: "M12 3v18M9 7 4 17h5zM15 7l5 10h-5z",
    vertical: "M7 4h10v16H7zM19 9l2 2-2 2M5 9l-2 2 2 2",
    desplegar: "m6 9 6 6 6-6",
    acceso: "M3 5h18v11H3zM9 20h6M12 16v4M12 8v5M9.5 10.5h5",
    ajustes:
      "M18.5 9.3 20.8 10v4l-2.3.7 1.1 2.1-2.8 2.8-2.1-1.1-.7 2.3h-4l-.7-2.3-2.1 1.1-2.8-2.8 1.1-2.1-2.3-.7v-4l2.3-.7-1.1-2.1 2.8-2.8 2.1 1.1.7-2.3h4l.7 2.3 2.1-1.1 2.8 2.8-1.1 2.1ZM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
    pantalla: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
    // Colecciones de Explorar (spec 021).
    video: "M4 6h11v12H4zM15 10l5-3v10l-5-3",
    captura: "M7 3h10v18H7zM10.5 18h3",
    portada: "M5 4h14v16H5zM5 16l4-4 3 3 2-2 5 5M15 8.5h.01",
    panoramica: "M3 7c6-2 12-2 18 0v10c-6-2-12-2-18 0z",
    raw: "M4 6h16v12H4zM8 10v4M8 10h2a1 1 0 0 1 0 2H8m2 0 1 2M14 10l1.5 4 1.5-4",
    reciente: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-13v4l3 2",
    grandes: "M3 14h18v6H3zM3 14l3-9h12l3 9M17 17h.01",
    // Panel de filtros (spec 024).
    filtros: "M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4",
    calendario: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4",
    // Pilas (spec 023).
    pila: "M4 10h16v10H4zM6 6.5h12M8.5 3h7",
    desapilar: "M3 3h8v8H3zM13 13h8v8h-8zM15 6h3v3M9 18H6v-3",
    base: "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3Zm0 0v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
    // Fotos con movimiento (spec 025): círculos concéntricos, el de fuera de puntos.
    movimiento:
      "M12 14a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM12 18a6 6 0 1 0 0-12 6 6 0 0 0 0 12ZM21.5 12.0h.01M20.8 15.6h.01M18.7 18.7h.01M15.6 20.8h.01M12.0 21.5h.01M8.4 20.8h.01M5.3 18.7h.01M3.2 15.6h.01M2.5 12.0h.01M3.2 8.4h.01M5.3 5.3h.01M8.4 3.2h.01M12.0 2.5h.01M15.6 3.2h.01M18.7 5.3h.01M20.8 8.4h.01",
    aviso: "M12 4 2.5 20h19L12 4Zm0 6v4.5m0 2.5h.01",
    // Pase de diapositivas (spec 028).
    diapositivas: "M3 5h18v14H3zM10 9v6l5-3z",
    pausa: "M9 5v14M15 5v14",
    reproducir: "M7 4.5v15l12-7.5z",
    aleatorio:
      "M3 7h3.5c4.5 0 6.5 10 11 10H21M3 17h3.5c1.7 0 3-1.4 4.2-3.3M13.3 10.3C14.5 8.4 15.8 7 17.5 7H21M18.5 4.5 21 7l-2.5 2.5M18.5 14.5 21 17l-2.5 2.5",
  } as const;

  export type NombreIcono = keyof typeof trazos;
</script>

<script lang="ts">
  let {
    nombre,
    tamano = 20,
    grosor = 1.75,
    relleno = false,
  }: { nombre: NombreIcono; tamano?: number; grosor?: number; relleno?: boolean } = $props();
</script>

<svg
  width={tamano}
  height={tamano}
  viewBox="0 0 24 24"
  fill={relleno ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-width={grosor}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={trazos[nombre]} />
</svg>

<style>
  /* Que un texto largo al lado no encoja el icono. */
  svg {
    flex: none;
  }
</style>
