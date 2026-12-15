//! Reconcilable metrics computed from a scan report.
//!
//! Every redundant copy is attributed exactly once (to its own location), so the
//! folder, type and age maps always add up to the recoverable total.

use crate::scan::{ScanReport, suggest_keeper};
use serde::Serialize;
use std::collections::BTreeMap;

const DAY: i64 = 86_400;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Bucket {
    pub key: String,
    pub label: String,
    pub bytes: u64,
    pub copies: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub analyzed_bytes: u64,
    pub files: u64,
    pub redundant_copies: u64,
    pub recoverable_bytes: u64,
    pub groups: u64,
    pub similar_groups: u64,
    pub skipped: u64,
    pub unverifiable: u64,
    pub by_folder: Vec<Bucket>,
    pub by_type: Vec<Bucket>,
    pub by_age: Vec<Bucket>,
}

/// Age bucket (key, label) of a modification time.
pub fn age_bucket(modified: i64, now: i64) -> (&'static str, &'static str) {
    match now - modified {
        a if a < 30 * DAY => ("month", "Último mes"),
        a if a < 365 * DAY => ("year", "Último año"),
        a if a < 3 * 365 * DAY => ("three_years", "1–3 años"),
        _ => ("older", "Más de 3 años"),
    }
}

/// Stable key of a category in the type map.
pub fn type_key(c: crate::Category) -> String {
    format!("{c:?}").to_lowercase()
}

fn add(map: &mut BTreeMap<String, Bucket>, key: &str, label: &str, bytes: u64) {
    let b = map.entry(key.to_string()).or_insert_with(|| Bucket {
        key: key.into(),
        label: label.into(),
        bytes: 0,
        copies: 0,
    });
    b.bytes += bytes;
    b.copies += 1;
}

fn sorted(map: BTreeMap<String, Bucket>) -> Vec<Bucket> {
    let mut v: Vec<Bucket> = map.into_values().collect();
    v.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.key.cmp(&b.key)));
    v
}

/// Redundant copies are attributed to the location of each non-kept copy.
pub fn summarize(r: &ScanReport, similar_groups: usize, now: i64) -> Summary {
    // Extra names of one physical file are listed, but their bytes exist only once.
    let live = r.files.iter().filter(|f| !f.removed);
    let (files, bytes) = live.fold((0u64, 0u64), |(n, b), f| {
        (n + 1, b + if f.alias_of.is_none() { f.size } else { 0 })
    });
    let (mut folder, mut kind, mut age) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let (mut copies, mut recoverable) = (0u64, 0u64);
    for g in &r.groups {
        let (keep, _) = suggest_keeper(&r.files, &g.members);
        for &m in g
            .members
            .iter()
            .filter(|&&m| m != keep && !r.files[m].removed)
        {
            let f = &r.files[m];
            copies += 1;
            recoverable += f.size;
            let root = &r.roots[f.root];
            add(&mut folder, &f.root.to_string(), &root.label, f.size);
            add(&mut kind, &type_key(f.category), f.category.label(), f.size);
            let (k, l) = age_bucket(f.modified, now);
            add(&mut age, k, l, f.size);
        }
    }
    Summary {
        analyzed_bytes: bytes,
        files,
        redundant_copies: copies,
        recoverable_bytes: recoverable,
        groups: r.groups.len() as u64,
        similar_groups: similar_groups as u64,
        skipped: r.skipped_total as u64,
        unverifiable: r.unverifiable() as u64,
        by_folder: sorted(folder),
        by_type: sorted(kind),
        by_age: sorted(age),
    }
}
