<script lang="ts">
  // «Todos los lugares» (spec 026): los lugares agrupados por país, con la
  // cabecera «Explorar» para volver, como una colección abierta.
  import { lugares, type TarjetaLugar } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { abrirLugar, irA } from "#lib/navegacion.svelte.ts";
  import { agruparPorPais, textoLugares } from "./explorar";
  import TarjetaLugarVista from "./TarjetaLugar.svelte";

  let { version = 0 }: { version?: number } = $props();

  let tarjetas = $state<TarjetaLugar[] | null>(null);
  let error = $state("");

  $effect(() => {
    void version;
    lugares()
      .then((l) => {
        tarjetas = l;
        error = "";
      })
      .catch((e) => (error = String(e)));
  });

  const grupos = $derived(tarjetas ? agruparPorPais(tarjetas) : []);
</script>

<section class="todos">
  <header class="cabecera">
    <button type="button" class="volver" onclick={() => irA("explorar")}>
      <Icono nombre="anterior" tamano={18} />
      <span>Explorar</span>
    </button>
    <h1>Todos los lugares</h1>
    <p class="subtitulo">{tarjetas ? textoLugares(tarjetas.length) : ""}&nbsp;</p>
  </header>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else}
    <div class="paises">
      {#each grupos as g (g.code)}
        <section class="pais" aria-label={g.country}>
          <h2>{g.country}</h2>
          <ul>
            {#each g.places as t (t.place.id)}
              <li><TarjetaLugarVista tarjeta={t} onAbrir={(x) => abrirLugar(x.place)} /></li>
            {/each}
          </ul>
        </section>
      {/each}
    </div>
  {/if}
</section>

<style>
  .todos {
    height: 100%;
    overflow-y: auto;
    padding-bottom: 3rem;
  }

  .cabecera {
    padding: 1.25rem 4.5rem 0.25rem 2rem;
  }

  .volver {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: 32px;
    margin-left: -0.5rem;
    padding: 0 0.6rem 0 0.4rem;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--texto-suave);
    font-weight: 500;
    cursor: pointer;
  }

  .volver:hover {
    background: var(--superficie-alta);
  }

  h1 {
    margin: 0.4rem 0 0;
    font-size: 2rem;
    font-weight: 650;
    line-height: 1.3;
  }

  .subtitulo {
    margin: 0.15rem 0 0;
    color: var(--texto-suave);
  }

  .paises {
    padding: 0 2rem;
  }

  .pais {
    margin-top: 1.9rem;
  }

  h2 {
    margin: 0 0 0.8rem;
    font-size: 1.1rem;
    font-weight: 600;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 1.25rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .error {
    margin: 1.5rem 2rem;
    color: var(--error);
  }
</style>
