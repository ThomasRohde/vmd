---
type: Architecture
title: Cold-Open & Frame-1 Architecture
description: Explains how VMD achieves sub-second cold opening, zero startup directory scans, lazy Tree-sitter editor creation, and <2ms single-instance IPC wakeup.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/main.rs
tags:
  - performance
  - startup
  - gpui
  - ipc
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:11:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:11:00Z
sources:
  - id: main-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/main.rs
    title: VMD binary entry point and fast-path CLI/IPC dispatch
    last_modified: 2026-12-06
  - id: app-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/app.rs
    title: VmdApp startup orchestration and background indexing
    last_modified: 2026-12-06
---

# Summary

VMD is engineered to open Markdown files faster than browser- or Electron-based viewers by keeping the frame-1 critical path strictly minimal[^main-rs].

## Startup Fast Paths

1. **Zero-GPU Headless CLI Gate**: `handle_cli_args()` executes before GPUI or Direct3D initializes, so `vmd validate`, `vmd okf`, `vmd graph`, and `vmd mcp` incur zero windowing overhead[^main-rs].
2. **Single-Instance Localhost IPC (`<2ms`)**: When `single_instance` is enabled and `--new-window` is not passed, a second launch forwards its file/folder/section payload over localhost TCP to the running instance and exits immediately — see [Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md).
3. **Frame-1 View Mode**: Single-file launches parse immediately via `pulldown-cmark` SIMD ([Markdown Parser & AST Engine](/systems/markdown-parser-ast.md)) and paint text on frame 1 without scanning the directory tree (`ExplorerTree::new_lazy`)[^app-rs].
4. **Lazy Editor & Off-Thread Work**:
   - Tree-sitter `InputState` buffers are allocated only when switching to Split or Edit mode ([GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)).
   - Mermaid, LaTeX, and Graphviz diagrams compile asynchronously on GPUI's background executor ([Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)).
   - Vault indexing, OKF bundle detection, backlinks, and LSP completion snapshots run off-thread inside `VmdApp::refresh_vault_and_backlinks()`[^app-rs].

## Related

- [Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)
- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md)
- [CLI & Dual-Binary Console Launcher](/interfaces/cli-and-console-launcher.md)
