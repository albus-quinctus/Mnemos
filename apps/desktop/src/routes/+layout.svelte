<script lang="ts">
  import "#lib/estilos/tokens.css";
  import BarraSuperior from "#lib/componentes/BarraSuperior.svelte";
  import MenuLateral from "#lib/componentes/MenuLateral.svelte";
  import { busqueda } from "#lib/busqueda/busqueda.svelte.ts";
  import PanelFiltros from "#lib/busqueda/PanelFiltros.svelte";
  import Pastillas from "#lib/busqueda/Pastillas.svelte";
  import { escucharExportacion } from "#lib/exportacion/exportacion.svelte.ts";
  import ProgresoExportacion from "#lib/exportacion/ProgresoExportacion.svelte";
  import { escucharImportacion } from "#lib/importacion/importacion.svelte.ts";
  import ProgresoImportacion from "#lib/importacion/ProgresoImportacion.svelte";
  import Ajustes from "#lib/ajustes/Ajustes.svelte";
  import { ajustes } from "#lib/ajustes/estado.svelte.ts";
  import { esTeclaPantallaCompleta, pantallaCompleta } from "#lib/ajustes/pantalla.ts";
  import Aviso from "#lib/seleccion/Aviso.svelte";
  import BarraSeleccion from "#lib/seleccion/BarraSeleccion.svelte";
  import Confirmar from "#lib/papelera/Confirmar.svelte";
  import { escucharTrabajos } from "#lib/explorar/estado.svelte.ts";
  import { escucharMetadatos } from "#lib/metadatos/metadatos.svelte.ts";
  import { escucharMovimiento } from "#lib/movimiento/movimiento.svelte.ts";
  import { escucharPapelera } from "#lib/papelera/papelera.svelte.ts";
  import { haySeleccion } from "#lib/seleccion/seleccion.svelte.ts";
  import { onMount } from "svelte";
  import { bloquearMenuNativo } from "#lib/menu-contextual.ts";
  import Diapositivas from "#lib/diapositivas/Diapositivas.svelte";
  import { cerrarPase, pase } from "#lib/diapositivas/abrir.svelte.ts";

  let { children } = $props();

  onMount(() => {
    escucharImportacion();
    escucharPapelera();
    escucharMetadatos();
    escucharMovimiento();
    escucharTrabajos();
    escucharExportacion();
  });

  // F11 alterna la pantalla completa en cualquier pantalla (spec 013): en la
  // fase de captura, para que valga también en el visor, el editor y los campos
  // de texto, y sin escribir nada en ellos.
  function alPulsar(e: KeyboardEvent) {
    if (!esTeclaPantallaCompleta(e)) return;
    e.preventDefault();
    // Con Ajustes abierta, el interruptor sigue a la tecla.
    pantallaCompleta().then((estado) => {
      if (estado !== null) ajustes.pantallaCompleta = estado;
    });
  }

  function alMenuContextual(e: MouseEvent) {
    if (bloquearMenuNativo(e.target, import.meta.env.DEV)) e.preventDefault();
  }
</script>

<svelte:window onkeydowncapture={alPulsar} oncontextmenu={alMenuContextual} />

<div class="galeria">
  <MenuLateral />
  <div class="columna">
    {#if haySeleccion()}
      <BarraSeleccion />
    {:else}
      <BarraSuperior />
      <Pastillas />
      <!-- El panel flota bajo la barra y las pastillas, sobre la cuadrícula. -->
      {#if busqueda.panelAbierto}
        <div class="ancla"><PanelFiltros /></div>
      {/if}
    {/if}
    <main>
      {@render children()}
    </main>
  </div>
</div>

<ProgresoImportacion />
<ProgresoExportacion />
<Ajustes />
<Aviso />
<Confirmar />
<!-- El pase de diapositivas (spec 028), encima de todo. -->
{#if pase.abierto}
  {#key pase.abierto}
    <Diapositivas lista={pase.abierto.lista} desde={pase.abierto.desde} onSalir={cerrarPase} />
  {/key}
{/if}

<style>
  .galeria {
    display: grid;
    grid-template-columns: var(--menu-ancho) 1fr;
    height: 100vh;
  }

  .columna {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .ancla {
    position: relative;
    z-index: 6;
    height: 0;
  }

  main {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
</style>
