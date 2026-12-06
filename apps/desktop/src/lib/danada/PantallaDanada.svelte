<script lang="ts">
  // Pantalla de base dañada (spec 022): en vez de la cuadrícula, con la lista
  // de copias y el botón para volver a la más reciente que pasa la comprobación.
  import { onMount } from "svelte";
  import Icono from "../componentes/Icono.svelte";
  import {
    type Copia,
    type InfoBiblioteca,
    NOMBRE_TIPO,
    copias,
    datosCopia,
    fechaCopia,
    restaurarCopia,
  } from "../ajustes/copias";
  import { propuesta } from "./danada";

  let {
    ruta,
    onRestaurada,
    onOtra,
  }: {
    /** Carpeta de la biblioteca cuya base está dañada. */
    ruta: string;
    onRestaurada: (info: InfoBiblioteca) => void;
    /** Para dejar esta biblioteca y abrir otra. */
    onOtra: () => void;
  } = $props();

  let lista = $state<Copia[] | null>(null);
  let error = $state("");
  let restaurando = $state(false);
  let eligiendo = $state(false);
  let elegida = $state<string | null>(null);

  const buena = $derived(lista ? propuesta(lista) : null);
  const destino = $derived(
    eligiendo && elegida ? (lista?.find((c) => c.nombre === elegida) ?? null) : buena,
  );

  onMount(async () => {
    try {
      lista = await copias(ruta);
    } catch (e) {
      error = String(e);
      lista = [];
    }
  });

  async function restaurar() {
    if (!destino || restaurando) return;
    restaurando = true;
    error = "";
    try {
      onRestaurada(await restaurarCopia(destino.nombre, ruta));
    } catch (e) {
      error = String(e);
    } finally {
      restaurando = false;
    }
  }
</script>

<section class="danada">
  <div class="tarjeta">
    <div class="icono-grande"><Icono nombre="base" tamano={28} /></div>
    <h1>La base de datos de esta biblioteca está dañada</h1>
    <p class="explica">
      Tus fotos están bien: lo dañado son los álbumes, etiquetas, favoritos y demás datos de
      MNEMOS. {buena ? "Puedes volver a la última copia buena." : ""}
    </p>

    {#if lista && lista.length > 0}
      <ul class="caja">
        {#each lista as c (c.nombre)}
          <li class="copia">
            <label class:elegible={eligiendo && c.buena}>
              {#if eligiendo && c.buena}
                <input type="radio" name="copia" value={c.nombre} bind:group={elegida} />
              {/if}
              <span class="texto">
                <span class="nombre">
                  {fechaCopia(c.fecha)}
                  <span class="etiqueta {c.tipo}">{NOMBRE_TIPO[c.tipo]}</span>
                  {#if !c.buena}
                    <span class="estado mal"><Icono nombre="aviso" tamano={18} /> Dañada</span>
                  {/if}
                </span>
                <span class="pista">{datosCopia(c)}</span>
              </span>
            </label>
            {#if c.nombre === buena?.nombre}
              <span class="estado bien"><Icono nombre="marca" tamano={18} /> Buena</span>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if lista}
      <p class="explica">No hay copias de la base en <code>.mnemos/copias/</code>.</p>
    {/if}

    {#if lista && lista.length > 0 && !buena}
      <p class="error" role="alert">Ninguna copia pasa la comprobación, así que no se puede restaurar.</p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="acciones">
      <button type="button" class="primario" disabled={!destino || restaurando} onclick={restaurar}>
        <Icono nombre="restaurar" tamano={20} />
        {restaurando
          ? "Restaurando…"
          : eligiendo
            ? "Restaurar la copia elegida"
            : "Restaurar la copia más reciente"}
      </button>
      {#if (lista?.length ?? 0) > 1}
        <button
          type="button"
          class="secundario"
          disabled={restaurando}
          onclick={() => {
            eligiendo = !eligiendo;
            elegida = eligiendo ? (buena?.nombre ?? null) : null;
          }}
        >
          {eligiendo ? "Usar la más reciente" : "Elegir otra copia"}
        </button>
      {/if}
      <span class="ruta">{ruta}</span>
    </div>
    <button type="button" class="enlace" onclick={onOtra}>Abrir otra biblioteca</button>
  </div>
</section>

<style>
  .danada {
    display: grid;
    min-height: 100%;
    padding: 2rem;
    place-items: center;
    background: var(--fondo);
    overflow: auto;
  }

  .tarjeta {
    width: min(40rem, 100%);
  }

  .icono-grande {
    display: grid;
    width: 56px;
    height: 56px;
    margin-bottom: 1rem;
    border-radius: 50%;
    background: var(--error-suave);
    color: var(--error);
    place-items: center;
  }

  h1 {
    margin: 0 0 0.5rem;
    font-size: 1.6rem;
  }

  .explica {
    margin: 0 0 1rem;
    color: var(--texto-suave);
  }

  .caja {
    margin: 0;
    padding: 0.25rem 1.25rem;
    border: 1px solid var(--borde);
    border-radius: 12px;
    background: var(--superficie);
    list-style: none;
  }

  .copia {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.6rem 0;
    border-top: 1px solid var(--borde);
  }

  .copia:first-child {
    border-top: 0;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  label.elegible {
    cursor: pointer;
  }

  .texto {
    display: flex;
    flex-direction: column;
  }

  .nombre {
    font-weight: 600;
  }

  .pista {
    color: var(--texto-suave);
    font-size: 0.85rem;
  }

  .etiqueta {
    margin-left: 6px;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--superficie-alta);
    color: var(--texto-suave);
    font-size: 0.72rem;
    vertical-align: 1px;
  }

  .etiqueta.antes_de_migrar {
    background: var(--acento-suave);
    color: var(--acento);
  }

  .etiqueta.antes_de_restaurar {
    background: var(--aviso-suave);
    color: var(--aviso);
  }

  .estado {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.9rem;
    font-weight: 500;
  }

  .estado.mal {
    margin-left: 8px;
    color: var(--error);
  }

  .estado.bien {
    color: var(--bien);
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-top: 1.25rem;
  }

  .acciones button {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--objetivo);
    padding: 0 1.1rem;
    border-radius: 999px;
    font-weight: 600;
    cursor: pointer;
  }

  .primario {
    border: 0;
    background: var(--acento);
    color: var(--acento-texto);
  }

  .secundario {
    border: 1px solid var(--borde);
    background: var(--superficie);
    color: var(--texto);
  }

  .acciones button:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .ruta {
    margin-left: auto;
    color: var(--texto-suave);
    font-family: var(--fuente-mono);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }

  .enlace {
    margin-top: 0.75rem;
    padding: 0;
    border: 0;
    background: none;
    color: var(--texto-suave);
    font-size: 0.85rem;
    text-decoration: underline;
    cursor: pointer;
  }

  .error {
    margin: 0.75rem 0 0;
    color: var(--error);
    font-size: 0.9rem;
  }

  code {
    font-family: var(--fuente-mono);
  }
</style>
