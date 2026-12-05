---
title: VMD — Ultra-Fast Native Markdown Viewer & Editor
author: VMD Showcase
tags: [rust, gpui, gpui-kit, markdown, mermaid]
version: 0.1.0
---

# VMD Showcase

Welcome to **VMD** — a blazingly fast, GPU-accelerated Markdown viewer and editor built with **Rust**, **GPUI**, and **GPUI Kit**, featuring pure-Rust native **Mermaid** diagram rendering.

> [!NOTE]
> VMD cold-opens single Markdown files directly into **View** mode with zero external runtimes, rendering text on frame 1 and compiling diagrams asynchronously on background threads.

> [!TIP]
> Press `Ctrl+E` to toggle between **View** and **Edit** modes, `Ctrl+\` for **Split** mode, and `Ctrl+B` to toggle the **Explorer** sidebar.

> [!IMPORTANT]
> Your previously opened files and parent folders are automatically cached in the Explorer, with one-click removal when you want to tidy up.

> [!WARNING]
> Diagrams with syntax errors gracefully fall back to showing both the diagnostic message and the raw source block.

> [!CAUTION]
> Remember to save edits with `Ctrl+S` (dirty tabs display an unsaved dot indicator).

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
    Blocks --> DiagramPool[Background Diagram Worker]
    DiagramPool --> Merman[Pure-Rust Merman Renderer]
    Merman --> Cache[(Content-Hash LRU Cache)]
    Cache --> ViewSurface
```

## Request Sequence (Mermaid Sequence Diagram)

```mermaid
sequenceDiagram
    participant User
    participant VMD as VMD Main Thread (GPUI)
    participant BG as Background Pool
    participant Merman as Merman Engine

    User->>VMD: Open README.md
    VMD->>VMD: Read & parse Markdown (< 2ms)
    VMD-->>User: Render first frame immediately
    VMD->>BG: Queue Mermaid blocks (by content hash)
    BG->>Merman: Layout + rasterize HiDPI PNG
    Merman-->>BG: RGBA bitmap
    BG-->>VMD: Notify entity + paint diagram
    VMD-->>User: Crisp GPU-rendered diagram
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
- [ ] Future dialect plugins (LaTeX math, Graphviz DOT, Obsidian wikilinks)

### Tables

| Feature | Engine | Cold-Start Cost | External Deps |
| :--- | :--- | :---: | :---: |
| Markdown AST | `pulldown-cmark` (SIMD) | `< 1 ms` | None |
| GPU Rendering | `gpui` + `gpui-kit` | Instant | None |
| Code Editor | Tree-sitter `Editor` | Lazy-created | None |
| Mermaid Diagrams | `merman` (Pure Rust) | Async background | None |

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
