---
type: Dataset
title: Settings & Session Persistence Schemas
description: Persistent JSON contracts, value clamping, and backward-compatible defaults for %APPDATA%/vmd/settings.json and session.json.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/settings.rs
tags:
  - json
  - settings
  - session
  - persistence
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:15:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:15:00Z
sources:
  - id: settings-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/settings.rs
    title: VmdSettings serde schema, defaults, and clamping bounds
    last_modified: 2026-12-06
  - id: session-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/session.rs
    title: SessionState open tabs, active index, workspace root, and sidebar state
    last_modified: 2026-12-06
---

# Summary

Stores all user preferences and workspace session restore state under `%APPDATA%\vmd\` using `#[serde(default)]` so older config files upgrade cleanly across VMD versions[^settings-rs][^session-rs].

## Stored Files

- **`settings.json` (`VmdSettings`)**: Persists all 36 live preferences (`dark_mode`, font sizes, `reader_max_width`, `line_height_pct`, `auto_save`, `live_watch`, `follow_agent`, `show_diff_gutter`, `single_instance`, `always_on_top`, `mermaid_preset`, `mermaid_scale_tenths`, `dialect_latex_math`, `dialect_graphviz_dot`, `dialect_obsidian_wikilinks`, `dialect_obsidian_callouts`, `dialect_okf`, `dialect_external_plugins`, `daily_notes_folder`, `templates_folder`, `update_mode`, etc.) with safe numeric clamping on load[^settings-rs].
- **`session.json` (`SessionState`)**: Persists `workspace_root`, `open_tabs` (`{ path, mode }`), `active_tab_index`, `sidebar_open`, and window state — restored on empty launch (unless `--no-restore` is passed) and preserved across silent auto-updates ([SHA-256 Verified Auto-Updater](/systems/auto-updater.md))[^session-rs].

## Related

- [Live Settings Surface](/systems/settings-surface.md)
- [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)
- [Reviews, History, Bookmarks & Navigation Stores](/data/review-and-history-stores.md)
