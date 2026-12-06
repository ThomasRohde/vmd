---
type: System
title: Vault Graph & Layout Engine
description: Workspace link graph builder, deterministic Fruchterman-Reingold force-directed layout, GPU edge canvas, and OKF typed node filtering with catalog hub toggle.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/graph.rs
tags:
  - graph
  - gpu
  - okf
  - visualization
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
  - id: graph-ui
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/graph.rs
    title: Fruchterman-Reingold layout, BFS hop filtering, and GPU canvas renderer
    last_modified: 2026-12-06
  - id: workspace-graph
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/workspace.rs
    title: build_markdown_graph node/edge extraction and Mermaid export
    last_modified: 2026-12-06
---

# Summary

Extracts every Markdown, Obsidian wikilink, and OKF root-relative edge in a workspace and renders an interactive force-directed knowledge graph natively on the GPU (`Ctrl+Shift+G`)[^graph-ui][^workspace-graph].

## Architecture

- **Graph Extraction (`build_markdown_graph`)**: Scans workspace `.md` files, prioritizes YAML frontmatter `title:` over generic `# Summary` headings, attaches OKF `concept_type`, `description`, `okf_role`, `status`, and `is_stale`, resolves links via [Link-Safe Vault & Bundle Model](/concepts/link-safe-vault-model.md), and computes inbound/outbound degrees plus orphan lists[^workspace-graph].
- **Deterministic Force Layout (`layout_from_report`)**: Indexes edges by both canonical `node.file` and fallback `node.id`, seeds positions on a golden-angle phyllotaxis spiral, and runs cooled Fruchterman-Reingold repulsion + spring attraction + central gravity[^graph-ui].
- **GPU Canvas & Interactive Controls**:
  - Paints crisp anti-aliased edge segments via GPUI `canvas` + `PathBuilder::stroke` with 1-hop hover focus highlighting and off-viewport culling[^graph-ui].
  - Supports drag-to-pan, scroll/button zoom (`25%–300%`), **Global / Local 1-Hop / Local 2-Hop** BFS scopes, **Hide Orphans**, live text search, and 1-click node navigation.
  - On OKF bundles, color-codes nodes by `concept_type`, displays an interactive **Type filter legend**, outlines stale/deprecated nodes, and offers **Hide Indexes / Indexes Hidden** (auto-enabled on dense concept graphs to eliminate `index.md` star-hub clutter)[^graph-ui].

## Related

- [Link-Safe Vault & Bundle Model](/concepts/link-safe-vault-model.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [CLI & Dual-Binary Console Launcher](/interfaces/cli-and-console-launcher.md)
