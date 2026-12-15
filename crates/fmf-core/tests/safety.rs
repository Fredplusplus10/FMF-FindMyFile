//! v0.2.0 safety tests: adversarial conditions around the only operations that
//! change user files. Synthetic temp folders only.

use fmf_core::cache::{CacheEntry, DeletionCache, select_evictions};
use fmf_core::fsops::{is_cross_device, move_no_replace};
use fmf_core::organize::{KnownDirs, preview_moves};
use fmf_core::plan::{
    Exec, Outcome, PLAN_TTL_SECS, PlanError, cleanup_plan, execute, organize_plan,
};
use fmf_core::scan::{Root, ScanConfig, ScanReport, scan};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const NOW: i64 = 1_800_000_000;

fn write(p: &Path, content: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn scan_dir(root: &Path, downloads: Option<&Path>) -> ScanReport {
    let cfg = ScanConfig {
        roots: vec![Root::new(root.to_path_buf(), "T")],
        downloads: downloads.map(Path::to_path_buf),
        exclude: vec![],
        threads: 2,
    };
    scan(&cfg, &AtomicBool::new(false), &|_| {}).unwrap()
}

fn id(r: &ScanReport, name: &str) -> usize {
    r.files.iter().find(|f| f.name == name).unwrap().id
}

fn no_trash(_: &Path) -> Result<(), String> {
    Err("trash must not be used here".into())
}

/// A temp tree with `keep.bin` (organized) and `Downloads/copy.bin`, identical.
fn duplicate_pair() -> (tempfile::TempDir, ScanReport) {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&t.path().join("Docs/keep.bin"), b"precious bytes");
    write(&dl.join("copy.bin"), b"precious bytes");
    let r = scan_dir(t.path(), Some(&dl));
    assert_eq!(r.groups.len(), 1);
    (t, r)
}

#[test]
fn move_no_replace_moves_the_file() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.txt"), b"data");
    move_no_replace(&t.path().join("a.txt"), &t.path().join("b.txt")).unwrap();
    assert!(!t.path().join("a.txt").exists());
    assert_eq!(fs::read(t.path().join("b.txt")).unwrap(), b"data");
}

#[test]
fn move_no_replace_never_overwrites() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.txt"), b"source");
    write(&t.path().join("b.txt"), b"existing");
    let err = move_no_replace(&t.path().join("a.txt"), &t.path().join("b.txt")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(t.path().join("a.txt")).unwrap(), b"source");
    assert_eq!(fs::read(t.path().join("b.txt")).unwrap(), b"existing");
}

#[test]
fn cross_device_errors_are_recognized() {
    assert!(is_cross_device(&io::Error::from(
        io::ErrorKind::CrossesDevices
    )));
    assert!(!is_cross_device(&io::Error::from(io::ErrorKind::NotFound)));
}

#[test]
fn cache_put_and_restore_round_trip() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("docs/report.pdf");
    write(&file, b"report");
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let entry = cache.put(&file, 6, "h", NOW).unwrap();
    assert!(!file.exists());
    assert_eq!(cache.entries().len(), 1);
    assert_eq!(cache.total_bytes(), 6);
    assert_eq!(cache.restore(&entry).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), b"report");
    assert!(cache.entries().is_empty());
}

#[test]
fn cache_restore_never_overwrites() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("a.txt");
    write(&file, b"old");
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let entry = cache.put(&file, 3, "h", NOW).unwrap();
    write(&file, b"new file in the same place");
    assert!(cache.restore(&entry).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"new file in the same place");
    assert_eq!(cache.entries().len(), 1, "entry stays restorable");
}

#[test]
fn cache_manifest_survives_reopen() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("a.txt");
    write(&file, b"keep me");
    let dir = t.path().join("cache");
    let entry = DeletionCache::open(&dir)
        .unwrap()
        .put(&file, 7, "h", NOW)
        .unwrap();
    let mut reopened = DeletionCache::open(&dir).unwrap();
    assert_eq!(reopened.entries().len(), 1);
    reopened.restore(&entry).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"keep me");
}

fn entry(id: &str, size: u64, deleted_at: i64) -> CacheEntry {
    CacheEntry {
        id: id.into(),
        original: PathBuf::from(id),
        name: id.into(),
        size,
        deleted_at,
        hash: String::new(),
    }
}

#[test]
fn evictions_respect_size_and_age_oldest_first() {
    let e = vec![
        entry("old", 10, NOW - 100),
        entry("mid", 10, NOW - 50),
        entry("new", 10, NOW),
    ];
    assert!(select_evictions(&e, 30, 1_000, NOW).is_empty());
    assert_eq!(select_evictions(&e, 25, 1_000, NOW), ["old"]);
    assert_eq!(select_evictions(&e, 1_000, 60, NOW), ["old"]);
    assert_eq!(select_evictions(&e, 5, 1_000, NOW), ["old", "mid", "new"]);
}

#[test]
fn eviction_uses_the_trash_and_keeps_entries_it_could_not_trash() {
    let t = tempfile::tempdir().unwrap();
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    for n in ["a.txt", "b.txt"] {
        write(&t.path().join(n), n.as_bytes());
    }
    let a = cache.put(&t.path().join("a.txt"), 5, "h", NOW).unwrap();
    let b = cache.put(&t.path().join("b.txt"), 5, "h", NOW).unwrap();
    let trashed = RefCell::new(Vec::new());
    let trash = |p: &Path| {
        if p.ends_with("b.txt") {
            return Err("trash unavailable".to_string());
        }
        trashed.borrow_mut().push(p.to_path_buf());
        Ok(())
    };
    let results = cache.evict(&[a, b.clone()], &trash).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(trashed.borrow().len(), 1);
    assert_eq!(cache.entries().len(), 1);
    assert_eq!(
        cache.entries()[0].id,
        b,
        "failed eviction is never a permanent delete"
    );
}

#[test]
fn plan_refuses_to_remove_every_copy() {
    let (_t, r) = duplicate_pair();
    let all = r.groups[0].members.clone();
    assert_eq!(
        cleanup_plan(&r, &all, NOW).unwrap_err(),
        PlanError::WouldRemoveAll(r.groups[0].id)
    );
}

#[test]
fn plan_refuses_files_that_are_not_verified_duplicates() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("unique.txt"), b"only one");
    let r = scan_dir(t.path(), None);
    assert_eq!(
        cleanup_plan(&r, &[0], NOW).unwrap_err(),
        PlanError::NotDuplicate(0)
    );
    assert_eq!(cleanup_plan(&r, &[], NOW).unwrap_err(), PlanError::Empty);
    assert_eq!(
        cleanup_plan(&r, &[99], NOW).unwrap_err(),
        PlanError::Unknown(99)
    );
}

#[test]
fn plan_refuses_hard_linked_files() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.dat"), b"linked payload");
    fs::hard_link(t.path().join("a.dat"), t.path().join("a-link.dat")).unwrap();
    write(&t.path().join("z-copy.dat"), b"linked payload");
    let r = scan_dir(t.path(), None);
    let linked = *r.groups[0]
        .members
        .iter()
        .find(|&&m| r.files[m].links > 1)
        .unwrap();
    assert_eq!(
        cleanup_plan(&r, &[linked], NOW).unwrap_err(),
        PlanError::HardLinked(linked)
    );
}

#[test]
fn cleanup_moves_the_copy_to_the_cache_and_keeps_the_original() {
    let (t, mut r) = duplicate_pair();
    let copy = id(&r, "copy.bin");
    let plan = cleanup_plan(&r, &[copy], NOW).unwrap();
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut r, ctx, NOW);
    assert!(
        matches!(res[0].outcome, Outcome::Cached(_)),
        "{:?}",
        res[0].outcome
    );
    assert!(!t.path().join("Downloads/copy.bin").exists());
    assert_eq!(
        fs::read(t.path().join("Docs/keep.bin")).unwrap(),
        b"precious bytes"
    );
    assert!(r.files[copy].removed);
    assert!(
        r.groups.is_empty(),
        "group with one copy left is no longer a duplicate"
    );
    assert_eq!(cache.entries().len(), 1);
}

#[test]
fn cleanup_is_blocked_when_the_file_changed_after_the_scan() {
    let (t, mut r) = duplicate_pair();
    let copy = id(&r, "copy.bin");
    let plan = cleanup_plan(&r, &[copy], NOW).unwrap();
    write(&t.path().join("Downloads/copy.bin"), b"edited bytes!!"); // same size, new content
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut r, ctx, NOW);
    assert!(matches!(res[0].outcome, Outcome::Blocked(_)));
    assert_eq!(
        fs::read(t.path().join("Downloads/copy.bin")).unwrap(),
        b"edited bytes!!"
    );
    assert!(cache.entries().is_empty());
}

#[test]
fn cleanup_is_blocked_when_the_kept_copy_disappeared() {
    let (t, mut r) = duplicate_pair();
    let copy = id(&r, "copy.bin");
    let plan = cleanup_plan(&r, &[copy], NOW).unwrap();
    fs::remove_file(t.path().join("Docs/keep.bin")).unwrap();
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut r, ctx, NOW);
    assert!(matches!(res[0].outcome, Outcome::Blocked(_)));
    assert!(
        t.path().join("Downloads/copy.bin").exists(),
        "the last copy is never removed"
    );
}

#[test]
fn expired_plans_are_blocked() {
    let (t, mut r) = duplicate_pair();
    let plan = cleanup_plan(&r, &[id(&r, "copy.bin")], NOW).unwrap();
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut r, ctx, NOW + PLAN_TTL_SECS + 1);
    assert!(matches!(res[0].outcome, Outcome::Blocked(_)));
    assert!(t.path().join("Downloads/copy.bin").exists());
}

#[test]
fn organize_moves_files_and_never_overwrites_a_destination_created_later() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("factura.pdf"), b"invoice");
    write(&dl.join("contrato.pdf"), b"contract");
    let mut r = scan_dir(&dl, Some(&dl));
    let dirs = KnownDirs {
        downloads: Some(dl.clone()),
        documents: Some(t.path().join("Documents")),
        ..Default::default()
    };
    let previews = preview_moves(&r.files, &dirs);
    let all: Vec<usize> = previews.iter().map(|p| p.file).collect();
    let plan = organize_plan(&r, &previews, &all, NOW).unwrap();
    // Someone creates the destination after the preview: it must not be overwritten.
    write(
        &t.path().join("Documents/Contratos/contrato.pdf"),
        b"someone else's",
    );
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut r, ctx, NOW);
    let outcome = |n: &str| {
        res.iter()
            .find(|o| r.files[o.file].name == n)
            .unwrap()
            .outcome
            .clone()
    };
    assert!(matches!(outcome("factura.pdf"), Outcome::Moved(_)));
    assert!(matches!(outcome("contrato.pdf"), Outcome::Blocked(_)));
    assert_eq!(
        fs::read(t.path().join("Documents/Facturas/factura.pdf")).unwrap(),
        b"invoice"
    );
    assert_eq!(
        fs::read(t.path().join("Documents/Contratos/contrato.pdf")).unwrap(),
        b"someone else's"
    );
    assert_eq!(fs::read(dl.join("contrato.pdf")).unwrap(), b"contract");
}

#[test]
fn organize_plan_refuses_conflicting_previews() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("nota.txt"), b"a");
    write(&t.path().join("Documents/Textos/nota.txt"), b"b");
    let r = scan_dir(&dl, Some(&dl));
    let dirs = KnownDirs {
        downloads: Some(dl.clone()),
        documents: Some(t.path().join("Documents")),
        ..Default::default()
    };
    let previews = preview_moves(&r.files, &dirs);
    assert_eq!(
        organize_plan(&r, &previews, &[0], NOW).unwrap_err(),
        PlanError::Conflict(0)
    );
}

// --- Review fixes (v0.3.0) ---------------------------------------------------

#[test]
fn plans_from_an_older_scan_are_blocked_instead_of_panicking() {
    let (t, r) = duplicate_pair();
    let plan = cleanup_plan(&r, &[id(&r, "copy.bin")], NOW).unwrap();
    // A newer scan of an empty folder: the plan's file IDs no longer exist.
    let empty = tempfile::tempdir().unwrap();
    let mut newer = scan_dir(empty.path(), None);
    let mut cache = DeletionCache::open(t.path().join("cache")).unwrap();
    let ctx = Exec {
        cache: &mut cache,
        trash: &no_trash,
        cancel: &AtomicBool::new(false),
    };
    let res = execute(plan, &mut newer, ctx, NOW);
    assert!(matches!(res[0].outcome, Outcome::Blocked(_)));
    assert!(t.path().join("Downloads/copy.bin").exists());
}

#[test]
fn cache_ignores_manifest_entries_that_point_outside_the_cache() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("cache");
    fs::create_dir_all(&dir).unwrap();
    write(&t.path().join("outside.txt"), b"not cached");
    let mut bad = entry("..", 10, NOW);
    bad.name = "outside.txt".into();
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec(&vec![bad]).unwrap(),
    )
    .unwrap();
    let cache = DeletionCache::open(&dir).unwrap();
    assert!(cache.entries().is_empty());
    assert!(t.path().join("outside.txt").exists());
}

#[cfg(windows)]
#[test]
fn recycle_bin_check_refuses_what_it_cannot_hold() {
    let t = tempfile::tempdir().unwrap();
    assert!(fmf_core::fsops::recycle_bin_accepts(t.path(), u64::MAX).is_err());
}

#[cfg(windows)]
#[test]
fn recycle_bin_check_accepts_a_small_file_on_a_local_drive() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(fmf_core::fsops::recycle_bin_accepts(t.path(), 1), Ok(()));
}

#[test]
fn cache_ignores_entries_whose_restore_path_does_not_match_the_stored_file() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("cache");
    write(&dir.join("a1/report.pdf"), b"cached");
    let mut bad = entry("a1", 6, NOW);
    bad.name = "report.pdf".into();
    // Tampered: restores under another name (e.g. into a startup folder as an .exe).
    bad.original = t.path().join("elsewhere/run.exe");
    let mut relative = bad.clone();
    relative.original = PathBuf::from("report.pdf");
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec(&vec![bad, relative]).unwrap(),
    )
    .unwrap();
    assert!(DeletionCache::open(&dir).unwrap().entries().is_empty());
}

#[test]
fn evictions_do_not_overflow_on_tampered_sizes_and_dates() {
    let a = entry("a", u64::MAX, i64::MIN);
    let b = entry("b", u64::MAX, NOW);
    let out = select_evictions(&[a, b], 10, 30 * 86_400, NOW);
    assert_eq!(out, vec!["a".to_string(), "b".to_string()]);
}
