<script lang="ts">
  // Visor a pantalla completa, estilo Cuarto oscuro (decisión 003). Muestra al
  // instante la miniatura ampliada y la cambia por la foto completa en cuanto
  // carga. La anterior y la siguiente se precargan en memoria.
  import { abrirDialogo, guardarDialogo } from "#lib/dialogos.ts";
  import { carpetaPropuesta } from "#lib/exportacion/carpeta.ts";
  import { destino } from "#lib/exportacion/exportacion.svelte.ts";
  import { onDestroy, onMount } from "svelte";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";
  import { listen } from "@tauri-apps/api/event";
  import {
    abrirConOtraAplicacion,
    abrirMovimientoFuera,
    datosMovimiento,
    deshacerMovimiento,
    separarMovimiento,
    camara as pedirCamara,
    copiarImagen,
    descargar as descargarFoto,
    guardarComo as guardarFotoComo,
    mostrarEnCarpeta,
    carpetaInicial,
    copiasIdenticas,
    datosVideo,
    detalles as pedirDetalles,
    ediciones as pedirEdiciones,
    elegirVersion,
    exportar,
    ponerFecha,
    quitarFechaManual,
    type Camara,
    type EventoMiniaturas,
    type DatosMovimiento,
    type DatosVideo,
    type CarpetaOrigen,
    type Detalles,
    type Lugar,
    lugarDeFoto,
    type Ediciones,
    type Alcance,
    type FotoCuadricula,
    type Geometria,
    type TamanoExportacion,
  } from "#lib/biblioteca.ts";
  import { cargarMiembros, vecinoEnPila } from "#lib/pilas/miembros.ts";
  import { nombreTipo } from "#lib/pilas/pilas.ts";
  import { alternarTiraPila, tiraPila } from "#lib/pilas/tira.svelte.ts";
  import TiraPila from "#lib/pilas/TiraPila.svelte";
  import { usarFotoComoPortada } from "#lib/pilas/acciones.svelte.ts";
  import Icono from "#lib/componentes/Icono.svelte";
  import {
    carpetaDe,
    copiaTexto,
    esTeclaCopiar,
    esTeclaDescargar,
    esTeclaGuardarComo,
    mayuscula,
    nombreDe,
    unir,
  } from "#lib/copiar/copiar.ts";
  import { avisarCambio } from "#lib/cambios.svelte.ts";
  import { lineaCompartida } from "#lib/editor/compartida.ts";
  import Editor from "#lib/editor/Editor.svelte";
  import EtiquetasFoto from "#lib/etiquetas/EtiquetasFoto.svelte";
  import { importadaEl, posicionDeOrigen, rutaOrigen } from "#lib/carpetas/carpetas.ts";
  import { abrirCarpeta, abrirEtiqueta, abrirLugar, abrirPila } from "#lib/navegacion.svelte.ts";
  import { lugarCompleto } from "#lib/explorar/explorar.ts";
  import { fotoUrl, miniaturaUrl, movimientoUrl, videoUrl, visionadoUrl } from "#lib/media.ts";
  import {
    cancelarVisionado,
    hayVisionado,
    porcentaje,
    prepararVisionado,
    sePuedePreparar,
    visionadoDisponible,
    type EventoVisionado,
  } from "#lib/visionado.ts";
  import { anotarRecarga, recargaDe } from "./recargas.svelte.ts";
  import { anotarTiempo } from "#lib/tiempos/tiempos.ts";
  import {
    exportarMovimiento,
    fuenteMovimiento,
    lineaMovimiento,
  } from "#lib/movimiento/movimiento.svelte.ts";
  import { describirErrorVideo } from "#lib/miniaturas-video/generador.ts";
  import {
    accionVideo,
    aplicarAccion,
    registrarVideo,
    seguirTrasTerminar,
    sonido,
    vigilarAtascos,
    type Vigilante,
  } from "./reproductor";
  import {
    archivarFoto,
    enviarFotoAPapelera,
    esTeclaPapelera,
    marcarFavorita,
    mostrarAviso,
    restaurarFoto,
  } from "#lib/seleccion/acciones.svelte.ts";
  import { seEliminaraEl } from "#lib/papelera/fechas.ts";
  import { borrado } from "#lib/papelera/papelera.svelte.ts";
  import { CacheImagenes, vecinas } from "./cache";
  import {
    abrirPase,
    esTeclaPase,
    indiceDeInicio,
    pase,
    pedirLista,
    SIN_FOTOS,
    type OrigenPase,
  } from "#lib/diapositivas/abrir.svelte.ts";
  import { fechas } from "./fechas.svelte";
  import {
    apertura,
    cambiosVersion,
    camposFecha,
    coordenadas,
    cuandoVersion,
    dimensiones,
    duracion,
    exposicion,
    fecha,
    fechaCaptura,
    fechaManual,
    focal,
    tamano,
  } from "./formato";

  let {
    fotos,
    indice,
    quedan,
    onCambiar,
    onCerrar,
    onPedirMas,
    enArchivo = false,
    onArchivada,
    onEnviadaPapelera,
    onRestaurada,
    onEliminar,
    alcance,
    pilaAbierta,
    origenPase,
  }: {
    fotos: FotoCuadricula[];
    indice: number;
    quedan: boolean;
    onCambiar: (indice: number) => void;
    onCerrar: () => void;
    onPedirMas: () => void;
    // Dentro de Archivo el botón desarchiva (spec 006).
    enArchivo?: boolean;
    // Tras archivar o desarchivar: la cuadrícula decide si la foto deja de
    // estar en la vista y el visor pasa a la siguiente.
    onArchivada?: (indice: number, archivada: boolean) => void;
    // Tras enviarla a la Papelera (spec 015): la cuadrícula la quita y el
    // visor pasa a la siguiente. Sin él, no se ofrece el botón.
    onEnviadaPapelera?: (indice: number) => void;
    // Visor de la Papelera (spec 015): solo restaurar o eliminar para
    // siempre; no se edita, ni se marca, ni se archiva. `date` de cada foto
    // es la fecha en que se envió.
    onRestaurada?: (indice: number) => void;
    onEliminar?: (id: number) => void;
    // Sobre qué fotos actúan favoritos, archivo y Papelera (spec 023): en
    // Duplicados y en la vista de una pila, solo sobre la que se ve.
    alcance?: Alcance;
    // La pila cuya vista es esta cuadrícula: ahí se ofrece «Usar como portada».
    pilaAbierta?: number;
    // La vista o la búsqueda de la que se abrió, para el pase de diapositivas
    // (spec 028). Sin ella no se ofrece el pase.
    origenPase?: OrigenPase;
  } = $props();
  const alcanceVisor = $derived<Alcance | undefined>(
    alcance ?? (pilaAbierta === undefined ? undefined : "foto"),
  );

  const enPapelera = $derived(onRestaurada !== undefined);

  type Completa = {
    img: HTMLImageElement;
    estado: "cargando" | "lista" | "error";
    aviso?: string;
  };

  // Sube cada vez que una imagen termina de cargar, para volver a pintar.
  let cambios = $state(0);

  // La versión editada que trajo la vista (spec 009), para la URL de la foto.
  // Las de una pila vienen con sus miembros.
  function edicionDe(id: number): number | null {
    return (fotos.find((f) => f.id === id) ?? miembros.find((m) => m.id === id))?.edit_version ?? null;
  }

  // URLs con la versión editada y los cambios de esta sesión (recargas.svelte.ts):
  // si no, al volver a abrir el visor se vería la imagen de antes de editar.
  const urlFoto = (id: number) => fotoUrl(id, edicionDe(id), recargaDe(id));

  // La miniatura de una edición recién guardada (o de otra versión) da 404
  // hasta que la cola la hace: al avisar la cola de que está, sube su número
  // para volver a pedirla, y mientras tanto la rota no se enseña.
  const miniaturasListas = new SvelteMap<number, number>();
  const miniaturasRotas = new SvelteSet<string>();
  function urlMiniatura(id: number): string {
    const url = miniaturaUrl(id, edicionDe(id), recargaDe(id));
    const lista = miniaturasListas.get(id);
    return lista ? `${url}${url.includes("?") ? "&" : "?"}l=${lista}` : url;
  }
  onMount(() => {
    let dejar: (() => void) | undefined;
    let fuera = false;
    listen<EventoMiniaturas>("miniaturas", ({ payload }) => {
      if (payload.tipo !== "ready") return;
      for (const id of payload.photo_ids) miniaturasListas.set(id, (miniaturasListas.get(id) ?? 0) + 1);
    })
      .then((f) => (fuera ? f() : (dejar = f)))
      .catch(() => {});
    return () => {
      fuera = true;
      dejar?.();
    };
  });

  const cache = new CacheImagenes<Completa>(
    5,
    (id) => {
      const img = new Image();
      const completa: Completa = { img, estado: "cargando" };
      // Un vídeo no se precarga (spec 019): el visor usa su `<video>`.
      if (fotos.find((f) => f.id === id)?.media_kind === "video") return completa;
      img.decoding = "async";
      img.onload = () => {
        completa.estado = "lista";
        cambios++;
      };
      img.onerror = async () => {
        completa.estado = "error";
        completa.aviso = await motivo(id);
        cambios++;
      };
      img.src = urlFoto(id);
      return completa;
    },
    (completa) => {
      // Soltar la imagen para que el motor web libere la memoria.
      completa.img.onload = completa.img.onerror = null;
      completa.img.src = "";
    },
  );

  /** Por qué no se pudo mostrar: el protocolo responde 404 si falta el archivo. */
  async function motivo(id: number): Promise<string> {
    try {
      const respuesta = await fetch(fotoUrl(id));
      if (respuesta.status === 404) return "El archivo no está en el disco";
    } catch {
      // Sin respuesta: se da el aviso general.
    }
    return "No se puede mostrar esta foto";
  }

  // La tarjeta de la cuadrícula; si es una pila (spec 023), se puede ver
  // cualquiera de sus fotos desde la tira sin cambiar de tarjeta.
  const tarjeta = $derived(fotos[indice]);
  const pila = $derived(tarjeta?.stack ?? null);
  let miembros = $state<FotoCuadricula[]>([]);
  let elegida = $state<number | null>(null);
  const foto = $derived(miembros.find((m) => m.id === elegida) ?? tarjeta);
  $effect(() => {
    const id = pila?.id ?? null;
    void pila?.photos;
    elegida = null;
    miembros = [];
    if (id === null) return;
    let vigente = true;
    cargarMiembros(id)
      .then((m) => {
        if (vigente) miembros = m;
      })
      .catch(() => {});
    return () => {
      vigente = false;
    };
  });

  /** Mayús + flechas: la foto anterior o siguiente de la tira de la pila. */
  function recorrerPila(paso: number) {
    const destino = vecinoEnPila(miembros, foto?.id, paso);
    if (destino) elegida = destino.id;
  }

  /** «Usar como portada» (spec 023): solo en la vista de una pila, y no en la portada. */
  const puedePortada = $derived(pilaAbierta !== undefined && !enPapelera && indice > 0);

  async function ponerDePortada() {
    if (!foto || marcando || !puedePortada) return;
    marcando = true;
    if (await usarFotoComoPortada(foto.id)) datosCambiados = true;
    marcando = false;
  }

  function abrirLaPila() {
    if (!pila) return;
    const id = pila.id;
    onCerrar();
    abrirPila(id);
  }
  // Vídeos (spec 019).
  const esVideo = $derived(foto?.media_kind === "video");
  let reproductor = $state<HTMLVideoElement | null>(null);
  let noReproducible = $state(false);
  let errorVideo = $state("");
  let abriendoFuera = $state(false);
  // Copias de visionado (spec 031): solo en Windows, donde hay ffmpeg. Con
  // copia, el `<video>` la reproduce a ella; sin copia y si el motor web no
  // entiende el vídeo, se prepara con barra y «Cancelar».
  let conVisionado = $state(false);
  visionadoDisponible().then((si) => (conVisionado = si));
  let usarCopia = $state(false);
  let comprobandoCopia = $state(false);
  let preparando = $state<number | null>(null);
  $effect(() => {
    const id = foto?.id;
    const video = esVideo;
    noReproducible = false;
    errorVideo = "";
    usarCopia = false;
    preparando = null;
    if (id === undefined || !video || !conVisionado) {
      comprobandoCopia = false;
      return;
    }
    // Antes de cargar el original se mira si ya hay copia, para no pedir
    // a WebView2 un vídeo que no va a poder leer.
    let vigente = true;
    comprobandoCopia = true;
    hayVisionado(id)
      .then((hay) => {
        if (vigente) usarCopia = hay;
      })
      .catch(() => {})
      .finally(() => {
        if (vigente) comprobandoCopia = false;
      });
    return () => {
      vigente = false;
      // Al pasar a otro elemento o cerrar el visor se cancela lo que haya.
      if (preparando !== null) void cancelarVisionado(id).catch(() => {});
    };
  });
  onMount(() => {
    let dejar: (() => void) | undefined;
    let fuera = false;
    listen<EventoVisionado>("visionado", ({ payload }) => alEventoVisionado(payload))
      .then((f) => (fuera ? f() : (dejar = f)))
      .catch(() => {});
    return () => {
      fuera = true;
      dejar?.();
    };
  });

  function alEventoVisionado(e: EventoVisionado) {
    if (e.id !== foto?.id || preparando === null) return;
    switch (e.estado) {
      case "en_curso":
        preparando = e.fraccion;
        break;
      case "lista":
        preparando = null;
        usarCopia = true;
        noReproducible = false;
        errorVideo = "";
        break;
      case "cancelada":
        preparando = null;
        noReproducible = true;
        errorVideo = "Se ha cancelado la preparación.";
        break;
      case "fallida":
        preparando = null;
        noReproducible = true;
        errorVideo = e.error ?? "";
        break;
    }
  }

  function cancelarPreparacion() {
    if (foto && preparando !== null) void cancelarVisionado(foto.id).catch(() => {});
  }

  // Vigilante de atascos: si el vídeo se queda parado reproduciendo, o en
  // pausa tras pedirle `play()`, se vuelve a crear el `<video>` (como cerrar
  // y abrir) en el mismo punto.
  let reaperturas = $state(0);
  let reanudarEn: number | null = null;
  let vigilante: Vigilante | null = null;
  $effect(() => {
    const id = idVideo;
    if (id === undefined || !esVideo || noReproducible || preparando !== null || comprobandoCopia)
      return;
    const este = vigilarAtascos(() => reproductor, {
      reabrir(segundos, estado) {
        registrarVideo(id, `${estado}; se reabre en ${segundos.toFixed(2)} s`);
        reanudarEn = segundos;
        reaperturas++;
      },
      rendirse(estado) {
        registrarVideo(id, `sigue ${estado}; se deja de intentar`);
        errorVideo = "Se ha quedado parado y no se ha podido reanudar.";
        noReproducible = true;
      },
    });
    vigilante = este;
    return () => {
      este.parar();
      if (vigilante === este) vigilante = null;
    };
  });

  function alTenerDatosVideo(video: HTMLVideoElement) {
    if (reanudarEn === null) return;
    video.currentTime = reanudarEn;
    reanudarEn = null;
    // Reabierto por un atasco: se pide `play()` y se vigila que arranque.
    const promesa = video.play();
    vigilante?.arranque(promesa);
    void promesa.catch(() => {});
  }

  function alFallarVideo() {
    const error = reproductor?.error ?? null;
    if (foto && conVisionado && sePuedePreparar(error?.code, usarCopia)) {
      const id = foto.id;
      preparando = 0;
      prepararVisionado(id).catch((e) => {
        if (foto?.id !== id) return;
        preparando = null;
        errorVideo = String(e);
        noReproducible = true;
      });
      return;
    }
    errorVideo = describirErrorVideo(error);
    noReproducible = true;
  }

  async function abrirFuera() {
    if (!foto || abriendoFuera) return;
    abriendoFuera = true;
    try {
      await abrirConOtraAplicacion(foto.id);
    } catch (e) {
      avisar(String(e), true);
    } finally {
      abriendoFuera = false;
    }
  }

  // Fotos con movimiento (spec 025): el botón Movimiento, `Espacio` o mantener
  // pulsado el ratón reproducen el clip una vez, sin sonido, en el sitio de la
  // foto; al acabar se vuelve a la foto.
  // Fotos separadas en esta sesión (Separar, en Detalles): dejan de enseñarse
  // con movimiento aunque la lista del visor aún no se haya recargado.
  let separadas = $state(new Set<number>());
  const conMovimiento = $derived(!esVideo && !!foto?.live && !separadas.has(foto.id));
  const srcMovimiento = $derived.by(() => {
    if (!foto?.live) return "";
    const f = fuenteMovimiento(foto.id, foto.live);
    return f.tipo === "video" ? videoUrl(f.id) : movimientoUrl(f.id);
  });
  let estadoMovimiento = $state<"quieto" | "reproduciendo" | "no_reproducible">("quieto");
  let avanceMovimiento = $state(0); // 0 a 1
  let abriendoMovimiento = $state(false);
  let manteniendo: ReturnType<typeof setTimeout> | undefined;
  // Si el clip empezó por mantener pulsado, soltar lo para; si empezó con el
  // botón o con `Espacio`, sigue hasta el final.
  let porMantener = false;
  let menuMovimiento = $state(false);
  $effect(() => {
    void foto?.id;
    estadoMovimiento = "quieto";
    avanceMovimiento = 0;
    menuMovimiento = false;
  });

  function reproducirMovimiento() {
    if (!conMovimiento) return;
    if (estadoMovimiento === "reproduciendo") return pararMovimiento();
    porMantener = false;
    avanceMovimiento = 0;
    estadoMovimiento = "reproduciendo";
  }

  function pararMovimiento() {
    porMantener = false;
    if (estadoMovimiento === "reproduciendo") estadoMovimiento = "quieto";
  }

  function alAvanzarMovimiento(v: HTMLVideoElement) {
    if (v.duration > 0) avanceMovimiento = v.currentTime / v.duration;
  }

  // Mantener pulsado sobre la foto: se reproduce mientras se mantiene.
  function alApretarFoto(e: PointerEvent) {
    if (!conMovimiento || e.button !== 0 || estadoMovimiento !== "quieto") return;
    manteniendo = setTimeout(() => {
      manteniendo = undefined;
      reproducirMovimiento();
      porMantener = true;
    }, 250);
  }

  function alSoltarFoto() {
    if (manteniendo) clearTimeout(manteniendo);
    else if (porMantener) pararMovimiento();
    manteniendo = undefined;
  }

  // Separar (spec 025): la Live Photo deja ir a su vídeo, que vuelve a la
  // cuadrícula; la incrustada deja de enseñarse con movimiento. Con «Deshacer».
  async function separar() {
    if (!foto) return;
    const id = foto.id;
    const emparejada = datosMov?.tipo === "emparejada";
    menuMovimiento = false;
    try {
      const undo = await separarMovimiento(id);
      separadas = new Set(separadas).add(id);
      mostrarAviso({
        texto: emparejada ? "Foto y vídeo separados" : "Ya no se enseña con movimiento",
        deshacer: async () => {
          await deshacerMovimiento(undo);
          const otras = new Set(separadas);
          otras.delete(id);
          separadas = otras;
          avisarCambio();
        },
      });
      avisarCambio();
    } catch (e) {
      avisar(String(e), true);
    }
  }

  async function abrirMovimiento() {
    if (!foto || abriendoMovimiento) return;
    abriendoMovimiento = true;
    try {
      await abrirMovimientoFuera(foto.id);
    } catch (e) {
      avisar(String(e), true);
    } finally {
      abriendoMovimiento = false;
    }
  }
  function alCargarVideo(video: HTMLVideoElement) {
    video.volume = sonido.volumen;
    video.muted = sonido.silencio;
  }

  // Se crea de nuevo con cada elemento, igual que el `<video>` del `{#key}`.
  const idVideo = $derived(foto?.id);
  const trasFin = $derived.by(() => {
    void idVideo;
    return seguirTrasTerminar((promesa) => vigilante?.arranque(promesa));
  });

  function alCambiarVolumen(video: HTMLVideoElement) {
    sonido.volumen = video.volume;
    sonido.silencio = video.muted;
  }
  // Copia del estado de la imagen: si fuera el mismo objeto, Svelte no vería
  // que ha cambiado al terminar de cargar.
  const completa = $derived.by(() => {
    void cambios;
    if (!foto) return undefined;
    const { img, estado, aviso } = cache.obtener(foto.id);
    return { src: img.src, estado, aviso };
  });

  // Registro de tiempos (spec 030): desde que se enseña una foto (al abrir el
  // visor o al pasar a otra) hasta que se ve la imagen completa. La marca solo
  // llega al núcleo si el registro está activo.
  let mostrada: { id: number; desde: number } | null = null;
  $effect.pre(() => {
    const id = foto?.id;
    if (id !== undefined && !esVideo && mostrada?.id !== id)
      mostrada = { id, desde: performance.now() };
  });
  function alVerseNitida(id: number) {
    if (mostrada?.id !== id) return;
    const ms = Math.round(performance.now() - mostrada.desde);
    mostrada = null;
    anotarTiempo({ tipo: "visor", id, ms });
  }

  // Precarga de las vecinas y, cerca del final de lo cargado, más páginas.
  $effect(() => {
    cache.precargar(vecinas(indice, fotos.length).map((i) => fotos[i].id));
    if (quedan && indice >= fotos.length - 3) onPedirMas();
  });

  onDestroy(() => {
    cache.vaciar();
    // Las cuadrículas se recargan al cerrar, no antes: así la foto no se
    // mueve de la tira mientras se mira.
    if (fechaCambiada) fechas.version++;
  });

  // Favoritos y archivo (spec 006). Lo cambiado aquí se ve al momento; las
  // cuadrículas se recargan al cerrar, como con la fecha.
  const favoritas = new SvelteMap<number, boolean>();
  let datosCambiados = false;
  let marcando = $state(false);
  const esFavorita = $derived(foto ? (favoritas.get(foto.id) ?? foto.favorite) : false);
  // Archivada o no, según lo último que se hizo aquí: una foto archivada
  // (en Archivo, o en la búsqueda, un álbum…) se desarchiva, no se vuelve a
  // archivar.
  const archivadas = new SvelteMap<number, boolean>();
  const esArchivada = $derived(
    foto ? (archivadas.get(foto.id) ?? (enArchivo || foto.archived)) : false,
  );

  async function alternarFavorita() {
    if (!foto || marcando) return;
    const id = foto.id;
    const favorito = !esFavorita;
    marcando = true;
    if (await marcarFavorita(id, favorito, alcanceVisor)) {
      favoritas.set(id, favorito);
      datosCambiados = true;
    }
    marcando = false;
  }

  async function alternarArchivada() {
    if (!foto || marcando) return;
    const id = foto.id;
    const archivada = !esArchivada;
    marcando = true;
    if (await archivarFoto(id, archivada, alcanceVisor)) {
      archivadas.set(id, archivada);
      datosCambiados = true;
      onArchivada?.(indice, archivada);
    }
    marcando = false;
  }

  async function aPapelera() {
    if (!foto || marcando || !onEnviadaPapelera) return;
    marcando = true;
    if (await enviarFotoAPapelera(foto.id, alcanceVisor)) {
      datosCambiados = true;
      onEnviadaPapelera(indice);
    }
    marcando = false;
  }

  async function sacarDePapelera() {
    if (!foto || marcando || !onRestaurada) return;
    marcando = true;
    if (await restaurarFoto(foto.id)) {
      datosCambiados = true;
      onRestaurada(indice);
    }
    marcando = false;
  }

  onDestroy(() => {
    if (datosCambiados) avisarCambio();
  });

  function ir(paso: number) {
    const destino = indice + paso;
    if (destino >= 0 && destino < fotos.length) onCambiar(destino);
  }

  // Panel de detalles: se abre y se cierra con la tecla i y sigue abierto al
  // pasar de foto.
  let panel = $state(false);
  /** Tecla `T`: abre el panel si hace falta y lleva al campo de etiquetas. */
  let pedidoEtiqueta = $state(false);

  function irAEtiquetas() {
    panel = true;
    pedidoEtiqueta = true;
  }

  function abrirEtiquetaDesdeVisor(id: number) {
    onCerrar();
    abrirEtiqueta(id);
  }

  /** «Carpeta de origen» (spec 028): abre Carpetas › Origen en esa carpeta. */
  function abrirOrigenDesdeVisor(origen: CarpetaOrigen) {
    onCerrar();
    abrirCarpeta(posicionDeOrigen(origen));
  }
  // Lugar de la foto (spec 026): pulsarlo abre sus fotos en Explorar.
  let lugarInfo = $state<Lugar | null>(null);

  function abrirLugarDesdeVisor(lugar: Lugar) {
    onCerrar();
    abrirLugar(lugar);
  }
  let info = $state<Detalles | null>(null);
  let camaraInfo = $state<Camara | null>(null);
  let videoInfo = $state<DatosVideo | null>(null);
  // Movimiento de la foto (spec 025): el comando de detalles no lo trae.
  let datosMov = $state<DatosMovimiento | null>(null);
  $effect(() => {
    datosMov = null;
    if (!panel || !foto || !conMovimiento) return;
    let vigente = true;
    datosMovimiento(foto.id)
      .then((d) => {
        if (vigente) datosMov = d;
      })
      .catch(() => {});
    return () => {
      vigente = false;
    };
  });
  let edicionesInfo = $state<Ediciones | null>(null);
  // Copias idénticas (spec 018): comparten las ediciones.
  let copiasInfo = $state(0);
  // Sube al guardar una fecha, para volver a pedir los detalles.
  let recarga = $state(0);
  const captura = $derived(
    info ? fechaCaptura(info.taken_local, info.taken_source, info.taken_offset) : null,
  );
  const automatica = $derived(
    info?.taken_source === "manual"
      ? fechaCaptura(info.taken_auto_local, info.taken_auto_source, info.taken_auto_offset)
      : null,
  );
  $effect(() => {
    if (!panel || !foto) return;
    const id = foto.id;
    void recarga;
    let vigente = true;
    pedirDetalles(id)
      .then((d) => {
        if (vigente) info = d;
      })
      .catch(() => {
        if (vigente) info = null;
      });
    copiasIdenticas(id)
      .then((c) => {
        if (vigente) copiasInfo = c.length;
      })
      .catch(() => {
        if (vigente) copiasInfo = 0;
      });
    pedirEdiciones(id)
      .then((e) => {
        if (vigente) edicionesInfo = e;
      })
      .catch(() => {
        if (vigente) edicionesInfo = null;
      });
    lugarDeFoto(id)
      .then((l) => {
        if (vigente) lugarInfo = l;
      })
      .catch(() => {
        if (vigente) lugarInfo = null;
      });
    videoInfo = null;
    if (foto.media_kind === "video") {
      datosVideo(id)
        .then((v) => {
          if (vigente) videoInfo = v;
        })
        .catch(() => {});
    }
    // El EXIF se lee del original: si el disco no está, solo falta la sección.
    pedirCamara(id)
      .then((c) => {
        if (vigente) camaraInfo = c;
      })
      .catch(() => {
        if (vigente) camaraInfo = null;
      });
    return () => {
      vigente = false;
    };
  });

  // Fecha a mano (spec 011). Solo cambia la base de datos.
  let editando = $state(false);
  let dia = $state("");
  let hora = $state("");
  let guardando = $state(false);
  let errorFecha = $state("");
  let fechaCambiada = false;

  // Al pasar de foto se cierra el formulario sin guardar.
  $effect(() => {
    void foto?.id;
    editando = false;
    errorFecha = "";
  });

  function empezarEdicion() {
    if (!info) return;
    // Sin fecha de captura, `taken_local` trae la de modificación (spec 022).
    ({ dia, hora } = camposFecha(info.taken_local ?? info.modified_at));
    errorFecha = "";
    editando = true;
  }

  async function cambiarFecha(accion: () => Promise<boolean>) {
    guardando = true;
    errorFecha = "";
    try {
      if (!(await accion())) {
        errorFecha = "Esta foto ya no está en la biblioteca.";
        return;
      }
      fechaCambiada = true;
      editando = false;
      recarga++;
    } catch (e) {
      errorFecha = String(e);
    } finally {
      guardando = false;
    }
  }

  function guardarFecha(e: SubmitEvent) {
    e.preventDefault();
    if (!foto) return;
    const valor = fechaManual(dia, hora);
    if (!valor) {
      errorFecha = "Escribe el día y la hora.";
      return;
    }
    const id = foto.id;
    cambiarFecha(() => ponerFecha(id, valor));
  }

  function volverAAutomatica() {
    if (!foto) return;
    const id = foto.id;
    cambiarFecha(() => quitarFechaManual(id));
  }

  // Exportar (spec 008): menú con los dos tamaños, selector de carpeta y un
  // aviso con el resultado.
  let menuExportar = $state(false);
  // Si se ve una versión editada, se exporta esa. Las ediciones guardadas o
  // elegidas en esta sesión del visor mandan sobre lo que trajo la cuadrícula.
  const editadasAhora = new SvelteMap<number, boolean>();
  const conEdicion = $derived(
    foto ? (editadasAhora.get(foto.id) ?? foto.edit_version !== null) : false,
  );
  let exportando = $state(false);
  // `ruta`: archivo recién guardado, para «Mostrar en la carpeta».
  let mensaje = $state<{ texto: string; error: boolean; ruta?: string } | null>(null);
  let menu = $state<HTMLDivElement>();
  let temporizador: ReturnType<typeof setTimeout> | undefined;

  function avisar(texto: string, error: boolean, ruta?: string) {
    clearTimeout(temporizador);
    mensaje = { texto, error, ruta };
    temporizador = setTimeout(() => (mensaje = null), error || ruta ? 8000 : 5000);
  }

  // Copiar, descargar y «Guardar como…» (spec 020), desde el menú, el clic
  // derecho o el teclado.
  let contextual = $state<{ x: number; y: number } | null>(null);

  function cerrarMenus() {
    menuExportar = false;
    contextual = null;
  }

  async function copiar() {
    cerrarMenus();
    if (!foto || enPapelera) return;
    if (esVideo) return avisar("Los vídeos no se pueden copiar", true);
    clearTimeout(temporizador);
    mensaje = { texto: "Copiando…", error: false };
    try {
      if (await copiarImagen(foto.id)) avisar("Imagen copiada", false);
    } catch (e) {
      avisar(mayuscula(String(e)), true);
    }
  }

  async function descargar() {
    cerrarMenus();
    if (!foto || enPapelera || exportando) return;
    exportando = true;
    try {
      const ruta = await descargarFoto(foto.id);
      avisar(`Guardada en Descargas · ${nombreDe(ruta)}`, false, ruta);
    } catch (e) {
      avisar(mayuscula(String(e)), true);
    } finally {
      exportando = false;
    }
  }

  async function guardarComo() {
    cerrarMenus();
    if (!foto || enPapelera || exportando) return;
    const { id, name } = foto;
    const propuesta = await carpetaPropuesta(destino.ultima, carpetaInicial);
    const elegida = await guardarDialogo({
      title: "Guardar como",
      defaultPath: unir(propuesta, name),
    });
    if (typeof elegida !== "string") return;
    destino.ultima = carpetaDe(elegida) || destino.ultima;
    exportando = true;
    try {
      const ruta = await guardarFotoComo(id, elegida);
      avisar(`Guardada en ${ruta}`, false, ruta);
    } catch (e) {
      avisar(mayuscula(String(e)), true);
    } finally {
      exportando = false;
    }
  }

  function abrirContextual(e: MouseEvent) {
    if (!foto || enPapelera || enEditor) return;
    e.preventDefault();
    menuExportar = false;
    // Que no se salga de la ventana.
    contextual = {
      x: Math.min(e.clientX, window.innerWidth - 300),
      y: Math.min(e.clientY, window.innerHeight - 160),
    };
  }

  async function exportarComo(tamano: TamanoExportacion) {
    menuExportar = false;
    if (!foto || exportando) return;
    const id = foto.id;
    const carpeta = await abrirDialogo({
      directory: true,
      multiple: false,
      title: "Elige dónde guardar la foto",
      defaultPath: await carpetaPropuesta(destino.ultima, carpetaInicial),
    });
    if (typeof carpeta !== "string") return;
    destino.ultima = carpeta;
    exportando = true;
    try {
      avisar(`Guardada en ${await exportar(id, carpeta, tamano, conMovimiento && exportarMovimiento.incluir)}`, false);
    } catch (e) {
      const texto = String(e);
      avisar(texto.charAt(0).toUpperCase() + texto.slice(1), true);
    } finally {
      exportando = false;
    }
  }

  function alPulsarFuera(e: PointerEvent) {
    if (menuExportar && menu && !menu.contains(e.target as Node)) menuExportar = false;
    if (contextual && !(e.target as HTMLElement | null)?.closest?.(".contextual")) {
      contextual = null;
    }
  }

  onDestroy(() => clearTimeout(temporizador));

  // Modo edición (spec 009). Parte de la versión que se ve.
  let enEditor = $state<{
    id: number;
    nombre: string;
    ancho: number;
    alto: number;
    base: Geometria;
  } | null>(null);
  let abriendoEditor = $state(false);

  async function abrirEditor() {
    if (!foto || esVideo || abriendoEditor || enEditor || completa?.estado === "error") return;
    const { id, name } = foto;
    abriendoEditor = true;
    try {
      const [d, ed] = await Promise.all([pedirDetalles(id), pedirEdiciones(id)]);
      if (!d) return avisar("Esta foto ya no está en la biblioteca.", true);
      if (!d.width || !d.height) return avisar("No se conoce el tamaño de esta foto.", true);
      if (ed.damaged) return avisar(`No se puede editar: ${ed.damaged}`, true);
      if (!ed.writable) {
        return avisar("Esta foto se editó con una versión más nueva de MNEMOS.", true);
      }
      const actual = ed.versions.find((v) => v.id === ed.current);
      const base: Geometria = actual
        ? {
            rotate: actual.rotate as Geometria["rotate"],
            flip_horizontal: actual.flip_horizontal,
            crop: actual.crop,
          }
        : { rotate: 0, flip_horizontal: false, crop: null };
      menuExportar = false;
      enEditor = { id, nombre: name, ancho: d.width, alto: d.height, base };
    } catch (e) {
      avisar(String(e), true);
    } finally {
      abriendoEditor = false;
    }
  }

  async function alSalirDelEditor(
    guardado: { como: "original" } | { como: "copia"; id: number } | null,
  ) {
    const id = enEditor?.id;
    enEditor = null;
    visor?.focus();
    if (!guardado || id === undefined) return;
    datosCambiados = true;
    if (guardado.como === "original") {
      editadasAhora.set(id, true);
      recargarFoto(id);
      avisar("Edición guardada. El archivo original no se ha tocado.", false);
    } else {
      const copia = await pedirDetalles(guardado.id).catch(() => null);
      avisar(copia ? `Copia guardada en ${copia.rel_path}` : "Copia guardada", false);
    }
  }

  /** Tras cambiar lo que se ve de la foto: la vuelve a pedir con otra URL. */
  function recargarFoto(id: number) {
    cache.olvidar(id);
    anotarRecarga(id);
    cambios++;
    recarga++;
    datosCambiados = true;
  }

  // Sección Ediciones (spec 009): elegir qué versión se ve, o el original.
  // No se borra ninguna versión.
  let eligiendo = $state(false);
  const versionActual = $derived(
    edicionesInfo?.versions.find((v) => v.id === edicionesInfo?.current) ?? null,
  );

  async function elegir(version: number | null) {
    if (!foto || eligiendo || edicionesInfo?.current === version) return;
    const id = foto.id;
    eligiendo = true;
    try {
      await elegirVersion(id, version);
      editadasAhora.set(id, version !== null);
      recargarFoto(id);
      avisar(version === null ? "Se ve el original" : `Se ve la versión ${version}`, false);
    } catch (e) {
      const texto = String(e);
      avisar(texto.charAt(0).toUpperCase() + texto.slice(1), true);
    } finally {
      eligiendo = false;
    }
  }

  // Pase de diapositivas (spec 028): empieza en la foto abierta y sigue por la
  // vista o la búsqueda de origen. Al salir, el visor queda en la última que
  // se vio. Mientras el visor está abierto, F5 es suyo y no de la cabecera.
  onMount(() => {
    pase.visores++;
    return () => {
      pase.visores--;
    };
  });

  // ¿Hay fotos para el pase? Sin ninguna (solo vídeos), el botón se apaga.
  let hayFotosPase = $state<boolean | null>(null);
  $effect(() => {
    const origen = origenPase;
    if (!origen) return;
    let vigente = true;
    pedirLista(origen)
      .then((lista) => {
        if (vigente) hayFotosPase = lista.length > 0;
      })
      .catch(() => {});
    return () => {
      vigente = false;
    };
  });

  let empezandoPase = false;
  async function empezarElPase() {
    if (!origenPase || enPapelera || enEditor || empezandoPase || pase.abierto) return;
    empezandoPase = true;
    try {
      const lista = await pedirLista(origenPase);
      hayFotosPase = lista.length > 0;
      if (lista.length === 0) return avisar(SIN_FOTOS, false);
      const desde = indiceDeInicio(
        lista,
        fotos.map((f) => f.id),
        indice,
      );
      abrirPase(lista, desde, volverDelPase);
    } catch (e) {
      avisar(mayuscula(String(e)), true);
    } finally {
      empezandoPase = false;
    }
  }

  // La última foto del pase puede no estar aún entre las cargadas: se piden
  // más páginas hasta encontrarla o hasta que no queden.
  let fotoDelPase = $state<number | null>(null);
  function volverDelPase(ultima: number | null) {
    fotoDelPase = ultima;
    visor?.focus();
  }
  $effect(() => {
    const id = fotoDelPase;
    if (id === null) return;
    const i = fotos.findIndex((f) => f.id === id);
    if (i >= 0) {
      fotoDelPase = null;
      if (i !== indice) onCambiar(i);
    } else if (quedan) {
      onPedirMas();
    } else {
      fotoDelPase = null;
    }
  });

  function alPulsar(e: KeyboardEvent) {
    // El editor tiene sus propias teclas.
    if (enEditor) return;
    if (esTeclaPase(e) && origenPase) {
      e.preventDefault();
      void empezarElPase();
      return;
    }
    if (!enPapelera && esTeclaCopiar(e)) {
      if (copiaTexto(e.target, String(window.getSelection() ?? ""))) return;
      e.preventDefault();
      void copiar();
      return;
    }
    if (!enPapelera && esTeclaGuardarComo(e)) {
      e.preventDefault();
      void guardarComo();
      return;
    }
    // En el visor no hay texto que seleccionar con Ctrl + A, salvo en un campo.
    if ((e.ctrlKey || e.metaKey) && (e.key === "a" || e.key === "A" || e.code === "KeyA")) {
      const destino = e.target as HTMLElement | null;
      if (!destino?.closest("input, textarea, [contenteditable]")) e.preventDefault();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // Mientras se escribe la fecha, las teclas son del formulario.
    if (editando && e.target instanceof HTMLElement && e.target.closest(".editar-fecha")) {
      if (e.key === "Escape") {
        editando = false;
        e.preventDefault();
      }
      return;
    }
    // Mientras se escribe una etiqueta, las teclas son del campo.
    if (e.target instanceof HTMLElement && e.target.closest(".etiquetas-foto input")) return;
    if (e.key === "Escape" && (menuExportar || contextual)) cerrarMenus();
    else if (e.key === "Escape") onCerrar();
    else if (!enPapelera && esTeclaDescargar(e)) void descargar();
    else if (e.key === "i" || e.key === "I") panel = !panel;
    else if (enPapelera && esTeclaPapelera(e)) {
      if (foto && !borrado.enCurso) onEliminar?.(foto.id);
    } else if (enPapelera && !["ArrowRight", "ArrowLeft"].includes(e.key)) return;
    else if (pila && !esVideo && miembros.length > 1 && e.shiftKey && (e.key === "ArrowRight" || e.key === "ArrowLeft"))
      recorrerPila(e.key === "ArrowRight" ? 1 : -1);
    else if (pila && (e.key === "s" || e.key === "S") && !e.shiftKey) alternarTiraPila();
    else if (esVideo && reproductor && accionVideo(e)) aplicarAccion(reproductor, accionVideo(e));
    else if (e.key === " " && conMovimiento) {
      e.preventDefault();
      reproducirMovimiento();
    }
    else if ((e.key === "e" || e.key === "E") && !e.shiftKey && !esVideo) abrirEditor();
    else if ((e.key === "t" || e.key === "T") && !e.shiftKey && foto) irAEtiquetas();
    else if ((e.key === "f" || e.key === "F") && !e.shiftKey) alternarFavorita();
    else if ((e.key === "a" || e.key === "A") && e.shiftKey) alternarArchivada();
    else if (esTeclaPapelera(e) && onEnviadaPapelera) aPapelera();
    else if (e.key === "ArrowRight") ir(1);
    else if (e.key === "ArrowLeft") ir(-1);
    else return;
    e.preventDefault();
  }

  // Tira de miniaturas: unas pocas a cada lado de la actual.
  const TIRA = 15;
  const tira = $derived(
    fotos
      .slice(Math.max(0, indice - TIRA), indice + TIRA + 1)
      .map((f, n) => ({ foto: f, indice: Math.max(0, indice - TIRA) + n })),
  );

  let actualEnTira = $state<HTMLButtonElement>();
  $effect(() => {
    actualEnTira?.scrollIntoView({ inline: "center", block: "nearest" });
  });

  let visor = $state<HTMLDivElement>();
  $effect(() => visor?.focus());
</script>

{#if contextual}
  <div
    class="menu contextual"
    role="menu"
    aria-label="Acciones de la foto"
    style="left: {contextual.x}px; top: {contextual.y}px"
  >
    <button type="button" role="menuitem" disabled={esVideo} onclick={copiar}>
      <b>Copiar imagen <kbd>Ctrl + C</kbd></b>
    </button>
    <button type="button" role="menuitem" onclick={descargar}>
      <b>Descargar <kbd>Mayús + D</kbd></b>
    </button>
    <button type="button" role="menuitem" onclick={guardarComo}>
      <b>Guardar como… <kbd>Ctrl + Mayús + S</kbd></b>
    </button>
  </div>
{/if}

<svelte:window onkeydown={alPulsar} onpointerdown={alPulsarFuera} />

<div
  class="visor"
  class:con-panel={panel}
  role="dialog"
  aria-modal="true"
  aria-label={foto?.name ?? "Visor"}
  tabindex="-1"
  bind:this={visor}
>
  <header>
    <button type="button" class="boton" aria-label="Cerrar" title="Cerrar (Esc)" onclick={onCerrar}>
      <Icono nombre="cerrar" />
    </button>
    <span class="nombre">{foto?.name}</span>
    {#if enPapelera && foto}
      <span class="caduca">{seEliminaraEl(foto.date)}</span>
    {/if}
    {#if enPapelera}
      <button
        type="button"
        class="boton texto"
        title="Restaurar"
        disabled={marcando}
        onclick={sacarDePapelera}
      >
        <Icono nombre="restaurar" />
        <span>Restaurar</span>
      </button>
      <button
        type="button"
        class="boton texto peligro"
        title="Eliminar para siempre (Supr)"
        disabled={borrado.enCurso}
        onclick={() => foto && onEliminar?.(foto.id)}
      >
        <Icono nombre="papelera" />
        <span>Eliminar para siempre</span>
      </button>
    {:else}
    {#if conMovimiento}
      <button
        type="button"
        class="boton movimiento"
        class:activo={estadoMovimiento === "reproduciendo"}
        class:apagado={estadoMovimiento === "no_reproducible"}
        aria-label="Movimiento"
        aria-pressed={estadoMovimiento === "reproduciendo"}
        title={estadoMovimiento === "no_reproducible"
          ? "No se puede reproducir"
          : "Movimiento (Espacio, o mantén pulsada la foto)"}
        onclick={reproducirMovimiento}
      >
        <Icono nombre="movimiento" />
      </button>
    {/if}
    {#if !esVideo}
    <button
      type="button"
      class="boton editar"
      aria-label="Editar"
      title="Editar (E)"
      disabled={abriendoEditor || completa?.estado === "error"}
      onclick={abrirEditor}
    >
      <Icono nombre="editar" />
    </button>
    {/if}
    <div class="exportar" bind:this={menu}>
      <button
        type="button"
        class="boton"
        class:activo={menuExportar}
        aria-label="Copiar, descargar o exportar"
        aria-haspopup="menu"
        aria-expanded={menuExportar}
        title="Copiar, descargar o exportar"
        disabled={exportando}
        onclick={() => (menuExportar = !menuExportar)}
      >
        <Icono nombre="exportar" />
      </button>
      {#if menuExportar}
        <div class="menu" role="menu" aria-label="Copiar, descargar o exportar">
          <button type="button" role="menuitem" disabled={esVideo} onclick={copiar}>
            <b>Copiar imagen <kbd>Ctrl + C</kbd></b>
            <span>{esVideo ? "Los vídeos no se pueden copiar" : "Para pegarla en otra aplicación"}</span>
          </button>
          <button type="button" role="menuitem" onclick={descargar}>
            <b>Descargar <kbd>Mayús + D</kbd></b>
            <span>{conEdicion ? "A Descargas, con las ediciones" : "A Descargas, el archivo tal cual"}</span>
          </button>
          <button type="button" role="menuitem" onclick={guardarComo}>
            <b>Guardar como… <kbd>Ctrl + Mayús + S</kbd></b>
            <span>Eliges carpeta y nombre</span>
          </button>
          <hr />
          <p class="titulo-menu">Exportar a una carpeta</p>
          <button type="button" role="menuitem" onclick={() => exportarComo("original")}>
            Tamaño original
            <span>
              {conEdicion ? "Con las ediciones y sus datos" : "El archivo tal cual, con sus datos"}
            </span>
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={esVideo}
            onclick={() => exportarComo("reducida")}
          >
            Tamaño reducido (2048 px)
            <span>
              {esVideo
                ? "Solo tamaño original"
                : conEdicion
                  ? "Con las ediciones, sin ubicación"
                  : "JPEG para compartir, sin ubicación"}
            </span>
          </button>
          {#if conMovimiento}
            <!-- Spec 025: marcada por defecto y recordada mientras la app está abierta. -->
            <label class="casilla-menu">
              <input type="checkbox" bind:checked={exportarMovimiento.incluir} />
              <span>
                <b>Incluir el movimiento</b>
                <span>
                  {foto?.live?.kind === "emparejada"
                    ? "El vídeo de la Live Photo, junto a la foto"
                    : "El clip como un vídeo aparte, junto a la foto"}
                </span>
              </span>
            </label>
          {/if}
        </div>
      {/if}
    </div>
    <button
      type="button"
      class="boton"
      class:favorita={esFavorita}
      aria-label={esFavorita ? "Quitar de Favoritos" : "Añadir a Favoritos"}
      aria-pressed={esFavorita}
      title={esFavorita ? "Quitar de Favoritos (F)" : "Añadir a Favoritos (F)"}
      disabled={marcando}
      onclick={alternarFavorita}
    >
      <Icono nombre="estrella" relleno={esFavorita} />
    </button>
    <button
      type="button"
      class="boton"
      aria-label={esArchivada ? "Desarchivar" : "Archivar"}
      title={esArchivada ? "Desarchivar (Mayús + A)" : "Archivar (Mayús + A)"}
      disabled={marcando}
      onclick={alternarArchivada}
    >
      <Icono nombre={esArchivada ? "desarchivar" : "archivo"} />
    </button>
    {#if onEnviadaPapelera}
      <button
        type="button"
        class="boton"
        aria-label="Enviar a la papelera"
        title="Enviar a la papelera (Supr)"
        disabled={marcando}
        onclick={aPapelera}
      >
        <Icono nombre="papelera" />
      </button>
    {/if}
    {#if origenPase}
      <button
        type="button"
        class="boton"
        aria-label="Diapositivas"
        aria-keyshortcuts="F5"
        title={hayFotosPase === false ? SIN_FOTOS : "Diapositivas (F5)"}
        disabled={hayFotosPase === false}
        onclick={empezarElPase}
      >
        <Icono nombre="diapositivas" />
      </button>
    {/if}
    {/if}
    {#if puedePortada}
      <button
        type="button"
        class="boton texto"
        title="Usar esta foto como portada de la pila"
        disabled={marcando}
        onclick={ponerDePortada}
      >
        <Icono nombre="portada" />
        <span>Usar como portada</span>
      </button>
    {/if}
    {#if pila}
      <button
        type="button"
        class="boton texto"
        title="Abrir la pila"
        onclick={abrirLaPila}
      >
        <Icono nombre="pila" />
        <span>Abrir pila</span>
      </button>
    {/if}
    <button
      type="button"
      class="boton info"
      class:activo={panel}
      aria-label="Detalles"
      aria-pressed={panel}
      title="Detalles (i)"
      onclick={() => (panel = !panel)}
    >
      <Icono nombre="info" />
    </button>
  </header>

  <div class="escenario" role="presentation" oncontextmenu={abrirContextual}>
    {#if foto}
      {#key foto.id}
        {#if esVideo && !noReproducible && preparando === null && !comprobandoCopia}
          <!-- Controles nativos del motor web; se para solo al cambiar de
               elemento porque el `{#key}` lo vuelve a crear. Tras usarlos, el
               foco vuelve al visor para que las teclas (Esc) sigan siendo
               suyas. En WebView2 la barra y los botones no avisan del clic y se
               quedan las teclas: ahí solo llega el foco (`onfocus`). Con el
               teclado (`:focus-visible`) el foco se queda en el vídeo. -->
          {#key reaperturas}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              class="video"
              bind:this={reproductor}
              src={usarCopia ? visionadoUrl(foto.id) : videoUrl(foto.id)}
              poster={miniaturaUrl(foto.id)}
              controls
              autoplay
              playsinline
              preload="auto"
              onpointerup={() => visor?.focus({ preventScroll: true })}
              onfocus={(e) => {
                if (!e.currentTarget.matches(":focus-visible")) {
                  setTimeout(() => visor?.focus({ preventScroll: true }));
                }
              }}
              onloadstart={(e) => alCargarVideo(e.currentTarget)}
              onvolumechange={(e) => alCambiarVolumen(e.currentTarget)}
              onplay={() => trasFin.alReproducir()}
              onpause={(e) => {
                trasFin.alPausar(e.currentTarget);
                vigilante?.alPausar();
              }}
              onended={() => trasFin.alTerminar()}
              onseeked={(e) => trasFin.alSaltar(e.currentTarget)}
              onloadedmetadata={(e) => alTenerDatosVideo(e.currentTarget)}
              onerror={alFallarVideo}
            ></video>
          {/key}
        {:else if esVideo && comprobandoCopia}
          <img class="miniatura" src={miniaturaUrl(foto.id)} alt="" draggable="false" />
        {:else if esVideo && preparando !== null}
          <img class="miniatura apagada" src={miniaturaUrl(foto.id)} alt="" draggable="false" />
          <div class="no-reproducible" role="status">
            <p>Preparando el vídeo para este equipo… {porcentaje(preparando)} %</p>
            <progress class="barra-visionado" max="100" value={porcentaje(preparando)} aria-label="Preparación del vídeo"
            ></progress>
            <div class="acciones-visionado">
              <button type="button" class="texto" onclick={cancelarPreparacion}>Cancelar</button>
              <button type="button" class="texto" disabled={abriendoFuera} onclick={abrirFuera}>
                Abrir con otra aplicación
              </button>
            </div>
          </div>
        {:else if esVideo}
          <img class="miniatura apagada" src={miniaturaUrl(foto.id)} alt="" draggable="false" />
          <div class="no-reproducible" role="status">
            <p>Este vídeo no se puede reproducir en este equipo</p>
            {#if errorVideo}<p class="detalle-error">{errorVideo}</p>{/if}
            <button type="button" class="texto" disabled={abriendoFuera} onclick={abrirFuera}>
              Abrir con otra aplicación
            </button>
          </div>
        {:else}
        <!-- La miniatura ampliada se ve al instante; la completa la tapa al cargar. -->
        <img
          class="miniatura"
          class:apagada={estadoMovimiento === "no_reproducible"}
          onpointerdown={alApretarFoto}
          onpointerup={alSoltarFoto}
          onpointerleave={alSoltarFoto}
          src={urlMiniatura(foto.id)}
          class:rota={miniaturasRotas.has(urlMiniatura(foto.id))}
          onerror={(e) => miniaturasRotas.add(e.currentTarget.getAttribute("src") ?? "")}
          alt=""
          draggable="false"
        />
        {#if completa?.estado === "lista"}
          <img
            class="completa"
            class:apagada={estadoMovimiento === "no_reproducible"}
            src={completa.src}
            alt={foto.name}
            draggable="false"
            onload={() => alVerseNitida(foto.id)}
            onpointerdown={alApretarFoto}
            onpointerup={alSoltarFoto}
            onpointerleave={alSoltarFoto}
          />
        {/if}
        {#if estadoMovimiento === "reproduciendo"}
          <!-- El clip, sin sonido, en el sitio de la foto. Al acabar se vuelve
               a la foto (no al último fotograma). -->
          <video
            class="video clip"
            src={srcMovimiento}
            poster={completa?.estado === "lista" ? completa.src : urlMiniatura(foto.id)}
            muted
            autoplay
            playsinline
            preload="auto"
            ontimeupdate={(e) => alAvanzarMovimiento(e.currentTarget)}
            onended={() => (estadoMovimiento = "quieto")}
            onerror={() => (estadoMovimiento = "no_reproducible")}
            onpointerup={alSoltarFoto}
          ></video>
          <span class="chip-movimiento"><Icono nombre="movimiento" tamano={14} grosor={2} />Movimiento</span>
          <div class="avance-movimiento" style:--avance={avanceMovimiento}></div>
        {:else if estadoMovimiento === "no_reproducible"}
          <div class="no-reproducible" role="status">
            <p>No se puede reproducir el movimiento</p>
            <p class="detalle-error">El motor web de este equipo no abre este clip.</p>
            <div class="acciones-no-reproducible">
              <button type="button" class="texto" onclick={() => (estadoMovimiento = "quieto")}>
                Volver a la foto
              </button>
              <button type="button" class="texto" disabled={abriendoMovimiento} onclick={abrirMovimiento}>
                Abrir con otra aplicación
              </button>
            </div>
          </div>
        {/if}
        {/if}
      {/key}
      {#if completa?.estado === "error" && !esVideo}
        <p class="aviso" role="status">{completa.aviso}</p>
      {/if}
    {/if}
    {#if exportando}
      <p class="aviso mensaje" role="status">Guardando…</p>
    {:else if mensaje}
      <p class="aviso mensaje" class:error={mensaje.error} role={mensaje.error ? "alert" : "status"}>
        {mensaje.texto}
        {#if mensaje.ruta}
          {@const ruta = mensaje.ruta}
          <button
            type="button"
            class="enlace"
            onclick={() => mostrarEnCarpeta(ruta).catch((e) => avisar(String(e), true))}
          >
            Mostrar en la carpeta
          </button>
        {/if}
      </p>
    {/if}

    {#if pila && miembros.length > 0}
      {#if tiraPila.visible}
        <TiraPila
          tipo={pila.kind}
          {miembros}
          actual={foto?.id}
          portada={tarjeta.id}
          onElegir={(m) => (elegida = m.id)}
          onOcultar={alternarTiraPila}
        />
      {:else}
        <button type="button" class="mostrar-pila" title="Mostrar la tira de la pila (S)" onclick={alternarTiraPila}>
          <Icono nombre="pila" tamano={16} grosor={2} />
          Mostrar la pila
        </button>
      {/if}
    {/if}

    {#if indice > 0}
      <button type="button" class="boton flecha izquierda" aria-label="Anterior" onclick={() => ir(-1)}>
        <Icono nombre="anterior" tamano={28} />
      </button>
    {/if}
    {#if indice < fotos.length - 1}
      <button type="button" class="boton flecha derecha" aria-label="Siguiente" onclick={() => ir(1)}>
        <Icono nombre="siguiente" tamano={28} />
      </button>
    {/if}
  </div>

  <nav class="tira" aria-label="Fotos cercanas">
    {#each tira as { foto: f, indice: i } (f.id)}
      {#if i === indice}
        <button type="button" class="pequena actual" aria-current="true" bind:this={actualEnTira}>
          <img
            src={urlMiniatura(f.id)}
            class:rota={miniaturasRotas.has(urlMiniatura(f.id))}
            onerror={(e) => miniaturasRotas.add(e.currentTarget.getAttribute("src") ?? "")}
            alt={f.name}
            draggable="false"
          />
        </button>
      {:else}
        <button type="button" class="pequena" onclick={() => onCambiar(i)}>
          <img
            src={urlMiniatura(f.id)}
            class:rota={miniaturasRotas.has(urlMiniatura(f.id))}
            onerror={(e) => miniaturasRotas.add(e.currentTarget.getAttribute("src") ?? "")}
            alt={f.name}
            draggable="false"
          />
        </button>
      {/if}
    {/each}
  </nav>

  {#if panel}
    <aside class="panel" aria-label="Detalles">
      <h2>Detalles</h2>
      {#if info}
        <dl>
          {#if pila}
            <dt>Pila</dt>
            <dd>
              En una pila de {pila.photos.toLocaleString("es")} ({nombreTipo(pila.kind)}).
              <div class="acciones-fecha">
                <button type="button" class="texto" onclick={abrirLaPila}>Abrir pila</button>
              </div>
            </dd>
          {/if}
          <dt>Ruta</dt>
          <dd class="mono">{info.rel_path}</dd>
          {#if info.source_folder}
            {@const origen = info.source_folder}
            <dt>Carpeta de origen</dt>
            <dd>
              <button
                type="button"
                class="carpeta-origen"
                title="Abrir en Carpetas › Origen"
                onclick={() => abrirOrigenDesdeVisor(origen)}
              >
                <Icono nombre="carpetas" tamano={16} />
                <span>{rutaOrigen(origen)}</span>
              </button>
              <span class="origen">{importadaEl(origen)}</span>
            </dd>
          {/if}
          <dt>Dimensiones</dt>
          {#if versionActual}
            <dd>
              {dimensiones(versionActual.width, versionActual.height)}
              <span class="origen">Original: {dimensiones(info.width, info.height)}</span>
            </dd>
          {:else}
            <dd>{dimensiones(info.width, info.height)}</dd>
          {/if}
          <dt>Tamaño</dt>
          <dd>{tamano(info.size_bytes)}</dd>
          <dt>Fecha</dt>
          <dd>
            {#if editando}
              <form class="editar-fecha" onsubmit={guardarFecha}>
                <label>
                  <span>Día</span>
                  <input type="date" min="1900-01-01" max="2200-12-31" bind:value={dia} required />
                </label>
                <label>
                  <span>Hora</span>
                  <input type="time" step="1" bind:value={hora} required />
                </label>
                <div class="acciones-fecha">
                  <button type="submit" class="texto principal" disabled={guardando}>Guardar</button>
                  <button type="button" class="texto" onclick={() => (editando = false)}>
                    Cancelar
                  </button>
                </div>
              </form>
            {:else}
              {captura?.texto}
              {#if captura?.origen}<span class="origen">{captura?.origen}</span>{/if}
              <div class="acciones-fecha">
                <button type="button" class="texto" onclick={empezarEdicion}>Cambiar fecha</button>
                {#if info.taken_source === "manual"}
                  <button
                    type="button"
                    class="texto"
                    disabled={guardando}
                    title={automatica
                      ? `${automatica.texto}${automatica.origen ? ` · ${automatica.origen}` : ""}`
                      : undefined}
                    onclick={volverAAutomatica}
                  >
                    Volver a la fecha automática
                  </button>
                {/if}
              </div>
            {/if}
            {#if errorFecha}<span class="error-fecha" role="alert">{errorFecha}</span>{/if}
          </dd>
          {#if lugarInfo}
            {@const lugar = lugarInfo}
            <dt>Lugar</dt>
            <dd>
              <button type="button" class="texto lugar" onclick={() => abrirLugarDesdeVisor(lugar)}>
                {lugarCompleto(lugar)}
              </button>
            </dd>
          {/if}
          <dt>Modificada</dt>
          <dd>{fecha(info.modified_at)}</dd>
          <dt>Formato</dt>
          <dd>{info.format || "Desconocido"}</dd>
          {#if datosMov && conMovimiento}
            <dt>Movimiento</dt>
            <dd class="linea-movimiento">
              <Icono nombre="movimiento" tamano={16} />
              <span>{lineaMovimiento(datosMov)}</span>
              <div class="menu-movimiento">
                <button
                  type="button"
                  class="boton pequeno"
                  class:activo={menuMovimiento}
                  aria-label="Más opciones del movimiento"
                  aria-haspopup="menu"
                  aria-expanded={menuMovimiento}
                  onclick={() => (menuMovimiento = !menuMovimiento)}
                >
                  <Icono nombre="puntos" tamano={18} grosor={2.4} />
                </button>
                {#if menuMovimiento}
                  <div class="menu" role="menu" aria-label="Movimiento">
                    <button type="button" role="menuitem" onclick={separar}>
                      Separar
                      <span>
                        {datosMov.tipo === "emparejada"
                          ? "El vídeo vuelve a la cuadrícula como un vídeo suelto"
                          : "La foto deja de enseñarse con movimiento; el archivo no cambia"}
                      </span>
                    </button>
                  </div>
                {/if}
              </div>
            </dd>
          {/if}
          {#if esVideo}
            {@const ms = videoInfo?.duration_ms ?? info.duration_ms}
            {#if usarCopia}
              <dt>Reproducción</dt>
              <dd>Copia de visionado (hasta 1080p)</dd>
            {/if}
            {#if ms}<dt>Duración</dt><dd>{duracion(ms)}</dd>{/if}
            {#if videoInfo?.fps}
              <dt>Fotogramas</dt>
              <dd>{videoInfo.fps.toLocaleString("es", { maximumFractionDigits: 2 })} por segundo</dd>
            {/if}
            {#if videoInfo?.video_codec || videoInfo?.audio_codec}
              <dt>Códecs</dt>
              <dd>{[videoInfo.video_codec, videoInfo.audio_codec].filter(Boolean).join(" · ")}</dd>
            {/if}
          {/if}
        </dl>
        {#if foto && !enPapelera}
          <EtiquetasFoto
            foto={foto.id}
            pedido={pedidoEtiqueta}
            onAtendido={() => (pedidoEtiqueta = false)}
            onAbrir={abrirEtiquetaDesdeVisor}
          />
        {/if}
        {#if edicionesInfo && (edicionesInfo.versions.length > 0 || edicionesInfo.damaged)}
          {@const ed = edicionesInfo}
          {@const compartida = lineaCompartida(copiasInfo)}
          <h3>Ediciones</h3>
          {#if compartida}
            <p class="nota compartida"><Icono nombre="duplicados" tamano={13} />{compartida}</p>
          {/if}
          {#if ed.damaged}
            <p class="nota">La receta de esta foto no se puede leer: se ve sin editar. ({ed.damaged})</p>
          {:else}
            <ul class="versiones" aria-label="Versiones">
              {#each [...ed.versions].reverse() as v (v.id)}
                <li>
                  <button
                    type="button"
                    class:actual={ed.current === v.id}
                    aria-pressed={ed.current === v.id}
                    disabled={eligiendo}
                    onclick={() => elegir(v.id)}
                  >
                    <span class="punto">
                      {#if ed.current === v.id}<Icono nombre="marca" tamano={10} grosor={3.5} />{/if}
                    </span>
                    <span>
                      Versión {v.id}
                      <small>{cuandoVersion(v.created_at)} · {cambiosVersion(v)}</small>
                    </span>
                  </button>
                </li>
              {/each}
              <li>
                <button
                  type="button"
                  class:actual={ed.current === null}
                  aria-pressed={ed.current === null}
                  disabled={eligiendo}
                  onclick={() => elegir(null)}
                >
                  <span class="punto">
                    {#if ed.current === null}<Icono nombre="marca" tamano={10} grosor={3.5} />{/if}
                  </span>
                  <span>Original<small>tal como está en el disco</small></span>
                </button>
              </li>
            </ul>
            {#if ed.current !== null}
              <button type="button" class="texto volver" disabled={eligiendo} onclick={() => elegir(null)}>
                Volver al original
              </button>
            {/if}
            <p class="nota">Cambiar de versión no borra ninguna.</p>
          {/if}
        {/if}
        {#if camaraInfo}
          {@const c = camaraInfo}
          {@const distancia = focal(c.focal_mm, c.focal_35mm)}
          <h3>Cámara</h3>
          <dl>
            {#if c.camera}<dt>Cámara</dt><dd>{c.camera}</dd>{/if}
            {#if c.lens}<dt>Objetivo</dt><dd>{c.lens}</dd>{/if}
            {#if c.exposure_s !== null || c.f_number !== null || c.iso !== null}
              <dt>Exposición</dt>
              <dd>
                {[
                  c.exposure_s !== null ? exposicion(c.exposure_s) : null,
                  c.f_number !== null ? apertura(c.f_number) : null,
                  c.iso !== null ? `ISO ${c.iso}` : null,
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </dd>
            {/if}
            {#if distancia}<dt>Distancia focal</dt><dd>{distancia}</dd>{/if}
            {#if c.flash !== null}<dt>Flash</dt><dd>{c.flash ? "Saltó" : "No saltó"}</dd>{/if}
            {#if c.gps}<dt>Ubicación</dt><dd class="mono">{coordenadas(c.gps)}</dd>{/if}
          </dl>
        {/if}
        <p class="nota">El original no se modifica nunca.</p>
      {/if}
    </aside>
  {/if}
</div>

{#if enEditor}
  <Editor {...enEditor} onCerrar={alSalirDelEditor} />
{/if}

<style>
  .visor {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: grid;
    grid-template-rows: auto 1fr auto;
    grid-template-columns: minmax(0, 1fr);
    background: var(--visor-fondo);
    color: var(--visor-texto);
    color-scheme: dark;
    outline: none;
  }

  /* El anillo de foco global usa --acento, que en tema claro es el azul de la
     galería: sobre el fondo del visor, el acento del tema oscuro. */
  .visor :global(:focus-visible) {
    outline-color: var(--visor-acento);
  }

  .visor.con-panel {
    grid-template-columns: minmax(0, 1fr) 320px;
  }

  .panel {
    grid-column: 2;
    grid-row: 1 / -1;
    padding: 20px;
    border-left: 1px solid var(--visor-superficie);
    background: var(--visor-fondo);
    overflow-y: auto;
  }

  .panel h2 {
    margin: 4px 0 20px;
    font-size: 1rem;
    font-weight: 600;
  }

  dl {
    display: grid;
    gap: 4px;
    margin: 0;
  }

  dt {
    margin-top: 12px;
    color: var(--visor-texto-suave);
    font-size: 0.8rem;
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .panel h3 {
    margin: 28px 0 4px;
    font-size: 0.9rem;
    font-weight: 600;
  }

  .acciones-fecha {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-top: 6px;
  }

  .texto {
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--visor-texto);
    font: inherit;
    font-size: 0.85rem;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }

  .texto.lugar {
    padding: 0;
    font-size: inherit;
    text-align: left;
  }

  .texto.principal {
    padding: 4px 12px;
    border-radius: var(--radio);
    background: var(--visor-superficie);
    text-decoration: none;
  }

  .texto:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .editar-fecha {
    display: grid;
    gap: 8px;
    margin-top: 4px;
  }

  .editar-fecha label {
    display: grid;
    gap: 2px;
    font-size: 0.8rem;
    color: var(--visor-texto-suave);
  }

  .editar-fecha input {
    padding: 6px 8px;
    border: 1px solid var(--visor-texto-suave);
    border-radius: var(--radio);
    background: transparent;
    color: var(--visor-texto);
    font: inherit;
    color-scheme: dark;
  }

  .error-fecha {
    display: block;
    margin-top: 6px;
    color: var(--visor-error);
    font-size: 0.8rem;
  }

  .mono {
    font-family: var(--fuente-mono);
    font-size: 0.85rem;
  }

  .carpeta-origen {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--visor-texto);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .carpeta-origen span {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .carpeta-origen:hover span {
    text-decoration-thickness: 2px;
  }

  .origen {
    display: block;
    color: var(--visor-texto-suave);
    font-size: 0.8rem;
  }

  /* Sección Ediciones (spec 009). */
  .compartida {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: -2px;
  }

  .versiones {
    display: grid;
    gap: 2px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }

  .versiones button {
    display: grid;
    grid-template-columns: 20px 1fr;
    gap: 8px;
    align-items: start;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radio);
    background: transparent;
    color: var(--visor-texto);
    font: inherit;
    font-size: 0.88rem;
    text-align: left;
    cursor: pointer;
  }

  .versiones button:hover:not(:disabled),
  .versiones button.actual {
    background: var(--visor-superficie);
  }

  .versiones button:disabled {
    cursor: default;
  }

  .versiones small {
    display: block;
    color: var(--visor-texto-suave);
    font-size: 0.78rem;
  }

  .punto {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-top: 2px;
    border: 1.5px solid var(--visor-texto-suave);
    border-radius: 50%;
  }

  .actual .punto {
    border-color: var(--visor-acento);
    background: var(--visor-acento);
    color: var(--visor-acento-texto);
  }

  .volver {
    margin-top: 10px;
  }

  .nota {
    margin-top: 24px;
    color: var(--visor-texto-suave);
    font-size: 0.8rem;
  }

  .exportar {
    position: relative;
  }

  /* Las acciones van a la derecha, empezando por Editar. */
  .editar {
    margin-left: auto;
  }

  /* Fotos con movimiento (spec 025). El botón abre el grupo de la derecha. */
  .boton.movimiento {
    margin-left: auto;
  }

  .boton.movimiento + .editar {
    margin-left: 0;
  }

  .boton.movimiento.activo {
    background: var(--visor-texto);
    color: var(--visor-fondo);
  }

  .boton.movimiento.apagado {
    color: var(--visor-texto-suave);
  }

  .escenario .clip {
    pointer-events: none;
  }

  .chip-movimiento {
    position: absolute;
    top: 28px;
    left: 50%;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px 4px 9px;
    border-radius: 999px;
    background: var(--visor-velo);
    color: var(--visor-texto-sobre-foto);
    font-size: 0.8rem;
    font-weight: 600;
    transform: translateX(-50%);
    pointer-events: none;
  }

  /* Línea fina de avance del clip, bajo la foto. */
  .avance-movimiento {
    position: absolute;
    right: 72px;
    bottom: 8px;
    left: 72px;
    height: 3px;
    border-radius: 999px;
    background: var(--visor-pista);
    overflow: hidden;
  }

  .avance-movimiento::after {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--visor-texto);
    transform: scaleX(var(--avance));
    transform-origin: left;
  }

  .acciones-no-reproducible {
    display: flex;
    gap: 8px;
  }

  .linea-movimiento {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .linea-movimiento > span {
    flex: 1;
  }

  .menu-movimiento {
    position: relative;
  }

  .boton.pequeno {
    width: 32px;
    height: 32px;
  }

  .menu-movimiento .menu {
    min-width: 260px;
  }

  .casilla-menu {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-top: 4px;
    padding: 8px 12px;
    border-top: 1px solid var(--visor-fondo);
    cursor: pointer;
  }

  .casilla-menu input {
    margin: 3px 0 0;
    accent-color: var(--visor-acento);
  }

  .casilla-menu > span {
    display: grid;
    gap: 2px;
  }

  .casilla-menu b {
    font-weight: inherit;
  }

  .menu {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 1;
    display: grid;
    min-width: 320px;
    padding: 6px;
    border-radius: var(--radio);
    background: var(--visor-superficie);
    box-shadow: 0 8px 24px var(--visor-sombra-menu);
  }

  .menu button {
    display: grid;
    gap: 2px;
    padding: 8px 12px;
    border: 0;
    border-radius: calc(var(--radio) - 2px);
    background: transparent;
    color: var(--visor-texto);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover,
  .menu button:focus-visible {
    background: var(--visor-fondo);
    outline: none;
  }

  .menu b {
    display: flex;
    justify-content: space-between;
    gap: 24px;
    white-space: nowrap;
    font-weight: inherit;
  }

  .menu kbd {
    color: var(--visor-texto-suave);
    font: inherit;
    font-size: 0.8rem;
    white-space: nowrap;
  }

  .menu hr {
    width: 100%;
    margin: 6px 0;
    border: 0;
    border-top: 1px solid var(--visor-fondo);
  }

  .titulo-menu {
    margin: 2px 12px;
    color: var(--visor-texto-suave);
    font-size: 0.75rem;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .menu button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .contextual {
    position: fixed;
    right: auto;
    z-index: 20;
    min-width: 280px;
  }

  .enlace {
    margin-left: 12px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--visor-acento);
    font: inherit;
    cursor: pointer;
  }

  .menu span {
    color: var(--visor-texto-suave);
    font-size: 0.8rem;
  }

  .boton:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .boton.activo {
    background: var(--visor-superficie);
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 8px 12px;
  }

  .nombre {
    overflow: hidden;
    color: var(--visor-texto-suave);
    font-family: var(--fuente-mono);
    font-size: 0.85rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .boton {
    display: grid;
    place-items: center;
    width: var(--objetivo);
    height: var(--objetivo);
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--visor-texto);
    cursor: pointer;
  }

  .boton:hover {
    background: var(--visor-superficie);
  }

  /* Visor de la Papelera (spec 015): botones con texto. */
  .caduca {
    margin-right: auto;
    color: var(--visor-texto-suave);
    font-size: 0.85rem;
    white-space: nowrap;
  }

  .boton.texto {
    display: inline-flex;
    gap: 0.5rem;
    width: auto;
    padding: 0 0.9rem;
    border-radius: 999px;
    font-weight: 500;
    white-space: nowrap;
  }

  .boton.peligro {
    color: var(--visor-error);
  }

  .boton:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .boton.favorita {
    color: var(--visor-favorita);
  }

  .escenario {
    position: relative;
    min-height: 0;
    overflow: hidden;
  }

  .escenario img {
    position: absolute;
    inset: 16px 72px;
    width: calc(100% - 144px);
    height: calc(100% - 32px);
    object-fit: contain;
    user-select: none;
  }

  /* Vídeos (spec 019). */
  .escenario .video {
    position: absolute;
    inset: 16px 72px;
    width: calc(100% - 144px);
    height: calc(100% - 32px);
    object-fit: contain;
  }

  .mostrar-pila {
    position: absolute;
    bottom: 8px;
    left: 50%;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    border: 0;
    border-radius: 999px;
    background: var(--visor-flotante);
    color: var(--visor-texto);
    font: inherit;
    font-size: 0.85rem;
    transform: translateX(-50%);
    cursor: pointer;
  }

  .apagada {
    opacity: 0.35;
  }

  .no-reproducible {
    position: absolute;
    top: 50%;
    left: 50%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 20px 24px;
    border-radius: var(--radio);
    background: var(--visor-superficie);
    transform: translate(-50%, -50%);
    text-align: center;
  }

  .no-reproducible p {
    margin: 0;
  }

  .barra-visionado {
    width: 240px;
    height: 6px;
    accent-color: var(--visor-acento);
  }

  .acciones-visionado {
    display: flex;
    gap: 16px;
  }

  .no-reproducible .detalle-error {
    max-width: 48ch;
    font-size: 12px;
    opacity: 0.7;
    overflow-wrap: anywhere;
  }

  .aviso {
    position: absolute;
    left: 50%;
    bottom: 24px;
    margin: 0;
    padding: 8px 14px;
    border-radius: var(--radio);
    background: var(--visor-superficie);
    transform: translateX(-50%);
  }

  .mensaje {
    top: 16px;
    bottom: auto;
    max-width: calc(100% - 160px);
    overflow-wrap: anywhere;
  }

  .mensaje.error {
    color: var(--visor-error);
  }

  .flecha {
    position: absolute;
    top: 50%;
    width: 56px;
    height: 56px;
    transform: translateY(-50%);
  }

  .izquierda {
    left: 8px;
  }

  .derecha {
    right: 8px;
  }

  .tira {
    display: flex;
    justify-content: safe center;
    gap: 4px;
    padding: 8px 12px 12px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .pequena {
    flex: none;
    width: 64px;
    height: 48px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 4px;
    background: var(--visor-superficie);
    opacity: 0.6;
    cursor: pointer;
    overflow: hidden;
  }

  .pequena:hover,
  .pequena.actual {
    opacity: 1;
  }

  .pequena.actual {
    border-color: var(--visor-texto);
  }

  .pequena img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Miniatura que aún no está hecha: el hueco, no el icono de imagen rota. */
  img.rota {
    visibility: hidden;
  }
</style>
