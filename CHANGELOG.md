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

## [1.12.0] - 2026-12-13

### Added

- **Table Cell Merge & Un-merge / Split (`src/ui/table_editor.rs`, `src/editor_tools.rs`, `src/markdown/ast.rs`, `src/markdown/parser.rs`, `src/ui/viewer.rs`, `src/export.rs`, `src/app.rs`)**:
  - **Multi-Cell Selection & Merge/Split Controls**: In the visual inline table editor, drag across cells or `Shift+Click` to select a rectangular region and click **Merge Cells** (`colspan`, `rowspan`, or both — joining non-empty text cleanly) or **Un-merge / Split** to restore individual cells, with span-aware `Tab` / `Enter` navigation and row/column mutations.
  - **Lossless GFM ↔ Portable HTML `<table>` Round-Trip**: Committing a table with merged cells automatically serializes clean, indented portable HTML `<table>` (`<thead>`/`<tbody>`, `colspan`, `rowspan`, `align`) with full `Ctrl+Z` / `Ctrl+Y` undo; un-merging all cells converts cleanly back to aligned GFM pipe Markdown.
  - **Native GPUI CSS Grid Rendering & Export**: Standalone HTML `<table>` blocks parse directly into VMD's native `Table` AST (`CellSpan`), render seamlessly with GPUI CSS Grid in View/Split modes and the visual editor, and preserve `colspan` / `rowspan` in Standalone HTML and Rich Clipboard exports.
  - Updated GitHub Pages documentation (`site/src/pages/editor-and-pkm.astro`).

---

## [1.11.2] - 2026-12-13

### Fixed

- **Embedded Inline SVG Table Icons (`src/ui/table_editor.rs`, `src/ui/tabs.rs`, `src/ui/viewer.rs`)**:
  - Replaced unbundled `Icon::empty().path("icons/...")` lookups (which rendered blank when outside `gpui_kit::assets::Assets`'s default icon subset) with embedded 24×24 Lucide SVG bytes (`Icon::default().data(...)`) across Duplicate Row, Align Left/Center/Right, Sort Asc/Desc, Auto-Format, Table Badge, Discard `×`, Tab Bar Insert Table (`grid-2x2-plus`), and View-mode `Edit` (`pencil`).
  - Added unit test `ui::table_editor::tests::all_table_icons_are_valid_inline_current_color_svgs` validating all 21 embedded SVGs.

---

## [1.11.1] - 2026-12-13

### Improved

- **Icon-First Segmented Table Toolbars (`src/ui/table_editor.rs`, `src/ui/tabs.rs`, `src/ui/viewer.rs`)**:
  - Replaced text-heavy table controls with crisp 24×24 Lucide-matched custom SVG and bundled Lucide icons grouped into compact single-row bordered pills (Rows, Columns, Alignment, Sort & Auto-Format) that fit cleanly without multi-line wrapping in Split mode.
  - Added Duplicate Row and Sort Asc/Desc controls to the Visual Inline Table Editor, pinned compact `×` Discard and `✓ Done` buttons on the right, normalized active cell heights (`xsmall` input), and upgraded Tab Bar (`grid-2x2-plus`) and View-mode table card (`table-2` + `pencil` Edit) controls with icons.

### Fixed

- **Undo/Redo History for Table Operations (`src/state/document.rs`, `src/app.rs`)**:
  - Fixed `Ctrl+Z` / `Ctrl+Y` after inserting a table via the 10×8 Table Picker (now uses `EditorState::insert()` for an atomic undo entry without jumping scroll) and across Contextual Table Controls, Visual Table Editor `Done`, Auto-Format (`Alt+Shift+F`), `Tab` row append, and checkbox toggle via `sync_editor_value_undoable()` (`EditorState::replace_all()`).
  - Fixed column alignment active-state highlight so default unaligned columns (`---`) do not falsely highlight Left alignment.

---

## [1.11.0] - 2026-12-13

### Added

- **Interactive Markdown Table Studio (`src/ui/table_editor.rs`, `src/editor_tools.rs`, `src/app.rs`, `src/ui/viewer.rs`, `src/ui/tabs.rs`)**:
  - **10×8 Hover-Grid Table Picker (`Alt+Shift+T` / Tab Bar `+ Table` / Command Palette)**: Sweep across a live accent-highlighted 10×8 grid (with `cols × rows` dimension badge and `2×3`, `3×4`, `4×5`, `6×4` presets) to insert a cleanly aligned GFM table and focus header cell `(0, 0)`.
  - **Contextual Table Controls Bar (Edit, Split & Dual-Pane Modes)**: Automatically slides open above the focused editor whenever the cursor enters any GFM table with a live coordinate badge (`Table · R2 C3 (4×3)`) and 1-click controls for inserting/duplicating/moving/deleting rows and columns, setting column alignment (`Left`, `Center`, `Right`), sorting numerically/lexicographically in-place (`Sort▲`/`Sort▼`), and auto-aligning (`Alt+Shift+F`) — preserving UTF-8 BOM, CRLF/LF, indentation, and inline Markdown.
  - **Visual Inline Spreadsheet-Style Table Editor (View Mode)**: Click **`Edit`** on any rendered table card to edit cells directly in-place with `Tab` / `Shift+Tab` (auto-appending rows at bottom-right), `Enter` / `Shift+Enter`, `Esc` (save & close), subtle `+` column and `+ Add Row` edge handles, a full structural mini-toolbar, and **`Done`** / **`Cancel`** committing cleanly aligned GFM back to the source range.
  - Updated GitHub Pages manual (`site/src/pages/editor-and-pkm.astro`, `site/src/pages/shortcuts-and-settings.astro`).

---

## [1.10.0] - 2026-12-13

### Added

- **Multi-File Workspace Find & Replace (`Ctrl+Shift+H`, `src/workspace.rs`, `src/ui/sidebar.rs`, `src/app.rs`)**:
  - `.gitignore`-aware multi-file Find & Replace panel integrated into the Search sidebar with Match Case (`Aa`), Whole Word (`ab`), grouped per-file cards, per-match `-` / `+` line diff previews, match exclusion (`×`), and selective single-match, per-file, or **Replace All** apply preserving UTF-8 BOM and CRLF/LF while reloading open tabs automatically.
- **Native Window Drag-and-Drop (`src/app.rs`, `src/clipboard_img.rs`, `src/state/settings.rs`, `src/ui/settings.rs`)**:
  - Drag folders onto VMD to open workspaces, drag `.md` / text files to open tabs, or drag images (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`, `.bmp`) to copy them into the configurable `editor.assetsFolder` (`assets`, `images`, or `attachments`) with deduplication and insert portable Markdown or Obsidian `![[...]]` embeds.
- **Smart Clipboard Paste (`Ctrl+V` / `Ctrl+Shift+Alt+V`, `src/clipboard_img.rs`, `src/app.rs`)**:
  - Zero-extra-crate Win32 `CF_HTML` reader and pure-Rust HTML-to-GFM converter turning rich clipboard HTML tables, hyperlinks, headings, lists, entities, and inline formatting into clean aligned GFM Markdown (toggleable via `editor.smartPasteHtml`) while passing plain text/code verbatim, plus updated GitHub Pages documentation completing all 8 roadmap milestones in `PLAN.md`.

---

## [1.9.0] - 2026-12-13

### Added

- **Live Embedded OKF / Vault Query Tables (`vmd-query` / `okf-query`, `src/query.rs`, `src/ui/viewer.rs`, `src/editor_tools.rs`)**:
  - Pure-Rust Dataview-Lite query engine evaluating fenced ```` ```vmd-query ```` and ```` ```okf-query ```` blocks against an off-thread indexed workspace snapshot with zero frame-time disk I/O.
  - Supports declarative filtering by `type`, `status`, `trust`, hierarchical `tag`, `stale`, `unindexed`, `folder`, `search`, custom YAML `where: key=value` clauses, custom `columns`, numeric-aware `sort` (`asc`/`desc`), `limit`, and `title`.
  - Renders clickable live tables directly inside Markdown documents (e.g., `index.md` dashboards) with color-coded status/trust/freshness cells, filter badges, **`Copy MD`** static export, **`Refresh`**, **`Health`** shortcut, and a new **`/query`** editor slash command.
- **Dedicated Vault & OKF Health Dashboard (`Ctrl+Alt+H`, `src/ui/health.rs`, `src/query.rs`, `src/app.rs`, `src/ui/sidebar.rs`)**:
  - Surfaces a 0–100% workspace Health Score alongside filterable lists of **Stale Notes**, **Broken Links**, **Orphan Pages**, and **Unindexed OKF Concepts** accessible via `Ctrl+Alt+H`, Command Palette, or the Explorer OKF bar **`Health`** badge.
  - Provides safe 1-click repair actions (**Touch +90d**, **Create Note**, **Add to index.md**, **Add All to index.md**, **Link in index**) preserving UTF-8 BOM and CRLF/LF, reloading matching open tabs automatically, and updating GitHub Pages documentation.

---

## [1.8.0] - 2026-12-07

### Added

- **Floating `/` Slash Command Menu (`src/editor_tools.rs`)**:
  - Integrated into VMD's native caret-anchored LSP completion menu with live fuzzy keyword filtering across 13 structured commands: `/mermaid`, `/mermaid-seq`, `/graphviz`, `/math`, `/callout`, `/callout-tip`, `/callout-warning`, `/table`, dynamic `/toc` (built automatically from the current document's headings), `/okf-frontmatter` (with today's ISO date), `/code`, `/tasks`, and `/slide`.
- **Smart GFM Markdown Table Tools (`Alt+Shift+F`, `Tab` / `Shift+Tab`, `src/editor_tools.rs`, `src/app.rs`, `src/ui/viewer.rs`)**:
  - Auto-format and align GFM tables via `Alt+Shift+F` or Command Palette (`Edit: Format / Align Markdown Table`), preserving column alignments (`:---`, `:---:`, `---:`), escaped pipes, inline code spans, UTF-8 BOM, and CRLF/LF line endings.
  - `Tab` / `Shift+Tab` cell navigation inside GFM table lines without hijacking completion menus or normal indentation outside tables; pressing `Tab` on the final cell automatically appends a fresh aligned row.
  - `Edit: Insert Markdown Table (3×3)` Command Palette helper.
  - View mode interactive tables with clickable column header sorting (numeric-aware Asc / Desc / Original) and one-click **Copy Table as CSV / TSV / Markdown** preserving current sort order, plus updated GitHub Pages documentation.

---

## [1.7.0] - 2026-12-07

### Added

- **Side-by-Side Document Comparison / Dual-File Split Tabs (`Alt+Click` tab / `Ctrl+\`, `src/app.rs`, `src/ui/viewer.rs`, `src/ui/tabs.rs`, `src/state/session.rs`)**:
  - Resizable dual-pane layout (`h_resizable`) allowing any two open tabs to be viewed or edited side-by-side with independent `View` / `Edit` modes, independent `ScrollHandle`s, salted GPUI element IDs, double-click-to-edit in both panes, and full Tree-sitter/writing/diagram subscriptions for both documents.
  - Compact `28px` pane headers with active-pane accent indicators, `‹` / `›` tab cyclers on the secondary pane, independent **`View` / `Edit`** mode pills, optional **`Sync`** proportional scroll lock (`Ctrl+Alt+Y`) with 180 ms directional anti-jitter cooldown, **`⇄` Swap Panes**, and **`×` Close Side Pane** (`Ctrl+Alt+\`).
  - Entry points via **`Alt+Click`** on any tab, Tab right-click context menu (**Open to the Side** / **Close Side Pane**), Tab Bar **`Side`** pill, and Command Palette actions, plus keyboard focus switching via **`Ctrl+K ←/→`** (and **`Ctrl+Alt+←/→`** inside the editor).
  - Full session persistence (`secondary_tab_index`, `secondary_mode`, `dual_sync_scroll`) in `session.json` with safe tab-close index remapping and updated GitHub Pages documentation.

---

## [1.6.0] - 2026-12-07

### Added

- **Rich Markdown Git Diff Mode (`Ctrl+Alt+D`, `src/git.rs`, `src/ui/diff.rs`, `src/app.rs`)**:
  - Pure-Rust, zero-extra-crate Git backend querying active branch, `git status --porcelain=v1 -z` working-tree status, recent commits per file, and historical file contents (`HEAD` or commit SHA) without console flicker (`CREATE_NO_WINDOW`).
  - Exact block-level LCS diff view comparing the active Markdown file against **`HEAD`**, **Live Agent Baseline**, or recent commits with `+N / ~M / -K` summary pills, **`Changes Only` / `Full Document`** toggle, side-by-side Before/After rendered blocks (including rendered before/after Mermaid, Graphviz DOT, and LaTeX diagrams), and surgical per-hunk **`Accept` / `Revert` / `Restore`** actions preserving UTF-8 BOM and CRLF/LF line endings.
- **Per-Block Accept / Revert for Live Agent Edits (`src/state/document.rs`, `src/ui/viewer.rs`, `src/app.rs`)**:
  - Snapshots pre-agent document content on external reload (`last_accepted_content`) and displays inline **`Accept`**, **`Revert`**, and **`Diff`** controls directly on `+ Agent Added` and `~ Agent Modified` blocks in View mode.
- **Explorer Git Status Badges & Status Bar Branch Pill (`src/ui/sidebar.rs`, `src/ui/status_bar.rs`)**:
  - Displays subtle right-aligned Git status badges (`M`, `A`, `?`, `R`, `!`) on changed files and dirty dots on parent folders in the Explorer tree, plus a clickable `⎇ branch · N` Status Bar pill that opens Rich Git Diff directly and refreshes off-thread after saves.
- **Updated GitHub Pages Manual (`site/src/pages/*.astro`, `site/src/data/manual.ts`)**: Documented Zen Mode, smooth 120 Hz scrolling, bidirectional split sync scroll, Double-Click-to-Edit, Floating Sticky TOC, offline Harper/LanguageTool spell & grammar checking, standalone HTML/PDF/Rich Copy export, Slide Deck mode, Rich Git Diff mode, `vmd export`, and all 17 MCP tools.

---

## [1.5.0] - 2026-12-07

### Added

- **Native Slide Deck / Presentation Mode (`Shift+F5`, `src/slides.rs`, `src/ui/slides.rs`, `src/app.rs`, `src/ui/palette.rs`, `src/ui/overlays.rs`)**:
  - Splits any Markdown document on `---` thematic breaks (and automatically falls back to splitting on top-level `#` / `##` headings when no `---` breaks exist), supporting `<!-- layout: center|title|default -->` directives and automatic cover/title & single-diagram centering.
  - Full-screen GPU slide canvas reusing pure-Rust Mermaid, Graphviz DOT, LaTeX Math, Tree-sitter syntax highlighting, tables, callouts, and images with responsive auto-scaled typography.
  - Full keyboard presentation controls (`→`/`↓`/`Space`/`PgDn`/`Enter` next, `←`/`↑`/`Shift+Space`/`PgUp`/`Backspace` previous, `Home`/`End`, `G` Quick Slide Jumper modal, `Esc` exit), 3 px bottom progress bar, whisper-quiet `<  4 / 18  >` HUD, and entry triggers in the TitleBar, Zen HUD, Command Palette, and Shortcuts Help.
- **Zero-Argument Hands-Free Release Script (`.release-request.json`, `installer/release.ps1`, `.agents/skills/vmd-release/SKILL.md`)**: Reads release metadata from a gitignored `.release-request.json` file (auto-cleaned after release) so `pwsh -NoProfile -File installer/release.ps1` stays identical across every version.

---

## [1.4.0] - 2026-12-07

### Added

- **Pure-Rust Standalone Single-File HTML Exporter (`src/export.rs`, `src/app.rs`, `Ctrl+Shift+E`)**: Export any Markdown document to a completely self-contained `.html` file bundling active `VmdPalette` CSS custom properties, Tree-sitter syntax-highlighted code blocks, GitHub Alerts / Obsidian Callouts, OKF Concept Cards, YAML frontmatter properties, footnotes, base64-embedded local images (`data:<mime>;base64,...`), inline pure-Rust SVG diagrams (Mermaid, Graphviz DOT, LaTeX Math), and a crisp `@media print` stylesheet.
- **Copy as Rich HTML (`CF_HTML` Clipboard, `Ctrl+Alt+C`)**: Zero-extra-crate Win32 FFI writing both official Microsoft `CF_HTML` v0.9 (`"HTML Format"`) and `CF_UNICODETEXT` fallback to the clipboard so pasting into Word, Outlook, Confluence, Notion, or Teams preserves rich headings, tables, callouts, and syntax-highlighted code.
- **Print-Ready Vector PDF Export & Browser Print (`Ctrl+Alt+P`, Command Palette)**: Exports print-styled standalone HTML to publication-grade vector PDFs via isolated headless Edge/Chrome (with Windows launcher-stub flush verification), plus a 1-click **`File: Print / Save as PDF in Browser…`** option.
- **Headless CLI `vmd export` & MCP `vmd_export` Tool (`src/cli.rs`, `src/bin/vmd_cli.rs`, `src/mcp.rs`, `tests/cli_integration.rs`)**: Added `vmd export <file|-> [--to html|pdf] [--out <path>] [--theme dark|light|<preset>] [--no-embed-images] [--json]` (supporting stdin `-`) and the 17th MCP tool `vmd_export`.

---

## [1.3.0] - 2026-12-07

### Added

- **Bidirectional Block-Accurate Split-Pane Sync Scroll (`src/app.rs`, `src/ui/status_bar.rs`, `src/ui/palette.rs`, `src/ui/settings.rs`)**: Replaced linear split scroll ratio with invertible source-line ↔ rendered-block mapping anchored to parsed `source_range` offsets and real laid-out editor line/content metrics. Synchronizes both **Editor → Preview** (on scroll or ≥3-line cursor jumps) and **Preview → Editor** with an anti-oscillation directional lock, plus a 1-click **`⇅ Sync`** toggle pill in the Status Bar and Command Palette.
- **Double-Click-to-Edit at Exact Source Line (`src/ui/viewer.rs`, `src/app.rs`, `src/state/settings.rs`, `src/ui/settings.rs`)**: Double-click any rendered Markdown block (heading, paragraph, list, callout, code block, table, diagram) in **View** mode to switch directly to **Edit** with the cursor positioned on that exact source line (toggleable via `editor.doubleClickToEdit`), or double-click in **Split** mode to jump and focus the Editor at that line.
- **Floating Sticky Outline / TOC Rail & Reading Progress (`src/ui/viewer.rs`, `src/app.rs`, `src/ui/overlays.rs`, `src/state/settings.rs`)**: Automatically displays a whisper-quiet (`0.62` → `1.0` on hover) right-margin `ON THIS PAGE` rail in wide **View** and **Full-Screen (Zen)** modes when the document has ≥2 headings and sufficient margin (zero prose overlap), featuring a live reading progress bar (`0–100%`, plus a 2 px top hairline in Zen mode), live active-heading highlight, 120 Hz smooth-scroll jumps, and **`Ctrl+Alt+O`** / Command Palette / `viewer.floatingToc` toggle.
- **Single-Command Release Automation & Project Roadmap (`installer/release.ps1`, `.agents/skills/vmd-release/SKILL.md`, `PLAN.md`)**: Added an end-to-end release pipeline script with 6-file version validation, test/installer/checksum build, git commit/tag/push, and silent local reinstall verification, alongside the 8-feature `PLAN.md` roadmap.

---

## [1.2.2] - 2026-12-07

### Changed

- **Cleaner Recent Folders & Recent Files History (`src/state/history.rs`, `src/app.rs`, `src/ui/sidebar.rs`, `src/ui/viewer.rs`)**:
  - **Recent Folders** now caches only explicitly opened top-level workspace folders (`Ctrl+Shift+O`, CLI/Explorer folder launch, or Welcome/Sidebar Recent Folders) — opening files or navigating into subfolders from an open folder no longer pollutes `Recent Folders`.
  - **Recent Files** now caches only standalone files opened directly by themselves (`Ctrl+O`, CLI/Explorer file launch, standalone Save As, or Recent Files list) — files navigated through an opened folder (Explorer tree, Markdown/OKF links, `[[wikilinks]]`, Search, Backlinks, Vault Graph, Bookmarks, Back/Forward, folder auto-open, or `settings.json`) no longer clutter `Recent Files`.
  - Added a one-time `schema_version: 2` migration on `history.json` load that automatically prunes previously cached nested subfolders and folder-navigated files, plus in-place `remap_path` updates on rename without inserting uncached paths.

---

## [1.2.1] - 2026-12-07

### Added

- **Smooth Keyboard Scrolling in Normal & Full-Screen (Zen) Mode (`src/app.rs`, `src/ui/viewer.rs`, `src/ui/overlays.rs`)**: Added 120 Hz target-chasing smooth scrolling in rendered View and Split preview panes (including Distraction-Free Full-Screen Zen Mode) via **`↑` / `↓`** (`96 px` step), **`PgUp` / `PgDn`** and **`Shift+Space` / `Space`** (`85%` viewport height), and **`Home` / `End`** (document top/bottom). Scoped strictly to `VmdWorkspace && !Input` so typing and cursor navigation in Editor, Find, Command Palette, and Settings are unaffected, with automatic focus restoration when switching into View mode or clicking the document surface and instant cancellation on manual mouse-wheel or scrollbar input.

---

## [1.2.0] - 2026-12-07

### Added

- **Offline Pure-Rust Spellchecking & Grammar Checking (`harper-core`, `src/writing.rs`, `src/app.rs`)**: Embedded Automattic's `harper-core` engine for instant, offline, privacy-first English spellchecking and grammar/style checking with native Markdown & Obsidian `[[wikilink]]` awareness (automatically skipping YAML frontmatter, fenced code blocks, and inline code), 5 regional English dialects (`US`, `UK`, `CA`, `AU`, `IN`), and a persistent personal dictionary (`%APPDATA%\vmd\dictionary.txt`).
- **Optional Multi-Language LanguageTool Server Backend (`src/writing.rs`, `src/ui/settings.rs`)**: Added optional support for LanguageTool `/v2/check` HTTP servers (`http://localhost:8081`, `https://api.languagetool.org`, or any custom endpoint) across `auto`, `en-US`, `en-GB`, `da-DK`, `de-DE`, `fr`, `es`, and `nl`, masking Markdown non-prose regions with exact character lengths for 1:1 offset mapping.
- **Optional Squiggly Underlines & Context-Aware Suggestions (`src/writing.rs`, `src/ui/viewer.rs`, `src/ui/overlays.rs`, `src/ui/status_bar.rs`)**:
  - **Edit & Split Mode**: Native red (spelling), amber (grammar), and blue (style) wavy underlines, diagnostic hover explanations, right-click context menu suggestions (`Replace with "…"`, `Remove "…"`, `Add to Dictionary`, `Ignore`), and **`Ctrl+.`** keyboard quick-fix Code Actions.
  - **View Mode & Status Bar Suggestions Popover (`Ctrl+Alt+G`)**: Optional wavy underlines on rendered Markdown prose with hover tooltips and a floating bottom-right **Spelling & Grammar** popover to apply 1-click fixes in View/Split/Edit mode, jump to lines, manage learned/ignored words, or toggle squiggly underlines on/off anytime (**`Ctrl+Alt+S`** or `writing.showSquigglies`).

---

## [1.1.0] - 2026-12-07

### Added

- **Distraction-Free Full-Screen (Zen) Mode for Viewing & Editing (`src/app.rs`, `src/ui/overlays.rs`, `src/ui/viewer.rs`, `src/state/settings.rs`, `src/ui/settings.rs`)**: Press **`F11`** or **`Ctrl+Alt+Z`** (or click the TitleBar maximize icon, run **`View: Enter Distraction-Free Full Screen (Zen Mode)`** from Command Palette, or launch with `--zen` / `--fullscreen`) to switch into borderless full-screen with all window chrome hidden. Centers both the Markdown reader and the Markdown editor into an ergonomic reading/writing column (configurable via `zen.centerEditor`), includes a whisper-quiet hover-activated top-right floating HUD for 1-click **View / Split / Edit** switching, **Save**, and **Exit**, and cleanly restores previous window bounds and sidebar state on **`Esc`** or **`F11`**.
- **End-to-End CLI Mutation & Byte-Preservation Test Suite (`tests/cli_integration.rs`, `src/cli.rs`, `src/workspace.rs`)**: Added unit and compiled-binary subprocess regression tests covering `section` (`--replace`/`--append`/`--prepend`/`--insert-after`/`--delete`), `frontmatter` (`--set`/`--delete` with multi-line YAML), `tasks` (`--toggle`/`--add --under`), and link-safe `rename` across both files and `-` (stdin), verifying exact preservation of UTF-8 BOM, CRLF line endings, trailing newline presence/absence, and untouched lines.

### Changed

- **Parent-Scoped `duplicate-heading` & `ambiguous-anchor` Validation (`src/cli.rs`, `docs/okf/interfaces/cli-and-console-launcher.md`, `site/src/pages/cli-and-mcp.astro`)**: `vmd validate` now emits `duplicate-heading` warnings only when duplicate headings share the same parent section (silencing noisy Keep a Changelog `### Added`/`### Changed`/`### Fixed` warnings under separate version headings), while emitting `ambiguous-anchor` warnings whenever an internal `#anchor` or cross-file `file.md#anchor` link targets a duplicated heading slug.
- **Unified `.gitignore`-Aware Workspace File Walker (`src/workspace.rs`, `src/cli.rs`, `src/dialects/obsidian.rs`)**: Consolidated all directory commands (`context`, `search`, `graph`, `tasks`, `validate`, `backlinks`, `rename`, `okf`) behind one shared walker that honors ancestor/root/nested `.gitignore` rules (including negation and globs) and always skips dot-folders and build/vendor directories (`bin`, `obj`, `target`, `node_modules`, `dist`, `build`, `out`, `__pycache__`, `vendor`).
- **Canonical Forward-Slash Paths & Consistent `"file"` JSON Key (`src/workspace.rs`, `src/cli.rs`)**: Normalized all directory-command outputs (text and `--json`) to root-relative forward-slash paths with no `.\` or `./` prefixes, standardized `"file"` as the JSON path key across `inspect`, `validate`, `context`, `search`, `graph`, `tasks`, `backlinks`, and `rename`, and documented `inspect` diagram vs. code-block counting and direct `VMD\vmd.exe` MCP dispatch in `vmd help` and docs.

### Fixed

- **Exact Byte Preservation in Surgical Markdown Mutations (`src/workspace.rs`, `src/cli.rs`)**: Preserved UTF-8 BOM (`\u{feff}`), CRLF (`\r\n`), and trailing-newline presence/absence in `mutate_frontmatter`, `mutate_section`, and `add_task_to_content`, and fixed `vmd tasks - --toggle/--add` over stdin to print the updated Markdown document to stdout.

---

## [1.0.5] - 2026-12-07

### Added in 1.0.5

- **Bottom Status Bar App Theme & Color Picker + 11 Built-in Themes (`src/ui/theme.rs`, `src/ui/overlays.rs`, `src/ui/status_bar.rs`, `src/state/settings.rs`)**: Added 7 Dark themes (`Dark+`, `Tokyo Night`, `Catppuccin Mocha`, `Nord`, `One Dark Pro`, `Gruvbox Dark`, `Dracula`) and 4 Light themes (`Light+`, `GitHub Light`, `Catppuccin Latte`, `Solarized Light`) with a floating bottom-right status bar Theme Picker popover (`Ctrl+Alt+T`), live 3-color swatches, full Settings integration, and automatic migration for legacy `dark_mode: false` configs.
- **Pop-Up Keyboard Shortcuts Help & Expanded Navigation Shortcuts (`src/ui/overlays.rs`, `src/app.rs`)**: Added bare `←` / `→` arrow-key Back/Forward navigation in View mode (alongside `Alt+←`/`Alt+→` and `Alt+[`/`Alt+]`), `Ctrl+Shift+Tab`/`Ctrl+PgUp`/`Ctrl+PgDn` tab switching, `Ctrl+=`/`Ctrl+-`/`Ctrl+0` reader font zoom, `Alt+P` Properties toggle, and a centered **Keyboard Shortcuts** help modal (`Ctrl+/`, `Shift+F1`, layout-agnostic `?` in View mode, or **`? Keys`** on the status bar).
- **Updated HiDPI Documentation & GitHub Pages Screenshots (`docs/screenshots/`, `site/public/screenshots/`)**: Re-captured all 8 existing manual views and added dedicated Theme Picker and Keyboard Shortcuts Help screenshots across `README.md` and the Astro GitHub Pages manual.

### Changed in 1.0.5

- **OKF Properties Start Minimized (`src/state/document.rs`, `src/app.rs`)**: OKF concept pages and bundle files now open with the raw **Properties** card collapsed by default so the OKF Concept Header Card stays clean and scannable (toggle anytime with `Alt+P` or clicking the header).

---

## [1.0.4] - 2026-12-07

### Added in 1.0.4

- **Configurable Global Keyboard Shortcut (`window.globalShortcut`, `src/tray.rs`, `src/ui/settings.rs`, `src/app.rs`)**: Register a system-wide Windows hotkey (`RegisterHotKey` / `WM_HOTKEY`) to restore and focus VMD from the System Tray, taskbar, or background — with one-click presets (`Off`, `Ctrl+Alt+V`, `Ctrl+Alt+M`, `Ctrl+Shift+Space`, `Alt+Space`), custom chord input (`Custom…`), live conflict reporting, and clean unregistration on exit.

### Fixed in 1.0.4

- **Preserve Maximized Window State Across Tray Minimize & Restore (`src/tray.rs`)**: Track `IsZoomed` before hiding to the System Tray and restore maximized windows via `SW_SHOWMAXIMIZED` instead of `SW_RESTORE` (which previously un-maximized VMD on reopen).

---

## [1.0.3] - 2026-12-06

### Added in 1.0.3

- **Click-to-Edit Inline YAML Properties (`src/ui/viewer.rs`, `src/app.rs`, `src/workspace.rs`)**: Click any scalar or flat-list row in the **Properties** card to edit its value directly in place (`Enter` / **Save** to apply, `Esc` / **Cancel** to discard without minimizing to tray).
- **Structured YAML Protection & Jump-to-Editor (`src/workspace.rs`, `src/ui/viewer.rs`)**: Nested multi-line YAML fields (such as OKF `generated`, `verified`, and `sources`) display a subtle `YAML` badge; clicking them opens **Split** mode and focuses the YAML editor pane rather than flattening nested YAML.

### Fixed in 1.0.3

- **Properties Card Wrapping & Safe YAML Mutation (`src/ui/viewer.rs`, `src/workspace.rs`)**: Fixed flex layout (`min_w_0` + `items_start`) so long property values wrap cleanly without colliding with the remove (`×`) button, auto-quoted YAML-sensitive scalars (`: `, ` #`) on save, and preserved multi-line `- item` block-list formatting when updating block lists like `tags`.

---

## [1.0.2] - 2026-12-06

### Fixed in 1.0.2

- **OKF Root-Relative Link Validation for Individual Relative Files (`src/dialects/okf.rs`, `src/cli.rs`)**: Normalized relative file paths against the current working directory before walking ancestor directories in `find_okf_bundle_root`, `resolve_markdown_link_path`, and `validate_document`. Commands such as `vmd validate index.md systems/concept.md --json` now resolve bundle-root-relative links (`/systems/other.md`) identically to `vmd validate .` and `vmd graph .`, added `.git` repository root fallback for leading-`/` links outside OKF bundles, and added a regression test covering root-relative, nested relative, and intentionally broken links.

---

## [1.0.1] - 2026-12-06

### Fixed in 1.0.1

- **Windows TitleBar Interactive Controls (`src/app.rs`)**: Stopped `MouseDown` propagation on interactive controls inside `TitleBar` (Command Center, Follow Agent, Pin Always-on-Top, Toggle Primary Sidebar, and Minimize to System Tray) so Windows `WindowControlArea::Drag` (`WM_NCLBUTTONDOWN(HTCAPTION)`) no longer swallows button clicks while empty titlebar space stays natively draggable.

### Added in 1.0.1

- **Complete VMD Application OKF v0.2 Knowledge Bundle (`docs/okf/`)**: Added an extensive 38-file, 30-concept OKF v0.2 bundle documenting every subsystem, dialect, CLI/MCP interface, build/release process, and JSON/YAML schema in VMD — strictly validated with zero broken links and zero warnings (`vmd okf validate docs/okf --strict`).

---

## [1.0.0] - 2026-12-06

First stable **1.0.0** release of **VMD** — introducing **first-class Open Knowledge Format (OKF v0.1 + v0.2)** support, a **typed & connected interactive GPU Vault Graph View**, a complete **Astro Documentation Manual** published on GitHub Pages (`https://thomasrohde.github.io/vmd/`), and full CLI + 16-tool MCP parity.

### Added in 1.0.0

- **Native Open Knowledge Format (OKF v0.1 + v0.2) Support (`src/dialects/okf.rs`)**:
  - Automatic OKF bundle detection & upward bundle-root discovery (works whether opening a bundle folder or a single nested concept file), prioritizing root `index.md` on folder open.
  - Unified bundle-root-relative (`/dir/concept.md`) link resolver across click navigation, knowledge graph, backlinks, validation, and link-safe rename (preserving leading-`/` OKF link syntax on rename).
  - **OKF Concept Header Card** in View mode displaying color-coded `type` pill, Concept ID, `title`, `description`, `status` (`draft`/`stable`/`deprecated`), `stale_after` freshness warnings, v0.2 `generated`/`verified` advisory trust tiers (`Human-reviewed`, `Machine-confirmed`, `AI-generated · Unverified`), clickable `resource` chip, `#tags`, and clickable `sources` citations.
  - **OKF Explorer Quick-Jump Bar** (`OKF v0.1/v0.2` badge, concept count, 1-click `index.md` & `log.md`, `+ Concept` scaffolding), Explorer context menu **Copy OKF Link (`/dir/file.md`)** & **New OKF Concept…**, native LSP `](/...` path autocomplete, and `dialects.okf` toggle under **Settings → Dialects & Plugins**.
  - **OKF CLI & MCP Parity**: `vmd okf status|concepts|validate [--json]`, `vmd validate --okf`, and 2 new progressive-disclosure MCP tools (`vmd_okf_bundle_overview`, `vmd_okf_query_concepts` — 16 MCP tools total).
  - Runnable public **OKF v0.2 sample bundle** in `examples/okf-sample/`.
- **Typed & Connected GPU Vault Graph View (`src/ui/graph.rs`, `src/workspace.rs`)**:
  - Color-coded nodes by OKF `concept_type`, interactive **Type filter legend**, **Hide Indexes / Indexes Hidden** catalog hub toggle, frontmatter `title:` priority (preventing `# Summary` collisions), and stale/deprecated node rings.
  - Fixed `layout_from_report` node-to-edge lookup to index both `node.file` and `node.id` so real vault graphs connect cleanly across all Markdown, Obsidian, and OKF vaults.
- **Official Astro User Manual on GitHub Pages (`site/`, `.github/workflows/pages.yml`)**:
  - Multi-chapter documentation site at **https://thomasrohde.github.io/vmd/** with Dark+/Light+ theme switcher, interactive 7-view HiDPI screenshot stage, zoom lightbox, copyable code blocks, and searchable keyboard shortcuts.

### Fixed in 1.0.0

- Background-index Vault, OKF bundle metadata, backlinks, and LSP completions immediately on initial startup (`VmdApp::new`) so Explorer's OKF quick-jump bar and Backlinks appear on frame one without switching tabs.
- Recognized OKF v0.2 inline `[^source-id]` citations defined in YAML `sources:` without requiring duplicate Markdown bottom footnote definitions.
- Tightened Graph View toolbar spacing and Fruchterman-Reingold layout span so all toolbar buttons and graph nodes stay cleanly framed with the sidebar open.

---

## [0.4.0] - 2026-12-06

Major **Native-Rust PKM & Obsidian Alternative** release bringing full Vault file CRUD with link-safe refactoring, Back/Forward navigation, persistent Bookmarks, Hierarchical Vault Tag Explorer, native LSP-backed `[[wikilink]]`/`#tag` editor autocomplete, clipboard PNG image paste, Daily Notes & Templates, Unlinked Mentions with 1-click linking, interactive YAML Properties, an interactive **GPU-accelerated Vault Graph View**, a **native Windows 11 modern Explorer context menu (`Open in VMD`)**, Tab right-click context menu, and hardened MCP/CLI reliability.

### Added in 0.4.0

- **Vault File CRUD & Link-Safe Refactoring (`src/vault_ops.rs`)**:
  - Explorer sidebar `+ Note` (`Ctrl+Shift+N`) & `+ Folder` inline prompt, `F2` rename, and full **Explorer right-click context menu** (**Open**, **New Note/Folder Here**, **Duplicate**, **Rename**, **Copy `[[Wikilink]]`**, **Copy Path / Relative Path**, **Reveal in File Explorer**, and recoverable **Move to Recycle Bin** via Win32 `SHFileOperationW` + `FOF_ALLOWUNDO`).
  - **Automatic Vault-Wide Link Updating**: Renaming or moving a Markdown note automatically rewrites all Obsidian `[[wikilinks]]`, `[[note#heading|alias]]`, `![[embeds]]`, and relative Markdown `[text](path.md#anchor)` links across the vault while skipping fenced and inline code, keeping open tabs synced live.
  - CLI **`vmd rename <old.md> <new.md> [--root <dir>] [--no-update-links] [--json]`** and MCP tool **`vmd_rename_note`** (14 MCP tools total).
- **Back/Forward Navigation, Bookmarks & Hierarchical Vault Tag Explorer (`src/state/nav.rs`, `src/state/bookmarks.rs`, `src/dialects/obsidian.rs`)**:
  - 100-entry Back/Forward document & heading navigation stack (`Alt+Left` / `Alt+Right`, tab bar `<` `>` controls, Command Palette) with automatic path remapping on rename/delete.
  - Persistent **Bookmarks** (`<config_dir>/vmd/bookmarks.json`) with `Ctrl+D`, breadcrumb star toggle, Tab & Explorer context menu actions, and collapsible **BOOKMARKS** section in Explorer.
  - **Hierarchical Vault Tag Explorer**: Background-indexed nested `#project/vmd/ui` tree combining inline `#tags` and YAML frontmatter `tags:` with aggregated note counts and inline expandable note lists in the Outline & Vault panel.
- **Writing Ergonomics, Native Caret Autocomplete & Clipboard Image Paste (`src/editor_tools.rs`, `src/clipboard_img.rs`)**:
  - Native `gpui-kit` `CompletionProvider` (`VmdCompletionProvider`) for `[[wikilinks]]`, `[[Note#headings]]`, and `#tags` directly at the editor caret (also via `Ctrl+Space`).
  - Editor-scoped Markdown formatting hotkeys (`VmdEditor` context): `Ctrl+B` (**bold**), `Ctrl+I` (*italic*), `Ctrl+K` (link), `Ctrl+Shift+K` (inline code), `Ctrl+Shift+X` (toggle task checkbox on cursor line).
  - Zero-dependency Windows **Clipboard Image Paste** (`Ctrl+V` on image clipboard or `Ctrl+Shift+V`): reads PNG & `CF_DIB` screenshots (`Win+Shift+S`, browser Copy Image), saves into `<note_dir>/assets/pasted-YYYYMMDD-HHMMSS.png`, and inserts portable `![](assets/...)` or Obsidian `![[...]]` (configurable via `editor.pasteImageObsidianEmbed`).
- **Daily Notes, Templates, Unlinked Mentions & Interactive YAML Properties**:
  - **Daily Notes (`Ctrl+Shift+D`)**: Opens or creates `<vault>/Daily/YYYY-MM-DD.md` using Windows local date/time (`GetLocalTime`), expanding `<vault>/Templates/Daily.md` if present.
  - **Templates Picker (`Ctrl+Shift+I`)**: New `PaletteMode::Templates` picker expanding `{{date}}`, `{{time}}`, `{{datetime}}`, `{{title}}`, and `{{weekday}}` at the editor caret (with 1-click starter template creation).
  - **Unlinked Mentions**: Background discovery of whole-word mentions of the active note's title and YAML `aliases:` outside code/links, with 1-click **`Link`** conversion to `[[Note]]` / `[[Note|Alias]]` in the Outline & Vault panel.
  - **Interactive Properties Card**: Add/update (`+ Property`) or remove (`×`) YAML frontmatter properties directly from View mode using multi-line-safe frontmatter mutation.
- **Interactive GPU Vault Graph View (`src/ui/graph.rs`)**:
  - Pure-Rust deterministic Fruchterman-Reingold force-directed layout rendered natively on GPU via GPUI `canvas` + `PathBuilder::stroke` with crisp DirectWrite labels.
  - Drag to pan, scroll wheel / `+` `-` / `Reset` to zoom, hover 1-hop neighborhood highlighting, **Global / Local 1-Hop / Local 2-Hop** scope modes, **Hide Orphans**, live note filter, and 1-click node opening (`Ctrl+Shift+G` or Activity Bar Network icon).
- **Tab Context Menu, Bulk History Clear & Native Windows 11 Explorer Integration (`shell-ext/`, `src/shell_menu.rs`)**:
  - **Tab Right-Click Context Menu**: Close, Close Others, Close to the Right, Close Saved, Close All, Copy Path / Relative Path, Copy `@Context`, Reveal in File / Sidebar Explorer, Bookmark, Save, Reload, plus middle-click close.
  - **Native Windows 11 `"Open in VMD"` Explorer Extension**: Zero-dependency 100 KB pure-Rust `vmd_explorer_command.dll` (`IExplorerCommand` COM DLL) + Sparse `AppxManifest.xml` so **"Open in VMD"** appears natively in Windows 11's modern right-click menu (`App extensions` / `Customize menu`) alongside classic `HKCU` entries — toggleable in Settings or via `vmd context-menu [status|install|uninstall]`.
  - **One-Click Bulk History Clear**: Independent **Clear** / **Clear all** buttons on Recent Files and Recent Folders in both the Explorer sidebar and Welcome screen, plus `vmd history --clear-files` / `--clear-folders`.

### Fixed in 0.4.0

- **Auto-Updater Silent Upgrade (`src/updater.rs`, `installer/vmd.nsi`)**: Fixed Windows `CreateProcessW` flag conflict (`CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP` + detached helper script + `update.log`) and removed `/T` tree-kill during install so clicking **Restart to Update** reliably completes the silent upgrade and relaunches VMD.
- **Agentic QA Hardening (7 Black-Box Fixes)**:
  - Cleared `HANDLE_FLAG_INHERIT` on stdio handles in `vmd mcp` so spawning the GUI via `vmd_present` never holds MCP pipes open past EOF.
  - Preserved multi-line YAML frontmatter lists/maps during `mutate_frontmatter`.
  - Required explicit `content` on `vmd_write_section` `replace`/`append`/`prepend`/`insert_after`.
  - Fixed exact line numbers, matching snippets, and nested vault basename fallback in `vmd_backlinks` & `vmd_graph`.
  - Added cross-file `file.md#anchor` and malformed inline `$...$` LaTeX validation (zero false positives on `$5 and $10` currency).
  - Propagated `ReviewStore::try_save()` persistence errors in CLI and MCP.
  - Synced plain-text `vmd --help` and rejected invalid `vmd mcp-config --client` with exit code `2`.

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
