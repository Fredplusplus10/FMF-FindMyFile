# Architecture decision records

Short records of decisions that shape FindMyFile, each with its context, the choice and its consequences.

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-rust-engine-tauri-shell.md) | Rust engine, Tauri 2 shell, React UI | Accepted |
| [0002](0002-duplicate-verification-chain.md) | Size → partial hash → full BLAKE3 → byte comparison | Accepted, amended |
| [0003](0003-deletion-cache-instead-of-delete.md) | Removed copies go to a same-volume deletion cache, never deleted | Accepted, amended (no OS trash) |
| [0004](0004-single-use-plans-with-revalidation.md) | Every change runs from a single-use, expiring, revalidated plan | Accepted, amended (physical identity) |
| [0005](0005-in-memory-results.md) | Scan results stay in memory for now (no persistent index) | Accepted, to revisit |
