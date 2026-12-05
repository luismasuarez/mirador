# Contribuir a mirador

## Convención de commits

Los commits siguen [Conventional Commits](https://www.conventionalcommits.org/). El
changelog y la versión se generan automáticamente con release-please.

| Tipo | Sección en CHANGELOG |
|---|---|
| `feat` | Added |
| `fix` | Fixed |
| `perf` | Changed |
| `revert` | Fixed |
| `refactor`, `docs`, `chore`, `test`, `ci`, `build` | (ocultos) |

Los cambios incompatibles se marcan con `!` y un footer `BREAKING CHANGE:`.

## Flujo de release

1. Push a `main` ejecuta el workflow de release-please.
2. Se abre (o actualiza) un PR `chore(main): release x.y.z` que toca
   `CHANGELOG.md` y `Cargo.toml`.
3. Al mergear ese PR se crea el tag `vX.Y.Z` y el GitHub Release.
4. El deploy es manual.

## Reglas

- `CHANGELOG.md`, la versión en `Cargo.toml` y el manifest son mantenidos por
  release-please. **No se editan a mano.**
- Si una release incluye una migración o una variable de entorno nueva, añadir
  una sección `### Migrations` al cuerpo del PR de release.
- Para forzar una versión:

  ```sh
  git commit --allow-empty -m "chore: release 1.0.0" -m "Release-As: 1.0.0"
  ```

## Desarrollo local

```sh
cargo build
cargo test
cargo clippy -- -D warnings
```