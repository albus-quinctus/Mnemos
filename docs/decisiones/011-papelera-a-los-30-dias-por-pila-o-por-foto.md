# 011 · La Papelera a los 30 días: ¿por pila o por foto?

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
La spec 015 promete que una foto enviada a la Papelera se puede recuperar durante 30 días y que solo después se borra del disco. Es la única excepción a la regla 1. La spec 023 (decisión de Paulo) dice que las acciones sobre una pila afectan a toda la pila, salvo dentro de ella. También dice que en la Papelera «Restaurar» y «Eliminar para siempre» actúan sobre toda la pila, y que «el vaciado automático de los 30 días también».

El código hace otra cosa. `empty_expired_trash` (`trash.rs`) toma de `expired_trash` las fotos con `trashed_at <= ahora − 30 días` y las borra con `Alcance::Foto`: «solo se borra lo que ya caducó, aunque otra foto de su pila lleve menos tiempo en la Papelera». Cuenta por foto.

**¿Puede una pila tener fechas distintas en la Papelera?** Casi nunca:

- Enviar una pila pone la misma fecha a todas (una sola `now` en `Movimiento::Papelera`, `organize.rs`).
- Enviar una foto desde dentro de la pila la saca de ella: va sola y cuenta sola, y está bien.

Pero hay al menos un camino. En la Papelera, dentro de una pila enviada el día 1, se restaura una foto (sale de la pila) y se pulsa «Deshacer». `deshacer_movidas` la vuelve a enviar con la fecha **de hoy** y la devuelve a la pila. Queda una pila con fechas distintas. El día 31 el vaciado borra las demás y deja esa sola. La pila se deshace, la foto aparece suelta con «se eliminan en N días», y la tarjeta (que enseña la portada) no avisaba de nada de esto. La comprobación de invariantes de `stacks.rs` solo mira que no se mezclen sitios, no las fechas. (Además, deshacer un «Restaurar» siempre reinicia los 30 días, también con la pila entera.)

Las Live Photos ya siguen otra regla: el vídeo se borra con su foto aunque lleve menos tiempo (`el_vaciado_de_30_dias_se_lleva_el_video_de_la_live_photo`).

## Decisión
Se propone **(b) por pila, con la fecha de la última foto que entró**:

- Una foto apilada caduca cuando **todas** las fotos de su pila que están en la Papelera llevan 30 días o más. En `expired_trash`, la condición añade que ningún otro miembro de su pila en la Papelera tenga `trashed_at` más reciente que el límite. Después se borra con `Alcance::Foto` sobre ese conjunto, que ya son pilas enteras.
- La vista Papelera, el visor («Se eliminará el …») y `mnemos papelera` enseñan para la pila la fecha de la más reciente, y el aviso del vaciado cuenta fotos como hoy.
- Aparte, y en la misma tarea: que «Deshacer» un «Restaurar» devuelva la fecha de envío que tenía cada foto (guardarla en `Movidas`). Así deja de nacer el caso y no se reinicia el plazo.
- Las fotos sueltas, las Live Photos y las salvaguardas (comprobación de tamaño y fecha, reloj adelantado) no cambian.

Con la regla 1: ninguna foto se borra antes de cumplir sus 30 días, que es lo que dice la excepción («al cumplirse los 30 días»). Como mucho, alguna espera más. Y se cumple la spec 023 tal como está escrita.

## Alternativas consideradas
- **(a) Por foto (hoy).** También cumple la regla 1: nada se borra antes de tiempo. Pero rompe la pila en silencio en el caso de arriba, la tarjeta y la cabecera no dicen la verdad para todas sus fotos, y contradice la spec 023 («el vaciado automático de los 30 días también»). Aceptable solo si se cierra el camino de «Deshacer» y se considera imposible cualquier otro. Habría que corregir la spec 023 para que diga «por foto».
- **(c) Por pila, con la fecha de la primera que entró.** La pila entera se va cuando la más antigua cumple 30 días. Coincide con el vídeo de las Live Photos, pero **borra del disco fotos que llevan menos de 30 días en la Papelera**. Eso rompe la promesa de la spec 015 y se sale de la excepción a la regla 1. Descartada.

## Consecuencias
- El vaciado borra una pila entera de una vez y nunca antes de tiempo. La pila no se deshace a medias por el reloj, aunque sí si una foto no se puede borrar (archivo cambiado o bloqueado: se queda en la Papelera, como hoy).
- Una pila con fechas mezcladas tarda en vaciarse lo que tarde la más reciente. Con el arreglo de «Deshacer», el caso queda para datos antiguos o raros.
- Un cambio en `expired_trash` y en la fecha que enseña la Papelera, sin migración. Pruebas con reloj simulado: pila con fechas distintas (no se borra nada hasta la última), pila con la misma fecha (igual que hoy), foto suelta (igual que hoy) y «Deshacer» de «Restaurar» que conserva la fecha.
- `solo_la_papelera_borra.rs` y `delete_original` no cambian: sigue habiendo un único sitio que borra originales.
