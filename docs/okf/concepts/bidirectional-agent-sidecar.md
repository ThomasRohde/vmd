---
type: Protocol
title: Bidirectional Agent Sidecar Model
description: Defines how humans and AI coding agents collaborate through live file watching, Follow Agent auto-scroll, diff gutters, out-of-band reviews, localhost IPC, and MCP.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/mcp.rs
tags:
  - sidecar
  - agents
  - mcp
  - reviews
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:11:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:11:00Z
sources:
  - id: mcp-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/mcp.rs
    title: Embedded JSON-RPC 2.0 MCP server and live sidecar tools
    last_modified: 2026-12-06
  - id: ipc-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ipc.rs
    title: Localhost IPC bridge between CLI/MCP and GUI window
    last_modified: 2026-12-06
---

# Summary

VMD acts as a live visual counterpart to terminal and IDE coding agents (Antigravity, Claude Code, Codex, Cursor), pairing GPU reading/reviewing for humans with structured programmatic control for agents[^mcp-rs].

## Two-Way Loop

- **Agent -> Human**:
  - Agents call `vmd_present` (MCP) or `vmd present` (CLI) to open or scroll the human's live window to an exact file, heading section, or line via [Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md) without stealing terminal focus (`focus: false`)[^ipc-rs].
  - VMD's disk watcher detects external file edits, hot-reloads clean tabs automatically, marks added (`+`) and modified (`~`) blocks in the **Live Diff Gutter**, and scrolls automatically when **Follow Agent** (`Ctrl+Shift+L`) is active.
  - Dirty human buffers are never overwritten silently; a non-destructive conflict banner offers **Reload from Disk** or **Keep My Edits**.
- **Human -> Agent**:
  - Humans anchor `+ Review` feedback on any heading, code block, or diagram into out-of-band `%APPDATA%\vmd\reviews.json` ([Reviews, History, Bookmarks & Navigation Stores](/data/review-and-history-stores.md)).
  - Feedback flows back to agents via `Copy Review Prompt` (`Ctrl+Shift+R`), `vmd review --json`, or MCP `vmd_active_context` and `vmd_resolve_review` ([Human-to-Agent Review Workflow](/processes/human-agent-review-workflow.md))[^mcp-rs].

## Related

- [Progressive Disclosure Retrieval](/concepts/progressive-disclosure.md)
- [Single-Instance IPC & System Tray](/systems/single-instance-ipc-and-tray.md)
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md)
- [Human-to-Agent Review Workflow](/processes/human-agent-review-workflow.md)
