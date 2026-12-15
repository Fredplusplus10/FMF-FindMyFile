//! Deletion cache: removed duplicates are moved here (same-volume rename) so an
//! accidental removal can be undone. It never empties itself: when it is full, new
//! removals are refused. Nothing is ever sent to the OS trash or deleted.
//!
//! Layout: `<dir>/manifest.json` plus one folder per entry, `<dir>/<id>/<name>`.
//! The manifest is written *before* moving a file in (journal first): a crash can
//! leave an entry without its file (dropped on open), never an invisible file. Files
//! without an entry (damaged manifest) are reported by [`DeletionCache::orphans`].

use crate::fsops::{self, DirGuard, Locked};
use crate::history::new_id;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;

const MANIFEST: &str = "manifest.json";
const LOCK: &str = "in-use.lock";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CacheEntry {
    pub id: String,
    pub original: PathBuf,
    /// Where the original folder really was; entries without it cannot be restored here.
    #[serde(default)]
    pub real: Option<PathBuf>,
    pub name: String,
    pub size: u64,
    pub deleted_at: i64,
    pub hash: String,
}

/// A file inside the cache folder that the manifest does not know about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Orphan {
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    pub path: PathBuf,
}

pub struct DeletionCache {
    dir: PathBuf,
    entries: Vec<CacheEntry>,
    /// Removals that would exceed this are refused.
    pub max_bytes: u64,
    /// Held for the whole session: only one running copy of the app may change files.
    lock: Option<File>,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_string())
}

/// A single plain component: a tampered manifest must not point outside the cache.
fn plain(s: &str) -> bool {
    let mut c = Path::new(s).components();
    matches!((c.next(), c.next()), (Some(Component::Normal(_)), None))
}

fn read_manifest(dir: &Path) -> io::Result<Vec<CacheEntry>> {
    match fs::read(dir.join(MANIFEST)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

impl DeletionCache {
    /// Opens the cache. If another running copy of the app holds it, or the folder cannot
    /// be locked, the cache is read-only: see [`Self::writable`].
    pub fn open(dir: impl Into<PathBuf>, max_bytes: u64) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        let lock = File::options()
            .read(true) // locking needs read or full write access on Windows
            .append(true)
            .create(true)
            .open(dir.join(LOCK))
            .ok()
            .filter(|f| f.try_lock().is_ok());
        let entries = match read_manifest(&dir) {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                // Kept for inspection; its files show up as orphans. Only the holder of the
                // lock may do it: the other copy could be in the middle of a write.
                if lock.is_some() {
                    let aside = dir.join(format!("{}.json", new_id("manifest.damaged")));
                    fs::rename(dir.join(MANIFEST), aside)?;
                }
                Vec::new()
            }
            other => other?,
        };
        let mut cache = DeletionCache {
            dir,
            entries,
            max_bytes,
            lock,
        };
        cache.refresh()?;
        Ok(cache)
    }

    /// Whether this copy of the app may change files.
    pub fn writable(&self) -> bool {
        self.lock.is_some()
    }

    /// Forgets entries whose file is gone (removed by hand, or an interrupted operation).
    pub fn refresh(&mut self) -> io::Result<()> {
        let before = self.entries.len();
        let dir = &self.dir;
        self.entries.retain(|e| {
            // Restore goes back to `original`: it must be absolute and end in the stored name.
            plain(&e.id)
                && plain(&e.name)
                && e.original.is_absolute()
                && e.original.file_name() == Some(e.name.as_ref())
                && dir.join(&e.id).join(&e.name).is_file()
        });
        if self.entries.len() != before && self.writable() {
            self.save()?;
        }
        Ok(())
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

    /// Cached files without an entry, so a damaged manifest never hides them.
    pub fn orphans(&self) -> Vec<Orphan> {
        let mut out = Vec::new();
        let slots = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        for slot in slots.filter(|s| s.file_type().is_ok_and(|t| t.is_dir())) {
            for f in fs::read_dir(slot.path()).into_iter().flatten().flatten() {
                let known = self.entries.iter().any(|e| {
                    slot.file_name().to_str() == Some(&e.id)
                        && f.file_name().to_str() == Some(&e.name)
                });
                if !known && let Ok(md) = f.metadata() {
                    out.push(Orphan {
                        name: f.file_name().to_string_lossy().into_owned(),
                        size: md.len(),
                        path: f.path(),
                    });
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    /// Where the file of an entry is now.
    pub fn stored(&self, e: &CacheEntry) -> PathBuf {
        self.dir.join(&e.id).join(&e.name)
    }

    /// Atomic, durable manifest update: write a temp file, flush it, rename over the old one.
    fn save(&self) -> io::Result<()> {
        let tmp = self.dir.join("manifest.json.tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(&self.entries)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, self.dir.join(MANIFEST))
    }

    fn require_writable(&self) -> io::Result<()> {
        if self.writable() {
            Ok(())
        } else {
            Err(invalid(
                "la caché está en uso por otra ventana de FindMyFile o no se puede bloquear",
            ))
        }
    }

    /// Moves the held file into the cache. The caller has verified its content (`hash`).
    /// Fails, leaving it untouched, if the cache is full or on another volume.
    pub fn put(&mut self, file: Locked, hash: &str, now: i64) -> io::Result<String> {
        self.require_writable()?;
        let t = file.target.clone();
        if self.total_bytes().saturating_add(t.stamp.size) > self.max_bytes {
            return Err(invalid(
                "la caché de borrado está llena: restaura archivos o amplía su límite en Ajustes",
            ));
        }
        // shortcut: non-UTF-8 paths cannot be stored in the JSON manifest; they are
        // refused (file untouched) until the manifest stores native path bytes.
        let utf8 = |p: &Path| p.to_str().map(PathBuf::from);
        let unnameable = || invalid("el nombre del archivo no se puede guardar en la caché");
        let name = t.path.file_name().and_then(|n| n.to_str());
        let real = t.real.parent().and_then(utf8);
        let (name, real) = name.zip(real).ok_or_else(unnameable)?;
        let original = utf8(&t.path).ok_or_else(unnameable)?;
        // `create_dir` fails on an existing name, so a slot always starts empty.
        let id = new_id("c");
        let slot = self.dir.join(&id);
        fs::create_dir(&slot)?;
        self.entries.push(CacheEntry {
            id: id.clone(),
            original,
            real: Some(real),
            name: name.to_string(),
            size: t.stamp.size,
            deleted_at: now,
            hash: hash.to_string(),
        });
        let moved = self.save().and_then(|()| {
            let guard = DirGuard::open(&slot)?;
            if guard.real != fsops::real_dir(&self.dir)?.0.join(&id) {
                return Err(invalid("la carpeta de la caché cambió de ubicación"));
            }
            file.move_into(&guard, name.as_ref())
        });
        if let Err(e) = moved {
            self.entries.pop();
            let _ = self.save(); // a leftover entry has no file: dropped on the next open
            let _ = fs::remove_dir(slot);
            return Err(e);
        }
        Ok(id)
    }

    /// Moves an entry back to its original folder. Verifies the stored content first,
    /// requires the folder to be where it was, and never overwrites.
    pub fn restore(&mut self, id: &str, cancel: &AtomicBool) -> io::Result<PathBuf> {
        self.require_writable()?;
        let pos = self
            .entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| invalid("la entrada ya no está en la caché"))?;
        let e = self.entries[pos].clone();
        let (Some(real), Some(parent)) = (&e.real, e.original.parent()) else {
            return Err(invalid(
                "se guardó con una versión anterior: abre su ubicación para recuperarla a mano",
            ));
        };
        let file = Locked::open_any(&self.stored(&e), true)?;
        if file.target.stamp.size != e.size || file.hash(cancel)?.to_hex().as_str() != e.hash {
            return Err(invalid(
                "el archivo guardado ya no coincide con el que se retiró",
            ));
        }
        let dir = fsops::ensure_dir(parent, real)?;
        file.move_into(&dir, e.name.as_ref())?;
        self.entries.remove(pos);
        // The file is already back; a failed save self-heals on the next open
        // (entries whose stored file is gone are dropped), so do not report failure.
        let _ = self.save();
        let _ = fs::remove_dir(self.dir.join(&e.id));
        Ok(e.original)
    }
}
