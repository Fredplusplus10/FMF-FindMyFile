//! Read-only enumeration of authorized folders and verification of exact duplicates.
//!
//! Pipeline: enumerate -> group by size -> partial BLAKE3 -> full BLAKE3 ->
//! byte-by-byte comparison. Nothing inside the scanned folders is ever written.

use crate::fsops::{self, Identity};
use crate::{Category, FileId, is_within};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Bytes read by the cheap first-pass hash. It only discards non-duplicates.
const PARTIAL: u64 = 64 * 1024;
/// Skipped entries kept for display; the total is always counted.
const MAX_SKIPPED_KEPT: usize = 2_000;
/// Folders whose contents are managed by tools; removing "duplicates" there breaks them.
const PRUNED_DIRS: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    "$recycle.bin",
    "system volume information",
    ".trash",
    ".trashes",
    ".spotlight-v100",
    ".fseventsd",
];

#[derive(Debug, Clone, Serialize)]
pub struct Root {
    #[serde(skip)]
    pub path: PathBuf,
    pub display: String,
    pub label: String,
}

impl Root {
    pub fn new(path: PathBuf, label: impl Into<String>) -> Self {
        Root {
            display: path.display().to_string(),
            path,
            label: label.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub id: FileId,
    #[serde(skip)]
    pub path: PathBuf,
    pub display: String,
    pub name: String,
    pub size: u64,
    pub modified: i64,
    pub root: usize,
    pub in_downloads: bool,
    pub category: Category,
    /// Hard-link count when known; above 1, removing this path frees nothing.
    pub links: u64,
    pub removed: bool,
}

/// A set of independent physical files whose content is identical byte by byte.
#[derive(Debug, Clone, Serialize)]
pub struct DupGroup {
    pub id: usize,
    pub size: u64,
    pub hash: String,
    pub members: Vec<FileId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SkipReason {
    Link,
    Special,
    CloudPlaceholder,
    System,
    Unreadable(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub display: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Enumerating,
    Grouping,
    Verifying,
    Done,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub phase: Phase,
    pub files: u64,
    pub done: u64,
    pub total: u64,
}

pub struct ScanConfig {
    pub roots: Vec<Root>,
    /// OS known Downloads folder, used for the keep-copy hierarchy.
    pub downloads: Option<PathBuf>,
    /// Paths never scanned (the app's own data directory).
    pub exclude: Vec<PathBuf>,
    pub threads: usize,
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub roots: Vec<Root>,
    pub downloads: Option<PathBuf>,
    pub files: Vec<FileEntry>,
    pub groups: Vec<DupGroup>,
    pub skipped: Vec<Skipped>,
    pub skipped_total: usize,
    pub unverifiable: usize,
    /// Bytes reachable through extra hard links (counted once in totals).
    pub linked_bytes: u64,
}

impl ScanReport {
    fn skip(&mut self, path: &Path, reason: SkipReason) {
        self.skipped_total += 1;
        if self.skipped.len() < MAX_SKIPPED_KEPT {
            self.skipped.push(Skipped {
                display: path.display().to_string(),
                reason,
            });
        }
    }

    /// Marks a file as gone and drops groups that no longer hold two copies.
    pub fn mark_removed(&mut self, id: FileId) {
        self.files[id].removed = true;
        for g in &mut self.groups {
            g.members.retain(|&m| m != id);
        }
        self.groups.retain(|g| g.members.len() >= 2);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cancelled;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepReason {
    OutsideDownloads,
    Oldest,
}

/// Scans the configured roots without writing anything inside them.
pub fn scan(
    cfg: &ScanConfig,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<ScanReport, Cancelled> {
    let roots = dedupe_roots(&cfg.roots);
    let mut r = ScanReport {
        roots: roots.clone(),
        downloads: cfg.downloads.clone(),
        ..Default::default()
    };
    for (i, root) in roots.iter().enumerate() {
        enumerate(root, i, cfg, &mut r, cancel, progress)?;
    }
    find_duplicates(&mut r, cfg.threads, cancel, progress)?;
    let n = r.files.len() as u64;
    progress(Progress {
        phase: Phase::Done,
        files: n,
        done: n,
        total: n,
    });
    Ok(r)
}

/// Drops roots nested inside another root so no file is enumerated twice.
fn dedupe_roots(roots: &[Root]) -> Vec<Root> {
    let mut out: Vec<Root> = Vec::new();
    for r in roots {
        if out.iter().any(|o| is_within(&r.path, &o.path)) {
            continue;
        }
        out.retain(|o| !is_within(&o.path, &r.path));
        out.push(r.clone());
    }
    out
}

fn enumerate(
    root: &Root,
    root_idx: usize,
    cfg: &ScanConfig,
    r: &mut ScanReport,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(), Cancelled> {
    let mut stack = vec![root.path.clone()];
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                r.skip(&dir, SkipReason::Unreadable(e.to_string()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    r.skip(&dir, SkipReason::Unreadable(e.to_string()));
                    continue;
                }
            };
            let path = entry.path();
            if cfg.exclude.iter().any(|x| is_within(&path, x)) {
                continue;
            }
            // DirEntry::metadata never follows links (lstat / FindFirstFile data).
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    r.skip(&path, SkipReason::Unreadable(e.to_string()));
                    continue;
                }
            };
            let ft = md.file_type();
            // On Windows, junctions and mount points also report as symlinks.
            if ft.is_symlink() {
                r.skip(&path, SkipReason::Link);
                continue;
            }
            if let Some(reason) = platform_skip(&path, &md) {
                r.skip(&path, reason);
                continue;
            }
            if ft.is_dir() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if !PRUNED_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file() {
                r.skip(&path, SkipReason::Special);
                continue;
            }
            let id = r.files.len();
            r.files.push(FileEntry {
                id,
                display: path.display().to_string(),
                name: entry.file_name().to_string_lossy().into_owned(),
                size: md.len(),
                modified: fsops::mtime(&md),
                root: root_idx,
                in_downloads: cfg
                    .downloads
                    .as_deref()
                    .is_some_and(|d| is_within(&path, d)),
                category: Category::of(&path),
                links: 1,
                removed: false,
                path,
            });
            if id.is_multiple_of(512) {
                progress(Progress {
                    phase: Phase::Enumerating,
                    files: id as u64 + 1,
                    done: 0,
                    total: 0,
                });
            }
        }
    }
    Ok(())
}

/// Cloud placeholders, reparse points and protected system entries are never read:
/// reading a placeholder would trigger a download.
#[cfg(windows)]
fn platform_skip(_path: &Path, md: &fs::Metadata) -> Option<SkipReason> {
    use std::os::windows::fs::MetadataExt;
    const SYSTEM: u32 = 0x4;
    const REPARSE_POINT: u32 = 0x400;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    let a = md.file_attributes();
    if a & (REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
        Some(SkipReason::CloudPlaceholder)
    } else if a & SYSTEM != 0 {
        Some(SkipReason::System)
    } else {
        None
    }
}

/// iCloud keeps evicted files as hidden `.name.icloud` stubs.
#[cfg(unix)]
fn platform_skip(path: &Path, _md: &fs::Metadata) -> Option<SkipReason> {
    let name = path.file_name()?.to_string_lossy();
    (name.starts_with('.') && name.ends_with(".icloud")).then_some(SkipReason::CloudPlaceholder)
}

type Hashed = (FileId, std::io::Result<(blake3::Hash, Identity)>);
type Buckets = HashMap<(u64, [u8; 32]), Vec<(FileId, Identity)>>;

/// Shared state of the two hashing passes.
struct HashJob<'a> {
    pool: rayon::ThreadPool,
    cancel: &'a AtomicBool,
    done: AtomicU64,
    total: u64,
    progress: &'a (dyn Fn(Progress) + Sync),
}

impl HashJob<'_> {
    fn run(&self, r: &ScanReport, ids: &[FileId], limit: Option<u64>) -> Vec<Hashed> {
        let files = r.files.len() as u64;
        self.pool.install(|| {
            ids.par_iter()
                .map(|&id| {
                    let res = fsops::hash_file(&r.files[id].path, limit, self.cancel);
                    let d = self.done.fetch_add(1, Ordering::Relaxed) + 1;
                    if d.is_multiple_of(64) {
                        (self.progress)(Progress {
                            phase: Phase::Verifying,
                            files,
                            done: d,
                            total: self.total,
                        });
                    }
                    (id, res)
                })
                .collect()
        })
    }
}

/// Groups `hashed` by (size, hash), keeping only groups of two or more.
fn bucket(r: &ScanReport, hashed: Vec<Hashed>, unreadable: &mut Vec<FileId>) -> Buckets {
    let mut map = Buckets::new();
    for (id, res) in hashed {
        match res {
            Ok((h, ident)) => map
                .entry((r.files[id].size, *h.as_bytes()))
                .or_default()
                .push((id, ident)),
            Err(_) => unreadable.push(id),
        }
    }
    map.retain(|_, v| v.len() > 1);
    map
}

fn find_duplicates(
    r: &mut ScanReport,
    threads: usize,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(), Cancelled> {
    let files = r.files.len() as u64;
    progress(Progress {
        phase: Phase::Grouping,
        files,
        done: 0,
        total: 0,
    });

    // 1. Only files sharing a size can be duplicates; empty files free nothing.
    let mut by_size: HashMap<u64, Vec<FileId>> = HashMap::new();
    for f in &r.files {
        if f.size > 0 {
            by_size.entry(f.size).or_default().push(f.id);
        }
    }
    let mut candidates: Vec<FileId> = by_size
        .into_values()
        .filter(|v| v.len() > 1)
        .flatten()
        .collect();
    candidates.sort_unstable();

    // Bounded pool: parallel hashing without saturating the disk or the UI.
    let job = HashJob {
        pool: rayon::ThreadPoolBuilder::new()
            .num_threads(threads.max(1))
            .build()
            .map_err(|_| Cancelled)?,
        cancel,
        done: AtomicU64::new(0),
        total: candidates.len() as u64 * 2,
        progress,
    };
    let mut unreadable = Vec::new();

    // 2. Cheap partial hash discards most same-size non-duplicates.
    let partial = job.run(r, &candidates, Some(PARTIAL));
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let partial = bucket(r, partial, &mut unreadable);

    // 3. Full hash, reusing the partial result when it already covered the whole file.
    let mut full: Vec<Hashed> = Vec::new();
    let mut need_full: Vec<FileId> = Vec::new();
    for ((size, h), members) in &partial {
        for &(id, ident) in members {
            if *size <= PARTIAL {
                full.push((id, Ok((blake3::Hash::from_bytes(*h), ident))));
            } else {
                need_full.push(id);
            }
        }
    }
    need_full.sort_unstable();
    full.extend(job.run(r, &need_full, None));
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let mut full: Vec<_> = bucket(r, full, &mut unreadable).into_iter().collect();
    full.sort_unstable_by_key(|((size, h), _)| (std::cmp::Reverse(*size), *h));

    // 4. Collapse hard links, re-check stability and confirm byte by byte.
    let mut unverifiable = unreadable.len();
    let mut groups = Vec::new();
    for ((size, h), mut members) in full {
        members.sort_unstable_by_key(|(id, _)| *id);
        let mut units: Vec<FileId> = Vec::new();
        let mut seen: HashMap<(u64, u64), FileId> = HashMap::new();
        for (id, ident) in members {
            r.files[id].links = ident.links;
            if seen.insert((ident.volume, ident.index), id).is_some() {
                r.linked_bytes += size;
            } else {
                units.push(id);
            }
        }
        if units.len() < 2 {
            continue;
        }
        let first = units[0];
        let mut verified = vec![first];
        for &id in &units[1..] {
            let (a, b) = (&r.files[first], &r.files[id]);
            let stable = fsops::unchanged(&b.path, b.size, b.modified);
            match fsops::same_content(&a.path, &b.path, cancel) {
                Ok(true) if stable => verified.push(id),
                _ if cancel.load(Ordering::Relaxed) => return Err(Cancelled),
                _ => unverifiable += 1,
            }
        }
        let a = &r.files[first];
        if !fsops::unchanged(&a.path, a.size, a.modified) {
            unverifiable += verified.len();
            continue;
        }
        if verified.len() >= 2 {
            groups.push(DupGroup {
                id: groups.len(),
                size,
                hash: blake3::Hash::from_bytes(h).to_hex().to_string(),
                members: verified,
            });
        }
    }
    r.groups = groups;
    r.unverifiable = unverifiable;
    Ok(())
}

/// Suggests which copy of a group to keep: outside Downloads first, then oldest,
/// shortest path and alphabetical order (deterministic).
pub fn suggest_keeper(files: &[FileEntry], members: &[FileId]) -> (FileId, KeepReason) {
    let live: Vec<FileId> = members
        .iter()
        .copied()
        .filter(|&id| !files[id].removed)
        .collect();
    let keep = *live
        .iter()
        .min_by_key(|&&id| {
            let f = &files[id];
            (
                f.in_downloads,
                f.modified,
                f.path.components().count(),
                f.display.clone(),
            )
        })
        .expect("a group always has members");
    let any_in_downloads = live.iter().any(|&id| files[id].in_downloads);
    let reason = if any_in_downloads && !files[keep].in_downloads {
        KeepReason::OutsideDownloads
    } else {
        KeepReason::Oldest
    };
    (keep, reason)
}
