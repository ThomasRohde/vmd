---
title: VMD — Ultra-Fast Native Markdown & Multi-Dialect Sidecar
author: VMD Showcase
tags: [rust, gpui, gpui-kit, markdown, mermaid, latex, graphviz, obsidian]
version: 0.3.0
---

# VMD Showcase

Welcome to **VMD** — a blazingly fast, GPU-accelerated Markdown sidecar, viewer, and editor built with **Rust**, **GPUI**, and **GPUI Kit**, featuring **100% pure-Rust** native **Mermaid**, **LaTeX Math**, **Graphviz DOT**, and **Obsidian Flavored Markdown** support.

> [!NOTE]
> VMD cold-opens single Markdown files directly into **View** mode with zero external runtimes, rendering text on frame 1 and compiling diagrams and equations asynchronously on background threads.

> [!TIP]+ Keyboard Power Shortcuts (Foldable Obsidian Callout)
> Press `Ctrl+E` to toggle **View / Edit**, `Ctrl+\` for **Split**, `Ctrl+P` for **Quick Open**, `Ctrl+Shift+P` for the **Command Palette**, and `Ctrl+B` for the **Explorer** sidebar.

> [!IMPORTANT]
> Your previously opened files and parent folders are automatically cached in the Explorer, with one-click removal when you want to tidy up.

> [!ABSTRACT]- Dialect Architecture Details (Click to Expand)
> Every first-party dialect (**Mermaid**, **LaTeX Math**, **Graphviz DOT**, and **Obsidian Wikilinks/Callouts**) runs 100% natively in pure Rust. Opt-in external CLI dialect plugins (`<config_dir>/vmd/plugins/*.json`) are available in **Settings -> Dialects & Plugins**.

> [!WARNING]
> Diagrams and equations with syntax errors gracefully fall back to showing both the diagnostic message and the raw source block.

> [!CAUTION]
> Remember to save edits with `Ctrl+S` (dirty tabs display an unsaved dot indicator).

---

## Pure-Rust LaTeX Math (STIX Two Math)

VMD natively renders both inline math like $E = mc^2$, $\alpha_1 + \beta_2 = \gamma$, and complex inline fractions like $\frac{a + b}{c^2 + 1}$ right inside prose, as well as full display equations using Knuth's TeX box model and embedded **STIX Two Math** outlines:

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
$$

```math
\nabla \times \mathbf{E} = -\frac{\partial \mathbf{B}}{\partial t}, \qquad \sum_{k=1}^{n} k^2 = \frac{n(n+1)(2n+1)}{6}
```

---

## Pure-Rust Graphviz DOT Diagrams

Fenced `dot`, `graphviz`, `neato`, `circo`, `fdp`, `sfdp`, `twopi`, `osage`, and `patchwork` blocks compile natively in pure Rust (`graphviz-pure`) with automatic Dark+ / Light+ theming, Lightbox Zoom, Copy SVG, and PNG/SVG export:

```dot
digraph DialectPipeline {
    rankdir=LR;
    Markdown [label="Markdown Source"];
    Parser [label="pulldown-cmark\n+ Obsidian Pass"];
    Mermaid [label="Mermaid\n(merman)"];
    Graphviz [label="Graphviz DOT\n(graphviz-pure)"];
    LaTeX [label="LaTeX Math\n(latex-rust)"];
    GPU [label="GPUI 2x HiDPI\nViewer Surface"];

    Markdown -> Parser;
    Parser -> Mermaid -> GPU;
    Parser -> Graphviz -> GPU;
    Parser -> LaTeX -> GPU;
}
```

---

## Obsidian Flavored Markdown & Backlinks

Navigate across workspace notes seamlessly with Obsidian wikilinks like [[README|VMD Documentation]], section links like [[README#Connecting VMD as an MCP Server (vmd mcp)|MCP Setup]], clickable tags like #rust/gpui and #dialect-plugins, and live **Backlinks** in the Outline sidebar or via `vmd backlinks`.

---

## Architecture Overview (Mermaid Flowchart)

```mermaid
flowchart LR
    CLI[CLI / File Double-Click] --> FastOpen[Cold-Open Fast Path]
    FastOpen --> ViewSurface[GPU View Surface]
    FastOpen -. lazy .-> Explorer[Explorer Sidebar + History Cache]
    ViewSurface --> Parser[pulldown-cmark SIMD Parser]
    Parser --> Blocks[Document Block AST]
    Blocks --> TextBlocks[Headings / Prose / Tables / Code]
    Blocks --> DiagramPool[Background Dialect Workers]
    DiagramPool --> Backends[Mermaid + Graphviz + LaTeX]
    Backends --> Cache[(Content-Hash Cache)]
    Cache --> ViewSurface
```

## Request Sequence (Mermaid Sequence Diagram)

```mermaid
sequenceDiagram
    participant User
    participant VMD as VMD Main Thread (GPUI)
    participant BG as Background Pool
    participant Engine as Pure-Rust Dialect Engine

    User->>VMD: Open README.md
    VMD->>VMD: Read & parse Markdown (< 2ms)
    VMD-->>User: Render first frame immediately
    VMD->>BG: Queue Mermaid / Graphviz / LaTeX blocks
    BG->>Engine: Layout + rasterize HiDPI PNG
    Engine-->>BG: RGBA bitmap
    BG-->>VMD: Notify entity + paint texture
    VMD-->>User: Crisp GPU-rendered visual
```

## Mode State Machine (Mermaid State Diagram)

```mermaid
stateDiagram-v2
    [*] --> View: Cold Open
    View --> Edit: Ctrl+E
    Edit --> View: Ctrl+E
    View --> Split: Ctrl+\
    Edit --> Split: Ctrl+\
    Split --> View: Ctrl+1
    Split --> Edit: Ctrl+2
```

---

## GitHub Flavored Markdown Features

### Task Lists

- [x] Cold-open fast path directly in View mode
- [x] Full CommonMark + GFM (tables, footnotes, alerts, task lists, frontmatter)
- [x] Pure-Rust Mermaid diagram rendering (no Node.js, no Chromium)
- [x] VS Code-inspired Explorer with persistent recent files & folders
- [x] Instant View / Edit / Split switching with synced scroll
- [x] Dialect plugins (LaTeX math, Graphviz DOT, Obsidian wikilinks & backlinks, opt-in CLI plugins)

### Tables

| Feature | Engine | Cold-Start Cost | External Deps |
| :--- | :--- | :---: | :---: |
| Markdown AST | `pulldown-cmark` (SIMD) | `< 1 ms` | None |
| GPU Rendering | `gpui` + `gpui-kit` | Instant | None |
| Code Editor | Tree-sitter `Editor` | Lazy-created | None |
| Mermaid Diagrams | `merman` (Pure Rust) | Async background | None |
| Graphviz DOT | `graphviz-pure` (Pure Rust) | Async background | None |
| LaTeX Math | `latex-rust` + STIX Two Math | Async background | None |

### Code Blocks

```rust
use std::path::PathBuf;

/// Opens a Markdown document on the cold-open fast path.
pub fn open_markdown(path: PathBuf) -> std::io::Result<String> {
    let content = std::fs::read_to_string(&path)?;
    Ok(content)
}
```

### Inline Formatting & Footnotes

VMD supports **bold**, *italic*, ***bold italic***, ~~strikethrough~~, `inline_code()`, and [links](https://github.com/longbridge/gpui-kit), as well as GFM footnotes[^1].

> "Fast software feels respectful of the user's attention."
> — Native desktop engineering ethos

[^1]: Footnotes are collected cleanly and rendered in a dedicated section at the bottom of the document.
