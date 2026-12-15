//! Regressions for the independent audit (AUDIT.md), named after its findings.
//! Synthetic temp folders only.

use fmf_core::cache::DeletionCache;
use fmf_core::explore::explore;
use fmf_core::history::{self, Event, Item};
use fmf_core::organize::{KnownDirs, preview_moves};
use fmf_core::plan::{
    Action, Exec, OpResult, Outcome, Plan, apply, cleanup_plan, execute, organize_plan,
};
use fmf_core::scan::{
    KeepReason, Phase, Root, ScanConfig, ScanError, ScanReport, SkipReason, scan,
};
use fmf_core::similar::find_similar;
use fmf_core::summary::summarize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const NOW: i64 = 1_800_000_000;
static GO: AtomicBool = AtomicBool::new(false);

fn write(p: &Path, content: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn cfg(roots: &[(&Path, &str)], downloads: &Path) -> ScanConfig {
    ScanConfig {
        roots: roots
            .iter()
            .map(|(p, l)| Root::new(p.to_path_buf(), *l))
            .collect(),
        downloads: Some(downloads.to_path_buf()),
        exclude: vec![],
        threads: 2,
    }
}

fn scan_all(roots: &[(&Path, &str)], downloads: &Path) -> ScanReport {
    scan(&cfg(roots, downloads), &GO, &|_| {}).unwrap()
}

fn id(r: &ScanReport, name: &str) -> usize {
    r.files.iter().find(|f| f.name == name).unwrap().id
}

fn cache_in(t: &Path) -> DeletionCache {
    DeletionCache::open(t.join("cache"), 1 << 30).unwrap()
}

/// Runs a plan and updates the report, as the app does.
fn run(plan: Plan, r: &mut ScanReport, t: &Path) -> Vec<OpResult> {
    let ctx = Exec {
        cache: &mut cache_in(t),
        journal: &mut |_, _, _| Ok(()),
        cancel: &GO,
    };
    let res = execute(plan, r.id, ctx, NOW);
    apply(r, &res);
    res
}

fn is_blocked(res: &[OpResult]) -> bool {
    res.iter().all(|r| matches!(r.outcome, Outcome::Blocked(_)))
}

/// Downloads/copy.bin and Docs/keep.bin, identical and with the same date.
struct Pair {
    t: tempfile::TempDir,
    copy: PathBuf,
    keep: PathBuf,
    r: ScanReport,
}

fn pair() -> Pair {
    let t = tempfile::tempdir().unwrap();
    let copy = t.path().join("Downloads/copy.bin");
    let keep = t.path().join("Docs/keep.bin");
    write(&copy, b"precious bytes");
    write(&keep, b"precious bytes");
    same_date(&keep, &copy);
    let r = scan_all(&[(t.path(), "T")], &t.path().join("Downloads"));
    assert_eq!(r.groups.len(), 1);
    Pair { t, copy, keep, r }
}

fn same_date(from: &Path, to: &Path) {
    set_date(to, fs::metadata(from).unwrap().modified().unwrap());
}

fn set_date(p: &Path, when: std::time::SystemTime) {
    let f = fs::File::options().write(true).open(p).unwrap();
    f.set_modified(when).unwrap();
}

/// A plan that moves Downloads/factura.pdf to Documents/Facturas.
fn move_plan(t: &Path, roots: &[(&Path, &str)]) -> (ScanReport, Plan) {
    let dirs = KnownDirs {
        downloads: Some(t.join("Downloads")),
        documents: Some(t.join("Documents")),
        ..Default::default()
    };
    let r = scan_all(roots, &t.join("Downloads"));
    let previews = preview_moves(&r.files, &dirs);
    let plan = organize_plan(&r, &previews, &[id(&r, "factura.pdf")], NOW).unwrap();
    (r, plan)
}

// --- F01: the object moved is the object approved ---------------------------

#[test]
fn f01_organize_does_not_move_another_file_with_the_same_path_size_and_date() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    let f = dl.join("factura.pdf");
    write(&f, b"approved");
    let (mut r, plan) = move_plan(t.path(), &[(&dl, "Descargas")]);
    let when = fs::metadata(&f).unwrap().modified().unwrap();
    // Renamed, not deleted: the file system must not be able to reuse its identifier.
    fs::rename(&f, t.path().join("aside")).unwrap();
    write(&f, b"impostor");
    set_date(&f, when);
    assert!(is_blocked(&run(plan, &mut r, t.path())));
    assert_eq!(fs::read(&f).unwrap(), b"impostor");
}

#[test]
fn f01_organize_does_not_move_a_file_edited_after_approval_even_with_its_old_date() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    let f = dl.join("factura.pdf");
    write(&f, b"approved");
    let (mut r, plan) = move_plan(t.path(), &[(&dl, "Descargas")]);
    let when = fs::metadata(&f).unwrap().modified().unwrap();
    write(&f, b"editedit");
    set_date(&f, when);
    assert!(is_blocked(&run(plan, &mut r, t.path())));
    assert!(f.exists());
}

#[test]
fn f01_cleanup_refuses_when_the_kept_copy_became_a_link_to_the_removed_one() {
    let mut p = pair();
    let plan = cleanup_plan(&p.r, &[id(&p.r, "copy.bin")], NOW).unwrap();
    fs::remove_file(&p.keep).unwrap();
    fs::hard_link(&p.copy, &p.keep).unwrap();
    assert!(is_blocked(&run(plan, &mut p.r, p.t.path())));
    assert!(p.copy.exists() && p.keep.exists());
}

#[test]
fn f01_cleanup_refuses_when_the_kept_copy_is_another_identical_file() {
    let mut p = pair();
    let plan = cleanup_plan(&p.r, &[id(&p.r, "copy.bin")], NOW).unwrap();
    fs::rename(&p.keep, p.t.path().join("aside")).unwrap();
    write(&p.keep, b"precious bytes");
    same_date(&p.copy, &p.keep);
    assert!(is_blocked(&run(plan, &mut p.r, p.t.path())));
    assert!(p.copy.exists());
}

#[test]
fn f01_a_plan_is_not_built_for_a_file_replaced_after_the_scan() {
    let p = pair();
    fs::rename(&p.copy, p.t.path().join("aside")).unwrap();
    write(&p.copy, b"precious bytes");
    same_date(&p.keep, &p.copy);
    assert!(cleanup_plan(&p.r, &[id(&p.r, "copy.bin")], NOW).is_err());
}

/// Where an object cannot be locked, the whole write path must refuse to act.
#[cfg(unix)]
#[test]
fn f01_every_change_is_refused_on_this_platform() {
    let mut p = pair();
    let plan = cleanup_plan(&p.r, &[id(&p.r, "copy.bin")], NOW).unwrap();
    assert!(is_blocked(&run(plan, &mut p.r, p.t.path())));
    assert!(p.copy.exists() && p.keep.exists());
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("factura.pdf"), b"invoice");
    let (mut r, plan) = move_plan(t.path(), &[(&dl, "Descargas")]);
    assert!(is_blocked(&run(plan, &mut r, t.path())));
    assert!(dl.join("factura.pdf").exists());
}

// --- Keeping another copy moves the figures ----------------------------------

#[test]
fn choosing_another_copy_moves_its_bytes_to_the_folder_that_loses_them() {
    let t = tempfile::tempdir().unwrap();
    let (dl, docs) = (t.path().join("Downloads"), t.path().join("Documents"));
    write(&dl.join("download.bin"), b"four");
    write(&docs.join("original.bin"), b"four");
    let mut r = scan_all(&[(&dl, "Descargas"), (&docs, "Documentos")], &dl);
    let folder = |r: &ScanReport| summarize(r, 0, NOW).by_folder[0].label.clone();
    assert_eq!(folder(&r), "Descargas");
    let download = id(&r, "download.bin");
    assert!(!r.choose_keeper(r.groups[0].id, 999), "not a member");
    assert!(r.choose_keeper(r.groups[0].id, download));
    assert_eq!(folder(&r), "Documentos");
    assert_eq!(explore(&r, "folder", "0", NOW, 5).tiles, []);
    assert_eq!(
        explore(&r, "folder", "1", NOW, 5).tiles[0].name,
        "original.bin"
    );
    assert_eq!(r.keeper(&r.groups[0]), (download, KeepReason::Chosen));
    let plan = cleanup_plan(&r, &[id(&r, "original.bin")], NOW).unwrap();
    assert!(matches!(plan.ops[0].action, Action::Cache { keep, .. } if keep == download));
}

#[test]
fn the_reason_to_keep_a_copy_does_not_claim_it_is_older_when_dates_match() {
    let t = tempfile::tempdir().unwrap();
    let (a, b) = (t.path().join("a.bin"), t.path().join("sub/b.bin"));
    write(&a, b"same date");
    write(&b, b"same date");
    same_date(&a, &b);
    let r = scan_all(&[(t.path(), "T")], &t.path().join("Downloads"));
    assert_eq!(r.keeper(&r.groups[0]).1, KeepReason::ShortestPath);
}

// --- F04: one physical file, and files that could not be compared ------------

#[test]
fn f04_hard_links_are_not_reported_as_similar_files() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("budget.txt");
    write(&file, b"x");
    fs::hard_link(&file, t.path().join("budget (1).txt")).unwrap();
    let r = scan_all(&[(t.path(), "T")], t.path());
    assert!(find_similar(&r.files, &r.groups).is_empty());
    assert_eq!(r.files.iter().filter(|f| f.alias_of.is_some()).count(), 1);
    assert_eq!(summarize(&r, 0, NOW).analyzed_bytes, 1);
}

#[test]
fn f04_another_name_of_a_removed_file_takes_its_place_in_the_group() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.dat"), b"linked payload");
    fs::hard_link(t.path().join("a.dat"), t.path().join("b.dat")).unwrap();
    write(&t.path().join("c.dat"), b"linked payload");
    let mut r = scan_all(&[(t.path(), "T")], t.path());
    let alias = r.files.iter().find(|f| f.alias_of.is_some()).unwrap().id;
    let main = r.files[alias].alias_of.unwrap();
    r.remove(&[main].into());
    assert_eq!(r.groups.len(), 1, "two physical files are still identical");
    assert!(r.groups[0].members.contains(&alias));
    assert_eq!(r.files[alias].alias_of, None);
}

// --- F05: only the authorized folder is read ---------------------------------

#[test]
fn f05_folders_owned_by_tools_are_refused_as_roots_and_reported_as_children() {
    let t = tempfile::tempdir().unwrap();
    let git = t.path().join("repo/.git");
    write(&git.join("objects/aa"), b"object");
    for root in [git.clone(), git.join("objects")] {
        let r = scan_all(&[(&root, "Git")], t.path());
        assert!(r.files.is_empty());
        assert_eq!(r.skipped[0].reason, SkipReason::Managed);
    }
    let r = scan_all(&[(t.path(), "T")], t.path());
    assert_eq!(r.skipped[0].reason, SkipReason::Managed);
}

#[test]
fn f05_the_private_folder_of_the_app_is_refused_as_a_root() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("cache/x.bin"), b"cached");
    let mut c = cfg(&[(&t.path().join("cache"), "Cache")], t.path());
    c.exclude = vec![t.path().to_path_buf()];
    let r = scan(&c, &GO, &|_| {}).unwrap();
    assert!(r.files.is_empty());
}

#[cfg(unix)]
#[test]
fn f05_a_root_that_is_a_symlink_is_not_read() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("outside/secret.txt"), b"out of scope");
    let root = t.path().join("root");
    std::os::unix::fs::symlink(t.path().join("outside"), &root).unwrap();
    let r = scan_all(&[(&root, "Root")], &root);
    assert!(r.files.is_empty());
    assert_eq!(r.skipped[0].reason, SkipReason::Link);
}

// --- F09: second level of the map --------------------------------------------

#[test]
fn f09_the_groups_of_a_bucket_add_up_to_the_bucket() {
    let t = tempfile::tempdir().unwrap();
    let (dl, docs) = (t.path().join("Downloads"), t.path().join("Documents"));
    for (i, size) in [900usize, 500, 300, 100, 50].iter().enumerate() {
        let body = vec![i as u8 + 1; *size];
        write(&docs.join(format!("g{i}.bin")), &body);
        write(&dl.join(format!("g{i}.bin")), &body);
        write(&dl.join(format!("g{i} (1).bin")), &body);
    }
    let r = scan_all(&[(&dl, "Descargas"), (&docs, "Documentos")], &dl);
    let s = summarize(&r, 0, NOW);
    for (dim, buckets) in [
        ("folder", &s.by_folder),
        ("type", &s.by_type),
        ("age", &s.by_age),
    ] {
        for b in buckets {
            let e = explore(&r, dim, &b.key, NOW, 2);
            assert_eq!(e.tiles.len(), 2);
            let bytes: u64 = e.tiles.iter().map(|t| t.bytes).sum();
            let copies: u64 = e.tiles.iter().map(|t| t.copies).sum();
            assert_eq!(bytes + e.rest_bytes, b.bytes, "{dim}");
            assert_eq!(copies + e.rest_copies, b.copies, "{dim}");
            assert_eq!(e.rest_groups, 3);
        }
    }
    let e = explore(&r, "folder", &s.by_folder[0].key, NOW, 2);
    assert_eq!((e.tiles[0].bytes, e.tiles[0].copies), (1800, 2));
    assert_eq!(explore(&r, "nonsense", "0", NOW, 2), Default::default());
}

// --- F10: journal ------------------------------------------------------------

fn event(id: &str, seq: usize, status: &str) -> Event {
    Event {
        id: id.into(),
        at: NOW,
        kind: "cleanup".into(),
        seq,
        item: Item {
            file: format!("file {seq}"),
            size: 1,
            status: status.into(),
            detail: String::new(),
        },
    }
}

#[test]
fn f10_identifiers_never_repeat() {
    let ids: std::collections::HashSet<_> = (0..1000).map(|_| history::new_id("restore")).collect();
    assert_eq!(ids.len(), 1000);
}

#[test]
fn f10_the_log_survives_a_torn_line_and_reports_it() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("history.jsonl");
    history::append(&log, &event("a", 0, "cached")).unwrap();
    let mut torn = fs::read(&log).unwrap();
    torn.extend_from_slice(br#"{"id":"b","at":18"#);
    fs::write(&log, torn).unwrap();
    history::append(&log, &event("c", 0, "cached")).unwrap();
    let l = history::read(&log, 0, 50).unwrap();
    assert_eq!(l.unreadable, 1);
    let ids: Vec<_> = l.records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["c", "a"]);
}

#[test]
fn f10_the_log_is_paginated_and_merges_each_operation() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("history.jsonl");
    for i in 0..7 {
        for seq in 0..2 {
            for status in ["pending", "cached"] {
                history::append(&log, &event(&format!("p{i}"), seq, status)).unwrap();
            }
        }
    }
    let l = history::read(&log, 1, 3).unwrap();
    assert_eq!(l.total, 7);
    let ids: Vec<_> = l.records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["p3", "p2", "p1"]);
    assert!(l.records.iter().all(|r| r.done && r.items.len() == 2));
    assert!(history::interrupted(&log).unwrap().is_empty());
}

#[test]
fn f10_an_operation_without_a_result_is_found_after_reopening() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("history.jsonl");
    for (seq, status) in [(0, "pending"), (0, "cached"), (1, "pending")] {
        history::append(&log, &event("x", seq, status)).unwrap();
    }
    assert!(!history::read(&log, 0, 5).unwrap().records[0].done);
    let open = history::interrupted(&log).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].seq, 1);
}

#[test]
fn f10_batches_written_by_0_3_0_are_still_read_even_with_repeated_ids() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("history.jsonl");
    let line = |id: &str, done: bool, file: &str| {
        let item = format!(r#"{{"file":"{file}","size":1,"status":"restored","detail":""}}"#);
        format!(r#"{{"id":"{id}","at":1,"kind":"restore","done":{done},"items":[{item}]}}"#)
    };
    let text = [
        line("plan", false, "x"),
        line("plan", true, "x"),
        line("restore-1", true, "a"),
        line("restore-1", true, "b"),
    ]
    .join("\n");
    fs::write(&log, text).unwrap();
    let l = history::read(&log, 0, 50).unwrap();
    let files: Vec<_> = l.records.iter().map(|r| r.items[0].file.as_str()).collect();
    assert_eq!(files, ["b", "a", "x"], "both restores of the same second");
}

#[test]
fn f10_nothing_is_touched_when_the_journal_cannot_be_written() {
    let p = pair();
    let plan = cleanup_plan(&p.r, &[id(&p.r, "copy.bin")], NOW).unwrap();
    let ctx = Exec {
        cache: &mut cache_in(p.t.path()),
        journal: &mut |_, _, _| Err(io::Error::other("disk full")),
        cancel: &GO,
    };
    let res = execute(plan, p.r.id, ctx, NOW);
    let Outcome::Blocked(why) = &res[0].outcome else {
        panic!("{res:?}")
    };
    assert!(why.contains("historial"), "{why}");
    assert!(p.copy.exists());
}

// --- F12: an answer belongs to the files it was given for --------------------

#[test]
fn f12_the_context_of_a_group_is_not_reused_for_other_files_with_the_same_name() {
    let key = |names: &[&str]| {
        let t = tempfile::tempdir().unwrap();
        for (i, n) in names.iter().enumerate() {
            write(&t.path().join(n), &vec![b'x'; i + 1]);
        }
        let r = scan_all(&[(t.path(), "T")], t.path());
        let first = find_similar(&r.files, &r.groups).remove(0).context_key;
        write(&t.path().join("informe final.txt"), b"one more version");
        let r = scan_all(&[(t.path(), "T")], t.path());
        let groups = find_similar(&r.files, &r.groups);
        assert_eq!(groups[0].members.len(), 3);
        assert_ne!(groups[0].context_key, first, "the group changed");
        first
    };
    let names = ["informe.txt", "informe (1).txt"];
    assert_ne!(key(&names), key(&names), "another folder");
}

// --- F14: honest progress and prompt cancellation ----------------------------

#[test]
fn f14_each_pass_counts_its_own_files() {
    let t = tempfile::tempdir().unwrap();
    // Two small duplicates, two big duplicates and one big file that only shares a size.
    for n in ["a", "b"] {
        write(&t.path().join(format!("small {n}")), b"small");
        write(&t.path().join(format!("big {n}")), &vec![7u8; 100_000]);
    }
    write(&t.path().join("big c"), &vec![8u8; 100_000]);
    let seen = std::sync::Mutex::new(Vec::new());
    scan(&cfg(&[(t.path(), "T")], t.path()), &GO, &|p| {
        if p.phase == Phase::Verifying {
            seen.lock().unwrap().push((p.pass, p.done, p.total));
        }
    })
    .unwrap();
    let seen = seen.into_inner().unwrap();
    let total = |pass| seen.iter().find(|s| s.0 == pass).unwrap().2;
    assert_eq!((total(1), total(2), total(3)), (5, 2, 2));
    for pass in 1..=3 {
        let last = seen.iter().rfind(|s| s.0 == pass).unwrap();
        assert_eq!(last.1, last.2, "pass {pass} ends complete");
    }
}

#[test]
fn f14_cancelling_stops_inside_a_large_folder() {
    let t = tempfile::tempdir().unwrap();
    for i in 0..1_100 {
        fs::write(t.path().join(i.to_string()), b"").unwrap();
    }
    let (cancel, last) = (AtomicBool::new(false), AtomicU64::new(0));
    let res = scan(&cfg(&[(t.path(), "T")], t.path()), &cancel, &|p| {
        last.store(p.files, Ordering::Relaxed);
        cancel.store(true, Ordering::Relaxed);
    });
    assert_eq!(res.unwrap_err(), ScanError::Cancelled);
    assert_eq!(last.into_inner(), 1, "no more entries were read");
}
