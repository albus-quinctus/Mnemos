<script lang="ts">
  // Pase de diapositivas a pantalla completa (spec 028): fondo negro, la foto
  // ajustada sin recortar con su edición, fundido de 0,6 s y la siguiente
  // cargada de antemano. Al mover el ratón sale 3 s la barra de controles.
  import { onDestroy, onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { fade } from "svelte/transition";
  import { detalles, type Diapositiva } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { nombreDe } from "#lib/copiar/copiar.ts";
  import { fotoUrl } from "#lib/media.ts";
  import { mostrarAviso } from "#lib/seleccion/acciones.svelte.ts";
  import {
    entrarEnPantallaCompleta,
    esTeclaPantallaCompleta,
    salirDePantallaCompleta,
  } from "#lib/ajustes/pantalla.ts";
  import { leerAjustes, Pase, VELOCIDADES } from "./estado.svelte";

  let {
    lista,
    desde,
    onSalir,
  }: {
    /** Las fotos de la vista o la búsqueda, en su orden. */
    lista: Diapositiva[];
    /** Índice de la foto con la que empieza (la abierta en el visor). */
    desde?: number;
    /** Al salir, con la última foto que se vio. */
    onSalir: (ultima: number | null) => void;
  } = $props();

  const AVISO_SIN_DISCO = "No se encuentran las fotos: ¿está conectado el disco?";
  const BARRA_MS = 3000;
  const FUNDIDO_MS = 600;

  const pase = new Pase();
  let empezado = $state(false);
  let saliendo = false;

  // La edición que se ve entra en la URL, como en el visor (spec 009).
  const url = (d: Diapositiva) => fotoUrl(d.id, d.edit_version ?? undefined);

  // Fotos que no se pueden mostrar (formato no compatible, RAW sin vista
  // previa): se enseña el marcador con su nombre durante el tiempo normal.
  const sinVista = new SvelteMap<number, string>();

  // --- Arranque y salida ---------------------------------------------------

  let pusoPantalla = false;
  let cerrado = false;
  let bloqueo: { release(): Promise<void> } | null = null;

  onMount(() => {
    void (async () => {
      const ajustes = await leerAjustes();
      if (cerrado) return;
      pase.iniciar(lista, ajustes, desde);
      empezado = true;
    })();
    void entrarEnPantallaCompleta().then((puesta) => {
      if (cerrado && puesta) void salirDePantallaCompleta();
      else pusoPantalla = puesta;
    });
    void evitarSalvapantallas();
    mostrarBarra();
    raiz?.focus();
  });

  onDestroy(() => {
    cerrado = true;
    pase.detener();
    clearTimeout(temporizadorBarra);
    if (pusoPantalla) void salirDePantallaCompleta();
    void bloqueo?.release().catch(() => {});
    document.removeEventListener("visibilitychange", alCambiarVisibilidad);
    for (const img of precargas.values()) img.src = "";
    precargas.clear();
  });

  // Que no salte el salvapantallas mientras dura el pase, si el motor web
  // lo permite (Screen Wake Lock); si no, no pasa nada.
  async function evitarSalvapantallas() {
    const wakeLock = (navigator as Navigator & {
      wakeLock?: { request(tipo: "screen"): Promise<{ release(): Promise<void> }> };
    }).wakeLock;
    if (!wakeLock || cerrado) return;
    try {
      bloqueo = await wakeLock.request("screen");
      if (cerrado) void bloqueo.release().catch(() => {});
    } catch {
      bloqueo = null;
    }
    document.addEventListener("visibilitychange", alCambiarVisibilidad);
  }

  // El bloqueo se pierde al ocultar la ventana: se pide otra vez al volver.
  function alCambiarVisibilidad() {
    if (document.visibilityState === "visible" && !cerrado) void evitarSalvapantallas();
  }

  function salir() {
    if (saliendo) return;
    saliendo = true;
    pase.detener();
    onSalir(pase.vista ?? pase.actual?.id ?? null);
  }

  // Tras varios fallos seguidos (disco desconectado), el pase se para con el
  // aviso de siempre y se vuelve a donde se estaba.
  $effect(() => {
    if (pase.parado === null) return;
    mostrarAviso({ texto: pase.parado, error: true });
    salir();
  });

  // --- Carga de las fotos --------------------------------------------------

  // La que se ve y la siguiente, cargadas en memoria para que no haya espera.
  const precargas = new Map<number, HTMLImageElement>();
  $effect(() => {
    const quiero = [pase.actual, pase.siguienteFoto].filter((d) => d !== null);
    const ids = new Set(quiero.map((d) => d.id));
    for (const [id, img] of precargas) {
      if (!ids.has(id)) {
        img.src = "";
        precargas.delete(id);
      }
    }
    for (const d of quiero) {
      if (precargas.has(d.id) || sinVista.has(d.id)) continue;
      const img = new Image();
      img.decoding = "async";
      img.src = url(d);
      precargas.set(d.id, img);
    }
  });

  function alCargar(d: Diapositiva) {
    pase.alCargar(d.id);
  }

  /** Si la foto no carga: sin el archivo cuenta como fallo y se salta; si
   *  el archivo está pero no se puede mostrar, sale el marcador. */
  async function alFallarImagen(d: Diapositiva) {
    let estado: number | null = null;
    try {
      estado = (await fetch(url(d))).status;
    } catch {
      // Sin respuesta: como si faltara.
    }
    if (cerrado) return;
    if (estado === 415 || estado === 200) {
      sinVista.set(d.id, "");
      pase.alCargar(d.id);
      try {
        const info = await detalles(d.id);
        if (info && sinVista.has(d.id)) sinVista.set(d.id, nombreDe(info.rel_path));
      } catch {
        // Sin nombre: solo el marcador.
      }
    } else {
      pase.alFallar(d.id, AVISO_SIN_DISCO);
    }
  }

  // Sin animaciones si el sistema las pide reducidas.
  const reducido =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const fundido = { duration: reducido ? 0 : FUNDIDO_MS };

  // --- Barra de controles --------------------------------------------------

  let barraVisible = $state(true);
  let sobreBarra = $state(false);
  let temporizadorBarra: ReturnType<typeof setTimeout> | undefined;

  function mostrarBarra() {
    barraVisible = true;
    clearTimeout(temporizadorBarra);
    temporizadorBarra = setTimeout(() => {
      if (!sobreBarra) barraVisible = false;
    }, BARRA_MS);
  }

  function dejarBarra() {
    sobreBarra = false;
    mostrarBarra();
  }

  // --- Teclado -------------------------------------------------------------

  // En la fase de captura, para que las teclas no lleguen al visor que queda
  // debajo. F11 sigue siendo de la ventana (spec 013).
  function alPulsar(e: KeyboardEvent) {
    if (esTeclaPantallaCompleta(e)) return;
    e.stopPropagation();
    if (e.key === "F5") {
      e.preventDefault();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === " " || e.key === "Spacebar") pase.alternarPausa();
    else if (e.key === "ArrowRight") pase.siguiente();
    else if (e.key === "ArrowLeft") pase.anterior();
    else if (e.key === "Escape") salir();
    else return;
    e.preventDefault();
    if (e.key !== "Escape") mostrarBarra();
  }

  // Que un clic no deje el foco en un botón de la barra: el Espacio es la pausa.
  function sinFoco(e: PointerEvent) {
    e.preventDefault();
  }

  let raiz = $state<HTMLDivElement>();
</script>

<svelte:window onkeydowncapture={alPulsar} />

<div
  class="pase"
  class:sin-cursor={!barraVisible}
  role="dialog"
  aria-modal="true"
  aria-label="Pase de diapositivas"
  tabindex="-1"
  bind:this={raiz}
  onpointermove={mostrarBarra}
  onpointerdown={mostrarBarra}
>
  <!-- Una lista con una sola foto, por id: la que se va conserva su imagen
       mientras se funde con la que llega. -->
  {#each empezado && pase.actual ? [pase.actual] : [] as d (d.id)}
    <div class="foto" transition:fade={fundido}>
      {#if sinVista.has(d.id)}
        <div class="sin-vista" role="img" aria-label="Sin vista previa">
          <span>Sin vista previa</span>
          {#if sinVista.get(d.id)}<span class="nombre">{sinVista.get(d.id)}</span>{/if}
        </div>
      {:else}
        <img
          src={url(d)}
          alt=""
          draggable="false"
          onload={() => alCargar(d)}
          onerror={() => alFallarImagen(d)}
        />
      {/if}
    </div>
  {/each}

  {#if barraVisible}
    <div
      class="controles"
      role="toolbar"
      aria-label="Controles del pase"
      tabindex="-1"
      transition:fade={{ duration: reducido ? 0 : 200 }}
      onpointerenter={() => (sobreBarra = true)}
      onpointerleave={dejarBarra}
      onpointerdown={sinFoco}
    >
      <span class="pos" aria-live="off">
        <b>{empezado ? pase.posicion + 1 : 0}</b> / {pase.total}
      </span>
      <button
        type="button"
        class="redondo"
        aria-label="Anterior"
        title="Anterior (←)"
        onclick={() => pase.anterior()}
      >
        <Icono nombre="anterior" tamano={24} />
      </button>
      <button
        type="button"
        class="redondo principal"
        aria-label={pase.pausado ? "Seguir" : "Pausa"}
        title={pase.pausado ? "Seguir (Espacio)" : "Pausa (Espacio)"}
        onclick={() => pase.alternarPausa()}
      >
        {#if pase.pausado}
          <Icono nombre="reproducir" tamano={22} grosor={1.5} relleno />
        {:else}
          <Icono nombre="pausa" tamano={24} grosor={2.4} />
        {/if}
      </button>
      <button
        type="button"
        class="redondo"
        aria-label="Siguiente"
        title="Siguiente (→)"
        onclick={() => pase.siguiente()}
      >
        <Icono nombre="siguiente" tamano={24} />
      </button>
      <span class="linea"></span>
      <span class="et-vel" id="pase-velocidad">Cada</span>
      <div class="seg" role="group" aria-labelledby="pase-velocidad">
        {#each VELOCIDADES as s (s)}
          <button
            type="button"
            class:on={pase.segundos === s}
            aria-pressed={pase.segundos === s}
            aria-label="{s} segundos por foto"
            onclick={() => pase.cambiarSegundos(s)}
          >
            {s} s
          </button>
        {/each}
      </div>
      <span class="linea"></span>
      <button
        type="button"
        class="conmutador"
        class:on={pase.aleatorio}
        aria-pressed={pase.aleatorio}
        onclick={() => pase.alternarAleatorio()}
      >
        <Icono nombre="aleatorio" tamano={18} />
        Orden aleatorio
      </button>
      <span class="linea"></span>
      <button type="button" class="salir" title="Salir (Esc)" onclick={salir}>
        <Icono nombre="cerrar" tamano={18} />
        Salir <kbd>Esc</kbd>
      </button>
    </div>
  {/if}
</div>

<style>
  .pase {
    position: fixed;
    inset: 0;
    z-index: 100;
    overflow: hidden;
    background: #000;
    outline: none;
  }

  .pase.sin-cursor,
  .pase.sin-cursor * {
    cursor: none;
  }

  /* Cada foto en su capa: durante el fundido se ven las dos. */
  .foto {
    position: absolute;
    inset: 0;
  }

  .foto .sin-vista {
    height: 100%;
    justify-content: center;
  }

  /* Ajustada a la pantalla sin recortar, como en el visor. */
  .foto img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    user-select: none;
  }

  .sin-vista {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    color: var(--visor-texto-suave);
    font-size: 1rem;
    text-align: center;
  }

  .sin-vista .nombre {
    max-width: 80vw;
    overflow: hidden;
    font-family: var(--fuente-mono);
    font-size: 0.85rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .controles {
    position: absolute;
    left: 50%;
    bottom: 32px;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 8px 10px 8px 20px;
    border: 1px solid var(--borde);
    border-radius: 999px;
    background: color-mix(in srgb, var(--superficie) 94%, transparent);
    box-shadow: 0 10px 36px rgb(0 0 0 / 0.45);
    color: var(--texto);
    white-space: nowrap;
    transform: translateX(-50%);
    outline: none;
  }

  .pos {
    min-width: 76px;
    color: var(--texto-suave);
    font-variant-numeric: tabular-nums;
    font-weight: 500;
  }

  .pos b {
    color: var(--texto);
    font-weight: 600;
  }

  button {
    border: 0;
    background: none;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }

  .redondo {
    display: grid;
    place-items: center;
    width: var(--objetivo);
    height: var(--objetivo);
    padding: 0;
    border-radius: 50%;
    color: var(--texto);
  }

  .redondo:hover {
    background: var(--superficie-alta);
  }

  .redondo.principal {
    width: 52px;
    height: 52px;
    background: var(--acento);
    color: var(--acento-texto);
  }

  .redondo.principal:hover {
    background: color-mix(in srgb, var(--acento) 88%, var(--texto));
  }

  .linea {
    width: 1px;
    height: 28px;
    margin: 0 0.5rem;
    background: var(--borde);
  }

  .et-vel {
    margin-right: 0.25rem;
    color: var(--texto-suave);
    font-size: 14px;
  }

  .seg {
    display: inline-flex;
    overflow: hidden;
    border: 1px solid var(--borde);
    border-radius: 999px;
  }

  .seg button {
    padding: 7px 14px;
    border-right: 1px solid var(--borde);
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  .seg button:last-child {
    border-right: 0;
  }

  .seg button:hover {
    background: var(--superficie-alta);
  }

  .seg button.on {
    background: var(--acento-suave);
    color: var(--acento);
    font-weight: 600;
  }

  .conmutador {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    height: 38px;
    padding: 0 14px 0 12px;
    border: 1px solid var(--borde);
    border-radius: 999px;
    font-size: 14px;
    font-weight: 500;
  }

  .conmutador:hover {
    background: var(--superficie-alta);
  }

  .conmutador.on {
    border-color: color-mix(in srgb, var(--acento) 45%, var(--borde));
    background: var(--acento-suave);
    color: var(--acento);
    font-weight: 600;
  }

  .salir {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    height: var(--objetivo);
    padding: 0 1rem 0 0.8rem;
    border-radius: 999px;
    background: var(--superficie-alta);
    font-weight: 500;
  }

  .salir:hover {
    background: color-mix(in srgb, var(--superficie-alta) 85%, var(--texto));
  }

  .salir kbd {
    padding: 0 5px;
    border: 1px solid var(--borde);
    border-radius: 4px;
    color: var(--texto-suave);
    font: inherit;
    font-size: 12px;
  }

  button:focus-visible {
    outline: 2px solid var(--acento);
    outline-offset: 2px;
  }
</style>
