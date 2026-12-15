//! v0.1.0 engine tests: read-only scan, verified duplicates, keep-copy hierarchy,
//! similar names, metrics and organization suggestions. Synthetic temp folders only.

use fmf_core::organize::{KnownDirs, preview_moves, suggest, year_of};
use fmf_core::scan::{KeepReason, Root, ScanConfig, ScanReport, scan, suggest_keeper};
use fmf_core::similar::{find_similar, normalize};
use fmf_core::summary::summarize;
use fmf_core::{Category, is_within};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

fn write(p: &Path, content: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn set_mtime(p: &Path, secs: u64) {
    let f = fs::File::options().write(true).open(p).unwrap();
    f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

fn config(roots: &[(&Path, &str)], downloads: Option<&Path>) -> ScanConfig {
    ScanConfig {
        roots: roots
            .iter()
            .map(|(p, l)| Root::new(p.to_path_buf(), *l))
            .collect(),
        downloads: downloads.map(Path::to_path_buf),
        exclude: vec![],
        threads: 2,
    }
}

fn run(cfg: &ScanConfig) -> ScanReport {
    scan(cfg, &AtomicBool::new(false), &|_| {}).expect("scan")
}

fn names(r: &ScanReport, ids: &[usize]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(|&i| r.files[i].name.clone()).collect();
    v.sort();
    v
}

/// Content, size and mtime of every entry, used to prove the scan writes nothing.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (u64, SystemTime, Vec<u8>)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            // Read the object itself: NTFS updates the parent's cached entry lazily.
            let md = fs::symlink_metadata(e.path()).unwrap();
            if md.is_dir() {
                stack.push(e.path());
                out.insert(e.path(), (0, md.modified().unwrap(), vec![]));
            } else {
                out.insert(
                    e.path(),
                    (
                        md.len(),
                        md.modified().unwrap(),
                        fs::read(e.path()).unwrap(),
                    ),
                );
            }
        }
    }
    out
}

#[test]
fn same_content_with_different_names_is_one_verified_group() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a/informe.pdf"), b"identical content");
    write(
        &t.path().join("b/copia de informe.pdf"),
        b"identical content",
    );
    write(&t.path().join("b/otro.pdf"), b"different content");
    let r = run(&config(&[(t.path(), "T")], None));
    assert_eq!(r.groups.len(), 1);
    assert_eq!(
        names(&r, &r.groups[0].members),
        ["copia de informe.pdf", "informe.pdf"]
    );
}

#[test]
fn same_name_different_content_is_not_a_duplicate() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a/foto.jpg"), b"version one!");
    write(&t.path().join("b/foto.jpg"), b"version two!");
    let r = run(&config(&[(t.path(), "T")], None));
    assert!(r.groups.is_empty());
    let similar = find_similar(&r.files, &r.groups);
    assert_eq!(
        similar.len(),
        1,
        "same name, different content goes to similar"
    );
}

#[test]
fn large_files_differing_only_at_the_end_are_not_grouped() {
    let t = tempfile::tempdir().unwrap();
    let mut a = vec![7u8; 200 * 1024];
    let b = a.clone();
    *a.last_mut().unwrap() = 8;
    write(&t.path().join("a.bin"), &a);
    write(&t.path().join("b.bin"), &b);
    let r = run(&config(&[(t.path(), "T")], None));
    assert!(
        r.groups.is_empty(),
        "partial hash must never prove identity"
    );
}

#[test]
fn empty_files_are_ignored() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.txt"), b"");
    write(&t.path().join("b.txt"), b"");
    let r = run(&config(&[(t.path(), "T")], None));
    assert!(r.groups.is_empty());
    assert_eq!(r.files.len(), 2);
}

#[test]
fn hard_links_are_one_physical_copy() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a.dat");
    write(&a, b"shared physical data");
    fs::hard_link(&a, t.path().join("link.dat")).unwrap();
    let r = run(&config(&[(t.path(), "T")], None));
    assert!(
        r.groups.is_empty(),
        "two links to one file are not two copies"
    );
    assert_eq!(r.linked_bytes, 20);
    assert_eq!(summarize(&r, 0, 0).analyzed_bytes, 20);
}

#[test]
fn hard_link_plus_independent_copy_counts_one_redundant_copy() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a.dat");
    write(&a, b"payload-payload");
    fs::hard_link(&a, t.path().join("a-link.dat")).unwrap();
    write(&t.path().join("copy.dat"), b"payload-payload");
    let r = run(&config(&[(t.path(), "T")], None));
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.groups[0].members.len(), 2);
    assert_eq!(summarize(&r, 0, 0).redundant_copies, 1);
}

#[test]
fn overlapping_roots_are_scanned_once() {
    let t = tempfile::tempdir().unwrap();
    let inner = t.path().join("inner");
    write(&inner.join("x.txt"), b"only once");
    let r = run(&config(&[(&inner, "Inner"), (t.path(), "Outer")], None));
    assert_eq!(r.files.len(), 1);
    assert_eq!(r.roots.len(), 1);
    assert!(r.groups.is_empty());
}

#[test]
fn version_control_and_dependency_folders_are_pruned() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join(".git/objects/aa"), b"object");
    write(&t.path().join("node_modules/pkg/index.js"), b"object");
    write(&t.path().join("keep.txt"), b"object");
    let r = run(&config(&[(t.path(), "T")], None));
    assert_eq!(names(&r, &[0]), ["keep.txt"]);
    assert_eq!(r.files.len(), 1);
}

#[test]
fn excluded_paths_are_not_scanned() {
    let t = tempfile::tempdir().unwrap();
    let data = t.path().join("appdata");
    write(&data.join("cache/x.bin"), b"same");
    write(&t.path().join("x.bin"), b"same");
    let mut cfg = config(&[(t.path(), "T")], None);
    cfg.exclude = vec![data];
    let r = run(&cfg);
    assert_eq!(r.files.len(), 1);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let t = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(&outside.path().join("secret.txt"), b"outside scope");
    write(&t.path().join("a.txt"), b"outside scope");
    std::os::unix::fs::symlink(outside.path(), t.path().join("link")).unwrap();
    let r = run(&config(&[(t.path(), "T")], None));
    assert_eq!(r.files.len(), 1);
    assert_eq!(r.skipped_total, 1);
}

#[test]
fn keeper_prefers_the_copy_outside_downloads() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("proyecto.zip"), b"zip bytes");
    write(
        &t.path().join("Documentos/Proyectos/proyecto.zip"),
        b"zip bytes",
    );
    // The Downloads copy is older: the hierarchy must still win over age.
    set_mtime(&dl.join("proyecto.zip"), 1_000);
    let r = run(&config(
        &[
            (&dl, "Descargas"),
            (&t.path().join("Documentos"), "Documentos"),
        ],
        Some(&dl),
    ));
    let (keep, why) = suggest_keeper(&r.files, &r.groups[0].members);
    assert!(!r.files[keep].in_downloads);
    assert_eq!(why, KeepReason::OutsideDownloads);
}

#[test]
fn keeper_generic_rule_keeps_the_oldest() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a/new.txt"), b"same text");
    write(&t.path().join("b/old.txt"), b"same text");
    set_mtime(&t.path().join("b/old.txt"), 1_000);
    set_mtime(&t.path().join("a/new.txt"), 2_000);
    let r = run(&config(&[(t.path(), "T")], None));
    let (keep, why) = suggest_keeper(&r.files, &r.groups[0].members);
    assert_eq!(r.files[keep].name, "old.txt");
    assert_eq!(why, KeepReason::Oldest);
}

#[test]
fn scan_does_not_modify_anything() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a/1.bin"), &[1u8; 100_000]);
    write(&t.path().join("b/1.bin"), &[1u8; 100_000]);
    write(&t.path().join("c/2.txt"), b"unique");
    let before = snapshot(t.path());
    let r = run(&config(&[(t.path(), "T")], None));
    assert_eq!(r.groups.len(), 1);
    assert_eq!(before, snapshot(t.path()));
}

#[test]
fn cancelled_scan_stops() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a.txt"), b"x");
    let cancelled = AtomicBool::new(true);
    assert!(scan(&config(&[(t.path(), "T")], None), &cancelled, &|_| {}).is_err());
}

#[test]
fn results_are_deterministic() {
    let t = tempfile::tempdir().unwrap();
    for i in 0..6 {
        write(&t.path().join(format!("d{i}/same.bin")), b"same bytes");
        write(
            &t.path().join(format!("d{i}/other{}.bin", i % 2)),
            format!("v{}", i % 2).as_bytes(),
        );
    }
    let cfg = config(&[(t.path(), "T")], None);
    let groups = |r: &ScanReport| {
        r.groups
            .iter()
            .map(|g| names(r, &g.members))
            .collect::<Vec<_>>()
    };
    assert_eq!(groups(&run(&cfg)), groups(&run(&cfg)));
}

#[test]
fn summary_reconciles_and_attributes_copies_to_downloads() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    let docs = t.path().join("Docs");
    write(&dl.join("a.bin"), &[3u8; 1000]);
    write(&dl.join("b.bin"), &[3u8; 1000]);
    write(&docs.join("a.bin"), &[3u8; 1000]);
    write(&docs.join("unique.bin"), &[4u8; 10]);
    let r = run(&config(
        &[(&dl, "Descargas"), (&docs, "Documentos")],
        Some(&dl),
    ));
    let s = summarize(&r, 0, 0);
    assert_eq!(s.files, 4);
    assert_eq!(s.analyzed_bytes, 3010);
    assert_eq!(s.redundant_copies, 2);
    assert_eq!(s.recoverable_bytes, 2000);
    let total: u64 = s.by_folder.iter().map(|b| b.bytes).sum();
    assert_eq!(
        total, s.recoverable_bytes,
        "folder map must reconcile with the total"
    );
    assert_eq!(s.by_folder[0].label, "Descargas");
    assert_eq!(s.by_folder[0].bytes, 2000);
    assert_eq!(s.by_type.iter().map(|b| b.bytes).sum::<u64>(), 2000);
    assert_eq!(s.by_age.iter().map(|b| b.bytes).sum::<u64>(), 2000);
}

#[test]
fn similar_name_normalization() {
    assert_eq!(
        normalize("proyecto_final.zip"),
        normalize("proyecto_v2.zip")
    );
    assert_eq!(
        normalize("Informe (1).pdf"),
        normalize("informe - copia.pdf")
    );
    assert_ne!(normalize("IMG_1234.jpg"), normalize("IMG_1235.jpg"));
    assert_ne!(normalize("informe.pdf"), normalize("informe.docx"));
    assert_eq!(normalize("(1).txt"), None);
}

#[test]
fn categories_and_paths() {
    assert_eq!(Category::of(Path::new("A.JPG")), Category::Image);
    assert_eq!(Category::of(Path::new("setup.msi")), Category::Installer);
    assert_eq!(Category::of(Path::new("noext")), Category::Other);
    assert!(is_within(Path::new("/a/b/c.txt"), Path::new("/a/b")));
    assert!(!is_within(Path::new("/a/bc/d.txt"), Path::new("/a/b")));
}

#[test]
fn year_of_unix_timestamps() {
    assert_eq!(year_of(0), 1970);
    assert_eq!(year_of(1_704_067_200), 2024); // 2024-01-01T00:00:00Z
    assert_eq!(year_of(1_704_067_199), 2023);
}

fn known(t: &Path) -> KnownDirs {
    KnownDirs {
        downloads: Some(t.join("Downloads")),
        desktop: Some(t.join("Desktop")),
        documents: Some(t.join("Documents")),
        pictures: Some(t.join("Pictures")),
        videos: Some(t.join("Videos")),
        music: Some(t.join("Music")),
    }
}

#[test]
fn organizer_uses_name_context_and_type() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    write(&dl.join("Factura_marzo.pdf"), b"1");
    write(&dl.join("Captura de pantalla 2025.png"), b"2");
    write(&dl.join("setup.exe"), b"3");
    write(&dl.join("proyecto/src/main.rs"), b"4"); // inside a subfolder: left alone
    let r = run(&config(&[(&dl, "Descargas")], Some(&dl)));
    let d = known(t.path());
    let dest = |n: &str| suggest(r.files.iter().find(|f| f.name == n).unwrap(), &d).map(|(p, _)| p);
    assert_eq!(
        dest("Factura_marzo.pdf"),
        Some(t.path().join("Documents").join("Facturas"))
    );
    assert_eq!(
        dest("Captura de pantalla 2025.png"),
        Some(t.path().join("Pictures").join("Capturas"))
    );
    assert_eq!(dest("setup.exe"), Some(dl.join("Instaladores")));
    assert_eq!(dest("main.rs"), None);
}

#[test]
fn organizer_flags_conflicts_instead_of_overwriting() {
    let t = tempfile::tempdir().unwrap();
    let dl = t.path().join("Downloads");
    let desk = t.path().join("Desktop");
    write(&dl.join("contrato.pdf"), b"a");
    write(&desk.join("Contrato.pdf"), b"b"); // same target name, different case
    write(&dl.join("nota.txt"), b"c");
    write(&t.path().join("Documents/Textos/nota.txt"), b"existing");
    let r = run(&config(
        &[(&dl, "Descargas"), (&desk, "Escritorio")],
        Some(&dl),
    ));
    let p = preview_moves(&r.files, &known(t.path()));
    let conflict = |n: &str| {
        p.iter()
            .find(|m| r.files[m.file].name == n)
            .unwrap()
            .conflict
            .is_some()
    };
    assert!(conflict("nota.txt"), "existing destination file");
    assert!(
        conflict("contrato.pdf") != conflict("Contrato.pdf"),
        "second target with same name"
    );
}
