# ADR 0004: Single-use plans with revalidation

## Context
Between the moment a user reviews a change and the moment it runs, files can change, disappear or be created. The interface could also be confused or compromised; it must not be able to name arbitrary paths.

## Decision
- The interface sends **file IDs** from the current scan, never paths. Scan roots come from an allow-list (OS known folders and the native folder dialog).
- The backend builds an immutable **plan** (what is kept, what moves where) that the user confirms. It refuses selections that would remove every copy of a group, hard-linked files and unknown IDs.
- A plan expires after 15 minutes, is consumed **by value** when executed (the compiler forbids reuse) and is dropped when a new scan replaces the results.
- The plan records the **physical identity** (volume and file ID), size and date of every object, the kept copy included.
- Right before each operation the file and the kept copy are opened without sharing for writing or deletion, and stay open until it ends. Through those same handles FMF checks the identity, that they are two independent files, that no folder in the path has become a link, and that both still have the verified content. The file is then moved **by its handle**, without replacing anything, so the object that moves is the one that was checked. Another volume fails instead of copying.
- Where the platform cannot give that guarantee (`fsops::CAN_LOCK`, today macOS and Linux) every change is refused and the app only analyzes.
- Distributed builds refuse every change until a second independent audit; the `writes` feature enables them for testing.
- A history entry is written **before** the plan runs and completed after, so an interrupted run is visible.

## Consequences
- Every result is reported per file: cached, moved or blocked (with the reason). An operation whose end was not recorded is shown as unknown.
- Repeating an action requires a new review; this is intentional.
