# ADR 0003: Deletion cache instead of delete

## Context
Removing duplicates is the main way FindMyFile frees space, and the most dangerous one. Users make mistakes, and "the copy in Downloads" is sometimes the one they wanted.

## Decision
- Nothing is deleted permanently, and there is no fallback to `unlink`.
- A removed copy is **renamed** into a cache folder in the app's data directory (same volume: a rename, never a copy), recorded in a manifest written atomically, and can be restored to its original path. Restore never overwrites.
- The cache has a maximum size and age (default 5 GB / 30 days, user-adjustable within 0.5–1000 GB and 1–365 days). Entries over the limits, oldest first, go to the **OS trash**; if the trash call fails, the entry stays in the cache.
- On Windows the "trash" can silently be a permanent delete (drives without a Recycle Bin, "delete immediately" volumes, files larger than the bin). `fsops::recycle_bin_accepts` refuses those cases and the file stays where it is.
- Files on another volume than the cache go straight to the OS trash under the same check.

## Consequences
- Space is only freed when an entry leaves the cache; the UI says so.
- Two layers of undo (cache, then OS trash) at the cost of delayed space recovery.
- A damaged manifest is set aside, not deleted; its files stay in the cache folder (see docs/AUDIT.md).
