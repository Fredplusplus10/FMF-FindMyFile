# Changelog

All notable changes to FindMyFile. Versions follow [Semantic Versioning](https://semver.org/).
Each version adds a **different kind of test**; the commands and results below are the ones that actually ran.

## Recommended version

To be stated once the desktop application is built and verified (see the last entry).

---

## [0.2.0] — Safe operations: plans, deletion cache, organizer moves

### Added
- `plan`: immutable plans built from backend data only (file IDs, never UI paths), 15-minute expiry,
  consumed **by value** on execution so the same plan object cannot run twice (checked by the compiler).
- Cleanup plans refuse: empty selections, unknown or removed files, files outside a verified group,
  hard-linked files (removing a link frees nothing) and any selection that would remove **every** copy.
- Revalidation right before each operation: the file and the kept copy must still be regular files
  with the recorded size and mtime, and **both must re-hash to the verified BLAKE3**.
- `cache`: deletion cache. A removed copy is renamed (same volume, no data copied) into
  `<app data>/<entry>/<name>`; the manifest is written first (journal), so a crash can never leave an
  invisible file. Restore never overwrites. `select_evictions` enforces a size and an age limit,
  oldest first; evicted entries go to the OS trash and stay cached if the trash fails.
- `fsops::move_no_replace`: `MoveFileExW` without `REPLACE_EXISTING`/`COPY_ALLOWED` on Windows,
  `link` + `unlink` on Unix. Fails if the destination exists or is on another volume.
- Organizer plans refuse conflicting previews; a destination created after the preview is detected
  at execution time and the move is blocked.

### Why these choices
- **`std::fs::rename` is not used for user files**: it silently replaces an existing destination on
  every platform. The native no-replace primitives make "never overwrite" atomic instead of a racy
  check-then-move.
- **Deletion cache instead of the OS trash as the first stop**: a same-volume rename is atomic and
  restorable to the exact original path from inside the app; the Windows recycle bin may delete files
  permanently when they exceed its capacity. The trash is only used for eviction and other volumes.
- **One `unsafe` block** (the `MoveFileExW` call), isolated in `fsops` with a `SAFETY` comment.

### Tests (type: adversarial, on synthetic temp folders)
17 tests in `crates/fmf-core/tests/safety.rs`:
- moving never overwrites (both files intact); cross-device errors are recognized;
- cache round trip, restore refuses to overwrite a new file at the original path, manifest survives reopen;
- eviction by size and by age, oldest first; a failed trash call keeps the entry (no permanent delete);
- plans refuse removing every copy, non-duplicates, unknown IDs, empty selections and hard-linked files;
- **file edited after the scan** (same size, new bytes) → blocked, file untouched;
- **kept copy deleted after the scan** → blocked, the last copy is never removed;
- **expired plan** → blocked; organizer: destination created after the preview → blocked, nothing overwritten.

Commands and results (Windows 11, Rust 1.100.1):
```text
cargo fmt --all -- --check                                      -> ok
cargo clippy --workspace --all-targets -- -D warnings           -> 0 warnings
cargo test --workspace (run 3 times)                            -> 37 passed (20 engine + 17 safety), 0 failed
```

Not tested yet: the cross-volume fallback to the OS trash with a real second volume, and Unix moves
(no native macOS/Linux environment).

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
