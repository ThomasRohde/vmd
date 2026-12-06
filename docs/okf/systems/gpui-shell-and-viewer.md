---
type: System
title: GPUI Shell & Interactive Viewer
description: Main VmdApp state machine, View/Split/Edit surfaces, custom Windows TitleBar non-client click handling, tabs, sidebar, Command Palette, and diagram lightbox.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/app.rs
tags:
  - gpui
  - ui
  - viewer
  - tabs
  - sidebar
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
  - id: app-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/app.rs
    title: VmdApp root view, actions, disk watcher, IPC polling, and TitleBar
    last_modified: 2026-12-06
  - id: viewer-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/viewer.rs
    title: GPU Markdown renderer, OKF Concept Card, Properties editor, and lightbox
    last_modified: 2026-12-06
  - id: sidebar-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/sidebar.rs
    title: Activity Bar, Explorer CRUD, OKF bar, Outline, Backlinks, Tags, and Search
    last_modified: 2026-12-06
---

# Summary

`VmdApp` (`src/app.rs`) owns multi-tab document state, background watchers, and renders the full VS Code-inspired GPU chrome across `src/ui/`[^app-rs].

## UI Surfaces

- **TitleBar (`TitleBar::new()`)**: Hosts the VMD masthead, Command Center pill (`Ctrl+P`), Follow Agent pill, Pin Always-on-Top toggle, Primary Sidebar toggle, and Minimize to Tray button. Wrapper containers call `window.prevent_default(); cx.stop_propagation();` on left `MouseDown` so Windows `WindowControlArea::Drag` (`WM_NCLBUTTONDOWN(HTCAPTION)`) never swallows clicks while empty titlebar space remains natively draggable[^app-rs].
- **Tab Bar (`src/ui/tabs.rs`)**: Supports drag/active indicators, dirty dots, `<` / `>` Back/Forward navigation buttons, middle-click close, and a full right-click Tab Context Menu.
- **Activity Bar & Sidebar (`src/ui/sidebar.rs`)**: Hosts Explorer (with inline CRUD prompts, right-click menu, Bookmarks, Recent Folders/Files with bulk Clear, and the pinned **OKF quick-jump bar**), Outline & Vault (Headings, Backlinks, Unlinked Mentions, Hierarchical Tags), Workspace Search, and Tasks & Review Queue[^sidebar-rs].
- **Reader & Editor (`src/ui/viewer.rs`)**: Renders `MarkdownDocument` directly to GPUI elements with Live Diff Gutter markers, clickable task checkboxes, OKF Concept Header cards, collapsible YAML Properties, local GPU images, full-window diagram/image Lightbox, and scroll-synced Split editing[^viewer-rs].
- **Command Palette & Status Bar (`src/ui/palette.rs`, `src/ui/status_bar.rs`)**: Quick Open (`Ctrl+P`), `@headings`, `>commands`, Templates (`Ctrl+Shift+I`), and live word/token/dialect/MCP status indicators.

## Related

- [Cold-Open & Frame-1 Architecture](/concepts/cold-open-architecture.md)
- [Vault Graph & Layout Engine](/systems/vault-graph-engine.md)
- [Live Settings Surface](/systems/settings-surface.md)
- [Keyboard Shortcuts & Key Contexts](/interfaces/keyboard-shortcuts-contract.md)
