---
type: Interface
title: MCP Stdio Server Contract
description: Embedded JSON-RPC 2.0 Model Context Protocol server exposing 16 structural Markdown, OKF, vault, and live sidecar tools plus 2 live resources.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/mcp.rs
tags:
  - mcp
  - json-rpc
  - agents
  - okf
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:14:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:14:00Z
sources:
  - id: mcp-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/mcp.rs
    title: MCP JSON-RPC 2.0 transport, 16 tool handlers, 2 resources, and Win32 handle hardening
    last_modified: 2026-12-06
---

# Summary

Running `vmd mcp` serves a zero-dependency JSON-RPC 2.0 Model Context Protocol server over stdin/stdout directly from the single VMD executable[^mcp-rs].

## Windows Pipe Hardening & Direct Executable Dispatch

`vmd mcp-config` points `command` directly at `<VMD>\vmd.exe` rather than the `<VMD>\bin\vmd.exe` console wrapper: `vmd.exe` dispatches `mcp` before touching GPUI (zero GUI window, zero console flash, and no double-process launcher hop)[^mcp-rs].

On startup, `disable_stdio_handle_inheritance()` clears `HANDLE_FLAG_INHERIT` on `STD_INPUT_HANDLE`, `STD_OUTPUT_HANDLE`, and `STD_ERROR_HANDLE` so detached GUI processes spawned by `vmd_present` never inherit the MCP host's stdio pipes or block EOF after `vmd mcp` exits[^mcp-rs].

## Exposed Tools (16) & Resources (2)

- **Sidecar & Reviews**: `vmd_active_context`, `vmd_present`, `vmd_resolve_review`, plus live resources `vmd://active` and `vmd://reviews`.
- **Surgical Document & Workspace**: `vmd_context_pack`, `vmd_inspect`, `vmd_read_section`, `vmd_write_section`, `vmd_frontmatter`, `vmd_manage_tasks`, `vmd_search`, `vmd_validate`.
- **Vault Graph & Refactoring**: `vmd_graph`, `vmd_backlinks`, `vmd_rename_note`.
- **OKF Progressive Disclosure**: `vmd_okf_bundle_overview`, `vmd_okf_query_concepts`[^mcp-rs].

## Related

- [Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md)
- [Progressive Disclosure Retrieval](/concepts/progressive-disclosure.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [Human-to-Agent Review Workflow](/processes/human-agent-review-workflow.md)
