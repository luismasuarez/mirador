//! Background job runner: two serial workers, generation-based staleness.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::app::DiffDoc;
use crate::git;

#[derive(Clone, Debug)]
pub enum Job {
    Status { seq: u64, root: PathBuf },
    Diff { seq: u64, root: PathBuf, path: PathBuf, staged: bool },
    Log { seq: u64, root: PathBuf, limit: usize },
    Branch { seq: u64, root: PathBuf },
    Divergence { seq: u64, root: PathBuf },
    Stage { seq: u64, root: PathBuf, path: Option<PathBuf> },
    Unstage { seq: u64, root: PathBuf, path: Option<PathBuf> },
    Commit { seq: u64, root: PathBuf, message: String },
}

#[derive(Clone, Debug)]
pub enum JobResult {
    Status {
        seq: u64,
        changes: Vec<git::porcelain::Change>,
        error: Option<String>,
    },
    Diff {
        seq: u64,
        path: PathBuf,
        staged: bool,
        doc: Option<DiffDoc>,
        error: Option<String>,
    },
    Log {
        seq: u64,
        entries: Vec<git::LogEntry>,
        error: Option<String>,
    },
    Branch {
        seq: u64,
        name: Option<String>,
    },
    Divergence {
        seq: u64,
        ahead: u32,
        behind: u32,
        has_upstream: bool,
    },
    Stage {
        seq: u64,
        error: Option<String>,
    },
    Unstage {
        seq: u64,
        error: Option<String>,
    },
    Commit {
        seq: u64,
        message: String,
        error: Option<String>,
    },
}

pub struct JobRunner {
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<JobResult>,
    pub generation: u64,
}

impl JobRunner {
    pub fn new() -> Self {
        let (job_tx, job_rx) = mpsc::channel();
        let (res_tx, res_rx) = mpsc::channel();
        thread::spawn(move || worker_loop(job_rx, res_tx));
        Self {
            tx: job_tx,
            rx: res_rx,
            generation: 0,
        }
    }

    pub fn bump(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    pub fn request(&self, job: Job) {
        let _ = self.tx.send(job);
    }

    pub fn poll(&self) -> Option<JobResult> {
        self.rx.try_recv().ok()
    }
}

fn worker_loop(job_rx: mpsc::Receiver<Job>, res_tx: mpsc::Sender<JobResult>) {
    while let Ok(job) = job_rx.recv() {
        let result = match job {
            Job::Status { seq, root } => {
                let (changes, err) = git::fetch_status(&root);
                JobResult::Status {
                    seq,
                    changes,
                    error: err,
                }
            }
            Job::Diff {
                seq,
                root,
                path,
                staged,
            } => {
                let (doc, err) = git::fetch_diff(&root, &path, staged);
                JobResult::Diff {
                    seq,
                    path,
                    staged,
                    doc,
                    error: err,
                }
            }
            Job::Log { seq, root, limit } => {
                let (entries, err) = git::fetch_log(&root, limit);
                JobResult::Log {
                    seq,
                    entries,
                    error: err,
                }
            }
            Job::Branch { seq, root } => JobResult::Branch {
                seq,
                name: git::branch(&root),
            },
            Job::Divergence { seq, root } => {
                let (a, b, u) = git::fetch_divergence(&root);
                JobResult::Divergence {
                    seq,
                    ahead: a,
                    behind: b,
                    has_upstream: u,
                }
            }
            Job::Stage { seq, root, path } => {
                let err = if let Some(p) = path {
                    git::stage_file(&root, &p).err()
                } else {
                    git::stage_all(&root).err()
                };
                JobResult::Stage { seq, error: err }
            }
            Job::Unstage { seq, root, path } => {
                let err = if let Some(p) = path {
                    git::unstage_file(&root, &p).err()
                } else {
                    git::unstage_all(&root).err()
                };
                JobResult::Unstage { seq, error: err }
            }
            Job::Commit { seq, root, message } => {
                match git::commit(&root, &message) {
                    Ok(_) => JobResult::Commit { seq, message, error: None },
                    Err(e) => JobResult::Commit { seq, message, error: Some(e) },
                }
            }
        };
        if res_tx.send(result).is_err() {
            break;
        }
    }
    let _ = Duration::from_secs(0);
}
