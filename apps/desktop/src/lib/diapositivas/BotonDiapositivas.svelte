<script lang="ts">
  // Botón «Diapositivas» de las cabeceras (spec 028): álbum, etiqueta,
  // recuerdo y carpeta. Empieza el pase por la primera foto de `vista`, con el
  // botón o con F5. Sin fotos (solo vídeos o vacía) sale desactivado.
  import type { Vista } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { mostrarAviso } from "#lib/seleccion/acciones.svelte.ts";
  import { cabeceraAtiendeF5, empezarPase, pedirLista, SIN_FOTOS } from "./abrir.svelte";

  let {
    vista,
    ayuda,
    version = 0,
    tapada = false,
  }: {
    vista: Vista;
    /** El globo al pasar el ratón: «Ver el álbum a pantalla completa». */
    ayuda: string;
    /** Sube cuando cambian las fotos, para volver a mirar si hay alguna. */
    version?: number;
    /** Otra capa tapa la cabecera (una pila abierta): F5 no es suyo. */
    tapada?: boolean;
  } = $props();
  const uid = $props.id();

  // `null` mientras no se sabe: el botón se puede pulsar.
  let hay = $state<boolean | null>(null);
  $effect(() => {
    void version;
    const v = vista;
    let vigente = true;
    pedirLista({ vista: v })
      .then((lista) => {
        if (vigente) hay = lista.length > 0;
      })
      .catch(() => {
        if (vigente) hay = null;
      });
    return () => {
      vigente = false;
    };
  });

  const vacio = $derived(hay === false);

  function empezar() {
    if (vacio) {
      mostrarAviso({ texto: SIN_FOTOS });
      return;
    }
    void empezarPase({ vista });
  }

  function alPulsar(e: KeyboardEvent) {
    if (!cabeceraAtiendeF5(e, tapada)) return;
    e.preventDefault();
    empezar();
  }
</script>

<svelte:window onkeydown={alPulsar} />

<span class="envoltura">
  <button
    type="button"
    class="diapositivas"
    aria-disabled={vacio}
    aria-keyshortcuts="F5"
    aria-describedby={vacio ? `${uid}-globo` : undefined}
    onclick={empezar}
  >
    <Icono nombre="diapositivas" />
    Diapositivas
  </button>
  <span class="globo" role="tooltip" id="{uid}-globo">
    {#if vacio}
      {SIN_FOTOS}
    {:else}
      {ayuda}<kbd>F5</kbd>
    {/if}
  </span>
</span>

<style>
  .envoltura {
    position: relative;
    display: inline-flex;
  }

  /* Pastilla como «Nuevo álbum». */
  .diapositivas {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 40px;
    padding: 0 1.1rem 0 0.9rem;
    border: 1px solid var(--borde);
    border-radius: 999px;
    background: var(--superficie);
    color: var(--acento);
    font: inherit;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }

  .diapositivas:hover {
    background: var(--acento-suave);
  }

  .diapositivas:focus-visible {
    outline: 2px solid var(--acento);
    outline-offset: 2px;
  }

  .diapositivas[aria-disabled="true"] {
    color: var(--texto-suave);
    opacity: 0.6;
    cursor: default;
  }

  .diapositivas[aria-disabled="true"]:hover {
    background: var(--superficie);
  }

  .globo {
    position: absolute;
    top: 50%;
    right: calc(100% + 10px);
    z-index: 5;
    padding: 6px 10px;
    border-radius: var(--radio);
    background: var(--texto);
    color: var(--fondo);
    font-size: 0.85rem;
    white-space: nowrap;
    opacity: 0;
    pointer-events: none;
    transform: translateY(-50%);
    transition: opacity 0.12s;
  }

  .envoltura:hover .globo,
  .diapositivas:focus-visible + .globo {
    opacity: 1;
    transition-delay: 0.35s;
  }

  .globo kbd {
    margin-left: 6px;
    padding: 0 5px;
    border: 1px solid color-mix(in srgb, var(--fondo) 40%, transparent);
    border-radius: 4px;
    font: inherit;
    font-weight: 600;
  }
</style>
