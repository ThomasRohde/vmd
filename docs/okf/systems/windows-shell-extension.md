---
type: System
title: Windows 11 Shell Extension
description: Zero-dependency pure-Rust IExplorerCommand COM DLL, Sparse MSIX AppxManifest package, and HKCU classic fallback providing native Open in VMD in Windows 11 Explorer.
resource: https://github.com/ThomasRohde/vmd/blob/master/shell-ext/src/lib.rs
tags:
  - windows
  - com
  - msix
  - explorer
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
  - id: shell-ext-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/shell-ext/src/lib.rs
    title: Pure-Rust COM IExplorerCommand and IClassFactory implementation
    last_modified: 2026-12-06
  - id: shell-menu-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/shell_menu.rs
    title: Sparse MSIX registration and HKCU context-menu management
    last_modified: 2026-12-06
  - id: appx-manifest
    resource: https://github.com/ThomasRohde/vmd/blob/master/installer/AppxManifest.xml
    title: Sparse MSIX manifest registering OpenInVMD verb for files and folders
    last_modified: 2026-12-06
---

# Summary

Brings **Open in VMD** directly into Windows 11's primary right-click Explorer menu (not hidden under "Show more options") for files, folders, and directory backgrounds using a ~100 KB pure-Rust COM DLL[^shell-ext-rs][^appx-manifest].

## Architecture

- **Pure-Rust COM DLL (`shell-ext/src/lib.rs`)**: Exports `DllGetClassObject` and `DllCanUnloadNow`, implementing `IClassFactory` and `IExplorerCommand` (`CLSID {E7A93B2C-6F41-4D8E-9A1B-5C3D2F8E1A04}`) with manual vtables and zero `windows-rs` crate overhead[^shell-ext-rs].
- **Sparse MSIX Registration (`installer/AppxManifest.xml`, `src/shell_menu.rs`)**: Registers `ThomasRohde.VMD.ShellExtension` via `Add-AppxPackage -ExternalLocation <install_dir> -Register` alongside `HKCU\Software\Classes` classic menu entries so both Windows 11 modern and classic menus stay synchronized[^shell-menu-rs][^appx-manifest].
- **CLI & Settings Management**: Toggleable live under **Settings > Window & System** or controlled from PowerShell via `vmd context-menu [status|install|uninstall] [--json]`[^shell-menu-rs].

## Related

- [Windows-Native Integration Philosophy](/concepts/windows-native-integration.md)
- [Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md)
- [Live Settings Surface](/systems/settings-surface.md)
- [CLI & Dual-Binary Console Launcher](/interfaces/cli-and-console-launcher.md)
