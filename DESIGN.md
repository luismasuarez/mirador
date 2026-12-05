# mirador — documento de consideraciones

> Estado: M4 "Pulido y escritura git" implementado — stage, unstage, commit.
> Fecha: 2026-12-05.

## 1. Tesis

Un desarrollador abre un proyecto y hace dos cosas todo el tiempo: **moverse por
los archivos** y **mirar qué cambió en git**. Hoy eso son dos herramientas
(yazi + lazygit), dos modelos mentales y dos configuraciones.

mirador une ambas con un principio: **el estado de git se ve en todas partes, no
solo en la pestaña de git**. El árbol marca los archivos modificados, la barra
superior muestra rama y divergencia, y un único atajo (`Ctrl+Shift+G`) abre la
lista de cambios sin perder el contexto.

## 2. Estado del arte

| Herramienta | Aporta | Le falta |
|---|---|---|
| lazygit | Cliente git completo y rápido | No navega archivos ni previsualiza |
| gitui | Git TUI en Rust | Ídem |
| yazi | Navegador con preview e iconos | Git superficial |
| joshuto / superfile / broot | Navegación potente | Git mínimo |
| tig | Log y diff excelentes | Solo git |
| magit | La mejor UX de git | Vive dentro de Emacs |
| delta / difftastic | Render de diff superior | Son pagers, no UI |

Nadie une navegador + git con el flujo "modal de cambios → diff → volver". El
diferenciador no son las piezas, es **el flujo de teclado y la jerarquía**.

## 3. Principios de diseño

1. **Una sección a la vez.** Pantalla completa, sin paneles permanentes que
   compitan por atención. El contexto lo da la barra, no el amontonamiento.
2. **Cero decoración que no informe.** Sin bordes dobles, sin sombras, sin
   cajas dentro de cajas. Un solo acento de color.
3. **El teclado es la interfaz.** Todo lo visible tiene un atajo visible en la
   barra inferior. Los atajos se derivan de la sección, no de un modo global.
4. **Git como capa, no como pantalla.** Los marcadores `M`/`A`/`D` viven en el
   árbol y en el breadcrumb.
5. **El mock es el contrato.** 120×34 celdas. Ningún diseño se aprueba si no
   entra en la grilla.

## 4. Arquitectura de información

```
┌ barra superior ─────────────────────────────────────────────┐
│ marca · ruta · rama · ↑↓ · contador de cambios              │
├ pestañas + regla con acento en la activa ───────────────────┤
│                                                             │
│   sección activa (ocupa el resto)                           │
│                                                             │
├ barra de contexto (archivo · lenguaje · líneas · estado) ───┤
│ barra de atajos de la sección                               │
└─────────────────────────────────────────────────────────────┘
```

Secciones:

- **archivos** — árbol (44 columnas) + preview del archivo.
- **git** — estado agrupado (staged / unstaged / untracked) y diff inline.
- **historial** — log con grafo de ramas.

Modales:

- **cambios** (`Ctrl+Shift+G`) — lista de archivos tocados, agrupada por estado.
- **paleta** (`Ctrl+K`, fase 2) — comandos de la sección y búsqueda de archivos.

## 5. Teclado

### Global

| Tecla | Acción |
|---|---|
| `Tab` / `Shift+Tab` | siguiente / anterior sección |
| `1` `2` `3` | salto directo a archivos / git / historial |
| `Ctrl+Shift+G` | modal de cambios |
| `Ctrl+K` | paleta de comandos (fase 2) |
| `?` | ayuda contextual |
| `t` | alterna tema |
| `q` / `Ctrl+C` | salir |

> **Nota sobre `Ctrl+Shift+G`:** los terminales no son consistentes con esta
> combinación; algunos la entregan como `Ctrl+G`. La app acepta ambas y el
> atajo es configurable. Nunca depende de una sola forma del evento.

### Archivos

| Tecla | Acción |
|---|---|
| `↑` `↓` / `j` `k` | mover cursor |
| `→` / `←` | expandir / colapsar carpeta |
| `Enter` | abrir archivo (preview) o carpeta |
| `Esc` | subir un nivel |
| `/` | filtrar por nombre |
| `.` | mostrar/ocultar ocultos |
| `i` | mostrar/ocultar ignorados por git |
| `e` | abrir en `$EDITOR` |

### Git / diff

| Tecla | Acción |
|---|---|
| `↑` `↓` | scroll |
| `]` `[` | hunk siguiente / anterior |
| `s` / `u` | stage / unstage (fase 2) |
| `e` | abrir en `$EDITOR` |
| `y` | copiar ruta |
| `Esc` | volver a archivos |

### Modal de cambios

| Tecla | Acción |
|---|---|
| `↑` `↓` | mover entre archivos |
| `Enter` | abrir diff de ese archivo |
| `s` | stage del archivo (fase 2) |
| `Esc` | cerrar |

## 6. Comandos personalizados por sección

Configuración declarativa en TOML, sin escribir código:

```toml
[ui]
theme   = "auto"      # auto | dark | light
icons   = "nerd"      # nerd | ascii
density = "normal"    # compact | normal

[keys]
changes = "ctrl+shift+g"
files   = "1"
git     = "2"
history = "3"

[[section.files.commands]]
key   = "o"
label = "abrir en editor"
run   = "$EDITOR {file}"

[[section.git.commands]]
key   = "C"
label = "copiar rama"
run   = "printf %s {branch} | wl-copy"

[[section.diff.commands]]
key   = "D"
label = "diff con delta"
run   = "git diff -- {file} | delta"
```

Placeholders disponibles: `{file}`, `{dir}`, `{repo}`, `{branch}`, `{commit}`,
`{selection}`. Los comandos se ejecutan con el `cwd` del proyecto, heredan el
entorno y su salida se muestra en un panel inferior.

## 7. Arquitectura técnica

| Pieza | Elección | Razón |
|---|---|---|
| UI | ratatui 0.30 + crossterm 0.29 | Maduro, rápido, control total de la grilla |
| Color | truecolor si `COLORTERM` lo anuncia; si no, degradado a 256 | Se ve bien en cualquier terminal |
| Git | subproceso `git` | Respeta config, hooks, worktrees y aliases |
| FS | `ignore` + recorrido perezoso | `.gitignore` gratis, sin caminar el repo entero |
| Config | TOML + serde | Simple de editar y de compartir |
| Estado | máquina de estados pura | Testeable con `TestBackend` sin terminal |

Decisiones de implementación:

- **Parsear, no raspar.** `git status --porcelain=v2 -z` y `git diff
  --no-color -U3`, nunca la salida "humana".
- **Virtualizar listas.** El árbol y el log dibujan solo las filas visibles.
- **Límites.** Archivos > 2 MB o binarios no se abren en preview: se muestra
  metadato y se ofrece `e` para el editor.
- **Animación con presupuesto.** Solo el modal anima (80–120 ms), y el bucle
  vuelve a dormir cuando termina.
- **Sin `unsafe`.** Nada en este proyecto lo necesita.

## 8. Casos borde

- Directorio que no es repo git: la sección git se desactiva, el navegador sigue.
- Repo vacío o recién inicializado: estado vacío con el siguiente paso sugerido.
- Worktrees y submódulos: se muestran como repos anidados, no se confunden con
  carpetas.
- Terminal < 100 columnas: el árbol pasa a pantalla completa y el preview se
  abre con `Enter` (modo compacto).
- Sin Nerd Font: fallback ASCII automático.
- SSH sin truecolor: paleta 256 ya probada.

## 9. Roadmap

| Fase | Entrega |
|---|---|
| 0 | Spike visual y contrato de diseño ← **hecho** |
| 1 | Árbol real, preview, keymap completo, temas |
| 2 | Git de lectura: status, modal, diff, historial |
| 3 | Comandos TOML y paleta |
| 4 | Stage/commit, worktrees, imágenes en terminal |

El detalle ejecutable de cada fase, con criterios de aceptación e instrumentos,
vive en `PLAN.md`.

## 10. Riesgos

- **Colisiones de atajos.** `Ctrl+Shift+G` no es universal. Mitigación: alias,
  configurable y visible en `?`.
- **Dependencia de Nerd Font.** Mitigación: perfil ASCII.
- **Repos enormes.** Mitigación: virtualización y recorrido perezoso desde el
  día uno, no después.
- **Deriva visual.** Mitigación: el mock es la fuente de verdad; todo cambio de
  layout se refleja primero ahí.
