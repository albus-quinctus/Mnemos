<script lang="ts">
  // Sustituye a la barra superior mientras hay selección (spec 006).
  import Icono from "#lib/componentes/Icono.svelte";
  import MenuAnadirAlbum from "#lib/albumes/MenuAnadirAlbum.svelte";
  import MenuEtiquetar from "#lib/etiquetas/MenuEtiquetar.svelte";
  import {
    etiquetaAbierta,
    nombreEtiquetaAbierta,
    quitarSeleccionDeEtiqueta,
  } from "#lib/etiquetas/acciones.svelte.ts";
  import { limpiarSeleccion, seleccion } from "./seleccion.svelte";
  import {
    albumAbierto,
    alternarArchivo,
    apilarSeleccion,
    desapilarSeleccion,
    fotosSeleccionadas,
    pilasSeleccionadas,
    pistaApilar,
    alternarFavoritos,
    avisos,
    tocaDesarchivar,
    enPapelera,
    enviarSeleccionAPapelera,
    quitarSeleccionDeAlbum,
    restaurarSeleccion,
    todasFavoritas,
  } from "./acciones.svelte";
  import { borrado, pedirEliminar } from "#lib/papelera/papelera.svelte.ts";
  import { olvidables, pedirOlvidar } from "#lib/desaparecidas/olvidar.svelte.ts";
  import { usarSeleccionComoPortada } from "#lib/pilas/acciones.svelte.ts";
  import { pilaDeLaSeleccion } from "#lib/pilas/alcance.ts";
  import type { TamanoExportacion } from "#lib/biblioteca.ts";
  import {
    descargarSeleccion,
    enCurso,
    exportarVarias,
  } from "#lib/exportacion/exportacion.svelte.ts";
  import { algunaConMovimiento, exportarMovimiento } from "#lib/movimiento/movimiento.svelte.ts";

  const cuantas = $derived(seleccion.ids.size);
  // Pilas (spec 023): cuántas fotos hay de verdad tras las tarjetas elegidas.
  const totalFotos = $derived(fotosSeleccionadas());
  // Dentro de la pila abierta (spec 023): portada en lugar de apilar.
  const dentroDePila = $derived(pilaDeLaSeleccion() !== null);
  const hayPilas = $derived(pilasSeleccionadas().length > 0);
  const pista = $derived(pistaApilar());
  const quitar = $derived(todasFavoritas());
  const desarchivar = $derived(tocaDesarchivar());
  const papelera = $derived(enPapelera());
  const enAlbum = $derived(albumAbierto() !== null);
  const enEtiqueta = $derived(etiquetaAbierta() !== null);
  // «Con problemas» (decisión 012): las que faltan se pueden olvidar.
  const aOlvidar = $derived(olvidables().length);

  // Exportar (spec 017): el mismo menú que el visor.
  // «Incluir el movimiento» (spec 025) solo sale si alguna foto lo tiene.
  const conMovimiento = $derived(algunaConMovimiento(seleccion.ids));
  let menuExportar = $state(false);
  let menu = $state<HTMLDivElement>();

  function exportarComo(tamano: TamanoExportacion) {
    menuExportar = false;
    void exportarVarias([...seleccion.ids], tamano, exportarMovimiento.incluir);
  }

  function descargar() {
    menuExportar = false;
    void descargarSeleccion([...seleccion.ids]);
  }

  function alPulsarFuera(e: PointerEvent) {
    if (menuExportar && menu && !menu.contains(e.target as Node)) menuExportar = false;
  }

  function alPulsarTecla(e: KeyboardEvent) {
    if (e.key === "Escape" && menuExportar) {
      menuExportar = false;
      e.stopPropagation();
    }
  }
</script>

<svelte:window onpointerdown={alPulsarFuera} onkeydowncapture={alPulsarTecla} />

<!-- Con «Apilar» y «Desapilar» hay botones de más (spec 023). -->
<header
  class:en-album={enAlbum || enEtiqueta || cuantas >= 2 || hayPilas}
  class:muchos={(enAlbum || enEtiqueta) && (cuantas >= 2 || hayPilas)}
>
  <button
    type="button"
    class="boton solo"
    aria-label="Quitar la selección"
    title="Quitar la selección (Esc)"
    onclick={limpiarSeleccion}
  >
    <Icono nombre="cerrar" />
  </button>
  <span class="cuenta" aria-live="polite">
    {cuantas.toLocaleString("es")}
    <span class="palabra">{cuantas === 1 ? "seleccionada" : "seleccionadas"}</span>
    {#if totalFotos !== cuantas}
      <span class="total">({totalFotos.toLocaleString("es")} fotos)</span>
    {/if}
  </span>
  {#if papelera}
    <!-- En la Papelera (spec 015): restaurar o borrar del disco. -->
    <button
      type="button"
      class="boton"
      disabled={avisos.ocupado || borrado.enCurso}
      onclick={restaurarSeleccion}
    >
      <Icono nombre="restaurar" />
      <span>Restaurar</span>
    </button>
    <button
      type="button"
      class="boton peligro"
      disabled={avisos.ocupado || borrado.enCurso}
      onclick={() => pedirEliminar([...seleccion.ids])}
    >
      <Icono nombre="papelera" />
      <span>Eliminar para siempre</span>
    </button>
  {:else}
    {#if aOlvidar > 0}
      <!-- Fotos que faltan (decisión 012): quitar sus filas, sin tocar archivos. -->
      <button
        type="button"
        class="boton peligro"
        title="Quitar de la biblioteca las fotos que no están en el disco"
        disabled={avisos.ocupado}
        onclick={pedirOlvidar}
      >
        <Icono nombre="menos" />
        <span>Olvidar</span>
      </button>
    {/if}
    <!-- Pilas (spec 023). -->
    {#if dentroDePila}
      <button
        type="button"
        class="boton"
        title={cuantas === 1 ? "Usar como portada de la pila" : "Elige una sola foto"}
        disabled={avisos.ocupado || cuantas !== 1}
        onclick={usarSeleccionComoPortada}
      >
        <Icono nombre="portada" />
        <span>Usar como portada</span>
      </button>
    {/if}
    {#if !dentroDePila && cuantas >= 2}
      <button
        type="button"
        class="boton"
        title={pista ?? "Apilar: una sola tarjeta para todas"}
        disabled={avisos.ocupado || pista !== null}
        onclick={apilarSeleccion}
      >
        <Icono nombre="pila" />
        <span>Apilar</span>
      </button>
    {/if}
    {#if !dentroDePila && hayPilas}
      <button
        type="button"
        class="boton"
        title="Desapilar: las fotos vuelven a ir sueltas"
        disabled={avisos.ocupado}
        onclick={desapilarSeleccion}
      >
        <Icono nombre="desapilar" />
        <span>Desapilar</span>
      </button>
    {/if}
    <!-- Álbumes (spec 014) y etiquetas (spec 016). -->
    <MenuAnadirAlbum />
    <MenuEtiquetar />
    {#if enEtiqueta}
      <button
        type="button"
        class="boton"
        title={`Quitar de «${nombreEtiquetaAbierta()}»`}
        disabled={avisos.ocupado}
        onclick={quitarSeleccionDeEtiqueta}
      >
        <Icono nombre="etiqueta-menos" />
        <span>Quitar de «{nombreEtiquetaAbierta()}»</span>
      </button>
    {/if}
    {#if enAlbum}
      <button
        type="button"
        class="boton"
        title="Quitar del álbum"
        disabled={avisos.ocupado}
        onclick={quitarSeleccionDeAlbum}
      >
        <Icono nombre="album-menos" />
        <span>Quitar del álbum</span>
      </button>
    {/if}
    <button
      type="button"
      class="boton"
      title={quitar ? "Quitar de Favoritos" : "Añadir a Favoritos"}
      disabled={avisos.ocupado}
      onclick={alternarFavoritos}
    >
      <Icono nombre="estrella" relleno={quitar} />
      <span>{quitar ? "Quitar de Favoritos" : "Añadir a Favoritos"}</span>
    </button>
    <button
      type="button"
      class="boton"
      title={desarchivar ? "Desarchivar" : "Archivar"}
      disabled={avisos.ocupado}
      onclick={alternarArchivo}
    >
      <Icono nombre={desarchivar ? "desarchivar" : "archivo"} />
      <span>{desarchivar ? "Desarchivar" : "Archivar"}</span>
    </button>
    <button
      type="button"
      class="boton"
      title="Enviar a la papelera (Supr)"
      disabled={avisos.ocupado}
      onclick={enviarSeleccionAPapelera}
    >
      <Icono nombre="papelera" />
      <span>Papelera</span>
    </button>
  {/if}
  <div class="exportar" bind:this={menu}>
    <button
      type="button"
      class="boton"
      class:activo={menuExportar}
      aria-haspopup="menu"
      aria-expanded={menuExportar}
      title="Descargar o exportar"
      disabled={enCurso()}
      onclick={() => (menuExportar = !menuExportar)}
    >
      <Icono nombre="exportar" />
      <span>Exportar</span>
    </button>
    {#if menuExportar}
      <div class="menu" role="menu" aria-label="Exportar">
        <button type="button" role="menuitem" onclick={descargar}>
          Descargar
          <span>A Descargas, en tamaño original (Mayús + D)</span>
        </button>
        <hr />
        <button type="button" role="menuitem" onclick={() => exportarComo("original")}>
          Tamaño original
          <span>Los archivos tal cual, con sus datos</span>
        </button>
        <button type="button" role="menuitem" onclick={() => exportarComo("reducida")}>
          Tamaño reducido (2048 px)
          <span>JPEG para compartir, sin ubicación</span>
        </button>
        {#if conMovimiento}
          <!-- Spec 025: marcada por defecto y recordada mientras la app está abierta. -->
          <label class="casilla-menu">
            <input type="checkbox" bind:checked={exportarMovimiento.incluir} />
            <div>
              Incluir el movimiento
              <span>El vídeo de cada foto con movimiento, junto a ella</span>
            </div>
          </label>
        {/if}
      </div>
    {/if}
  </div>
</header>

<style>
  header {
    /* Con muchos botones y poco ancho, los botones se quedan en icono. */
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    height: var(--barra-alto);
    padding: 0 1.5rem 0 1rem;
    border-bottom: 1px solid var(--borde);
    background: var(--acento-suave);
    color: var(--texto);
  }

  .total {
    margin-left: 0.25rem;
    color: var(--texto-suave);
    font-weight: 500;
  }

  .cuenta {
    min-width: 0;
    margin-right: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 1rem;
    font-weight: 600;
  }

  .boton {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    min-width: var(--objetivo);
    height: var(--objetivo);
    padding: 0 0.9rem;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--texto);
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }

  /* El texto se oculta a la vista, no a los lectores de pantalla; el
     `title` del botón lo enseña al pasar el ratón. */
  @container (max-width: 1120px) {
    header :global(.boton > span) {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }

    header :global(.boton) {
      width: var(--objetivo);
      padding: 0;
    }
  }

  /* Dentro de un álbum o de una etiqueta hay un botón más. */
  @container (max-width: 1320px) {
    header.en-album :global(.boton > span) {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }

    header.en-album :global(.boton) {
      width: var(--objetivo);
      padding: 0;
    }
  }

  /* Álbum o etiqueta y además los botones de pilas. */
  @container (max-width: 1500px) {
    header.muchos :global(.boton > span) {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }

    header.muchos :global(.boton) {
      width: var(--objetivo);
      padding: 0;
    }
  }

  /* Ventana estrecha (media pantalla en un portátil): menos aire y solo el
     número, para que quepan todos los botones, también «Exportar». */
  @container (max-width: 820px) {
    /* El hueco entre botones lo pone el `gap` de la barra, que no se puede
       cambiar desde aquí: se recoge con un margen negativo. */
    header > :global(*:not(:first-child)) {
      margin-left: -0.5rem;
    }
  }

  @container (max-width: 640px) {
    .palabra {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }

  .boton.solo {
    width: var(--objetivo);
    padding: 0;
  }

  .boton:hover:not(:disabled) {
    background: var(--superficie-alta);
  }

  .boton.peligro {
    color: var(--error);
  }

  .boton.activo {
    background: var(--superficie-alta);
  }

  .exportar {
    position: relative;
  }

  .menu {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 5;
    display: grid;
    min-width: 270px;
    padding: 6px;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);
  }

  .menu button {
    display: grid;
    gap: 2px;
    padding: 8px 12px;
    border: 0;
    border-radius: calc(var(--radio) - 2px);
    background: transparent;
    color: var(--texto);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover,
  .menu button:focus-visible {
    background: var(--superficie-alta);
    outline: none;
  }

  .menu hr {
    width: 100%;
    margin: 6px 0;
    border: 0;
    border-top: 1px solid var(--borde);
  }

  .menu span {
    color: var(--texto-suave);
    font-size: 0.8rem;
  }

  .casilla-menu {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-top: 4px;
    padding: 8px 12px;
    border-top: 1px solid var(--borde);
    cursor: pointer;
  }

  .casilla-menu input {
    margin: 3px 0 0;
    accent-color: var(--acento);
  }

  .casilla-menu div {
    display: grid;
    gap: 2px;
  }

  .boton:disabled {
    opacity: 0.6;
    cursor: default;
  }
</style>
