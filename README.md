<p align="center">
  <img src="assets/brand/logo-mono.svg" alt="FindMyFile" width="360">
</p>

<p align="center">
  <strong>Find verified duplicate files, see exactly where your storage goes, and organize it without losing anything.</strong><br>
  Free · Open source · 100% local · Windows 10/11 · Interface in Spanish
</p>

<p align="center">
  <a href="https://github.com/Fredplusplus10/FMF-FindMyFile/releases/tag/v0.4.0"><strong>Download 0.4.0 for Windows</strong></a> · <a href="https://fredplusplus10.github.io/FMF-FindMyFile/">download page</a>
</p>

<p align="center">
  <img src="docs/screenshots/01-resumen.png" alt="FindMyFile overview screen with sample data" width="860">
</p>

> **Status: [0.4.0](https://github.com/Fredplusplus10/FMF-FindMyFile/releases/tag/v0.4.0) is out, an analysis-only edition for Windows 10/11 x64.** It analyzes, explains and prepares plans, but **it does not change any file**: moving, removing and restoring stay off until a second independent audit. Windows is the only platform tested and the only installer built; macOS and Linux are not supported yet. The interface is in Spanish. See [AUDIT.md](AUDIT.md) for what was found, what was fixed and what is pending.

> **Resumen en español.** FindMyFile (FMF) es una aplicación de escritorio gratuita, local y de código abierto, escrita en Rust. Analiza solo las carpetas que eliges, encuentra duplicados verificados byte a byte, muestra en un mapa dónde está el espacio repetido y propone qué conservar y cómo ordenar. La versión publicada, la **0.4.0 para Windows, solo consulta: no modifica tus archivos**. Tiene diez apariencias completas, cada una con su propia paleta. Sin cuentas, sin telemetría, sin conexión.

---

## Table of contents

1. [What FindMyFile does](#what-findmyfile-does)
2. [Screens](#screens)
3. [Appearances and color theory](#appearances-and-color-theory)
4. [Safety model](#safety-model)
5. [How duplicates are detected](#how-duplicates-are-detected)
6. [Which copy is kept: the hierarchy](#which-copy-is-kept-the-hierarchy)
7. [Organizer and context rules](#organizer-and-context-rules)
8. [Deletion cache](#deletion-cache)
9. [Why Rust](#why-rust)
10. [Architecture](#architecture)
11. [Versions and testing](#versions-and-testing)
12. [Build from source](#build-from-source)
13. [Project layout](#project-layout)
14. [Privacy](#privacy)
15. [Limitations and roadmap](#limitations-and-roadmap)
16. [License](#license)

---

## What FindMyFile does

In 0.4.0 every screen works for analysis; the actions that change files (removing to the deletion cache, organizing, restoring) are shown as a plan you can review, but cannot be confirmed.

| Area | What you get |
|---|---|
| **Overview** | Analyzed space, estimated recoverable space, files, redundant copies, verified groups and similar groups. A proportional map by folder, file type or age; open a block to see its groups and the exact place of every copy. Each map has an equivalent list. |
| **Search** | Search every analyzed file by name, type and location, with paginated results. |
| **Duplicates** | Groups of files whose content is **identical byte by byte**, with every path, size and a suggested copy to keep, explained in plain words. Nothing is selected for you. |
| **Similar** | Files with similar names but **different content** (e.g. `project_final.zip` vs `project_v2.zip`). They are never counted as recoverable space; FMF asks you for context instead. |
| **Organize** | Recommendations on how to organize your files, plus **auto-organize by context**: FMF proposes where each loose file in Downloads/Desktop should go (Pictures/Capturas, Documents/Facturas, Videos/2025…), shows a full preview with conflicts, and moves nothing until you confirm. **0.4.0: preview only.** |
| **Tracker** | Opt-in watch of the analyzed folders: shows what changed and marks results as outdated. It never acts on its own. |
| **History** | Every operation with per-file results (done, failed, blocked), plus the deletion cache with one-click restore. **0.4.0: restore is off.** |
| **Settings** | Ten appearances, deletion cache limits and the safety rules the app applies. |

## Screens

Screenshots of the **real interface** rendering **synthetic sample data** from the development-only demo backend (`npm run demo`), so no real person's files or paths appear. In normal use every number comes from your own scan.

| | |
|---|---|
| <img src="docs/screenshots/01-resumen.png" alt="Overview" width="420"><br>**Overview.** Recoverable estimate, proportional map by folder, type or age, inspector with the largest redundant files and recommendations. | <img src="docs/screenshots/07-analisis.png" alt="Analysis in progress" width="420"><br>**Analysis.** Enumerate → group by size → verify content → results. A percentage is only shown once the real total is known. Cancel at any time. |
| <img src="docs/screenshots/02-duplicados.png" alt="Duplicates" width="420"><br>**Duplicates.** Every path of each verified group, the suggested copy to keep and why. Nothing is pre-selected, and the last copy of a group cannot be selected. | <img src="docs/screenshots/03-confirmacion.png" alt="Confirmation" width="420"><br>**Confirmation.** The exact plan: what is kept, what goes to the deletion cache, and when the plan expires. |
| <img src="docs/screenshots/04-similares.png" alt="Similar files" width="420"><br>**Similar files.** Similar names, different content. Never counted as recoverable; you give the context. | <img src="docs/screenshots/05-organizar.png" alt="Organize" width="420"><br>**Organize.** Recommendations plus a preview of every proposed move, with conflicts blocked. |
| <img src="docs/screenshots/08-buscar.png" alt="Search" width="420"><br>**Search** across every analyzed file, with its status (kept, duplicate, similar, unique). | <img src="docs/screenshots/06-historial.png" alt="History" width="420"><br>**History.** Every operation with per-file results, plus the deletion cache with one-click restore (off in 0.4.0). |

<p align="center"><img src="docs/screenshots/09-mapa-detalle.png" alt="Map of one folder, by group of duplicates" width="640"><br><strong>Map detail.</strong> Inside a folder, each block is a group of identical files. Select one to see where every copy is and review it.</p>

The approved design references these screens were built from are in [`docs/design/depth/`](docs/design/depth/) (14 mockups, with flat versions in [`docs/design/screens/`](docs/design/screens/)).

The design follows [`docs/design/depth/DEPTH_SPEC.md`](docs/design/depth/DEPTH_SPEC.md): panels cast a solid 3×4 px grey shadow, primary buttons 2×3 px and lift 1 px on hover, dialogs 5×6 px. No gradients, glows or 3D engine, and **no shadows on the data map**, because its areas must stay proportional to real bytes. The 50 custom icons come from [`assets/icon-registry.json`](assets/icon-registry.json); the full catalog is in [`docs/design/screens/00-iconografia.png`](docs/design/screens/00-iconografia.png).

## Appearances and color theory

Choose one of ten in **Settings → Appearance**. Colors, logo and window icon change at once and are remembered. Layout, icons and logo shape are always the same. **Monochrome is the default.**

| | |
|---|---|
| <img src="docs/screenshots/identities/monochrome/resumen.png" alt="Monochrome" width="420"><br>**Monochrome** | <img src="docs/screenshots/identities/command/resumen.png" alt="Command" width="420"><br>**Command** |
| <img src="docs/screenshots/identities/lime-carbon/resumen.png" alt="Lime & Carbon" width="420"><br>**Lime & Carbon** | <img src="docs/screenshots/identities/cereza-mantequilla/resumen.png" alt="Cereza & Mantequilla" width="420"><br>**Cereza & Mantequilla** |
| <img src="docs/screenshots/identities/coral-arena/resumen.png" alt="Coral & Arena" width="420"><br>**Coral & Arena** | <img src="docs/screenshots/identities/spotlight/resumen.png" alt="Spotlight" width="420"><br>**Spotlight** |
| <img src="docs/screenshots/identities/sentinel/resumen.png" alt="Sentinel" width="420"><br>**Sentinel** | <img src="docs/screenshots/identities/terminal/resumen.png" alt="Terminal" width="420"><br>**Terminal** |
| <img src="docs/screenshots/identities/blacklight/resumen.png" alt="Blacklight" width="420"><br>**Blacklight** | <img src="docs/screenshots/identities/titanium/resumen.png" alt="Titanium" width="420"><br>**Titanium** |

### Why these colors

Each appearance is a closed palette built on one color relationship. The angles are the distance between hues in OKLCH, a color space where equal steps look equal.

| Appearance | Relationship | Why it works |
|---|---|---|
| Monochrome | No hue | Nothing competes with your data; importance is shown with ink and grey. |
| Command | Near complements: slate and amber, 144° apart | Cool structure recedes and the warm order stands out. Pale lime, next to amber, marks the selection. |
| Lime & Carbon | Neutral plus one accent | One very vivid color on carbon: the action is found at a glance. |
| Cereza & Mantequilla | Warm hues, 76° apart | Dark cherry carries the action and light butter supports it: contrast comes from lightness, not from clashing hues. |
| Coral & Arena | Analogous, 50° apart | Neighboring hues feel calm, for tidying without hurry. |
| Spotlight | Neutral plus one accent | Yellow is the lightest vivid hue, so on carbon it works as a light on what you choose. |
| Sentinel | Analogous greens plus gold, 79° apart | Greens give stability; gold is kept for what needs attention. |
| Terminal | One hue, green | Like a phosphor console: only lightness and intensity change. Dark. |
| Blacklight | Complements: violet and acid yellow, 175° apart | Opposite hues separate the two jobs: violet selects, acid acts. Dark. |
| Titanium | One hue, blue-grey | Barely any color: cold and precise, with steps of lightness. |

Three rules hold them together, and tests enforce the first two:

1. **Only its own colors.** Every color is a tint, shade or tone of that palette. There is no borrowed red for warnings.
2. **Readable.** Text reaches at least 4.5:1 and borders and focus 3:1 (WCAG AA) in all ten.
3. **Color is never the only signal.** States and file types also have an icon, a label or a different intensity.

## Safety model

File safety comes before every other feature. These rules are enforced in the Rust backend, not in the UI. Rules 5 to 9 describe changes to files, which are **turned off in normal builds** for now:

1. **The scan is read-only.** FMF never writes inside the folders it analyzes. Its own data (settings, history, deletion cache) lives in the app's local data directory.
2. **Only the folders you choose.** The backend keeps an allow-list of folders (known OS folders or ones picked in the native dialog). The UI cannot send arbitrary paths; it works with opaque IDs.
3. **Links and placeholders are not followed.** Symbolic links, junctions, reparse points, cloud-only placeholders (OneDrive/iCloud) and special files are skipped and reported, so a scan never triggers downloads or escapes the selected scope.
4. **Nothing is selected by default.** Suggestions are explained, but every action starts from an explicit user choice.
5. **Immutable, single-use plans.** Selecting files creates a plan with an ID, exact operations and an expiry. Confirming executes that plan once; any change requires a new plan.
6. **The exact file you approved.** The plan records the physical identity of every file. Right before acting, the file and the copy being kept are opened and held, so no other program can change them, and their identity and full content are checked again. The file is then moved through that same open handle. If anything changed, that operation is blocked.
7. **At least one independent copy is always kept.** A plan that would remove every copy of a group is rejected. Hard-linked files are not offered for removal (removing a link frees nothing).
8. **No permanent deletion.** Removed files go to the deletion cache and stay there until you empty it yourself. FMF never deletes them, does not use the OS trash, and the uninstaller keeps the cache while it holds files.
9. **No overwrites.** Moves use native "fail if the destination exists" semantics and stay on the same volume.

## How duplicates are detected

```text
enumerate ─▶ group by size ─▶ partial BLAKE3 (first 64 KiB) ─▶ full BLAKE3 ─▶ byte-by-byte compare ─▶ verified group
```

- Files with a unique size cannot have a duplicate and are never read.
- The partial hash only discards non-duplicates cheaply; it never proves identity.
- The final **byte-by-byte comparison** confirms every group, so a hash collision cannot produce a false duplicate.
- Files are identified by their **physical identity** (volume + file index on Windows, device + inode on Unix), so hard links and overlapping folders are not counted twice.
- If a file changes during the scan it is marked *unverifiable* and excluded.
- Empty files are ignored: removing them recovers no space.

**Recoverable space is an estimate.** It is the logical size of the redundant copies (`size × (copies − 1)` per group). Compression, sparse files, clones/reflinks and snapshots can change what the disk actually frees, and nothing is freed until you empty the deletion cache.

## Which copy is kept: the hierarchy

For every verified group FMF suggests one copy to keep, using a simple and deterministic hierarchy:

1. **Copies in Downloads are the first candidates to remove.** A copy outside Downloads (an *organized* location) is preferred as the one to keep. Downloads is detected through the OS known-folder API, not just by the folder name.
2. **Otherwise, a generic rule:** keep the oldest copy (most likely the original); on a tie, the one with the shortest path; then alphabetical order, so the result is always the same.
3. **You can choose another one.** Every figure and the map are recalculated with your choice.

The suggestion is shown with its reason ("kept outside Downloads", "generic rule: oldest copy"). It is never applied automatically.

## Organizer and context rules

FMF looks at loose files in **Downloads** and **Desktop** and suggests a destination from the file type and from keywords in the file name (Spanish and English):

| Context | Destination |
|---|---|
| Screenshots (`screenshot`, `captura`, `pantallazo`) | `Pictures/Capturas` |
| Other images | `Pictures/<year>` |
| Videos | `Videos/<year>` |
| Audio | `Music` |
| Invoices and receipts (`factura`, `invoice`, `recibo`, `receipt`, `ticket`) | `Documents/Facturas` |
| Contracts (`contrato`, `contract`) | `Documents/Contratos` |
| CVs (`cv`, `curriculum`, `resume`) | `Documents/Personal` |
| Banking (`nomina`, `payslip`, `banco`, `bank`, `extracto`) | `Documents/Finanzas` |
| PDF / other documents | `Documents/PDF`, `Documents/Textos` |
| Spreadsheets / presentations | `Documents/Hojas de cálculo`, `Documents/Presentaciones` |
| Compressed archives | `Documents/Archivos comprimidos` |
| Installers (`.exe`, `.msi`, `.dmg`, `.deb`…) | `Downloads/Instaladores` |
| Source code | `Documents/Código` |

`<year>` is the file's last-modified year. **Auto-organize** builds a plan with all these suggestions; existing destination files and name collisions (case-insensitive) are flagged as conflicts and skipped, never overwritten. Nothing is selected at first (safety rule 4): you review the preview, tick the moves you want and confirm. The Organize screen also lists general recommendations computed from your scan (for example, how much of the redundant space sits in Downloads, or old installers that can be reviewed).

## Deletion cache

Removing a duplicate does **not** delete it. FMF moves it into its own deletion cache so an accidental removal can be undone from **History → Deletion cache → Restore**.

- The move is an atomic same-volume rename into the app's local data directory, so no data is copied or rewritten.
- The cache has a **maximum size** (Settings; 5 GiB by default). When it is full, new removals are refused: nothing is pushed out. After 30 days an entry is only marked as old.
- Disk space is freed when **you** empty the folder; the app opens it for you.
- Files on a different volume than the cache are not removed.
- Restore checks the content, puts the file back at its original path and refuses to overwrite anything already there.

## Why Rust

FindMyFile reads the full content of every file that could be a duplicate, often thousands of them, and is built to move user data. The language has to make that **fast** and, above all, **hard to get wrong**.

| Requirement | How Rust meets it |
|---|---|
| **No memory bugs while touching user files** | Ownership and borrowing are checked at compile time: no use-after-free, buffer overflows or null pointers, without a garbage collector. Memory-safety bugs are the most common source of security flaws in C/C++ tools. |
| **Parallel hashing without data races** | Sharing data between threads that is not thread-safe does not compile (`Send`/`Sync`). FMF hashes files on a bounded `rayon` pool and the compiler guarantees the workers cannot corrupt shared state. |
| **Every I/O error is handled** | File operations return `Result`; ignoring an error is a visible decision, not an accident. A failed read or a full disk can never be silently treated as "identical" or "done". |
| **Safety rules encoded in types** | Plans are *moved* into the executor, so the same plan object cannot be executed twice. Paths stay as native `PathBuf`/`OsString` (no lossy UTF-8 conversion), so names with unusual characters are never corrupted. |
| **Native speed, small footprint** | Compiled to machine code with zero-cost abstractions; BLAKE3 uses SIMD. No interpreter or VM is shipped. |
| **One codebase, three OSes** | The same code is written for Windows, macOS and Linux; platform differences (file identity, atomic no-overwrite rename) are isolated behind `#[cfg]` blocks. Only Windows is tested and packaged so far. |
| **Desktop shell in the same language** | Tauri 2 is written in Rust: the backend commands, permissions and window live in one typed codebase, and the installer is a fraction of an Electron app. |

Compared with the usual alternatives: **C/C++** give the same speed without the memory-safety guarantees; **Go** is memory-safe but garbage-collected and less precise for low-level file APIs; **Python/Node** would need a runtime installed or bundled and are much slower for hashing (the product contract also forbids a Python runtime); **Electron** ships a whole browser per app.

## Architecture

```mermaid
flowchart LR
  UI["React + TypeScript UI<br/>(Vite, plain CSS, custom icons)"] -- "typed commands<br/>(opaque IDs only)" --> CMD["Tauri 2 commands<br/>src-tauri"]
  CMD -- "progress / change events" --> UI
  CMD --> CORE["fmf-core (Rust)<br/>scan · verify · rules · plans · cache"]
  CORE --> FS[("Selected folders<br/>(read-only scan)")]
  CORE --> DATA[("App local data<br/>settings · history · deletion cache")]
```

- **`crates/fmf-core`** holds all the domain logic and every operation on the analyzed files: scan, verification, plans, moves and the deletion cache. It does not depend on Tauri, so it is fully unit-tested with synthetic temporary folders.
- **`src-tauri`** is the adapter: commands, job state, progress events, the folder picker, the window and the opt-in tracker (`tracker.rs`). It also writes the app's own files (settings and history) in its local data directory, never inside the analyzed folders. The capability file only lets the web view listen to the app's own events; there is **no shell, no generic file access and no remote content**, and a strict Content Security Policy is set.
- **`src/`** is the React UI. It renders results and sends typed commands; it never decides what to delete or move.

| Library | Why it was chosen |
|---|---|
| **Tauri 2** (not Electron) | Uses the OS web view (WebView2, WKWebView, WebKitGTK): small installers, low memory, and an explicit capability/permission model for IPC. |
| **React + TypeScript + Vite** | Typed UI code, fast builds, no runtime server. |
| **BLAKE3** | Very fast cryptographic hash, streaming-friendly and SIMD-accelerated. |
| **rayon** (bounded pool) | Parallel hashing with a capped number of threads so the disk and UI stay responsive. |
| **windows-sys** | Direct Windows calls to identify, hold and move the exact file. |
| **notify** | Cross-platform file-change notifications for the opt-in tracker. |
| **dirs** | OS known-folder lookup (Downloads, Documents, Pictures…) instead of guessing by name. |

## Versions and testing

Each version adds a **different kind of test**, so confidence grows layer by layer. Full details, commands and results are in [CHANGELOG.md](CHANGELOG.md); the independent security audit, with the state of each finding, is in [AUDIT.md](AUDIT.md).

| Version | Scope | Test focus |
|---|---|---|
| `0.1.0` | Read-only engine: scan, exact-duplicate verification, keep-copy hierarchy, similar names | Unit tests on synthetic folders, determinism, *no-mutation* check (tree snapshot before/after) |
| `0.2.0` | Safe operations: single-use plans, deletion cache with limits, restore, organizer moves | Adversarial tests: file changed after scan, kept copy deleted, destination collision, plan reuse, cache eviction |
| `0.3.0` | Desktop app: Tauri commands and the full UI | Frontend unit tests, release build, smoke test of the built `.exe` through its real IPC, visual review against the mockups, dependency and licence audit, secret scan, measured scan benchmark |
| `0.4.0` | Audit corrections, map detail, ten appearances; **analysis-only (diagnostic) edition for Windows** | 106 Rust, 20 interface and 5 privacy tests; safeguards switched off one by one to prove the tests notice; installed app driven from outside with synthetic files; 50,000-file run |

**Recommended: [0.4.0](https://github.com/Fredplusplus10/FMF-FindMyFile/releases/tag/v0.4.0), Windows 10/11 x64, analysis only.** It finds, explains and plans, but never moves, deletes or restores a file. 0.3.0 must not be distributed: see [CHANGELOG.md](CHANGELOG.md#recommended-version).

## Build from source

### Prerequisites

| OS | Requirements |
|---|---|
| All | [Rust](https://rustup.rs) 1.89 or newer, [Node.js](https://nodejs.org) LTS + npm, [Python](https://www.python.org) 3.9 or newer (only for `scripts/release.py` and its tests) |
| Windows | Microsoft C++ Build Tools (MSVC) and the WebView2 runtime (preinstalled on Windows 10/11) |
| macOS | Xcode Command Line Tools |
| Linux | `webkit2gtk-4.1`, `libgtk-3`, `librsvg2`, `pkg-config` and a C toolchain (see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)) |

### Commands

```bash
npm ci                      # install the exact frontend dependencies from the lockfile
npm run tauri dev           # run the app in development mode
npm run demo                # UI only, in a browser, with a synthetic demo backend (no disk access)
cargo test --workspace      # run the Rust test suite (synthetic temp folders only)
npm test                    # run the frontend unit tests
npm run tauri build         # build the release binary and installers
```

Builds analyze and prepare plans only. To test changes to files, with synthetic data only, add the `writes` feature: `cargo test --workspace --features writes` or `npm run tauri dev -- --features writes`. Never distribute a build with it.

To build an installer meant for other people, use `python scripts/release.py`: it removes the paths of your computer from the program and fails if any is left, also inside the installer. On Windows it writes `target/dist/release/bundle/nsis/FindMyFile_<version>_x64-setup.exe` (about 3 MB, per user, no administrator rights). Builds are unsigned, so Windows SmartScreen may warn.

Quality checks run before every push:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo audit && cargo deny check
npm run build && npm test
python -m unittest discover -s scripts
gitleaks git
```

## Project layout

```text
.
├── assets/               brand, custom icons (+ icon-registry.json), installer icons
├── crates/fmf-core/      domain logic: scan, duplicate verification, rules, plans, deletion cache
├── src-tauri/            Tauri 2 shell: commands, events, capabilities, bundling
├── src/                  React + TypeScript UI (src/dev/demo.ts: synthetic backend for `npm run demo`)
├── scripts/              brand files, icons, captures and the release build with its privacy check
├── docs/                 also the GitHub Pages site
│   ├── index.html        download page of the Windows installer (self-contained)
│   ├── design/           approved mockups, 2.5D depth spec and tokens, QA
│   ├── screenshots/      screenshots of the real app with synthetic data
│   ├── handoff/          product contract (PRODUCT_SPEC.md) and project state
│   ├── adr/              architecture decision records
│   └── AUDIT.md          earlier test log (historical)
├── AUDIT.md              independent audit, state of each finding and pending work
├── CHANGELOG.md          versions and tests run
├── PROJECT_GUIDE.md      development guide (Spanish): product rules, design and workflow
├── deny.toml             cargo-deny policy: allowed licences and sources
├── LICENSE               Apache-2.0 (source code)
└── NOTICE                rights reserved for brand, icons and mockups; third-party notices
```

## Privacy

- No account, no telemetry, no analytics, no network requests.
- Scan results stay in memory; history and the deletion cache stay on your machine in the app's local data directory. They can contain your file paths, so FMF never uploads or exports them.
- No AI and no remote services are involved in any decision.

## Limitations and roadmap

- **Diagnostic alpha.** Changes to files are off until a second independent audit. Windows is the only platform tested, and the only installer built is the Windows one (NSIS). On macOS and Linux the app could only analyze, because the exact-file guarantee is not implemented there yet.
- Results are kept in memory for the session (no persistent index yet); a SQLite index is planned.
- "Similar" means similar **names** plus visible metadata, not semantic or visual similarity.
- Moves and the deletion cache work within a single volume; cross-volume moves are blocked by design.
- Installers are not code-signed yet.

Next steps, in order, are at the end of [AUDIT.md](AUDIT.md).

## License

Source code: [Apache License 2.0](LICENSE).
The FindMyFile name, logo, icons and design mockups are **not** covered by that license; see [NOTICE](NOTICE).
