//! Rendering. No IO.


use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::app::{App, Preview, Section, View};
use crate::theme::Theme;

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let t = app.theme;
    let mode = LayoutMode::for_width(area.width);

    let chunks = Layout::vertical([
        Constraint::Length(1), // topbar
        Constraint::Length(1), // tabs
        Constraint::Length(1), // rule
        Constraint::Min(0),    // body
        Constraint::Length(1), // meta
        Constraint::Length(1), // keys
    ])
    .split(area);

    draw_topbar(frame, chunks[0], app, &t);
    draw_tabs(frame, chunks[1], app, &t);
    draw_rule(frame, chunks[2], app, &t, mode);

    if app.view == View::Diff {
        draw_diff(frame, chunks[3], app, &t);
    } else {
        match app.section {
            Section::Files => draw_files(frame, chunks[3], app, &t, mode),
            Section::Git => draw_git(frame, chunks[3], app, &t),
            Section::History => draw_history(frame, chunks[3], app, &t),
        }
    }

    draw_meta(frame, chunks[4], app, &t);
    draw_keys(frame, chunks[5], app, &t);

    if app.modal_open || app.modal_t > 0.0 {
        draw_modal(frame, area, app, &t);
    }
    if app.commit_mode {
        draw_commit(frame, area, app, &t);
    }
    if app.palette_open {
        draw_palette(frame, area, app, &t);
    }
    if app.trace_frame {
        draw_trace(frame, area, app);
    }
    if let Some(msg) = &app.status_msg {
        // ephemeral; cleared by caller not needed here
        let _ = msg;
    }
}

#[derive(Clone, Copy)]
enum LayoutMode {
    Wide,
    Medium,
    Narrow,
}

impl LayoutMode {
    fn for_width(w: u16) -> Self {
        if w >= 100 {
            LayoutMode::Wide
        } else if w >= 80 {
            LayoutMode::Medium
        } else {
            LayoutMode::Narrow
        }
    }
}

fn draw_topbar(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let mut left = vec![
        Span::styled("◆ mirador", Style::new().fg(t.accent).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::styled(app.root.display().to_string(), Style::new().fg(t.muted)),
    ];
    if let Some(b) = &app.branch {
        left.push(Span::raw("  "));
        left.push(Span::styled(
            format!("⎇ {b}"),
            Style::new().fg(t.text),
        ));
        if app.has_upstream {
            left.push(Span::raw("  "));
            left.push(Span::styled(
                format!("↑{} ↓{}", app.ahead, app.behind),
                Style::new().fg(t.muted),
            ));
        }
    }
    if app.git_root.is_none() {
        left.push(Span::raw("  "));
        left.push(Span::styled("(sin git)", Style::new().fg(t.dim)));
    }
    if let Some(e) = &app.git_error {
        left.push(Span::raw("  "));
        left.push(Span::styled(format!("! {e}"), Style::new().fg(t.del)));
    }
    let right = vec![Span::styled(
        if app.show_hidden { "ocultos: sí  " } else { "ocultos: no  " },
        Style::new().fg(t.dim),
    )];
    let line = justify(left, right, area.width);
    frame.render_widget(Paragraph::new(line).style(Style::new().bg(t.bg)), area);
}

fn draw_tabs(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let mut left = vec![Span::raw("  ")];
    for (i, section) in [Section::Files, Section::Git, Section::History].iter().enumerate() {
        if i > 0 {
            left.push(Span::raw("   "));
        }
        let label = section.label().to_uppercase();
        let style = if *section == app.section {
            Style::new().fg(t.text).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(t.dim)
        };
        left.push(Span::styled(label, style));
    }
    let right = vec![Span::styled("⌘k buscar   ? ayuda  ", Style::new().fg(t.dim))];
    let line = justify(left, right, area.width);
    frame.render_widget(Paragraph::new(line).style(Style::new().bg(t.bg)), area);
}

fn draw_rule(frame: &mut Frame, area: Rect, app: &App, t: &Theme, mode: LayoutMode) {
    let split: usize = match mode {
        LayoutMode::Wide => 44,
        _ => 0,
    };
    // accent under active tab: compute start/len from labels
    let (accent_start, accent_len) = tab_accent(app, area.width as usize);
    let width = area.width as usize;
    let mut spans = vec![
        Span::raw(" "),
        Span::styled("─".repeat(accent_start.saturating_sub(1)), Style::new().fg(t.line)),
        Span::styled("━".repeat(accent_len), Style::new().fg(t.accent)),
    ];
    if split > 0 {
        let used = accent_start + accent_len;
        spans.push(Span::styled(
            "─".repeat(split.saturating_sub(used)),
            Style::new().fg(t.line),
        ));
        spans.push(Span::styled("┬", Style::new().fg(t.line)));
        spans.push(Span::styled(
            "─".repeat(width.saturating_sub(split + 1)),
            Style::new().fg(t.line),
        ));
    } else {
        let used = accent_start + accent_len;
        spans.push(Span::styled(
            "─".repeat(width.saturating_sub(used + 1)),
            Style::new().fg(t.line),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::new().bg(t.bg)),
        area,
    );
}

fn tab_accent(app: &App, _width: usize) -> (usize, usize) {
    // labels: ARCHIVOS(8) + 3 spaces + GIT(3) + 3 spaces + HISTORIAL(9)
    // active tab start relative to the leading "  "
    let mut col = 2usize;
    for section in [Section::Files, Section::Git, Section::History] {
        let w = section.label().to_uppercase().chars().count();
        if section == app.section {
            return (col, w);
        }
        col += w + 3;
    }
    (2, 8)
}

fn draw_files(frame: &mut Frame, area: Rect, app: &App, t: &Theme, mode: LayoutMode) {
    match mode {
        LayoutMode::Wide => {
            let cols = Layout::horizontal([Constraint::Length(44), Constraint::Min(0)]).split(area);
            draw_tree(frame, cols[0], app, t);
            // vertical separator
            let sep = Block::default().borders(Borders::LEFT).border_style(Style::new().fg(t.line));
            let inner = sep.inner(cols[1]);
            frame.render_widget(sep, cols[1]);
            match app.view {
                View::Browse => draw_preview_placeholder(frame, inner, app, t),
                View::Preview => draw_preview(frame, inner, app, t),
                View::Diff => draw_diff(frame, inner, app, t),
            }
        }
        _ => {
            if app.view == View::Preview {
                draw_preview(frame, area, app, t);
            } else {
                draw_tree(frame, area, app, t);
            }
        }
    }
}

fn draw_tree(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let height = area.height as usize;
    let offset = if app.cursor >= height {
        app.cursor - height + 1
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, node) in app.nodes.iter().enumerate().skip(offset).take(height) {
        let selected = i == app.cursor;
        let icon = if node.is_symlink {
            "↪"
        } else if node.is_dir {
            if app.expanded.contains(&node.path) {
                "▾"
            } else {
                "▸"
            }
        } else {
            match node.path.extension().and_then(|e| e.to_str()) {
                Some("rs") => "\u{e7a8}",
                Some("toml") => "\u{e615}",
                Some("md") => "\u{f48a}",
                _ => "\u{f0f6}",
            }
        };
        let name_style = if node.is_dir {
            Style::new().fg(t.text).add_modifier(Modifier::BOLD)
        } else if selected {
            Style::new().fg(t.text)
        } else {
            Style::new().fg(t.muted)
        };
        let icon_color = if selected { t.accent } else { t.dim };
        let mut spans = vec![
            Span::styled(format!("{:width$}", "", width = node.depth as usize * 2), Style::new()),
            Span::styled(format!("{icon} "), Style::new().fg(icon_color)),
            Span::styled(node.name.clone(), name_style),
        ];
        if node.is_symlink {
            spans.push(Span::styled(" ↪", Style::new().fg(t.dim)));
        }
        let mut line = Line::from(spans);
        if selected {
            line = line.style(Style::new().bg(t.accent_bg));
        }
        lines.push(line);
    }
    frame.render_widget(Paragraph::new(lines).style(Style::new().bg(t.bg)), area);
}

fn draw_preview(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    match &app.preview {
        None => {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "  selecciona un archivo y pulsa Enter",
                    Style::new().fg(t.dim),
                )))
                .style(Style::new().bg(t.bg)),
                area,
            );
        }
        Some(Preview::Text { path, lines }) => {
            let height = area.height as usize;
            let offset = app.preview_scroll.min(lines.len().saturating_sub(1));
            let visible: Vec<Line> = lines
                .iter()
                .skip(offset)
                .take(height)
                .cloned()
                .collect();
            let block = Block::default()
                .title(Span::styled(
                    format!(" {} ", path.display()),
                    Style::new().fg(t.muted),
                ))
                .borders(Borders::NONE);
            frame.render_widget(
                Paragraph::new(visible)
                    .block(block)
                    .style(Style::new().bg(t.bg)),
                area,
            );
        }
        Some(Preview::Binary { path }) => {
            frame.render_widget(
                Paragraph::new(format!("  {} es binario", path.display()))
                    .style(Style::new().fg(t.warn).bg(t.bg)),
                area,
            );
        }
        Some(Preview::TooLarge { path, size }) => {
            frame.render_widget(
                Paragraph::new(format!(
                    "  {} demasiado grande ({} bytes). Pulsa e para abrir en editor.",
                    path.display(),
                    size
                ))
                .style(Style::new().fg(t.warn).bg(t.bg)),
                area,
            );
        }
        Some(Preview::Error { path, msg }) => {
            frame.render_widget(
                Paragraph::new(format!("  {}: {msg}", path.display()))
                    .style(Style::new().fg(t.del).bg(t.bg)),
                area,
            );
        }
    }
}

fn draw_preview_placeholder(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let msg = if let Some(n) = app.nodes.get(app.cursor) {
        format!("  {} — pulsa Enter para previsualizar", n.name)
    } else {
        "  (vacío)".to_string()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(msg, Style::new().fg(t.dim))))
            .style(Style::new().bg(t.bg)),
        area,
    );
}

fn draw_placeholder(frame: &mut Frame, area: Rect, msg: &str, t: &Theme) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!("  {msg}"),
            Style::new().fg(t.dim),
        )))
        .style(Style::new().bg(t.bg)),
        area,
    );
}

fn draw_meta(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let left = match (app.view, app.current()) {
        (View::Preview, _) => {
            if let Some(p) = &app.preview {
                match p {
                    Preview::Text { path, lines } => vec![
                        Span::raw("  "),
                        Span::styled(path.display().to_string(), Style::new().fg(t.text).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("  ·  {} líneas", lines.len()), Style::new().fg(t.muted)),
                    ],
                    Preview::Binary { path } => vec![
                        Span::raw("  "),
                        Span::styled(path.display().to_string(), Style::new().fg(t.text)),
                        Span::styled("  ·  binario", Style::new().fg(t.warn)),
                    ],
                    Preview::TooLarge { path, size } => vec![
                        Span::raw("  "),
                        Span::styled(path.display().to_string(), Style::new().fg(t.text)),
                        Span::styled(format!("  ·  {size} bytes"), Style::new().fg(t.warn)),
                    ],
                    Preview::Error { path, .. } => vec![
                        Span::raw("  "),
                        Span::styled(path.display().to_string(), Style::new().fg(t.del)),
                    ],
                }
            } else {
                vec![Span::raw("  (sin preview)")]
            }
        }
        (_, Some(n)) => {
            let kind = if n.is_dir { "dir" } else { "archivo" };
            let size = if n.is_dir {
                String::new()
            } else {
                format!("  ·  {} bytes", n.size)
            };
            vec![
                Span::raw("  "),
                Span::styled(n.name.clone(), Style::new().fg(t.text).add_modifier(Modifier::BOLD)),
                Span::styled(format!("  ·  {kind}{size}"), Style::new().fg(t.muted)),
            ]
        }
        _ => vec![Span::raw("  (vacío)")],
    };
    let right = vec![Span::styled(
        if app.show_ignored {
            "ignorados: sí  "
        } else {
            "ignorados: no  "
        },
        Style::new().fg(t.dim),
    )];
    let line = justify(left, right, area.width);
    frame.render_widget(
        Paragraph::new(line).style(Style::new().bg(t.panel).fg(t.muted)),
        area,
    );
}

fn draw_keys(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let pairs: &[(&str, &str)] = if app.modal_open {
        &[]
    } else {
        match (app.section, app.view) {
            (_, View::Diff) => &[("↑↓", "scroll"), ("PgUp/PgDn", "página"), ("Esc", "volver")],
            (Section::Files, View::Preview) => &[("↑↓", "scroll"), ("PgUp/PgDn", "página"), ("Esc", "volver")],
            (Section::Files, View::Browse) => &[
                ("↵", "abrir"),
                ("→←", "expandir"),
                (".", "ocultos"),
                ("i", "ignorados"),
                ("r", "refrescar"),
            ],
            (Section::Git, _) => &[("↵", "ver diff"), ("r", "refrescar")],
            (Section::History, _) => &[("r", "refrescar")],
        }
    };
    let mut left = vec![Span::raw("  ")];
    for (key, label) in pairs {
        left.push(key_span(key, t));
        left.push(Span::styled(format!(" {label}   "), Style::new().fg(t.muted)));
    }
    let right = vec![Span::styled("Ctrl+K paleta  q salir  ", Style::new().fg(t.dim))];
    let line = justify(left, right, area.width);
    frame.render_widget(
        Paragraph::new(line).style(Style::new().bg(t.panel).fg(t.muted)),
        area,
    );
}

fn draw_git(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    if app.git_root.is_none() {
        frame.render_widget(
            Paragraph::new("  no es un repositorio git").style(Style::new().fg(t.dim).bg(t.bg)),
            area,
        );
        return;
    }
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();

    let groups: [(&str, Vec<&crate::git::porcelain::Change>); 3] = [
        ("en stage", app.changes.iter().filter(|c| c.staged).collect()),
        ("sin stage", app.changes.iter().filter(|c| !c.staged && c.worktree_changed && c.kind != crate::git::porcelain::ChangeKind::Untracked).collect()),
        ("sin seguimiento", app.changes.iter().filter(|c| c.kind == crate::git::porcelain::ChangeKind::Untracked).collect()),
    ];

    for (title, items) in &groups {
        if items.is_empty() {
            continue;
        }
        lines.push(Line::from(Span::styled(
            format!("  {title} · {}", items.len()),
            Style::new().fg(t.dim),
        )));
        for c in items {
            let mark = match c.kind {
                crate::git::porcelain::ChangeKind::Added => "A",
                crate::git::porcelain::ChangeKind::Modified => "M",
                crate::git::porcelain::ChangeKind::Deleted => "D",
                crate::git::porcelain::ChangeKind::Renamed => "R",
                crate::git::porcelain::ChangeKind::Copied => "C",
                crate::git::porcelain::ChangeKind::TypeChanged => "T",
                crate::git::porcelain::ChangeKind::Untracked => "?",
                crate::git::porcelain::ChangeKind::Conflicted => "U",
                crate::git::porcelain::ChangeKind::Ignored => "!",
            };
            let color = match c.kind {
                crate::git::porcelain::ChangeKind::Added | crate::git::porcelain::ChangeKind::Untracked => t.add,
                crate::git::porcelain::ChangeKind::Deleted => t.del,
                _ => t.warn,
            };
            let stat = c
                .stat
                .map(|(a, d)| format!("  +{a} −{d}"))
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!("{mark} "), Style::new().fg(color).add_modifier(Modifier::BOLD)),
                Span::styled(c.path.display().to_string(), Style::new().fg(t.text)),
                Span::styled(stat, Style::new().fg(t.muted)),
            ]));
        }
        lines.push(Line::from(""));
    }

    if lines.is_empty() {
        lines.push(Line::from(Span::styled("  sin cambios", Style::new().fg(t.dim))));
    }

    // cap to visible height
    let visible: Vec<Line> = lines.into_iter().take(height).collect();
    frame.render_widget(Paragraph::new(visible).style(Style::new().bg(t.bg)), area);
}

fn draw_history(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    if app.git_root.is_none() {
        frame.render_widget(
            Paragraph::new("  no es un repositorio git").style(Style::new().fg(t.dim).bg(t.bg)),
            area,
        );
        return;
    }
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    for e in &app.log_entries {
        lines.push(Line::from(vec![
            Span::styled(format!("  {} ", e.short), Style::new().fg(t.accent)),
            Span::styled(e.subject.clone(), Style::new().fg(t.text)),
        ]));
        lines.push(Line::from(vec![
            Span::styled(format!("       {} · {}", e.author, e.date), Style::new().fg(t.dim)),
        ]));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("  cargando…", Style::new().fg(t.dim))));
    }
    let visible: Vec<Line> = lines.into_iter().take(height).collect();
    frame.render_widget(Paragraph::new(visible).style(Style::new().bg(t.bg)), area);
}

fn draw_diff(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    let Some(doc) = &app.diff_doc else {
        frame.render_widget(
            Paragraph::new("  cargando diff…").style(Style::new().fg(t.dim).bg(t.bg)),
            area,
        );
        return;
    };
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    // header
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(doc.path.display().to_string(), Style::new().fg(t.text).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::styled(
            if doc.staged { "en stage" } else { "sin stage" },
            Style::new().fg(t.dim),
        ),
    ]));
    lines.push(Line::from(""));

    for hunk in &doc.hunks {
        lines.push(Line::from(Span::styled(
            format!("  {}", hunk.header),
            Style::new().fg(t.dim).bg(rgb_color(0x10, 0x17, 0x20)),
        )));
        for dl in &hunk.lines {
            match dl {
                crate::app::DiffLine::Context { old, new, text } => {
                    lines.push(Line::from(vec![
                        Span::styled(format!("{old:>4} {new:>4}  ", ), Style::new().fg(t.dim)),
                        Span::styled(text.clone(), Style::new().fg(t.code.plain)),
                    ]));
                }
                crate::app::DiffLine::Add { new, text } => {
                    lines.push(Line::from(vec![
                        Span::styled(format!("     {new:>4} + ", ), Style::new().fg(t.add)),
                        Span::styled(text.clone(), Style::new().fg(t.code.plain)),
                    ])
                    .style(Style::new().bg(rgb_color(0x0e, 0x1a, 0x14))));
                }
                crate::app::DiffLine::Del { old, text } => {
                    lines.push(Line::from(vec![
                        Span::styled(format!("{old:>4}      − ", ), Style::new().fg(t.del)),
                        Span::styled(text.clone(), Style::new().fg(t.code.plain)),
                    ])
                    .style(Style::new().bg(rgb_color(0x1c, 0x12, 0x13))));
                }
                crate::app::DiffLine::NoNewline => {
                    lines.push(Line::from(Span::styled(
                        "  \\ No newline at end of file",
                        Style::new().fg(t.warn),
                    )));
                }
            }
        }
    }
    if doc.truncated {
        lines.push(Line::from(Span::styled("  … (truncado)", Style::new().fg(t.warn))));
    }
    if doc.hunks.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (sin diff: archivo nuevo o sin cambios)",
            Style::new().fg(t.dim),
        )));
    }

    let visible: Vec<Line> = lines.into_iter().skip(app.diff_scroll).take(height).collect();
    frame.render_widget(Paragraph::new(visible).style(Style::new().bg(t.bg)), area);
}

fn rgb_color(r: u8, g: u8, b: u8) -> ratatui::style::Color {
    ratatui::style::Color::Rgb(r, g, b)
}

fn draw_modal(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    use ratatui::widgets::Clear;
    let ease = if app.modal_t > 0.0 { app.modal_t } else { 1.0 };
    let h = (14.0 * ease).max(3.0) as u16;
    let w = ((area.width as f32 * 0.55).max(40.0).min(70.0)) as u16;
    let modal_area = centered(area, w, h);

    frame.render_widget(Clear, modal_area);
    let block = ratatui::widgets::Block::default()
        .borders(ratatui::widgets::Borders::ALL)
        .border_set(ratatui::symbols::border::ROUNDED)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    if inner.height == 0 {
        return;
    }

    let rows = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(inner);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::raw(" "),
        Span::styled("Cambios", Style::new().fg(t.text).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::styled(format!("{} archivos", app.changes.len()), Style::new().fg(t.muted)),
        Span::raw("  "),
        Span::styled(format!("+{}", app.changes.iter().filter_map(|c| c.stat.map(|s| s.0)).sum::<u32>()), Style::new().fg(t.add)),
        Span::raw(" "),
        Span::styled(format!("-{}", app.changes.iter().filter_map(|c| c.stat.map(|s| s.1)).sum::<u32>()), Style::new().fg(t.del)),
    ]));
    lines.push(Line::from(""));

    let mut group: Option<&str> = None;
    for (i, c) in app.changes.iter().enumerate() {
        let g = if c.staged {
            "en stage"
        } else if c.kind == crate::git::porcelain::ChangeKind::Untracked {
            "sin seguimiento"
        } else {
            "sin stage"
        };
        if group != Some(g) {
            group = Some(g);
            lines.push(Line::from(Span::styled(
                format!("  {g}"),
                Style::new().fg(t.dim),
            )));
        }
        let mark = match c.kind {
            crate::git::porcelain::ChangeKind::Added => "A",
            crate::git::porcelain::ChangeKind::Modified => "M",
            crate::git::porcelain::ChangeKind::Deleted => "D",
            crate::git::porcelain::ChangeKind::Renamed => "R",
            crate::git::porcelain::ChangeKind::Untracked => "?",
            crate::git::porcelain::ChangeKind::Conflicted => "U",
            _ => "·",
        };
        let color = match c.kind {
            crate::git::porcelain::ChangeKind::Added | crate::git::porcelain::ChangeKind::Untracked => t.add,
            crate::git::porcelain::ChangeKind::Deleted => t.del,
            _ => t.warn,
        };
        let stat = c.stat.map(|(a, d)| format!("+{a} −{d}")).unwrap_or_default();
        let line = Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("{mark} "), Style::new().fg(color).add_modifier(Modifier::BOLD)),
            Span::styled(c.path.display().to_string(), Style::new().fg(t.text)),
            Span::raw("  "),
            Span::styled(stat, Style::new().fg(t.muted)),
        ]);
        let style = if i == app.change_cursor {
            Style::new().bg(t.accent_bg)
        } else {
            Style::new().bg(t.panel)
        };
        lines.push(line.style(style));
    }

    if app.changes.is_empty() {
        lines.push(Line::from(Span::styled("  sin cambios", Style::new().fg(t.dim))));
    }

    let visible: Vec<Line> = lines.into_iter().take(inner.height.saturating_sub(1) as usize).collect();
    frame.render_widget(Paragraph::new(visible).style(Style::new().bg(t.panel)), rows[0]);

    let foot = Line::from(vec![
        Span::raw(" "),
        key_span("↑↓", t),
        Span::styled(" mover   ", Style::new().fg(t.muted)),
        key_span("↵", t),
        Span::styled(" diff   ", Style::new().fg(t.muted)),
        key_span("s", t),
        Span::styled(" stage   ", Style::new().fg(t.muted)),
        key_span("u", t),
        Span::styled(" unstage   ", Style::new().fg(t.muted)),
        key_span("c", t),
        Span::styled(" commit", Style::new().fg(t.muted)),
    ]);
    frame.render_widget(Paragraph::new(foot).style(Style::new().bg(t.panel)), rows[1]);
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    cell
}

fn draw_palette(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    use ratatui::widgets::Clear;
    let w = 60u16.min(area.width);
    let h = (app.palette_items().len() as u16 + 4).min(area.height).max(6);
    let modal_area = centered(area, w, h);

    frame.render_widget(Clear, modal_area);
    let block = ratatui::widgets::Block::default()
        .borders(ratatui::widgets::Borders::ALL)
        .border_set(ratatui::symbols::border::ROUNDED)
        .border_style(Style::new().fg(t.line))
        .title(Span::styled(" Paleta de comandos ", Style::new().fg(t.accent).add_modifier(Modifier::BOLD)))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    if inner.height == 0 {
        return;
    }

    let items = app.palette_items();
    let mut lines: Vec<Line> = Vec::new();
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  sin comandos para esta sección",
            Style::new().fg(t.dim),
        )));
    } else {
        for (i, item) in items.iter().enumerate() {
            let style = if i == app.palette_cursor {
                Style::new().fg(t.text).bg(t.accent_bg)
            } else {
                Style::new().fg(t.muted).bg(t.panel)
            };
            lines.push(Line::from(Span::styled(format!("  {item}"), style)));
        }
    }
    let visible: Vec<Line> = lines.into_iter().take(inner.height as usize).collect();
    frame.render_widget(Paragraph::new(visible).style(Style::new().bg(t.panel)), inner);
}

fn draw_commit(frame: &mut Frame, area: Rect, app: &App, t: &Theme) {
    use ratatui::widgets::Clear;
    let w = 60u16.min(area.width);
    let h = 6u16.min(area.height);
    let modal_area = centered(area, w, h);

    frame.render_widget(Clear, modal_area);
    let block = ratatui::widgets::Block::default()
        .borders(ratatui::widgets::Borders::ALL)
        .border_set(ratatui::symbols::border::ROUNDED)
        .border_style(Style::new().fg(t.line))
        .title(Span::styled(" Commit ", Style::new().fg(t.accent).add_modifier(Modifier::BOLD)))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    if inner.height == 0 {
        return;
    }

    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).split(inner);

    // input line
    let input = format!("> {}_", app.commit_input);
    frame.render_widget(
        Paragraph::new(Span::styled(input, Style::new().fg(t.text))).style(Style::new().bg(t.panel)),
        rows[0],
    );

    // error or hint
    if let Some(e) = &app.commit_error {
        frame.render_widget(
            Paragraph::new(Span::styled(format!("  {e}"), Style::new().fg(t.del))).style(Style::new().bg(t.panel)),
            rows[1],
        );
    } else {
        frame.render_widget(
            Paragraph::new(Span::styled("  Enter confirmar · Esc cancelar", Style::new().fg(t.dim))).style(Style::new().bg(t.panel)),
            rows[1],
        );
    }
}

fn draw_trace(frame: &mut Frame, area: Rect, app: &App) {
    use ratatui::layout::Rect as R;
    let text = format!(" {:.1} ms ", app.last_frame_ms);
    let w = text.chars().count() as u16 + 2;
    let x = area.width.saturating_sub(w);
    let y = area.height.saturating_sub(1);
    let r = R::new(x, y, w, 1);
    frame.render_widget(
        Paragraph::new(Span::styled(text, Style::new().fg(app.theme.warn).bg(app.theme.panel))),
        r,
    );
}

fn justify(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: u16) -> Line<'static> {
    let lw: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let rw: usize = right.iter().map(|s| s.content.chars().count()).sum();
    let pad = (width as usize).saturating_sub(lw + rw);
    let mut spans = left;
    if pad > 0 {
        spans.push(Span::raw(" ".repeat(pad)));
    }
    spans.extend(right);
    Line::from(spans)
}

fn key_span(label: &str, t: &Theme) -> Span<'static> {
    Span::styled(format!(" {label} "), Style::new().fg(t.text).bg(t.panel))
}
