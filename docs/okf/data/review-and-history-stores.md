---
type: Dataset
title: Reviews, History, Bookmarks & Navigation Stores
description: Out-of-band JSON persistence for reviews.json, history.json, and bookmarks.json plus the in-memory 100-entry Back/Forward navigation stack.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/review.rs
tags:
  - json
  - reviews
  - bookmarks
  - history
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
  - id: review-store
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/review.rs
    title: ReviewStore out-of-band annotation store
    last_modified: 2026-12-06
  - id: history-store
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/history.rs
    title: Recent files and recent folders cache with independent bulk clear
    last_modified: 2026-12-06
  - id: bookmarks-store
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/bookmarks.rs
    title: Persistent starred note bookmarks with rename remapping
    last_modified: 2026-12-06
  - id: nav-store
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/nav.rs
    title: 100-entry Back/Forward navigation history stack
    last_modified: 2026-12-06
---

# Summary

Keeps review comments, starred notes, and recent workspace history outside user Git repositories under `%APPDATA%\vmd\`, automatically remapping stored paths when files or folders are renamed or recycled[^review-store][^bookmarks-store].

## Stores

- **`reviews.json` (`ReviewStore`)**: Stores anchored human review items (`id`, `file`, `line_start`, `line_end`, `heading`, `excerpt`, `comment`, `resolved`) with strict `try_save()` error propagation for CLI and MCP callers[^review-store].
- **`history.json` (`HistoryCache`)**: Tracks recent files and recent folders with independent bulk clear actions (`Clear` / `Clear all` in Explorer & Welcome screen, and `vmd history --clear-files | --clear-folders`)[^history-store].
- **`bookmarks.json` (`BookmarkStore`)**: Stores normalized starred note paths toggled via `Ctrl+D`, remapped live when notes move or rename[^bookmarks-store].
- **In-Memory Navigation (`NavHistory`)**: 100-entry Back/Forward stack (`Alt+Left` / `Alt+Right`) deduplicating consecutive identical entries and truncating forward history on branch[^nav-store].

## Related

- [Human-to-Agent Review Workflow](/processes/human-agent-review-workflow.md)
- [Obsidian PKM & Vault Operations Engine](/systems/obsidian-pkm-engine.md)
- [Settings & Session Persistence Schemas](/data/settings-and-session-store.md)
