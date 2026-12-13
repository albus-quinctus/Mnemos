<script lang="ts">
  // Tira de la pila en el visor (spec 023): las miniaturas de todas sus fotos,
  // la portada marcada y la que se ve, resaltada. Pulsar una la enseña.
  import type { FotoCuadricula, TipoPila } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { miniaturaUrl } from "#lib/media.ts";
  import { nombreTipo } from "./pilas";

  let {
    tipo,
    miembros,
    actual,
    portada,
    onElegir,
    onOcultar,
  }: {
    tipo: TipoPila;
    miembros: FotoCuadricula[];
    actual: number | undefined;
    portada: number;
    onElegir: (foto: FotoCuadricula) => void;
    onOcultar: () => void;
  } = $props();

  let contenedor = $state<HTMLDivElement>();
  // Con pilas enormes, la foto que se ve no se pierde fuera de la tira.
  $effect(() => {
    void actual;
    contenedor?.querySelector(".actual")?.scrollIntoView({ inline: "nearest", block: "nearest" });
  });
</script>

<div class="tira-pila" role="group" aria-label="Fotos de la pila">
  <span class="rotulo">
    <Icono nombre="pila" tamano={16} grosor={2} />
    {nombreTipo(tipo)} · {miembros.length.toLocaleString("es")}
  </span>
  <div class="fotos" bind:this={contenedor}>
    {#each miembros as m (m.id)}
      {@const esActual = m.id === actual}
      <button
        type="button"
        class="foto"
        class:actual={esActual}
        aria-current={esActual ? "true" : undefined}
        aria-label={m.id === portada ? `${m.name} (portada)` : m.name}
        title={m.name}
        onclick={() => onElegir(m)}
      >
        <img src={miniaturaUrl(m.id)} alt="" draggable="false" loading="lazy" />
        {#if m.id === portada}<span class="portada">Portada</span>{/if}
      </button>
    {/each}
  </div>
  <button
    type="button"
    class="ocultar"
    aria-label="Ocultar la tira de la pila"
    title="Ocultar la tira (S)"
    onclick={onOcultar}
  >
    <Icono nombre="cerrar" tamano={16} />
  </button>
</div>

<style>
  .tira-pila {
    position: absolute;
    bottom: 4px;
    left: 50%;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(calc(100% - 160px), 960px);
    padding: 6px 8px 6px 14px;
    border-radius: 14px;
    background: var(--visor-flotante);
    color: var(--visor-texto);
    transform: translateX(-50%);
  }

  .rotulo {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    white-space: nowrap;
  }

  .fotos {
    display: flex;
    gap: 6px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .foto {
    position: relative;
    flex: none;
    width: 52px;
    height: 40px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 6px;
    background: var(--visor-superficie);
    overflow: hidden;
    opacity: 0.75;
    cursor: pointer;
  }

  .foto:hover,
  .foto:focus-visible {
    opacity: 1;
  }

  .foto.actual {
    border-color: var(--visor-resalte);
    opacity: 1;
  }

  .foto img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    user-select: none;
  }

  .portada {
    position: absolute;
    bottom: 1px;
    left: 1px;
    padding: 0 4px;
    border-radius: 4px;
    background: var(--visor-insignia);
    color: var(--visor-texto-sobre-foto);
    font-size: 9px;
    line-height: 13px;
  }

  .ocultar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .ocultar:hover {
    background: var(--visor-superficie);
  }
</style>
