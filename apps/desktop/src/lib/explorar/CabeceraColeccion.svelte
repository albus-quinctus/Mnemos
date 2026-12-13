<script lang="ts">
  // Cabecera de una colección o un recuerdo abierto desde Explorar (spec 021):
  // volver a Explorar, el nombre y «N elementos». No se puede renombrar ni
  // borrar. En «Archivos grandes» (spec 028): «N archivos · 23,4 GB». En «Con
  // problemas» (decisión 012), el filtro «Todas · Faltan · Dañadas».
  import { explorar, vistaMeses } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import BotonDiapositivas from "#lib/diapositivas/BotonDiapositivas.svelte";
  import { abrirAjustes } from "#lib/ajustes/estado.svelte.ts";
  import {
    abrirEnExplorar,
    irA,
    navegacion,
    type AbiertoEnExplorar,
  } from "#lib/navegacion.svelte.ts";
  import {
    coleccionDe,
    esConProblemas,
    FILTROS_PROBLEMAS,
    textoElementos,
    textoGrandes,
  } from "./explorar";

  let { abierto, version = 0 }: { abierto: AbiertoEnExplorar; version?: number } = $props();

  let total = $state<number | null>(null);
  // Suma de los tamaños, solo en «Archivos grandes».
  let bytes = $state<number | null>(null);

  // Al abrir y cada vez que cambian datos de fotos (`version`).
  $effect(() => {
    void version;
    const vista = abierto.vista;
    vistaMeses(vista)
      .then((meses) => (total = meses.reduce((suma, m) => suma + m.photos, 0)))
      .catch(() => (total = null));
    if (coleccionDe(vista) !== "grandes") {
      bytes = null;
      return;
    }
    explorar()
      .then((datos) => {
        const tarjeta = datos.collections.find((c) => c.collection === "grandes");
        bytes = tarjeta?.total_bytes ?? null;
      })
      .catch(() => (bytes = null));
  });

  // Desde Ajustes («Con problemas») se vuelve a Fotos y se reabre Ajustes.
  function volver() {
    if (abierto.origen === "ajustes") {
      irA("fotos");
      void abrirAjustes();
    } else {
      irA("explorar");
    }
  }

  // Cada filtro de «Con problemas» es su propia vista; cambiarlo quita la
  // selección, como cambiar de vista.
  const conProblemas = $derived(esConProblemas(abierto.vista));
  const filtro = $derived(coleccionDe(abierto.vista));

  // El pase de diapositivas (spec 028) se ofrece en los recuerdos.
  const recuerdo = $derived(typeof abierto.vista === "object" && "rango" in abierto.vista);

  const subtitulo = $derived.by(() => {
    const cuenta =
      total === null ? null : bytes === null ? textoElementos(total) : textoGrandes(total, bytes);
    const partes = abierto.detalleDelante
      ? [abierto.detalle ?? null, cuenta]
      : [cuenta, abierto.detalle ?? null];
    return partes.filter((t) => t !== null).join(" · ");
  });
</script>

<header class="cabecera">
  <button type="button" class="volver" onclick={volver}>
    <Icono nombre="anterior" tamano={18} />
    <span>{abierto.origen === "ajustes" ? "Ajustes" : "Explorar"}</span>
  </button>
  <div class="fila">
    <div class="textos">
      <h1>{abierto.titulo}</h1>
      <p class="subtitulo">{subtitulo}&nbsp;</p>
    </div>
    {#if recuerdo}
      <div class="acciones-cab">
        <BotonDiapositivas
          vista={abierto.vista}
          ayuda="Ver el recuerdo a pantalla completa"
          {version}
          tapada={navegacion.pila !== null}
        />
      </div>
    {/if}
  </div>
  {#if conProblemas}
    <div class="seg" role="radiogroup" aria-label="Qué problemas enseñar">
      {#each FILTROS_PROBLEMAS as f (f.coleccion)}
        <button
          type="button"
          role="radio"
          aria-checked={filtro === f.coleccion}
          onclick={() =>
            filtro !== f.coleccion &&
            abrirEnExplorar({ ...abierto, vista: { coleccion: f.coleccion } })}
        >
          {f.texto}
        </button>
      {/each}
    </div>
  {/if}
</header>

<style>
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

  .fila {
    display: flex;
    align-items: flex-start;
    gap: 1rem;
    margin-top: 0.4rem;
  }

  .textos {
    flex: 1;
    min-width: 0;
  }

  .acciones-cab {
    display: flex;
    align-items: center;
    margin-top: 0.3rem;
  }

  h1 {
    margin: 0;
    overflow: hidden;
    font-size: 2rem;
    font-weight: 650;
    line-height: 1.3;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .subtitulo {
    margin: 0.15rem 0 0;
    color: var(--texto-suave);
  }

  /* Como el «Tipo» del panel de filtros de la búsqueda (spec 024). */
  .seg {
    display: inline-flex;
    margin-top: 0.6rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    overflow: hidden;
  }

  .seg button {
    min-height: 2.4rem;
    padding: 0 0.9rem;
    border: 0;
    border-right: 1px solid var(--borde);
    background: var(--superficie);
    color: var(--texto);
    font: inherit;
    cursor: pointer;
  }

  .seg button:last-child {
    border-right: 0;
  }

  .seg button[aria-checked="true"] {
    background: var(--acento-suave);
    color: var(--acento);
    font-weight: 600;
  }
</style>
