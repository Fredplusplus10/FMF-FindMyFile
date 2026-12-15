//! Native Windows regressions for the independent audit (AUDIT.md): junctions, concurrent
//! writers, swapped folders and the deletion cache. Synthetic temp folders only.
#![cfg(windows)]

use fmf_core::cache::DeletionCache;
use fmf_core::explore::{GroupTile, explore};
use fmf_core::fsops::{self, DirGuard, Locked};
use fmf_core::organize::{KnownDirs, preview_moves};
use fmf_core::plan::{Exec, OpResult, Outcome, Plan, apply, cleanup_plan, execute, organize_plan};
use fmf_core::scan::{Root, ScanConfig, ScanReport, SkipReason, scan};
use fmf_core::summary::summarize;
use std::fs;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const NOW: i64 = 1_800_000_000;
static GO: AtomicBool = AtomicBool::new(false);

fn write(p: &Path, content: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn junction(link: &Path, target: &Path) {
    let out = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn scan_all(roots: &[(&Path, &str)], downloads: &Path) -> ScanReport {
    let cfg = ScanConfig {
        roots: roots
            .iter()
            .map(|(p, l)| Root::new(p.to_path_buf(), *l))
            .collect(),
        downloads: Some(downloads.to_path_buf()),
        exclude: vec![],
        threads: 2,
    };
    scan(&cfg, &GO, &|_| {}).unwrap()
}

fn id(r: &ScanReport, name: &str) -> usize {
    r.files.iter().find(|f| f.name == name).unwrap().id
}

fn cache_in(t: &Path) -> DeletionCache {
    DeletionCache::open(t.join("cache"), 1 << 30).unwrap()
}

/// Runs a plan and updates the report, as the app does.
fn run(plan: Plan, r: &mut ScanReport, cache: &mut DeletionCache) -> Vec<OpResult> {
    let ctx = Exec {
        cache,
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

/// Downloads/copy.bin and Docs/keep.bin, identical, and the plan that removes the first.
fn pair() -> (tempfile::TempDir, ScanReport, Plan) {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("Downloads/copy.bin"), b"precious bytes");
    write(&t.path().join("Docs/keep.bin"), b"precious bytes");
    let r = scan_all(&[(t.path(), "T")], &t.path().join("Downloads"));
    let plan = cleanup_plan(&r, &[id(&r, "copy.bin")], NOW).unwrap();
    (t, r, plan)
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

// --- F01 ---------------------------------------------------------------------

#[test]
fn f01_a_file_open_for_writing_elsewhere_is_not_touched() {
    for busy in ["Downloads/copy.bin", "Docs/keep.bin"] {
        let (t, mut r, plan) = pair();
        let _writer = fs::File::options()
            .append(true)
            .open(t.path().join(busy))
            .unwrap();
        let res = run(plan, &mut r, &mut cache_in(t.path()));
        let Outcome::Blocked(why) = &res[0].outcome else {
            panic!("{busy}: {:?}", res[0].outcome)
        };
        assert!(why.contains("otro programa"), "{why}");
        assert!(t.path().join("Downloads/copy.bin").exists());
    }
}

#[test]
fn f01_a_folder_swapped_for_a_junction_blocks_the_operation() {
    let (t, mut r, plan) = pair();
    // The very same file, but the approved path now goes through a link.
    let (dl, real) = (t.path().join("Downloads"), t.path().join("Elsewhere"));
    fs::rename(&dl, &real).unwrap();
    junction(&dl, &real);
    assert!(is_blocked(&run(plan, &mut r, &mut cache_in(t.path()))));
    assert!(real.join("copy.bin").exists());
}

#[test]
fn f01_a_destination_swapped_for_a_junction_blocks_the_move() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("factura.pdf"), b"invoice");
    let (mut r, plan) = move_plan(t.path(), &[(&dl, "Descargas")]);
    let outside = t.path().join("Outside");
    fs::create_dir_all(&outside).unwrap();
    junction(&t.path().join("Documents"), &outside);
    assert!(is_blocked(&run(plan, &mut r, &mut cache_in(t.path()))));
    assert!(dl.join("factura.pdf").exists());
    let created = fs::read_dir(&outside).unwrap().count();
    assert_eq!(created, 0, "nothing is created there");
}

/// The destination folder itself is ordinary: it is one of its ancestors that now leads
/// somewhere else.
#[test]
fn f01_an_ancestor_of_the_destination_swapped_for_a_junction_blocks_the_move() {
    let t = tempfile::tempdir().unwrap();
    let (dl, docs) = (t.path().join("Downloads"), t.path().join("Documents"));
    write(&dl.join("factura.pdf"), b"invoice");
    fs::create_dir_all(docs.join("Facturas")).unwrap();
    let (mut r, plan) = move_plan(t.path(), &[(&dl, "Descargas")]);
    let outside = t.path().join("Outside");
    fs::rename(&docs, t.path().join("aside")).unwrap();
    fs::create_dir_all(outside.join("Facturas")).unwrap();
    junction(&docs, &outside);
    assert!(is_blocked(&run(plan, &mut r, &mut cache_in(t.path()))));
    assert!(dl.join("factura.pdf").exists());
    assert_eq!(fs::read_dir(outside.join("Facturas")).unwrap().count(), 0);
}

#[test]
fn f01_a_locked_file_cannot_be_changed_by_anyone_until_it_is_released() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("a/b/file.txt");
    let aside = t.path().join("aside");
    write(&f, b"held");
    let held = Locked::open(&fsops::target_of(&f).unwrap(), false).unwrap();
    assert!(fs::File::options().write(true).open(&f).is_err());
    assert!(fs::remove_file(&f).is_err());
    assert!(fs::rename(&f, &aside).is_err());
    // Its folders cannot be swapped either.
    assert!(fs::rename(t.path().join("a/b"), &aside).is_err());
    assert!(fs::rename(t.path().join("a"), &aside).is_err());
    drop(held);
    fs::rename(t.path().join("a"), &aside).unwrap();
}

#[test]
fn f01_a_guarded_folder_and_its_ancestors_stay_in_place() {
    let t = tempfile::tempdir().unwrap();
    let (top, dir) = (t.path().join("a"), t.path().join("a/b"));
    let aside = t.path().join("aside");
    fs::create_dir_all(&dir).unwrap();
    let guard = DirGuard::open(&dir).unwrap();
    assert!(fs::rename(&dir, &aside).is_err());
    assert!(fs::remove_dir(&dir).is_err());
    assert!(fs::rename(&top, &aside).is_err());
    drop(guard);
    fs::rename(&top, &aside).unwrap();
}

#[test]
fn f01_a_locked_file_is_moved_without_overwriting() {
    let t = tempfile::tempdir().unwrap();
    let (a, taken) = (t.path().join("a.txt"), t.path().join("dir/taken.txt"));
    write(&a, b"source");
    write(&taken, b"existing");
    let dir = DirGuard::open(taken.parent().unwrap()).unwrap();
    let file = || Locked::open_any(&a, true).unwrap();
    let e = file().move_into(&dir, "taken.txt".as_ref()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&taken).unwrap(), b"existing");
    file().move_into(&dir, "ñandú 文件.txt".as_ref()).unwrap();
    assert!(!a.exists());
    let moved = fs::read(t.path().join("dir/ñandú 文件.txt")).unwrap();
    assert_eq!(moved, b"source");
}

#[test]
fn f01_long_paths_are_moved_whole() {
    let t = tempfile::tempdir().unwrap();
    let deep: PathBuf = (0..12).fold(t.path().join("Downloads"), |p, _| {
        p.join("a-rather-long-folder-name")
    });
    write(&deep.join("copy.bin"), b"precious bytes");
    write(&t.path().join("Docs/keep.bin"), b"precious bytes");
    assert!(deep.as_os_str().len() > 260);
    let mut r = scan_all(&[(t.path(), "T")], &t.path().join("Downloads"));
    let plan = cleanup_plan(&r, &[id(&r, "copy.bin")], NOW).unwrap();
    let mut cache = cache_in(t.path());
    let res = run(plan, &mut r, &mut cache);
    let Outcome::Cached(entry) = &res[0].outcome else {
        panic!("{res:?}")
    };
    cache.restore(entry, &GO).unwrap();
    let back = fs::read(deep.join("copy.bin")).unwrap();
    assert_eq!(back, b"precious bytes");
}

// --- F03: after moving a file the session equals a fresh scan ----------------

fn assert_like_a_rescan(r: &ScanReport, roots: &[(&Path, &str)], dl: &Path) {
    let fresh = scan_all(roots, dl);
    let summary = |r: &ScanReport| serde_json::to_value(summarize(r, 0, NOW)).unwrap();
    assert_eq!(summary(r), summary(&fresh));
    let rows = |r: &ScanReport| {
        let live = r.files.iter().filter(|f| !f.removed);
        let mut v: Vec<_> = live
            .map(|f| (f.display.clone(), f.root, f.in_downloads, f.size))
            .collect();
        v.sort();
        v
    };
    assert_eq!(rows(r), rows(&fresh));
    let inspector = |r: &ScanReport, root: usize| {
        let e = explore(r, "folder", &root.to_string(), NOW, 10);
        let tile = |t: GroupTile| (t.name, t.copies, t.bytes);
        e.tiles.into_iter().map(tile).collect::<Vec<_>>()
    };
    for i in 0..roots.len() {
        assert_eq!(inspector(r, i), inspector(&fresh, i));
    }
}

#[test]
fn f03_a_file_moved_inside_the_analyzed_folders_changes_folder_everywhere() {
    let t = tempfile::tempdir().unwrap();
    let (dl, docs) = (t.path().join("Downloads"), t.path().join("Documents"));
    write(&dl.join("factura.pdf"), b"four");
    write(&docs.join("conservada.pdf"), b"four");
    let roots = [(dl.as_path(), "Descargas"), (docs.as_path(), "Documentos")];
    let (mut r, plan) = move_plan(t.path(), &roots);
    let res = run(plan, &mut r, &mut cache_in(t.path()));
    assert!(matches!(res[0].outcome, Outcome::Moved(_)), "{res:?}");
    assert_like_a_rescan(&r, &roots, &dl);
    assert_eq!(summarize(&r, 0, NOW).by_folder[0].label, "Documentos");
}

#[test]
fn f03_a_file_moved_out_of_the_analyzed_folders_leaves_the_results() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("factura.pdf"), b"four");
    write(&dl.join("sub/otra.pdf"), b"four");
    let roots = [(dl.as_path(), "Descargas")];
    let (mut r, plan) = move_plan(t.path(), &roots);
    let res = run(plan, &mut r, &mut cache_in(t.path()));
    assert!(matches!(res[0].outcome, Outcome::Moved(_)), "{res:?}");
    assert!(r.groups.is_empty());
    assert_like_a_rescan(&r, &roots, &dl);
}

// --- F04 ---------------------------------------------------------------------

#[test]
fn f04_a_file_that_cannot_be_read_is_unverified_not_different() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("informe.txt"), b"same size 1");
    write(&t.path().join("informe (1).txt"), b"same size 1");
    let _exclusive = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(t.path().join("informe (1).txt"))
        .unwrap();
    let r = scan_all(&[(t.path(), "T")], t.path());
    assert!(r.groups.is_empty());
    assert!(r.files[id(&r, "informe (1).txt")].unverified);
    assert_eq!(summarize(&r, 0, NOW).unverifiable, 1);
}

// --- F05 ---------------------------------------------------------------------

#[test]
fn f05_a_root_that_is_a_junction_is_not_read() {
    let t = tempfile::tempdir().unwrap();
    let (outside, root) = (t.path().join("outside"), t.path().join("root"));
    write(&outside.join("secret.txt"), b"out of scope");
    junction(&root, &outside);
    let r = scan_all(&[(&root, "Root")], &root);
    assert!(r.files.is_empty());
    assert_eq!(r.skipped[0].reason, SkipReason::Link);
}

#[test]
fn f05_a_junction_inside_the_root_is_not_followed_and_is_reported() {
    let t = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(&outside.path().join("secret.txt"), b"out of scope");
    write(&t.path().join("a.txt"), b"in scope");
    junction(&t.path().join("link"), outside.path());
    let r = scan_all(&[(t.path(), "T")], t.path());
    assert_eq!(r.files.len(), 1);
    assert_eq!(r.skipped[0].reason, SkipReason::Link);
}

// --- F06: deletion cache -----------------------------------------------------

fn cached_file(t: &Path) -> (DeletionCache, PathBuf, String) {
    let file = t.join("docs/report.pdf");
    write(&file, b"report");
    let mut cache = cache_in(t);
    let held = Locked::open_any(&file, true).unwrap();
    let hash = held.hash(&GO).unwrap().to_hex();
    let entry = cache.put(held, hash.as_str(), NOW).unwrap();
    assert!(!file.exists());
    (cache, file, entry)
}

#[test]
fn f06_restore_returns_the_exact_file_after_reopening() {
    let t = tempfile::tempdir().unwrap();
    let (cache, file, entry) = cached_file(t.path());
    drop(cache);
    let mut cache = cache_in(t.path());
    assert_eq!(cache.total_bytes(), 6);
    fs::remove_dir(file.parent().unwrap()).unwrap(); // the folder is created again
    assert_eq!(cache.restore(&entry, &GO).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), b"report");
    assert!(cache.entries().is_empty());
}

#[test]
fn f06_restore_never_overwrites() {
    let t = tempfile::tempdir().unwrap();
    let (mut cache, file, entry) = cached_file(t.path());
    write(&file, b"a newer file");
    assert!(cache.restore(&entry, &GO).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"a newer file");
    assert_eq!(cache.entries().len(), 1, "still restorable later");
}

#[test]
fn f06_restore_refuses_a_stored_file_that_changed() {
    let t = tempfile::tempdir().unwrap();
    let (mut cache, file, entry) = cached_file(t.path());
    let stored = cache.stored(&cache.entries()[0]);
    write(&stored, b"forged");
    assert!(cache.restore(&entry, &GO).is_err());
    assert!(!file.exists() && stored.exists());
}

#[test]
fn f06_restore_refuses_a_folder_that_now_leads_elsewhere() {
    let t = tempfile::tempdir().unwrap();
    let (mut cache, file, entry) = cached_file(t.path());
    let (docs, elsewhere) = (file.parent().unwrap(), t.path().join("elsewhere"));
    fs::rename(docs, &elsewhere).unwrap();
    junction(docs, &elsewhere);
    assert!(cache.restore(&entry, &GO).is_err());
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(cache.entries().len(), 1);
}

#[test]
fn f06_restore_refuses_when_an_ancestor_now_leads_elsewhere() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("top/docs/report.pdf");
    write(&file, b"report");
    let mut cache = cache_in(t.path());
    let held = Locked::open_any(&file, true).unwrap();
    let hash = held.hash(&GO).unwrap().to_hex();
    let entry = cache.put(held, hash.as_str(), NOW).unwrap();
    let (top, elsewhere) = (t.path().join("top"), t.path().join("elsewhere"));
    fs::rename(&top, &elsewhere).unwrap();
    junction(&top, &elsewhere);
    assert!(cache.restore(&entry, &GO).is_err());
    assert_eq!(fs::read_dir(elsewhere.join("docs")).unwrap().count(), 0);
}

#[test]
fn f06_a_second_copy_of_the_app_cannot_change_the_cache() {
    let t = tempfile::tempdir().unwrap();
    let (first, _, entry) = cached_file(t.path());
    let mut second = cache_in(t.path());
    assert!(!second.writable());
    assert_eq!(second.entries().len(), 1, "it can still show it");
    assert!(second.restore(&entry, &GO).is_err());
    drop((first, second));
    assert!(cache_in(t.path()).writable());
}

#[test]
fn f06_a_damaged_manifest_is_kept_and_its_files_stay_visible() {
    let t = tempfile::tempdir().unwrap();
    let dir = cached_file(t.path()).0.dir().to_path_buf();
    fs::write(dir.join("manifest.json"), b"{ truncated").unwrap();
    let cache = cache_in(t.path());
    assert!(cache.entries().is_empty());
    let orphans = cache.orphans();
    assert_eq!(orphans.len(), 1);
    assert_eq!(
        (orphans[0].name.as_str(), orphans[0].size),
        ("report.pdf", 6)
    );
    let aside = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("manifest.damaged")
        })
        .expect("the damaged manifest is preserved");
    assert_eq!(fs::read(aside.path()).unwrap(), b"{ truncated");
}

/// A crash between writing the manifest and moving the file leaves the original alone.
#[test]
fn f06_an_interrupted_removal_leaves_no_phantom_entry() {
    let t = tempfile::tempdir().unwrap();
    let (cache, file, _) = cached_file(t.path());
    let stored = cache.stored(&cache.entries()[0]);
    drop(cache);
    fs::rename(&stored, &file).unwrap(); // manifest written, file still in place
    let cache = cache_in(t.path());
    assert!(cache.entries().is_empty() && cache.orphans().is_empty());
    assert_eq!(fs::read(&file).unwrap(), b"report");
}

// --- F07: nothing leaves the app's control -----------------------------------

#[test]
fn f07_a_full_cache_refuses_new_files_instead_of_emptying_itself() {
    let (t, mut r, plan) = pair();
    let mut cache = DeletionCache::open(t.path().join("cache"), 13).unwrap();
    let res = run(plan, &mut r, &mut cache);
    assert!(is_blocked(&res), "{res:?}");
    assert!(t.path().join("Downloads/copy.bin").exists());
    assert_eq!(r.groups.len(), 1);
    assert!(cache.entries().is_empty());
}

// --- F10 ---------------------------------------------------------------------

#[test]
fn f10_nothing_else_runs_after_a_result_that_could_not_be_written() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&t.path().join("Docs/keep.bin"), b"precious bytes");
    write(&dl.join("a.bin"), b"precious bytes");
    write(&dl.join("b.bin"), b"precious bytes");
    let r = scan_all(&[(t.path(), "T")], &dl);
    let plan = cleanup_plan(&r, &[id(&r, "a.bin"), id(&r, "b.bin")], NOW).unwrap();
    let ctx = Exec {
        cache: &mut cache_in(t.path()),
        // "pending" can be written, the result cannot.
        journal: &mut |_, _, done| match done {
            None => Ok(()),
            Some(_) => Err(io::Error::other("disk full")),
        },
        cancel: &GO,
    };
    let res = execute(plan, r.id, ctx, NOW);
    assert!(matches!(res[0].outcome, Outcome::Cached(_)), "{res:?}");
    assert!(matches!(res[1].outcome, Outcome::Blocked(_)));
    assert!(dl.join("b.bin").exists());
}
