---
type: Process
title: Windows Installer Packaging Workflow
description: End-to-end release binary compilation, Windows 11 shell extension DLL build, NSIS packaging, superseded dist/ cleanup, and UTF-8 no-BOM SHA256SUMS.txt generation.
resource: https://github.com/ThomasRohde/vmd/blob/master/installer/build-installer.ps1
tags:
  - installer
  - nsis
  - windows
  - packaging
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:14:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:14:00Z
sources:
  - id: build-ps1
    resource: https://github.com/ThomasRohde/vmd/blob/master/installer/build-installer.ps1
    title: PowerShell release build and NSIS installer packaging script
    last_modified: 2026-12-06
  - id: vmd-nsi
    resource: https://github.com/ThomasRohde/vmd/blob/master/installer/vmd.nsi
    title: NSIS per-user installer definition
    last_modified: 2026-12-06
---

# Summary

Produces the self-contained per-user Windows x64 installer (`dist/VMD-Setup-<version>-x64.exe`) and matching checksum manifest (`dist/SHA256SUMS.txt`)[^build-ps1][^vmd-nsi].

## Packaging Steps (`.\installer\build-installer.ps1`)

1. Reads the canonical version from `Cargo.toml` (unless overridden via `-Version`).
2. Builds `cargo build --release --bins` (`vmd.exe` + `vmd-cli.exe`) and `cargo build --manifest-path shell-ext/Cargo.toml --release` (`vmd_explorer_command.dll`)[^build-ps1].
3. Compiles `installer\vmd.nsi` with `makensis` using LZMA whole-archive compression (~20 MB installer) bundling `vmd.exe`, `bin\vmd.exe`, `vmd_explorer_command.dll`, `AppxManifest.xml`, and `vmd_150.png` / `vmd_44.png`[^vmd-nsi].
4. Deletes older superseded `dist/VMD-Setup-*.exe` installers while keeping `target/` warm (pass `-CleanTarget` only on explicit disk-reclaim requests)[^build-ps1].
5. Writes `dist/SHA256SUMS.txt` in **UTF-8 without BOM** for [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)[^build-ps1].

## Related

- [Windows-Native Integration Philosophy](/concepts/windows-native-integration.md)
- [Windows 11 Shell Extension](/systems/windows-shell-extension.md)
- [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)
- [CI, Release & GitHub Pages Automation](/processes/release-and-ci-automation.md)
