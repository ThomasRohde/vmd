---
type: Protocol
title: Agentic Sidecar Protocol
description: Bidirectional collaboration model connecting human review comments, live IPC presentation, and MCP tools.
tags:
  - mcp
  - sidecar
  - agents
timestamp: 2026-12-06
status: stable
generated:
  by: machine:vmd-docs
  at: 2026-12-06T09:15:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T10:40:00Z
---

# Summary

Humans read, annotate, and navigate documents in the GPU sidecar while AI agents read, mutate sections surgically, and resolve reviews through [MCP Stdio Server](/systems/mcp-server.md).

## Key Guarantees

- Out-of-band review annotations live in [Local State Schemas](/data/local-state-schemas.md) so repositories stay clean.
- Live file watching hot-reloads external agent writes and highlights changed blocks in the diff gutter.
- Follows [Progressive Disclosure Retrieval](/concepts/progressive-disclosure.md) to avoid full-file token waste.

## Related

- [MCP Stdio Server](/systems/mcp-server.md)
- [Progressive Disclosure Retrieval](/concepts/progressive-disclosure.md)
- [Local State Schemas](/data/local-state-schemas.md)
