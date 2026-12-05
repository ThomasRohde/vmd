# VMD — Ultra-Fast Native Markdown Viewer & Editor

A GPU-accelerated Markdown viewer and editor built in **Rust**, **GPUI**, and **GPUI Kit**, optimized for **instant cold-opening** of Markdown files directly in a crisp VS Code-inspired reading experience.

## Highlights

- **Sub-frame Cold-Open Fast Path**: Opening a single `.md` file (`vmd README.md`) parses immediately with `pulldown-cmark` (SIMD) and paints in **View** mode on frame 1 — with the Explorer collapsed (zero directory scanning), Tree-sitter `EditorState` lazily deferred until you switch to Edit/Split, and diagrams rendered off the UI thread.
- **VS Code-Inspired Interface**:
  - Far-left **Activity Bar** (Explorer, Document Outline, Open File, Open Folder, Theme toggle)
  - Collapsible, resizable **Explorer** sidebar with `.md` filter, lazy folder expansion, and persistent **Recent Folders** & **Recent Files** caches (with one-click `×` removal)
  - Multi-tab bar with dirty indicator, Reload, Save, and instant **View | Split | Edit** switcher
  - Synchronized scrolling in **Split** mode (resizable Editor + live Preview)
  - Authentic **Dark+** and **Light+** palettes synchronized with GPUI Kit themes
- **CommonMark + GFM + Pure-Rust Mermaid**:
  - YAML Frontmatter metadata card
  - GitHub Alerts (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`)
  - Interactive GFM Task List checkboxes (click to toggle `[ ]` / `[x]` right in View mode)
  - Tables with column alignment, Footnotes, Strikethrough, Inline Code, Links
  - Tree-sitter syntax-highlighted fenced code blocks with one-click Copy
  - **Pure-Rust Mermaid diagrams** via `merman` (zero Node.js, Chromium, or external CLIs), rendered at 2× HiDPI on background threads with content-hash caching, theme matching, Source/Diagram toggle, and Copy button
  - Extensible `DiagramBackend` trait for future dialects (Graphviz DOT, D2, PlantUML, LaTeX math, Svgbob)

## Usage

```bash
# Open a single Markdown file directly in View mode (cold-open fast path)
cargo run --release -- examples/showcase.md

# Open a folder with Explorer expanded on the left
cargo run --release -- .

# Launch Welcome screen with cached recent files & folders
cargo run --release
```

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+E` | Toggle View / Edit mode |
| `Ctrl+\` | Toggle Split mode (Editor + live Preview) |
| `Ctrl+1` / `2` / `3` | Switch directly to View / Split / Edit |
| `Ctrl+B` | Toggle Explorer sidebar (lazy-loads parent folder) |
| `Ctrl+O` | Open Markdown file(s) |
| `Ctrl+Shift+O` | Open folder in Explorer |
| `Ctrl+S` | Save (or Save As for untitled documents) |
| `Ctrl+N` | New Markdown tab |
| `Ctrl+W` | Close active tab |
| `Ctrl+Tab` | Switch to next tab |
| `Ctrl+Shift+T` | Toggle Dark+ / Light+ theme |
