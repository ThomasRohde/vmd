# VMD Product Roadmap & Implementation Plan

> Living implementation plan for the next wave of high-value VMD features (starting after `v1.2.2`).
> Checkboxes and status badges are updated continuously as work progresses.

| # | Feature | Status | Target Area |
| :-: | :--- | :--- | :--- |
| 1 | Standalone HTML, Rich-Copy & Print/PDF Export | `Planned` | Export, CLI & MCP |
| 2 | Bidirectional Split-Pane Sync Scroll, Double-Click-to-Edit & Floating Sticky TOC | `Done` | Reading & Authoring Flow |
| 3 | Native Slide Deck / Presentation Mode (`Shift+F5`) | `Planned` | Presentations & Zen Mode |
| 4 | Rich Git Diff Mode & Per-Block Accept/Revert for Agent Edits | `Planned` | Git & Agentic Sidecar |
| 5 | Side-by-Side Document Comparison (Dual-File Split Tabs) | `Planned` | Multi-Document Workspace |
| 6 | Smart Markdown Table Tools & Editor Slash Commands (`/`) | `Planned` | Authoring Experience |
| 7 | Live Embedded OKF/Vault Query Tables (Dataview-Lite) & Health Dashboard | `Planned` | OKF & Vault PKM |
| 8 | Workspace Find & Replace (`Ctrl+Shift+H`), Drag-and-Drop & Smart Paste | `Planned` | Vault Productivity |

---

## Feature 1: Standalone HTML, Rich-Copy & Print/PDF Export

**Status:** `Planned`

- [ ] Pure-Rust single-file HTML exporter bundling active theme CSS, syntax-highlighted code blocks, callouts, OKF Concept Cards, and inline SVGs for Mermaid, Graphviz DOT, and LaTeX Math.
- [ ] **Copy as Rich HTML** action (`CF_HTML` Windows clipboard format) for clean pasting into Confluence, Notion, Outlook, Word, and Slack.
- [ ] Print-ready stylesheet / PDF export pipeline from GUI (`Ctrl+Shift+E` / Command Palette).
- [ ] Headless CLI (`vmd export <file> --to html|pdf --out <path>`) and MCP tool support.
- [ ] Unit & integration tests verifying self-contained HTML output and embedded diagram SVGs.

---

## Feature 2: Bidirectional Split-Pane Sync Scroll, Double-Click-to-Edit & Floating Sticky TOC

**Status:** `Done`

### 2.1 Bidirectional Split-Pane Synchronized Scrolling
- [x] Add `editor.syncScroll` setting (default `true`) with Settings UI toggle, Command Palette action, and Split-mode indicator.
- [x] Sync **Editor → Preview**: map the editor's active cursor line / top scroll line cleanly to the exact rendered Markdown block (`source_range`) and smoothly track it in `viewer_scroll` (not just a crude linear ratio).
- [x] Sync **Preview → Editor**: scrolling or clicking a rendered block in Split preview smoothly aligns the editor viewport without ping-pong feedback loops (short directional lock / cooldown).
- [x] Unit tests verifying line-to-block and scroll-offset-to-line mapping with frontmatter, headings, code fences, and trailing blocks.

### 2.2 Double-Click-to-Edit at Exact Source Line
- [x] Double-clicking any rendered Markdown block (heading, paragraph, list, blockquote, callout, code block, table, diagram) in **View** mode switches to **Edit** (or **Split**, configurable / smart) with the editor focused and cursor placed on that exact block's source line, scrolled into view.
- [x] Clicking/double-clicking a rendered block in **Split** mode jumps the editor cursor directly to that block's source line and centers it in the editor viewport.
- [x] Preserve normal single-click behavior (links, checkboxes, collapsible callouts, copy/zoom buttons, text selection).

### 2.3 Floating Sticky Outline / TOC Rail & Reading Progress
- [x] Add `viewer.floatingToc` setting (default `true`, shown automatically in wide View mode & Full-Screen Zen mode when the document has ≥ 2 headings and viewport width has margin room).
- [x] Render a whisper-quiet, hover-brightening floating right-margin TOC rail with:
  - Thin top/side reading progress indicator (`0–100%`).
  - Indented heading hierarchy with live active-section highlight synchronized to `viewer_scroll`.
  - 1-click smooth scroll to any heading.
- [x] Toggle via Command Palette (`View: Toggle Floating Table of Contents`), Settings (`Ctrl+,`), and Keyboard Shortcuts Help modal (`Ctrl+/`).

### 2.4 Verification & Docs
- [x] Unit tests for source-line ↔ block-index sync math and active heading calculation.
- [x] `cargo test` and `cargo clippy --all-targets` pass cleanly.

---

## Feature 3: Native Slide Deck / Presentation Mode (`Shift+F5`)

**Status:** `Planned`

- [ ] Slide parser splitting Markdown documents on `---` thematic breaks (with optional slide-level frontmatter/layout hints).
- [ ] Full-screen GPU slide canvas reusing Zen Mode + pure-Rust Mermaid, Graphviz DOT, LaTeX Math, and syntax highlighting with responsive auto-scaled typography.
- [ ] Keyboard navigation (`←`/`→`/`Space`/`PgUp`/`PgDn`/`Home`/`End`/`Esc`), bottom progress bar, slide counter (`4 / 18`), and quick slide jumper (`G`).
- [ ] Command Palette entry (`View: Present as Slide Deck`), toolbar/HUD trigger, and Keyboard Shortcuts documentation.

---

## Feature 4: Rich Git Diff Mode & Per-Block Accept/Revert for Agent Edits

**Status:** `Planned`

- [ ] Rendered Markdown Git Diff view (`Compare with HEAD` / recent commits) displaying added, modified, and removed blocks (including before/after Mermaid/diagram previews).
- [ ] Per-block **Accept / Revert Hunk** controls for live agent edits and uncommitted changes.
- [ ] Subtle Git status badges (`M`, `A`, `?`) in the Explorer tree and current Git branch indicator in the Status Bar.
- [ ] Unit tests for Markdown block diffing and surgical hunk revert preserving untouched bytes.

---

## Feature 5: Side-by-Side Document Comparison (Dual-File Split Tabs)

**Status:** `Planned`

- [ ] Secondary editor/viewer pane allowing two different tabs side-by-side (`Alt+Click` tab or Tab context menu → *Open to the Side*).
- [ ] Independent View/Edit mode and scroll state per pane, with optional synchronized scrolling for side-by-side comparison.
- [ ] Session persistence for dual-pane layout and keyboard focus switching (`Ctrl+K ←/→`).

---

## Feature 6: Smart Markdown Table Tools & Editor Slash Commands (`/`)

**Status:** `Planned`

- [ ] Auto-format/align GFM tables (`Alt+Shift+F`), `Tab`/`Shift+Tab` cell movement, and `Insert Table` helper.
- [ ] Clickable column header sorting (asc/desc) and **Copy Table as CSV / TSV / Markdown** in View mode.
- [ ] Floating `/` Slash Command menu in Edit mode (`/mermaid`, `/graphviz`, `/math`, `/callout`, `/table`, `/toc`, `/okf-frontmatter`).

---

## Feature 7: Live Embedded OKF/Vault Query Tables (Dataview-Lite) & Health Dashboard

**Status:** `Planned`

- [ ] Pure-Rust query engine for fenced ```` ```vmd-query ```` / ```` ```okf-query ```` blocks filtering by `type`, `status`, `trust`, `tag`, `stale`, and sorting by frontmatter fields.
- [ ] Render live clickable tables directly inside Markdown documents (e.g., `index.md` dashboards).
- [ ] Dedicated **Vault & OKF Health Dashboard** showing stale notes, broken links, orphan pages, and unindexed OKF concepts with 1-click repair actions.

---

## Feature 8: Workspace Find & Replace (`Ctrl+Shift+H`), Drag-and-Drop & Smart Paste

**Status:** `Planned`

- [ ] Multi-file Find & Replace panel (`Ctrl+Shift+H`) backed by the unified `.gitignore`-aware walker with per-file/per-match preview and selective apply.
- [ ] Native window drag-and-drop for opening `.md` files/folders and dropping images into the editor (auto-saved to configurable `assets/` folder).
- [ ] Smart clipboard paste converting rich HTML tables and links into clean GFM Markdown.
