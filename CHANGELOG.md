# Changelog

All notable changes to FindMyFile. Versions follow [Semantic Versioning](https://semver.org/).
Each version adds a **different kind of test**; the commands and results below are the ones that actually ran.

## Recommended version

**0.4.0, Windows 10/11 x64, analysis only.** It is the first published release. It scans, verifies duplicates,
shows similar files, explores space and prepares plans, but changes to files stay switched off in this build (the
`writes` feature is not compiled in) until a second independent audit. 0.3.0 must not be distributed: the independent
audit ([AUDIT.md](AUDIT.md)) found blocking defects in it.

Not recommended for macOS or Linux: those builds have not been run or tested.

Why 0.3.0 was recommended before the audit:
- It is the first version a person can actually use: 0.1.0 and 0.2.0 are the engine without an interface.
- It carries every safety layer from 0.2.0 (single-use plans, revalidation by hash, no-overwrite moves, deletion cache) **plus** the fixes from two independent reviews, including the Windows trash guard that prevents a "trash" from silently becoming a permanent delete.
- Its tests are the broadest so far: 43 Rust tests (3 runs), frontend tests, a smoke test of the built `.exe` through its real IPC, a visual review against the mockups, a measured benchmark, and a clean dependency, licence and secret audit ([docs/AUDIT.md](docs/AUDIT.md)).

---

## [0.4.0] — Audit corrections, analysis-only edition (Windows)

State, evidence and open items of each finding: end of [AUDIT.md](AUDIT.md).

- **Changes to files are off by default** (Cargo feature `writes`).
- Plans act on the exact file that was approved: physical identity, files held open, moved by handle.
- The OS trash is no longer used. A full deletion cache refuses new removals instead of evicting old ones,
  and the uninstaller never deletes it while it holds files.
- Figures, map and lists are recomputed after every move, removal or change of kept copy.
- Second level of the map by group, filters, paged lists, real state of the tracker, honest history.
- Ten identities with a gallery; colours, logo and window icon change at once and are remembered.
- `scripts/release.py` builds without paths of the computer and checks inside the installer.
- Known, not in this package: RUSTSEC-2026-0724 (`zbus`, medium) reaches only Linux builds through
  `tauri-plugin-opener`; the Windows program does not contain it. To be updated before a Linux release.

## [0.3.0] — Desktop application (Windows)

### Added
- `src-tauri`: Tauri 2 shell with 23 typed commands. The interface only sends opaque IDs; folders come
  from an allow-list (OS known folders and the native folder dialog) and every path is resolved in Rust.
  Capabilities: `core:default` only. Content Security Policy: no remote scripts, styles, fonts or connections.
- One pending plan at a time, removed from memory by `execute_plan` (a plan ID works once). The history
  journal entry is appended **before** any change and completed afterwards, so an interrupted run is visible.
- Deletion cache in the app's local data folder, excluded from scans; size/age limits are applied at start,
  after each plan and when the limits change. Evicted entries go to the OS trash (crate `trash`).
- Opt-in tracker (crate `notify`): records new, modified, moved and deleted files and marks results as
  outdated. It never acts on files.
- React + TypeScript interface built from the 14 approved mockups: folder selection, analysis progress,
  overview with a squarified treemap (areas equal to the data, no shadows on cells), search, duplicates,
  similar files with context, organizer, tracker, history with cache restore, settings, confirmation.
- Self-hosted Inter typeface (SIL OFL 1.1; licence and NOTICE are installed with the app).
- `npm run demo`: development-only synthetic backend for UI review and screenshots. Production bundles do
  not contain it (the production bundle hash is identical with and without the demo module).
- `crates/fmf-core/examples/bench.rs`: reproducible scan benchmark on a synthetic temporary tree.

### Fixed after independent review
Two reviews (Rust code, then security) found no critical issue. Fixed with a failing test first where possible;
details and open items in [docs/AUDIT.md](docs/AUDIT.md):
- Windows: refuse the OS trash where it would delete permanently (no Recycle Bin, "delete immediately", file larger than the bin).
- Plans from an older scan are blocked instead of indexing out of range.
- Tampered cache manifest: no paths outside the cache, no restore to another path or name, no arithmetic overflow.
- No deadlock when the folder watcher is replaced; no stuck "scan in progress" after a panic; settings files are range-checked.
- Search and duplicate lists clone only the requested page.
- Dependencies: quick-xml and time updated for RUSTSEC-2026-0194/0195/0009 (minimum Rust 1.88); `deny.toml` licence policy.

### Why these choices
- **Tauri instead of Electron**: the installer is 2.28 MiB because it uses the system WebView2 instead of
  shipping Chromium, and the trusted code (file access) stays in Rust behind a narrow command list.
- **No percentage before totals exist**: the enumeration phase shows a file count and an indeterminate bar;
  a number appears only during verification, when the real total is known.
- **Selection is empty by default** and the last unselected copy of a group cannot be selected, so the UI
  mirrors the engine rule (never remove every copy) instead of relying only on the backend refusal.

### Tests (type: integration and visual, plus benchmark)
```text
cargo test --workspace --locked            -> 43 passed (20 engine + 23 safety), 0 failed, 3 runs
npm test (node --test)                     -> 6 passed (treemap areas proportional, inside bounds,
                                              no overlap, empty input; byte and percent formatting)
tsc --noEmit                               -> 0 errors
cargo clippy --workspace --all-targets -- -D warnings -> 0 warnings
npm run tauri build                        -> target/release/findmyfile.exe + NSIS installer (2.28 MiB)
```
- **Smoke test of the built `.exe` through its real IPC** (WebView2 remote debugging on 127.0.0.1, local
  only): window title and 8 tabs present; 6 candidate folders, settings, cache and history load; unknown
  folder IDs, unknown plan IDs, out-of-range limits and invalid context values are rejected with a message.
- **Visual review**: every screen rendered at 1320×860 with synthetic data and compared with the mockups;
  fixed before release: panels overflowing the window in Duplicates, raw OS folder names in Organize,
  "0 files" shown while loading in Search, non-sticky table headers.
- **Benchmark** (AMD Ryzen 7 260, NVMe SSD, 31 GB RAM, Windows 11, 4 hashing threads, warm OS cache
  because the files were just written):

| Synthetic tree | Files | Data | Verified groups | Scan time | Rate |
|---|---:|---:|---:|---:|---:|
| `bench` (default) | 20,020 | 1.3 GiB | 2,010 | 2.10 s | 9,540 files/s |
| `bench -- 100000 128` | 100,020 | 2.8 GiB | 10,010 | 6.24 s | 16,041 files/s |

Not tested yet: a full scan through the packaged interface on real folders (not run, to avoid reading
personal files), cold-cache and HDD performance, macOS and Linux builds, 150 %/200 % display scaling.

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
