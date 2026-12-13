# 007 · Subir `rust-version` para actualizar Tauri

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
El `Cargo.toml` raíz declara `rust-version = "1.90"` y `resolver = "3"`. Con el resolvedor 3, Cargo no elige versiones que pidan un Rust más nuevo que `rust-version`. `cargo update --dry-run --verbose` (sin tocar `Cargo.lock`) lo muestra:

```
Locking 78 packages to latest Rust 1.90 compatible versions
Unchanged tauri v2.12.7 (available: v2.13.0, requires Rust 1.92)
Unchanged tauri-plugin-dialog v2.8.4 (available: v2.9.0, requires Rust 1.94)
Unchanged tauri-plugin-fs v2.7.1 (available: v2.8.0, requires Rust 1.94)
```

Lo mismo pasa con `tauri-build`, `tauri-codegen`, `tauri-macros`, `tauri-plugin`, `tauri-runtime`, `tauri-runtime-wry` y `tauri-utils` (todas piden 1.92). Ninguna otra crate del árbol se queda atrás por `rust-version`. Comprobado con `cargo info` y los `Cargo.toml` del registro:

| Crate | Hoy | Nueva | `rust-version` |
|---|---|---|---|
| `tauri` | 2.12.7 (1.90) | 2.13.0 | 1.92 |
| `tauri-plugin-dialog` | 2.8.4 (1.90) | 2.9.0 | **1.94** |
| `tauri-plugin-fs` (la arrastra `dialog` 2.9) | 2.7.1 | 2.8.0 | **1.94** |
| `tauri-plugin-clipboard-manager` | 2.5.0 | (sin cambios) | 1.90 |

Así que **1.92 no basta**: para `tauri-plugin-dialog` 2.9 hace falta **1.94**.

Quién compila MNEMOS:
- **CI** (`ci.yml` y `portatil.yml`): `dtolnay/rust-toolchain@stable`, hoy Rust 1.100.1 (canal estable del 2026-11-27). Ningún trabajo prueba con 1.90: `rust-version` no se comprueba en ningún sitio.
- **Usuarios**: descargan la AppImage, el `.exe` o el `.app` que genera la CI. No necesitan Rust.
- **Quien compila desde las fuentes**: el README pide «Rust estable» (rustup). Rust 1.92 salió el 2025-12-11 y 1.94 el 2026-03-05. En Ubuntu 24.04 LTS, `rustc` es 1.75, pero en `noble-updates` hay paquetes con versión (`rustc-1.91` y `rustc-1.97`, según las listas de apt de esta máquina, del 2026-12-08). Con 1.94 sirve `rustc-1.97`; con la 1.90 de hoy, también `rustc-1.91`. Debian no se ha podido comprobar (sin acceso a debian.org desde aquí). Tauri pide además las bibliotecas de WebKitGTK del sistema, así que nadie compila MNEMOS solo con lo de la distribución sin seguir la guía de requisitos.

## Decisión
Se propone **subir `rust-version` a 1.94 en la misma tarea que actualice Tauri** (2.13 y `tauri-plugin-dialog` 2.9), sin esperar a la próxima versión y sin `rust-toolchain.toml`:

- Un solo PR `chore(deps)`: `rust-version = "1.94"`, `cargo update`, pruebas, `cargo deny check` y compilación en los tres sistemas (lo que ya hace la CI).
- Añadir a la CI un paso barato que compruebe de verdad la versión declarada: `cargo check --workspace --locked` con la toolchain 1.94 (`dtolnay/rust-toolchain@1.94`). Sin él, `rust-version` es solo una etiqueta.

## Alternativas consideradas
- **(a) Subir con la próxima versión de MNEMOS.** Mismo cambio, más tarde. Nadie que dependa de la 1.90 sale ganando mientras tanto: los usuarios no compilan, y quien compila con rustup ya está en una estable muy posterior. Solo retrasa los arreglos de Tauri. Descartada salvo que se quiera congelar dependencias antes de publicar.
- **(b) Fijar la toolchain con `rust-toolchain.toml`** (por ejemplo `channel = "1.94"`). Da compilaciones repetibles y el mismo `clippy` para todos, pero rustup usaría esa versión en la CI aunque la acción instale `stable`, y habría que subirla a mano. Los nuevos avisos de `clippy` llegarían en bloque al subirla. Quien no usa rustup lo ignora. No resuelve el problema (lo que limita es `rust-version`, no la toolchain), así que no compensa por sí sola.
- **(c) Quedarse en 1.90 y en Tauri 2.12.** Sin coste hoy, pero cada versión de Tauri y de sus plugins que pida más se quedará fuera sin que se note: el resolvedor no da error, solo se queda atrás en silencio.

## Consecuencias
- Hará falta Rust 1.94 o posterior para compilar. El README sigue siendo cierto («Rust estable»); conviene añadir la versión mínima a la guía de compilación cuando exista.
- `cargo update` vuelve a traer las versiones nuevas de Tauri. La subida de Tauri se prueba como cualquier actualización de dependencias (la app, los tres sistemas, `cargo deny`).
- Si se añade el paso con 1.94, la CI tarda un poco más (un `cargo check` más) y avisa si el código o una dependencia necesita un Rust más nuevo que el declarado.
