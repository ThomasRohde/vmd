# VMD — Native Markdown & Mermaid Sidecar for Human and Agentic Engineering

[![Manual](https://img.shields.io/badge/Manual-GitHub%20Pages-339af0.svg)](https://thomasrohde.github.io/vmd/)
[![CI](https://github.com/ThomasRohde/vmd/actions/workflows/ci.yml/badge.svg)](https://github.com/ThomasRohde/vmd/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ThomasRohde/vmd?color=007acc&label=Download)](https://github.com/ThomasRohde/vmd/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-007acc.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20GPUI%20%2B%20GPUI%20Kit-orange.svg)](Cargo.toml)
[![Mermaid + MCP](https://img.shields.io/badge/Pure--Rust-Mermaid%20%2B%20OKF%20%2B%20MCP-3fb950.svg)](src/mcp.rs)

**VMD** is an ultra-fast, GPU-accelerated native Markdown viewer, editor, **OKF knowledge workbench**, **embedded MCP server**, and **bidirectional engineering sidecar** built in **Rust**, **GPUI**, and **GPUI Kit** — engineered for sub-second cold-opening of `.md` files and seamless live collaboration with AI coding agents (Antigravity, Claude Code, Cursor, Codex).

> **Read the full interactive manual:** [**thomasrohde.github.io/vmd**](https://thomasrohde.github.io/vmd/)

![VMD Dark+ Sidecar View](docs/screenshots/view-dark.png)

---

## Why VMD?

- **Sub-Second Cold-Open + `<2ms` Single-Instance Wakeup**: Cold-opening a `.md` file parses immediately with `pulldown-cmark` SIMD and renders on frame 1 in **View** mode (zero directory scan, lazy Tree-sitter `EditorState`, off-thread diagrams). Subsequent opens or `vmd present` calls wake the warm or tray-minimized instance over localhost IPC in **`<2ms`**.
- **Live "Follow Agent" Sidecar & Diff Gutter**: Automatically watches open files on disk, hot-reloads external agent writes instantaneously, highlights newly added (`+`) and modified (`~`) blocks in a **Live Diff Gutter**, and optionally **auto-scrolls** (`Follow`, `Ctrl+Shift+L`) as your AI agent drafts specs, plans, and architecture docs — while protecting unsaved human edits with a non-destructive conflict banner.
- **Pin Always-on-Top (`Ctrl+Shift+A`) & System Tray (`Esc`)**: Float VMD pinned beside your terminal or IDE, and tap `Esc` anytime to tuck it into the Windows System Tray.
- **Human -> Agent Review & Context Bridge**:
  - Click **`+ Review`** on any heading, code block, or Mermaid diagram to anchor out-of-band review feedback (`%APPDATA%\vmd\reviews.json` — zero repo clutter).
  - Click **`Copy Review Prompt`** (`Ctrl+Shift+R`) to paste a structured `file:line + § section + excerpt + instruction` prompt into any agent chat — or let your agent read & resolve reviews live via **`vmd mcp`** or **`vmd review --json`**.
  - Click **`@Section`** or **`@Copy`** (`Ctrl+Shift+C`) to copy surgical section references with exact line ranges and `~token` estimates.
- **Pure-Rust Multi-Dialect Engine (Zero External Runtimes)**:
  - **Mermaid** (`merman` with bundled fonts, 6 Dark/Light presets, 2×/3× HiDPI).
  - **LaTeX Math** (`latex-rust` with TeX box layout + embedded **STIX Two Math** for `$$...$$`, ```` ```math ````, and hybrid inline `$...$`).
  - **Graphviz DOT** (`graphviz-pure` across all 8 engines: `dot`, `neato`, `fdp`, `sfdp`, `twopi`, `circo`, `osage`, `patchwork`, auto-themed for Dark+/Light+).
  - **Obsidian Flavored Markdown & Native Vault PKM**: `[[wikilinks]]`, `[[Target|Alias]]`, `[[Target#Heading]]`, `![[embeds]]`, clickable `#tag` pills, extended & foldable `> [!callout]-/+`, Explorer file CRUD with **link-safe rename**, **Back/Forward navigation** (`Alt+Left`/`Alt+Right`), **Bookmarks** (`Ctrl+D`), **Hierarchical Vault Tag Explorer**, **Unlinked Mentions** (1-click `Link`), **Daily Notes** (`Ctrl+Shift+D`) & **Templates** (`Ctrl+Shift+I`), interactive **YAML Properties**, native **`[[`/`#` editor autocomplete**, **clipboard PNG image paste** (`Ctrl+V`), and an **Interactive GPU Vault Graph View** (`Ctrl+Shift+G`).
  - **Open Knowledge Format (OKF v0.1 + v0.2)**: Automatic bundle detection, root `index.md` auto-open, unified leading-`/` root-relative link resolution, OKF Concept Cards with trust tiers, freshness alerts, and clickable provenance `sources`, typed GPU Vault Graph (`Indexes Hidden` toggle + type filter chips), `](/` editor autocomplete, `vmd okf` CLI, and 2 OKF MCP tools.
  - **Opt-in External CLI Dialect Plugins**: Declarative JSON manifests in `%APPDATA%\vmd\plugins\*.json` for D2, PlantUML, Typst, etc.
  - Every visual block supports **Full-Window Zoom Lightbox**, **1-click Copy SVG**, **Export PNG/SVG**, **Source** toggle, and **`+ Review`** anchoring.
- **Embedded Model Context Protocol Server (`vmd mcp`)**: Built directly into the single binary — exposes 16 structural Markdown, pure-Rust multi-dialect validation, OKF progressive-disclosure querying, workspace search/graph/backlinks, link-safe note renaming (`vmd_rename_note`), task board, and live sidecar presentation tools over JSON-RPC 2.0 stdio.
- **VS Code & Windows 11 Power UX + Auto-Updates**:
  - **Command Palette (`Ctrl+Shift+P`)**, **Quick Open (`Ctrl+P` / `@heading`)**, **Floating Find (`Ctrl+F`)**, **Workspace Search (`Ctrl+Shift+F`)**, **Tasks & Review Queue**, **Tab & Explorer Right-Click Context Menus**, **Native Windows 11 `"Open in VMD"` Explorer Shell Extension**, **Inline Local GPU Images**, and **35 live Settings (`Ctrl+,`)**.
  - **VS Code-Style Auto-Updater**: Background checks against GitHub Releases, pure-Rust FIPS 180-4 **SHA-256 verification**, Settings gear badge, and 1-click **`↻ Restart to Update`** with full session restore.

---

## Screenshots

### Native OKF v0.2 Concept Card, Provenance & Quick-Jump Bar
![VMD OKF Concept Card](docs/screenshots/okf-concept-dark.png)

### Typed Interactive GPU Vault Graph View (`Ctrl+Shift+G`)
![VMD Typed GPU Vault Graph](docs/screenshots/okf-graph-dark.png)

### Pure-Rust Multi-Dialect Engine (LaTeX Math, Graphviz DOT & Obsidian Wikilinks)
![VMD Multi-Dialect Pure-Rust Engine](docs/screenshots/dialects-dark.png)

### Pure-Rust Mermaid Diagrams (2× HiDPI, Zoom Lightbox & SVG/PNG Export)
![VMD Pure-Rust Mermaid Diagrams](docs/screenshots/mermaid-diagrams.png)

### Split Mode with Explorer & Live Synchronized Preview
![VMD Split Mode and Explorer](docs/screenshots/split-explorer.png)

### Status Bar App Theme & Color Picker (11 Built-in Themes, `Ctrl+Alt+T`)
![VMD App Theme and Color Picker](docs/screenshots/theme-picker-dark.png)

### Pop-Up Keyboard Shortcuts Help (`Ctrl+/` or `?` in View Mode)
![VMD Keyboard Shortcuts Help](docs/screenshots/shortcuts-help-dark.png)

### Light+ Theme
![VMD Light+ Theme](docs/screenshots/view-light.png)

### VS Code-Style Settings, Auto-Updater & MCP Config (`Ctrl+,`)
![VMD Settings](docs/screenshots/settings-dark.png)

---

## Installation (Windows)

### Option 1: Windows Installer (Recommended)

Download **`VMD-Setup-1.6.0-x64.exe`** from [**GitHub Releases**](https://github.com/ThomasRohde/vmd/releases/latest) and run it:

- Per-user install to `%LOCALAPPDATA%\Programs\VMD` (zero UAC prompt, automatically closes running/tray instances on upgrade)
- Optional **`.md`, `.markdown`, `.mdown`, `.mkd`, `.mdx` file associations**
- Optional **"Open with VMD"** right-click Explorer context menu for files and folders
- Optional User **`PATH`** CLI & MCP launcher (`vmd` ready in PowerShell, `cmd.exe`, and agent configs)
- Built-in **SHA-256 verified Auto-Updates** for all future releases

### Option 2: Build from Source

Requires **Rust 1.100+** (and optional [NSIS](https://nsis.sourceforge.io/) to package the Windows installer):

```powershell
# Run unit & protocol tests
cargo test --bin vmd

# Build optimized release binaries (vmd.exe + vmd-cli.exe)
cargo build --release --bins

# Package Windows installer (outputs dist/VMD-Setup-<version>-x64.exe + SHA256SUMS.txt; pass -CleanTarget to wipe target/)
.\installer\build-installer.ps1
```

---

## Connecting VMD as an MCP Server (`vmd mcp`)

Print a ready-to-paste MCP configuration for **Antigravity**, **Claude Code / Claude Desktop**, **Cursor**, or **VS Code** (or click **Copy MCP Config** inside VMD Settings):

```powershell
vmd mcp-config
```

```json
{
  "mcpServers": {
    "vmd": {
      "command": "vmd",
      "args": ["mcp"]
    }
  }
}
```

### Exposed MCP Tools (16 Tools + 2 Live Resources)

| MCP Tool | Purpose |
| :--- | :--- |
| `vmd_active_context` | Inspect what the human currently has open in VMD (active file, section in viewport, tabs, pending human review comments) |
| `vmd_present` | Open or scroll to a specific file/section/line in the human's live VMD sidecar window (`focus: false` keeps terminal focus) |
| `vmd_context_pack` | Generate a token-budgeted workspace doc map (`AGENTS.md`, `CLAUDE.md`, `PLAN.md`, `SPEC.md`, `README.md`, outlines & open tasks) |
| `vmd_read_section` | Read a single heading section by title or slug (saves 80–95% of tokens vs full-file reads) |
| `vmd_write_section` | Surgical AST-safe section mutation (`replace`, `append`, `prepend`, `insert_after`, `delete`) |
| `vmd_manage_tasks` | List, `check`, `uncheck`, `toggle`, or `add` GFM `- [ ]` checklist tasks across a file or workspace |
| `vmd_frontmatter` | Read, `set`, or `delete` YAML frontmatter metadata cleanly |
| `vmd_search` | Heading-scoped Markdown search returning hits with `H1 › H2 › H3` section breadcrumbs |
| `vmd_graph` | Workspace Markdown, Obsidian wikilink & OKF link graph, broken doc links, orphans, and ready-to-render Mermaid diagram |
| `vmd_backlinks` | Discover all workspace Markdown files linking to a target note via Obsidian `[[wikilinks]]`, `![[embeds]]`, OKF `/dir/file.md`, or relative links |
| `vmd_rename_note` | Rename or move a note and rewrite incoming wikilinks, OKF root-relative links, and relative links across the vault |
| `vmd_validate` | Lint relative/OKF links, heading anchors, OKF frontmatter, and compile-verify Mermaid, Graphviz DOT, and LaTeX Math in pure Rust |
| `vmd_inspect` | Full document AST summary (frontmatter, word/line/token counts, headings, diagrams, math, wikilinks, code blocks, tasks) |
| `vmd_resolve_review` | Mark human review comments resolved and live-refresh the VMD sidecar UI |
| `vmd_okf_bundle_overview` | Inspect an OKF v0.1/v0.2 bundle (spec profile, type distribution, index coverage, broken/stale counts, last log date, and lint issues) |
| `vmd_okf_query_concepts` | Progressive-disclosure OKF concept query filtered by `type`, `tag`, `status`, `stale_only`, `unindexed_only`, or text query |

---

## Agent & Sidecar CLI Reference

Every headless subcommand runs **before** initializing GPUI/GPU, supports `--json` and `-` stdin, and returns deterministic exit codes (`0` = ok, `1` = validation/runtime error, `2` = usage error).

```powershell
# Drive or query the live VMD sidecar window (<2ms localhost IPC)
vmd present docs\architecture.md --section "token-refresh" --follow --pin --no-focus
vmd status --json

# Read, export as agent prompt, or resolve human review annotations
vmd review --prompt
vmd review --resolve 1 --json

# Token-budgeted workspace doc map, heading-scoped search, knowledge graph & backlinks
vmd context . --budget 4000 --json
vmd search . "mermaid" --json
vmd graph . --mermaid
vmd backlinks README.md --root . --json

# Surgical AST-safe section, frontmatter & repo-wide task mutations
vmd section PLAN.md "Phase 2" --append "- [ ] Add integration benchmarks" --json
vmd frontmatter SPEC.md --set status=approved --set owner=thomas --json
vmd tasks . --todo-only --json
vmd tasks PLAN.md --check 0 --json

# Structural inspection, pure-Rust Mermaid validation & headless PNG/SVG rendering
vmd inspect README.md --json
vmd validate . --strict --json
vmd render-diagram examples\showcase.md --all --out .\diagrams --format png --scale 2.0 --json

# Self-update from GitHub Releases with SHA-256 verification
vmd update --check --json
vmd help --json
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+P` | Quick Open Markdown files (or type `@` for headings, `>` for commands) |
| `Ctrl+Shift+P` / `F1` | Open Command Palette |
| `Ctrl+G` | Go to Heading in active document (`@`) |
| `Ctrl+F` / `F3` / `Shift+F3` | Find in rendered View / Split document |
| `Ctrl+Shift+F` | Search across workspace Markdown files with heading breadcrumbs |
| `Ctrl+Shift+L` | Toggle **Follow Agent** live auto-scroll |
| `Ctrl+Shift+A` | Toggle **Pin Window Always-on-Top** |
| `Alt+Down` / `Alt+Up` | Jump to Next / Previous external live-reloaded block |
| `Ctrl+Shift+C` | Copy active document as `@file` context for AI agent |
| `Ctrl+Shift+R` | Copy queued human review comments as structured agent prompt |
| `Ctrl+Shift+E` / `Ctrl+Alt+P` / `Ctrl+Alt+C` | Export Standalone HTML / Export Print-Ready PDF / Copy Rich HTML (`CF_HTML`) |
| `Ctrl+E` / `Ctrl+\` | Toggle View / Edit mode, or Split mode |
| `Ctrl+1` / `2` / `3` | Switch directly to View / Split / Edit |
| `F11` / `Ctrl+Alt+Z` | Toggle Distraction-Free Full-Screen (Zen) Mode (View, Split & Edit) |
| `Shift+F5` | Present active document as a full-screen GPU Slide Deck (`←`/`→`/`Space`, `G` jumper, `Esc` exit) |
| `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` | Smooth scroll document in View, Split preview, and Full-Screen (Zen) Mode (`Space` / `Shift+Space` also pages) |
| `Ctrl+Alt+O` / Double-Click Block | Toggle Floating Table of Contents rail / Edit rendered block at exact source line |
| `Ctrl+B` | Toggle Primary Sidebar |
| `Ctrl+O` / `Ctrl+Shift+O` | Open Markdown file(s) / Open folder |
| `Ctrl+S` / `Ctrl+N` / `Ctrl+W` | Save / New tab / Close tab |
| `Ctrl+,` | Open VS Code-style Settings & Auto-Updater (`settings.json`) |
| `Ctrl+Shift+T` | Toggle Dark+ / Light+ theme |
| `Ctrl+.` | Quick-fix spelling & grammar suggestions in Editor |
| `Ctrl+Alt+S` / `Ctrl+Alt+G` | Toggle squiggly underlines / Open Spelling & Grammar Suggestions |
| `Esc` | Close Lightbox / Palette / Review / Find / Settings, or minimize to System Tray |

---

## Versioning & Releases

VMD follows [Semantic Versioning](https://semver.org/) (`vMAJOR.MINOR.PATCH`) and [Keep a Changelog](CHANGELOG.md). Pushing a `vX.Y.Z` tag triggers [.github/workflows/release.yml](.github/workflows/release.yml), which builds the NSIS installer, generates `SHA256SUMS.txt`, extracts release notes from [CHANGELOG.md](CHANGELOG.md), and publishes the GitHub Release consumed by VMD's auto-updater.

---

## License

Released under the [MIT License](LICENSE).
