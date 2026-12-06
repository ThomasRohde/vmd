# VMD Application Knowledge Bundle

This Open Knowledge Format (OKF v0.2) bundle is the authoritative, inspectable, human- and agent-readable architecture and operations manual for **VMD** (`v1.0.0`) — an ultra-fast GPU-accelerated native Markdown viewer, editor, PKM vault workbench, OKF knowledge engine, headless CLI, and embedded MCP server built in Rust, GPUI, and GPUI Kit.

Open this folder directly in VMD (`vmd docs/okf`) to browse clickable links, inspect OKF v0.2 provenance and trust cards, and visualize the full architecture graph with `Ctrl+Shift+G`.

## Start Here

- [Cold-Open & Frame-1 Architecture](/concepts/cold-open-architecture.md) explains how VMD opens `.md` files in under a second and wakes warm instances in `<2ms`.
- [Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md) documents the zero-runtime Markdown, Mermaid, LaTeX Math, and Graphviz DOT engine.
- [Bidirectional Agent Sidecar Model](/concepts/bidirectional-agent-sidecar.md) defines live file watching, Follow Agent, diff gutters, reviews, and MCP coordination.
- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md) maps `src/app.rs` and every GPU UI surface in `src/ui/`.
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md) documents VMD's native OKF v0.1 and v0.2 dialect implementation.
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md) documents all 16 embedded MCP tools and 2 live resources.

## Concept Areas

- [Concepts](/concepts/index.md): core architectural invariants, design principles, and protocols (6 concepts).
- [Systems](/systems/index.md): runtime subsystems across parsing, GPUI UI, dialects, PKM, OKF, IPC, shell integration, and updates (11 concepts).
- [Interfaces](/interfaces/index.md): CLI subcommands, MCP server protocol, keyboard shortcut contracts, and the Astro Pages manual (4 concepts).
- [Processes](/processes/index.md): local build/test workflows, NSIS installer packaging, CI/CD release pipelines, and OKF maintenance (5 concepts).
- [Data](/data/index.md): persistent JSON stores, OKF v0.1/v0.2 frontmatter schema, and external plugin manifest contracts (4 concepts).

## Freshness & Validation

All 30 concepts are verified against VMD `v1.0.0` (commit `5e2cd93` + Windows titlebar click fix in `src/app.rs`). Validate this bundle anytime with:

```powershell
vmd okf status docs\okf
vmd okf validate docs\okf --strict
```
