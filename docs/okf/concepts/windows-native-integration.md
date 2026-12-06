---
type: Principle
title: Windows-Native Integration Philosophy
description: Documents VMD's zero-dependency native Win32/COM integrations for per-user installation, Windows 11 Explorer menus, System Tray, clipboard imaging, and Recycle Bin safety.
resource: https://github.com/ThomasRohde/vmd/blob/master/shell-ext/src/lib.rs
tags:
  - windows
  - win32
  - installer
  - com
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
  - id: shell-ext-lib
    resource: https://github.com/ThomasRohde/vmd/blob/master/shell-ext/src/lib.rs
    title: Zero-dependency pure-Rust Windows 11 IExplorerCommand COM DLL
    last_modified: 2026-12-06
  - id: nsis-script
    resource: https://github.com/ThomasRohde/vmd/blob/master/installer/vmd.nsi
    title: Per-user NSIS Windows installer script
    last_modified: 2026-12-06
---

# Summary

Rather than shipping heavy runtime wrappers or requiring administrator elevation, VMD integrates directly with Windows 11 via tiny, zero-dependency FFI modules in Rust[^shell-ext-lib][^nsis-script].

## Native Integration Pillars

- **Per-User Zero-UAC Install**: Installs to `%LOCALAPPDATA%\Programs\VMD`, registers user `PATH` (`bin\vmd.exe`), optional `.md` associations, and closes running instances cleanly during upgrades ([Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md))[^nsis-script].
- **Modern Windows 11 Context Menu**: Uses a ~100 KB pure-Rust `IExplorerCommand` COM DLL + Sparse MSIX package (`AppxManifest.xml`) so **Open in VMD** appears directly in Windows 11's primary right-click menu ([Windows 11 Shell Extension](/systems/windows-shell-extension.md))[^shell-ext-lib].
- **Recoverable File Deletion**: Explorer delete calls `SHFileOperationW` with `FOF_ALLOWUNDO` so deleted notes go to the Windows Recycle Bin instead of vanishing permanently.
- **Native Tray & Clipboard**: Lazy `Shell_NotifyIconW` tray support ([Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md)) and native `CF_DIB` / `PNG` clipboard image reading ([Editor Ergonomics, LSP & Clipboard Imaging](/systems/editor-ergonomics-and-lsp.md)).

## Related

- [Windows 11 Shell Extension](/systems/windows-shell-extension.md)
- [Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md)
- [Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md)
- [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)
