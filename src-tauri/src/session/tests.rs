//! The whole flow of the app without a window, named after the findings of AUDIT.md.
//! Synthetic temp folders only; the data folder of the real app is never opened.

use super::*;
use std::sync::mpsc;

struct App {
    t: tempfile::TempDir,
    s: Session,
}

const DOWNLOADS: usize = 0;
const DOCUMENTS: usize = 1;

fn open(t: &Path, writes: bool) -> Session {
    let known = KnownDirs {
        downloads: Some(t.join("Downloads")),
        documents: Some(t.join("Documents")),
        ..Default::default()
    };
    Session::open(t.join("data"), known, writes).unwrap()
}

/// `files` are (path below the temp folder, content).
fn app(writes: bool, files: &[(&str, &[u8])]) -> App {
    let t = tempfile::tempdir().unwrap();
    for d in ["Downloads", "Documents"] {
        fs::create_dir(t.path().join(d)).unwrap();
    }
    for (p, content) in files {
        put(t.path(), p, content);
    }
    let s = open(t.path(), writes);
    App { t, s }
}

fn put(t: &Path, p: &str, content: &[u8]) {
    let p = t.join(p);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn analyze(s: &Session, ids: &[usize]) {
    let cfg = s.prepare_scan(ids.to_vec()).unwrap();
    assert_eq!(s.run_scan(cfg, |_| ()), ScanEnd::Done);
}

fn file(s: &Session, name: &str) -> FileRow {
    let mut p = s.files(name, None, None, 0).unwrap();
    p.items.retain(|f| f.file.name == name);
    p.items.remove(0)
}

/// Journal line of an operation that never got a result.
fn pending(s: &Session, id: &str, kind: &str, at: i64, seq: usize, file: &str, detail: &str) {
    let item = Item {
        file: file.into(),
        size: 1,
        status: history::PENDING.into(),
        detail: detail.into(),
    };
    let (id, kind) = (id.into(), kind.into());
    let event = Event {
        id,
        at,
        kind,
        seq,
        item,
    };
    s.log(&event).unwrap();
}

const PAIR: &[(&str, &[u8])] = &[
    ("Downloads/copy.bin", b"precious"),
    ("Documents/keep.bin", b"precious"),
];

// --- Writes are off until the second audit ------------------------------------

#[test]
fn a_diagnostic_build_prepares_plans_but_changes_nothing() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let plan = a.s.cleanup_plan(&[file(&a.s, "copy.bin").file.id]).unwrap();
    assert!(a.s.status().write_block.is_some());
    assert!(a.s.execute(&plan.id).err().unwrap().contains("diagnóstico"));
    assert!(a.s.restore("any").err().unwrap().contains("diagnóstico"));
    assert!(a.t.path().join("Downloads/copy.bin").exists());
}

#[cfg(not(windows))]
#[test]
fn a_platform_that_cannot_lock_files_changes_nothing_even_with_writes_on() {
    let a = app(true, PAIR);
    assert!(a.s.status().write_block.is_some());
}

// --- F01, F03, F06, F10: plan, execute, restore ---------------------------------

#[cfg(windows)]
#[test]
fn a_copy_is_removed_once_and_comes_back_byte_by_byte() {
    let a = app(true, PAIR);
    let copy = a.t.path().join("Downloads/copy.bin");
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let plan = a.s.cleanup_plan(&[file(&a.s, "copy.bin").file.id]).unwrap();
    let done = a.s.execute(&plan.id).unwrap();
    assert!(matches!(done.results[0].outcome, Outcome::Cached(_)));
    assert_eq!(done.warning, None);
    assert!(!copy.exists());
    assert_eq!(a.s.overview().unwrap().summary.redundant_copies, 0);
    assert!(a.s.execute(&plan.id).is_err(), "a plan runs once");

    let cached = a.s.cache_view(0).unwrap().entries.items.remove(0);
    assert!(cached.restorable && !cached.old);
    a.s.restore(&cached.id).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"precious");
    assert!(
        a.s.status().stale,
        "the analysis no longer matches the disk"
    );
    let log = a.s.history_page(0).unwrap();
    let seen: Vec<_> = log
        .records
        .iter()
        .map(|r| (r.kind.as_str(), r.done, r.items[0].status.as_str()))
        .collect();
    let restored = ("restore", true, "restored");
    let removed = ("cleanup", true, "cached");
    assert_eq!(seen, [restored, removed, ("scan", true, "done")]);
}

#[cfg(windows)]
#[test]
fn f03_after_organizing_the_session_equals_a_new_analysis() {
    let files: &[(&str, &[u8])] = &[
        ("Downloads/factura.pdf", b"four"),
        ("Documents/conservada.pdf", b"four"),
    ];
    let a = app(true, files);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let id = file(&a.s, "factura.pdf").file.id;
    let plan = a.s.organize_plan(&[id]).unwrap();
    let done = a.s.execute(&plan.id).unwrap();
    let moved = &done.results[0].outcome;
    assert!(matches!(moved, Outcome::Moved(_)), "{moved:?}");
    let seen = |s: &Session| {
        let tiles = |key| {
            let e = s.explore("folder", key).unwrap();
            let tile = |t: &fmf_core::explore::GroupTile| (t.name.clone(), t.bytes);
            e.tiles.iter().map(tile).collect::<Vec<_>>()
        };
        let overview = serde_json::to_value(s.overview().unwrap()).unwrap();
        (overview, tiles("0"), tiles("1"))
    };
    let session = seen(&a.s);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    assert_eq!(session, seen(&a.s));
}

#[cfg(windows)]
#[test]
fn f09_two_confirmations_at_once_run_the_plan_once() {
    let a = app(true, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let plan = a.s.cleanup_plan(&[file(&a.s, "copy.bin").file.id]).unwrap();
    let ran = std::thread::scope(|scope| {
        let run = || a.s.execute(&plan.id).is_ok();
        let runs: Vec<_> = (0..8).map(|_| scope.spawn(run)).collect();
        runs.into_iter()
            .map(|r| r.join().unwrap())
            .filter(|ok| *ok)
            .count()
    });
    assert_eq!(ran, 1);
    assert_eq!(a.s.cache_view(0).unwrap().entries.total, 1);
}

#[cfg(windows)]
#[test]
fn f10_two_restores_in_the_same_second_are_both_recorded() {
    let a = app(
        true,
        &[
            ("Downloads/a.bin", b"precious"),
            ("Downloads/b.bin", b"precious"),
            ("Documents/keep.bin", b"precious"),
        ],
    );
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let ids = ["a.bin", "b.bin"].map(|n| file(&a.s, n).file.id);
    let plan = a.s.cleanup_plan(&ids).unwrap();
    a.s.execute(&plan.id).unwrap();
    for e in a.s.cache_view(0).unwrap().entries.items {
        a.s.restore(&e.id).unwrap();
    }
    let log = a.s.history_page(0).unwrap();
    let restores = log.records.iter().filter(|r| r.kind == "restore");
    assert_eq!(restores.count(), 2);
}

#[cfg(windows)]
#[test]
fn f10_nothing_changes_when_the_history_cannot_be_written() {
    let a = app(true, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let plan = a.s.cleanup_plan(&[file(&a.s, "copy.bin").file.id]).unwrap();
    let log = a.t.path().join("data/history.jsonl");
    fs::remove_file(&log).unwrap();
    fs::create_dir(&log).unwrap();
    let done = a.s.execute(&plan.id).unwrap();
    assert!(matches!(done.results[0].outcome, Outcome::Blocked(_)));
    assert!(a.t.path().join("Downloads/copy.bin").exists());
}

#[test]
fn f10_interrupted_operations_are_settled_when_the_app_opens_again() {
    let a = app(true, PAIR);
    let p = |x: &str| a.t.path().join(x).display().to_string();
    pending(&a.s, "x", "cleanup", 5, 0, &p("Downloads/copy.bin"), "");
    pending(&a.s, "x", "cleanup", 5, 1, &p("Downloads/lost.bin"), "");
    let moved = p("Documents/keep.bin");
    pending(&a.s, "y", "organize", 6, 0, &p("Downloads/gone"), &moved);
    let App { t, s } = a;
    drop(s);
    let s = open(t.path(), true);
    let log = s.history_page(0).unwrap();
    let items = log.records.iter().flat_map(|r| &r.items);
    let states: Vec<_> = items.map(|i| i.status.as_str()).collect();
    assert_eq!(states, ["moved", "blocked", "unknown"]);
    assert!(s.status().notices[0].contains("3 operaciones"));
    drop(s);
    let notices = open(t.path(), true).status().notices;
    assert!(notices.is_empty(), "they are settled only once");
}

#[test]
fn f06_a_second_window_can_only_look() {
    let a = app(true, PAIR);
    let second = open(a.t.path(), true);
    assert!(second.status().write_block.is_some());
    pending(&a.s, "x", "cleanup", 5, 0, "somewhere", "");
    second.settle_interrupted();
    let log = second.history_page(0).unwrap();
    assert!(
        !log.records[0].done,
        "the first window may be working on it"
    );
}

// --- F08: tracker ---------------------------------------------------------------

#[test]
fn f08_the_state_and_scope_of_the_tracker_are_the_real_ones() {
    let a = app(false, PAIR);
    let path = |d: &str| a.t.path().join(d).display().to_string();
    assert!(a.s.watch(true, |_| ()).is_err(), "nothing analyzed yet");
    analyze(&a.s, &[DOWNLOADS]);
    assert!(a.s.status().watched.is_empty());
    a.s.watch(true, |_| ()).unwrap();
    assert_eq!(a.s.status().watched, [path("Downloads")], "no event needed");
    analyze(&a.s, &[DOCUMENTS]);
    a.s.follow_results(|_| ());
    assert_eq!(a.s.status().watched, [path("Documents")]);
    a.s.watch(false, |_| ()).unwrap();
    assert!(a.s.status().watched.is_empty());
    analyze(&a.s, &[DOWNLOADS]);
    a.s.follow_results(|_| ());
    assert!(a.s.status().watched.is_empty(), "it stays paused");
}

#[test]
fn f08_a_change_makes_the_index_outdated_until_the_next_analysis() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS]);
    let (tx, rx) = mpsc::channel();
    a.s.watch(true, move |b| drop(tx.send(b))).unwrap();
    assert!(!a.s.status().stale);
    put(a.t.path(), "Downloads/new.txt", b"x");
    a.s.record(rx.recv_timeout(Duration::from_secs(10)).unwrap());
    assert!(a.s.status().stale);
    assert!(a.s.changes()[0].path.ends_with("new.txt"));
    for c in &mut lock(&a.s.inner).changes {
        c.at -= 60; // it happened well before the next analysis
    }
    analyze(&a.s, &[DOWNLOADS]);
    assert!(!a.s.status().stale && a.s.changes().is_empty());
}

#[test]
fn f08_lost_notifications_are_shown_and_make_the_index_outdated() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS]);
    a.s.record(Batch {
        changes: vec![],
        lost: Some("unidad retirada".into()),
    });
    let s = a.s.status();
    assert!(s.stale);
    assert_eq!(s.tracker_warning.as_deref(), Some("unidad retirada"));
}

// --- F09: bounded answers and exclusion -------------------------------------------

#[test]
fn f09_a_large_group_is_sent_in_pages() {
    let a = app(false, &[]);
    for i in 0..120 {
        put(a.t.path(), &format!("Downloads/{i}.bin"), b"same");
    }
    put(a.t.path(), "Documents/keep.bin", b"same");
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let id = a.s.groups(None, 0, None).unwrap().items[0].id;
    let g = a.s.group(id, 0).unwrap();
    assert_eq!((g.group.files, g.members.items.len()), (121, PAGE));
    assert_eq!(g.members.items[0].name, "keep.bin");
    assert_eq!(a.s.group(id, 2).unwrap().members.items.len(), 21);
    assert!(a.s.group(id, usize::MAX).unwrap().members.items.is_empty());
    assert_eq!(a.s.suggested(id).unwrap().len(), 120);
    let tiles = a.s.explore("folder", "0").unwrap().tiles;
    assert_eq!((tiles.len(), tiles[0].copies), (1, 120));
}

#[test]
fn f09_scans_and_changes_exclude_each_other() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let id = file(&a.s, "copy.bin").file.id;
    let work = a.s.begin(Job::Change).unwrap();
    assert!(a.s.prepare_scan(vec![0]).is_err());
    assert!(a.s.cleanup_plan(&[id]).is_err());
    assert!(a.s.begin(Job::Change).is_err());
    assert!(a.s.overview().is_ok(), "reading is still possible");
    drop(work);
    let cfg = a.s.prepare_scan(vec![0]).unwrap();
    assert!(a.s.begin(Job::Change).is_err());
    a.s.run_scan(cfg, |_| ());
    assert_eq!(a.s.status().busy, None);
}

#[test]
fn a_plan_is_refused_if_the_results_changed_while_it_was_being_built() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let old = a.s.results().unwrap();
    let copy = file(&a.s, "copy.bin").file.id;
    let plan = plan::cleanup_plan(&old.report, &[copy], now()).unwrap();
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    assert!(a.s.propose(plan, &old).is_err());
}

// --- F04, F12: what the lists say ---------------------------------------------------

#[test]
fn f04_search_tells_hard_links_from_unique_files() {
    let a = app(false, &[("Downloads/budget.txt", b"x")]);
    let d = a.t.path().join("Downloads");
    fs::hard_link(d.join("budget.txt"), d.join("budget (1).txt")).unwrap();
    analyze(&a.s, &[DOWNLOADS]);
    let mut states = ["budget.txt", "budget (1).txt"].map(|n| file(&a.s, n).status);
    states.sort_unstable();
    assert_eq!(states, ["linked", "unique"]);
    assert_eq!(a.s.overview().unwrap().summary.similar_groups, 0);
}

#[test]
fn f12_independent_files_leave_the_list_and_the_counter_but_can_be_reviewed() {
    let files: &[(&str, &[u8])] = &[
        ("Downloads/informe.txt", b"one"),
        ("Downloads/informe (1).txt", b"another"),
    ];
    let a = app(false, files);
    analyze(&a.s, &[DOWNLOADS]);
    let key = a.s.similar(0, None, false).unwrap().group.unwrap().key;
    let save = |key: &str, choice: &str| a.s.save_context(key.into(), choice.into());
    assert!(save("informe.txt", "independent").is_err(), "not a group");
    assert!(save(&key, "delete").is_err());
    save(&key, "independent").unwrap();
    let after = a.s.similar(0, None, false).unwrap();
    assert!(after.group.is_none());
    assert_eq!((after.total, after.hidden), (0, 1));
    assert_eq!(a.s.overview().unwrap().summary.similar_groups, 0);
    assert_eq!(file(&a.s, "informe.txt").status, "unique");
    let hidden = a.s.similar(0, None, true).unwrap().group.unwrap();
    assert_eq!(hidden.key, key);
    // The answer survives a restart and can be taken back.
    let App { t, s } = a;
    drop(s);
    let s = open(t.path(), false);
    analyze(&s, &[DOWNLOADS]);
    assert_eq!(s.overview().unwrap().summary.similar_groups, 0);
    s.save_context(key, "later".into()).unwrap();
    assert_eq!(s.overview().unwrap().summary.similar_groups, 1);
}

#[test]
fn the_filter_of_the_map_reaches_the_list_of_groups() {
    let files: &[(&str, &[u8])] = &[
        ("Downloads/a.pdf", b"doc"),
        ("Documents/a.pdf", b"doc"),
        ("Downloads/b.mp4", b"movie"),
        ("Documents/b.mp4", b"movie"),
    ];
    let a = app(false, files);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let names = |dim: &str, key: &str| {
        let bucket = Some((dim.to_string(), key.to_string()));
        let groups = a.s.groups(bucket, 0, None).unwrap().items;
        groups.into_iter().map(|g| g.keep.name).collect::<Vec<_>>()
    };
    assert_eq!(names("type", "video"), ["b.mp4"]);
    assert_eq!(names("folder", "0").len(), 2);
    assert!(names("folder", "1").is_empty(), "those copies are kept");
}

#[test]
fn keeping_another_copy_changes_the_overview_and_drops_the_pending_plan() {
    let a = app(false, PAIR);
    analyze(&a.s, &[DOWNLOADS, DOCUMENTS]);
    let label = || a.s.overview().unwrap().summary.by_folder[0].label.clone();
    assert_eq!(label(), "Descargas");
    let copy = file(&a.s, "copy.bin");
    a.s.cleanup_plan(&[copy.file.id]).unwrap();
    a.s.choose_keeper(copy.group.unwrap(), copy.file.id)
        .unwrap();
    assert_eq!(label(), "Documentos");
    assert!(lock(&a.s.inner).pending.is_none());
}

// --- F14 and settings ---------------------------------------------------------------

#[test]
fn f14_a_cancelled_scan_is_not_a_failed_one_and_neither_blocks_the_next() {
    let a = app(false, PAIR);
    let cfg = a.s.prepare_scan(vec![DOWNLOADS]).unwrap();
    a.s.cancel();
    assert_eq!(a.s.run_scan(cfg, |_| ()), ScanEnd::Cancelled);
    let cfg = a.s.prepare_scan(vec![DOWNLOADS]).unwrap();
    let end = a.s.run_scan(cfg, |_| panic!("expected by this test"));
    assert!(matches!(end, ScanEnd::Failed(_)), "{end:?}");
    assert!(!a.s.status().has_results);
    analyze(&a.s, &[DOWNLOADS]);
}

#[test]
fn settings_survive_a_restart_and_reject_unknown_values() {
    let App { t, s } = app(false, &[]);
    assert_eq!(s.settings(), Settings::default());
    s.set_identity("blacklight").unwrap();
    s.save_limits(2.5, 7).unwrap();
    assert!(s.set_identity("../../evil").is_err());
    assert!(s.save_limits(0.0, 7).is_err());
    drop(s);
    let s = open(t.path(), false);
    let saved = s.settings();
    assert_eq!(saved.identity, "blacklight");
    assert_eq!((saved.cache_max_gb, saved.cache_max_days), (2.5, 7));
    drop(s);
    // As written by 0.3.0, without an identity.
    let file = t.path().join("data/settings.json");
    fs::write(&file, br#"{"cache_max_gb":5,"cache_max_days":30}"#).unwrap();
    assert_eq!(open(t.path(), false).settings(), Settings::default());
    fs::write(&file, b"{ damaged").unwrap();
    let s = open(t.path(), false);
    assert_eq!(s.settings(), Settings::default());
    assert_eq!(s.status().notices.len(), 1);
}
