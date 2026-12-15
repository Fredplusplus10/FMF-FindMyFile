//! Read-only enumeration of authorized folders and verification of exact duplicates.
//!
//! Pipeline: enumerate -> group by size -> partial BLAKE3 -> full BLAKE3 ->
//! byte-by-byte comparison. Nothing inside the scanned folders is ever written.

use crate::fsops::{self, DirGuard, Stamp};
use crate::{Category, FileId, is_within};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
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
    /// `path` with the links of its ancestors resolved; set when the scan opens it.
    #[serde(skip)]
    pub real: Option<PathBuf>,
    pub display: String,
    pub label: String,
}

impl Root {
    pub fn new(path: PathBuf, label: impl Into<String>) -> Self {
        Root {
            display: path.display().to_string(),
            path,
            real: None,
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
    /// Set when this path is another name (hard link) of that file's data.
    pub alias_of: Option<FileId>,
    /// Its content could not be compared: neither a duplicate nor proven different.
    pub unverified: bool,
    pub removed: bool,
    /// Object that was read; only files sharing a size with another one are opened.
    #[serde(skip)]
    pub stamp: Option<Stamp>,
}

/// A set of independent physical files whose content is identical byte by byte.
#[derive(Debug, Clone, Serialize)]
pub struct DupGroup {
    pub id: usize,
    pub size: u64,
    pub hash: String,
    pub members: Vec<FileId>,
    /// Copy the user wants to keep instead of the suggested one.
    #[serde(skip)]
    pub chosen: Option<FileId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SkipReason {
    Link,
    Special,
    CloudPlaceholder,
    System,
    /// Contents belong to a tool (version control, dependencies, trash).
    Managed,
    OtherVolume,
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
    /// Files found so far.
    pub files: u64,
    /// Verification pass: 1 quick read, 2 full read, 3 byte-by-byte (0 elsewhere).
    pub pass: u8,
    /// Files finished and files to do *in this pass*; `total` is 0 when unknown.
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

#[derive(Debug, Default, Clone)]
pub struct ScanReport {
    /// Tells reports apart: plans are only valid for the report they were built from.
    pub id: u64,
    pub roots: Vec<Root>,
    pub downloads: Option<PathBuf>,
    pub files: Vec<FileEntry>,
    pub groups: Vec<DupGroup>,
    pub skipped: Vec<Skipped>,
    pub skipped_total: usize,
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

    pub fn unverifiable(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.unverified && !f.removed)
            .count()
    }

    /// Takes files out of the report (gone, or moved out of the analyzed folders) and
    /// drops groups that no longer hold two copies.
    pub fn remove(&mut self, gone: &HashSet<FileId>) {
        for &id in gone {
            self.files[id].removed = true;
        }
        // Another hard link to the same data takes the place of a file that left.
        let mut heirs: HashMap<FileId, FileId> = HashMap::new();
        for i in 0..self.files.len() {
            let Some(p) = self.files[i].alias_of else {
                continue;
            };
            if self.files[i].removed || !gone.contains(&p) {
                continue;
            }
            let heir = *heirs.entry(p).or_insert(i);
            self.files[i].alias_of = (heir != i).then_some(heir);
        }
        for g in &mut self.groups {
            g.chosen = g.chosen.map(|c| heirs.get(&c).copied().unwrap_or(c));
            g.members.retain_mut(|m| {
                if let Some(&heir) = heirs.get(m) {
                    *m = heir;
                }
                !gone.contains(m)
            });
        }
        self.groups.retain(|g| g.members.len() >= 2);
    }

    /// The copy of `g` that stays: the one the user chose, otherwise the suggested one.
    /// Every figure, map and plan goes through here, so they always agree.
    pub fn keeper(&self, g: &DupGroup) -> (FileId, KeepReason) {
        match g.chosen {
            Some(c) if g.members.contains(&c) => (c, KeepReason::Chosen),
            _ => suggest_keeper(&self.files, &g.members),
        }
    }

    /// Returns false when `file` is not a copy of that group.
    pub fn choose_keeper(&mut self, group: usize, file: FileId) -> bool {
        let found = self.groups.iter_mut().find(|g| g.id == group);
        let valid = found.filter(|g| g.members.contains(&file));
        valid.map(|g| g.chosen = Some(file)).is_some()
    }

    /// Updates a file that now lives at `to`. Returns false when that is outside every
    /// analyzed folder: a new scan would not see it, so the caller must remove it.
    pub fn relocate(&mut self, id: FileId, to: &Path) -> bool {
        let Some(root) = self.roots.iter().position(|r| is_within(to, &r.path)) else {
            return false;
        };
        let in_downloads = self.downloads.as_deref().is_some_and(|d| is_within(to, d));
        let f = &mut self.files[id];
        f.path = to.to_path_buf();
        f.display = to.display().to_string();
        f.root = root;
        f.in_downloads = in_downloads;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanError {
    Cancelled,
    Failed(String),
}

fn check(cancel: &AtomicBool) -> Result<(), ScanError> {
    if cancel.load(Ordering::Relaxed) {
        Err(ScanError::Cancelled)
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepReason {
    OutsideDownloads,
    Oldest,
    /// Same date as another copy: the one with the shortest path, then in alphabetical order.
    ShortestPath,
    /// The user asked for it.
    Chosen,
}

/// Scans the configured roots without writing anything inside them.
pub fn scan(
    cfg: &ScanConfig,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<ScanReport, ScanError> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let roots = dedupe_roots(&cfg.roots);
    let mut r = ScanReport {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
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
        pass: 0,
        done: 0,
        total: 0,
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

fn is_pruned(name: &std::ffi::OsStr) -> bool {
    PRUNED_DIRS.contains(&name.to_string_lossy().to_lowercase().as_str())
}

/// Opens an authorized root under the same rules as any folder found inside one.
fn open_root(root: &Root, cfg: &ScanConfig) -> Result<DirGuard, SkipReason> {
    if root
        .path
        .components()
        .any(|c| matches!(c, std::path::Component::Normal(n) if is_pruned(n)))
        || cfg.exclude.iter().any(|x| is_within(&root.path, x))
    {
        return Err(SkipReason::Managed);
    }
    let unreadable = |e: std::io::Error| SkipReason::Unreadable(e.to_string());
    let md = fs::symlink_metadata(&root.path).map_err(unreadable)?;
    if md.file_type().is_symlink() {
        return Err(SkipReason::Link);
    }
    // Drive roots carry the system attribute; only their placeholders matter here.
    match platform_skip(&root.path, &md) {
        Some(SkipReason::System) | None => {}
        Some(reason) => return Err(reason),
    }
    DirGuard::open(&root.path).map_err(unreadable)
}

fn enumerate(
    root: &Root,
    root_idx: usize,
    cfg: &ScanConfig,
    r: &mut ScanReport,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(), ScanError> {
    let (volume, real) = match open_root(root, cfg) {
        Ok(g) => (g.volume, g.real.clone()),
        Err(reason) => {
            r.skip(&root.path, reason);
            return Ok(());
        }
    };
    r.roots[root_idx].real = Some(real.clone());
    let mut stack = vec![root.path.clone()];
    while let Some(dir) = stack.pop() {
        check(cancel)?;
        // Held while listing: a folder swapped for a link after it was found is not followed.
        let guard = match DirGuard::open(&dir) {
            Ok(g) => g,
            Err(e) => {
                r.skip(&dir, SkipReason::Unreadable(e.to_string()));
                continue;
            }
        };
        if guard.volume != volume {
            r.skip(&dir, SkipReason::OtherVolume);
            continue;
        }
        if !is_within(&guard.real, &real) {
            r.skip(&dir, SkipReason::Link);
            continue;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(e) if guard.still_there() => e,
            Ok(_) => {
                r.skip(&dir, SkipReason::Link);
                continue;
            }
            Err(e) => {
                r.skip(&dir, SkipReason::Unreadable(e.to_string()));
                continue;
            }
        };
        for entry in entries {
            check(cancel)?;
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
                if is_pruned(&entry.file_name()) {
                    r.skip(&path, SkipReason::Managed);
                } else {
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
                alias_of: None,
                unverified: false,
                removed: false,
                stamp: None,
                path,
            });
            if id.is_multiple_of(512) {
                progress(Progress {
                    phase: Phase::Enumerating,
                    files: id as u64 + 1,
                    pass: 0,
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
    // Synced folders are reparse points that can be listed; links were discarded before.
    let a = if md.is_dir() { a & !REPARSE_POINT } else { a };
    if a & (REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
        Some(SkipReason::CloudPlaceholder)
    } else if a & SYSTEM != 0 {
        Some(SkipReason::System)
    } else {
        None
    }
}

/// iCloud keeps evicted files as hidden `.name.icloud` stubs or, since macOS 14, as
/// "dataless" files of any provider: reading one would download it.
#[cfg(unix)]
fn platform_skip(path: &Path, md: &fs::Metadata) -> Option<SkipReason> {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        if md.st_flags() & SF_DATALESS != 0 {
            return Some(SkipReason::CloudPlaceholder);
        }
    }
    let _ = md;
    let name = path.file_name()?.to_string_lossy();
    (name.starts_with('.') && name.ends_with(".icloud")).then_some(SkipReason::CloudPlaceholder)
}

type Hashed = (FileId, std::io::Result<(blake3::Hash, Stamp)>);
type Buckets = HashMap<(u64, [u8; 32]), Vec<FileId>>;

/// Hashes `ids` in parallel, reporting progress for this pass alone.
fn hash_pass(
    pool: &rayon::ThreadPool,
    r: &ScanReport,
    ids: &[FileId],
    (pass, limit): (u8, Option<u64>),
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Vec<Hashed> {
    let done = AtomicU64::new(0);
    let report = |done| {
        progress(Progress {
            phase: Phase::Verifying,
            files: r.files.len() as u64,
            pass,
            done,
            total: ids.len() as u64,
        })
    };
    report(0);
    let hashed = pool.install(|| {
        ids.par_iter()
            .map(|&id| {
                let res = fsops::hash_file(&r.files[id].path, limit, cancel);
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d.is_multiple_of(64) {
                    report(d);
                }
                (id, res)
            })
            .collect()
    });
    report(done.into_inner());
    hashed
}

/// Records what was read and groups it by (size, hash), keeping groups of two or more.
/// Files that failed, changed size or became another object are marked unverified.
fn bucket(r: &mut ScanReport, hashed: Vec<Hashed>) -> Buckets {
    let mut map = Buckets::new();
    for (id, res) in hashed {
        let f = &mut r.files[id];
        match res {
            Ok((h, stamp))
                if stamp.size == f.size && f.stamp.is_none_or(|s| s.same_file(&stamp)) =>
            {
                f.stamp = Some(stamp);
                f.links = stamp.links;
                map.entry((f.size, *h.as_bytes())).or_default().push(id);
            }
            _ => f.unverified = true,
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
) -> Result<(), ScanError> {
    let files = r.files.len() as u64;
    progress(Progress {
        phase: Phase::Grouping,
        files,
        pass: 0,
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
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .map_err(|e| ScanError::Failed(e.to_string()))?;

    // 2. Cheap partial hash discards most same-size non-duplicates.
    let hashed = hash_pass(&pool, r, &candidates, (1, Some(PARTIAL)), cancel, progress);
    check(cancel)?;
    let partial = bucket(r, hashed);

    // 3. Full hash, reusing the partial result when it already covered the whole file.
    let (done, partial): (Vec<_>, Vec<_>) = partial
        .into_iter()
        .partition(|((size, _), _)| *size <= PARTIAL);
    let mut need_full: Vec<FileId> = partial.into_iter().flat_map(|(_, ids)| ids).collect();
    need_full.sort_unstable();
    let hashed = hash_pass(&pool, r, &need_full, (2, None), cancel, progress);
    check(cancel)?;
    let mut full: Vec<_> = bucket(r, hashed).into_iter().chain(done).collect();
    full.sort_unstable_by_key(|((size, h), _)| (std::cmp::Reverse(*size), *h));

    // 4. Collapse hard links, then confirm byte by byte that the hashed objects are equal.
    let mut sets = Vec::new();
    for ((size, hash), mut members) in full {
        members.sort_unstable();
        let mut seen: HashMap<(u64, u128), FileId> = HashMap::new();
        members.retain(|&id| {
            let Some(s) = r.files[id].stamp else {
                return false;
            };
            let first = *seen.entry((s.volume, s.index)).or_insert(id);
            if first != id {
                r.files[id].alias_of = Some(first);
            }
            first == id
        });
        if members.len() >= 2 {
            sets.push((size, hash, members));
        }
    }
    let total = sets.iter().map(|(.., m)| m.len() as u64 - 1).sum();
    let mut done = 0u64;
    let compared = |done| {
        progress(Progress {
            phase: Phase::Verifying,
            files,
            pass: 3,
            done,
            total,
        })
    };
    compared(0);
    for (size, hash, members) in sets {
        let first = members[0];
        let mut verified = vec![first];
        for &id in &members[1..] {
            check(cancel)?;
            let pair = (&r.files[first], &r.files[id]);
            let same = match (&pair.0.stamp, &pair.1.stamp) {
                (Some(a), Some(b)) => {
                    fsops::same_content((&pair.0.path, a), (&pair.1.path, b), cancel)
                        .unwrap_or(false)
                }
                _ => false,
            };
            done += 1;
            if same {
                verified.push(id);
            } else {
                check(cancel)?;
                r.files[id].unverified = true;
            }
            if done.is_multiple_of(64) {
                compared(done);
            }
        }
        // The reference itself may have changed after its last comparison.
        let a = &r.files[first];
        if !fsops::target_of(&a.path).is_ok_and(|t| a.stamp.is_some_and(|s| s.same_file(&t.stamp)))
        {
            for id in verified {
                r.files[id].unverified = true;
            }
            continue;
        }
        if verified.len() >= 2 {
            r.groups.push(DupGroup {
                id: r.groups.len(),
                size,
                hash: blake3::Hash::from_bytes(hash).to_hex().to_string(),
                members: verified,
                chosen: None,
            });
        }
    }
    compared(done);
    Ok(())
}

/// Suggests which copy of a group to keep: outside Downloads first, then oldest,
/// shortest path and alphabetical order (deterministic).
fn suggest_keeper(files: &[FileEntry], members: &[FileId]) -> (FileId, KeepReason) {
    let live = || members.iter().copied().filter(|&id| !files[id].removed);
    let depth = |id: FileId| files[id].path.components().count();
    let keep = live()
        .min_by(|&a, &b| {
            let (x, y) = (&files[a], &files[b]);
            (x.in_downloads, x.modified)
                .cmp(&(y.in_downloads, y.modified))
                .then_with(|| depth(a).cmp(&depth(b)))
                .then_with(|| x.display.cmp(&y.display))
        })
        .expect("a group always has members");
    let any_in_downloads = live().any(|id| files[id].in_downloads);
    let reason = if any_in_downloads && !files[keep].in_downloads {
        KeepReason::OutsideDownloads
    } else if live().any(|id| id != keep && files[id].modified == files[keep].modified) {
        KeepReason::ShortestPath
    } else {
        KeepReason::Oldest
    };
    (keep, reason)
}
