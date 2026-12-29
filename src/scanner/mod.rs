pub mod mft;
pub mod walk;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;

use crate::tree::{NodeId, ScanTree};
use crate::win_api;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanMethod {
    NtfsMft,
    ParallelWalk,
    Combined,
}

impl ScanMethod {
    pub fn label(&self) -> &'static str {
        match self {
            ScanMethod::NtfsMft => "NTFS MFT",
            ScanMethod::ParallelWalk => "Многопоточный",
            ScanMethod::Combined => "Суммарно",
        }
    }
}

pub struct ScanProgress {
    pub files_scanned: AtomicU64,
    pub bytes_scanned: AtomicU64,
    pub cancelled: AtomicBool,
}

impl ScanProgress {
    pub fn new() -> Self {
        Self {
            files_scanned: AtomicU64::new(0),
            bytes_scanned: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
        }
    }

    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug)]
pub enum ScanTarget {
    SinglePath(PathBuf),
    SubtreeRescan { target_node: NodeId, path: PathBuf },
    AllDrives(Vec<PathBuf>),
}

pub struct ScanOutcome {
    pub target: ScanTarget,
    pub result: Result<(ScanTree, ScanMethod, f64), String>,
    pub per_drive_trees: Vec<(PathBuf, ScanTree, ScanMethod)>,
}

pub struct ActiveScan {
    pub progress: Arc<ScanProgress>,
    pub rx: Receiver<ScanOutcome>,
    pub started_at: Instant,
    pub label: String,
    pub using_mft: bool,
}

pub fn scan_path_auto(
    path: &PathBuf,
    progress: &ScanProgress,
    elevated: bool,
) -> Result<(ScanTree, ScanMethod), String> {
    if elevated {
        if let Some(letter) = win_api::is_ntfs_drive_root(path) {
            match mft::scan_ntfs_mft(letter, progress) {
                Ok(tree) => return Ok((tree, ScanMethod::NtfsMft)),
                Err(_) if !progress.is_cancelled() => {
                    // Seamless fallback to parallel Win32 walker
                    progress.files_scanned.store(0, Ordering::Relaxed);
                    progress.bytes_scanned.store(0, Ordering::Relaxed);
                }
                Err(e) => return Err(e),
            }
        }
    }

    let tree = walk::scan_parallel(path, progress)?;
    Ok((tree, ScanMethod::ParallelWalk))
}

pub fn start_scan(target: ScanTarget, label: String, elevated: bool) -> ActiveScan {
    let progress = Arc::new(ScanProgress::new());
    let prog_bg = Arc::clone(&progress);
    let (tx, rx) = mpsc::channel();

    let using_mft = match &target {
        ScanTarget::SinglePath(p) => elevated && win_api::is_ntfs_drive_root(p).is_some(),
        ScanTarget::AllDrives(drives) => {
            elevated && drives.iter().any(|p| win_api::is_ntfs_drive_root(p).is_some())
        }
        ScanTarget::SubtreeRescan { .. } => false,
    };

    std::thread::spawn(move || {
        let start = Instant::now();
        let outcome = match target.clone() {
            ScanTarget::SinglePath(path) => {
                let res = scan_path_auto(&path, &prog_bg, elevated)
                    .map(|(tree, method)| (tree, method, start.elapsed().as_secs_f64()));
                ScanOutcome {
                    target,
                    result: res,
                    per_drive_trees: Vec::new(),
                }
            }
            ScanTarget::SubtreeRescan { path, .. } => {
                let res = walk::scan_parallel(&path, &prog_bg)
                    .map(|tree| (tree, ScanMethod::ParallelWalk, start.elapsed().as_secs_f64()));
                ScanOutcome {
                    target,
                    result: res,
                    per_drive_trees: Vec::new(),
                }
            }
            ScanTarget::AllDrives(drives) => {
                let mut scanned: Vec<(PathBuf, ScanTree, ScanMethod)> = Vec::new();
                let mut err: Option<String> = None;

                for drive_path in drives {
                    if prog_bg.is_cancelled() {
                        err = Some("Сканирование отменено".to_string());
                        break;
                    }
                    match scan_path_auto(&drive_path, &prog_bg, elevated) {
                        Ok((tree, method)) => scanned.push((drive_path, tree, method)),
                        Err(e) => {
                            if prog_bg.is_cancelled() {
                                err = Some(e);
                                break;
                            }
                        }
                    }
                }

                let res = if let Some(e) = err {
                    Err(e)
                } else if scanned.is_empty() {
                    Err("Не удалось просканировать ни один диск".to_string())
                } else {
                    let refs: Vec<&ScanTree> = scanned.iter().map(|(_, t, _)| t).collect();
                    let combined = ScanTree::build_combined(&refs);
                    let elapsed = start.elapsed().as_secs_f64();
                    let all_mft = scanned.iter().all(|(_, _, m)| *m == ScanMethod::NtfsMft);
                    let method = if all_mft {
                        ScanMethod::NtfsMft
                    } else {
                        ScanMethod::Combined
                    };
                    Ok((combined, method, elapsed))
                };

                ScanOutcome {
                    target,
                    result: res,
                    per_drive_trees: scanned,
                }
            }
        };

        let _ = tx.send(outcome);
    });

    ActiveScan {
        progress,
        rx,
        started_at: Instant::now(),
        label,
        using_mft,
    }
}
