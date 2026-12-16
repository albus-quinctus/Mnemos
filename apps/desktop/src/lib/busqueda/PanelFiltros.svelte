<script lang="ts">
  import { onMount } from "svelte";
  import {
    alternarPanel,
    borrarFiltros,
    busqueda,
    cargarOpciones,
    ponerFiltros,
  } from "./busqueda.svelte";
  import { TIPOS, conCamara, objetivosDe, sinFiltros } from "./filtros";
  import Lista from "./Lista.svelte";
  import Icono from "#lib/componentes/Icono.svelte";

  // Panel de filtros bajo la barra superior (spec 024). Los cambios se aplican
  // solos, con la misma espera que el texto.
  const f = $derived(busqueda.filtros);
  const opciones = $derived(busqueda.opciones);
  const camaras = $derived(
    (opciones?.camaras ?? []).map((c) => ({ valor: c.nombre, nombre: c.nombre, fotos: c.fotos })),
  );
  const objetivos = $derived(
    opciones ? objetivosDe(opciones, f.camara).map((o) => ({ valor: o.nombre, ...o })) : [],
  );
  const albumes = $derived(
    (opciones?.albumes ?? []).map((a) => ({ valor: a.id, nombre: a.nombre, fotos: a.fotos })),
  );
  const etiquetas = $derived(
    (opciones?.etiquetas ?? []).map((e) => ({ valor: e.id, nombre: e.nombre, fotos: e.fotos })),
  );

  onMount(() => {
    cargarOpciones();
  });

  // Esc cierra el panel antes de que nadie más lo vea (el campo de búsqueda
  // y la cuadrícula lo usarían para borrar la búsqueda).
  function alPulsar(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    // Con una lista abierta, Esc cierra solo la lista.
    if (document.querySelector(".panel-filtros [role='listbox']")) return;
    e.stopPropagation();
    e.preventDefault();
    alternarPanel(false);
  }

  // Pulsar fuera cierra el panel, salvo en el botón «Filtros», que ya lo alterna.
  function alPulsarFuera(e: PointerEvent) {
    const destino = e.target as Element | null;
    if (destino?.closest(".panel-filtros, .boton-filtros")) return;
    alternarPanel(false);
  }

  const fmt = (n: number | null) => (n === null ? "" : n.toLocaleString("es"));
</script>

<svelte:window onkeydowncapture={alPulsar} onpointerdown={alPulsarFuera} />

<div class="panel-filtros" role="dialog" aria-label="Filtros">
  <span class="et">Tipo</span>
  <div class="seg" role="radiogroup" aria-label="Tipo">
    {#each TIPOS as t (t.texto)}
      <button
        type="button"
        role="radio"
        aria-checked={(f.tipo ?? null) === t.valor}
        onclick={() => ponerFiltros({ ...f, tipo: t.valor })}
      >
        {t.texto}
      </button>
    {/each}
  </div>

  <span class="et">Cámara</span>
  <Lista
    etiqueta="Cámara"
    opciones={camaras}
    valor={f.camara}
    onElegir={(v) => opciones && ponerFiltros(conCamara(f, v as string | null, opciones))}
  />

  <span class="et">Objetivo</span>
  <Lista
    etiqueta="Objetivo"
    opciones={objetivos}
    valor={f.objetivo}
    onElegir={(v) => ponerFiltros({ ...f, objetivo: v as string | null })}
  />

  <span class="et">Fechas</span>
  <div class="fechas">
    <!-- Vacío, WebKit enseña la fecha de hoy como si estuviera puesta: se
         tapa entero con «Desde» o «Hasta» hasta que se pulsa el campo (los
         clics pasan a través y lo enfocan). -->
    <span class="fecha" class:vacia={!f.desde}>
      <input
        type="date"
        aria-label="Desde"
        value={f.desde ?? ""}
        max={f.hasta || undefined}
        onchange={(e) => ponerFiltros({ ...f, desde: e.currentTarget.value || null })}
      />
      <span class="hueco" aria-hidden="true">Desde <Icono nombre="calendario" tamano={16} /></span>
    </span>
    <span aria-hidden="true">–</span>
    <span class="fecha" class:vacia={!f.hasta}>
      <input
        type="date"
        aria-label="Hasta"
        value={f.hasta ?? ""}
        min={f.desde || undefined}
        onchange={(e) => ponerFiltros({ ...f, hasta: e.currentTarget.value || null })}
      />
      <span class="hueco" aria-hidden="true">Hasta <Icono nombre="calendario" tamano={16} /></span>
    </span>
  </div>

  <span class="et">Solo favoritas</span>
  <button
    type="button"
    role="switch"
    class="interruptor"
    aria-label="Solo favoritas"
    aria-checked={!!f.favoritas}
    onclick={() => ponerFiltros({ ...f, favoritas: !f.favoritas })}
  ></button>

  <span class="et">Álbum</span>
  <Lista
    etiqueta="Álbum"
    opciones={albumes}
    valor={f.album}
    onElegir={(v) => ponerFiltros({ ...f, album: v as number | null })}
  />

  <span class="et">Etiqueta</span>
  <Lista
    etiqueta="Etiqueta"
    opciones={etiquetas}
    valor={f.etiqueta}
    onElegir={(v) => ponerFiltros({ ...f, etiqueta: v as number | null })}
  />

  <div class="pie">
    <span>
      {#if busqueda.resultados !== null}
        {fmt(busqueda.resultados)} {busqueda.resultados === 1 ? "resultado" : "resultados"}
      {/if}
    </span>
    <button type="button" class="enlace" disabled={sinFiltros(f)} onclick={borrarFiltros}>
      Borrar filtros
    </button>
  </div>
</div>

<style>
  .panel-filtros {
    position: absolute;
    z-index: 6;
    top: 0.5rem;
    left: 1.5rem;
    display: grid;
    grid-template-columns: 9.5rem 1fr;
    align-items: center;
    gap: 1rem 0.5rem;
    width: min(41rem, calc(100% - 3rem));
    box-sizing: border-box;
    padding: 1.25rem 1.4rem;
    border: 1px solid var(--borde);
    border-radius: 14px;
    background: var(--superficie);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.16);
  }

  .et {
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  button {
    font: inherit;
    cursor: pointer;
  }

  .seg {
    display: inline-flex;
    justify-self: start;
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
  }

  .seg button:last-child {
    border-right: 0;
  }

  .seg button[aria-checked="true"] {
    background: var(--acento-suave);
    color: var(--acento);
    font-weight: 600;
  }

  .fechas {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .fecha {
    position: relative;
    display: inline-flex;
  }

  /* Una capa opaca con el mismo aspecto que el campo: no depende de los
     pseudoelementos de WebKit, que en WebKitGTK no bastaban para ocultar la
     fecha de hoy. */
  .hueco {
    display: none;
    position: absolute;
    inset: 0;
    box-sizing: border-box;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0 0.6rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    color: var(--texto-suave);
    pointer-events: none;
  }

  .vacia:not(:focus-within) .hueco {
    display: flex;
  }

  .fechas input {
    min-height: 2.4rem;
    box-sizing: border-box;
    padding: 0 0.6rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    color: var(--texto);
    font: inherit;
  }

  .interruptor {
    position: relative;
    width: 2.5rem;
    height: 1.4rem;
    padding: 0;
    border: 0;
    border-radius: 0.7rem;
    background: var(--borde);
  }

  .interruptor::after {
    content: "";
    position: absolute;
    top: 0.125rem;
    left: 0.125rem;
    width: 1.15rem;
    height: 1.15rem;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.3);
    transition: left 0.12s;
  }

  .interruptor[aria-checked="true"] {
    background: var(--acento);
  }

  .interruptor[aria-checked="true"]::after {
    left: 1.25rem;
  }

  .pie {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 0.25rem;
    padding-top: 0.9rem;
    border-top: 1px solid var(--borde);
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  .enlace {
    border: 0;
    background: transparent;
    color: var(--acento);
  }

  .enlace:disabled {
    color: var(--texto-suave);
    opacity: 0.6;
    cursor: default;
  }
</style>
