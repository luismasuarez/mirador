# PLAN — mirador

> Phase A de `deep-plan`. Propuesta, no implementación.
> Punto de partida: spike visual (M0) ya funcionando en `src/main.rs`.
> Decisiones cerradas: ratatui + crossterm, git por subproceso, un repo por
> ejecución, secciones full-screen, TOML, estética Linear.

## 1. Problema

El spike demuestra el look y el teclado, pero todo su contenido es estático.
Convertirlo en herramienta usable exige resolver tres cosas que hoy no existen:
leer el sistema de archivos sin bloquear el render, leer git sin bloquear el
render, y sobrevivir a terminales reales (80×24, resize, panics, 256 colores,
sin upstream). El riesgo no es la UI: es que el primer repo grande congele la
pantalla o deje el terminal roto tras un error.

## 2. Decisión

**Arquitectura por dominio con workers y resultados descartables.** El hilo de
UI nunca ejecuta IO. Dos workers seriales (`git`, `fs`) reciben jobs con un
número de generación; la UI descarta respuestas viejas. Sin runtime async.

Alternativas rechazadas:

- **tokio**: aporta concurrencia que no necesitamos; dos hilos y canales `std`
  cubren el caso y no arrastran ecosistema.
- **gix/libgit2**: ya descartado; el CLI respeta hooks, worktrees y config.
- **Árbol con walk completo al arrancar**: un repo de 50k archivos paga el
  costo antes del primer frame. Listado perezoso por directorio.
- **File watching en v1**: complejidad alta (debounce, eventos perdidos) para
  un problema que `r` resuelve. Se difiere con disparador explícito.

### Depth pass

**Craft bar** — qué hace alguien que domina este dominio y el pedido no pide:

| Ítem | Clase | Razón |
|---|---|---|
| Guard de terminal ante panic (restaurar raw mode y alternate screen) | in | Un panic sin esto deja la terminal inservible |
| Detección de keyboard enhancement para `Ctrl+Shift+<letra>` | in | Sin protocolo, la combinación es indistinguible de `Ctrl+<letra>` |
| Layout por breakpoints (120 / 80) | in | Hoy `TREE_W=44` asume 120 columnas |
| Virtualización de listas | in | 50k archivos no se renderizan por frame |
| Paths no UTF-8 (`OsStr`) | in | Un repo real tiene nombres que no son UTF-8 |
| Timeout y `--no-optional-locks` en git | in | Un `index.lock` cuelga la UI para siempre |
| `NO_COLOR` y detección de truecolor por `TERM` | in | El entorno detectado no anuncia truecolor |
| Contraste WCAG en la paleta | in | El gris actual queda al límite en tema claro |
| File watching (inotify) | defer | Disparador: si tras M2 el refresco manual molesta en uso diario |
| Diff intralínea por palabra | defer | Disparador: M4, si el diff se lee mal sin él |
| Syntax highlighting en el diff | defer | La preview lo tiene en M1; el diff primero debe ser correcto |
| Imágenes en terminal | defer | Disparador: confirmar terminal con Kitty/Sixel; hoy es `xterm-256color` |
| Soporte de mouse | out | El teclado es la interfaz; añade superficie y rompe el flujo |
| Multi-repo / workspace | out | Decisión cerrada: un repo por ejecución |
| Plugins / Lua | out | Los comandos TOML cubren el 90% del caso |
| Stage/commit | out de v1 | M4, después de leer git con confianza |

**Raw material** — el artefacto más crudo, no la descripción:

- Salida real de `git status --porcelain=v2 -z` y `git diff --numstat -z`
  capturada de un repo fixture creado con git (incluye `1`, `2` con rename,
  `?` y ausencia de upstream).
- El binario del spike corriendo en un PTY real (80×24), no el mock HTML.
- `cargo add --dry-run` para features reales: `ignore 0.4.35`, `toml 1.2.3`,
  `syntect 5.3.0` con `default-fancy` disponible.

**Instrument** — cada verificación tiene comando:

| Verificación | Instrumento |
|---|---|
| Parseo de estado | `cargo test --test porcelain` contra fixture real |
| Presupuesto de frame | overlay `--trace-frame` (p95 < 8 ms a 120×40) |
| Terminal estrecha | `script -qec "..." /dev/null` con `stty rows 24 cols 80` |
| Panic seguro | test que hace panic dentro del guard y verifica restauración |
| Refresco | `touch` de un archivo + `r`, diff de la lista antes/después |
| Config inválida | `mirador --config bad.toml` → error con línea y columna |

**Oracle** — qué decide fuera de nosotros:

- El propio `git`: el modelo se compara contra la salida directa de
  `git status --porcelain=v2` y `git diff --numstat` sobre el fixture.
- El fixture lo construye git, no el test: commits, `git mv`, `git rm`.
- Convención de terminal: `infocmp`, `test -t 1`, y el protocolo de keyboard
  enhancement del emulador, no nuestra suposición.

## 3. Arquitectura

```
main ──► TermGuard (raw, alt screen, keyboard flags, panic hook)
      └► App (máquina de estados pura)
           ├── ui/*      render sin IO
           ├── jobs      Request{gen} ──► worker git  ──► Response{gen}
           │                          └► worker fs
           ├── git/*     comandos + parseo
           ├── fs/*      DirCache perezoso
           ├── config    TOML validado
           └── keys      KeyChord + resolución
```

Reglas de frontera:

- `ui` recibe `&App` y no toca `std::fs` ni `Command`.
- `git` y `fs` no conocen ratatui.
- `App` es testeable sin terminal: los tests le inyectan `Response`.

Presupuesto: frame < 8 ms p95 a 120×40; el bucle duerme hasta el próximo
deadline (animación activa o evento).

## 4. Modelo de datos

```rust
enum ChangeKind { Added, Modified, Deleted, Renamed, Untracked, Conflicted }

struct Change {
    path: PathBuf,
    orig: Option<PathBuf>,      // solo en renames
    kind: ChangeKind,
    stat: Option<(u32, u32)>,   // (add, del) desde --numstat
}

struct ChangeSet {
    staged: Vec<Change>,
    unstaged: Vec<Change>,
    untracked: Vec<Change>,
}

struct DiffDoc {
    path: PathBuf,
    staged: bool,
    hunks: Vec<Hunk>,
    truncated: bool,            // diff recortado por límite de líneas
}

struct Hunk { header: String, old_start: u32, new_start: u32, lines: Vec<DiffLine> }

enum DiffLine {
    Context { old: u32, new: u32, text: String },
    Add { new: u32, text: String },
    Del { old: u32, text: String },
    NoNewline,
}
```

`PathBuf`/`OsStr` de punta a punta. La conversión a `String` ocurre solo al
dibujar, con `to_string_lossy`.

## 5. Concurrencia

```rust
enum Job {
    Status { gen: u64, root: PathBuf },
    Diff { gen: u64, root: PathBuf, path: PathBuf, staged: bool },
    Dir { gen: u64, path: PathBuf, show_hidden: bool, show_ignored: bool },
    Log { gen: u64, root: PathBuf, limit: usize },
}

struct JobRunner {
    tx: Sender<Job>,
    rx: Receiver<(u64, JobResult)>,
    generation: u64,
}
```

- **Dos workers seriales.** `git` serial porque comparte el índice; `fs` serial
  porque el cuello es el disco. Añadir el tercero no mejora nada.
- **Generación monotónica.** Cada acción que invalida (`r`, cambio de repo,
  stage) incrementa `generation`. El resultado con `gen < actual` se descarta.
- **Timeout de 5 s** por comando git: se mata el hijo y se muestra el error en
  la barra de estado, sin bloquear.
- **Debounce** de 200 ms para el refresco de estado tras una acción.
- **Sin cancelación de hijos en vuelo**: matar procesos a mitad de `git` deja
  locks; se deja terminar y se descarta el resultado.

## 6. Git

Comandos exactos, todos con `--no-optional-locks` y entorno controlado
(`LC_ALL=C`, `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`):

| Necesidad | Comando |
|---|---|
| Raíz y rama | `git rev-parse --show-toplevel --abbrev-ref HEAD` |
| Estado | `git status --porcelain=v2 -z --untracked-files=all` |
| Divergencia | `git rev-list --left-right --count @{u}...HEAD` |
| Stat sin stage | `git diff --numstat -z` |
| Stat en stage | `git diff --cached --numstat -z` |
| Diff | `git diff --no-color -U3 [--cached] -- <path>` |
| Historial | `git log -n <N> --format=%H%x1f%h%x1f%p%x1f%d%x1f%an%x1f%ar%x1f%s` |

Parseo de `porcelain=v2 -z` (verificado con salida real):

- `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>`
- `2 <XY> ... <path>\0<origPath>` — el rename trae la ruta original en el
  siguiente campo NUL.
- `u` conflicto, `?` untracked, `!` ignored.
- `X` = estado del índice (staged), `Y` = árbol de trabajo (unstaged).
- `-z` implica sin quoting: nunca se parsea la forma entrecomillada.

Casos borde:

- Sin upstream: `rev-list` falla → se oculta el chip de divergencia, sin error.
- Submódulos: se muestran como entrada, no se recurre dentro.
- Rename en `numstat -z`: `add\tdel\t\0old\0new` (verificado).
- Diff > 4000 líneas o > 1 MB: se trunca y se marca `truncated`.

## 7. Sistema de archivos

- **Listado perezoso por directorio**: `WalkBuilder::new(dir).max_depth(1)`,
  con `hidden(!show_hidden)` y `git_ignore(!show_ignored)`. Respeta
  `.gitignore` de padres mediante `parents(true)`.
- **Orden**: directorios primero, luego nombre case-insensitive, estable.
- **Symlinks**: no se siguen; se marcan con icono propio.
- **Preview**: se corta a 512 KB; binario si hay NUL en los primeros 8 KB;
  en ambos casos se ofrecen metadatos y `e` para el editor.
- **Caché**: `DirCache: HashMap<PathBuf, DirListing>` con `mtime` del
  directorio; se invalida con `r` o al reexpandir.
- **Raíz fuera de repo**: el navegador funciona; la sección git se desactiva.

## 8. Render

- **Virtualización**: árbol y log generan solo las filas visibles (`offset`,
  `height`). Nunca se construye un `Line` por entrada total.
- **Diff tipado**: se parsea una vez al abrir; el dibujado es aritmética de
  índices. Sin regex en el camino caliente.
- **Syntect** para la preview: `default-features = false`,
  `features = ["default-fancy", "default-syntaxes", "default-themes"]`
  (backend pure-Rust, sin onig). `SyntaxSet`/`ThemeSet` en `OnceLock`.
- **Breakpoints**:

| Ancho | Layout |
|---|---|
| ≥ 100 | árbol 44 + preview (como el mock) |
| 80–99 | árbol a pantalla completa; `Enter` abre preview como overlay |
| < 80 | solo árbol, barra de atajos reducida a iconos |

- **Color**: paleta truecolor si `COLORTERM` o `TERM` lo indican (`-kitty`,
  `-direct`, `-truecolor`); si no, cuantización con cubo 6×6×6 **más** rampa
  de grises y distancia ponderada. `NO_COLOR` → monocromo.
- **Animación**: solo el modal; el resto repinta por dirty flag.

## 9. Configuración y teclas

- Ruta: `$XDG_CONFIG_HOME/mirador/config.toml`, override `--config`.
- `serde` + `toml`; `deny_unknown_fields` y reporte con línea y columna.
- `KeyChord` propio: parsea `"ctrl+shift+g"` a `(KeyCode, KeyModifiers)`;
  detecta conflictos al arrancar y los lista en un modal, sin abortar.
- **Keyboard enhancement**: al iniciar, si el terminal lo soporta, se empuja
  `DISAMBIGUATE_ESCAPE_CODES`; se hace pop al salir. `Ctrl+Shift+G` primario,
  `Ctrl+G` como alias, ambos reconfigurables.

## 10. Testing

| Nivel | Qué | Cómo |
|---|---|---|
| Unit | parser porcelain, parser diff, `KeyChord`, cuantizador | fixtures de bytes reales |
| Integration | modelo git vs git | repo temporal construido con `git init/add/mv/rm` |
| Snapshot | layout 120×34 y 80×24 | `TestBackend` + golden |
| Terminal | panic deja terminal usable | test con `TermGuard` |

El fixture (`tests/support/fixture.rs`) crea: un commit base, un modificado,
un staged, un untracked, un rename y un delete. Es el mismo artefacto que se
capturó para diseñar el parser. Sin red, sin repos del usuario.

## 11. Hitos

### M1 — Lector (árbol real + preview)

Alcance: `fs` perezoso, preview con syntect, breakpoints, `TermGuard`, temas,
`NO_COLOR`, refresco con `r`.

Criterios de aceptación:

- Abrir un repo de ~5k archivos: primer frame < 100 ms; expandir un directorio
  < 50 ms.
- p95 de frame < 8 ms a 120×40 (`--trace-frame`).
- Resize a 80×24 y a 60×20 sin panic ni texto fuera de área.
- Panic inducido → terminal restaurada (test).
- Archivo no UTF-8 visible con reemplazo, sin panic.

### M2 — Git de lectura

Alcance: status, modal, diff, historial, divergencia, timeouts.

Criterios:

- En el fixture, el modal lista exactamente los cambios de
  `git status --porcelain=v2` (mismos grupos y tipos).
- El diff de `src/app.rs` reporta `+1 −1`, igual que `--numstat`.
- Sin upstream: no hay chip y no hay error visible.
- `index.lock` simulado: error legible y UI viva.

### M3 — Configuración y comandos

Alcance: TOML validado, comandos por sección, paleta (`Ctrl+K`), overrides de
teclas.

Criterios:

- Config con clave desconocida → mensaje con línea y columna, exit 2.
- Comando `o` ejecuta `$EDITOR {file}` con el archivo seleccionado.
- Conflicto de teclas → aviso, la app sigue funcionando.

### M4 — Pulido y escritura git

Alcance: stage/unstage, temas completos, contraste, posible intralínea.

Criterios:

- `stage` deja `git diff --cached --numstat` igual al esperado; `unstage`
  revierte exactamente.
- Contraste AA en ambos temas (medido con la paleta exportada).

## 12. Archivos

Crear:

```
src/app.rs            estado y reducers
src/jobs.rs           JobRunner, Job, Response
src/term.rs           guard, keyboard flags, detección de color
src/keys.rs           KeyChord, resolución, conflictos
src/config.rs         schema TOML + validación
src/fs/mod.rs         DirCache, listado, clasificación
src/git/mod.rs        comandos y errores
src/git/porcelain.rs  parser v2
src/git/diff.rs       parser unificado
src/git/worker.rs     hilo git
src/ui/mod.rs         raíz, LayoutPlan
src/ui/theme.rs       paletas y cuantización
src/ui/tree.rs
src/ui/preview.rs
src/ui/diff.rs
src/ui/modal.rs
tests/porcelain.rs
tests/rendering.rs
tests/support/fixture.rs
```

Modificar: `src/main.rs` (bootstrap), `Cargo.toml`, `README.md`, `DESIGN.md`.
No tocar: `design/`.

## 13. Código — la diff mínima que prueba la decisión

```rust
// src/git/porcelain.rs
pub fn parse(bytes: &[u8]) -> Vec<Change> { /* split por NUL, match b'1'|b'2'|b'?'|b'u' */ }

// src/jobs.rs
impl JobRunner {
    pub fn request(&mut self, job: Fn(u64) -> Job) {
        self.generation += 1;
        let _ = self.tx.send(job(self.generation));
    }
    pub fn poll(&mut self) -> Option<JobResult> {
        let (gen, res) = self.rx.try_recv().ok()?;
        (gen == self.generation).then_some(res)
    }
}

// src/keys.rs
impl FromStr for KeyChord { /* "ctrl+shift+g" -> Ctrl + SHIFT | CONTROL */ }
```

## 14. Riesgos

| Riesgo | Detección | Mitigación |
|---|---|---|
| Git cuelga la UI | frame watchdog > 250 ms | timeout 5 s + worker aislado |
| Panic deja terminal rota | test de guard + panic hook | restaurar en `Drop` y en hook |
| Repo enorme | medición con 5k/50k entradas | virtualización + listado perezoso |
| `Ctrl+Shift+G` no llega | log de `KeyEvent` con `--trace-keys` | alias `Ctrl+G`, configurable |
| Paths no UTF-8 | fixture con nombre inválido | `PathBuf` de punta a punta |
| Disco al 95% | `du -sh target` | deps acotadas; documentar `cargo clean` |
| Syntect no compila sin onig | `cargo build` en CI local | `default-fancy` verificado en features |

## 15. Fuentes

| Superficie | Qué se leyó | Versión |
|---|---|---|
| ratatui | `init`/`restore`, `draw`, `Layout`, `Frame` | 0.30.2 |
| crossterm | `KeyModifiers`, keyboard enhancement flags | 0.29 |
| ignore | defaults de `WalkBuilder` (hidden, gitignore) | 0.4.35 |
| syntect | `HighlightLines`, `load_defaults_newlines`; feature `default-fancy` | 5.3.0 |
| git | salida real `porcelain=v2 -z`, `numstat -z`, `rev-parse`, `rev-list` | 2.x, fixture local |
| toml / serde | versiones resueltas por cargo | 1.2.3 / 1.0.229 |
