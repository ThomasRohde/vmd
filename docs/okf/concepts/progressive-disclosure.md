---
type: Principle
title: Progressive Disclosure Retrieval
description: Explains VMD's token-saving outline, section-level read/write, context-pack, and OKF concept catalog query design for AI agents.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/workspace.rs
tags:
  - tokens
  - retrieval
  - okf
  - mcp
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
  - id: workspace-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/workspace.rs
    title: Context packs, surgical section mutations, and heading-scoped search
    last_modified: 2026-12-06
  - id: okf-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
    title: OKF progressive-disclosure concept index and bundle analysis
    last_modified: 2026-12-06
---

# Summary

Reading entire Markdown trees wastes agent context windows; VMD exposes layered structural queries so agents inspect metadata first and pull only exact sections needed[^workspace-rs].

## Retrieval Layers

1. **Workspace / Bundle Overview**: `vmd context --budget <tokens>` (MCP `vmd_context_pack`) and `vmd okf status` (MCP `vmd_okf_bundle_overview`) summarize key entry docs, concept type counts, index coverage, and open tasks[^okf-rs].
2. **Filtered Concept & Heading Discovery**: `vmd okf concepts --type|--tag|--status|--stale` (MCP `vmd_okf_query_concepts`) and `vmd search` (MCP `vmd_search`) return compact metadata with `H1 > H2 > H3` breadcrumbs instead of raw file contents[^workspace-rs][^okf-rs].
3. **Surgical Section Operations**: `vmd section` (MCP `vmd_read_section` / `vmd_write_section`) reads or mutates a single heading range (`replace`, `append`, `prepend`, `insert_after`, `delete`) with 80–95% fewer tokens than full-file rewrites[^workspace-rs].

## Related

- [Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md)
- [CLI & Dual-Binary Console Launcher](/interfaces/cli-and-console-launcher.md)
