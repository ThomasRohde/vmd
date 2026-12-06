---
type: System
title: Mermaid & Visual Dialect Backends
description: Pure-Rust Mermaid (merman), LaTeX Math (latex-rust + STIX Two), Graphviz DOT (8 engines), shared HiDPI rasterizer, and opt-in external CLI dialect plugins.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/diagrams/mermaid.rs
tags:
  - mermaid
  - latex
  - graphviz
  - plugins
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:12:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:12:00Z
sources:
  - id: mermaid-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/diagrams/mermaid.rs
    title: Pure-Rust merman backend and 6 Dark/Light presets
    last_modified: 2026-12-06
  - id: latex-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/latex.rs
    title: Knuth TeX box layout, STIX Two Math SVG, and Unicode inline renderer
    last_modified: 2026-12-06
  - id: graphviz-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/graphviz.rs
    title: Pure-Rust Graphviz DOT compiler across 8 layout engines
    last_modified: 2026-12-06
  - id: external-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/external.rs
    title: Opt-in declarative CLI plugin runner
    last_modified: 2026-12-06
---

# Summary

Compiles visual diagram and equation fences into SVG and HiDPI PNG bitmaps using pure-Rust crates for all built-in dialects and an opt-in manifest runner for third-party CLI tools[^mermaid-rs][^external-rs].

## Supported Visual Backends

- **Mermaid (`src/diagrams/mermaid.rs`)**: Powered by `merman` with bundled fonts, 6 Dark+/Light+ themes (`Studio`, `GitHub`, `Dracula`, `Nord`, `Solarized`, `Monochrome`), off-thread PNG rendering, and headless CLI export (`vmd render-diagram`)[^mermaid-rs].
- **LaTeX Math (`src/dialects/latex.rs`)**: Uses `latex-rust` with embedded **STIX Two Math** for `$$...$$`, ```` ```math ```` / `latex` / `tex`, and hybrid inline `$...$` (crisp Unicode for simple expressions like `$E = mc^2$`, STIX Two Math chips for fractions/integrals/matrices)[^latex-rs].
- **Graphviz DOT (`src/dialects/graphviz.rs`)**: Uses `graphviz-pure` across all 8 engines (`dot`, `neato`, `fdp`, `sfdp`, `twopi`, `circo`, `osage`, `patchwork`), injecting Dark+/Light+ default attributes unless overridden by the diagram[^graphviz-rs].
- **External CLI Plugins (`src/dialects/external.rs`)**: Disabled by default (`dialects.externalPlugins: false`). When enabled, loads JSON manifests from `%APPDATA%\vmd\plugins\*.json` — see [External Dialect Plugin Manifest Schema](/data/external-plugin-manifest.md)[^external-rs].

## Related

- [Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)
- [Markdown Parser & AST Engine](/systems/markdown-parser-ast.md)
- [External Dialect Plugin Manifest Schema](/data/external-plugin-manifest.md)
- [Live Settings Surface](/systems/settings-surface.md)
