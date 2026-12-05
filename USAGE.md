# Cómo usar mirador

## Comando (ya instalado)

```sh
mirador /ruta/al/proyecto
# o sin argumento (usa el directorio actual)
mirador
# alias corto
mira /ruta/al/proyecto
```

El binario está en `~/.local/bin/mirador` (y `mira` como symlink). `~/.local/bin` ya está en tu `PATH`.

## Desde VS Code

### Opción A — Tarea (recomendada)

Crea `.vscode/tasks.json` en tu proyecto (o en el global de VS Code):

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "mirador",
      "type": "shell",
      "command": "mirador",
      "args": ["${workspaceFolder}"],
      "presentation": {
        "reveal": "always",
        "panel": "new",
        "focus": true
      },
      "problemMatcher": []
    }
  ]
}
```

Luego `Ctrl+Shift+P` → "Tasks: Run Task" → "mirador".

### Opción B — Atajo de teclado

En `keybindings.json` (global de VS Code):

```json
{
  "key": "ctrl+shift+m",
  "command": "workbench.action.terminal.sendSequence",
  "args": { "text": "mirador ${workspaceFolder}\u000D" },
  "when": "terminalFocus"
}
```

O más simple: abre la terminal integrada (`Ctrl+`` `) y escribe `mirador`.

### Opción C — Alias en fish (opcional)

Ya funciona como `mirador` y `mira`. Si quieres un alias más corto, agrega a `~/.config/fish/config.fish`:

```fish
alias m="mirador"
```

## Notas

- Requiere una Nerd Font para los iconos (ya tienes 114 instaladas).
- Si tu terminal no anuncia truecolor, la app degrada a 256 colores sola.
- `NO_COLOR=1 mirador` desactiva color.
- `mirador --trace-frame` muestra el tiempo de frame en la esquina.
- `mirador --config /ruta/config.toml` usa un config alternativo.