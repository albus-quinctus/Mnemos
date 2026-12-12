# 009 · Pasar a SvelteKit 3

- Fecha: 2026-12-09
- Estado: aceptada (9 dic 2026)

## Contexto
La interfaz usa `@sveltejs/kit` 2.70.4 con `@sveltejs/adapter-static` 3.0.11 (SPA, `fallback: "index.html"`, `ssr = false`), Svelte 5.60.2, Vite 8.4.2, `@sveltejs/vite-plugin-svelte` 7.3.3 y TypeScript 6.0.3 (`pnpm-lock.yaml`). Desde #138, `package.json` → `pnpm.auditConfig.ignoreGhsas` omite GHSA-3r8g-jcqq-3p5j «hasta SvelteKit 3» (`docs/progreso.md`), y la CI pasa `pnpm audit --audit-level high` gracias a esa omisión.

**SvelteKit 3 ya ha salido**: 3.0.0 el 2026-10-01; la última es 3.5.2 (2026-12-08), con 13 versiones en diez semanas. `dist-tags`: `latest` 3.5.2, `version-2` 2.70.4 (la que usamos). `adapter-static` 4.0.1 pide `@sveltejs/kit ^3`.

`pnpm audit` en `apps/desktop` (2026-12-09): «5 vulnerabilities found. Severity: 3 low | 1 moderate | 1 high (1 ignored)». Todas en `@sveltejs/kit` o en su `cookie`, y ninguna con arreglo en la rama 2:

| Aviso | Gravedad | Afecta a | Arreglado en | ¿Afecta a MNEMOS? |
|---|---|---|---|---|
| GHSA-3r8g-jcqq-3p5j (omitido) | alta | DoS al leer formularios de funciones remotas (experimentales) | ≥ 3.1.1 | No: sin servidor ni funciones remotas |
| GHSA-6cf5-gc4q-fm3x | moderada | `query.batch` de funciones remotas | ≥ 3.1.1 | No |
| GHSA-pfhg-q3qv-9q6r | baja | Redirección en envío mejorado de formularios | ≥ 3.0.0 | No: sin acciones de formulario |
| GHSA-27mw-82g8-phjj | baja | XSS por `cache-control` en páginas prerrenderizadas | ≥ 3.0.0 | No: sin servidor |
| GHSA-pxg6-pf52-xh8x | baja | `cookie` < 0.7 (llega por kit 2) | `cookie` ≥ 0.7 | No: sin cookies |

Con kit ≥ 3.1.1 se cierran los cinco y se puede quitar `auditConfig`.

## Qué cambia para MNEMOS
Revisado en el CHANGELOG de la 3.0.0 y en el paquete 3.5.2:
- **Requisitos**: Node ≥ 22.17, Vite ≥ 8.0.12, Svelte ≥ 5.56.4, `vite-plugin-svelte` 7 y TypeScript 6. **Ya se cumplen todos** (la CI usa `node-version: 22`; aquí, Node 22.23.5).
- **`svelte.config.js` deja de leerse**: la configuración pasa a `sveltekit({ … })` en `vite.config.js`. Eso existe desde kit 2.62, así que se puede hacer antes de subir. Son el `adapter` y el `preprocess`.
- **`$lib` desaparece** en favor de `#lib`, con extensiones explícitas. MNEMOS tiene 242 importaciones de `$lib/` (95 sin extensión). Kit 3 permite mantenerlo con `alias: { '$lib': 'src/lib' }` (lo dice su propio mensaje de error), así que no hace falta tocar los 56 archivos en el mismo cambio.
- **`tsconfig.json`** extiende `./.svelte-kit/tsconfig.json`; kit 3 lo genera en `node_modules/$app/tsconfig` (#16458). Una línea.
- **`$app/*`**: la interfaz no importa nada de `$app/` (ni `stores`, ni `paths`, ni `navigation`), y tiene una sola ruta (`+layout.svelte`, `+layout.ts`, `+page.svelte`). Lo que más cambia en kit 3 (formularios, funciones remotas, `goto`, `$app/stores`, `$app/paths`, servidor y adaptadores con servidor) no le afecta.
- **`adapter-static`** pasa de 3.0.11 a 4.x.

## Decisión
Se propone **migrar ya, en una tarea propia**, a la última 3.x (≥ 3.1.1; hoy 3.5.2) con `adapter-static` 4:

1. Pasar la configuración de `svelte.config.js` a `vite.config.js` (vale ya en kit 2).
2. Subir `@sveltejs/kit` y `@sveltejs/adapter-static`, mantener `$lib` con `alias` y ajustar `tsconfig.json`.
3. Quitar `pnpm.auditConfig` y comprobar que `pnpm audit` sale limpio.
4. Comprobar `pnpm check`, `pnpm test`, `pnpm build` y la app con `pnpm tauri dev` en Linux, y la compilación en los tres sistemas en la CI.

El paso de `$lib` a `#lib` puede ir después, en un PR mecánico aparte, o no hacerse.

## Alternativas consideradas
- **(a) Esperar a la 3.0 estable.** Ya salió el 2026-10-01; esta opción ya no existe. Se podría esperar a que la rama 3 se calme (seis versiones en noviembre, tres de ellas menores), pero los requisitos ya se cumplen y el código toca muy poco de kit.
- **(b) Quedarse en la 2 con la omisión.** Ningún aviso afecta de verdad a una SPA sin servidor, así que el riesgo real es bajo. Pero la omisión crece (hoy hay un moderado y tres bajos que no se omiten porque la CI corta en `high`), la rama 2 no recibe esos arreglos y cada aviso nuevo de kit 2 habrá que revisarlo a mano.

## Consecuencias
- Tamaño estimado del cambio: `package.json`, `pnpm-lock.yaml`, `vite.config.js`, `tsconfig.json` y quitar `svelte.config.js`; sin tocar componentes si se mantiene `$lib`.
- Riesgos: que alguna herramienta lea aún `svelte.config.js` (`svelte-check`, el editor) y haya que ajustar su configuración; cambios de comportamiento en la navegación (`goto`, las funciones `load` se repiten al pulsar un enlace a la URL actual) que una app de una sola ruta apenas usa. Se ven con `pnpm check` y probando la app.
- `pnpm audit` vuelve a ser estricto sin excepciones, y desaparece la línea de SvelteKit 3 de los pendientes.
