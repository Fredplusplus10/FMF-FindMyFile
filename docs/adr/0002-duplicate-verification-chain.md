# ADR 0002: Duplicate verification chain

## Context
Calling two files "duplicates" when they are not would lead a user to remove a unique file. Reading every byte of every file is too slow on large folders.

## Decision
Files are only compared when they could be equal, in stages that each discard most candidates:
1. Same size (no reading).
2. BLAKE3 of the first 64 KiB.
3. BLAKE3 of the whole file.
4. Byte-by-byte comparison against the group's first member before the group is reported.

Hard links (same physical file) are collapsed by file identity so that one file is never reported as two copies. Symlinks, reparse points, cloud placeholders and system entries are skipped.

## Consequences
- A reported group is identical byte by byte, not "probably identical".
- Most files are never fully read; the measured rate is in CHANGELOG 0.3.0.
- Files are opened, locked and hashed again right before a removal or a move (ADR 0004), so a file edited or replaced after the scan is never acted on.
- A file that could not be read is reported as *unverified*, never as unique or different.
