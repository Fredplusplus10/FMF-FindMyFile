# ADR 0003: Deletion cache instead of delete

## Context
Removing duplicates is the main way FindMyFile frees space, and the most dangerous one. Users make mistakes, and "the copy in Downloads" is sometimes the one they wanted.

## Decision
- Nothing is deleted permanently, and there is no fallback to `unlink`.
- A removed copy is **renamed** into a cache folder in the app's data directory (same volume: a rename, never a copy), recorded in a manifest written atomically, and can be restored to its original path. Restore never overwrites.
- The cache has a maximum size (default 5 GB, adjustable within 0.5–1000 GB). When it is full, **new removals are refused**; nothing is evicted.
- After a number of days (default 30, 1–365) an entry is marked as old. It is only a notice.
- Files on another volume than the cache are not removed: the operation is blocked.
- The user empties the cache by hand, from its folder. FindMyFile opens that folder but never deletes from it.
- The Windows uninstaller keeps the cache while it holds any file, even if asked to delete the application data.

## Consequences
- Space is only freed when the user empties the folder; the UI says so.
- A damaged manifest is set aside, not deleted. Files without an entry are listed as orphans.

## History
Until the audit of December 2026 entries over the limits went to the OS trash. That was removed (finding F07): the trash can silently be a permanent delete (drives without a Recycle Bin, "delete immediately" volumes, files larger than the bin) and no check can prove in advance that a file will be recoverable.
