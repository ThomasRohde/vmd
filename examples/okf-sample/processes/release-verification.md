---
type: Process
title: Release Verification Workflow
description: Runs cargo tests, builds release binaries and shell DLL, compiles the NSIS installer, and publishes SHA-256 checksums.
tags:
  - release
  - ci
  - nsis
timestamp: 2026-12-06
status: stable
---

# Summary

Every tagged release runs `cargo test --bin vmd`, validates Markdown links and diagrams, packages the Windows installer, and signs `SHA256SUMS.txt`.

## Related

- [Pure-Rust Rendering Architecture](/concepts/pure-rust-rendering.md)
- [Windows 11 Shell Extension](/systems/shell-extension.md)
- [Documentation Pipeline](/processes/documentation-pipeline.md)
