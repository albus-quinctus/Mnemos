# 008 · Cómo abrir archivos con su programa en Windows

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
«Abrir con otra aplicación» (vídeos, `videos.rs:abrir_con_otra_aplicacion`) y el vídeo de una foto con movimiento (`movimiento.rs:abrir_movimiento_fuera`) usan `videos.rs:orden_abrir`. Desde el arreglo de S-01 (`docs/seguridad/2026-12-revision-0.5.md`), en Windows se lanza `explorer "<ruta>"`: `raw_arg` con la ruta entre comillas, y se rechaza una ruta con `"` o caracteres de control (en Windows un nombre no puede llevar comillas). En macOS se usa `open` y en Linux `xdg-open`, sin el entorno de la AppImage. La orden se lanza con `spawn()` y no se espera.

La revisión de S-01 dejaba abierta otra vía: `ShellExecuteW`, a través del plugin oficial `tauri-plugin-opener` o directamente. Hay que decidir si se queda `explorer`.

Condiciones: sin `unsafe` propio (`unsafe_code = "forbid"`, regla 5); dependencias que pasen `cargo deny check`; la CI de Windows solo compila (`pnpm tauri build --no-bundle`), no ejecuta pruebas.

## Comparación

| | (A) `explorer` + `raw_arg` (hoy) | (B) `tauri-plugin-opener` / `open` | (C) `ShellExecuteW` propio |
|---|---|---|---|
| Inyección de órdenes | No: `explorer` no interpreta `& \| ^ %`; la ruta va entera entre comillas | No: `ShellExecuteExW` recibe la ruta como cadena, sin línea de órdenes | No, por la misma razón que (B) |
| Asociaciones | Las mismas que el doble clic (`explorer` delega en el shell) | Las del sistema (`ShellExecuteExW` sin verbo) | Igual que (B) |
| Errores | Ninguno: `explorer` devuelve siempre 1 y además no se espera; si algo falla, lo enseña `explorer` y MNEMOS no se entera | `io::Error` en el acto (archivo inexistente, sin acceso…) | Igual que (B), código propio |
| `unsafe` | Ninguno | Dentro de la crate `open` (`ShellExecuteExW`, `mem::zeroed`) | Propio: choca con la regla 5 |
| Dependencias nuevas | Ninguna | Ver abajo | `windows-sys` ya está en `Cargo.lock` (0.61), pero haría falta activar funciones `Win32_UI_Shell` |
| Capacidades de Tauri | No aplica | Ninguna si se llama desde Rust (`tauri_plugin_opener::open_path`, función libre, sin `.plugin(init())`); los permisos `opener:allow-open-path` son solo para la interfaz web | No aplica |
| Pruebas en CI | La construcción de la orden se prueba en Linux (`orden_windows` está en `cfg(any(windows, test))`) | Solo se puede probar la validación previa; abrir de verdad no se puede comprobar sin escritorio | Igual que (B) |

**Dependencias de (B)**, leídas de los `Cargo.toml` del registro, sin añadir nada al proyecto:
- `tauri-plugin-opener` 2.7.3 (Apache-2.0 OR MIT, `rust-version` 1.90) depende de `open` 5 con `shellexecute-on-windows`, de `windows` 0.62 (ya en `Cargo.lock`) y, **en Linux, de `zbus` 5.9**. `zbus` 5.19 trae su propia pila asíncrona: contadas a mano, unas 30 crates que hoy no están en `Cargo.lock` (`async-io`, `async-executor`, `blocking`, `polling`, `zvariant`, `enumflags2`…), además de `open`, `is-wsl` e `is-docker`. No se ha resuelto el árbol: es una cuenta aproximada.
- `open` 5.4.5 sola (MIT, `rust-version` 1.62), como dependencia solo de Windows con `shellexecute-on-windows`, compila únicamente `open` y `dunce` (ya en `Cargo.lock`). `Cargo.lock` ganaría `open`, `is-wsl` e `is-docker` (estas dos solo se compilan en Linux). Es lo mismo que usa el plugin por dentro.
- En Linux, `open` prueba `xdg-open`, `gio` y otros lanzadores. Si se usara también ahí, se perdería la limpieza del entorno de la AppImage (`sin_entorno_de_la_appimage`). Por eso (B) solo tiene sentido en Windows.

## Decisión
Se propone **quedarse con (A), `explorer` con `raw_arg`**, y pasar a **`open` con `shellexecute-on-windows` solo en Windows** (variante ligera de B) si hace falta informar de los errores:

- (A) ya cierra S-01, no añade nada y su lógica está probada en la CI de Linux.
- Lo que falta es probarlo en Windows: ejecutar las pruebas de `mnemos-desktop` en el trabajo de Windows (pendiente anotado en `docs/progreso.md`) y comprobar a mano un nombre con `& ^ % ( ) ,` y espacios.
- Si se cambia, `open` directo antes que el plugin entero: mismo `ShellExecuteExW`, el mismo código que usa Tauri, sin `zbus` ni capacidades nuevas.

## Alternativas consideradas
- **(B) `tauri-plugin-opener` completo.** Es oficial y bien mantenido, y daría además `reveal_item_in_dir` (`SHOpenFolderAndSelectItems`) para «Mostrar en la carpeta». Pero mete `zbus` y su pila en Linux para no usarlos, y si se registra con `init()` añade comandos a la interfaz web (y por defecto un script que abre los enlaces fuera), aunque estén cerrados por capacidades. Descartada mientras solo haga falta abrir un archivo.
- **(C) `ShellExecuteW` con `windows-sys`.** Sin dependencias nuevas, pero con `unsafe` propio (`SHELLEXECUTEINFOW`, punteros a UTF-16), lo que exige `// SAFETY:` y una decisión por la regla 5, y quitar `forbid` en la crate. Para lo mismo que ya hace `open`, no compensa. Descartada.

## Consecuencias
- Sin cambios de código ni de dependencias por esta decisión.
- MNEMOS sigue sin saber si Windows abrió el archivo: si falla algo (por ejemplo, no hay programa para la extensión), lo que se vea lo muestra `explorer`, no la app. Se acepta porque antes de lanzar ya se comprueba que el archivo existe (`ruta.is_file()`). Nada de esta tabla se ha probado en un Windows real; sale del código, de la revisión de S-01 y de la documentación de las crates.
- Relacionado (otra tarea): `copiar.rs:orden_mostrar` («Mostrar en la carpeta») también usa `explorer`, con `/select,` y `arg()` en vez de `raw_arg`. No pasa por `cmd`, así que no tiene el problema de S-01, pero una coma en el nombre puede confundir a `explorer`. Conviene aplicarle el mismo entrecomillado.
