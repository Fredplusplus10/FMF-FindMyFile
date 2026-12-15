//! Deletion cache: removed duplicates are moved here (same-volume rename) so an
//! accidental removal can be undone. Bounded by size and age; evicted entries go
//! to the OS trash, never to a permanent delete.
//!
//! Layout: `<dir>/manifest.json` plus one folder per entry, `<dir>/<id>/<name>`.
//! The manifest is written *before* moving a file in (journal first): a crash can
//! leave an entry without its file (dropped on open), never an invisible file.

use crate::fsops;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CacheEntry {
    pub id: String,
    pub original: PathBuf,
    pub name: String,
    pub size: u64,
    pub deleted_at: i64,
    pub hash: String,
}

pub struct DeletionCache {
    dir: PathBuf,
    entries: Vec<CacheEntry>,
    counter: u64,
}

pub type TrashFn<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_string())
}

impl DeletionCache {
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        let entries: Vec<CacheEntry> = match fs::read(dir.join(MANIFEST)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut cache = DeletionCache {
            dir,
            entries,
            counter: 0,
        };
        let before = cache.entries.len();
        // Single plain components only: a tampered manifest must not point outside the cache.
        let plain = |s: &str| {
            let mut c = Path::new(s).components();
            matches!(
                (c.next(), c.next()),
                (Some(std::path::Component::Normal(_)), None)
            )
        };
        // Restore goes back to `original`: it must be absolute and end in the stored name.
        cache.entries.retain(|e| {
            plain(&e.id)
                && plain(&e.name)
                && e.original.is_absolute()
                && e.original.file_name() == Some(e.name.as_ref())
                && cache.dir.join(&e.id).join(&e.name).is_file()
        });
        if cache.entries.len() != before {
            cache.save()?;
        }
        Ok(cache)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn entries(&self) -> &[CacheEntry] {
        &self.entries
    }

    pub fn total_bytes(&self) -> u64 {
        self.entries.iter().fold(0, |t, e| t.saturating_add(e.size))
    }

    fn stored(&self, e: &CacheEntry) -> PathBuf {
        self.dir.join(&e.id).join(&e.name)
    }

    /// Atomic manifest update: write a temp file, then rename over the old one.
    fn save(&self) -> io::Result<()> {
        let tmp = self.dir.join("manifest.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self.entries)?)?;
        fs::rename(tmp, self.dir.join(MANIFEST))
    }

    /// Creates a fresh, empty slot folder; its name is unique, so nothing can be overwritten.
    fn new_slot(&mut self, now: i64) -> io::Result<String> {
        loop {
            self.counter += 1;
            let id = format!("{now:x}-{:x}", self.counter);
            match fs::create_dir(self.dir.join(&id)) {
                Ok(()) => return Ok(id),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    /// Moves `path` into the cache. Fails with a cross-device error when the file
    /// is on another volume (the caller then uses the OS trash).
    pub fn put(&mut self, path: &Path, size: u64, hash: &str, now: i64) -> io::Result<String> {
        // shortcut: non-UTF-8 paths cannot be stored in the JSON manifest; they are
        // refused (file untouched) until the manifest stores native path bytes.
        let original = path
            .to_str()
            .ok_or_else(|| invalid("Nombre de archivo no representable"))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("Nombre de archivo no válido"))?;
        let id = self.new_slot(now)?;
        let entry = CacheEntry {
            id: id.clone(),
            original: PathBuf::from(original),
            name: name.to_string(),
            size,
            deleted_at: now,
            hash: hash.to_string(),
        };
        let stored = self.stored(&entry);
        self.entries.push(entry);
        let moved = self.save().and_then(|()| fs::rename(path, &stored));
        if let Err(e) = moved {
            self.entries.pop();
            let _ = self.save();
            let _ = fs::remove_dir(self.dir.join(&id));
            return Err(e);
        }
        Ok(id)
    }

    /// Moves an entry back to its original path; never overwrites.
    pub fn restore(&mut self, id: &str) -> io::Result<PathBuf> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| invalid("Entrada no encontrada"))?;
        let entry = self.entries[pos].clone();
        if let Some(parent) = entry.original.parent() {
            fs::create_dir_all(parent)?;
        }
        fsops::move_no_replace(&self.stored(&entry), &entry.original)?;
        self.entries.remove(pos);
        // The file is already back; a failed save self-heals on the next open
        // (entries whose stored file is gone are dropped), so do not report failure.
        let _ = self.save();
        let _ = fs::remove_dir(self.dir.join(&entry.id));
        Ok(entry.original)
    }

    /// Sends the given entries to the OS trash; entries whose trash call fails stay cached.
    pub fn evict(
        &mut self,
        ids: &[String],
        trash: TrashFn<'_>,
    ) -> io::Result<Vec<(CacheEntry, Result<(), String>)>> {
        let mut out = Vec::new();
        for id in ids {
            let Some(pos) = self.entries.iter().position(|e| &e.id == id) else {
                continue;
            };
            let entry = self.entries[pos].clone();
            let res = trash(&self.stored(&entry));
            if res.is_ok() {
                self.entries.remove(pos);
                let _ = fs::remove_dir(self.dir.join(&entry.id));
            }
            out.push((entry, res));
        }
        self.save()?;
        Ok(out)
    }
}

/// Oldest-first entries to evict so the cache respects both limits.
pub fn select_evictions(
    entries: &[CacheEntry],
    max_bytes: u64,
    max_age_secs: i64,
    now: i64,
) -> Vec<String> {
    let mut sorted: Vec<&CacheEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| {
        a.deleted_at
            .cmp(&b.deleted_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    // u128 and saturating dates: values come from a file on disk and may be tampered with.
    let mut total: u128 = entries.iter().map(|e| u128::from(e.size)).sum();
    let mut out = Vec::new();
    for e in sorted {
        if total > u128::from(max_bytes) || now.saturating_sub(e.deleted_at) > max_age_secs {
            total -= u128::from(e.size);
            out.push(e.id.clone());
        }
    }
    out
}
