//! Configuration: TOML schema, loading and validation.

use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Config {
    #[serde(default)]
    pub ui: UiConfig,
    #[serde(default)]
    pub keys: KeysConfig,
    #[serde(default)]
    pub section: SectionConfig,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct UiConfig {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_icons")]
    pub icons: String,
    #[serde(default = "default_density")]
    pub density: String,
}

fn default_theme() -> String {
    "auto".to_string()
}
fn default_icons() -> String {
    "nerd".to_string()
}
fn default_density() -> String {
    "normal".to_string()
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct KeysConfig {
    pub changes: Option<String>,
    pub files: Option<String>,
    pub git: Option<String>,
    pub history: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct SectionConfig {
    #[serde(default)]
    pub files: SectionCommands,
    #[serde(default)]
    pub git: SectionCommands,
    #[serde(default)]
    pub diff: SectionCommands,
    #[serde(default)]
    pub history: SectionCommands,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct SectionCommands {
    #[serde(default)]
    pub commands: Vec<CommandDef>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct CommandDef {
    pub key: String,
    pub label: String,
    pub run: String,
}

#[derive(Debug)]
pub struct ConfigError {
    pub message: String,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

pub fn default_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("mirador").join("config.toml")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("mirador").join("config.toml")
    } else {
        PathBuf::from("mirador.toml")
    }
}

pub fn load(path: Option<&Path>) -> Result<Config, ConfigError> {
    let path = path.map(|p| p.to_path_buf()).unwrap_or_else(default_path);
    if !path.exists() {
        return Ok(Config::default());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| ConfigError { message: format!("no se pudo leer {}: {e}", path.display()) })?;
    toml::from_str(&content).map_err(|e| ConfigError {
        message: format!("config inválida en {}: {e}", path.display()),
    })
}

/// Context for running a command.
pub struct CommandContext {
    pub file: String,
    pub dir: String,
    pub repo: PathBuf,
    pub branch: Option<String>,
}

pub fn run_command(cmd: &CommandDef, ctx: &CommandContext) -> Result<String, String> {
    let mut script = cmd.run.clone();
    script = script.replace("{file}", &ctx.file);
    script = script.replace("{dir}", &ctx.dir);
    script = script.replace("{repo}", &ctx.repo.display().to_string());
    script = script.replace("{branch}", &ctx.branch.clone().unwrap_or_default());
    script = script.replace("{selection}", &ctx.file);

    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&script)
        .current_dir(&ctx.repo)
        .output()
        .map_err(|e| format!("no se pudo ejecutar: {e}"))?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).to_string();
        if s.is_empty() {
            Ok("(sin salida)".to_string())
        } else {
            Ok(s.trim_end_matches('\n').to_string())
        }
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim_end_matches('\n').to_string())
    }
}

/// Resolved command with parsed key.
#[derive(Clone)]
pub struct ResolvedCommand {
    pub key: crate::keys::KeyChord,
    pub key_str: String,
    pub label: String,
    pub run: String,
    pub section: crate::app::Section,
}

impl ResolvedCommand {
    pub fn from_def(def: &CommandDef, section: crate::app::Section) -> Result<Self, String> {
        let key = def.key.parse::<crate::keys::KeyChord>().map_err(|e| e.to_string())?;
        Ok(Self {
            key,
            key_str: def.key.clone(),
            label: def.label.clone(),
            run: def.run.clone(),
            section,
        })
    }
}

/// Collect all resolved commands from config.
pub fn collect_commands(config: &Config) -> (Vec<ResolvedCommand>, Vec<String>) {
    let mut cmds = Vec::new();
    let mut errors = Vec::new();
    let sections = [
        (crate::app::Section::Files, &config.section.files),
        (crate::app::Section::Git, &config.section.git),
        (crate::app::Section::Files, &config.section.diff), // diff commands shown in files
        (crate::app::Section::History, &config.section.history),
    ];
    for (section, sc) in &sections {
        for def in &sc.commands {
            match ResolvedCommand::from_def(def, *section) {
                Ok(rc) => cmds.push(rc),
                Err(e) => errors.push(format!("{}: {e}", def.label)),
            }
        }
    }
    (cmds, errors)
}
