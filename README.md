# MNEMOS

Biblioteca fotográfica personal, portátil y multiplataforma. Organiza, busca y edita tus fotos sin nube, directamente desde tu disco externo.

> Estado: **0.1.0-alfa**, la primera versión. Se ha probado a mano en Linux y en Windows 11; en macOS compila y pasa las pruebas automáticas, pero aún no se ha probado en un equipo real.

## Qué hace

- **Tu biblioteca vive en el disco.** Las fotos, la base de datos y los ajustes van en el disco externo; la app se abre desde ahí en Windows, macOS y Linux sin instalar nada y no deja rastro en el ordenador.
- **Los originales no se tocan.** Importar copia y comprueba cada foto; editar guarda la edición aparte; borrar solo envía a la Papelera, de donde se recupera durante 30 días.
- **Sin conexión y sin cuentas.** Todo funciona sin Internet, incluidos los lugares de las fotos.
- **Organizar:** cuadrícula por días, visor, favoritos, archivo, álbumes, etiquetas, pilas (RAW+JPEG, ráfagas), vista por carpetas y fotos desaparecidas.
- **Buscar:** por nombre, carpeta, fecha, lugar o etiqueta, con filtros por tipo, cámara, fechas o álbum, y Explorar con recuerdos y colecciones.
- **Editar y compartir:** recortar y girar sin perder el original, exportar una o varias fotos, copiar al portapapeles y pase de diapositivas.
- **Conservar:** duplicados exactos y parecidos, copias diarias de la base de datos y comprobación de que ningún original se ha dañado.
- **Google Takeout:** conserva fechas, descripciones, lugares, favoritas, archivadas y álbumes de Google Fotos.
- **Vídeos y Live Photos:** se ven en la cuadrícula y se reproducen en el visor.

La lista completa, con lo que queda pendiente, está en el [registro de cambios](CHANGELOG.md).

Con 10 000 fotos en un disco duro USB, la biblioteca abre en 3,9 s la primera vez y en 0,14 s las siguientes; la cuadrícula y el visor van fluidos. Detalles en [docs/rendimiento.md](docs/rendimiento.md).

## Descargar y usar

1. Descarga `MNEMOS-portatil-0.1.0-alfa.zip` de la [página de la versión](https://github.com/albus-quinctus/mnemos/releases/tag/v0.1.0-alfa).
2. Descomprímelo en la raíz del disco externo (mejor en exFAT, que leen los tres sistemas).
3. Ábrelo:
   - **Windows 10 / 11:** doble clic en `MNEMOS.exe`. La app no está firmada: si Windows avisa, pulsa «Más información» y «Ejecutar de todas formas».
   - **macOS 11 o posterior:** la primera vez, clic derecho en `MNEMOS.app` y «Abrir» (en macOS 15, «Abrir igualmente» en Ajustes del Sistema > Privacidad y seguridad).
   - **Linux (x86_64):** doble clic en `MNEMOS-linux.AppImage` o, en una terminal, `./MNEMOS-linux.AppImage`.

El archivo `LEEME.txt` del zip explica cada caso con detalle (WebView2, FUSE, discos NTFS, acceso directo en el menú).

Es una alfa: haz una copia de tus fotos antes de usarla con tu única biblioteca.

## Documentación

- Visión: [docs/vision.md](docs/vision.md)
- Hoja de ruta: [docs/roadmap.md](docs/roadmap.md)
- Qué hace cada función: [docs/specs/](docs/specs/)
- Arquitectura: [docs/arquitectura.md](docs/arquitectura.md)
- Cómo se desarrolla: [docs/workflow.md](docs/workflow.md)

## Desarrollo

Requisitos: Rust estable (1.94 o posterior), Node 22, pnpm 10 y las [dependencias de sistema de Tauri](https://v2.tauri.app/start/prerequisites/).

```sh
cd apps/desktop
pnpm install
pnpm tauri dev                                      # aplicación de escritorio
cargo run -p mnemos-cli -- init BIBLIOTECA           # crea una biblioteca vacía
cargo run -p mnemos-cli -- import BIBLIOTECA ORIGEN  # copia fotos sin tocar el origen
cargo run -p mnemos-cli -- miniaturas BIBLIOTECA     # genera las miniaturas que faltan
cargo run -p mnemos-cli -- index BIBLIOTECA          # registra lo que hay en Originales/
cargo test --workspace                              # pruebas del núcleo
```

## Licencia

[GPL-3.0-or-later](LICENSE).
