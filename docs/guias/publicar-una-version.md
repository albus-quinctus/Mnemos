# Publicar una versión

Pasos para sacar una versión de MNEMOS, empezando por la **0.1.0 alfa**. Una
versión es: subir el número, cerrar el `CHANGELOG.md`, llevar `develop` a
`main`, poner la etiqueta y revisar el borrador que deja el flujo
«Versión portátil». Las ramas y los commits siguen `docs/workflow.md`.

**Número y etiqueta no son lo mismo.** Los archivos llevan siempre el número
solo (`X.Y.Z`); la etiqueta lleva `v` delante y, mientras la versión sea alfa
o beta, el sufijo (`vX.Y.Z-alfa`, `vX.Y.Z-beta`). Una versión estable se
etiqueta `vX.Y.Z`, sin sufijo.

En los ejemplos, `0.1.0` es el número nuevo, `v0.1.0-alfa` su etiqueta y
`0.0.1` el número anterior.

## 1. Antes de empezar

1. **CI en verde en `develop`.** En GitHub: **Actions → CI**, último pase
   sobre `develop` (frontend, Rust, cargo-deny y compilación en los tres
   sistemas). Si hay algo en rojo, no se sigue.
2. **Criterio de salida de la fase** (`docs/roadmap.md`). Para la 0.1 (F1):
   10 000 fotos reales fluidas desde un HDD externo, medidas dentro de la app
   (`docs/rendimiento.md`). Si se publica sin cumplirlo, se dice en las notas.
3. **Pruebas a mano del dueño.** Repasa en el `CHANGELOG.md` qué specs siguen
   sin probar en el equipo real y decide si se publica igual (como alfa) o se
   espera.
4. **Auditoría de dependencias** (obligatoria en cada versión):
   ```
   cargo deny check
   cd apps/desktop && pnpm audit
   ```
   Lo que salga se corrige o se anota en las notas con su motivo. Las
   excepciones que ya existen están en `deny.toml`; `pnpm audit` no tiene
   ninguna (si hiciera falta, irían en `pnpm.auditConfig` de
   `apps/desktop/package.json`).
5. Copia local al día:
   ```
   git fetch origin
   git switch develop && git pull --ff-only
   ```

## 2. PR de versión contra `develop`

Sale de `develop` una rama `chore/version-0-1-0`.

### Subir el número

La versión está en **cuatro archivos**. Búscalos siempre con:

```
grep -rn '0\.0\.1' Cargo.toml crates/*/Cargo.toml apps/desktop/package.json \
  apps/desktop/src-tauri/Cargo.toml apps/desktop/src-tauri/tauri.conf.json
grep -n -B1 '^version = "0.0.1"' Cargo.lock
```

| Archivo | Qué cambiar |
|---|---|
| `Cargo.toml` (raíz) | `version` de `[workspace.package]`. Los crates (`crates/mnemos-core`, `crates/mnemos-imaging`, `crates/mnemos-cli`, `apps/desktop/src-tauri`) lo heredan con `version.workspace = true`: no se tocan. |
| `apps/desktop/package.json` | `"version"` (es la que enseña Ajustes al pie) |
| `apps/desktop/src-tauri/tauri.conf.json` | `"version"` (la de los ejecutables y del sistema) |
| `Cargo.lock` | las cuatro entradas `mnemos-cli`, `mnemos-core`, `mnemos-desktop` y `mnemos-imaging`. No se editan a mano: se regeneran con `cargo check --workspace` tras cambiar el `Cargo.toml`. |

`docs/specs/013-ajustes-y-pantalla-completa.md` cita `MNEMOS 0.0.1` como
ejemplo: no hace falta cambiarlo.

Al terminar, el primer `grep` no debe encontrar `0.0.1` en ninguno de esos
archivos y `git diff --stat` debe mostrar solo los cuatro.

### Cerrar el CHANGELOG

En `CHANGELOG.md`:

1. Cambia `## [Sin publicar]` por `## [0.1.0-alfa] - AAAA-MM-DD` (el nombre de
   la etiqueta sin la `v` y la fecha del día en que se etiqueta) y deja encima
   un `## [Sin publicar]` vacío.
2. Abajo, los enlaces:
   ```
   [Sin publicar]: https://github.com/albus-quinctus/Mnemos/compare/v0.1.0-alfa...develop
   [0.1.0-alfa]: https://github.com/albus-quinctus/Mnemos/releases/tag/v0.1.0-alfa
   ```
3. Repasa el apartado de pendientes: que diga lo que es cierto ese día.

### Comprobar y abrir el PR

```
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cd apps/desktop && pnpm check && pnpm test
```

Commit `chore: prepara la versión 0.1.0` y PR con el mismo título contra
`develop`. Se fusiona cuando el CI esté en verde.

## 3. Llevar `develop` a `main`

`main` solo tiene el commit inicial (`be94401 Initial commit`), y ese commit
**es el primero de la historia de `develop`**:

```
git log --oneline origin/main                 # be94401 Initial commit
git merge-base origin/main origin/develop     # be944012abdb...
git rev-list --count origin/develop..origin/main   # 0
```

Así que `main` es antecesor de `develop`: **no hace falta
`--allow-unrelated-histories`** y la fusión puede ser un avance rápido, sin
aplastar nada y sin commit de fusión.

> **Ojo con los clones superficiales** (`git clone --depth`): sin la historia
> completa, `git merge-base` no encuentra el antecesor común y parece que las
> historias no tienen relación. Antes de comprobarlo, `git fetch --unshallow
> origin` (o `git rev-parse --is-shallow-repository` debe decir `false`).

Con el PR de versión ya en `develop`:

```
git fetch origin
git switch main && git pull --ff-only
git merge --ff-only origin/develop
git push origin main
```

Si `git merge --ff-only` se niega, alguien ha escrito en `main` directamente:
se para y se investiga, no se fuerza.

Si `main` está protegida y no admite push, se abre un PR de `develop` a `main`
y se fusiona con **«Create a merge commit»** (nunca «Squash and merge», que
aplastaría toda la historia en un commit, ni «Rebase and merge», que
reescribiría los commits). En ese caso `main` queda con un commit de fusión que
`develop` no tiene: se trae a `develop` con
`git switch develop && git merge --ff-only origin/main` (o un PR de `main` a
`develop`) para que la próxima versión vuelva a ser un avance rápido.

## 4. Etiquetar

La etiqueta va sobre el commit de `main` que se publica, anotada:

```
git switch main && git pull --ff-only
git tag -a v0.1.0-alfa -m "MNEMOS 0.1.0 alfa"
git push origin v0.1.0-alfa
```

El nombre tiene que empezar por `v`: es lo que dispara el flujo (el filtro es
`v*`, así que el sufijo `-alfa` no estorba).

## 5. Qué hace el flujo «Versión portátil»

`.github/workflows/portatil.yml` se ejecuta al subir una etiqueta `v*`:

1. **compilar**, en paralelo en los tres sistemas, con `pnpm tauri build`:
   - Linux (Ubuntu 24.04; necesita glibc 2.39 o posterior): `MNEMOS-linux.AppImage`, con GStreamer dentro, y
     comprueba que la AppImage lleva los complementos de vídeo (spec 019).
   - Windows: `MNEMOS.exe` (sin instalador).
   - macOS: `MNEMOS.app` universal (Intel y Apple Silicon).
2. **zip**: junta los tres ejecutables con `empaquetado/LEEME.txt`,
   `empaquetado/mnemos-portatil.json`, `empaquetado/MNEMOS.sh`,
   `empaquetado/AVISOS.txt` y la licencia (`LICENSE.txt`) en
   `MNEMOS-portatil-0.1.0-alfa.zip` (el nombre sale de la etiqueta sin la
   `v`, sufijo incluido, no de los archivos), lo sube como artefacto
   `MNEMOS-portatil` y crea un **borrador** de versión marcado como
   **prelanzamiento**:
   `gh release create v0.1.0-alfa <zip> --draft --prerelease --title "MNEMOS v0.1.0-alfa"`.

El borrador no es público hasta que alguien lo publica a mano.

### Antes de publicar el borrador

1. Los dos trabajos en verde en **Actions → Versión portátil**.
2. Descarga el zip del borrador y comprueba:
   - que el nombre lleva la etiqueta correcta (`MNEMOS-portatil-0.1.0-alfa.zip`);
   - que dentro están `MNEMOS-linux.AppImage`, `MNEMOS.exe`, `MNEMOS.app/`,
     `MNEMOS.sh`, `LEEME.txt`, `mnemos-portatil.json`, `LICENSE.txt` y
     `AVISOS.txt`;
   - que se abre desde la raíz de un disco de prueba, al menos en Linux, y que
     Ajustes enseña `MNEMOS 0.1.0` (el número, sin sufijo). Nunca con la
     biblioteca real (regla 3).
3. Sustituye las notas por las del `CHANGELOG.md` (el apartado `[0.1.0-alfa]`),
   añade cómo instalar (descomprimir en la raíz del disco) y los avisos de
   alfa: app sin firmar, pruebas en el equipo real pendientes.
4. Deja marcada la casilla de prelanzamiento mientras sea alfa o beta.
5. **Regla 6 de `CLAUDE.md`:** las notas, el título y la etiqueta no mencionan
   la participación de la IA: sin `Co-Authored-By` de asistentes, sin pies
   «Generated with/by», sin enlaces ni líneas de sesión. Si una herramienta
   las añade, se borran antes de publicar y se vuelve a leer el texto.
6. **Publish release.**

## 6. Si algo sale mal

- **Falla el flujo o el zip está mal, y el borrador no se ha publicado:**
  borra el borrador (**Releases → Delete**) y la etiqueta, corrige en
  `develop` por PR, vuelve al paso 3 y etiqueta de nuevo:
  ```
  git push origin :refs/tags/v0.1.0-alfa
  git tag -d v0.1.0-alfa
  ```
- **Ya estaba publicado:** no se mueve una etiqueta publicada. Se corrige en
  `develop` y se saca la siguiente (`0.1.1`, etiqueta `v0.1.1-alfa`). Si la versión es peligrosa (por
  ejemplo, puede dañar una biblioteca), se marca en GitHub como no
  recomendada o se retira el zip, y se explica en las notas.
- **`main` quedó mal tras la fusión** y aún no hay etiqueta publicada: como la
  fusión fue un avance rápido, se devuelve `main` al commit anterior
  (`git push --force-with-lease origin <commit>:main`), solo con acuerdo del
  dueño y nunca si ya se ha publicado algo desde ahí. Si hubo commit de
  fusión, mejor `git revert -m 1 <fusión>` en un PR contra `main`.
- **El PR de versión se fusionó y hay que deshacerlo:** `git revert` del
  commit en un PR contra `develop`; nunca reescribir `develop`.
