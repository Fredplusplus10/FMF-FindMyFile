//! Similar names: files that look like versions of each other but are not identical.
//! They are never counted as recoverable space; the user is asked for context.

use crate::FileId;
use crate::scan::{DupGroup, FileEntry};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Larger buckets are generic names ("img", "scan") rather than versions of one file.
const MAX_GROUP: usize = 20;
/// Version markers that do not change what a file "is".
const NOISE: &[&str] = &[
    "copy",
    "copia",
    "copie",
    "final",
    "definitivo",
    "def",
    "new",
    "nuevo",
    "nueva",
    "old",
    "viejo",
    "backup",
    "bak",
    "draft",
    "borrador",
    "ultimo",
    "last",
    "version",
    "ver",
    "rev",
];

#[derive(Debug, Clone, Serialize)]
pub struct SimilarGroup {
    pub key: String,
    pub members: Vec<FileId>,
    /// Identifies these exact files: an answer about them is never reused for others
    /// that merely share the name.
    pub context_key: String,
}

fn context_key(files: &[FileEntry], key: &str, members: &[FileId]) -> String {
    let mut paths: Vec<&[u8]> = members
        .iter()
        .map(|&m| files[m].path.as_os_str().as_encoded_bytes())
        .collect();
    paths.sort_unstable();
    let mut h = blake3::Hasher::new();
    h.update(key.as_bytes());
    for p in paths {
        h.update(&[0]).update(p);
    }
    h.finalize().to_hex().to_string()
}

fn is_noise(t: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    // Short counters like "(1)" or "2" are noise; 4-digit camera numbers are not.
    NOISE.contains(&t)
        || (t.len() <= 2 && digits(t))
        || (t.len() > 1 && t.starts_with('v') && digits(&t[1..]))
}

/// Normalized "stem + extension" key, or `None` when nothing meaningful remains.
pub fn normalize(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let (stem, ext) = match lower.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e),
        _ => (lower.as_str(), ""),
    };
    let tokens: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty() && !is_noise(t))
        .collect();
    (!tokens.is_empty()).then(|| format!("{}.{}", tokens.join(" "), ext))
}

pub fn find_similar(files: &[FileEntry], groups: &[DupGroup]) -> Vec<SimilarGroup> {
    let group_of: HashMap<FileId, usize> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(move |&m| (m, g.id)))
        .collect();
    let mut buckets: BTreeMap<String, Vec<FileId>> = BTreeMap::new();
    // Another name of the same physical file is not another file.
    for f in files.iter().filter(|f| !f.removed && f.alias_of.is_none()) {
        if let Some(key) = normalize(&f.name) {
            buckets.entry(key).or_default().push(f.id);
        }
    }
    buckets
        .into_iter()
        .filter(|(_, ids)| ids.len() >= 2 && ids.len() <= MAX_GROUP)
        // A file's "content key" is its group or itself. Members that could not be compared
        // carry `unverified`: the group says the names are alike, not that they differ.
        .filter(|(_, ids)| {
            ids.iter()
                .map(|id| group_of.get(id).map_or((false, *id), |g| (true, *g)))
                .collect::<HashSet<_>>()
                .len()
                >= 2
        })
        .map(|(key, members)| SimilarGroup {
            context_key: context_key(files, &key, &members),
            key,
            members,
        })
        .collect()
}
