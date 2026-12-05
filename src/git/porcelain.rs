//! Parser for `git status --porcelain=v2 -z`.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Untracked,
    Conflicted,
    Ignored,
}

#[derive(Clone, Debug)]
pub struct Change {
    pub path: PathBuf,
    pub orig: Option<PathBuf>,
    pub kind: ChangeKind,
    /// index (staged) status differs from HEAD
    pub staged: bool,
    /// worktree differs from index
    pub worktree_changed: bool,
    pub stat: Option<(u32, u32)>,
}

/// Parse the raw bytes of `git status --porcelain=v2 -z`.
pub fn parse(bytes: &[u8]) -> Vec<Change> {
    let text = String::from_utf8_lossy(bytes);
    let tokens: Vec<&str> = text.split('\0').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i];
        if tok.is_empty() {
            i += 1;
            continue;
        }
        let kind_byte = tok.as_bytes().first().copied().unwrap_or(b' ');
        match kind_byte {
            b'1' => {
                // 1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>
                let fields: Vec<&str> = tok.split_whitespace().collect();
                if fields.len() >= 9 {
                    let xy = fields[1];
                    let path = fields[8..].join(" ");
                    let (staged, worktree_changed, kind) = classify_xy(xy);
                    out.push(Change {
                        path: PathBuf::from(path),
                        orig: None,
                        kind,
                        staged,
                        worktree_changed,
                        stat: None,
                    });
                }
                i += 1;
            }
            b'2' => {
                // 2 <XY> ... <score> <path>  then \0 <origPath>
                let fields: Vec<&str> = tok.split_whitespace().collect();
                if fields.len() >= 10 {
                    let xy = fields[1];
                    let path = fields[9..].join(" ");
                    let (staged, worktree_changed, kind) = classify_xy(xy);
                    let orig = if i + 1 < tokens.len() && !tokens[i + 1].is_empty() {
                        Some(PathBuf::from(tokens[i + 1]))
                    } else {
                        None
                    };
                    out.push(Change {
                        path: PathBuf::from(path),
                        orig,
                        kind: if kind == ChangeKind::Modified {
                            ChangeKind::Renamed
                        } else {
                            kind
                        },
                        staged,
                        worktree_changed,
                        stat: None,
                    });
                    i += 2;
                    continue;
                }
                i += 1;
            }
            b'u' => {
                // u <XY> ... <path>
                let fields: Vec<&str> = tok.split_whitespace().collect();
                if fields.len() >= 11 {
                    let path = fields[10..].join(" ");
                    out.push(Change {
                        path: PathBuf::from(path),
                        orig: None,
                        kind: ChangeKind::Conflicted,
                        staged: true,
                        worktree_changed: true,
                        stat: None,
                    });
                }
                i += 1;
            }
            b'?' => {
                let path = tok[1..].trim().to_string();
                if !path.is_empty() {
                    out.push(Change {
                        path: PathBuf::from(path),
                        orig: None,
                        kind: ChangeKind::Untracked,
                        staged: false,
                        worktree_changed: true,
                        stat: None,
                    });
                }
                i += 1;
            }
            b'!' => {
                // ignored; skip
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    out
}

fn classify_xy(xy: &str) -> (bool, bool, ChangeKind) {
    let bytes = xy.as_bytes();
    let x = bytes.first().copied().unwrap_or(b'.');
    let y = bytes.get(1).copied().unwrap_or(b'.');
    let staged = x != b'.';
    let worktree_changed = y != b'.';
    let kind = match x {
        b'A' => ChangeKind::Added,
        b'M' => ChangeKind::Modified,
        b'D' => ChangeKind::Deleted,
        b'R' => ChangeKind::Renamed,
        b'C' => ChangeKind::Copied,
        b'T' => ChangeKind::TypeChanged,
        _ => match y {
            b'M' => ChangeKind::Modified,
            b'D' => ChangeKind::Deleted,
            _ => ChangeKind::Modified,
        },
    };
    (staged, worktree_changed, kind)
}

/// Merge numstat results into changes. numstat format: "added\tdeleted\tpath"
/// or for renames: "added\tdeleted\t\0old\0new".
pub fn merge_numstat(changes: &mut [Change], numstat: &str) {
    let tokens: Vec<&str> = numstat.split('\0').collect();
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i];
        let trimmed = tok.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() < 2 {
            i += 1;
            continue;
        }
        let add = parts[0].parse::<u32>().ok();
        let del = parts[1].parse::<u32>().ok();
        let path_field = if parts.len() >= 3 { parts[2].trim() } else { "" };

        if path_field.is_empty() {
            if i + 2 < tokens.len() {
                let new_path = tokens[i + 2].trim();
                if let (Some(a), Some(d)) = (add, del) {
                    for c in changes.iter_mut() {
                        if c.path == std::path::PathBuf::from(new_path) {
                            c.stat = Some((a, d));
                        }
                    }
                }
                i += 3;
                continue;
            }
        } else {
            if let (Some(a), Some(d)) = (add, del) {
                for c in changes.iter_mut() {
                    if c.path == std::path::PathBuf::from(path_field) {
                        c.stat = Some((a, d));
                    }
                }
            }
        }
        i += 1;
    }
}
