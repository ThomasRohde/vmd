---
type: Process
title: Local Build, Test & Validation Workflow
description: Incremental Cargo build conventions (keeping target/ warm), 54-test unit suite, workspace Markdown validation, and strict OKF bundle verification.
resource: https://github.com/ThomasRohde/vmd/blob/master/Cargo.toml
tags:
  - build
  - testing
  - cargo
  - validation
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
  - id: cargo-toml
    resource: https://github.com/ThomasRohde/vmd/blob/master/Cargo.toml
    title: VMD Cargo manifest and release profile configuration
    last_modified: 2026-12-06
  - id: ci-yml
    resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/ci.yml
    title: Windows CI build, test, and validation gate
    last_modified: 2026-12-06
---

# Summary

Defines the standard local verification loop before committing or tagging any VMD change[^cargo-toml][^ci-yml].

## Verification Gates

1. **Keep `target/` Warm**: Never run `cargo clean` or delete `target/` during active development so Cargo's compiled GPUI/Merman dependency cache enables ~15–25s incremental rebuilds.
2. **Type-Check & Unit Tests**:
   ```powershell
   cargo check --bins
   cargo check --manifest-path shell-ext/Cargo.toml
   cargo test --bin vmd
   ```
   Verifies all 54 tests across Markdown parsing, pure-Rust Mermaid/LaTeX/Graphviz rendering, Obsidian PKM, OKF v0.1/v0.2 parsing & link resolution, Vault Graph layout, SHA-256 auto-updater, and the 16-tool MCP protocol[^ci-yml].
3. **Document & OKF Validation**:
   ```powershell
   cargo run --bin vmd -- validate . --json
   cargo run --bin vmd -- okf validate docs\okf --strict
   cargo run --bin vmd -- okf validate examples\okf-sample --strict
   ```
4. **Astro Manual Build**:
   ```powershell
   $env:ASTRO_TELEMETRY_DISABLED='1'; npm --prefix site run build
   ```

## Related

- [Windows Installer Packaging Workflow](/processes/windows-installer-packaging.md)
- [CI, Release & GitHub Pages Automation](/processes/release-and-ci-automation.md)
- [OKF Bundle Authoring & Maintenance](/processes/okf-bundle-maintenance.md)
