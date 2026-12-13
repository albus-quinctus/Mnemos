# 005 · Atender `Ctrl+C` en la línea de órdenes

- Fecha: 2026-12-08
- Estado: aceptada (9 dic 2026)

## Contexto
La spec 022 dice que en `mnemos verificar` «`Ctrl+C` cancela y deja lo hecho guardado». Hoy la CLI no instala ningún manejador: el `cancel` (`AtomicBool`) que recibe `Library::verify` nunca se activa, y `Ctrl+C` mata el proceso. No se pierde nada, porque la vuelta se guarda foto a foto y se retoma al relanzar, pero la salida no es limpia: no se ve el resumen parcial ni el aviso «Comprobación detenida. Vuelve a lanzar la orden para continuar.», y la línea de progreso queda a medias.

`Library::verify` ya mira `cancel` entre foto y foto y entre bloque y bloque de lectura; al verlo activo devuelve un informe con `cancelled = true`, y la CLI imprime el aviso y sale con código 1. Lo único que falta es que `Ctrl+C` active ese indicador.

Condiciones:
- **Ningún `unsafe` propio.** El workspace tiene `unsafe_code = "forbid"` (regla 5 del proyecto).
- La dependencia, si la hay, **pasa `cargo deny check`** con el `deny.toml` actual: licencias permitidas, sin avisos de RustSec, solo crates.io.
- Funciona en Windows, macOS y Linux.
- Solo en `crates/mnemos-cli`; el núcleo y la aplicación no cambian.

## Decisión
Se propone **`signal-hook`** (0.4, `default-features = false`) solo en `crates/mnemos-cli`:

- `flag::register(SIGINT, Arc::clone(&cancel))` activa el `AtomicBool` que ya usa `verify`; la vuelta para tras la foto o el bloque en curso, guarda lo hecho e imprime el aviso y el resumen parcial. La salida sigue siendo la de hoy al cancelar: el aviso y código 1.
- `flag::register_conditional_shutdown(SIGINT, 130, Arc::clone(&cancel))`, registrado antes, hace que un **segundo** `Ctrl+C` salga en el acto con código 130, por si el disco está bloqueado en una lectura. No se pierde nada porque cada foto ya está guardada.
- Las dos funciones son seguras (sin `unsafe` en la llamada); el `unsafe` queda dentro de la crate.

### Revisión de `signal-hook` 0.4.6 y `signal-hook-registry` 1.4.9
- Licencia: MIT OR Apache-2.0 las dos. Mismo autor y repositorio (`vorner/signal-hook`), mantenidas (últimas versiones: octubre y diciembre de 2026), muy usadas (`signal-hook-registry` es la base de las señales de `tokio`).
- Tamaño: unas 4 200 líneas entre las dos; `signal-hook-registry` (el núcleo con `unsafe`, unas 40 apariciones en 1 250 líneas) guarda los manejadores y solo hace operaciones seguras dentro de la señal.
- Dependencias con `default-features = false`: `signal-hook-registry`, `libc` y `errno`. `libc` y `errno` ya están en `Cargo.lock`; entran **dos crates nuevas**. La compilación de C (`cc`) solo llega con la función `extended-siginfo-raw`, que no se usa.
- Windows: usa `signal()` de la biblioteca de C, que atiende `SIGINT` en la consola (`Ctrl+C`). `Ctrl+Break` no se atiende.
- RustSec: ningún aviso para `signal-hook`, `signal-hook-registry` ni `errno` en la base local de `cargo deny`.
- `cargo deny`: licencias en la lista `allow`, origen crates.io, sin comodines y sin versiones duplicadas. **Comprobado en papel**; hay que confirmarlo con `cargo deny check` al añadirla.

## Alternativas consideradas
- **(a) `ctrlc` 3.5.4** (MIT OR Apache-2.0, unas 510 líneas, 17 `unsafe`, mantenida: última versión en diciembre de 2026). Una llamada `ctrlc::set_handler(move || cancel.store(true, …))`. En Unix usa `nix` (MIT, con la función `signal`) y un semáforo POSIX; en macOS, `dispatch2` (ya en `Cargo.lock` por Tauri); en Windows, `SetConsoleCtrlHandler` de `windows-sys` 0.61 (ya en `Cargo.lock`), que atiende también `Ctrl+Break`. Entran tres crates nuevas en Linux (`ctrlc`, `nix`, `cfg_aliases`); `nix` es grande y con mucho `unsafe`. Ejecuta el manejador en un hilo propio que crea al instalarse. Sin avisos en RustSec para `ctrlc`; el único aviso de `nix` (RUSTSEC-2021-0119) afecta a versiones anteriores a 0.23. También pasaría `cargo deny`. Se descarta por traer más código ajeno y un hilo para algo que `signal-hook` resuelve escribiendo directamente en el `AtomicBool`, y porque el «segundo `Ctrl+C` sale» habría que programarlo a mano. Es la alternativa si en Windows hiciera falta `Ctrl+Break`.
- **(b) Otras crates** (`tokio::signal`, `async-ctrlc`): exigen un entorno asíncrono que la CLI no tiene. Descartadas.
- **(c) Sin crate.** No es posible en Rust estable sin `unsafe` propio: la biblioteca estándar no tiene ninguna API para instalar manejadores de señales. Habría que llamar a `sigaction`/`signal` (Unix) o a `SetConsoleCtrlHandler` (Windows) por FFI, que son funciones `unsafe extern`, y el manejador solo puede hacer operaciones seguras en una señal. Eso choca con `unsafe_code = "forbid"` y con la regla 5. Descartada.
- **No hacer nada.** Lo hecho ya se guarda foto a foto, así que es aceptable, pero no cumple la spec 022 («`Ctrl+C` cancela y deja lo hecho guardado») en cuanto a la salida limpia.

## Consecuencias
- Dos crates nuevas en la CLI (`signal-hook`, `signal-hook-registry`), ninguna en el núcleo ni en la aplicación. El `unsafe` de manejo de señales queda en código ajeno revisado, no en MNEMOS.
- `mnemos verificar` cumple la spec: el primer `Ctrl+C` para limpio con el aviso, el resumen parcial y código 1; el segundo sale en el acto con código 130.
- La misma pieza servirá para `mnemos lugares` y otras órdenes largas que ya reciben un `cancel`.

### Al implementarla
- Revisión confirmada leyendo el código de las dos crates: `flag::register` y `flag::register_conditional_shutdown` son seguras; los manejadores de una señal corren en el orden en que se registran (por eso el de salir va primero) y el segundo registro solo añade una entrada, sin volver a llamar a `sigaction`. En Unix se instala con `SA_RESTART`: una lectura atascada no se interrumpe con el primer `Ctrl+C`, de ahí el segundo. La salida de 130 es `_exit`: no vacía búferes ni cierra la base.
- `Cargo.lock`: entran solo `signal-hook` 0.4.6 y `signal-hook-registry` 1.4.9; `errno` (0.3.14) y `libc` ya estaban. `cargo deny check` en verde.
- También atienden `Ctrl+C` `mnemos lugares` y el cálculo de huellas de `mnemos parecidas` («Comparación detenida…», código 1, sin listar los grupos), que ya recibían un `cancel`.
- Pasada la tarea, el indicador queda activo y `Ctrl+C` sale en el acto con 130 (al imprimir el resumen o la lista de parecidas). Quitar los manejadores no vale: `signal-hook` no devuelve la señal a su comportamiento por defecto, así que `Ctrl+C` quedaría sin efecto. Por eso se instala una sola vez por orden.
- Con el segundo `Ctrl+C` de `verificar` se puede perder el último lote de marcas sin guardar (como mucho 50 fotos o 2 s): esas fotos se vuelven a leer al relanzar. Los originales no se tocan.
- Pruebas: en Unix, la lógica en un proceso hijo (el primer `SIGINT` activa el indicador sin salir, el segundo sale con 130; pasada la tarea, sale con 130) y una prueba de integración que manda `SIGINT` con `kill -INT` a `mnemos verificar` sobre una biblioteca temporal de 1 500 fotos y comprueba el aviso, el código 1 y que la vuelta siguiente continúa. En Windows no hay prueba automática.
