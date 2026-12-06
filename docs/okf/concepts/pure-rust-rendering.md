---
type: Architecture
title: Pure-Rust Rendering Pipeline
description: Documents VMD's zero-runtime Markdown, Mermaid, LaTeX Math, and Graphviz DOT compilation and shared GPU HiDPI rasterization pipeline.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/mod.rs
tags:
  - rust
  - rendering
  - mermaid
  - latex
  - graphviz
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
  - id: dialects-mod
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/mod.rs
    title: Unified dialect options and shared SVG-to-PNG rasterizer
    last_modified: 2026-12-06
  - id: diagrams-mod
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/diagrams/mod.rs
    title: Diagram cache keys and render results
    last_modified: 2026-12-06
---

# Summary

Every first-party Markdown extension and visual diagram language in VMD compiles natively in Rust with zero external runtimes (no Node.js, headless Chromium, Python, or Graphviz binaries)[^dialects-mod].

## Unified Visual Pipeline

- **Shared Font Database**: `shared_svg_fontdb()` lazily initializes a process-wide `usvg::fontdb::Database` seeded with Merman's bundled sans/monospace fonts plus OS fonts (`Segoe UI`, `Cascadia Code`)[^dialects-mod].
- **Shared SVG-to-HiDPI PNG Rasterizer**: `rasterize_svg_to_png()` parses vector SVG with `usvg`, caps dimensions at `4096px` to prevent OOM on extreme graphs, and rasterizes crisp `1.0x–3.0x` HiDPI bitmaps via `resvg` and `tiny-skia`[^dialects-mod].
- **Unified Cache Key**: `DiagramCacheKey` hashes `(dialect, content_hash, dark_mode, preset, scale)` so switching between Dark+ and Light+ themes or Mermaid presets re-renders affected diagrams cleanly without stale artifacts[^diagrams-mod].
- **Zero-Runtime First-Party Backends**: Mermaid (`merman`), LaTeX Math (`latex-rust` + embedded STIX Two Math), and Graphviz DOT (`graphviz-pure` across 8 layout engines) all feed this same pipeline — see [Mermaid & Visual Dialect Backends](/systems/mermaid-and-visual-dialects.md).

## Related

- [Cold-Open & Frame-1 Architecture](/concepts/cold-open-architecture.md)
- [Markdown Parser & AST Engine](/systems/markdown-parser-ast.md)
- [Mermaid & Visual Dialect Backends](/systems/mermaid-and-visual-dialects.md)
- [External Dialect Plugin Manifest Schema](/data/external-plugin-manifest.md)
