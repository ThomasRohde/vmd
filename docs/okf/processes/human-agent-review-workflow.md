---
type: Process
title: Human-to-Agent Review Workflow
description: Anchoring out-of-band + Review annotations on headings, code, and diagrams, copying structured review prompts, and resolving feedback via CLI or MCP.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/review.rs
tags:
  - reviews
  - agents
  - workflow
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
  - id: review-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/state/review.rs
    title: ReviewStore persistence and agent prompt formatter
    last_modified: 2026-12-06
  - id: mcp-review
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/mcp.rs
    title: vmd_active_context and vmd_resolve_review MCP tools
    last_modified: 2026-12-06
---

# Summary

Enables surgical human review of AI-drafted specs, plans, and architecture documents without polluting Git diffs with temporary comment markers[^review-rs].

## Workflow Steps

1. **Annotate in View Mode**: Hover any heading, code fence, or rendered Mermaid/LaTeX/Graphviz diagram and click **`+ Review`**. Enter feedback and press Enter; VMD stores the anchored `(file, line_start..line_end, heading, excerpt, comment)` in `%APPDATA%\vmd\reviews.json` ([Reviews, History, Bookmarks & Navigation Stores](/data/review-and-history-stores.md))[^review-rs].
2. **Deliver to Agent**:
   - **Manual bridge**: Press `Ctrl+Shift+R` (or click **Copy Review Prompt** in the Tasks & Review sidebar) to copy a structured Markdown instruction block with exact line coordinates and excerpts[^review-rs].
   - **Live MCP bridge**: Connected agents read open reviews directly via `vmd_active_context` or resource `vmd://reviews`, apply surgical edits with `vmd_write_section`, and mark reviews resolved with `vmd_resolve_review` ([MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md))[^mcp-review].
3. **Verify Live**: VMD's disk watcher reloads the agent's updates immediately and highlights modified blocks in the **Live Diff Gutter** ([Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md)).

## Related

- [Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md)
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md)
- [Reviews, History, Bookmarks & Navigation Stores](/data/review-and-history-stores.md)
