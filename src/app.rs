//! Application state. Pure: no IO, no terminal.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::config;
use crate::fs::{self, DirListing};
use crate::jobs::{Job, JobRunner, JobResult};
use crate::git;
use crate::theme::Theme;
use ratatui::text::Line;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Files,
    Git,
    History,
}

impl Section {
    pub fn next(self) -> Self {
        match self {
            Section::Files => Section::Git,
            Section::Git => Section::History,
            Section::History => Section::Files,
        }
    }
    pub fn prev(self) -> Self {
        match self {
            Section::Files => Section::History,
            Section::Git => Section::Files,
            Section::History => Section::Git,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Section::Files => "archivos",
            Section::Git => "git",
            Section::History => "historial",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Browse,
    Preview,
    Diff,
}

#[derive(Clone)]
pub struct Node {
    pub depth: u8,
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
}

pub enum Preview {
    Text {
        path: PathBuf,
        lines: Vec<Line<'static>>,
    },
    Binary {
        path: PathBuf,
    },
    TooLarge {
        path: PathBuf,
        size: u64,
    },
    Error {
        path: PathBuf,
        msg: String,
    },
}

#[derive(Clone, Debug)]
pub struct DiffDoc {
    pub path: std::path::PathBuf,
    pub staged: bool,
    pub hunks: Vec<Hunk>,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug)]
pub enum DiffLine {
    Context { old: u32, new: u32, text: String },
    Add { new: u32, text: String },
    Del { old: u32, text: String },
    NoNewline,
}

pub struct App {
    pub root: PathBuf,
    pub git_root: Option<PathBuf>,
    pub config: config::Config,
    pub commands: Vec<config::ResolvedCommand>,
    pub config_errors: Vec<String>,
    pub section: Section,
    pub view: View,
    pub theme: Theme,
    pub dark: bool,
    pub truecolor: bool,
    pub no_color: bool,
    pub show_hidden: bool,
    pub show_ignored: bool,
    pub expanded: BTreeSet<PathBuf>,
    pub nodes: Vec<Node>,
    pub cursor: usize,
    pub preview: Option<Preview>,
    pub preview_scroll: usize,
    pub trace_frame: bool,
    pub trace_keys: bool,
    pub last_frame_ms: f32,
    pub quit: bool,
    pub status_msg: Option<String>,
    pub dir_cache: HashMap<PathBuf, DirListing>,
    pub branch: Option<String>,
    // M2
    pub jobs: JobRunner,
    pub changes: Vec<crate::git::porcelain::Change>,
    pub change_cursor: usize,
    pub modal_open: bool,
    pub modal_t: f32,
    pub diff_doc: Option<DiffDoc>,
    pub diff_scroll: usize,
    pub log_entries: Vec<crate::git::LogEntry>,
    pub ahead: u32,
    pub behind: u32,
    pub has_upstream: bool,
    pub git_error: Option<String>,
    // M3
    pub palette_open: bool,
    pub palette_cursor: usize,
    pub changes_key: Option<crate::keys::KeyChord>,
    // M4
    pub commit_mode: bool,
    pub commit_input: String,
    pub commit_error: Option<String>,
}

impl App {
    pub fn new(root: PathBuf, config: config::Config) -> Self {
        let truecolor = crate::term::truecolor_supported();
        let no_color = crate::term::no_color();
        let dark = match config.ui.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => true,
        };
        let git_root = git::repo_root(&root);
        let branch = git_root.as_ref().and_then(|r| git::branch(r));
        let (commands, config_errors) = config::collect_commands(&config);
        let changes_key = config.keys.changes.as_ref().and_then(|s| s.parse().ok());
        let jobs = JobRunner::new();
        let mut app = Self {
            root: root.clone(),
            git_root: git_root.clone(),
            config,
            commands,
            config_errors,
            section: Section::Files,
            view: View::Browse,
            theme: Theme::for_mode(dark, truecolor, no_color),
            dark,
            truecolor,
            no_color,
            show_hidden: false,
            show_ignored: false,
            expanded: BTreeSet::new(),
            nodes: Vec::new(),
            cursor: 0,
            preview: None,
            preview_scroll: 0,
            trace_frame: false,
            trace_keys: false,
            last_frame_ms: 0.0,
            quit: false,
            status_msg: None,
            dir_cache: HashMap::new(),
            branch,
            jobs,
            changes: Vec::new(),
            change_cursor: 0,
            modal_open: false,
            modal_t: 0.0,
            diff_doc: None,
            diff_scroll: 0,
            log_entries: Vec::new(),
            ahead: 0,
            behind: 0,
            has_upstream: false,
            git_error: None,
            palette_open: false,
            palette_cursor: 0,
            changes_key,
            commit_mode: false,
            commit_input: String::new(),
            commit_error: None,
        };
        app.expanded.insert(app.root.clone());
        app.rebuild_nodes();
        if !app.config_errors.is_empty() {
            app.status_msg = Some(format!("config: {}", app.config_errors.join("; ")));
        }
        // kick off git reads if repo
        if let Some(gr) = &app.git_root {
            let seq = app.jobs.bump();
            app.jobs.request(Job::Status { seq, root: gr.clone() });
            app.jobs.request(Job::Branch { seq, root: gr.clone() });
            app.jobs.request(Job::Divergence { seq, root: gr.clone() });
            app.jobs.request(Job::Log { seq, root: gr.clone(), limit: 200 });
        }
        app
    }

    pub fn rebuild_nodes(&mut self) {
        self.nodes.clear();
        self.walk(&self.root.clone(), 0);
    }

    fn walk(&mut self, dir: &Path, depth: u8) {
        if depth > 0 && !self.expanded.contains(dir) {
            return;
        }
        if depth > 0 {
            // only list if cached or fetch
            if !self.dir_cache.contains_key(dir) {
                match fs::list_dir(dir, self.show_hidden, self.show_ignored) {
                    Ok(listing) => {
                        self.dir_cache.insert(dir.to_path_buf(), listing);
                    }
                    Err(_) => return,
                }
            }
        } else {
            // root: always load
            if !self.dir_cache.contains_key(dir) {
                if let Ok(listing) = fs::list_dir(dir, self.show_hidden, self.show_ignored) {
                    self.dir_cache.insert(dir.to_path_buf(), listing);
                } else {
                    return;
                }
            }
        }
        let listing = self.dir_cache.get(dir).cloned();
        let Some(listing) = listing else { return };
        for entry in listing.entries {
            self.nodes.push(Node {
                depth,
                name: entry.name,
                path: entry.path.clone(),
                is_dir: entry.is_dir,
                is_symlink: entry.is_symlink,
                size: entry.size,
            });
            if entry.is_dir && self.expanded.contains(&entry.path) {
                self.walk(&entry.path, depth + 1);
            }
        }
    }

    pub fn current(&self) -> Option<&Node> {
        self.nodes.get(self.cursor)
    }

    pub fn move_cursor(&mut self, delta: i32) {
        if self.nodes.is_empty() {
            return;
        }
        let next = self.cursor as i32 + delta;
        self.cursor = next.clamp(0, self.nodes.len() as i32 - 1) as usize;
    }

    pub fn toggle_expand(&mut self) {
        let Some(node) = self.nodes.get(self.cursor) else { return };
        if !node.is_dir {
            return;
        }
        let path = node.path.clone();
        if self.expanded.contains(&path) {
            self.expanded.remove(&path);
        } else {
            self.expanded.insert(path);
        }
        self.rebuild_nodes();
        // keep cursor in range
        if self.cursor >= self.nodes.len() && !self.nodes.is_empty() {
            self.cursor = self.nodes.len() - 1;
        }
    }

    pub fn open_current(&mut self) {
        let Some(node) = self.nodes.get(self.cursor) else { return };
        if node.is_dir {
            self.toggle_expand();
            return;
        }
        let path = node.path.clone();
        let size = node.size;
        if size > 512 * 1024 {
            self.preview = Some(Preview::TooLarge { path, size });
            self.view = View::Preview;
            self.preview_scroll = 0;
            return;
        }
        if fs::is_binary(&path) {
            self.preview = Some(Preview::Binary { path });
            self.view = View::Preview;
            self.preview_scroll = 0;
            return;
        }
        match fs::read_preview(&path, 512 * 1024) {
            Ok(content) => {
                let lines = highlight(&path, &content);
                self.preview = Some(Preview::Text { path, lines });
                self.view = View::Preview;
                self.preview_scroll = 0;
            }
            Err(e) => {
                self.preview = Some(Preview::Error {
                    path,
                    msg: e.to_string(),
                });
                self.view = View::Preview;
                self.preview_scroll = 0;
            }
        }
    }

    pub fn close_preview(&mut self) {
        self.preview = None;
        self.view = View::Browse;
        self.preview_scroll = 0;
    }

    pub fn refresh(&mut self) {
        self.dir_cache.clear();
        self.rebuild_nodes();
        self.status_msg = Some("refrescado".to_string());
    }

    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.refresh();
    }

    pub fn toggle_ignored(&mut self) {
        self.show_ignored = !self.show_ignored;
        self.refresh();
    }

    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        self.theme = Theme::for_mode(self.dark, self.truecolor, self.no_color);
    }

    pub fn tick(&mut self) {
        let target = if self.modal_open { 1.0 } else { 0.0 };
        let step = 0.25;
        if (self.modal_t - target).abs() <= step {
            self.modal_t = target;
        } else if self.modal_t < target {
            self.modal_t += step;
        } else {
            self.modal_t -= step;
        }
    }

    pub fn poll_jobs(&mut self) {
        while let Some(res) = self.jobs.poll() {
            match res {
                JobResult::Status { seq, changes, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    self.changes = changes;
                    self.change_cursor = 0;
                    self.git_error = error;
                }
                JobResult::Diff { seq, path, staged, doc, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    if let Some(e) = error {
                        self.status_msg = Some(format!("diff: {e}"));
                    } else {
                        self.diff_doc = doc;
                        self.diff_scroll = 0;
                        let _ = (path, staged);
                    }
                }
                JobResult::Log { seq, entries, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    self.log_entries = entries;
                    if let Some(e) = error {
                        self.status_msg = Some(format!("log: {e}"));
                    }
                }
                JobResult::Branch { seq, name } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    self.branch = name;
                }
                JobResult::Divergence { seq, ahead, behind, has_upstream } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    self.ahead = ahead;
                    self.behind = behind;
                    self.has_upstream = has_upstream;
                }
                JobResult::Stage { seq, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    if let Some(e) = error {
                        self.status_msg = Some(format!("stage: {e}"));
                    } else {
                        self.status_msg = Some("staged".to_string());
                        if let Some(gr) = &self.git_root {
                            let s = self.jobs.bump();
                            self.jobs.request(Job::Status { seq: s, root: gr.clone() });
                        }
                    }
                }
                JobResult::Unstage { seq, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    if let Some(e) = error {
                        self.status_msg = Some(format!("unstage: {e}"));
                    } else {
                        self.status_msg = Some("unstaged".to_string());
                        if let Some(gr) = &self.git_root {
                            let s = self.jobs.bump();
                            self.jobs.request(Job::Status { seq: s, root: gr.clone() });
                        }
                    }
                }
                JobResult::Commit { seq, message, error } => {
                    if seq != self.jobs.generation {
                        continue;
                    }
                    if let Some(e) = error {
                        self.commit_error = Some(e);
                        self.status_msg = Some("commit falló".to_string());
                    } else {
                        self.status_msg = Some(format!("committed: {message}"));
                        self.commit_mode = false;
                        self.commit_input.clear();
                        self.commit_error = None;
                        if let Some(gr) = &self.git_root {
                            let s = self.jobs.bump();
                            self.jobs.request(Job::Status { seq: s, root: gr.clone() });
                            self.jobs.request(Job::Log { seq: s, root: gr.clone(), limit: 200 });
                            self.jobs.request(Job::Divergence { seq: s, root: gr.clone() });
                        }
                    }
                }
            }
        }
    }

    pub fn toggle_modal(&mut self) {
        self.modal_open = !self.modal_open;
        if self.modal_open && self.changes.is_empty() && self.git_root.is_some() {
            // ensure status fetched
            if let Some(gr) = &self.git_root {
                let seq = self.jobs.generation;
                self.jobs.request(Job::Status { seq, root: gr.clone() });
            }
        }
    }

    pub fn stage_current(&mut self) {
        if let Some(c) = self.changes.get(self.change_cursor) {
            let path = c.path.clone();
            if let Some(gr) = &self.git_root {
                let seq = self.jobs.bump();
                self.jobs.request(Job::Stage { seq, root: gr.clone(), path: Some(path) });
            }
        }
    }

    pub fn unstage_current(&mut self) {
        if let Some(c) = self.changes.get(self.change_cursor) {
            let path = c.path.clone();
            if let Some(gr) = &self.git_root {
                let seq = self.jobs.bump();
                self.jobs.request(Job::Unstage { seq, root: gr.clone(), path: Some(path) });
            }
        }
    }

    pub fn start_commit(&mut self) {
        self.commit_mode = true;
        self.commit_input.clear();
        self.commit_error = None;
    }

    pub fn cancel_commit(&mut self) {
        self.commit_mode = false;
        self.commit_input.clear();
        self.commit_error = None;
    }

    pub fn submit_commit(&mut self) {
        if self.commit_input.trim().is_empty() {
            self.commit_error = Some("mensaje vacío".to_string());
            return;
        }
        if let Some(gr) = &self.git_root {
            let seq = self.jobs.bump();
            self.jobs.request(Job::Commit {
                seq,
                root: gr.clone(),
                message: self.commit_input.clone(),
            });
        }
    }

    pub fn open_change(&mut self) {
        let Some(c) = self.changes.get(self.change_cursor) else { return };
        let path = c.path.clone();
        let staged = c.staged;
        self.modal_open = false;
        self.modal_t = 0.0;
        self.view = View::Diff;
        self.diff_scroll = 0;
        self.diff_doc = None;
        if let Some(gr) = &self.git_root {
            let seq = self.jobs.generation;
            self.jobs.request(Job::Diff {
                seq,
                root: gr.clone(),
                path,
                staged,
            });
        }
    }

    pub fn on_key(&mut self, key: ratatui::crossterm::event::KeyEvent) {
        use ratatui::crossterm::event::{KeyCode, KeyModifiers};
        let code = key.code;
        let mods = key.modifiers;
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        let shift = mods.contains(KeyModifiers::SHIFT);

        // commit mode: captura de texto
        if self.commit_mode {
            match code {
                KeyCode::Esc => self.cancel_commit(),
                KeyCode::Enter => self.submit_commit(),
                KeyCode::Backspace => {
                    self.commit_input.pop();
                }
                KeyCode::Char(c) => {
                    self.commit_input.push(c);
                }
                _ => {}
            }
            return;
        }

        // global
        match code {
            KeyCode::Char('c') if ctrl => {
                self.quit = true;
                return;
            }
            KeyCode::Char('q') => {
                self.quit = true;
                return;
            }
            KeyCode::Tab => {
                self.section = self.section.next();
                return;
            }
            KeyCode::BackTab => {
                self.section = self.section.prev();
                return;
            }
            KeyCode::Char('1') => {
                self.section = Section::Files;
                return;
            }
            KeyCode::Char('2') => {
                self.section = Section::Git;
                return;
            }
            KeyCode::Char('3') => {
                self.section = Section::History;
                return;
            }
            KeyCode::Char('t') => {
                self.toggle_theme();
                return;
            }
            KeyCode::Char('r') => {
                self.refresh();
                return;
            }
            KeyCode::Char('.') => {
                if self.section == Section::Files {
                    self.toggle_hidden();
                }
                return;
            }
            KeyCode::Char('i') => {
                if self.section == Section::Files {
                    self.toggle_ignored();
                }
                return;
            }
            KeyCode::Char('F') if ctrl && shift => {
                self.trace_frame = !self.trace_frame;
                return;
            }
            KeyCode::Char('K') if ctrl && shift => {
                self.trace_keys = !self.trace_keys;
                return;
            }
            _ => {}
        }

        // Ctrl+K → paleta de comandos
        if code == KeyCode::Char('k') && ctrl {
            self.palette_open = !self.palette_open;
            self.palette_cursor = 0;
            return;
        }

        // Ctrl+Shift+G (o Ctrl+G fallback o changes_key) → modal de cambios
        let changes_triggered = (code == KeyCode::Char('G') && ctrl)
            || (code == KeyCode::Char('g') && ctrl && shift)
            || (code == KeyCode::Char('g') && ctrl)
            || self.changes_key.map_or(false, |k| k.matches(code, mods));
        if changes_triggered {
            self.toggle_modal();
            return;
        }

        // paleta abierta: navegación propia
        if self.palette_open {
            let items = self.palette_items();
            match code {
                KeyCode::Esc => self.palette_open = false,
                KeyCode::Up | KeyCode::Char('k') => {
                    if self.palette_cursor > 0 {
                        self.palette_cursor -= 1;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if !items.is_empty() && self.palette_cursor < items.len() - 1 {
                        self.palette_cursor += 1;
                    }
                }
                KeyCode::Enter => {
                    self.run_palette_item();
                    self.palette_open = false;
                }
                _ => {}
            }
            return;
        }

        // comando personalizado por tecla
        let matched: Option<config::ResolvedCommand> = self
            .commands
            .iter()
            .find(|c| c.section == self.section && c.key.matches(code, mods))
            .cloned();
        if let Some(cmd) = matched {
            self.execute_command(&cmd);
            return;
        }

        // modal abierto: navegación propia
        if self.modal_open {
            match code {
                KeyCode::Esc => self.modal_open = false,
                KeyCode::Up | KeyCode::Char('k') => {
                    if self.change_cursor > 0 {
                        self.change_cursor -= 1;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if !self.changes.is_empty() && self.change_cursor < self.changes.len() - 1 {
                        self.change_cursor += 1;
                    }
                }
                KeyCode::Enter => self.open_change(),
                KeyCode::Char('s') => self.stage_current(),
                KeyCode::Char('u') => self.unstage_current(),
                KeyCode::Char('c') => self.start_commit(),
                _ => {}
            }
            return;
        }

        // view-specific
        match self.view {
            View::Preview => match code {
                KeyCode::Esc | KeyCode::Char('q') => self.close_preview(),
                KeyCode::Up | KeyCode::Char('k') => {
                    self.preview_scroll = self.preview_scroll.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.preview_scroll = self.preview_scroll.saturating_add(1)
                }
                KeyCode::PageUp => {
                    self.preview_scroll = self.preview_scroll.saturating_sub(10)
                }
                KeyCode::PageDown => {
                    self.preview_scroll = self.preview_scroll.saturating_add(10)
                }
                _ => {}
            },
            View::Diff => match code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.view = View::Browse;
                    self.diff_doc = None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.diff_scroll = self.diff_scroll.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.diff_scroll = self.diff_scroll.saturating_add(1)
                }
                KeyCode::PageUp => {
                    self.diff_scroll = self.diff_scroll.saturating_sub(10)
                }
                KeyCode::PageDown => {
                    self.diff_scroll = self.diff_scroll.saturating_add(10)
                }
                _ => {}
            },
            View::Browse => {
                if self.section != Section::Files {
                    return;
                }
                match code {
                    KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
                    KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
                    KeyCode::Enter | KeyCode::Right => self.open_current(),
                    KeyCode::Left | KeyCode::Esc => {
                        if let Some(n) = self.nodes.get(self.cursor) {
                            if n.is_dir && self.expanded.contains(&n.path) {
                                self.toggle_expand();
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    pub fn palette_items(&self) -> Vec<String> {
        self.commands
            .iter()
            .filter(|c| c.section == self.section)
            .map(|c| format!("{}  {}", c.key_str, c.label))
            .collect()
    }

    pub fn run_palette_item(&mut self) {
        let items: Vec<config::ResolvedCommand> = self
            .commands
            .iter()
            .filter(|c| c.section == self.section)
            .cloned()
            .collect();
        if let Some(cmd) = items.get(self.palette_cursor) {
            self.execute_command(cmd);
        }
    }

    pub fn execute_command(&mut self, cmd: &config::ResolvedCommand) {
        let ctx = config::CommandContext {
            file: self
                .current()
                .map(|n| n.path.display().to_string())
                .unwrap_or_default(),
            dir: self
                .current()
                .and_then(|n| n.path.parent())
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            repo: self.root.clone(),
            branch: self.branch.clone(),
        };
        match config::run_command(
            &config::CommandDef {
                key: cmd.key_str.clone(),
                label: cmd.label.clone(),
                run: cmd.run.clone(),
            },
            &ctx,
        ) {
            Ok(out) => self.status_msg = Some(out),
            Err(e) => self.status_msg = Some(format!("error: {e}")),
        }
    }
}

fn highlight(path: &Path, content: &str) -> Vec<Line<'static>> {
    use ratatui::style::{Color, Style};
    use ratatui::text::{Line, Span};
    use syntect::easy::HighlightLines;
    use syntect::highlighting::ThemeSet;
    use syntect::parsing::SyntaxSet;

    static PS: std::sync::OnceLock<SyntaxSet> = std::sync::OnceLock::new();
    static TS: std::sync::OnceLock<ThemeSet> = std::sync::OnceLock::new();
    let ps = PS.get_or_init(SyntaxSet::load_defaults_newlines);
    let ts = TS.get_or_init(ThemeSet::load_defaults);

    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let syntax = ps
        .find_syntax_by_extension(ext)
        .or_else(|| ps.find_syntax_by_first_line(content.lines().next().unwrap_or("")))
        .unwrap_or_else(|| ps.find_syntax_plain_text());

    let theme_name = "base16-ocean.dark";
    let theme = &ts.themes[theme_name];
    let mut h = HighlightLines::new(syntax, theme);

    let mut out = Vec::new();
    for line in content.lines() {
        let ranges = h.highlight_line(line, ps).unwrap_or_default();
        let mut spans = Vec::new();
        for (style, text) in ranges {
            let fg = Color::Rgb(style.foreground.r, style.foreground.g, style.foreground.b);
            spans.push(Span::styled(text.to_string(), Style::new().fg(fg)));
        }
        if spans.is_empty() {
            spans.push(Span::raw(String::new()));
        }
        out.push(Line::from(spans));
    }
    if out.is_empty() {
        out.push(Line::from(Span::raw(String::new())));
    }
    out
}
