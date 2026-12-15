# ADR 0004: Single-use plans with revalidation

## Context
Between the moment a user reviews a change and the moment it runs, files can change, disappear or be created. The interface could also be confused or compromised; it must not be able to name arbitrary paths.

## Decision
- The interface sends **file IDs** from the current scan, never paths. Scan roots come from an allow-list (OS known folders and the native folder dialog).
- The backend builds an immutable **plan** (what is kept, what moves where) that the user confirms. It refuses selections that would remove every copy of a group, hard-linked files and unknown IDs.
- A plan expires after 15 minutes, is consumed **by value** when executed (the compiler forbids reuse) and is dropped when a new scan replaces the results.
- Right before each operation the file and the kept copy are checked again: same size and mtime, and both must re-hash to the verified BLAKE3. Moves use a no-replace primitive (`MoveFileExW` without `REPLACE_EXISTING`; `link` + `unlink` on Unix) and fail across volumes instead of copying.
- A history entry is written **before** the plan runs and completed after, so an interrupted run is visible.

## Consequences
- Every result is reported per file: done, cached, trashed, blocked (with the reason) or failed.
- Repeating an action requires a new review; this is intentional.
