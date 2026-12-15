# ADR 0001: Rust engine, Tauri 2 shell, React UI

## Context
FindMyFile reads every file in the folders a user picks and may move them. It must be fast on large trees, must not corrupt or lose data, must run on Windows, macOS and Linux, and must be small and free to distribute.

## Decision
- **Engine in Rust** (`crates/fmf-core`), with no UI or framework dependency. Memory safety without a garbage collector, data-race freedom checked by the compiler (parallel hashing with rayon), `Result`-based error handling that cannot be silently ignored, and one native binary per platform.
- **Tauri 2** as the desktop shell (`src-tauri`): it uses the system web view (WebView2, WKWebView, WebKitGTK) instead of shipping Chromium, and exposes only an explicit list of typed commands to the interface.
- **React + TypeScript** for the interface, plain CSS from the approved design tokens.

## Consequences
- The Windows installer is about 2.3 MiB instead of the 80+ MiB typical of Electron apps.
- The trusted code (file access) is all Rust; the web view gets `core:default` capabilities only, no shell or file-system plugin, and a strict CSP.
- Each OS needs its own native build and test; only Windows is verified so far.
- Rendering differences between system web views must be checked per OS.
