<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { abrirDialogo } from "#lib/dialogos.ts";
  import { onMount, untrack } from "svelte";
  import { buscando, busqueda, limpiarBusqueda } from "#lib/busqueda/busqueda.svelte.ts";
  import Cuadricula from "#lib/cuadricula/Cuadricula.svelte";
  import { sinFiltros } from "#lib/busqueda/filtros.ts";
  import { olvidarTitulos } from "#lib/cuadricula/titulos.svelte.ts";
  import Albumes from "#lib/albumes/Albumes.svelte";
  import CabeceraAlbum from "#lib/albumes/CabeceraAlbum.svelte";
  import Carpetas from "#lib/carpetas/Carpetas.svelte";
  import { olvidarArboles, vistaCarpetaAbierta } from "#lib/carpetas/estado.svelte.ts";
  import Duplicados from "#lib/duplicados/Duplicados.svelte";
  import CabeceraEtiqueta from "#lib/etiquetas/CabeceraEtiqueta.svelte";
  import ConfirmarEtiqueta from "#lib/etiquetas/ConfirmarEtiqueta.svelte";
  import Etiquetas from "#lib/etiquetas/Etiquetas.svelte";
  import CabeceraColeccion from "#lib/explorar/CabeceraColeccion.svelte";
  import TodosLugares from "#lib/explorar/TodosLugares.svelte";
  import Explorar from "#lib/explorar/Explorar.svelte";
  import CabeceraPila from "#lib/pilas/CabeceraPila.svelte";
  import { cerrarPila, irA, navegacion } from "#lib/navegacion.svelte.ts";
  import { cambiarAmbito } from "#lib/seleccion/seleccion.svelte.ts";
  import { importacion } from "#lib/importacion/importacion.svelte.ts";
  import { cambios } from "#lib/cambios.svelte.ts";
  import PantallaDanada from "#lib/danada/PantallaDanada.svelte";
  import { esBaseDanada } from "#lib/danada/danada.ts";
  import { vaciarCaducadas } from "#lib/papelera/papelera.svelte.ts";
  import { miniaturasVideoAlAbrir } from "#lib/miniaturas-video/generador.ts";

  type LibraryInfo = {
    root: string;
    schema_version: number;
    photos: number;
    albums: number;
    tags: number;
  };

  let info = $state<LibraryInfo | null>(null);
  let error = $state("");
  let ocupado = $state(false);
  // Carpeta cuya base está dañada (spec 022): se enseña la pantalla de restaurar.
  let danada = $state<string | null>(null);
  // Mientras se intenta abrir la última biblioteca no se ofrece nada más.
  let arrancando = $state(true);

  async function elegirCarpeta(titulo: string): Promise<string | null> {
    const ruta = await abrirDialogo({ directory: true, multiple: false, title: titulo });
    return typeof ruta === "string" ? ruta : null;
  }

  function alAbrir(abierta: LibraryInfo) {
    info = abierta;
    danada = null;
    // Lo que lleva 30 días en la Papelera se elimina al abrir y cada hora.
    vaciarCaducadas();
    // Las miniaturas de vídeo las saca la interfaz (spec 019).
    miniaturasVideoAlAbrir();
  }

  async function usar(comando: "abrir_biblioteca" | "crear_biblioteca", ruta: string) {
    ocupado = true;
    error = "";
    danada = null;
    try {
      alAbrir(await invoke<LibraryInfo>(comando, { ruta }));
    } catch (e) {
      if (esBaseDanada(e)) danada = ruta;
      else error = String(e);
    } finally {
      ocupado = false;
    }
  }

  async function abrir() {
    const ruta = await elegirCarpeta("Elige la carpeta de la biblioteca");
    if (ruta) await usar("abrir_biblioteca", ruta);
  }

  async function crear() {
    const ruta = await elegirCarpeta("Elige la carpeta para la nueva biblioteca");
    if (ruta) await usar("crear_biblioteca", ruta);
  }

  // Fotos queda debajo, sin desmontarse, mientras se ve otra cosa encima.
  const tapada = $derived(buscando() || navegacion.seccion !== "fotos");
  // Una pila abierta (spec 023) tapa lo demás: solo su cuadrícula atiende las teclas.
  const conPila = $derived(navegacion.pila !== null);

  // En Carpetas (spec 028), las fotos directas de la carpeta abierta.
  const vistaCarpeta = $derived(vistaCarpetaAbierta());

  // La selección es de la vista o de la búsqueda que se ve: al cambiar de
  // sección, buscar o salir de la búsqueda, se pierde (spec 006).
  $effect(() => {
    const seccion = navegacion.seccion;
    const album = navegacion.album;
    const etiqueta = navegacion.etiqueta;
    const abiertoEnExplorar = navegacion.explorar;
    const consulta = busqueda.consulta;
    const filtros = busqueda.aplicados;
    const pila = navegacion.pila;
    const carpeta = vistaCarpeta;
    untrack(() => {
      if (pila !== null) cambiarAmbito({ vista: { pila } });
      else if (!sinFiltros(filtros)) cambiarAmbito({ busqueda: { texto: consulta, filtros } });
      else if (consulta) cambiarAmbito({ busqueda: consulta });
      else if (seccion === "albumes")
        cambiarAmbito({ vista: album === null ? "fotos" : { album } });
      else if (seccion === "etiquetas")
        cambiarAmbito({ vista: etiqueta === null ? "fotos" : { etiqueta } });
      else if (seccion === "carpetas") cambiarAmbito({ vista: carpeta ?? "fotos" });
      else if (seccion === "explorar") cambiarAmbito({ vista: abiertoEnExplorar?.vista ?? "fotos" });
      else cambiarAmbito({ vista: seccion === "duplicados" ? "fotos" : seccion });
    });
  });

  // Cada biblioteca empieza sin búsqueda.
  $effect(() => {
    busqueda.disponible = info !== null;
    void info?.root;
    limpiarBusqueda();
    olvidarTitulos();
    olvidarArboles();
  });

  onMount(async () => {
    try {
      const ultima = await invoke<string | null>("ultima_biblioteca");
      if (ultima) await usar("abrir_biblioteca", ultima);
    } catch (e) {
      error = String(e);
    } finally {
      arrancando = false;
    }
  });
</script>

{#if info}
  <div class="capas">
    <!-- Se monta de nuevo con cada biblioteca para empezar desde cero. Durante
         una búsqueda queda oculta debajo, para volver al mismo punto. -->
    {#key `${info.root}#${importacion.version}`}
      <div class="capa" class:oculta={tapada}>
        <Cuadricula activa={!tapada && !conPila} />
      </div>
    {/key}
    <!-- Favoritos, Archivo y Papelera empiezan de cero cada vez que se abren. -->
    {#if navegacion.seccion === "favoritos" || navegacion.seccion === "archivo" || navegacion.seccion === "papelera"}
      {#key `${info.root}#${importacion.version}#${navegacion.seccion}`}
        <div class="capa encima" class:oculta={buscando()}>
          <Cuadricula vista={navegacion.seccion} activa={!buscando() && !conPila} />
        </div>
      {/key}
    {/if}
    <!-- Álbumes (spec 014): la lista, o un álbum con la misma cuadrícula. -->
    {#if navegacion.seccion === "albumes" && !buscando()}
      {#key `${info.root}#${importacion.version}#${navegacion.album}`}
        <div class="capa encima">
          {#if navegacion.album === null}
            <Albumes />
          {:else}
            <div class="album">
              <CabeceraAlbum id={navegacion.album} version={cambios.version} />
              <div class="album-fotos">
                <Cuadricula
                  vista={{ album: navegacion.album }}
                  activa={!buscando() && !conPila}
                  onSalir={() => irA("albumes")}
                />
              </div>
            </div>
          {/if}
        </div>
      {/key}
    {/if}
    <!-- Etiquetas (spec 016): la lista, o las fotos de una con la misma cuadrícula. -->
    {#if navegacion.seccion === "etiquetas" && !buscando()}
      {#key `${info.root}#${importacion.version}#${navegacion.etiqueta}`}
        <div class="capa encima">
          {#if navegacion.etiqueta === null}
            <Etiquetas />
          {:else}
            <div class="album">
              <CabeceraEtiqueta id={navegacion.etiqueta} version={cambios.version} />
              <div class="album-fotos">
                <Cuadricula
                  vista={{ etiqueta: navegacion.etiqueta }}
                  activa={!buscando() && !conPila}
                  onSalir={() => irA("etiquetas")}
                />
              </div>
            </div>
          {/if}
        </div>
      {/key}
    {/if}
    <!-- Explorar (spec 021): las filas, o una colección o un recuerdo con la misma cuadrícula. -->
    {#if navegacion.seccion === "explorar" && !buscando()}
      {#key `${info.root}#${importacion.version}#${JSON.stringify(navegacion.explorar?.vista ?? null)}#${navegacion.todosLugares}`}
        <div class="capa encima">
          {#if navegacion.todosLugares}
            <TodosLugares version={cambios.version} />
          {:else if navegacion.explorar === null}
            <Explorar version={cambios.version} />
          {:else}
            <div class="album">
              <CabeceraColeccion abierto={navegacion.explorar} version={cambios.version} />
              <div class="album-fotos">
                <Cuadricula
                  vista={navegacion.explorar.vista}
                  activa={!buscando() && !conPila}
                  onSalir={() => irA(navegacion.explorar?.origen === "ajustes" ? "fotos" : "explorar")}
                />
              </div>
            </div>
          {/if}
        </div>
      {/key}
    {/if}
    <!-- Carpetas (spec 028): pestañas, migas, subcarpetas y la misma cuadrícula. -->
    {#if navegacion.seccion === "carpetas" && !buscando()}
      {#key `${info.root}#${importacion.version}`}
        <div class="capa encima carpetas">
          <Carpetas version={cambios.version} activa={!buscando() && !conPila} />
        </div>
      {/key}
    {/if}
    {#if navegacion.seccion === "duplicados" && !buscando()}
      {#key `${info.root}#${importacion.version}`}
        <div class="capa encima">
          <Duplicados />
        </div>
      {/key}
    {/if}
    {#if buscando()}
      {#key `${busqueda.consulta}#${JSON.stringify(busqueda.aplicados)}#${importacion.version}`}
        <div class="capa resultados">
          <Cuadricula
            texto={busqueda.consulta}
            filtros={busqueda.aplicados}
            activa={!conPila}
            onSalir={limpiarBusqueda}
          />
        </div>
      {/key}
    {/if}
    <!-- Una pila abierta (spec 023), encima de lo que se estuviera viendo. -->
    {#if navegacion.pila !== null}
      {#key `${info.root}#${importacion.version}#${navegacion.pila}`}
        <div class="capa encima">
          <div class="album">
            <CabeceraPila id={navegacion.pila} version={cambios.version} />
            <div class="album-fotos">
              <Cuadricula vista={{ pila: navegacion.pila }} onSalir={cerrarPila} />
            </div>
          </div>
        </div>
      {/key}
    {/if}
  </div>
  <ConfirmarEtiqueta />
{:else if danada !== null}
  {#key danada}
    <PantallaDanada ruta={danada} onRestaurada={alAbrir} onOtra={() => (danada = null)} />
  {/key}
{:else}
  <section class="abrir">
    <h1>Fotos</h1>
    <p class="lema">Tu biblioteca de fotos, portátil y privada.</p>

    {#if arrancando}
      <p class="aviso">Abriendo tu última biblioteca…</p>
    {:else}
      <div class="acciones">
        <button type="button" onclick={abrir} disabled={ocupado}>Abrir biblioteca…</button>
        <button type="button" class="secundario" onclick={crear} disabled={ocupado}>
          Crear biblioteca…
        </button>
      </div>
      <p class="ayuda">
        Una biblioteca es una carpeta con tus fotos. Al crearla, MNEMOS añade sus datos
        dentro de ella y no toca los archivos que ya tenga.
      </p>
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </section>
{/if}

<style>
  .capas {
    position: relative;
    height: 100%;
  }

  .capa {
    position: absolute;
    inset: 0;
  }

  /* Un álbum o una etiqueta: su cabecera arriba y la cuadrícula, con su propio scroll, debajo. */
  .album {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .album-fotos {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .oculta {
    visibility: hidden;
  }

  .resultados,
  .encima {
    background: var(--fondo);
  }

  .encima {
    overflow: auto;
  }

  /* Carpetas lleva su propio desplazamiento, en la cuadrícula o en las tarjetas. */
  .encima.carpetas {
    overflow: hidden;
  }

  .abrir {
    max-width: 40rem;
    padding: 2rem 1.5rem;
  }

  h1 {
    margin: 0;
    font-size: 1.5rem;
    font-weight: 600;
  }

  .lema {
    color: var(--texto-suave);
    margin-top: 0.25rem;
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    margin-top: 2rem;
  }

  button {
    min-height: var(--objetivo);
    padding: 0 1.2rem;
    border: 0;
    border-radius: var(--radio);
    background: var(--acento);
    color: var(--acento-texto);
    font-weight: 600;
    cursor: pointer;
  }

  button.secundario {
    border: 1px solid var(--borde);
    background: var(--superficie);
    color: var(--texto);
  }

  button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .ayuda,
  .aviso {
    margin-top: 1.25rem;
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  .error {
    color: var(--error);
  }
</style>
