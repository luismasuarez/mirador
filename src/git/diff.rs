//! Parser for `git diff --no-color -U3`.

use crate::app::{DiffDoc, DiffLine, Hunk};

pub fn parse(text: &str, path: &std::path::PathBuf, staged: bool) -> DiffDoc {
    let mut hunks = Vec::new();
    let mut current_hunk: Option<Hunk> = None;
    let mut old_line: u32 = 0;
    let mut new_line: u32 = 0;
    let mut truncated = false;
    const MAX_LINES: usize = 4000;
    let mut total_lines = 0;

    for raw in text.lines() {
        if total_lines > MAX_LINES {
            truncated = true;
            break;
        }
        total_lines += 1;

        if raw.starts_with("@@") {
            // @@ -a,b +c,d @@ optional context
            if let Some(h) = current_hunk.take() {
                hunks.push(h);
            }
            let (old_start, new_start) = parse_hunk_header(raw);
            old_line = old_start;
            new_line = new_start;
            current_hunk = Some(Hunk {
                header: raw.to_string(),
                old_start,
                new_start,
                lines: Vec::new(),
            });
        } else if raw.starts_with("diff --git")
            || raw.starts_with("index ")
            || raw.starts_with("---")
            || raw.starts_with("+++")
            || raw.starts_with("new file")
            || raw.starts_with("deleted file")
            || raw.starts_with("old mode")
            || raw.starts_with("new mode")
            || raw.starts_with("similarity index")
            || raw.starts_with("rename from")
            || raw.starts_with("rename to")
            || raw.starts_with("Binary files")
        {
            // skip meta lines
            if raw.starts_with("Binary files") {
                if let Some(h) = current_hunk.as_mut() {
                    h.lines.push(DiffLine::Context {
                        old: 0,
                        new: 0,
                        text: raw.to_string(),
                    });
                }
            }
        } else if let Some(h) = current_hunk.as_mut() {
            if let Some(rest) = raw.strip_prefix('+') {
                h.lines.push(DiffLine::Add {
                    new: new_line,
                    text: rest.to_string(),
                });
                new_line += 1;
            } else if let Some(rest) = raw.strip_prefix('-') {
                h.lines.push(DiffLine::Del {
                    old: old_line,
                    text: rest.to_string(),
                });
                old_line += 1;
            } else if raw == "\\ No newline at end of file" {
                h.lines.push(DiffLine::NoNewline);
            } else {
                // context line (starts with space) or empty
                let text = if let Some(rest) = raw.strip_prefix(' ') {
                    rest.to_string()
                } else {
                    raw.to_string()
                };
                h.lines.push(DiffLine::Context {
                    old: old_line,
                    new: new_line,
                    text,
                });
                old_line += 1;
                new_line += 1;
            }
        }
    }
    if let Some(h) = current_hunk.take() {
        hunks.push(h);
    }

    DiffDoc {
        path: path.clone(),
        staged,
        hunks,
        truncated,
    }
}

fn parse_hunk_header(line: &str) -> (u32, u32) {
    // @@ -a,b +c,d @@ ...
    let mut old_start = 1u32;
    let mut new_start = 1u32;
    if let Some(rest) = line.strip_prefix("@@") {
        let rest = rest.trim_start();
        // -a,b
        if let Some(after_minus) = rest.strip_prefix('-') {
            let num_part: String = after_minus
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            old_start = num_part.parse().unwrap_or(1);
        }
        // find +c,d
        if let Some(plus_pos) = rest.find('+') {
            let after_plus = &rest[plus_pos + 1..];
            let num_part: String = after_plus
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            new_start = num_part.parse().unwrap_or(1);
        }
    }
    (old_start, new_start)
}
