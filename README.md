# cortex9-structured-merge-driver (`smerge`)

Un **merge driver de git** para JSON y TOML. En lugar de comparar líneas, fusiona **la estructura** del archivo, así que solo deja conflicto cuando hay uno *semántico* de verdad.

```bash
cargo install --git https://github.com/federiconbaez/cortex9-structured-merge-driver
smerge install --attributes     # registra el driver en este repo para *.json y *.toml
```

## El problema

Una rama agrega `react-dom` en `package.json` y otra agrega `swr`. Como las líneas son vecinas, git marca conflicto. Lo mismo pasa con `Cargo.toml`, `pyproject.toml`, `tsconfig.json`, los archivos de traducciones o `package-lock.json`. Son conflictos falsos que alguien termina resolviendo a mano, y a veces mal.

## Resultados (`make demo`, corpus de 24 escenarios reales en `tests/corpus`)

| | git (texto) | smerge |
|---|---|---|
| escenarios sin conflicto semántico (18) | 12 con conflicto falso | **18/18 resueltos**, idénticos al resultado esperado escrito a mano |
| escenarios con conflicto real (6) | conflicto | **6/6 siguen en conflicto**, con la ruta (`/dependencies/next`) |

Además:
- una **prueba de propiedades con oráculo** genera 500 pares de ediciones disjuntas sobre árboles aleatorios y da **0 resultados incorrectos**;
- una prueba **de punta a punta** corre `git merge` real: sin driver hay conflicto y con driver la fusión queda limpia.

## Cómo fusiona

`merge3(base, ours, theirs)` sobre un árbol neutro que conserva el orden de las claves:

1. Si ambos lados quedaron iguales, o si solo uno cambió, se toma ese lado.
2. **Objetos:** se fusiona clave por clave. Cuenta como conflicto que los dos lados modifiquen la misma clave de forma distinta (`BothModified`), que uno la borre y el otro la modifique (`ModifyDelete`) o que ambos agreguen la misma clave con valores distintos (`BothAdded`). Se respeta el orden de `ours`, y cada clave nueva de `theirs` va detrás de su predecesora y de lo que `ours` haya agregado en ese lugar.
3. **Listas de objetos con identidad:** si `name`, `id`, `key`, `path` o `package` está presente y es única en las tres versiones, la lista se fusiona por esa identidad. Así funcionan `configurations` de `launch.json` o los `[[bin]]` de Cargo.
4. **Listas de escalares sin repetidos:** se fusionan como un conjunto ordenado, con las altas y las bajas de cada lado. Así funcionan `lib` de tsconfig, `members` del workspace y `dependencies` de PEP 621.
5. Cualquier otro caso en el que ambos lados cambiaron algo, por ejemplo una matriz posicional, es **conflicto**. Ante la duda nunca se elige un lado en silencio.

Cuando hay conflicto semántico, `smerge` escribe la fusión de texto de git con marcadores para que puedas resolverla, lista las rutas en conflicto en stderr y sale con código 1, que es lo que espera git.

## El formato se conserva

- **JSON:** un parser propio guarda el texto exacto de los números (`1.50`, `1e3`) y el orden de las claves. La sangría (2, 4 o tab), el salto de línea final y si cada lista u objeto estaba **en una sola línea** se copian de `ours`.
- **TOML:** se usa `toml_edit` y se **parchea el documento de `ours`**, así que los comentarios, el orden y las tablas en línea de lo que no cambió quedan byte por byte iguales.

## Uso

```bash
smerge install [--attributes]          # driver en .git/config (+ .git/info/attributes)
smerge merge %O %A %B %P               # lo invoca git
smerge files BASE OURS THEIRS [-o OUT] # fusión manual
```

Para activarlo en todo el equipo, poné en `.gitattributes`:

```
*.json merge=smerge
*.toml merge=smerge
```

Cada persona tiene que correr `smerge install` una vez, porque git no ejecuta drivers que no estén configurados localmente.

## Arquitectura (hexagonal)

```
 main.rs ──► app::resolve ──► domain::merge::merge3 (puro) sobre domain::tree::Tree
                 │
       puertos: Codec (parse/render con estilo)   TextFallback (marcadores)
                 │                                       │
   adaptadores: json (parser propio + escritor     git merge-file
                con estilo) · toml (toml_edit)     + install (git config / info/attributes)
```

## Límites

- No soporta JSON con comentarios (JSONC/JSON5): esos archivos caen a la fusión de texto.
- YAML queda fuera hasta poder conservar los comentarios.
- `Cargo.lock` y `poetry.lock` se parsean como TOML. Sus listas `[[package]]` repiten `name` (hay varias versiones del mismo paquete), así que no tienen identidad única y suelen quedar en conflicto. Conviene regenerarlos.
- Una matriz o una lista con repetidos que ambos lados modificaron siempre queda en conflicto, aunque una fusión posicional hubiera acertado.
