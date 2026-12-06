<script lang="ts">
  // Ventana de Ajustes (spec 013): modal sobre la galería, cambios al momento.
  import Icono from "../componentes/Icono.svelte";
  import type { Tema } from "../biblioteca";
  import {
    ajustes,
    cambiarPantallaCompleta,
    cambiarTema,
    cancelarRestaurar,
    cerrarAjustes,
    confirmarRestaurar,
    pedirRestaurar,
    verCopias,
    volverDeCopias,
  } from "./estado.svelte";
  import {
    NOMBRE_TIPO,
    datosCopia,
    fechaCopia,
    momentoCopia,
    resumenCopias,
  } from "./copias";
  import { version } from "../../../package.json";

  const temas: { valor: Tema; nombre: string }[] = [
    { valor: "sistema", nombre: "Sistema" },
    { valor: "claro", nombre: "Claro" },
    { valor: "oscuro", nombre: "Oscuro" },
  ];

  // Esc cierra solo Ajustes: ni la búsqueda ni la selección de debajo.
  function alPulsar(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (ajustes.pendiente) cancelarRestaurar();
      else cerrarAjustes();
    }
  }

  // Al abrir, el foco entra en la ventana para que el teclado vaya a ella.
  function enfocar(nodo: HTMLElement) {
    nodo.focus();
  }
</script>

<svelte:window onkeydowncapture={(e) => ajustes.abierta && alPulsar(e)} />

{#if ajustes.abierta}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="fondo" onclick={(e) => e.target === e.currentTarget && cerrarAjustes()}>
    <div
      class="ventana"
      role="dialog"
      aria-modal="true"
      aria-labelledby="ajustes-titulo"
      tabindex="-1"
      use:enfocar
    >
      <header>
        {#if ajustes.vista === "copias"}
          <button type="button" class="volver" aria-label="Volver a Ajustes" onclick={volverDeCopias}>
            <Icono nombre="anterior" />
          </button>
        {/if}
        <h2 id="ajustes-titulo">{ajustes.vista === "copias" ? "Copias de la base" : "Ajustes"}</h2>
        <button type="button" class="cerrar" aria-label="Cerrar" onclick={cerrarAjustes}>
          <Icono nombre="cerrar" />
        </button>
      </header>

      {#if ajustes.vista === "copias"}
        <ul class="lista-copias">
          {#each ajustes.copias ?? [] as c (c.nombre)}
            <li class="copia">
              <div class="texto">
                <span class="nombre">
                  {fechaCopia(c.fecha)}
                  <span class="etiqueta {c.tipo}">{NOMBRE_TIPO[c.tipo]}</span>
                </span>
                <span class="pista">
                  {#if c.buena}{datosCopia(c)}{:else}Dañada: no se puede restaurar{/if}
                </span>
              </div>
              <button
                type="button"
                class="boton"
                disabled={!c.buena || ajustes.restaurando}
                onclick={() => pedirRestaurar(c)}
              >
                <Icono nombre="restaurar" tamano={18} />
                Restaurar
              </button>
            </li>
          {:else}
            <li class="pista vacia">Todavía no hay copias.</li>
          {/each}
        </ul>
        {#if ajustes.errorCopias}
          <p class="error" role="alert">{ajustes.errorCopias}</p>
        {/if}
        <p class="nota">
          Se guardan las 7 diarias, las 3 de antes de actualizar y las 3 de antes de restaurar
          más recientes, en <code>.mnemos/copias/</code>. Solo copian los álbumes, etiquetas,
          favoritos y demás datos de MNEMOS: tus fotos no se tocan.
        </p>
      {:else}
      <section>
        <h3>Apariencia</h3>
        <div class="fila">
          <div class="texto">
            <span>Tema</span>
            <span class="pista">«Sistema» sigue el modo claro u oscuro del equipo</span>
          </div>
          <div class="segmentado" role="radiogroup" aria-label="Tema">
            {#each temas as t (t.valor)}
              <button
                type="button"
                role="radio"
                aria-checked={ajustes.tema === t.valor}
                class:activo={ajustes.tema === t.valor}
                onclick={() => cambiarTema(t.valor)}
              >
                {t.nombre}
              </button>
            {/each}
          </div>
        </div>
      </section>

      <section>
        <h3>Ventana</h3>
        <div class="fila">
          <div class="texto">
            <span>Pantalla completa</span>
            <span class="pista">También con F11</span>
          </div>
          <button
            type="button"
            role="switch"
            class="interruptor"
            aria-label="Pantalla completa"
            aria-checked={ajustes.pantallaCompleta}
            onclick={cambiarPantallaCompleta}
          >
            <span class="bola"></span>
          </button>
        </div>
      </section>

      <section>
        <h3>Biblioteca</h3>
        <div class="fila">
          <div class="texto">
            <span>Copias de la base</span>
            <span class="pista">
              {ajustes.copias ? resumenCopias(ajustes.copias) : "Sin datos de copias"}
            </span>
          </div>
          <button type="button" class="boton" onclick={verCopias}>Ver copias</button>
        </div>
        {#if ajustes.errorCopias}
          <p class="error" role="alert">{ajustes.errorCopias}</p>
        {/if}
      </section>

      <footer>MNEMOS {version}</footer>
      {/if}
    </div>

    {#if ajustes.pendiente}
      <div class="velo" role="presentation">
        <div
          class="dialogo"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="restaurar-titulo"
          aria-describedby="restaurar-texto"
        >
          <h2 id="restaurar-titulo">
            ¿Restaurar la copia del {momentoCopia(ajustes.pendiente.fecha)}?
          </h2>
          <div id="restaurar-texto">
            <p>
              La biblioteca volverá a como estaba ese momento. Los álbumes, etiquetas, favoritos y
              fechas que hayas cambiado después se perderán.
            </p>
            <p>
              Antes se guarda una copia de la base actual por si quieres deshacerlo. Tus fotos no se
              tocan.
            </p>
          </div>
          <div class="acciones">
            <button
              type="button"
              class="texto-boton"
              disabled={ajustes.restaurando}
              onclick={cancelarRestaurar}
              use:enfocar
            >
              Cancelar
            </button>
            <button
              type="button"
              class="primario"
              disabled={ajustes.restaurando}
              onclick={confirmarRestaurar}
            >
              {ajustes.restaurando ? "Restaurando…" : "Restaurar"}
            </button>
          </div>
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .fondo {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    place-items: center;
    padding: 1rem;
    background: rgba(0, 0, 0, 0.4);
  }

  .ventana {
    outline: none;
    width: min(32rem, 100%);
    max-height: calc(100vh - 2rem);
    overflow: auto;
    padding: 0.5rem 1.5rem 1rem;
    border: 1px solid var(--borde);
    border-radius: 12px;
    background: var(--superficie);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.25);
  }

  .volver {
    display: grid;
    place-items: center;
    width: var(--objetivo);
    height: var(--objetivo);
    margin-left: -0.75rem;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  .volver:hover {
    background: var(--superficie-alta);
  }

  header h2 {
    flex: 1;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: var(--barra-alto);
  }

  h2 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 600;
  }

  .cerrar {
    display: grid;
    place-items: center;
    width: var(--objetivo);
    height: var(--objetivo);
    margin-right: -0.75rem;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  .cerrar:hover {
    background: var(--superficie-alta);
  }

  section {
    padding: 0.75rem 0;
    border-top: 1px solid var(--borde);
  }

  h3 {
    margin: 0 0 0.5rem;
    color: var(--texto-suave);
    font-size: 0.8rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .fila {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    min-height: var(--objetivo);
  }

  .texto {
    display: flex;
    flex-direction: column;
  }

  .pista {
    color: var(--texto-suave);
    font-size: 0.85rem;
  }

  .segmentado {
    display: flex;
    flex: none;
    padding: 3px;
    border-radius: 999px;
    background: var(--superficie-alta);
  }

  .segmentado button {
    min-height: 34px;
    padding: 0 0.9rem;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--texto-suave);
    cursor: pointer;
  }

  .segmentado button.activo {
    background: var(--superficie);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.18);
    color: var(--texto);
    font-weight: 600;
  }

  .interruptor {
    position: relative;
    flex: none;
    width: 44px;
    height: 26px;
    border: 0;
    border-radius: 999px;
    background: var(--borde);
    cursor: pointer;
    transition: background 0.15s;
  }

  .interruptor[aria-checked="true"] {
    background: var(--acento);
  }

  .bola {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
    transition: transform 0.15s;
  }

  .interruptor[aria-checked="true"] .bola {
    transform: translateX(18px);
  }

  .boton {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 0.4rem;
    min-height: var(--objetivo);
    padding: 0 1rem;
    border: 1px solid var(--borde);
    border-radius: 999px;
    background: var(--superficie);
    color: var(--texto);
    font-weight: 600;
    cursor: pointer;
  }

  .boton:hover:not(:disabled) {
    background: var(--superficie-alta);
  }

  .boton:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .lista-copias {
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--borde);
    list-style: none;
  }

  .copia {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--borde);
  }

  .vacia {
    padding: 1rem 0;
  }

  .nombre {
    font-weight: 600;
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

  .nota {
    margin: 0.75rem 0 0;
    color: var(--texto-suave);
    font-size: 0.85rem;
  }

  .nota code {
    font-family: var(--fuente-mono);
  }

  .error {
    margin: 0.5rem 0 0;
    color: var(--error);
    font-size: 0.85rem;
  }

  .velo {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    padding: 1rem;
    background: rgba(0, 0, 0, 0.35);
  }

  .dialogo {
    width: min(28rem, 100%);
    padding: 1.4rem 1.5rem 1.1rem;
    border: 1px solid var(--borde);
    border-radius: 16px;
    background: var(--superficie);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.3);
  }

  .dialogo h2 {
    margin: 0 0 0.6rem;
    font-size: 1.15rem;
  }

  .dialogo p {
    margin: 0 0 0.6rem;
    color: var(--texto-suave);
  }

  .acciones {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1rem;
  }

  .acciones button {
    min-height: var(--objetivo);
    padding: 0 1.1rem;
    border: 0;
    border-radius: 999px;
    cursor: pointer;
    font-weight: 600;
  }

  .acciones .texto-boton {
    background: transparent;
    color: var(--acento);
  }

  .acciones .primario {
    background: var(--acento);
    color: var(--acento-texto);
  }

  .acciones button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  footer {
    padding-top: 0.75rem;
    border-top: 1px solid var(--borde);
    color: var(--texto-suave);
    font-size: 0.8rem;
  }
</style>
