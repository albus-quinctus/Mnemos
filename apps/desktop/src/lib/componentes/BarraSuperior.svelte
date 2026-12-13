<script lang="ts">
  import {
    alternarPanel,
    busqueda,
    cargarOpciones,
    escribir,
    limpiarBusqueda,
  } from "#lib/busqueda/busqueda.svelte.ts";
  import { contarFiltros } from "#lib/busqueda/filtros.ts";
  import { importacion, importarCarpeta } from "#lib/importacion/importacion.svelte.ts";
  import Icono from "./Icono.svelte";

  let campo = $state<HTMLInputElement>();

  const activos = $derived(contarFiltros(busqueda.filtros));

  function abrirFiltros() {
    if (!busqueda.panelAbierto) cargarOpciones();
    alternarPanel();
  }

  function alPulsar(e: KeyboardEvent) {
    // Con el panel abierto, Esc solo lo cierra (lo hace el panel).
    if (e.key === "Escape" && !busqueda.panelAbierto) {
      limpiarBusqueda();
      campo?.blur();
    }
  }
</script>

<header>
  <label class="buscar">
    <Icono nombre="buscar" />
    <input
      type="search"
      placeholder="Buscar en tus fotos"
      aria-label="Buscar por nombre, carpeta o fecha"
      bind:this={campo}
      value={busqueda.texto}
      oninput={(e) => escribir(e.currentTarget.value)}
      onkeydown={alPulsar}
      disabled={!busqueda.disponible}
    />
    {#if busqueda.texto}
      <button
        type="button"
        class="limpiar"
        aria-label="Borrar la búsqueda"
        onclick={() => {
          limpiarBusqueda();
          campo?.focus();
        }}
      >
        <Icono nombre="cerrar" />
      </button>
    {/if}
  </label>
  <button
    type="button"
    class="filtros boton-filtros"
    class:activo={busqueda.panelAbierto || activos > 0}
    aria-expanded={busqueda.panelAbierto}
    onclick={abrirFiltros}
    disabled={!busqueda.disponible}
  >
    <Icono nombre="filtros" />
    <span>Filtros</span>
    {#if activos > 0}<span class="cuenta" aria-label={`${activos} activos`}>{activos}</span>{/if}
  </button>
  <button
    type="button"
    class="importar"
    onclick={() => importarCarpeta()}
    disabled={importacion.actual?.estado === "en_curso"}
  >
    <Icono nombre="importar" />
    <span>Importar</span>
  </button>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 1rem;
    height: var(--barra-alto);
    padding: 0 1.5rem;
    border-bottom: 1px solid var(--borde);
    background: var(--fondo);
  }

  .buscar {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 0.6rem;
    max-width: 40rem;
    min-height: var(--objetivo);
    padding: 0 0.9rem;
    border-radius: var(--radio);
    background: var(--superficie-alta);
    color: var(--texto-suave);
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .buscar:focus-within {
    outline: 2px solid var(--acento);
    outline-offset: -2px;
  }

  input {
    color: var(--texto);
  }

  input::placeholder {
    color: var(--texto-suave);
  }

  /* La cruz propia sustituye a la del sistema. */
  input::-webkit-search-cancel-button {
    display: none;
  }

  .limpiar {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    margin-right: -0.5rem;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--texto-suave);
    cursor: pointer;
  }

  .limpiar:hover {
    background: var(--superficie);
    color: var(--texto);
  }

  .filtros {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--objetivo);
    padding: 0 1rem;
    border: 0;
    border-radius: var(--radio);
    background: transparent;
    color: var(--texto);
    font: inherit;
    cursor: pointer;
  }

  .filtros:hover {
    background: var(--superficie-alta);
  }

  .filtros.activo {
    background: var(--acento-suave);
    color: var(--acento);
  }

  .filtros:disabled {
    color: var(--texto-suave);
    cursor: default;
  }

  .cuenta {
    min-width: 1.3rem;
    padding: 0 0.35rem;
    border-radius: 0.65rem;
    background: var(--acento);
    color: var(--acento-texto);
    font-size: 0.8rem;
    font-weight: 600;
    line-height: 1.3rem;
    text-align: center;
  }

  .importar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--objetivo);
    margin-left: auto;
    padding: 0 1rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    cursor: pointer;
  }

  .importar:disabled {
    color: var(--texto-suave);
    cursor: default;
  }
</style>
