# Changelog

All notable changes to FindMyFile. Versions follow [Semantic Versioning](https://semver.org/).
Each version adds a **different kind of test**; the commands and results below are the ones that actually ran.

## Recommended version

To be stated once the desktop application is built and verified (see the last entry).

---

## [0.1.0] — Read-only engine

### Added
- `crates/fmf-core`: Rust engine independent of the desktop shell.
- Read-only enumeration of the selected folders with an explicit stack (no recursion limit),
  no link following (symlinks, Windows junctions and mount points report as links),
  cloud placeholders / reparse points / system entries skipped and reported,
  tool-managed folders pruned (`.git`, `node_modules`, recycle bins…), nested roots deduplicated
  and the app's own data directory excluded.
- Exact-duplicate pipeline: size buckets → partial BLAKE3 (64 KiB) → full BLAKE3 →
  byte-by-byte confirmation, on a bounded `rayon` pool with cancellation between blocks.
- Physical identity (volume + file index on Windows, device + inode on Unix): hard links are one copy.
- Files that change during the scan are excluded as *unverifiable*.
- Keep-copy hierarchy: the copy outside Downloads first, then the oldest, shortest path, alphabetical.
- Similar names (normalized stem + extension, version markers removed) kept apart from duplicates.
- Reconcilable metrics: folder, type and age maps always add up to the recoverable total.
- Organization suggestions for loose files in Downloads/Desktop by type and name context,
  with conflicts (existing destination, case-insensitive collisions) flagged instead of overwritten.

### Why these choices
- **Own directory walk instead of `walkdir`**: the current `walkdir` 3.x replaced the standard
  `Metadata` types; the standard library gives us Windows file attributes and junction handling
  we can rely on, with one dependency less.
- **Byte-by-byte confirmation** even after BLAKE3: a false duplicate could make a user remove the
  only copy of a file, so identity is proven, not assumed.
- **Only top-level loose files are organized**: files inside subfolders of Downloads usually belong
  to an extracted project and moving them individually would break it.

### Tests (type: unit + integration on synthetic temp folders)
20 tests in `crates/fmf-core/tests/engine.rs`, including:
- same content / different names → one group; same name / different content → *similar*, not duplicate;
- 200 KiB files differing only in the last byte → not grouped (partial hash never proves identity);
- hard links → one physical copy; overlapping roots → scanned once; excluded and pruned folders;
- keep-copy hierarchy beats age (older copy in Downloads still not kept); generic rule keeps the oldest;
- **no-mutation check**: content, size and mtime of every file and folder identical before and after a scan;
- cancellation; determinism (two scans, same groups); metrics reconcile with the folder/type/age maps;
- name normalization, categories, case-insensitive containment, calendar year from timestamps;
- organizer context rules and conflict detection.

Commands and results (Windows 11, Rust 1.100.1):
```text
cargo fmt --all -- --check                                      -> ok
cargo clippy --workspace --all-targets --locked -- -D warnings  -> 0 warnings
cargo test --workspace --locked (run 3 times)                   -> 20 passed, 0 failed (each run)
```

One failure was found and fixed during development: the no-mutation test reported a changed folder
timestamp. Root cause: on Windows, `DirEntry::metadata()` returns the parent's cached entry, which NTFS
updates lazily after the test itself created files. The test now reads each object directly; the scan
never wrote anything.

Not tested yet: macOS and Linux (no native environment available); the symlink test runs only on Unix.
