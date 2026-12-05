//! Git read-only helpers.

pub mod diff;
pub mod porcelain;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    run_git_timeout(root, args, Duration::from_secs(5)).ok()
}

pub fn run_git_timeout(root: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut child = Command::new("git")
        .current_dir(root)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                use std::io::Read;
                let mut stdout = String::new();
                let mut stderr = String::new();
                if let Some(mut o) = child.stdout.take() {
                    let _ = o.read_to_string(&mut stdout);
                }
                if let Some(mut e) = child.stderr.take() {
                    let _ = e.read_to_string(&mut stderr);
                }
                if status.success() {
                    return Ok(stdout.trim_end_matches('\n').to_string());
                } else {
                    return Err(if stderr.is_empty() { stdout } else { stderr });
                }
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    }
}

pub fn repo_root(start: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .current_dir(start)
        .args(["rev-parse", "--show-toplevel"])
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

pub fn branch(root: &Path) -> Option<String> {
    run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
}

pub fn is_repo(start: &Path) -> bool {
    repo_root(start).is_some()
}

pub fn fetch_status(root: &Path) -> (Vec<crate::git::porcelain::Change>, Option<String>) {
    let out = match run_git_timeout(
        root,
        &["status", "--porcelain=v2", "-z", "--untracked-files=all"],
        Duration::from_secs(5),
    ) {
        Ok(s) => s,
        Err(e) => return (Vec::new(), Some(e)),
    };
    let mut changes = crate::git::porcelain::parse(out.as_bytes());

    if let Ok(staged_stat) = run_git_timeout(root, &["diff", "--cached", "--numstat", "-z"], Duration::from_secs(5)) {
        crate::git::porcelain::merge_numstat(&mut changes, &staged_stat);
    }
    if let Ok(unstaged_stat) = run_git_timeout(root, &["diff", "--numstat", "-z"], Duration::from_secs(5)) {
        crate::git::porcelain::merge_numstat(&mut changes, &unstaged_stat);
    }

    (changes, None)
}

pub fn fetch_diff(root: &Path, path: &Path, staged: bool) -> (Option<crate::app::DiffDoc>, Option<String>) {
    let mut args = vec!["diff", "--no-color", "-U3"];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    let path_str = path.to_string_lossy().to_string();
    args.push(&path_str);
    match run_git_timeout(root, &args, Duration::from_secs(10)) {
        Ok(out) => {
            let doc = crate::git::diff::parse(&out, &path.to_path_buf(), staged);
            (Some(doc), None)
        }
        Err(e) => (None, Some(e)),
    }
}

pub fn fetch_log(root: &Path, limit: usize) -> (Vec<LogEntry>, Option<String>) {
    let fmt = "%H%x1f%h%x1f%p%x1f%D%x1f%an%x1f%ar%x1f%s";
    let arg = format!("-{}", limit);
    match run_git_timeout(root, &["log", &arg, &format!("--format={}", fmt)], Duration::from_secs(10)) {
        Ok(out) => {
            let entries = out
                .lines()
                .filter(|l| !l.is_empty())
                .map(|l| {
                    let parts: Vec<&str> = l.split('\x1f').collect();
                    LogEntry {
                        hash: parts.first().copied().unwrap_or("").to_string(),
                        short: parts.get(1).copied().unwrap_or("").to_string(),
                        parents: parts.get(2).copied().unwrap_or("").to_string(),
                        refs: parts.get(3).copied().unwrap_or("").to_string(),
                        author: parts.get(4).copied().unwrap_or("").to_string(),
                        date: parts.get(5).copied().unwrap_or("").to_string(),
                        subject: parts.get(6).copied().unwrap_or("").to_string(),
                    }
                })
                .collect();
            (entries, None)
        }
        Err(e) => (Vec::new(), Some(e)),
    }
}

pub fn stage_file(root: &Path, path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy().to_string();
    run_git_timeout(root, &["add", "--", &p], Duration::from_secs(10))?;
    Ok(())
}

pub fn stage_all(root: &Path) -> Result<(), String> {
    run_git_timeout(root, &["add", "-A"], Duration::from_secs(10))?;
    Ok(())
}

pub fn unstage_file(root: &Path, path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy().to_string();
    run_git_timeout(root, &["reset", "HEAD", "--", &p], Duration::from_secs(10))?;
    Ok(())
}

pub fn unstage_all(root: &Path) -> Result<(), String> {
    run_git_timeout(root, &["reset", "HEAD"], Duration::from_secs(10))?;
    Ok(())
}

pub fn commit(root: &Path, message: &str) -> Result<String, String> {
    run_git_timeout(root, &["commit", "-m", message], Duration::from_secs(30))
}
pub fn fetch_divergence(root: &Path) -> (u32, u32, bool) {
    match run_git(root, &["rev-list", "--left-right", "--count", "@{u}...HEAD"]) {
        Some(out) => {
            let parts: Vec<&str> = out.split_whitespace().collect();
            let behind = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let ahead = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            (ahead, behind, true)
        }
        None => (0, 0, false),
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub hash: String,
    pub short: String,
    pub parents: String,
    pub refs: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}
