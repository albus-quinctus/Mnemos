<script lang="ts">
  // Cabecera de una pila abierta (spec 023): volver, «Pila», cuántas fotos y
  // de dónde salió, y «Desapilar». Dentro de la pila cada acción afecta solo a
  // las fotos que se eligen.
  import { desapilar, deshacerPila, type TipoPila } from "#lib/biblioteca.ts";
  import { avisarCambio } from "#lib/cambios.svelte.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { cerrarPila } from "#lib/navegacion.svelte.ts";
  import { mostrarAviso } from "#lib/seleccion/acciones.svelte.ts";
  import { cargarMiembros } from "./miembros";
  import { nombreTipo, textoFotos } from "./pilas";

  let { id, version = 0 }: { id: number; version?: number } = $props();

  let fotos = $state(0);
  let tipo = $state<TipoPila | null>(null);

  // Al abrir y cada vez que cambian las fotos (`version`). Una pila que se
  // queda con una sola foto deja de serlo: se vuelve a la vista anterior.
  $effect(() => {
    void version;
    let vigente = true;
    cargarMiembros(id)
      .then((m) => {
        if (!vigente) return;
        fotos = m.length;
        tipo = m[0]?.stack?.kind ?? tipo;
        if (m.length < 2) cerrarPila();
      })
      .catch(() => {});
    return () => {
      vigente = false;
    };
  });

  const subtitulo = $derived(
    fotos > 0 ? `${textoFotos(fotos)}${tipo ? ` · ${nombreTipo(tipo)}` : ""}` : "",
  );

  async function separar() {
    const n = fotos;
    try {
      const antes = await desapilar([id]);
      avisarCambio();
      cerrarPila();
      mostrarAviso({
        texto: `Pila deshecha: ${textoFotos(n)} sueltas`,
        deshacer: async () => {
          await deshacerPila(antes);
          avisarCambio();
        },
      });
    } catch (e) {
      mostrarAviso({ texto: `No se ha podido completar: ${String(e)}`, error: true });
    }
  }
</script>

<header class="cabecera">
  <button type="button" class="volver" onclick={cerrarPila}>
    <Icono nombre="anterior" tamano={18} />
    <span>Volver</span>
  </button>
  <div class="fila">
    <div>
      <h1>Pila</h1>
      <p class="subtitulo">{subtitulo}&nbsp;</p>
    </div>
    <button type="button" class="desapilar" onclick={separar}>
      <Icono nombre="desapilar" />
      <span>Desapilar</span>
    </button>
  </div>
  <p class="nota">Aquí cada acción afecta solo a las fotos que elijas.</p>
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

  .volver:hover,
  .desapilar:hover {
    background: var(--superficie-alta);
  }

  .fila {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 1rem;
  }

  h1 {
    margin: 0.4rem 0 0;
    font-size: 2rem;
    font-weight: 650;
    line-height: 1.3;
  }

  .subtitulo {
    margin: 0.15rem 0 0;
    color: var(--texto-suave);
  }

  .desapilar {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    height: var(--objetivo);
    padding: 0 1rem;
    border: 1px solid var(--borde);
    border-radius: 999px;
    background: var(--superficie);
    color: var(--texto);
    font-weight: 500;
    cursor: pointer;
  }

  .nota {
    margin: 0.75rem 0 0;
    color: var(--texto-suave);
    font-size: 0.9rem;
  }
</style>
