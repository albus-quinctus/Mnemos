<script lang="ts">
  // Vista Carpetas (spec 028): pestañas Biblioteca y Origen, migas, las
  // subcarpetas como tarjetas y debajo la cuadrícula de las fotos que están
  // directamente en la carpeta abierta. Solo lee: no crea ni mueve carpetas.
  import type { NodoCarpeta, TipoCarpeta } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import Cuadricula from "#lib/cuadricula/Cuadricula.svelte";
  import BotonDiapositivas from "#lib/diapositivas/BotonDiapositivas.svelte";
  import { miniaturaUrl } from "#lib/media.ts";
  import { abrirCarpeta, navegacion } from "#lib/navegacion.svelte.ts";
  import {
    cadena,
    detalleTarjeta,
    nombreCarpeta,
    posicionHijo,
    resumen,
    vistaCarpeta,
    type Posicion,
  } from "./carpetas";
  import { cargarArbol, estadoCarpetas } from "./estado.svelte";

  let { version = 0, activa = true }: { version?: number; activa?: boolean } = $props();

  const posicion = $derived(navegacion.carpeta);
  const tipo = $derived(posicion.tipo);
  const arbol = $derived(estadoCarpetas.arboles[tipo]);
  const pasos = $derived(arbol ? cadena(arbol, posicion) : []);
  const paso = $derived(pasos[pasos.length - 1]);
  const nodo = $derived(paso?.nodo);
  const vista = $derived(nodo ? vistaCarpeta(nodo, tipo) : null);
  const enRaizOrigen = $derived(tipo === "origen" && posicion.importacion === null);

  // El árbol se pide al abrir la pestaña y cada vez que cambian las fotos.
  $effect(() => {
    void version;
    cargarArbol(tipo);
  });

  // Portadas que no se pudieron cargar: se ve el recuadro gris.
  let sinPortada = $state(new Set<string>());
  const clave = (n: NodoCarpeta) => `${n.import?.id ?? ""}#${n.path}#${n.name}`;

  function pestana(nuevo: TipoCarpeta) {
    if (nuevo !== tipo) abrirCarpeta({ tipo: nuevo, importacion: null, ruta: "" });
  }

  function ir(destino: Posicion) {
    abrirCarpeta(destino);
  }

  /** Esc en la cuadrícula sube a la carpeta de arriba. */
  function subir() {
    if (pasos.length > 1) ir(pasos[pasos.length - 2].posicion);
  }
</script>

{#snippet tarjetas(lista: NodoCarpeta[])}
  <ul class="tarjetas">
    {#each lista as hijo (clave(hijo))}
      {@const k = clave(hijo)}
      {@const nombre = hijo.import ? hijo.name : nombreCarpeta(hijo.name, nodo?.name)}
      <li>
        <button type="button" class="tarjeta" onclick={() => ir(posicionHijo(posicion, hijo))}>
          <span class="portada">
            {#if hijo.cover !== null && !sinPortada.has(k)}
              <img
                src={miniaturaUrl(hijo.cover, hijo.cover_edit_version ?? undefined)}
                alt=""
                loading="lazy"
                onerror={() => (sinPortada = new Set(sinPortada).add(k))}
              />
            {/if}
            <span class="icono-esquina">
              <Icono nombre={hijo.import ? "importar" : "carpetas"} tamano={17} grosor={2} />
            </span>
          </span>
          <span class="nombre" title={nombre}>{nombre}</span>
          <span class="numero">{detalleTarjeta(hijo)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

{#snippet subcarpetas()}
  {#if nodo && nodo.children.length > 0}
    <div class="en-cuadricula">{@render tarjetas(nodo.children)}</div>
  {/if}
{/snippet}

<div class="vista">
  <header class="carpetas">
    <h1>Carpetas</h1>
    <div class="pestanas" role="tablist">
      {#each [["biblioteca", "Biblioteca"], ["origen", "Origen"]] as [valor, texto] (valor)}
        <button
          type="button"
          role="tab"
          class="pestana"
          class:actual={tipo === valor}
          aria-selected={tipo === valor}
          onclick={() => pestana(valor as TipoCarpeta)}
        >
          {texto}
        </button>
      {/each}
    </div>
    {#if paso}
      <div class="migas-fila">
        <div class="izq">
          <nav class="migas" aria-label="Ruta de la carpeta">
            {#each pasos as p, i (i)}
              {#if i > 0}
                <span class="sep"><Icono nombre="siguiente" tamano={18} grosor={2} /></span>
              {/if}
              {#if i === pasos.length - 1}
                <span class="paso actual" aria-current="page">{p.nombre}</span>
              {:else}
                <button type="button" class="paso" onclick={() => ir(p.posicion)}>
                  {p.nombre}
                </button>
              {/if}
            {/each}
          </nav>
          {#if nodo && (nodo.children.length > 0 || nodo.photos_total > 0)}
            <p class="resumen">{resumen(paso)}</p>
          {/if}
        </div>
        <!-- Pase de diapositivas de la carpeta abierta (spec 028): sus fotos
             directas, en el orden de la cuadrícula. Sin fotos directas (o en la
             raíz de Origen) no hay botón. -->
        <div class="acciones-carpeta">
          {#if vista && !enRaizOrigen}
            <BotonDiapositivas
              {vista}
              ayuda="Ver la carpeta a pantalla completa"
              {version}
              tapada={navegacion.pila !== null}
            />
          {/if}
        </div>
      </div>
    {/if}
  </header>

  {#if estadoCarpetas.error}
    <p class="error" role="alert">{estadoCarpetas.error}</p>
  {:else if !arbol || !nodo}
    <!-- Cargando el árbol: nada que enseñar todavía. -->
  {:else if vista}
    <div class="fotos">
      {#key JSON.stringify(vista)}
        <Cuadricula {vista} {activa} onSalir={subir} cabecera={subcarpetas} />
      {/key}
    </div>
  {:else}
    <div class="solo-tarjetas">
      {#if enRaizOrigen}
        <div class="aviso-origen">
          <Icono nombre="info" tamano={18} />
          <span>
            Las fotos que importaste antes de esta versión de MNEMOS no tienen carpeta de origen,
            así que no salen aquí.
          </span>
        </div>
      {/if}
      {#if nodo.children.length > 0}
        {@render tarjetas(nodo.children)}
      {:else}
        <div class="vacio">
          <div class="circulo"><Icono nombre="carpetas" tamano={34} grosor={1.5} /></div>
          {#if enRaizOrigen}
            <h2>Aún no hay importaciones con carpeta de origen</h2>
            <p>Cuando importes fotos, cada importación saldrá aquí con sus carpetas.</p>
          {:else if pasos.length === 1}
            <h2>Esta biblioteca aún no tiene fotos</h2>
            <p>Importa fotos para ver aquí sus carpetas.</p>
          {:else}
            <h2>Esta carpeta ya no tiene fotos</h2>
            <p>Las fotos enviadas a la papelera no salen en Carpetas.</p>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .vista {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .carpetas {
    flex: none;
    padding: 1.75rem 2rem 0;
  }

  h1 {
    margin: 0;
    font-size: 1.5rem;
    font-weight: 600;
  }

  .pestanas {
    display: flex;
    gap: 1.5rem;
    margin-top: 1rem;
    border-bottom: 1px solid var(--borde);
  }

  .pestana {
    display: flex;
    align-items: center;
    height: var(--objetivo);
    margin-bottom: -1px;
    padding: 0 0.25rem;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--texto-suave);
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }

  .pestana:hover {
    color: var(--texto);
  }

  .pestana.actual {
    border-bottom-color: var(--acento);
    color: var(--acento);
    font-weight: 600;
  }

  .migas-fila {
    display: flex;
    align-items: center;
    gap: 1rem;
    margin-top: 1.1rem;
  }

  .izq {
    flex: 1;
    min-width: 0;
  }

  .migas {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.15rem;
    font-size: 1.35rem;
    font-weight: 600;
    line-height: 1.3;
  }

  .paso {
    padding: 0 0.3rem;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--texto-suave);
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }

  .paso:first-child {
    margin-left: -0.3rem;
  }

  button.paso:hover {
    background: var(--superficie-alta);
    color: var(--texto);
  }

  .paso.actual {
    color: var(--texto);
    font-weight: 650;
    cursor: default;
  }

  .sep {
    display: flex;
    color: var(--texto-suave);
    opacity: 0.7;
  }

  .resumen {
    margin: 0.15rem 0 0;
    color: var(--texto-suave);
  }

  .acciones-carpeta {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.5rem;
  }

  .fotos {
    position: relative;
    flex: 1;
    min-height: 0;
    margin-top: 0.6rem;
  }

  /* Las tarjetas dentro de la cuadrícula: alineadas con la cabecera (32 px). */
  .en-cuadricula {
    margin: 0.8rem -32px 1.5rem 8px;
  }

  .solo-tarjetas {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 2rem 3rem;
  }

  .solo-tarjetas > .tarjetas {
    margin-top: 1.4rem;
  }

  .aviso-origen {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin-top: 1.1rem;
    padding: 0.6rem 1rem;
    border-radius: var(--radio);
    background: var(--superficie-alta);
    color: var(--texto-suave);
    font-size: 0.92rem;
  }

  .tarjetas {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(196px, 1fr));
    gap: 1.5rem 1.25rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tarjeta {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .portada {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: 12px;
    background: var(--hueco);
    color: var(--texto-suave);
  }

  .portada img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .tarjeta:hover .portada,
  .tarjeta:focus-visible .portada {
    outline: 3px solid var(--acento-suave);
  }

  .tarjeta:focus-visible {
    outline: none;
  }

  .tarjeta:focus-visible .portada {
    outline-color: var(--acento);
  }

  .icono-esquina {
    position: absolute;
    top: 8px;
    left: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: rgb(0 0 0 / 55%);
    color: #fff;
  }

  .nombre {
    margin-top: 0.55rem;
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-variant-numeric: tabular-nums;
  }

  .numero {
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  .vacio {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.6rem;
    margin-top: 5rem;
    color: var(--texto-suave);
    text-align: center;
  }

  .circulo {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    background: var(--acento-suave);
    color: var(--acento);
  }

  .vacio h2 {
    margin: 0;
    color: var(--texto);
    font-size: 1.1rem;
    font-weight: 600;
  }

  .vacio p {
    margin: 0;
  }

  .error {
    padding: 0 2rem;
    color: var(--error);
  }
</style>
