# ADR 0005: Scan results stay in memory (for now)

## Context
The product spec proposes SQLite for a persistent index. A persistent index would make re-scans faster but also stores the user's full file list on disk, needs migrations, and adds a dependency.

## Decision
For the 0.x versions, scan results live in memory for the session. Only settings, context answers, operation history and the deletion cache manifest are written, all in the app's local data directory.

## Consequences
- Each session starts with a new scan (measured at about 2 s for 20,000 files on the reference machine; see CHANGELOG 0.3.0).
- Less personal data at rest and no schema to migrate.
- To revisit when incremental scans or very large trees need it.
