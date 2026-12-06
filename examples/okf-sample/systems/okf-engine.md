---
type: System
title: OKF Knowledge Engine
description: Detects OKF v0.1 and v0.2 bundles, resolves bundle-root-relative links, validates specs, and renders provenance cards.
tags:
  - okf
  - validation
  - graph
timestamp: 2026-12-06
status: stable
generated:
  by: machine:codex-v1
  at: 2026-12-06T09:30:00Z
verified:
  - by: machine:cargo-test
    at: 2026-12-06T10:00:00Z
---

# Summary

Provides unified `/dir/concept.md` link resolution across click navigation, backlinks, vault graph layout, validation, and link-safe rename.

## Related

- [Pure-Rust Rendering Architecture](/concepts/pure-rust-rendering.md)
- [Progressive Disclosure Retrieval](/concepts/progressive-disclosure.md)
- [GPU Renderer Core](/systems/gpu-renderer.md)
- [MCP Stdio Server](/systems/mcp-server.md)
- [Documentation Pipeline](/processes/documentation-pipeline.md)
