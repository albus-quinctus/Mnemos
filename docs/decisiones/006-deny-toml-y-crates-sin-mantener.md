# 006 · `deny.toml` y las crates sin mantener (RUSTSEC-2024-0370)

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
`deny.toml` ignora RUSTSEC-2024-0370 (`proc-macro-error` sin mantener), que llega por `glib-macros` 0.18.5 ← `glib` 0.18.5 ← `gtk` 0.18, la pila GTK 3 que Tauri 2 usa en Linux. Con cargo-deny 0.22.3, `cargo deny check` sale en verde (`advisories ok, bans ok, licenses ok, sources ok`), pero avisa:

```
warning[advisory-not-detected]: advisory was not encountered
  … RUSTSEC-2024-0370 … no crate matched advisory criteria
```

La crate sigue en `Cargo.lock` (`proc-macro-error` 1.0.4). El aviso no salta porque el campo `unmaintained` es un **alcance** y cargo-deny 0.22.0 (2026-11-19) cambió su valor por defecto de `all` a `workspace` (PR#924 en su CHANGELOG; `src/advisories/cfg.rs` de la 0.22.3). Con `workspace` solo cuentan las dependencias directas de las crates del workspace, así que la excepción ya no sirve para nada con la configuración actual.

Prueba hecha con copias de `deny.toml` fuera del repositorio (`cargo deny --config <copia> check advisories`, base de RustSec descargada el 2026-12-09):

| Configuración | Resultado | Avisos de crates sin mantener |
|---|---|---|
| Actual (por defecto, con la excepción) | ok | 0, y 1 aviso `advisory-not-detected` |
| `unmaintained = "all"`, con la excepción | ok | 0, sin más avisos |
| Por defecto, sin la excepción | ok | 0 |
| `unmaintained = "all"`, sin la excepción | **falla** | 1: RUSTSEC-2024-0370 (`proc-macro-error` 1.0.4) |
| `"transitive"`, sin la excepción | **falla** | el mismo 1 |
| `"workspace"` o `"none"`, sin la excepción | ok | 0 |

Solo sale una crate porque los once avisos de gtk-rs GTK 3 (RUSTSEC-2024-0410 a 0420: `gtk`, `gdk`, `atk`, `gdkx11`…) constan como retirados el 2026-08-14 en la base. Las demás comprobaciones no dependen de `[advisories]`; hoy dan 42 avisos `duplicate` de `bans` (`multiple-versions = "warn"`), ajenos a esta decisión.

## Decisión
Se propone **`unmaintained = "all"` con excepciones explícitas**, que es lo que hacía cargo-deny antes de la 0.22:

```toml
[advisories]
version = 2
yanked = "deny"
unmaintained = "all"
ignore = [
  { id = "RUSTSEC-2024-0370", reason = "…" },  # la de hoy, con el comentario al día
]
```

- La excepción vuelve a tener efecto y desaparece el aviso `advisory-not-detected`.
- Una dependencia indirecta que quede sin mantener hace fallar la CI y obliga a decidir con un motivo escrito, que es lo que se buscaba al escribir la excepción.
- El comentario se actualiza: los avisos de gtk-rs están retirados; solo queda `proc-macro-error`, que sale cuando Tauri deje GTK 3.

## Alternativas consideradas
- **(a) Quitar la excepción y dejar el valor por defecto (`workspace`).** El archivo queda más corto y `cargo deny check` sale limpio hoy. Pero las crates sin mantener que entren por Tauri, `image` o cualquier dependencia indirecta pasan sin que nadie lo vea. Las dependencias directas de MNEMOS son pocas y se revisan a mano al añadirlas (como en la decisión 005), así que el valor por defecto casi nunca diría nada. Se descarta.
- **(b) `"all"` también para `unsound`.** Con `unmaintained = "all"`, `unsound = "all"` y sin excepciones salen además dos errores: RUSTSEC-2024-0429 (`glib` 0.18.5, `VariantStrIter`; corregido a partir de 0.20, que Tauri no usa) y RUSTSEC-2026-0486 (`rustix` 1.1.5, funciones `xattr`; corregido en 1.1.6, que `cargo update` ya trae con Rust 1.90). Es más estricto y tiene sentido, pero añade una segunda excepción y una actualización de `Cargo.lock`. Se puede hacer en la misma tarea o después; esta decisión no lo exige.
- **(c) `"transitive"`.** Aquí da lo mismo que `"all"`, pero se dejaría de mirar las dependencias directas, que son las que más importan. Descartada.

## Consecuencias
- Un cambio de dos líneas en `deny.toml` (el campo y el comentario). No cambia `Cargo.lock` ni el código.
- La CI puede fallar sin cambios en el repositorio cuando RustSec publique un aviso de una crate indirecta sin mantener. Se arregla con una excepción razonada o actualizando.
- La acción `EmbarkStudios/cargo-deny-action@v2` trae su propia versión de cargo-deny, que el flujo no fija. Esta configuración necesita la 0.18.2 o posterior, que es cuando `unmaintained` pasó a aceptar un alcance; con `"all"` escrito, el resultado no depende del valor por defecto de cada versión.
- Aparte (otra tarea): `cargo update -p rustix` para pasar a 1.1.6 (RUSTSEC-2026-0486), con o sin la alternativa (b).

## Nota (12 dic 2026)
Con Tauri 2.13 (PR de `chore/actualiza-tauri-2-13`), `proc-macro-error` sale del árbol: la excepción de RUSTSEC-2024-0370 deja de hacer falta y `ignore` queda vacío. Los avisos `duplicate` de `bans` bajan a 13. `rustix` 1.1.6 ya está en `develop` desde #252.
