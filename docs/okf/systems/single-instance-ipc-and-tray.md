---
type: System
title: Single-Instance IPC & System Tray
description: Localhost TCP JSON IPC protocol for <2ms wakeup and live vmd present commands, paired with a lazy Win32 System Tray and Pin Always-on-Top support.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/ipc.rs
tags:
  - ipc
  - tray
  - win32
  - sidecar
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:13:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:13:00Z
sources:
  - id: ipc-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ipc.rs
    title: Localhost TCP IPC server, client, and live status snapshot
    last_modified: 2026-12-06
  - id: tray-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/tray.rs
    title: Lazy Win32 Shell_NotifyIconW System Tray and SetWindowPos Always-on-Top
    last_modified: 2026-12-06
---

# Summary

Connects CLI commands, MCP tool calls, and secondary file launches to the active VMD desktop window over loopback TCP while allowing VMD to live unobtrusively in the Windows System Tray[^ipc-rs][^tray-rs].

## Mechanics

- **Localhost IPC (`src/ipc.rs`)**:
  - Primary VMD instance binds an ephemeral `127.0.0.1` port and writes connection metadata (`port`, `pid`) to `%APPDATA%\vmd\ipc.json`[^ipc-rs].
  - Secondary GUI launches, `vmd present`, `vmd status`, and MCP `vmd_present` / `vmd_active_context` connect in `<2ms` to open files/folders, jump to headings/lines, toggle Follow/Pin, or query the live `ActiveContextSnapshot`[^ipc-rs].
  - Stale lock files from terminated PIDs are automatically detected and replaced cleanly.
- **Lazy Win32 System Tray (`src/tray.rs`)**:
  - Zero initialization cost on cold start; creates a hidden Win32 message window + `Shell_NotifyIconW` icon embedded from `assets/vmd.ico` only on the first minimize-to-tray (`Esc` or titlebar button)[^tray-rs].
  - Left-click / double-click restores VMD to the foreground; right-click opens a native popup menu (`Show VMD` / `Quit VMD`).
  - Also exposes `set_always_on_top()` via `SetWindowPos(HWND_TOPMOST / HWND_NOTOPMOST)` (`Ctrl+Shift+A`)[^tray-rs].

## Related

- [Cold-Open & Frame-1 Architecture](/concepts/cold-open-architecture.md)
- [Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md)
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md)
- [Windows-Native Integration Philosophy](/concepts/windows-native-integration.md)
