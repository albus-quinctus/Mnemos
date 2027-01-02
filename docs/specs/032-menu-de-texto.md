# 032 · Menú de los campos de texto

- Estado: en curso
- Fase: F2

## Qué y por qué
El clic derecho en un campo de texto abría el menú del motor web, distinto en
cada sistema (en Windows trae Emoji, Importar contraseñas, Más herramientas…).
MNEMOS enseña el suyo, igual en Linux, Windows y macOS.

## Comportamiento
- En campos de texto: **Cortar**, **Copiar**, **Pegar** y **Seleccionar todo**.
- Cortar y Copiar, apagados sin texto seleccionado; Cortar y Pegar, apagados en
  un campo de solo lectura; Seleccionar todo, apagado con el campo vacío.
- El foco y la selección se quedan en el campo.
- `↑` `↓` y `Intro` eligen; `Esc`, otra tecla o un clic fuera cierran. `Esc`
  solo cierra el menú, no el visor ni el panel que haya detrás.
- Fuera de los campos de texto no sale el menú del motor (en desarrollo sí, para
  el inspector). Los menús propios del visor y de Etiquetas no cambian.
