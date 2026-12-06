---
type: System
title: SHA-256 Verified Auto-Updater
description: Background GitHub Releases update checker with pure-Rust FIPS 180-4 SHA-256 installer verification against SHA256SUMS.txt and detached silent upgrade relaunch.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/updater.rs
tags:
  - updater
  - security
  - sha256
  - releases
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
  - id: updater-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/updater.rs
    title: SemVer comparison, FIPS 180-4 SHA-256, and detached Windows upgrade helper
    last_modified: 2026-12-06
---

# Summary

Keeps installed Windows copies of VMD current automatically by polling GitHub Releases, verifying downloaded installers cryptographically in pure Rust, and applying silent upgrades with session restoration[^updater-rs].

## Upgrade Pipeline

1. **Version Check**: Polls `ThomasRohde/vmd` GitHub Releases (respecting `update_mode: Default | Manual | Off` and `update_include_prereleases`) and compares versions with a full SemVer comparator[^updater-rs].
2. **Pure-Rust SHA-256 Verification**: Downloads `VMD-Setup-<ver>-x64.exe` and `SHA256SUMS.txt` into temp storage, parses the UTF-8 no-BOM manifest, and verifies the installer bytes using an embedded FIPS 180-4 SHA-256 implementation tested against NIST vectors[^updater-rs].
3. **Detached Silent Upgrade**: Clicking **Restart to Update** persists the current session, writes a detached PowerShell upgrade helper (`CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP` with `update.log`), exits VMD cleanly, runs `VMD-Setup-<ver>-x64.exe /S`, and relaunches VMD with all open tabs restored[^updater-rs].

## Related

- [Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md)
- [CI, Release & GitHub Pages Automation](/processes/release-and-ci-automation.md)
- [Live Settings Surface](/systems/settings-surface.md)
- [Settings & Session Persistence Schemas](/data/settings-and-session-store.md)
