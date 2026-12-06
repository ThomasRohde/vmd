---
type: System
title: Live Settings Surface
description: VS Code-style searchable Settings overlay exposing 36 live preferences across 7 categories with modified counters, one-click resets, MCP config copy, and auto-update controls.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/settings.rs
tags:
  - settings
  - ui
  - configuration
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:13:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:13:00Z
sources:
  - id: ui-settings-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/settings.rs
    title: Searchable Settings catalog, live controls, and modified counters
    last_modified: 2026-12-06
  - id: state-settings-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/settings.rs
    title: VmdSettings struct, defaults, clamping, and JSON persistence
    last_modified: 2026-12-06
---

# Summary

Provides an instant-apply, searchable Settings modal (`Ctrl+,`) inspired by VS Code, eliminating config-file editing for everyday preferences[^ui-settings-rs][^state-settings-rs].

## Categories & Controls

- **36 Live Settings** organized into `Commonly Used`, `Appearance & Reader`, `Files & Session`, `Agentic Sidecar & MCP`, `Editor`, `Markdown & Diagrams`, `Dialects & Plugins` (including `dialects.okf` for OKF v0.1/v0.2 and `dialects.externalPlugins`), and `Window & System` (including the live Windows 11 Explorer menu toggle)[^ui-settings-rs].
- **Immediate Reactivity**: Updating dialect toggles re-parses open documents; updating theme or Mermaid scale/preset invalidates cached diagrams cleanly; every modified setting displays a left accent indicator and 1-click Reset button[^ui-settings-rs].
- **Built-in Action Cards**: Includes 1-click **Copy MCP Config** (Antigravity, Claude, Cursor, Codex), **Check for Updates / Restart to Update**, and **Open settings.json**[^ui-settings-rs].

## Related

- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [Settings & Session Persistence Schemas](/data/settings-and-session-store.md)
- [SHA-256 Verified Auto-Updater](/systems/auto-updater.md)
- [Windows 11 Shell Extension](/systems/windows-shell-extension.md)
