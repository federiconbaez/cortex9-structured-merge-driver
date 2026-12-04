# CONTRATO — cortex9-structured-merge-driver (`smerge`)

## Dolor
Dos ramas agregan una dependencia distinta en `package.json` o `Cargo.toml`, o claves distintas en un archivo de
traducciones, y git marca conflicto porque las líneas son vecinas. No hay conflicto real: hay ruido.

## Dominio (puro)
- `Tree`: `Null | Bool | Num(texto) | Str | Arr(Vec) | Obj(Vec<(clave, Tree)>)`, con **orden de claves**.
- `merge3(base, ours, theirs) -> Merge { tree, conflicts }`:
  1. iguales, o sólo un lado cambió → se toma el lado que cambió;
  2. objetos → fusión por clave (alta/baja/modificación por lado); orden: el de `ours`, y las claves nuevas de `theirs`
     se insertan detrás de su predecesora en `theirs`;
  3. listas de objetos con **identidad** (`name`, `id`, `key`, `path`, `package`: presente y única en las tres versiones) → fusión por identidad;
  4. listas de escalares sin repetidos → fusión como conjunto ordenado (altas y bajas de cada lado);
  5. cualquier otra cosa en la que ambos lados cambiaron distinto → **conflicto** con su ruta (`/dependencies/react`).
- Conflictos tipados: `BothModified`, `ModifyDelete`, `BothAdded`, `Shape`.

## Invariantes
1. `merge3(b, x, x) = x`; `merge3(b, b, t) = t`; `merge3(b, o, b) = o`.
2. **Ediciones disjuntas conmutan**: si `ours` y `theirs` aplican ediciones sobre rutas disjuntas de `base`, el resultado
   es exactamente aplicar ambas (prueba de propiedades con oráculo).
3. Ante cualquier duda el resultado es un conflicto, nunca una elección silenciosa.

## Puertos
- `Codec`: `parse(texto) -> Tree` y `render(&Tree, ours_texto) -> texto` (preserva el estilo de `ours`).
- `TextFallback`: fusión de texto con marcadores cuando hay conflicto estructural (para que git muestre algo editable).

## Adaptadores
- JSON: orden de claves, números exactos, sangría y salto final detectados de `ours`.
- TOML: `toml_edit`; se parchea el documento de `ours`, así se conservan comentarios y formato de lo no tocado.
- Fallback: `git merge-file -p`.

## CLI
- `smerge merge %O %A %B %P` (driver de git: escribe el resultado en `%A`; código 0 limpio, 1 conflicto).
- `smerge files BASE OURS THEIRS [-o OUT]`.
- `smerge install [--attributes]`: registra el driver en la configuración del repo y, opcionalmente, en `.git/info/attributes`.

## Aceptación
- Corpus de escenarios reales (package.json, Cargo.toml, pyproject, tsconfig, i18n, package-lock, composer.json, …): cada uno
  con resultado esperado escrito a mano; los conflictos semánticos deben seguir siendo conflicto.
- Propiedad con oráculo (ediciones disjuntas, 500 casos): 0 resultados incorrectos.
- Prueba de punta a punta con `git merge` real usando el driver instalado.
