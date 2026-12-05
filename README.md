# VMD — Ultra-Fast Native Markdown Viewer, Editor & Agent CLI

[![License: MIT](https://img.shields.io/badge/License-MIT-007acc.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20GPUI%20%2B%20GPUI%20Kit-orange.svg)](Cargo.toml)
[![Mermaid: Pure Rust](https://img.shields.io/badge/Mermaid-Pure%20Rust%20(merman)-3fb950.svg)](src/diagrams/mermaid.rs)

**VMD** is a blazingly fast, GPU-accelerated Markdown viewer, editor, and headless CLI built in **Rust**, **GPUI**, and **GPUI Kit** — engineered for **instant cold-opening** of Markdown files in a crisp VS Code-inspired reading experience with zero external runtimes.

![VMD Dark+ Cold-Open View](docs/screenshots/view-dark.png)

---

## Highlights

- **Sub-Second Cold-Open Fast Path**: Cold-opening a `.md` file (`vmd README.md` or double-clicking in Explorer) parses immediately with `pulldown-cmark` SIMD and renders directly in **View** mode on frame 1 — Explorer stays collapsed (zero directory scan), Tree-sitter `EditorState` is created lazily only when you switch to Edit/Split, and diagrams compile off the UI thread.
- **Pure-Rust Native Mermaid Diagrams**: Powered by `merman` with bundled fonts — zero Node.js, zero Chromium, zero external CLIs. Renders flowcharts, sequence diagrams, state diagrams, class/ER/gantt/pie charts at 2× HiDPI with 6 paired Dark/Light presets, content-hash caching, Source/Diagram toggle, and Copy.
- **CommonMark + GitHub Flavored Markdown**: YAML frontmatter cards, GitHub Alerts (`NOTE`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`), aligned tables, footnotes, strikethrough, Tree-sitter highlighted fenced code blocks with Copy, and **clickable GFM task checkboxes**.
- **VS Code-Inspired Workspace**:
  - Seamless themed `TitleBar` (Dark+ / Light+ matching the app chrome)
  - Left Activity Bar (Explorer, Document Outline/TOC, Open File, Open Folder, Theme, Settings)
  - Resizable Explorer with `.md` filter, lazy folder expansion, and persistent **Recent Folders** & **Recent Files** caches with one-click `×` removal
  - Multi-tab bar with **View | Split | Edit** switcher and synchronized Split scrolling
  - **Session Persistence**: Automatically resumes your open tabs, view modes, workspace folder, theme, and window geometry where you left off
  - **VS Code-Style Settings** (`Ctrl+,`): Searchable 21-setting panel across 6 categories, live-applying changes, modified indicators, per-setting reset, and `Open settings.json`
  - **Auto-Save & System Tray**: Debounced auto-save (on by default, toggleable in status bar) and `Esc` minimizes cleanly to the Windows System Tray
- **Agent & Automation CLI**: Headless JSON-first CLI (`inspect`, `outline`, `section`, `validate`, `render-diagram`, `tasks`, `query`, `history`, `settings`, `help --json`) designed for AI coding agents and CI pipelines.

---

## Screenshots

### Pure-Rust Mermaid Diagrams (2× HiDPI, Zero External Runtimes)
![VMD Pure-Rust Mermaid Diagrams](docs/screenshots/mermaid-diagrams.png)

### Split Mode with Explorer & Live Synchronized Preview
![VMD Split Mode and Explorer](docs/screenshots/split-explorer.png)

### Light+ Theme
![VMD Light+ Theme](docs/screenshots/view-light.png)

### VS Code-Style Settings (`Ctrl+,`)
![VMD Settings](docs/screenshots/settings-dark.png)

---

## Installation (Windows)

### Option 1: Windows Installer (Recommended)

Download **`VMD-Setup-<version>-x64.exe`** from the **GitHub Releases** page and run it:

- Installs per-user to `%LOCALAPPDATA%\Programs\VMD` (no administrator UAC required)
- Optional **`.md`, `.markdown`, `.mdown`, `.mkd`, `.mdx` file associations** (double-click to cold-open in VMD)
- Optional **"Open with VMD"** right-click Explorer context menu for files and folders
- Optional User **`PATH`** CLI launcher (`vmd` ready in PowerShell, `cmd.exe`, and agent shells)
- Clean uninstall via Windows **Apps & Features**

### Option 2: Build from Source

Requires **Rust 1.100+** (and optional [NSIS](https://nsis.sourceforge.io/) to build the Windows installer):

```powershell
# Run tests
cargo test --bin vmd

# Build optimized release binaries (vmd.exe + vmd-cli.exe)
cargo build --release --bins

# Package Windows installer (outputs dist/VMD-Setup-<version>-x64.exe and cleans target/)
.\installer\build-installer.ps1
```

---

## Usage

```powershell
# Resume previous session (or Welcome screen on first launch)
vmd

# Cold-open a single Markdown file directly in View mode
vmd examples\showcase.md

# Open in Split or Edit mode with explicit overrides
vmd examples\showcase.md --mode split --theme dark --sidebar open

# Open Settings directly
vmd --settings

# Open a folder with Explorer expanded
vmd .
```

---

## Agent & Automation CLI

Every CLI subcommand executes headlessly **before** initializing GPUI/GPU, supports `--json` for structured output, accepts `-` for stdin, and returns deterministic exit codes (`0` = ok, `1` = validation/error, `2` = usage error).

```powershell
# Machine-readable CLI schema for agent tool discovery
vmd help --json

# Full document metadata: frontmatter, stats, headings, diagrams, code blocks, links, tasks
vmd inspect README.md --json

# Fast heading outline with slugs and line numbers
vmd outline examples\showcase.md --max-depth 3 --json

# Surgically extract a single section by heading title or slug
vmd section examples\showcase.md "architecture-overview" --json

# Lint Markdown links, heading anchors & render-verify every Mermaid diagram in pure Rust
vmd validate . --strict --json

# Headlessly render Mermaid diagrams to crisp 2x PNG or SVG (from .md, .mmd, or stdin)
vmd render-diagram examples\showcase.md --all --out .\diagrams --format png --theme dark --json
vmd render-diagram examples\showcase.md --index 0 --format svg

# List or surgically toggle GFM checklist items
vmd tasks examples\showcase.md --json
vmd tasks examples\showcase.md --toggle 5 --json

# Extract structured frontmatter, code blocks, tables, links, or Mermaid sources
vmd query examples\showcase.md --code --lang rust --json
vmd query examples\showcase.md --tables --json
vmd query examples\showcase.md --diagrams --json

# Inspect or manage VMD history and settings
vmd history --json
vmd settings --json
```

---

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
| `Ctrl+,` | Open / close VS Code-style Settings (`settings.json`) |
| `Ctrl+Shift+T` | Toggle Dark+ / Light+ theme |
| `Esc` | Close Settings, or minimize VMD to Windows System Tray |

---

## Versioning & Releases

VMD follows [Semantic Versioning](https://semver.org/) (`vMAJOR.MINOR.PATCH`) and [Keep a Changelog](CHANGELOG.md).

To cut a new release:

```powershell
# Bump version in Cargo.toml, installer/vmd.nsi & CHANGELOG.md, run tests, build installer & tag
.\scripts\release.ps1 -Bump minor -Tag -Push
```

Pushing a `vX.Y.Z` tag automatically triggers [.github/workflows/release.yml](.github/workflows/release.yml), which builds the Windows installer, computes `SHA256SUMS.txt`, extracts release notes from [CHANGELOG.md](CHANGELOG.md), and publishes the GitHub Release.

---

## License

Released under the [MIT License](LICENSE).
