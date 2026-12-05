# mirador

TUI en Rust que une dos herramientas que hoy viven separadas: un navegador de
archivos y un cliente git de lectura. Una sección ocupa la pantalla; una tecla
te lleva a la otra; `Ctrl+Shift+G` abrirá la lista de cambios (M2) y `Enter`
entra al diff del archivo.

Estado: **M4 "Pulido y escritura git" implementado** — stage/unstage, commit con
input, temas, contraste. Todas las fases del plan completadas.

## Ejecutar

```sh
cd ~/dev/ideas/mirador
cargo run -- /ruta/al/proyecto
```

Sin argumento usa el directorio actual. Para ver la paleta completa:

```sh
COLORTERM=truecolor cargo run -- /ruta/al/proyecto
```

Para medir el presupuesto de frame:

```sh
cargo run -- /ruta/al/proyecto --trace-frame
```

## Teclas (M1-M4)

| Tecla | Acción |
|---|---|
| `Tab` / `Shift+Tab` | siguiente / anterior sección |
| `1` `2` `3` | salto directo |
| `↑` `↓` / `j` `k` | mover cursor |
| `Enter` / `→` | abrir archivo (preview) o expandir carpeta |
| `←` / `Esc` | colapsar carpeta / volver |
| `Ctrl+G` (o `Ctrl+Shift+G`) | modal de cambios |
| En modal: `↑↓` mover, `Enter` ver diff, `s` stage, `u` unstage, `c` commit, `Esc` cerrar |
| En commit: escribir mensaje, `Enter` confirmar, `Esc` cancelar |
| En diff: `↑↓` scroll, `PgUp/PgDn` página, `Esc` volver |
| `Ctrl+K` | paleta de comandos |
| `.` | mostrar/ocultar ocultos |
| `i` | mostrar/ocultar ignorados por git |
| `r` | refrescar árbol y git |
| `t` | alterna tema claro/oscuro |
| `q` / `Ctrl+C` | sale |

## Artefactos

- `design/mock.html` — contrato visual, 120×34 celdas.
- `design/shot.png` — render del mock.
- `src/` — implementación (M1).
- `PLAN.md` — plan por hitos con criterios de aceptación.
- `DESIGN.md` — decisiones, teclado completo, configuración.
