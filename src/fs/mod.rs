//! Filesystem listing with `.gitignore` support.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct DirListing {
    pub entries: Vec<DirEntry>,
    pub mtime: Option<std::time::SystemTime>,
}

pub fn list_dir(path: &Path, show_hidden: bool, show_ignored: bool) -> io::Result<DirListing> {
    let mut builder = ignore::WalkBuilder::new(path);
    builder.max_depth(Some(1));
    builder.hidden(!show_hidden);
    builder.git_ignore(!show_ignored);
    builder.parents(true);
    builder.standard_filters(true);
    builder.require_git(false);

    let mut entries = Vec::new();
    for result in builder.build() {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };
        if entry.depth() == 0 {
            continue;
        }
        if entry.depth() > 1 {
            continue;
        }
        let p = entry.path();
        let meta = entry.metadata().ok();
        let (is_dir, is_symlink, size) = match &meta {
            Some(m) => (
                m.is_dir(),
                m.file_type().is_symlink(),
                m.len(),
            ),
            None => (false, false, 0),
        };
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        entries.push(DirEntry {
            name,
            path: p.to_path_buf(),
            is_dir,
            is_symlink,
            size,
        });
    }

    entries.sort_by(|a, b| {
        if a.is_dir != b.is_dir {
            return b.is_dir.cmp(&a.is_dir);
        }
        a.name.to_lowercase().cmp(&b.name.to_lowercase())
    });

    let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    Ok(DirListing { entries, mtime })
}

pub fn is_binary(path: &Path) -> bool {
    use std::io::Read;
    let mut buf = [0u8; 8192];
    let Ok(mut f) = fs::File::open(path) else { return false };
    let Ok(n) = f.read(&mut buf) else { return false };
    buf[..n].contains(&0)
}

pub fn read_preview(path: &Path, limit: usize) -> Result<String, io::Error> {
    let meta = fs::metadata(path)?;
    if meta.len() > limit as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "archivo demasiado grande"));
    }
    if is_binary(path) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "binario"));
    }
    fs::read_to_string(path)
}
