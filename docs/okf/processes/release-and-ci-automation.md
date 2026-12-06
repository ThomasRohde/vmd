---
type: Process
title: CI, Release & GitHub Pages Automation
description: GitHub Actions pipelines for Windows CI checks, SemVer tag-driven GitHub Releases with NSIS installers, and automatic Astro manual deployment to GitHub Pages.
resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/release.yml
tags:
  - ci
  - github-actions
  - release
  - pages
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
  - id: release-yml
    resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/release.yml
    title: SemVer tag release build and GitHub Release publisher
    last_modified: 2026-12-06
  - id: ci-yml
    resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/ci.yml
    title: Windows build, unit test, and validation CI workflow
    last_modified: 2026-12-06
  - id: pages-yml
    resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/pages.yml
    title: Astro manual GitHub Pages deployment workflow
    last_modified: 2026-12-06
---

# Summary

Three GitHub Actions workflows automate verification, binary release publishing, and public documentation hosting on every push and SemVer tag[^release-yml][^ci-yml][^pages-yml].

## Workflows

- **CI (`ci.yml`)**: Runs on `master`/`main` pushes and PRs on `windows-latest` — executes `cargo check --bins`, `cargo check --manifest-path shell-ext/Cargo.toml`, `cargo test --bin vmd`, `vmd help --json`, and `vmd validate . --json`[^ci-yml].
- **Release (`release.yml`)**: Triggered by pushing a `vX.Y.Z` tag (or manual `workflow_dispatch`). Verifies tag matches `Cargo.toml`, runs unit tests, builds release binaries + `shell-ext` DLL, compiles the NSIS installer, generates UTF-8 no-BOM `SHA256SUMS.txt`, extracts release notes from `CHANGELOG.md`, and publishes the GitHub Release[^release-yml].
- **Manual Pages (`pages.yml`)**: Triggered when `site/**`, `docs/screenshots/**`, or `pages.yml` change on `master`. Runs `npm ci` + `npm run build` inside `site/` and deploys `site/dist` via `actions/deploy-pages@v4` to `https://thomasrohde.github.io/vmd/`[^pages-yml].

## Related

- [Local Build, Test & Validation Workflow](/processes/local-build-and-testing.md)
- [Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md)
- [Astro Documentation Manual Site](/interfaces/astro-manual-site.md)
- [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)
