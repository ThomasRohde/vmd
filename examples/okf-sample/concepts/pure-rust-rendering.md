---
type: Architecture
title: Pure-Rust Rendering Architecture
description: Compiles CommonMark, GFM, Mermaid, LaTeX Math, and Graphviz DOT natively in Rust with zero external runtimes.
resource: https://github.com/ThomasRohde/vmd
tags:
  - rust
  - rendering
  - dialects
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:codex-v1
  at: 2026-12-06T09:00:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T10:30:00Z
sources:
  - id: vmd-dialects
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/mod.rs
    title: VMD Dialect Plugin Registry
    last_modified: 2026-12-06
  - id: vmd-merman
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/diagrams/mermaid.rs
    title: Pure-Rust Mermaid Backend
    last_modified: 2026-12-06
---

# Summary

VMD renders Markdown and technical diagrams inside a single native binary without Node.js, headless Chromium, or Python[^vmd-dialects].

## Rendering Pipeline

- **Text & Layout**: `pulldown-cmark` SIMD parses Markdown directly into GPU-accelerated GPUI display lists via [GPU Renderer Core](/systems/gpu-renderer.md).
- **Diagrams & Math**: `merman`, `latex-rust`, and `graphviz-pure` produce vector SVG that rasterizes off-thread via `usvg` and `resvg`[^vmd-merman].
- **Validation Gate**: Every diagram block is compile-checked during [Release Verification Workflow](/processes/release-verification.md).

## Related

- [GPU Renderer Core](/systems/gpu-renderer.md)
- [OKF Knowledge Engine](/systems/okf-engine.md)
- [Release Verification Workflow](/processes/release-verification.md)
