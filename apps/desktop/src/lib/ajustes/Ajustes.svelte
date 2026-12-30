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
  import {
    cancelar,
    cargarComprobacion,
    comprobacion,
    empezarComprobacion,
    enMarcha,
    importarSobrantes,
    verProblemas,
  } from "./comprobacion.svelte";
  import {
    hayProblemas,
    momento,
    porcentaje,
    textoAvance,
    textoLeido,
    textoRestante,
    textoReubicadas,
  } from "./comprobar";
  import { numero } from "./copias";
  import { CREDITO_LUGARES } from "../explorar/explorar";
  import {
    cancelarBorrarVisionado,
    cargarVisionado,
    confirmarBorrarVisionado,
    pedirBorrarVisionado,
    resumenVisionado,
    visionado,
  } from "./visionado.svelte";

  // Al abrir se pregunta cómo va la comprobación (puede seguir de antes).
  $effect(() => {
    if (ajustes.abierta) {
      void cargarComprobacion();
      void cargarVisionado();
    }
  });

  const ev = $derived(comprobacion.evento);
  const ultima = $derived(comprobacion.ultima);
  const aMedias = $derived(!ev && ultima !== null && ultima.fin === null);
  const terminada = $derived(!ev && ultima !== null && ultima.fin !== null);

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
      else if (visionado.confirmando) cancelarBorrarVisionado();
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

        <div class="fila comprobar">
          <div class="texto">
            <span>Comprobar biblioteca</span>
            <span class="pista">
              Lee todas las fotos y vídeos para encontrar archivos dañados. Puede tardar varios
              minutos.
            </span>
          </div>
          {#if !ev && !aMedias}
            <button type="button" class="boton" onclick={() => empezarComprobacion(false)}>
              Comprobar
            </button>
          {/if}
        </div>

        {#if ev}
          <div class="avance" role="status">
            <div class="avance-linea">
              <span>{textoAvance(ev)}</span>
              <span class="pista">{textoRestante(ev.segundos_restantes) ?? ""}</span>
            </div>
            <div
              class="barra"
              role="progressbar"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={porcentaje(ev)}
            >
              <i style:width="{porcentaje(ev)}%"></i>
            </div>
            <div class="avance-linea">
              <span class="pista">{textoLeido(ev)}</span>
              <button type="button" class="boton" onclick={cancelar}>Cancelar</button>
            </div>
          </div>
        {:else if aMedias && ultima}
          <div class="aviso amarillo">
            <Icono nombre="reciente" />
            <div>
              <strong>La última comprobación quedó a medias</strong>
              <p>
                {numero(ultima.comprobadas)} de {numero(ultima.total)} comprobadas el
                {momento(ultima.inicio).split(" a las ")[0]}. Al continuar, sigue donde se quedó.
              </p>
            </div>
          </div>
          <div class="acciones-fila">
            <button type="button" class="boton" onclick={() => empezarComprobacion(true)}>
              Empezar de nuevo
            </button>
            <button type="button" class="boton primario" onclick={() => empezarComprobacion(false)}>
              Continuar
            </button>
          </div>
        {:else if terminada && ultima}
          {#if hayProblemas(ultima)}
            <div class="aviso">
              <Icono nombre="aviso" />
              <div>
                <strong>Hay archivos con problemas</strong>
                <p>
                  Comprobación completa del {momento(ultima.fin ?? 0)}. Nada se ha borrado ni
                  cambiado.
                </p>
                <div class="chips">
                  {#if ultima.danadas > 0}
                    <span class="chip mal">
                      {numero(ultima.danadas)} {ultima.danadas === 1 ? "dañada" : "dañadas"}
                    </span>
                  {/if}
                  {#if ultima.faltan > 0}
                    <span class="chip mal">
                      {ultima.faltan === 1 ? "1 falta" : `${numero(ultima.faltan)} faltan`}
                    </span>
                  {/if}
                  {#if ultima.sobran.length > 0}
                    <span class="chip">
                      {ultima.sobran.length === 1
                        ? "1 sobra"
                        : `${numero(ultima.sobran.length)} sobran`}
                    </span>
                  {/if}
                </div>
              </div>
            </div>
            <div class="acciones-fila">
              <button type="button" class="boton primario" onclick={verProblemas}>
                Ver en la cuadrícula
              </button>
            </div>
          {:else}
            <p class="estado bien">
              <Icono nombre="marca" tamano={18} />
              Todo bien · {numero(ultima.total)} fotos y vídeos · {momento(ultima.fin ?? 0)}
            </p>
          {/if}
          {#if textoReubicadas(comprobacion.reubicadas)}
            <!-- Decisión 012: las que faltaban y estaban en otra ruta. -->
            <p class="pista">{textoReubicadas(comprobacion.reubicadas)}</p>
          {/if}
          {#if comprobacion.incorporadas}
            <p class="pista" role="status">{comprobacion.incorporadas}</p>
          {/if}
          {#if ultima.sobran.length > 0}
            <details class="sobran">
              <summary>
                {numero(ultima.sobran.length)}
                {ultima.sobran.length === 1
                  ? "archivo que no está en la biblioteca"
                  : "archivos que no están en la biblioteca"}
                <Icono nombre="desplegar" tamano={18} />
              </summary>
              <ul>
                {#each ultima.sobran as ruta (ruta)}
                  <li class="ruta">{ruta}</li>
                {/each}
              </ul>
              <div class="fila">
                <span class="pista">
                  Están en Originales/ pero no en la base, por ejemplo tras restaurar una copia.
                </span>
                <button
                  type="button"
                  class="boton"
                  onclick={importarSobrantes}
                  disabled={comprobacion.incorporando}
                >
                  <Icono nombre="importar" tamano={18} />
                  {comprobacion.incorporando ? "Importando…" : "Importar"}
                </button>
              </div>
            </details>
          {/if}
        {/if}
        {#if comprobacion.error}
          <p class="error" role="alert">{comprobacion.error}</p>
        {/if}
      </section>

      {#if visionado.disponible}
        <section>
          <h3>Vídeos</h3>
          <div class="fila">
            <div class="texto">
              <span>Copias de visionado</span>
              <span class="pista">
                {resumenVisionado(visionado.uso)}. Son los vídeos que este equipo no sabe reproducir,
                ya preparados. Se rehacen solas cuando hacen falta.
              </span>
            </div>
            <button
              type="button"
              class="boton"
              disabled={!visionado.uso || visionado.uso.videos === 0 || visionado.borrando}
              onclick={pedirBorrarVisionado}
            >
              Borrar copias
            </button>
          </div>
          {#if visionado.error}
            <p class="error" role="alert">{visionado.error}</p>
          {/if}
        </section>
      {/if}

      <section>
        <h3>Acerca de</h3>
        <p class="pista creditos">{CREDITO_LUGARES}</p>
      </section>

      <footer>MNEMOS {version}</footer>
      {/if}
    </div>

    {#if visionado.confirmando}
      <div class="velo" role="presentation">
        <div
          class="dialogo"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="visionado-titulo"
          aria-describedby="visionado-texto"
        >
          <h2 id="visionado-titulo">¿Borrar las copias de visionado?</h2>
          <div id="visionado-texto">
            <p>
              Se liberan {visionado.uso ? resumenVisionado(visionado.uso).split(", ")[1] : ""} del
              disco. Los vídeos no se tocan: la próxima vez que abras uno de ellos se volverá a
              preparar.
            </p>
          </div>
          <div class="acciones">
            <button
              type="button"
              class="texto-boton"
              disabled={visionado.borrando}
              onclick={cancelarBorrarVisionado}
              {@attach enfocar}
            >
              Cancelar
            </button>
            <button
              type="button"
              class="primario"
              disabled={visionado.borrando}
              onclick={confirmarBorrarVisionado}
            >
              {visionado.borrando ? "Borrando…" : "Borrar copias"}
            </button>
          </div>
        </div>
      </div>
    {/if}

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
    background: var(--velo);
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

  .comprobar {
    margin-top: 0.5rem;
    align-items: flex-start;
  }

  .avance {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .avance-linea {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .barra {
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--superficie-alta);
  }

  .barra i {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--acento);
  }

  .aviso {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    margin: 0.25rem 0 0.5rem;
    padding: 0.75rem 0.9rem;
    border-radius: 10px;
    background: var(--error-suave);
  }

  .aviso :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--error);
  }

  .aviso.amarillo {
    background: var(--aviso-suave);
  }

  .aviso.amarillo :global(svg) {
    color: var(--aviso);
  }

  .aviso p {
    margin: 0;
    color: var(--texto);
    font-size: 0.9rem;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 0.35rem;
  }

  .chip {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--superficie-alta);
    color: var(--texto-suave);
    font-size: 0.8rem;
  }

  .chip.mal {
    background: transparent;
    color: var(--error);
  }

  .acciones-fila {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }

  .boton.primario {
    border-color: transparent;
    background: var(--acento);
    color: var(--acento-texto);
  }

  .boton.primario:hover:not(:disabled) {
    background: var(--acento);
    filter: brightness(1.08);
  }

  .estado.bien {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0.25rem 0 0;
    color: var(--bien);
    font-size: 0.85rem;
  }

  .sobran {
    margin-top: 0.75rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--borde);
  }

  .sobran summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 40px;
    font-weight: 600;
    cursor: pointer;
    list-style: none;
  }

  .sobran ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ruta {
    padding: 4px 0;
    color: var(--texto-suave);
    font-family: var(--fuente-mono);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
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

  .creditos {
    margin: 0;
  }

  footer {
    padding-top: 0.75rem;
    border-top: 1px solid var(--borde);
    color: var(--texto-suave);
    font-size: 0.8rem;
  }
</style>
