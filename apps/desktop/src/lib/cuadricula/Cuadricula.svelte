<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick, type Snippet } from "svelte";
  import { duracion } from "#lib/visor/formato.ts";
  import {
    buscarFotos,
    buscarMeses,
    type Filtros,
    vistaFotos,
    vistaMeses,
    priorizarMiniaturas,
    type Cursor,
    type EventoMiniaturas,
    type FotoCuadricula,
    type Mes,
    type PaginaFotos,
    type Vista,
  } from "#lib/biblioteca.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import { borrarFiltros, busqueda } from "#lib/busqueda/busqueda.svelte.ts";
  import { sinFiltros } from "#lib/busqueda/filtros.ts";
  import { nombreTipo, textoFotos } from "#lib/pilas/pilas.ts";
  import { abrirPila } from "#lib/navegacion.svelte.ts";
  import { miniaturaUrl } from "#lib/media.ts";
  import { anotarTiempo, pantallaPintada, registroActivo } from "#lib/tiempos/tiempos.ts";
  import { apuntarMovimiento } from "#lib/movimiento/movimiento.svelte.ts";
  import {
    alternarDia,
    avisarFallo,
    clicEnFoto,
    haySeleccion,
    seleccion,
    teclaSeleccion,
    todasSeleccionadas,
  } from "#lib/seleccion/seleccion.svelte.ts";
  import { cambios } from "#lib/cambios.svelte.ts";
  import {
    alternarArchivo,
    alternarFavoritos,
    enviarSeleccionAPapelera,
    esTeclaPapelera,
    mostrarAviso,
    registrarFotos,
  } from "#lib/seleccion/acciones.svelte.ts";
  import { fechas } from "#lib/visor/fechas.svelte.ts";
  import Visor from "#lib/visor/Visor.svelte";
  import { copiarImagen } from "#lib/biblioteca.ts";
  import { copiaTexto, esTeclaCopiar, esTeclaDescargar, mayuscula } from "#lib/copiar/copiar.ts";
  import { descargarSeleccion } from "#lib/exportacion/exportacion.svelte.ts";
  import BarraMeses from "./BarraMeses.svelte";
  import { cargarTitulos } from "./titulos.svelte";
  import TituloDia from "./TituloDia.svelte";
  import { diaDe, disponer, nombreDia, ordenPrioridad, visibles, type Opciones } from "./disposicion";
  import { cuandoSeEliminan, enviadasEl } from "#lib/papelera/fechas.ts";
  import { borrado, pedirEliminar, pedirVaciar } from "#lib/papelera/papelera.svelte.ts";
  import {
    coleccionDe,
    esConProblemas,
    esVistaExplorar,
    etiquetaTamano,
    importadasEl,
    nombreTramo,
    textoArchivos,
    vacioProblemas,
  } from "#lib/explorar/explorar.ts";

  // Con `texto` o `filtros` (spec 024), la cuadrícula muestra solo los
  // resultados de esa búsqueda.
  // `onSalir` se llama con Esc cuando el visor no está abierto.
  // Sin `texto`, muestra una vista: Fotos, Favoritos o Archivo (spec 006), o
  // la Papelera (spec 015), agrupada por el día en que se envió cada foto.
  // `activa` es falso mientras otra capa la tapa: entonces no atiende teclas.
  let {
    texto = "",
    filtros = {},
    vista = "fotos",
    activa = true,
    onSalir,
    cabecera,
  }: {
    texto?: string;
    filtros?: Filtros;
    vista?: Vista;
    activa?: boolean;
    onSalir?: () => void;
    /** Algo que se desplaza con las fotos, encima de ellas (las subcarpetas en Carpetas, spec 028). */
    cabecera?: Snippet;
  } = $props();

  // Resultados de una búsqueda: con texto, con filtros o con las dos cosas.
  const resultados = $derived(texto !== "" || !sinFiltros(filtros));
  // Dentro de una pila abierta (spec 023) la primera foto es la portada y las
  // fotos se tratan una a una: sin insignia de pila ni recuento de la pila.
  const enPila = $derived(!resultados && typeof vista === "object" && "pila" in vista);

  const pedirMeses = () => (resultados ? buscarMeses(texto, filtros) : vistaMeses(vista));
  const pedirFotos = async (despues: Cursor | null, limite: number) => {
    if (resultados) return buscarFotos(texto, despues, limite, filtros);
    const pagina = await vistaFotos(vista, despues, limite);
    return enPila
      ? { ...pagina, photos: pagina.photos.map((f) => ({ ...f, stack: null })) }
      : pagina;
  };
  // En la búsqueda, en Favoritos, en un álbum y en una etiqueta salen
  // archivadas: llevan la caja. Las vistas de Explorar no las incluyen.
  const marcaArchivadas = $derived(
    resultados ||
      vista === "favoritos" ||
      (typeof vista === "object" && !esVistaExplorar(vista)),
  );
  const papelera = $derived(!resultados && vista === "papelera");
  // Añadidas recientemente agrupa por el día de importación (spec 021).
  const recientes = $derived(!resultados && coleccionDe(vista) === "recientes");
  // «Archivos grandes» agrupa por tramos de tamaño (spec 028): sus «días» y
  // «meses» son "t3", "t2" y "t1", cada uno en una fila nueva y sin barra de
  // meses; cada miniatura lleva su tamaño.
  const grandes = $derived(!resultados && coleccionDe(vista) === "grandes");

  const PAGINA = 500;
  // Margen por encima y por debajo de la pantalla que también se pinta, para
  // que al desplazarse rápido no se vean huecos.
  const MARGEN = 1200;

  let meses = $state<Mes[]>([]);
  // Se guardan sin reactividad profunda: son muchas y solo se añaden.
  let fotos = $state.raw<FotoCuadricula[]>([]);
  // Para la casilla «Incluir el movimiento» de la selección (spec 025).
  $effect(() => apuntarMovimiento(fotos));
  let siguiente: Cursor | null = null;
  let quedan = $state(true);
  let cargando = false;
  let error = $state("");
  // Ya han llegado los meses: hasta entonces no se dice que no hay fotos.
  let listo = $state(false);
  const total = $derived(meses.reduce((suma, m) => suma + m.photos, 0));

  // El panel de filtros enseña cuántos resultados hay.
  $effect(() => {
    if (!resultados || !listo) return;
    busqueda.resultados = total;
    return () => (busqueda.resultados = null);
  });

  // Versión de la miniatura de cada foto: sube cuando la cola la termina, para
  // volver a pedir la que antes dio 404. Las cargadas no se tocan.
  let versiones = $state.raw(new Map<number, number>());
  let fallidas = $state.raw(new Set<number>());
  // Miniaturas ya pintadas. Se modifica en el sitio y `versionCargadas`
  // avisa del cambio: copiar el conjunto en cada miniatura que llegaba
  // costaba cada vez más al recorrer miles de fotos.
  const cargadas = new Set<number>();
  let versionCargadas = $state(0);
  const estaCargada = (id: number) => versionCargadas >= 0 && cargadas.has(id);

  let contenedor = $state<HTMLDivElement>();
  let ancho = $state(0);
  let altoVista = $state(0);
  let desplazamiento = $state(0);
  // Alto de `cabecera`: el lienzo de las fotos empieza debajo.
  let altoCabecera = $state(0);
  const enLienzo = $derived(desplazamiento - altoCabecera);

  const opciones = $derived<Opciones>({
    ancho: Math.max(0, ancho - 24 - 64),
    altoFila: 150,
    separacion: 4,
    separacionDias: 16,
    altoTitulo: 44,
    anchoMinDia: 140,
    grupoEnFilaNueva: grandes,
  });
  const disposicion = $derived(disponer(meses, fotos, opciones));
  const enPantalla = $derived(
    visibles(disposicion.bloques, enLienzo - MARGEN, enLienzo + altoVista + MARGEN),
  );

  // Ids cargados de cada día, para marcar la casilla de su cabecera.
  const idsPorDia = $derived.by(() => {
    const porDia = new Map<string, number[]>();
    for (const foto of fotos) {
      const dia = diaDe(foto);
      const ids = porDia.get(dia);
      if (ids) ids.push(foto.id);
      else porDia.set(dia, [foto.id]);
    }
    return porDia;
  });

  function alPulsarFoto(e: MouseEvent, indice: number) {
    // Pulsar la insignia abre la pila (spec 023); con selección, selecciona.
    const pila = fotos[indice].stack;
    if (pila && !haySeleccion() && (e.target as Element).closest?.(".pila")) {
      abrirPila(pila.id);
      return;
    }
    const mods = { ctrl: e.ctrlKey || e.metaKey, mayus: e.shiftKey };
    if (!clicEnFoto(fotos[indice], mods)) abierta = indice;
  }

  function alPulsarCasilla(e: MouseEvent, indice: number) {
    clicEnFoto(fotos[indice], { ctrl: true, mayus: e.shiftKey });
  }

  // Ctrl + A y Esc, salvo con el visor abierto o escribiendo en un campo.
  // Se atiende en la fase de captura: así ningún otro manejador ni el motor
  // web (que con Ctrl + A selecciona el texto de la página) llega antes.
  function alPulsarTeclaCaptura(e: KeyboardEvent) {
    if (!activa || abierta !== null || !(e.ctrlKey || e.metaKey)) return;
    const destino = e.target as HTMLElement | null;
    if (destino?.closest("input, textarea, [contenteditable]")) return;
    if (teclaSeleccion(e.key, { ctrl: true, mayus: e.shiftKey, codigo: e.code })) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  function alPulsarTecla(e: KeyboardEvent) {
    if (!activa || abierta !== null) return;
    const destino = e.target as HTMLElement | null;
    if (destino?.closest("input, textarea, [contenteditable]")) return;
    if (teclaSeleccion(e.key, { ctrl: e.ctrlKey || e.metaKey, mayus: e.shiftKey, codigo: e.code })) {
      e.preventDefault();
      return;
    }
    // Copiar y descargar la selección (spec 020), salvo en la Papelera.
    if (haySeleccion() && vista !== "papelera") {
      if (esTeclaCopiar(e) && !copiaTexto(e.target, String(window.getSelection() ?? ""))) {
        e.preventDefault();
        void copiarSeleccion();
        return;
      }
      if (esTeclaDescargar(e)) {
        e.preventDefault();
        void descargarSeleccion([...seleccion.ids]);
        return;
      }
    }
    // Con selección, F marca favoritos, Mayús + A archiva y Supr envía a la
    // Papelera, como en el visor.
    if (!haySeleccion() || e.ctrlKey || e.metaKey || e.altKey) return;
    if ((e.key === "f" || e.key === "F") && !e.shiftKey) alternarFavoritos();
    else if ((e.key === "a" || e.key === "A") && e.shiftKey) alternarArchivo();
    else if (esTeclaPapelera(e) && vista !== "papelera") enviarSeleccionAPapelera();
    else return;
    e.preventDefault();
  }

  // Con una sola foto seleccionada, Ctrl + C la copia (spec 020).
  async function copiarSeleccion() {
    const ids = [...seleccion.ids];
    if (ids.length !== 1) {
      mostrarAviso({ texto: "Solo se puede copiar una foto a la vez", error: true });
      return;
    }
    mostrarAviso({ texto: "Copiando…" });
    try {
      if (await copiarImagen(ids[0])) mostrarAviso({ texto: "Imagen copiada" });
    } catch (e) {
      mostrarAviso({ texto: mayuscula(String(e)), error: true });
    }
  }

  // Archivar desde el visor: en Fotos la foto deja de estar y el visor pasa a
  // la siguiente (o a la anterior si era la última); igual al desarchivar en
  // Archivo. En la búsqueda y en Favoritos se queda.
  function alArchivarEnVisor(indice: number, archivada: boolean) {
    if (resultados) return;
    if (!(vista === "fotos" && archivada) && !(vista === "archivo" && !archivada)) return;
    fotos = fotos.toSpliced(indice, 1);
    if (fotos.length === 0) abierta = null;
    else if (indice >= fotos.length) abierta = fotos.length - 1;
  }

  // Enviada a la Papelera desde el visor: deja de estar en cualquier vista y
  // en la búsqueda, y el visor pasa a la siguiente (o a la anterior).
  function quitarDelVisor(indice: number) {
    fotos = fotos.toSpliced(indice, 1);
    if (fotos.length === 0) abierta = null;
    else if (indice >= fotos.length) abierta = fotos.length - 1;
  }

  // Foto abierta en el visor, por su posición en `fotos`.
  let abierta = $state<number | null>(null);

  /** Al cerrar el visor, la cuadrícula muestra y enfoca la última foto vista. */
  async function cerrarVisor() {
    const indice = abierta;
    ultimaVista = indice === null ? null : (fotos[indice]?.id ?? null);
    abierta = null;
    if (indice === null || !contenedor) return;
    const bloque = disposicion.bloques.find(
      (b) => b.tipo === "fila" && b.celdas.some((c) => c.indice === indice),
    );
    if (bloque && (bloque.y < enLienzo || bloque.y + bloque.alto > enLienzo + altoVista)) {
      contenedor.scrollTo({ top: Math.max(0, altoCabecera + bloque.y - altoVista / 3) });
      desplazamiento = contenedor.scrollTop;
    }
    await tick();
    // Si el visor llevó a otra vista (una etiqueta, una carpeta), ya no hay cuadrícula.
    contenedor?.querySelector<HTMLElement>(`[data-indice="${indice}"]`)?.focus();
  }

  async function cargarPagina() {
    if (cargando || !quedan) return;
    cargando = true;
    try {
      const pagina = await pedirFotos(siguiente, PAGINA);
      fotos = fotos.concat(pagina.photos);
      siguiente = pagina.next;
      quedan = pagina.next !== null;
    } catch (e) {
      error = String(e);
      quedan = false;
    } finally {
      cargando = false;
    }
  }

  // Última foto vista en el visor, para enfocarla tras recargar.
  let ultimaVista: number | null = null;

  /**
   * Vuelve a pedir los meses y las fotos ya cargadas sin mover el
   * desplazamiento, cuando cambia la fecha de alguna foto (spec 011).
   */
  async function recargar() {
    while (cargando) await new Promise((r) => setTimeout(r, 50));
    cargando = true;
    const cuantas = Math.max(fotos.length, 1);
    try {
      const nuevosMeses = await pedirMeses();
      let nuevas: FotoCuadricula[] = [];
      let cursor: Cursor | null = null;
      do {
        const pagina: PaginaFotos = await pedirFotos(cursor, PAGINA);
        nuevas = nuevas.concat(pagina.photos);
        cursor = pagina.next;
      } while (cursor !== null && nuevas.length < cuantas);
      const arriba = contenedor?.scrollTop ?? 0;
      meses = nuevosMeses;
      fotos = nuevas;
      siguiente = cursor;
      quedan = cursor !== null;
      await tick();
      if (contenedor) {
        contenedor.scrollTop = arriba;
        desplazamiento = contenedor.scrollTop;
      }
    } catch (e) {
      error = String(e);
    } finally {
      cargando = false;
    }
    // Si se eliminó la foto abierta (Papelera, spec 015), el visor pasa a la
    // que ha quedado en su sitio, o se cierra si ya no queda ninguna.
    if (abierta !== null && abierta >= fotos.length)
      abierta = fotos.length > 0 ? fotos.length - 1 : null;
    const indice = fotos.findIndex((f) => f.id === ultimaVista);
    if (indice >= 0 && abierta === null) {
      await tick();
      contenedor?.querySelector<HTMLElement>(`[data-indice="${indice}"]`)?.focus();
    }
  }

  // Al cambiar alguna fecha a mano, se recarga. La primera vez solo se anota
  // la versión: la carga inicial ya la hace `onMount`.
  // Lo mismo al marcar favoritos o archivar (spec 006).
  let versionFechas = fechas.version;
  let versionCambios = cambios.version;
  $effect(() => {
    if (fechas.version === versionFechas && cambios.version === versionCambios) return;
    versionFechas = fechas.version;
    versionCambios = cambios.version;
    if (listo) recargar();
  });

  // La barra de selección pregunta si las seleccionadas ya son favoritas.
  const porId = $derived(new Map(fotos.map((f) => [f.id, f])));
  onMount(() => registrarFotos((id) => porId.get(id)));

  // Mientras haya un tramo sin cargar a la vista, se piden más páginas.
  $effect(() => {
    if (enPantalla.some((b) => b.tipo === "pendiente")) cargarPagina();
  });

  // Las miniaturas que se ven pasan delante en la cola, con una pequeña espera
  // para no avisar al núcleo en cada evento de desplazamiento. Las del margen
  // van detrás: tras un salto largo, si fueran de arriba abajo, las filas de
  // encima de la vista harían esperar segundos a las que se ven.
  let temporizador: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const ids = ordenPrioridad(enPantalla, enLienzo, enLienzo + altoVista).map((i) => fotos[i].id);
    clearTimeout(temporizador);
    temporizador = setTimeout(() => {
      const faltan = ids.filter((id) => !estaCargada(id) && !fallidas.has(id));
      if (faltan.length > 0) priorizarMiniaturas(faltan).catch(() => {});
    }, 150);
  });

  function alEvento(evento: EventoMiniaturas) {
    if (evento.tipo === "ready") {
      const nuevas = new Map(versiones);
      for (const id of evento.photo_ids) nuevas.set(id, (nuevas.get(id) ?? 0) + 1);
      versiones = nuevas;
    } else if (evento.tipo === "failed") {
      fallidas = new Set([...fallidas, ...evento.photo_ids]);
    }
  }

  // La versión editada que se ve entra en la URL: al cambiarla, la miniatura
  // es otra aunque el id sea el mismo (spec 009).
  function url(foto: FotoCuadricula): string {
    return miniaturaUrl(foto.id, foto.edit_version, versiones.get(foto.id));
  }

  function alCargar(id: number) {
    if (cargadas.has(id)) return;
    cargadas.add(id);
    versionCargadas++;
  }

  // Registro de tiempos (spec 030): avisa una vez, un fotograma después de
  // que toda la primera pantalla tenga sus miniaturas. Sin el registro activo
  // no se mira nada.
  let medirPintado = $state(false);
  onMount(() => {
    registroActivo().then((activo) => (medirPintado = activo));
  });
  $effect(() => {
    if (!medirPintado) return;
    const celdas = visibles(disposicion.bloques, enLienzo, enLienzo + altoVista).flatMap((b) =>
      b.tipo === "fila" ? b.celdas.map((c) => fotos[c.indice]) : [],
    );
    const pintada = (f: FotoCuadricula) =>
      estaCargada(f.id) || fallidas.has(f.id) || f.thumbnail_failed || f.verify_problem === "falta";
    if (!pantallaPintada(celdas, pintada)) return;
    medirPintado = false;
    requestAnimationFrame(() => anotarTiempo({ tipo: "cuadricula", miniaturas: celdas.length }));
  });

  let pendienteDeDibujo = false;
  function alDesplazar() {
    if (pendienteDeDibujo) return;
    pendienteDeDibujo = true;
    requestAnimationFrame(() => {
      pendienteDeDibujo = false;
      desplazamiento = contenedor?.scrollTop ?? 0;
    });
  }

  onMount(() => {
    // Un fallo al leer los títulos no impide ver las fotos.
    cargarTitulos().catch(() => {});
    let dejarDeEscuchar: (() => void) | undefined;
    listen<EventoMiniaturas>("miniaturas", (e) => alEvento(e.payload))
      .then((f) => (dejarDeEscuchar = f))
      .catch(() => {});
    pedirMeses()
      .then((m) => {
        meses = m;
        listo = true;
        quedan = m.length > 0;
        return cargarPagina();
      })
      .catch((e) => (error = String(e)));
    return () => {
      dejarDeEscuchar?.();
      clearTimeout(temporizador);
    };
  });
</script>

<svelte:window onkeydown={alPulsarTecla} onkeydowncapture={alPulsarTeclaCaptura} />

<div
  class="vista"
  role="presentation"
  onkeydown={(e) => {
    // Con selección, Esc solo la quita (lo hace `alPulsarTecla`).
    if (e.key === "Escape" && abierta === null && !haySeleccion()) onSalir?.();
  }}
>
{#if papelera && listo && !error && total > 0}
  <div class="franja">
    <span>Las fotos de la papelera se eliminan para siempre a los 30 días.</span>
    <button type="button" disabled={borrado.enCurso} onclick={() => pedirVaciar(total)}>
      Vaciar papelera
    </button>
  </div>
{/if}
{#if texto && listo && !error && total > 0}
  <p class="resumen">
    {total.toLocaleString("es")}
    {total === 1 ? "foto" : "fotos"} para «{texto}»
  </p>
{/if}
<div class="marco">
<div
  id="cuadricula"
  class="cuadricula"
  bind:this={contenedor}
  bind:clientWidth={ancho}
  bind:clientHeight={altoVista}
  onscroll={alDesplazar}
>
  {#if cabecera}
    <div bind:clientHeight={altoCabecera}>{@render cabecera()}</div>
  {/if}
  {#if error}
    <p class="aviso" role="alert">{error}</p>
  {:else if listo && meses.length === 0}
    {#if !sinFiltros(filtros)}
      <div class="sin-filtros">
        <Icono nombre="filtros" tamano={56} grosor={1.2} />
        <p class="titulo">Ninguna foto cumple estos filtros</p>
        <p>Prueba a quitar alguno o a cambiar el texto.</p>
        <button type="button" onclick={borrarFiltros}>Borrar filtros</button>
      </div>
    {:else if texto}
      <div class="sin-resultados">
        <p class="titulo">No hay fotos para «{texto}»</p>
        <p>
          Se busca en el nombre del archivo, en sus carpetas y en la fecha: por ejemplo
          «playa», «marzo 2024» o «26/10».
        </p>
      </div>
    {:else if vista === "favoritos"}
      <p class="aviso">
        Aún no tienes favoritos. Pulsa la estrella o la tecla F en una foto para añadirla.
      </p>
    {:else if vista === "papelera"}
      <div class="sin-resultados">
        <p class="titulo">La papelera está vacía</p>
        <p>Las fotos que envíes aquí se eliminan para siempre a los 30 días.</p>
      </div>
    {:else if typeof vista === "object" && "album" in vista}
      <div class="sin-resultados">
        <p class="titulo">Este álbum está vacío</p>
        <p>Ve a Fotos, selecciona algunas y pulsa «Añadir a álbum».</p>
      </div>
    {:else if typeof vista === "object" && "etiqueta" in vista}
      <div class="sin-resultados">
        <p class="titulo">Ninguna foto tiene esta etiqueta</p>
        <p>Ve a Fotos, selecciona algunas y pulsa «Etiquetar».</p>
      </div>
    {:else if typeof vista === "object" && ("carpeta" in vista || "carpeta_origen" in vista)}
      <div class="sin-resultados">
        <p class="titulo">Esta carpeta ya no tiene fotos</p>
        <p>Las fotos enviadas a la papelera no salen en Carpetas.</p>
      </div>
    {:else if enPila}
      <div class="sin-resultados">
        <p class="titulo">Esta pila ya no tiene fotos</p>
        <p>Pulsa «Volver» para seguir con tu biblioteca.</p>
      </div>
    {:else if esConProblemas(vista)}
      {@const vacio = vacioProblemas(vista)}
      <div class="sin-resultados">
        <p class="titulo">{vacio.titulo}</p>
        <p>{vacio.texto}</p>
      </div>
    {:else if esVistaExplorar(vista)}
      <div class="sin-resultados">
        <p class="titulo">Aquí ya no queda nada</p>
        <p>Las fotos archivadas o enviadas a la papelera no salen en Explorar.</p>
      </div>
    {:else if vista === "archivo"}
      <p class="aviso">
        No hay nada archivado. Las fotos archivadas no salen en Fotos, pero siguen en tu
        biblioteca y en la búsqueda.
      </p>
    {:else}
      <p class="aviso">Esta biblioteca aún no tiene fotos.</p>
    {/if}
  {/if}

  <div class="lienzo" class:seleccionando={seleccion.ids.size > 0} style:height="{disposicion.alto}px">
    {#each enPantalla as bloque (bloque.tipo === "fila" ? `f${fotos[bloque.celdas[0].indice].id}` : `p${bloque.mes}`)}
      {#if bloque.tipo === "fila"}
        <div class="fila" style:transform="translateY({bloque.y}px)" style:height="{bloque.alto}px">
          {#each bloque.titulos as titulo, t (titulo.dia)}
            {@const idsDia = idsPorDia.get(titulo.dia) ?? []}
            {@const completo = todasSeleccionadas(idsDia)}
            {@const hasta = bloque.titulos[t + 1]?.x ?? opciones.ancho + opciones.separacionDias}
            <h2
              class="dia"
              style:left="{titulo.x}px"
              style:max-width="{hasta - titulo.x - opciones.separacionDias}px"
              style:height="{bloque.altoTitulo}px"
            >
              <!-- Con una sola foto basta su propia casilla, como en Google Fotos. -->
              {#if idsDia.length > 1}
                <button
                  type="button"
                  class="casilla-dia"
                  class:marcada={completo}
                  role="checkbox"
                  aria-checked={completo}
                  aria-label={grandes
                    ? `Seleccionar el tramo ${nombreTramo(titulo.dia)}`
                    : `Seleccionar el día ${nombreDia(titulo.dia)}`}
                  onclick={() => alternarDia(titulo.dia).catch(avisarFallo)}
                >
                  {#if completo}<Icono nombre="marca" tamano={14} grosor={3} />{/if}
                </button>
              {/if}
              {#if papelera}
                <span class="fecha">{enviadasEl(titulo.dia)}</span>
                <span class="quedan">· {cuandoSeEliminan(titulo.dia)}</span>
              {:else if recientes}
                <span class="fecha">{importadasEl(titulo.dia)}</span>
              {:else if grandes}
                {@const archivos = meses.find((m) => m.month === titulo.dia)?.photos ?? idsDia.length}
                <span class="fecha">{nombreTramo(titulo.dia)}</span>
                <span class="quedan">· {textoArchivos(archivos)}</span>
              {:else}
                <span class="fecha">{nombreDia(titulo.dia)}</span>
                <TituloDia dia={titulo.dia} />
              {/if}
            </h2>
          {/each}
          {#each bloque.celdas as celda (fotos[celda.indice].id)}
            {@const foto = fotos[celda.indice]}
            {@const marcada = seleccion.ids.has(foto.id)}
            <button
              type="button"
              class="celda"
              class:marcada
              data-indice={celda.indice}
              aria-label={foto.name}
              aria-pressed={seleccion.ids.size > 0 ? marcada : undefined}
              onclick={(e) => alPulsarFoto(e, celda.indice)}
              style:left="{celda.x}px"
              style:top="{bloque.altoTitulo}px"
              style:width="{celda.ancho}px"
              style:height="{bloque.alto - bloque.altoTitulo}px"
            >
              {#if foto.verify_problem === "falta"}
                <div class="sin-vista">
                  <span>Sin vista previa</span>
                </div>
              {:else if foto.thumbnail_failed || fallidas.has(foto.id)}
                <div class="sin-vista">
                  <span>{foto.media_kind === "video" ? "Vídeo sin vista previa" : "Sin vista previa"}</span>
                  <span class="nombre">{foto.name}</span>
                </div>
              {:else}
                {#key versiones.get(foto.id)}
                  <img
                    src={url(foto)}
                    alt={foto.name}
                    decoding="async"
                    draggable="false"
                    class:lista={estaCargada(foto.id)}
                    onload={() => alCargar(foto.id)}
                  />
                {/key}
              {/if}
              {#if grandes}
                <!-- En «Archivos grandes», el tamaño ocupa el sitio de la duración. -->
                <span class="insignia duracion" title={foto.media_kind === "video" ? "Vídeo" : undefined}>
                  {#if foto.media_kind === "video"}
                    <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true">
                      <path d="M7 4.5v15l12-7.5z" fill="currentColor" />
                    </svg>
                  {:else if foto.edit_version !== null}
                    <span class="lapiz" title="Editada"><Icono nombre="editar" tamano={12} grosor={2.4} /></span>
                  {/if}
                  {etiquetaTamano(foto.size_bytes)}
                </span>
              {:else if foto.media_kind === "video"}
                <span class="insignia duracion" title="Vídeo">
                  <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true">
                    <path d="M7 4.5v15l12-7.5z" fill="currentColor" />
                  </svg>
                  {#if foto.duration_ms}{duracion(foto.duration_ms)}{/if}
                </span>
              {/if}
              {#if enPila && celda.indice === 0}
                <span class="insignia portada" title="Portada de la pila">Portada</span>
              {/if}
              {#if foto.verify_problem}
                <span
                  class="insignia problema"
                  title={foto.verify_problem === "falta"
                    ? "El original ya no está en su sitio"
                    : "El original no coincide con el que se importó"}
                >
                  <Icono nombre="aviso" tamano={16} />
                  {foto.verify_problem === "falta" ? "Falta" : "Dañada"}
                </span>
              {/if}
              {#if foto.stack || foto.live}
                <!-- Arriba a la derecha: la pila manda en la esquina y la
                     insignia de movimiento (spec 025) va a su izquierda. -->
                <span class="esquina" class:tras-portada={enPila && celda.indice === 0}>
                  {#if foto.live}
                    <span
                      class="movimiento"
                      title={foto.live.kind === "emparejada"
                        ? "Live Photo: foto con su vídeo"
                        : "Foto con movimiento"}
                    >
                      <Icono nombre="movimiento" tamano={16} grosor={2} />
                    </span>
                  {/if}
                  {#if foto.stack}
                    <!-- Pila (spec 023): una casilla para todas sus fotos. -->
                    <span
                      class="pila"
                      title="Pila de {textoFotos(foto.stack.photos)} ({nombreTipo(foto.stack.kind)}). Pulsa para abrirla"
                    >
                      <Icono nombre="pila" tamano={14} grosor={2.2} />
                      {foto.stack.photos}
                    </span>
                  {/if}
                </span>
              {/if}
              {#if foto.favorite}
                <span class="insignia favorita" class:con-problema={foto.verify_problem} title="En Favoritos">
                  <Icono nombre="estrella" tamano={18} relleno />
                </span>
              {/if}
              {#if foto.edit_version !== null && !grandes}
                <span class="insignia editada" title="Editada">
                  <Icono nombre="editar" tamano={18} grosor={2.2} />
                </span>
              {/if}
              {#if marcaArchivadas && foto.archived}
                <span
                  class="insignia archivada"
                  class:junto={foto.edit_version !== null}
                  class:tras-duracion={foto.media_kind === "video"}
                  title="Archivada"
                >
                  <Icono nombre="archivo" tamano={16} />
                </span>
              {/if}
            </button>
            <!-- Fuera del botón de la celda: un botón no puede ir dentro de otro. -->
            <button
              type="button"
              class="casilla"
              class:marcada
              tabindex="-1"
              role="checkbox"
              aria-checked={marcada}
              aria-label="Seleccionar {foto.name}"
              onclick={(e) => alPulsarCasilla(e, celda.indice)}
              style:left="{celda.x + 8}px"
              style:top="{bloque.altoTitulo + 8}px"
            >
              {#if marcada}<Icono nombre="marca" tamano={16} grosor={3} />{/if}
            </button>
          {/each}
        </div>
      {:else}
        <div class="pendiente" style:transform="translateY({bloque.y}px)" style:height="{bloque.alto}px"></div>
      {/if}
    {/each}
  </div>
</div>
  {#if disposicion.marcas.length > 0 && !grandes}
    <BarraMeses
      marcas={disposicion.marcas}
      alto={disposicion.alto}
      {altoVista}
      desplazamiento={Math.max(0, enLienzo)}
      onIr={(y) => contenedor?.scrollTo({ top: altoCabecera + y })}
    />
  {/if}
</div>
</div>

{#if abierta !== null}
  <Visor
    {fotos}
    indice={abierta}
    {quedan}
    onCambiar={(i) => (abierta = i)}
    onCerrar={cerrarVisor}
    onPedirMas={cargarPagina}
    enArchivo={!resultados && vista === "archivo"}
    onArchivada={alArchivarEnVisor}
    onEnviadaPapelera={papelera ? undefined : quitarDelVisor}
    onRestaurada={papelera ? quitarDelVisor : undefined}
    onEliminar={papelera ? (id) => pedirEliminar([id]) : undefined}
    pilaAbierta={enPila && typeof vista === "object" && "pila" in vista ? vista.pila : undefined}
    origenPase={papelera
      ? undefined
      : resultados
        ? { busqueda: sinFiltros(filtros) ? texto : { texto, filtros } }
        : { vista }}
  />
{/if}

<style>
  .vista {
    display: flex;
    flex-direction: column;
    height: 100%;
    /* Mayús + clic y Ctrl + A seleccionan fotos, no el texto de la página. */
    -webkit-user-select: none;
    user-select: none;
  }

  .vista :global(:is(input, textarea, [contenteditable])) {
    -webkit-user-select: text;
    user-select: text;
  }

  .marco {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .franja {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    margin: 1rem 64px 0.25rem 24px;
    padding: 0.6rem 0.6rem 0.6rem 1rem;
    border-radius: var(--radio);
    background: var(--superficie-alta);
    color: var(--texto-suave);
  }

  .franja span {
    flex: 1;
    min-width: 12rem;
  }

  .franja button {
    min-height: var(--objetivo);
    padding: 0 1rem;
    border: 1px solid var(--borde);
    border-radius: 999px;
    background: var(--superficie);
    color: var(--texto);
    font-weight: 500;
    cursor: pointer;
  }

  .franja button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .quedan {
    flex: none;
    margin-left: 0.35rem;
    color: var(--texto-suave);
    font-weight: 400;
  }

  .resumen {
    margin: 0;
    padding: 1rem 64px 0.25rem 24px;
    color: var(--texto-suave);
    font-size: 0.9rem;
  }

  .sin-filtros {
    display: flex;
    flex-direction: column;
    align-items: center;
    margin: 8rem auto 0;
    max-width: 32rem;
    color: var(--texto-suave);
    text-align: center;
  }

  .sin-filtros p {
    margin: 0.25rem 0;
  }

  .sin-filtros .titulo {
    margin-top: 1rem;
    color: var(--texto);
    font-size: 1.25rem;
    font-weight: 600;
  }

  .sin-filtros button {
    min-height: var(--objetivo);
    margin-top: 1rem;
    padding: 0 1.1rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio);
    background: var(--superficie);
    color: var(--texto);
    font: inherit;
    cursor: pointer;
  }

  .sin-resultados {
    max-width: 32rem;
    padding: 3rem 0;
    color: var(--texto-suave);
  }

  .sin-resultados .titulo {
    margin-bottom: 0.5rem;
    color: var(--texto);
    font-size: 1.1rem;
    font-weight: 500;
  }

  .cuadricula {
    position: relative;
    height: 100%;
    overflow-x: hidden;
    overflow-y: auto;
    padding: 0 64px 24px 24px;
    contain: strict;
    /* La barra de meses sustituye a la del sistema. */
    scrollbar-width: none;
  }

  .cuadricula::-webkit-scrollbar {
    display: none;
  }

  .lienzo {
    position: relative;
  }

  .fila,
  .pendiente {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    will-change: transform;
  }

  .dia {
    position: absolute;
    top: 0;
    display: flex;
    align-items: center;
    margin: 0;
    font-size: 0.9rem;
    font-weight: 500;
    white-space: nowrap;
    /* El título no pasa del sitio de su día: ni pisa el del día siguiente ni
       la barra de meses, ni abre un desplazamiento lateral. Lo que no cabe
       (el botón «Añadir título» de un día estrecho) baja a una segunda
       línea que queda oculta. */
    flex-wrap: wrap;
    align-content: flex-start;
    overflow: hidden;
  }

  /* Hace que la primera línea ocupe todo el alto del título, para que su
     contenido siga centrado aunque haya una segunda línea oculta. */
  .dia::before {
    content: "";
    height: 100%;
  }

  /* Con el título recortado, el contorno del foco va por dentro para que se vea. */
  .dia :global(:focus-visible) {
    outline-offset: -2px;
  }

  .fecha {
    flex: none;
  }

  .celda {
    position: absolute;
    padding: 0;
    border: 0;
    overflow: hidden;
    border-radius: 2px;
    background: var(--hueco);
    cursor: pointer;
  }

  .celda:focus-visible {
    outline-offset: -2px;
  }

  /* Seleccionada: miniatura algo reducida dentro de un marco de acento. */
  .celda.marcada {
    background: var(--acento-suave);
  }

  .celda.marcada img,
  .celda.marcada .sin-vista {
    transform: scale(0.88);
    border-radius: 6px;
  }

  .celda.marcada::after {
    content: "";
    position: absolute;
    inset: 0;
    border: 3px solid var(--acento);
    border-radius: 2px;
    pointer-events: none;
  }

  /* El círculo sale al pasar el ratón y siempre mientras hay selección. */
  .casilla {
    position: absolute;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 2px solid #fff;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.18);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    color: var(--acento-texto);
    cursor: pointer;
    opacity: 0;
    transition: opacity 80ms ease-out;
  }

  .celda:hover + .casilla,
  .casilla:hover,
  .seleccionando .casilla {
    opacity: 1;
  }

  .casilla.marcada {
    border-color: var(--acento);
    background: var(--acento);
  }

  .insignia {
    position: absolute;
    bottom: 8px;
    display: flex;
    color: #fff;
    pointer-events: none;
  }

  /* Duración de un vídeo (spec 019): sobre una pastilla para que se lea en
     miniaturas claras. Los vídeos no se editan, así que no choca con el lápiz. */
  .duracion {
    right: 8px;
    align-items: center;
    gap: 4px;
    padding: 2px 7px 2px 6px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.55);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: 18px;
    white-space: nowrap;
  }

  .lapiz {
    display: flex;
  }

  /* Pila (spec 023) y movimiento (spec 025): arriba a la derecha, lejos de
     la casilla de selección. */
  .esquina {
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    color: #fff;
    pointer-events: none;
  }

  .esquina.tras-portada {
    right: 84px;
  }

  .pila {
    display: flex;
  }

  /* Solo el icono, sobre una pastilla redonda como la de la pila. */
  .movimiento {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.6);
  }

  /* Lo que encontró «Comprobar biblioteca» (spec 022). */
  .problema {
    left: 8px;
  }

  .pila,
  .problema {
    align-items: center;
    gap: 4px;
    padding: 2px 8px 2px 6px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.6);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: 18px;
    /* Pulsarla abre la pila. */
    pointer-events: auto;
    cursor: pointer;
  }

  .pila:hover {
    background: rgba(0, 0, 0, 0.8);
  }

  /* «Portada» en la vista de una pila: donde va la insignia de las demás. */
  .portada {
    top: 8px;
    right: 8px;
    bottom: auto;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.6);
    font-size: 12px;
    font-weight: 600;
    line-height: 18px;
  }

  .favorita.con-problema {
    left: 96px;
  }

  .favorita {
    left: 8px;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
  }

  /* El lápiz va abajo a la derecha; si también está archivada, la caja se
     pone a su izquierda. */
  .editada {
    right: 8px;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
  }

  .archivada.tras-duracion {
    right: 84px;
  }

  .archivada.junto {
    right: 36px;
  }

  .archivada {
    right: 8px;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.45);
  }

  .casilla-dia {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    margin-right: 0.5rem;
    padding: 0;
    border: 2px solid var(--texto-suave);
    border-radius: 50%;
    background: transparent;
    color: var(--acento-texto);
    cursor: pointer;
    /* Oculta no ocupa sitio: la fecha queda alineada con las fotos. */
    display: none;
  }

  .dia:hover .casilla-dia,
  .casilla-dia:focus-visible,
  .casilla-dia.marcada,
  .seleccionando .casilla-dia {
    display: inline-flex;
  }

  .casilla-dia.marcada {
    border-color: var(--acento);
    background: var(--acento);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 120ms ease-out;
    user-select: none;
  }

  img.lista {
    opacity: 1;
  }

  .pendiente {
    background: repeating-linear-gradient(
      to bottom,
      var(--hueco) 0 150px,
      transparent 150px 154px
    );
    opacity: 0.6;
  }

  .sin-vista {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    height: 100%;
    padding: 8px;
    color: var(--texto-suave);
    font-size: 0.8rem;
    text-align: center;
  }

  .nombre {
    max-width: 100%;
    overflow: hidden;
    font-family: var(--fuente-mono);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .aviso {
    padding: 2rem 0;
    color: var(--texto-suave);
  }
</style>
