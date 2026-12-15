# Security and test audit log

> Historical record up to 2026-12-15, kept as written. Several statements below about scope, identity, restoring, the OS trash and privacy were corrected later by the independent audit ([AUDIT.md](../AUDIT.md)). The current state is at the end of that file.

Evidence of the checks run on FindMyFile, newest first. Every entry states what ran, what it found and what was left open. Commands and results are copied from real runs; nothing here is estimated.

## 2026-12-15 — v0.3.0 (desktop application)

### Scope
`crates/fmf-core` (engine), `src-tauri` (23 IPC commands, configuration, capabilities), the React interface, dependencies, and the whole Git history. Platform: Windows 11 x64 (the only platform built and run so far).

### Dependency audit

| Check | Tool | Result |
|---|---|---|
| Rust advisories | cargo-audit 0.23.0 | 3 vulnerabilities found, **fixed**: quick-xml 0.38.4 (RUSTSEC-2026-0194, -0195) and time 0.3.45 (RUSTSEC-2026-0009), all transitive through Tauri; updated to quick-xml 0.42.0, time 0.3.55 (plist 1.10.5). Now **0 vulnerabilities**. |
| Rust licences, sources, bans | cargo-deny 0.22.3 with `deny.toml` | advisories ok, bans ok, licenses ok, sources ok |
| npm (runtime and dev) | `npm audit` | 0 vulnerabilities |
| Secrets and personal data | gitleaks 8.30.1 over the full history; grep for the developer's identifiers in every revision | no leaks; 0 matches |

The fixes require Rust 1.88, so the declared minimum moved from 1.85 to 1.88.

**Remaining notices (warnings, not vulnerabilities), all transitive:**

| Crate | Notice | Comes from | Assessment |
|---|---|---|---|
| glib 0.18.5 | unsound `VariantStrIter` (RUSTSEC-2024-0429) | GTK 3 stack (tauri/muda), **Linux only** | FindMyFile does not call that API; fixed upstream when Tauri moves off GTK 3 bindings 0.18. |
| proc-macro-error 1.0.4 | unmaintained | glib-macros, build time, Linux only | No runtime code. |
| unic-* 0.9.0 (5 crates) | unmaintained | urlpattern ← tauri-utils | Used by Tauri for URL patterns; no user input reaches it. |
| zbus_names, zvariant, zvariant_derive | unmaintained | zbus ← tauri-plugin-opener, Linux D-Bus | Used only for "show in folder" on Linux. |
| chrono 0.4.46 | unmaintained | trash 5.2.9 | Used for trash metadata timestamps. |

### Independent reviews
Two reviews by reviewers who did not write the code, run one after the other. Findings and what was done:

| # | Finding | Severity | Status |
|---|---|---|---|
| R1 | A plan built from an older scan could index files out of range (panic) or act on a different file. | High | **Fixed**: unknown IDs are blocked; plans are dropped when a new report is installed and cannot be created during a scan. Test: `plans_from_an_older_scan_are_blocked_instead_of_panicking`. |
| R2 | On Windows the OS "trash" can be a **permanent delete** without asking: drives without a Recycle Bin (removable, network), volumes set to "delete immediately", files larger than the bin. | High | **Fixed**: `fsops::recycle_bin_accepts` checks drive type, `NukeOnDelete` and `MaxCapacity` (per-volume settings; 5 % of the volume when unset) before any trash call; otherwise the file stays. Tests: `recycle_bin_check_*`. |
| R3 | Replacing the folder watcher under the state lock could deadlock with the watcher thread. | Medium | **Fixed**: the old watcher is dropped after the lock is released. |
| R4 | A panic in the scan thread would leave "scan in progress" set forever. | Medium | **Fixed**: `catch_unwind` around the scan. |
| R5 | Settings read from disk were not range-checked (a bad file could empty the cache at startup). | Medium | **Fixed**: same limits as when saving; invalid files fall back to defaults. |
| R6 | Cache manifest names were joined into paths without checking for `..` or separators. | Low | **Fixed**: id and name must be single plain components. Test: `cache_ignores_manifest_entries_that_point_outside_the_cache`. |
| R7 | `restore` reported failure when the file was back but the manifest save failed. | Low | **Fixed**: self-heals on the next open. |
| S1 | `list_files` / `list_groups` cloned every matching file before paginating (memory spikes on very large scans). | Medium | **Fixed**: references are sorted, only the page is cloned. |
| S2 | A tampered manifest could make "restore" move a cached file to another path or name. | Low | **Fixed**: `original` must be absolute and end in the stored name. Test: `cache_ignores_entries_whose_restore_path_does_not_match_the_stored_file`. |
| S3 | Tampered sizes/dates could overflow eviction arithmetic. | Low | **Fixed**: exact u128 totals, saturating dates. Test: `evictions_do_not_overflow_on_tampered_sizes_and_dates`. |
| S4 | `save_context` accepted keys of any size. | Low | **Fixed**: 1024-byte limit. |
| — | `execute_plan` holds the state lock while files are re-hashed and moved; other commands wait. | Medium | **Open**: no data risk; the confirmation screen is shown during execution. Planned: run the I/O outside the lock. |
| — | A destination folder replaced by a junction by another program could redirect an organize move (same volume only, never overwrites). | Low | **Open**: requires write access to the user's own folders. |
| — | `history.jsonl` grows without rotation; the history view reads it whole. | Low | **Open**: rotation planned. |
| — | Between the final hash check and the rename into the cache, a file could change. | Low | **Open**: the file ends up in the restorable cache, never lost. |
| — | A damaged cache manifest is set aside; its files stay in the cache folder but are not listed. | Low | **Open**: the files are not deleted; a rebuild from the folder is planned. |
| — | Any script running in the web view could call the plan commands. | Low | **Accepted**: no XSS path was found (file names are rendered as text only, icons are bundled files, strict CSP, `core:default` capabilities). One copy per group is always kept and removed copies go to the restorable cache. |

**Verified safe by both reviews:** scanning never writes inside scanned folders and never follows symlinks or junctions; no code path deletes a user file outright; the last copy of a group cannot be removed; moves and restores never overwrite (`MoveFileExW` without `REPLACE_EXISTING`, `link` + `unlink` on Unix); the interface sends only IDs, never paths; plans are single-use and expire after 15 minutes; no secrets or real personal data in tracked files (sample paths use the fictitious user "Alex").

### Tests run for this entry
```text
cargo fmt --all -- --check                                   ok
cargo clippy --workspace --all-targets --locked -- -D warnings   0 warnings
cargo test --workspace --locked (3 runs)                     43 passed (20 engine + 23 safety), 0 failed
npm test                                                     6 passed
cargo audit / cargo deny check / npm audit                   see above
gitleaks git (full history)                                  no leaks
```

### Not verified
- macOS and Linux builds and behaviour (no native test yet).
- The Windows trash guard on removable and network drives (logic tested on a fixed drive only; the refusal path is tested with an over-size request).
- A full scan through the packaged interface on real folders (avoided to not read personal files; the engine is tested on synthetic folders).
