# Changelog

All notable changes to **VMD** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Versioning Regime

VMD follows **Semantic Versioning (`MAJOR.MINOR.PATCH`)** with Git tags prefixed with `v` (e.g. `v0.2.0`):

- **MAJOR (`X.0.0`)**: Breaking CLI/MCP JSON schema changes, config/settings format migrations, or major architectural milestones.
- **MINOR (`0.Y.0`)**: New user-facing features, Markdown dialects, diagram engines, MCP tools, CLI subcommands, or settings options (backward compatible).
- **PATCH (`0.2.Z`)**: Bug fixes, rendering polish, performance improvements, and installer tweaks.
- **Pre-releases (`X.Y.Z-rc.N` / `X.Y.Z-beta.N`)**: Marked automatically as GitHub Pre-releases by the release workflow.

`Cargo.toml` is the single source of truth for the version. Pushing a matching `vX.Y.Z` tag triggers `.github/workflows/release.yml`, which builds `vmd.exe`, `vmd-cli.exe`, `VMD-Setup-X.Y.Z-x64.exe`, and `SHA256SUMS.txt` and publishes the GitHub Release automatically (consumed directly by VMD's built-in SHA-256 Auto-Updater).

---

## [Unreleased]

---

## [0.3.0] - 2026-12-05

Dialect Plugin Architecture release adding **100% pure-Rust LaTeX Math**, **Graphviz DOT** (all 8 layout engines), **Obsidian Flavored Markdown** (`[[wikilinks]]`, `![[embeds]]`, `#tags`, extended & foldable callouts, and **Backlinks**), plus **opt-in declarative external CLI dialect plugins** — all with zero external runtimes required for first-party dialects.

### Added in 0.3.0

- **Unified Dialect Plugin Architecture (`src/dialects/`)**:
  - Shared pure-Rust SVG -> HiDPI PNG rasterizer (`usvg` + `resvg` + `tiny-skia` + bundled fonts) and unified `DiagramCacheKey` supporting Mermaid, Graphviz DOT, LaTeX Math, and external CLI plugins with 1-click **Zoom Lightbox**, **Copy SVG**, **Export PNG/SVG**, **Source** toggle, and **`+ Review`** anchoring.
- **Pure-Rust LaTeX Math (`src/dialects/latex.rs`)**:
  - Powered by `latex-rust` (Knuth TeX box model + embedded **STIX Two Math** font) — zero KaTeX/MathJax/Node.js required.
  - Supports display equations (`$$...$$`, ```` ```math ````, ```` ```latex ````, ```` ```tex ````) and hybrid inline math (`$...$` renders simple expressions as sleek inline Unicode typography and complex expressions like `$\frac{a}{b}$` as crisp STIX Two Math chips).
- **Pure-Rust Graphviz DOT (`src/dialects/graphviz.rs`)**:
  - Powered by `graphviz-pure` across all 8 layout engines (`dot`, `graphviz`, `neato`, `fdp`, `sfdp`, `twopi`, `circo`, `osage`, `patchwork`).
  - Automatically injects VS Code Dark+ / Light+ default graph/node/edge attributes while honoring user-specified DOT styling.
- **Obsidian Flavored Markdown & Backlinks (`src/dialects/obsidian.rs`)**:
  - Parses `[[Note]]`, `[[Note|Alias]]`, `[[Note#Heading]]`, `![[Image.png|width]]` image embeds, `![[Note]]` / `![[Note#Section]]` cycle-safe transclusion preview cards, and clickable `#tag` pills (launches Workspace Search for `#tag`).
  - Workspace **Vault Index** resolver (`VaultIndex`) with non-intrusive confirmation banner (`Create & Open` / `Dismiss`) when clicking an unresolved `[[New Note]]` wikilink.
  - Extended Obsidian callout types (`[!abstract]`, `[!info]`, `[!todo]`, `[!success]`, `[!question]`, `[!failure]`, `[!danger]`, `[!bug]`, `[!example]`, `[!quote]`), custom titles, and interactive `-`/`+` foldable callouts.
  - Live **Backlinks** section in the Outline sidebar showing incoming `[[wikilinks]]`, `![[embeds]]`, and relative Markdown links across the workspace.
- **Opt-in Declarative External CLI Dialect Plugins (`src/dialects/external.rs`)**:
  - Disabled by default (`dialects.externalPlugins: false`); when opted in, loads JSON manifests from `<config_dir>/vmd/plugins/*.json` to invoke local CLI renderers (e.g., D2, PlantUML, Typst) directly with `VMD_THEME=dark|light` and configurable timeouts (zero shell interpolation).
- **Dialects & Plugins Settings UI (`src/ui/settings.rs`)**:
  - New **Dialects & Plugins** category in Settings (`Ctrl+,`) with 5 live-reparsing toggles (`dialects.latexMath`, `dialects.graphvizDot`, `dialects.obsidianWikilinks`, `dialects.obsidianCallouts`, `dialects.externalPlugins`).
- **Multi-Dialect CLI & MCP Expansion**:
  - New **`vmd backlinks <file> [--root <dir>] [--json]`** CLI subcommand and **`vmd_backlinks`** MCP tool (13 MCP tools total).
  - **`vmd validate`** now compile-verifies Mermaid, Graphviz DOT, and LaTeX Math (display + inline) in pure Rust.
  - **`vmd render-diagram`** now supports `--dialect mermaid|dot|neato|circo|fdp|twopi|latex` and auto-detects `.dot`/`.gv`/`.tex`/`.mmd` and multi-dialect Markdown blocks.
  - **`vmd graph`** now includes Obsidian `[[wikilink]]` edges alongside standard Markdown links; **`vmd inspect`** reports `math_count`, `wikilink_count`, and `tag_count`.
- **UI & Theme Polish**:
  - Light+ Activity Bar now follows the active light theme (`#ececec` surface, dark icons, `#007acc` active indicator) instead of staying dark charcoal.
  - Removed the `Cold: ...ms` startup timing readout from the status bar for a cleaner, distraction-free workspace.

---

## [0.2.0] - 2026-12-05

Major upgrade transforming **VMD** into a bidirectional **Human & Agentic Software Engineering Sidecar** with an embedded Model Context Protocol (`vmd mcp`) server, `<2ms` single-instance IPC remote control, live Follow Agent disk hot-reload & diff gutter, inline human review annotations, VS Code Command Palette, and SHA-256 verified auto-updates.

### Added in 0.2.0

- **Live Bidirectional Sidecar Engine**:
  - **Single-Instance `<2ms` Localhost IPC (`src/ipc.rs`)**: Opening files or invoking `vmd present` wakes and navigates the warm GPU-resident (or tray-minimized) VMD window in `<2ms` (`--new-window` spawns a separate instance).
  - **Live Disk Watcher & Shift-Resilient Diff Gutter**: Automatically hot-reloads clean tabs when AI agents or Git modify Markdown on disk, highlights added (`+` emerald) and modified (`~` amber) blocks in the left gutter, and protects dirty tabs with a non-destructive conflict banner (`Load Disk Version` / `Overwrite with Mine` / `Dismiss`).
  - **Follow Agent Mode (`Ctrl+Shift+L`)**: Auto-scrolls the viewer to the latest block an external AI agent just wrote or updated on disk, plus `Alt+Down` / `Alt+Up` to cycle live changes.
  - **Pin Always-on-Top (`Ctrl+Shift+A`)**: Native Win32 `HWND_TOPMOST` pinning in the title bar so VMD floats smoothly alongside any IDE or terminal.
  - **Remote Sidecar CLI (`vmd present`, `vmd status`)**: Agents can display specific documents/sections in the user's live VMD sidecar without stealing terminal focus (`--no-focus`) and inspect what section/tabs the human is currently viewing (`vmd status --json`).
- **Embedded Model Context Protocol Server (`vmd mcp`)**:
  - Zero-dependency JSON-RPC 2.0 stdio MCP server built directly into `vmd` (auto-detecting both newline-delimited and `Content-Length` framed transports) + `vmd mcp-config` helper.
  - Exposes 12 agent tools (`vmd_active_context`, `vmd_present`, `vmd_context_pack`, `vmd_inspect`, `vmd_read_section`, `vmd_write_section`, `vmd_manage_tasks`, `vmd_frontmatter`, `vmd_search`, `vmd_graph`, `vmd_validate`, `vmd_resolve_review`) and live resources (`vmd://active`, `vmd://reviews`).
- **Human -> Agent Review & Context Bridge**:
  - **Inline Review Annotations (`+ Review`)**: Anchor human review notes to any section heading, code block, or Mermaid diagram (stored out-of-band in `%APPDATA%\vmd\reviews.json` so repo `.md` files stay clean).
  - **1-Click Copy Review Prompt (`Ctrl+Shift+R`)** & **`vmd review` CLI**: Export anchored feedback with exact file paths, line ranges, section breadcrumbs, and block excerpts as a structured agent prompt—or let agents query and resolve reviews live via CLI/MCP.
  - **`@Section` & `@Copy` Context Pills (`Ctrl+Shift+C`)**: Copy any section or full document with `@file#L-L` range and `~token` count in one click.
- **Surgical AST Mutations & Workspace Knowledge CLI**:
  - **Surgical Section Writes**: `vmd section <file> <heading> --replace|--append|--prepend|--insert-after <text|-> | --delete`.
  - **YAML Frontmatter CLI**: `vmd frontmatter <file> [--get K] [--set K=V...] [--delete K...] [--json]`.
  - **Repo-Wide Tasks Board**: `vmd tasks [<file|dir>] [--check N|--uncheck N|--toggle N] [--add <text> [--under <heading>]] [--todo-only] [--json]`.
  - **Heading-Scoped Workspace Search (`vmd search`)**: Full-text Markdown search returning matches with `H1 › H2 › H3` section breadcrumbs.
  - **Markdown Knowledge & Link Graph (`vmd graph --mermaid`)**: Analyzes cross-doc links, token weights, broken doc links, and orphans, emitting a ready-to-render Mermaid architecture diagram.
  - **Token-Budgeted Agent Context Pack (`vmd context --budget 4000`)**: Prioritizes `AGENTS.md`, `CLAUDE.md`, `PLAN.md`, `SPEC.md`, `TASKS.md`, `README.md`, and `docs/` within a token budget.
- **VS Code Power Navigation & Richer Viewer**:
  - **Command Palette (`Ctrl+Shift+P`) & Quick Open (`Ctrl+P` / `@heading` / `Ctrl+G`)** + clickable TitleBar Command Center.
  - **Floating Find-in-View Bar (`Ctrl+F`, `Enter` / `Shift+Enter`)** with live block match counter and highlights.
  - **Document Breadcrumb & Agent Bar** showing `folder › file.md › § Current Section`, live diff counter, review counter, task progress, and `~token` budget.
  - **4-Panel Activity Bar**: Explorer, Outline (with `@` section copy), Workspace Search (`Ctrl+Shift+F`), and Tasks & Review Queue.
  - **Clickable Markdown Links (`InteractiveText`)** with hover URL tooltips (`#anchor` smooth scroll, relative `.md` tab navigation with `#anchor`/`#L123` jump, external URI launch).
  - **Inline Local GPU Images & Full-Window Zoom Lightbox** for both images and Mermaid diagrams, plus 1-click **Copy SVG** and **Export PNG/SVG**.
- **VS Code-Style Auto-Update (`src/updater.rs` & `vmd update`)**:
  - Background GitHub Releases checker (`update.mode`: `Auto Download` / `Notify Only` / `Disabled` + optional pre-releases) using native Windows Schannel HTTPS (`curl.exe`) and pure-Rust FIPS 180-4 SHA-256 verification against `SHA256SUMS.txt`.
  - Activity Bar Settings gear notification badge, Status Bar **`↻ Restart to Update`** pill, Settings update status card, and seamless session-preserving silent `/S` upgrade & relaunch.

---

## [0.1.0] - 2026-12-05

Initial public release of **VMD** — an ultra-fast native Markdown viewer, editor, and agent-friendly CLI built with Rust, GPUI, GPUI Kit, and pure-Rust Mermaid (`merman`).

### Added in 0.1.0

- **Cold-Open Fast Path**:
  - Cold-opening a single `.md` file renders immediately in **View** mode with `pulldown-cmark` SIMD parsing, collapsed Explorer (zero startup directory scanning), lazily created Tree-sitter `EditorState`, and off-thread diagram rendering.
  - Session persistence (`%APPDATA%\vmd\session.json`) restores open tabs, view modes, active Explorer folder, sidebar state, theme, and window geometry when relaunching VMD without file arguments.
- **CommonMark + GFM + Pure-Rust Mermaid**:
  - YAML frontmatter metadata card, GitHub Alerts (`NOTE`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`), aligned GFM tables, footnotes, strikethrough, links, and clickable task list checkboxes.
  - Tree-sitter syntax-highlighted fenced code blocks with one-click Copy.
  - Pure-Rust Mermaid rendering powered by `merman` (zero Node.js, Chromium, or external CLIs) at configurable HiDPI scale (`1.0x`–`3.0x`), 6 native theme presets (`Studio`, `Tokyo`, `Prism`, `Gruvbox`, `Paper`, `High Contrast`), content-hash caching, Source/Diagram toggle, and error diagnostics.
  - Extensible `DiagramBackend` trait ready for additional diagram dialects.
- **VS Code-Inspired Interface**:
  - Custom integrated Dark+ and Light+ `TitleBar` matching the active theme with native Windows controls.
  - Far-left Activity Bar (Explorer, Document Outline/TOC, Open File, Open Folder, Theme toggle, Settings).
  - Resizable Explorer with `.md` filter, lazy folder expansion, and persistent **Recent Folders** & **Recent Files** caches with one-click `×` removal.
  - Multi-tab bar with **View | Split | Edit** switcher, synchronized Split scrolling, dirty indicator, Reload, and Save.
  - Comprehensive **VS Code-style Settings UI** (`Ctrl+,` or gear icon) with live search, 6 categories, 21 live-applying settings persisted to `%APPDATA%\vmd\settings.json`, modified indicators, per-setting/global reset, and `Open settings.json`.
  - Debounced **Auto-Save** (enabled by default, configurable delay, status bar toggle, guaranteed flush on close/tray).
  - **`Esc` Minimizes to Windows System Tray** (`src/tray.rs`) with native tray icon, left-click restore, and right-click Show/Quit menu.
  - Tooltips with keyboard shortcut hints across all interactive controls.
- **Agent & Automation CLI (`vmd` / `vmd-cli`)**:
  - Headless subcommands supporting `--json` and `-` stdin: `inspect`, `outline`, `section`, `validate`, `render-diagram`, `tasks`, `query`, `history`, `settings`, `help --json`, `version --json`.
  - GUI launch flags: `--mode`, `--theme`, `--sidebar`, `--no-restore`, `--settings`.
- **Windows Per-User Installer (`VMD-Setup-0.1.0-x64.exe`)**:
  - NSIS Modern UI 2 per-user installer (`%LOCALAPPDATA%\Programs\VMD`, zero UAC).
  - Gracefully closes running or tray-minimized `vmd.exe` instances before upgrade/uninstall.
  - Optional `.md`/`.markdown`/`.mdown`/`.mkd`/`.mdx` file associations, Windows Explorer right-click menu ("Open with VMD"), User `PATH` CLI launcher (`bin\vmd.exe`), Start Menu & Desktop shortcuts, and Apps & Features uninstaller.
  - Automated GitHub Actions CI & tag-triggered Release pipeline.

[Unreleased]: https://github.com/ThomasRohde/vmd/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/ThomasRohde/vmd/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/ThomasRohde/vmd/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/ThomasRohde/vmd/releases/tag/v0.1.0
