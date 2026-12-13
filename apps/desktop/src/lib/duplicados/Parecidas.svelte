<script lang="ts">
  // Pestaña «Parecidas» de Duplicados (spec 027): fotos casi iguales
  // (recompresiones, reducciones, ráfagas) en filas, lado a lado, para
  // decidir a ojo. No borra nada sola: la papelera y las pilas son las de
  // siempre, con su aviso y «Deshacer».
  import { listen } from "@tauri-apps/api/event";
  import { apilar, deshacerPila, enviarAPapelera, deshacerMovidas } from "#lib/biblioteca.ts";
  import { cambios } from "#lib/cambios.svelte.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { miniaturaUrl } from "#lib/media.ts";
  import { fotosTexto, terminar } from "#lib/seleccion/acciones.svelte.ts";
  import { nombreDia } from "#lib/cuadricula/disposicion.ts";
  import Visor from "#lib/visor/Visor.svelte";
  import { separarRuta } from "./duplicados";
  import {
    type CursorParecidas,
    avisosFoto,
    fotosDelGrupoParecido,
    medidas,
    parecidasCalcular,
    parecidasCancelar,
    parecidasDescartar,
    parecidasEstado,
    parecidasGrupos,
    parecidasRestaurar,
    porcentaje,
    tamanoFoto,
    textoApiladas,
    textoMiniaturas,
    textoProgreso,
    textoResumenParecidas,
    type EstadoParecidas,
    type EventoParecidas,
    type GrupoParecido,
    type ResumenParecidas,
  } from "./parecidas";

  const PAGINA = 50;

  let estado = $state<EstadoParecidas | null>(null);
  let evento = $state<EventoParecidas | null>(null);
  let resumen = $state<ResumenParecidas | null>(null);
  let grupos = $state<GrupoParecido[]>([]);
  let siguiente = $state<CursorParecidas | null>(null);
  let cargando = $state(false);
  let error = $state("");
  let ocupado = $state(false);
  // Fotos marcadas, por grupo.
  let marcadas = $state<Record<string, Set<number>>>({});
  let abierta = $state<{ grupo: number; foto: number } | null>(null);
  let sinMiniatura = $state(new Set<number>());

  const calculando = $derived(evento?.estado === "en_curso");

  async function cargarGrupos() {
    cargando = true;
    try {
      const pagina = await parecidasGrupos(null, PAGINA);
      resumen = pagina.summary;
      grupos = pagina.groups;
      siguiente = pagina.next;
      // Las marcas de grupos que ya no están, fuera.
      const vivas = new Set(pagina.groups.map((g) => g.key));
      for (const k of Object.keys(marcadas)) if (!vivas.has(k)) delete marcadas[k];
    } catch (e) {
      error = String(e);
    } finally {
      cargando = false;
    }
  }

  async function verMas() {
    if (!siguiente || cargando) return;
    cargando = true;
    try {
      const pagina = await parecidasGrupos(siguiente, PAGINA);
      grupos = [...grupos, ...pagina.groups];
      siguiente = pagina.next;
    } catch (e) {
      error = String(e);
    } finally {
      cargando = false;
    }
  }

  async function empezar() {
    error = "";
    try {
      estado = await parecidasEstado();
      evento = estado.en_curso;
      if (!evento && estado.pendientes > 0) {
        evento = { estado: "en_curso", hechas: estado.calculadas, total: estado.total };
        await parecidasCalcular();
      }
      await cargarGrupos();
    } catch (e) {
      error = String(e);
    }
  }

  async function alEvento(e: EventoParecidas) {
    evento = e;
    if (e.estado === "en_curso") return;
    if (e.estado === "error") {
      error = e.mensaje ?? "No se ha podido comparar las fotos";
    }
    try {
      estado = await parecidasEstado();
    } catch {
      // El estado solo afina el aviso de miniaturas.
    }
    await cargarGrupos();
  }

  $effect(() => {
    let vivo = true;
    let soltar: (() => void) | undefined;
    listen<EventoParecidas>("parecidas", (e) => alEvento(e.payload)).then((f) => {
      if (vivo) soltar = f;
      else f();
    });
    empezar();
    return () => {
      vivo = false;
      soltar?.();
    };
  });

  // Tras una acción (papelera, pilas) los grupos se vuelven a pedir.
  let versionVista = cambios.version;
  $effect(() => {
    const v = cambios.version;
    if (v === versionVista) return;
    versionVista = v;
    cargarGrupos();
  });

  async function cancelar() {
    try {
      await parecidasCancelar();
    } catch (e) {
      error = String(e);
    }
  }

  function continuar() {
    empezar();
  }

  function alternar(grupo: GrupoParecido, id: number) {
    const set = new Set(marcadas[grupo.key] ?? []);
    if (!set.delete(id)) set.add(id);
    marcadas[grupo.key] = set;
  }

  const deLasMarcadas = (g: GrupoParecido) => [...(marcadas[g.key] ?? [])];
  const idsDe = (g: GrupoParecido) => g.photos.map((f) => f.id);

  async function ejecutar(accion: () => Promise<void>) {
    if (ocupado) return;
    ocupado = true;
    try {
      await accion();
    } catch (e) {
      error = `No se ha podido completar: ${String(e)}`;
    } finally {
      ocupado = false;
    }
  }

  function papelera(g: GrupoParecido) {
    const ids = deLasMarcadas(g);
    return ejecutar(async () => {
      // Solo las marcadas: una foto en una pila no arrastra a su pila.
      const movidas = await enviarAPapelera(ids, "foto");
      terminar(`${fotosTexto(movidas.changed.length, "movida")} a la papelera`, () =>
        deshacerMovidas(movidas),
      );
    });
  }

  function apilarGrupo(g: GrupoParecido, ids: number[]) {
    return ejecutar(async () => {
      const antes = await apilar(ids);
      terminar(textoApiladas(ids.length), () => deshacerPila(antes));
    });
  }

  function noParecidas(g: GrupoParecido) {
    return ejecutar(async () => {
      const hecho = await parecidasDescartar(deLasMarcadas(g), idsDe(g));
      terminar("Fotos marcadas como no parecidas", () => parecidasRestaurar(hecho));
    });
  }

</script>

<div class="parecidas">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if calculando && evento}
    <div class="progreso" role="status">
      <div class="fila-progreso">
        <p>{textoProgreso(evento)}</p>
        <button type="button" class="boton" onclick={cancelar}>Cancelar</button>
      </div>
      <div
        class="barra"
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={porcentaje(evento)}
        aria-label="Progreso de la comparación"
      >
        <span style:width={`${porcentaje(evento)}%`}></span>
      </div>
    </div>
  {:else if evento?.estado === "cancelada"}
    <p class="nota">
      <Icono nombre="info" />
      <span>Comparación cancelada. Lo hecho queda guardado.</span>
      <button type="button" class="boton" onclick={continuar}>Continuar</button>
    </p>
  {/if}

  {#if estado && estado.esperan_miniatura > 0}
    <p class="nota aviso">
      <Icono nombre="info" />
      {textoMiniaturas(estado.esperan_miniatura)}
    </p>
  {/if}

  {#if resumen && resumen.groups === 0}
    {#if !calculando}
      <div class="vacio">
        <Icono nombre="duplicados" tamano={48} />
        <h2>No hay fotos parecidas</h2>
        <p>Ninguna foto de la biblioteca se parece a otra.</p>
      </div>
    {/if}
  {:else if resumen}
    <p class="resumen">{textoResumenParecidas(resumen)}</p>
    <p class="nota">
      <Icono nombre="info" />
      MNEMOS solo te enseña las parecidas. Tú decides qué hacer con cada grupo; no borra nada por su cuenta.
    </p>

    {#each grupos as grupo, g (grupo.key)}
      {@const sel = marcadas[grupo.key] ?? new Set<number>()}
      <article class="grupo" aria-label={`Grupo de ${grupo.photos.length} fotos parecidas`}>
        <header>
          <p class="cab">
            {grupo.photos.length} fotos
            <span>· {nombreDia(grupo.photos[0].day)}</span>
          </p>
          <div class="acciones">
            {#if sel.size > 0}
              <span class="cuenta" aria-live="polite">
                {sel.size === 1 ? "1 marcada" : `${sel.size} marcadas`}
              </span>
              <button type="button" class="boton peligro" disabled={ocupado} onclick={() => papelera(grupo)}>
                Enviar a la papelera
              </button>
              {#if sel.size >= 2}
                <button type="button" class="boton" disabled={ocupado} onclick={() => apilarGrupo(grupo, deLasMarcadas(grupo))}>
                  Apilar
                </button>
              {/if}
            {:else}
              <button type="button" class="boton" disabled={ocupado} onclick={() => apilarGrupo(grupo, idsDe(grupo))}>
                Apilar todas
              </button>
            {/if}
            <button type="button" class="boton" disabled={ocupado} onclick={() => noParecidas(grupo)}>
              No son parecidas
            </button>
          </div>
        </header>

        <ul class="fotos">
          {#each grupo.photos as foto, f (foto.id)}
            {@const ruta = separarRuta(foto.rel_path)}
            {@const marcada = sel.has(foto.id)}
            <li class="foto" class:marcada>
              <div class="imagen" style:aspect-ratio={foto.width && foto.height ? `${foto.width} / ${foto.height}` : "4 / 3"}>
                <button
                  type="button"
                  class="abrir"
                  title={foto.rel_path}
                  aria-label={`Abrir ${ruta.nombre}`}
                  onclick={() => (abierta = { grupo: g, foto: f })}
                >
                  {#if !sinMiniatura.has(foto.id)}
                    <img
                      src={miniaturaUrl(foto.id)}
                      alt=""
                      loading="lazy"
                      draggable="false"
                      onerror={() => (sinMiniatura = new Set(sinMiniatura).add(foto.id))}
                    />
                  {:else}
                    <span class="sin">Sin vista previa</span>
                  {/if}
                </button>
                <button
                  type="button"
                  class="casilla"
                  class:marcada
                  role="checkbox"
                  aria-checked={marcada}
                  aria-label={`Marcar ${ruta.nombre}`}
                  onclick={() => alternar(grupo, foto.id)}
                >
                  {#if marcada}<Icono nombre="marca" tamano={16} />{/if}
                </button>
              </div>
              <div class="datos">
                <p class="medidas">
                  {medidas(foto)}<span>{" · "}{tamanoFoto(foto)}</span>
                </p>
                <p class="suave">{nombreDia(foto.day)}</p>
                <p class="nombre" title={foto.rel_path}>{ruta.nombre}</p>
                {#each avisosFoto(foto) as aviso (aviso)}
                  <span
                    class="marca"
                    class:favorita={aviso === "Favorita"}
                    class:desaparecida={aviso === "Desaparecida"}>{aviso}</span
                  >
                {/each}
              </div>
            </li>
          {/each}
        </ul>
      </article>
    {/each}

    {#if siguiente}
      <button type="button" class="boton mas" onclick={verMas} disabled={cargando}>
        Ver más grupos
      </button>
    {/if}
  {/if}
</div>

{#if abierta !== null}
  {@const grupo = grupos[abierta.grupo]}
  {#if grupo}
    <Visor
      fotos={fotosDelGrupoParecido(grupo)}
      indice={abierta.foto}
      quedan={false}
      onCambiar={(i) => abierta && (abierta = { grupo: abierta.grupo, foto: i })}
      onCerrar={() => (abierta = null)}
      onPedirMas={() => {}}
      alcance="foto"
    />
  {/if}
{/if}

<style>
  .error {
    color: var(--error);
  }

  .resumen {
    margin: 0.25rem 0 0;
    color: var(--texto-suave);
  }

  .nota {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin: 1rem 0 1.25rem;
    padding: 0.6rem 0.9rem;
    border-radius: var(--radio);
    background: var(--acento-suave);
    font-size: 0.9rem;
  }

  .nota.aviso {
    margin-top: 0;
    background: var(--aviso-suave);
    color: var(--aviso);
  }

  .nota span {
    flex: 1;
  }

  .progreso {
    margin: 0 0 1rem;
    padding: 0.9rem 1rem 1rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
  }

  .fila-progreso {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 0.6rem;
  }

  .fila-progreso p {
    margin: 0;
    font-variant-numeric: tabular-nums;
  }

  .barra {
    height: 8px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--hueco);
  }

  .barra span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--acento);
    transition: width 200ms ease-out;
  }

  .grupo {
    margin-bottom: 1rem;
    padding: 0.9rem 1rem 1rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 1rem;
    margin-bottom: 0.75rem;
  }

  .cab {
    margin: 0;
    font-weight: 600;
  }

  .cab span {
    color: var(--texto-suave);
    font-weight: 400;
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .cuenta {
    margin-right: 0.25rem;
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  .boton {
    min-height: var(--objetivo);
    padding: 0 1rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    color: var(--texto);
    cursor: pointer;
  }

  .boton:hover:not(:disabled) {
    background: var(--superficie-alta);
  }

  .boton:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .boton.peligro {
    border-color: var(--error);
    color: var(--error);
  }

  .fotos {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .foto {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 150px;
    max-width: 260px;
  }

  .imagen {
    position: relative;
    height: 180px;
    min-width: 150px;
    overflow: hidden;
    border-radius: 6px;
    background: var(--hueco);
  }

  .foto.marcada .imagen {
    outline: 3px solid var(--acento);
    outline-offset: -3px;
  }

  .abrir {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--texto-suave);
    cursor: pointer;
  }

  .abrir img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .sin {
    font-size: 0.75rem;
  }

  .casilla {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 2px solid #fff;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.25);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    color: var(--acento-texto);
    cursor: pointer;
  }

  .casilla.marcada {
    border-color: var(--acento);
    background: var(--acento);
  }

  .datos {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.15rem 0.35rem;
    font-size: 0.85rem;
  }

  .datos p {
    flex: 0 0 100%;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .medidas {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .medidas span,
  .suave {
    color: var(--texto-suave);
    font-weight: 400;
  }

  .marca {
    margin-top: 0.15rem;
    padding: 0.05rem 0.5rem;
    border: 1px solid var(--borde);
    border-radius: 999px;
    color: var(--texto-suave);
    font-size: 0.75rem;
    white-space: nowrap;
  }

  .favorita {
    border-color: var(--acento);
    color: var(--acento);
  }

  .desaparecida {
    border-color: var(--error);
    color: var(--error);
  }

  .vacio {
    margin-top: 4rem;
    color: var(--texto-suave);
    text-align: center;
  }

  .vacio h2 {
    color: var(--texto);
    font-size: 1.15rem;
    font-weight: 600;
  }

  .mas {
    margin-top: 0.25rem;
  }
</style>
