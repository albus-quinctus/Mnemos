<script lang="ts">
  // Tarjeta cuadrada de un lugar (spec 026), igual que las de Colecciones:
  // portada, nombre de la ciudad y «Asturias, España · 128» en gris.
  import type { TarjetaLugar } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { miniaturaUrl } from "#lib/media.ts";
  import { duracion } from "#lib/visor/formato.ts";
  import { detalleTarjetaLugar } from "./explorar";

  let { tarjeta, onAbrir }: { tarjeta: TarjetaLugar; onAbrir: (t: TarjetaLugar) => void } = $props();

  let sinPortada = $state(false);
</script>

<button type="button" class="tarjeta" onclick={() => onAbrir(tarjeta)}>
  <span class="portada">
    {#if !sinPortada}
      <img
        src={miniaturaUrl(tarjeta.cover, tarjeta.cover_edit_version ?? undefined)}
        alt=""
        loading="lazy"
        onerror={() => (sinPortada = true)}
      />
    {:else}
      <Icono nombre="explorar" tamano={44} grosor={1.5} />
    {/if}
    {#if tarjeta.cover_duration_ms !== null}
      <span class="duracion">{duracion(tarjeta.cover_duration_ms)}</span>
    {/if}
  </span>
  <span class="nombre" title={tarjeta.place.name}>{tarjeta.place.name}</span>
  <span class="numero" title={detalleTarjetaLugar(tarjeta)}>{detalleTarjetaLugar(tarjeta)}</span>
</button>

<style>
  .tarjeta {
    display: flex;
    flex-direction: column;
    width: 184px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .portada {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: 12px;
    background: var(--hueco);
    color: var(--texto-suave);
  }

  .portada img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .tarjeta:hover .portada {
    outline: 3px solid var(--acento-suave);
  }

  .tarjeta:focus-visible {
    outline: none;
  }

  .tarjeta:focus-visible .portada {
    outline: 3px solid var(--acento);
  }

  .nombre {
    margin-top: 0.55rem;
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .numero {
    overflow: hidden;
    color: var(--texto-suave);
    font-size: 0.9rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .duracion {
    position: absolute;
    right: 8px;
    bottom: 8px;
    padding: 1px 7px;
    border-radius: 999px;
    background: rgb(0 0 0 / 60%);
    color: #fff;
    font-size: 0.78rem;
    font-weight: 600;
  }
</style>
