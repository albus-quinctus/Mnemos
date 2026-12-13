# 012 · Las fotos desaparecidas: qué hacer con ellas además de contarlas

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
Una foto desaparecida es una fila de `photos` cuyo archivo ya no está en su ruta. Las specs 001 y 002 dejaron para más adelante qué hacer con ellas. Hoy:

- `mnemos index` las **cuenta** (`IndexReport::missing`) y no toca su fila: «puede ser un disco a medio copiar o un error del usuario» (spec 001).
- «Comprobar biblioteca» (spec 022, `verify.rs`) las marca con `verify_problem = 'falta'` y las enseña en Ajustes («1 falta»). «Ver en la cuadrícula» abre la colección `con_problemas`, donde salen mezcladas con las dañadas. Solo aparecen después de una comprobación, que lee la biblioteca entera.
- En la cuadrícula y el visor salen con su miniatura y el aviso «El archivo no está en el disco» (spec 002). En Duplicados, como copia «desaparecida».
- La única forma de quitarlas es la Papelera: enviarla y «Eliminar para siempre» solo borra su fila (spec 015). Pero se lleva también la receta de `.mnemos/ediciones/` y las miniaturas si ninguna otra foto comparte la huella.

**Si el archivo se movió dentro de `Originales/`** fuera de la app, `index` crea una fila nueva para la ruta nueva y deja la vieja como desaparecida (`index.rs`, prueba de la búsqueda tras `fs::rename`). La receta va por huella y se ve en las dos. Pero el favorito, el archivo, los álbumes, las etiquetas, la fecha a mano, la descripción y la pila se quedan en la fila vieja. Además, las dos filas salen en Duplicados como copias exactas. «Comprobar biblioteca» lo enseña como «1 falta · 1 sobra» si aún no se ha indexado.

Condiciones: nunca se toca un original. Ninguna de estas acciones borra, mueve ni renombra archivos (regla 1): solo cambian filas. Rutas relativas (regla 2). Lo que cuelga de la fila (álbumes, etiquetas, receta, pila, Live Photo) no se pierde sin que el usuario lo vea venir.

## Decisión
Se propone **combinar (c) reubicar y (b) olvidar**, y convertir (a) en un filtro de la colección que ya existe:

1. **Reubicar por huella, solo cuando no hay dudas.** Al indexar, y al terminar «Comprobar biblioteca», se busca una pareja por desaparecida:
   - Al indexar: una desaparecida y una fila nueva con la misma huella y el mismo tamaño, **y ninguna otra** con esa huella en ninguno de los dos lados.
   - Al comprobar: un archivo que sobra con ese tamaño; solo entonces se lee su huella.

   Si hay pareja, la fila vieja pasa a la ruta nueva y conserva su id y todo lo que cuelga de ella. La fila nueva, si la había, se funde en ella (sin datos propios que perder: acaba de nacer). Si hay más de una candidata (copias exactas), no se hace nada y se queda como desaparecida. El informe lo dice: «2 fotos reubicadas».
2. **Olvidar, a mano y con confirmación.** En la colección «Con problemas», con desaparecidas seleccionadas, «Olvidar» abre un diálogo: «¿Olvidar 3 fotos que no están en el disco? Se quitan de la biblioteca con sus álbumes y etiquetas. No se borra ningún archivo.». El foco empieza en «Cancelar».
   - Borra las filas y lo que cuelga de ellas en una transacción, como `forget_photo`. Antes comprueba que el disco está conectado (`check_disk`) y que el archivo sigue sin estar.
   - **Conserva la receta y las miniaturas.** Si el archivo vuelve (desde una copia de seguridad) y se importa, la edición reaparece.
   - Sin vaciado automático: nunca se olvida nada solo.
3. La colección «Con problemas» gana un filtro «Faltan» y «Dañadas». No hace falta una colección nueva.

## Alternativas consideradas
- **(a) Solo una colección «Desaparecidas»** para verlas y decidir con lo que ya hay (exportar no se puede; enviar a la Papelera sí). Es lo más barato, pero apenas cambia lo de hoy: ya existe «Con problemas». Y obliga a pasar por la Papelera, que trata como borrado definitivo lo que solo es olvidar una fila, y se lleva la receta. Queda absorbida en el punto 3.
- **(b) Solo olvidar.** Resuelve el «qué hago con esto», pero en el caso más común (archivo movido o renombrado a mano) haría perder favoritos, álbumes, etiquetas y fechas a mano que se podían recuperar.
- **(c) Solo reubicar.** No cubre el archivo borrado de verdad, que se quedaría para siempre como desaparecido.
- **Reubicar también con candidatas ambiguas** (la más parecida por nombre o fecha). Se descarta: se prefiere no reubicar a reubicar mal, como con las pilas (spec 023).

## Consecuencias
- Mover o renombrar a mano una carpeta dentro de `Originales/` deja de duplicar fotos y de perder lo que colgaba de ellas. Funciona si las huellas son únicas, que es lo normal.
- Olvidar nunca toca el disco ni las recetas. `solo_la_papelera_borra.rs` y la regla 1 no cambian, porque no se borra ningún archivo.
- El riesgo del disco a medio copiar queda cubierto: nada se olvida solo, y olvidar exige el disco conectado y confirmación.
- Recetas y miniaturas de fotos olvidadas se quedan en `.mnemos/`. Ocupan poco. Un «limpiar recetas huérfanas» sería otra tarea.
- Necesita una spec nueva (reubicar al indexar y al comprobar, «Olvidar» en el núcleo, la CLI y la interfaz, el filtro de «Con problemas»), con pruebas con fixtures: mover un archivo, dos copias exactas movidas (no se reubica), olvidar con el disco desconectado (no hace nada) y olvidar conservando la receta. Probablemente sin migración, porque usa `content_hash`, `size_bytes` y `verify_problem`, que ya existen.
