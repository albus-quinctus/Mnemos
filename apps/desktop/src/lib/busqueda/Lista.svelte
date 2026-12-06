<script lang="ts">
  import Icono from "$lib/componentes/Icono.svelte";

  // Lista desplegable del panel de filtros: «Cualquiera» y las opciones con su
  // número de fotos; con más de 10, un buscador.
  type Opcion = { valor: string | number; nombre: string; fotos: number };

  let {
    etiqueta,
    opciones,
    valor,
    onElegir,
  }: {
    etiqueta: string;
    opciones: Opcion[];
    valor: string | number | null | undefined;
    onElegir: (valor: string | number | null) => void;
  } = $props();

  let abierta = $state(false);
  let buscar = $state("");

  const elegida = $derived(opciones.find((o) => o.valor === valor));
  const visibles = $derived(
    buscar.trim()
      ? opciones.filter((o) => o.nombre.toLowerCase().includes(buscar.trim().toLowerCase()))
      : opciones,
  );
  const fmt = (n: number) => n.toLocaleString("es");

  function elegir(v: string | number | null) {
    onElegir(v);
    abierta = false;
    buscar = "";
  }

  function alPulsar(e: KeyboardEvent) {
    // Esc cierra solo la lista; el panel sigue abierto.
    if (e.key === "Escape" && abierta) {
      e.stopPropagation();
      abierta = false;
    }
  }
</script>

<div class="lista" role="presentation" onkeydowncapture={alPulsar}>
  <button
    type="button"
    class="valor"
    class:activo={abierta || elegida}
    aria-label={etiqueta}
    aria-haspopup="listbox"
    aria-expanded={abierta}
    onclick={() => (abierta = !abierta)}
  >
    <span class="nombre" class:vacio={!elegida}>{elegida?.nombre ?? "Cualquiera"}</span>
    {#if elegida}<span class="cuenta">{fmt(elegida.fotos)}</span>{/if}
    <Icono nombre="desplegar" tamano={18} />
  </button>
  {#if abierta}
    <div class="menu" role="listbox" aria-label={etiqueta}>
      {#if opciones.length > 10}
        <input
          type="search"
          placeholder="Buscar"
          aria-label={`Buscar en ${etiqueta.toLowerCase()}`}
          bind:value={buscar}
        />
      {/if}
      <button type="button" role="option" aria-selected={!elegida} onclick={() => elegir(null)}>
        Cualquiera
      </button>
      {#each visibles as o (o.valor)}
        <button
          type="button"
          role="option"
          aria-selected={o.valor === valor}
          onclick={() => elegir(o.valor)}
        >
          <span class="nombre">{o.nombre}</span>
          <span class="cuenta">{fmt(o.fotos)}</span>
        </button>
      {/each}
      {#if visibles.length === 0}
        <p>Nada coincide</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .lista {
    position: relative;
    width: 20rem;
    max-width: 100%;
  }

  button {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--texto);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .valor {
    min-height: 2.4rem;
    padding: 0 0.75rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
  }

  .valor.activo {
    border-color: var(--acento);
  }

  .nombre {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nombre.vacio {
    color: var(--texto-suave);
  }

  .cuenta {
    color: var(--texto-suave);
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
  }

  .menu {
    position: absolute;
    z-index: 10;
    top: calc(100% + 0.25rem);
    left: 0;
    right: 0;
    max-height: 18rem;
    padding: 0.35rem;
    overflow: auto;
    border: 1px solid var(--borde);
    border-radius: 12px;
    background: var(--superficie);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.16);
  }

  .menu button {
    min-height: 2.4rem;
    padding: 0 0.75rem;
    border-radius: 6px;
  }

  .menu button:hover,
  .menu button:focus-visible {
    background: var(--superficie-alta);
  }

  .menu button[aria-selected="true"] {
    color: var(--acento);
    font-weight: 600;
  }

  .menu input {
    width: 100%;
    box-sizing: border-box;
    min-height: 2.2rem;
    margin-bottom: 0.25rem;
    padding: 0 0.7rem;
    border: 1px solid var(--borde);
    border-radius: 6px;
    background: var(--superficie-alta);
    color: var(--texto);
    font: inherit;
  }

  .menu p {
    margin: 0;
    padding: 0.5rem 0.75rem;
    color: var(--texto-suave);
  }
</style>
