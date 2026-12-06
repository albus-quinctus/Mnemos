<script lang="ts">
  import Icono from "$lib/componentes/Icono.svelte";
  import { borrarFiltros, busqueda, cargarOpciones, ponerFiltros } from "./busqueda.svelte";
  import { pastillas, quitar } from "./filtros";

  // Un filtro activo por pastilla bajo la barra superior (spec 024), para verlos
  // y quitarlos con el panel cerrado.
  const lista = $derived(pastillas(busqueda.filtros, busqueda.opciones));

  // Los nombres de álbum y etiqueta salen de las opciones.
  $effect(() => {
    if (lista.length > 0 && busqueda.opciones === null) cargarOpciones();
  });
</script>

{#if lista.length > 0}
  <div class="pastillas">
    {#each lista as p (p.clave)}
      <span class="pastilla">
        {p.texto}
        <button
          type="button"
          aria-label={`Quitar el filtro ${p.texto}`}
          onclick={() => ponerFiltros(quitar(busqueda.filtros, p.clave))}
        >
          <Icono nombre="cerrar" tamano={14} />
        </button>
      </span>
    {/each}
    <button type="button" class="enlace" onclick={borrarFiltros}>Borrar filtros</button>
  </div>
{/if}

<style>
  .pastillas {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.65rem 1.5rem 0;
  }

  .pastilla {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 2rem;
    padding: 0 0.4rem 0 0.8rem;
    border-radius: 1rem;
    background: var(--acento-suave);
    color: var(--acento);
    font-size: 0.9rem;
  }

  .pastilla button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .pastilla button:hover {
    background: var(--superficie);
  }

  .enlace {
    min-height: 2rem;
    padding: 0 0.5rem;
    border: 0;
    background: transparent;
    color: var(--acento);
    font: inherit;
    font-size: 0.9rem;
    cursor: pointer;
  }
</style>
