<script lang="ts">
  // Menú propio de los campos de texto (spec 032).
  import { invoke } from "@tauri-apps/api/core";
  import { campoDeTexto, entradas, type Accion } from "#lib/menu-contextual.ts";

  type Campo = HTMLInputElement | HTMLTextAreaElement;

  let abierto = $state<{ campo: Campo; lista: ReturnType<typeof entradas>; x: number; y: number } | null>(null);
  let marcada = $state(-1);
  let menu = $state<HTMLDivElement>();
  let posicion = $state({ left: 0, top: 0 });

  function alMenu(e: MouseEvent) {
    const campo = campoDeTexto(e.target);
    if (menu?.contains(e.target as Node)) return e.preventDefault();
    if (campo) {
      e.preventDefault();
      campo.focus();
      marcada = -1;
      posicion = { left: e.clientX, top: e.clientY };
      abierto = { campo, lista: entradas(campo), x: e.clientX, y: e.clientY };
      return;
    }
    abierto = null;
    if (!import.meta.env.DEV) e.preventDefault();
  }

  // Dentro de la ventana, aunque se abra junto a un borde.
  $effect(() => {
    if (!abierto || !menu) return;
    posicion = {
      left: Math.max(4, Math.min(abierto.x, window.innerWidth - menu.offsetWidth - 4)),
      top: Math.max(4, Math.min(abierto.y, window.innerHeight - menu.offsetHeight - 4)),
    };
  });

  async function hacer(accion: Accion) {
    const campo = abierto?.campo;
    abierto = null;
    if (!campo) return;
    campo.focus();
    if (accion === "todo") campo.select();
    else if (accion === "copiar") document.execCommand("copy");
    else if (accion === "cortar") document.execCommand("cut");
    else {
      // El motor no deja pegar desde una página: lee el portapapeles la app.
      // Sin texto en él (una imagen, o vacío) no se pega nada.
      const texto = await invoke<string>("plugin:clipboard-manager|read_text").catch(() => "");
      if (texto && document.activeElement === campo) document.execCommand("insertText", false, texto);
    }
  }

  // Todo en captura y sin dejar pasar el evento: así el clic en el menú no
  // cuenta como «clic fuera» del panel que tenga el campo, ni `Esc` cierra lo
  // que haya detrás.
  function alApretar(e: PointerEvent) {
    if (!abierto) return;
    if (menu?.contains(e.target as Node)) {
      e.preventDefault(); // el foco y la selección siguen en el campo
      e.stopPropagation();
    } else abierto = null;
  }

  function alPulsar(e: MouseEvent) {
    if (!abierto || !menu?.contains(e.target as Node)) return;
    e.stopPropagation();
    const accion = (e.target as HTMLElement).closest<HTMLButtonElement>("button:not(:disabled)")?.dataset.accion;
    if (accion) void hacer(accion as Accion);
  }

  function alTeclear(e: KeyboardEvent) {
    if (!abierto) return;
    const { lista } = abierto;
    const paso = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (paso) {
      let i = marcada < 0 && paso < 0 ? 0 : marcada;
      do i = (i + paso + lista.length) % lista.length;
      while (!lista[i]?.activa && lista.some((x) => x.activa));
      marcada = i;
    } else if (e.key === "Enter" && lista[marcada]) void hacer(lista[marcada]!.accion);
    else if (e.key !== "Escape") {
      abierto = null;
      return;
    } else abierto = null;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window
  oncontextmenu={alMenu}
  onpointerdowncapture={alApretar}
  onclickcapture={alPulsar}
  onkeydowncapture={alTeclear}
  onresize={() => (abierto = null)}
  onblur={() => (abierto = null)}
/>

{#if abierto}
  <div
    class="menu"
    role="menu"
    aria-label="Edición del texto"
    bind:this={menu}
    style:left="{posicion.left}px"
    style:top="{posicion.top}px"
  >
    {#each abierto.lista as entrada, i (entrada.accion)}
      <button
        type="button"
        role="menuitem"
        data-accion={entrada.accion}
        class={{ marcada: i === marcada }}
        disabled={!entrada.activa}
      >
        {entrada.nombre}
      </button>
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 1000;
    display: grid;
    min-width: 190px;
    padding: 6px;
    border-radius: var(--radio);
    background: var(--superficie);
    box-shadow: 0 4px 24px rgb(0 0 0 / 0.3);
    user-select: none;
  }

  button {
    padding: 7px 12px;
    border: 0;
    border-radius: calc(var(--radio) - 2px);
    background: transparent;
    color: var(--texto);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button:hover:not(:disabled),
  button.marcada {
    background: var(--superficie-alta);
  }

  button:disabled {
    color: var(--texto-suave);
    opacity: 0.6;
    cursor: default;
  }
</style>
