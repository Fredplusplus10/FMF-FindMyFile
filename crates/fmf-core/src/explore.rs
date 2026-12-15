//! Second level of the storage map: the duplicate groups behind one bucket.
//!
//! Sizes always add up to the bucket shown on the first level. Only the groups that are
//! drawn carry names; locations are requested for one group at a time.

use crate::scan::{FileEntry, ScanReport};
use crate::summary::{age_bucket, type_key};
use crate::{Category, FileId};
use serde::Serialize;
use std::cmp::Reverse;

/// Redundant space of one group inside the chosen bucket.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GroupTile {
    pub group: usize,
    /// One redundant copy of the group that lies in the bucket.
    pub file: FileId,
    pub name: String,
    pub category: Category,
    pub copies: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Exploration {
    /// Largest first.
    pub tiles: Vec<GroupTile>,
    /// What the groups that are not listed add up to.
    pub rest_groups: u64,
    pub rest_copies: u64,
    pub rest_bytes: u64,
}

/// Whether a file belongs to one bucket of the map (`dim` = folder, type or age).
pub fn in_bucket(f: &FileEntry, dim: &str, key: &str, now: i64) -> bool {
    match dim {
        "folder" => f.root.to_string() == key,
        "type" => type_key(f.category) == key,
        "age" => age_bucket(f.modified, now).0 == key,
        _ => false,
    }
}

/// The `top` largest groups of one bucket of the map (`dim` = folder, type or age).
pub fn explore(r: &ScanReport, dim: &str, key: &str, now: i64, top: usize) -> Exploration {
    let mut found: Vec<(u64, u64, usize, FileId)> = Vec::new();
    for g in &r.groups {
        let (keep, _) = r.keeper(g);
        let mut here = g.members.iter().copied().filter(|&m| {
            let f = &r.files[m];
            m != keep && !f.removed && in_bucket(f, dim, key, now)
        });
        if let Some(first) = here.next() {
            let copies = 1 + here.count() as u64;
            found.push((copies * g.size, copies, g.id, first));
        }
    }
    found.sort_unstable_by_key(|&(bytes, _, group, _)| (Reverse(bytes), group));
    let rest = found.split_off(top.min(found.len()));
    Exploration {
        tiles: found
            .into_iter()
            .map(|(bytes, copies, group, file)| GroupTile {
                group,
                file,
                name: r.files[file].name.clone(),
                category: r.files[file].category,
                copies,
                bytes,
            })
            .collect(),
        rest_groups: rest.len() as u64,
        rest_copies: rest.iter().map(|t| t.1).sum(),
        rest_bytes: rest.iter().map(|t| t.0).sum(),
    }
}
