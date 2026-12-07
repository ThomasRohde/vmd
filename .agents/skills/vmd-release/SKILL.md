---
name: vmd-release
description: >-
  Cut, commit, tag, push, and locally install a VMD release. Use when the user asks to
  commit and release a new version (patch, minor, or major), publish a tag, or reinstall VMD locally.
---

# VMD Release Workflow

Follow this procedure whenever cutting a new VMD release so the entire build, git commit/tag/push, and local reinstall run through one prefix-approvable command.

## 1. Bump All 6 Versioned Files

Update the target version `X.Y.Z` across all six locations before invoking the release script:

1. `Cargo.toml` — `version = "X.Y.Z"`
2. `CHANGELOG.md` — add `## [X.Y.Z] - YYYY-MM-DD` section under `## [Unreleased]`
3. `README.md` — `VMD-Setup-X.Y.Z-x64.exe`
4. `installer/vmd.nsi` — `!define APP_VERSION "X.Y.Z"`
5. `installer/AppxManifest.xml` — `Version="X.Y.Z.0"` (4-part MSIX version)
6. `site/src/data/manual.ts` — `RELEASE_VERSION = 'X.Y.Z'` and `INSTALLER_URL`

## 2. Check Working Tree

Inspect `git status --short` and confirm the exact list of modified/new files that belong in the release commit. Never stage unrelated dirty files.

## 3. Write `.release-request.json` & Run the Zero-Argument Release Command

Because `pwsh` is a shell interpreter, Antigravity matches **Always Allow** against the exact command string rather than prefix-generalizing arguments. Always pass release metadata through the gitignored `.release-request.json` file so the terminal command stays **byte-for-byte identical** on every release:

1. Write `.release-request.json` at the repo root:
   ```json
   {
     "version": "X.Y.Z",
     "message": "Release vX.Y.Z: short summary",
     "files": [
       "Cargo.toml",
       "CHANGELOG.md",
       "README.md",
       "installer/AppxManifest.xml",
       "installer/vmd.nsi",
       "site/src/data/manual.ts",
       "src/changed_file.rs"
     ]
   }
   ```
   *(Optional boolean fields: `"skip_tests"`, `"skip_build"`, `"skip_push"`, `"skip_install"`, `"dry_run"`.)*

2. Invoke [installer/release.ps1](../../../installer/release.ps1) with **no arguments** (`BypassSandbox: true`, `NotificationTimeoutSeconds: 480`):

```powershell
pwsh -NoProfile -File installer/release.ps1
```

Once the user clicks **Always Allow** on `pwsh -NoProfile -File installer/release.ps1`, every future version runs completely hands-free, and `release.ps1` automatically deletes `.release-request.json` upon completion.

### What `installer/release.ps1` Does Automatically
- Verifies branch `master`, validates all 6 version files match `-Version`, and checks tag `vX.Y.Z` does not exist.
- Runs `cargo test`.
- Calls `installer/build-installer.ps1 -Version X.Y.Z` (builds `vmd.exe`, `vmd-cli.exe`, `vmd_explorer_command.dll`, compiles `dist/VMD-Setup-X.Y.Z-x64.exe`, deletes superseded installers in `dist/`, writes UTF-8 no-BOM `dist/SHA256SUMS.txt`, and **keeps `target/` intact**).
- Stages only `-Files`, commits with `-Message`, creates annotated tag `vX.Y.Z`, and pushes `origin master vX.Y.Z` (triggering `.github/workflows/release.yml`).
- Installs `dist/VMD-Setup-X.Y.Z-x64.exe /S` silently and verifies `%LOCALAPPDATA%\Programs\VMD\bin\vmd.exe version --json` reports `"version":"X.Y.Z"`.

### Useful Flags
- `-DryRun`: Validate all 6 version files and branch/tag checks without mutating git or building.
- `-SkipTests`: Skip `cargo test` if the exact commit was already tested.
- `-SkipPush`: Commit and tag locally without pushing to `origin`.
- `-SkipInstall`: Skip silent local reinstall.
