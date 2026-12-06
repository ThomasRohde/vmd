---
type: System
title: Markdown Parser & AST Engine
description: pulldown-cmark SIMD parser, YAML frontmatter extractor, inline LaTeX/wikilink/tag scanner, foldable alert parser, task toggler, and syntax highlighter.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/markdown/parser.rs
tags:
  - markdown
  - ast
  - pulldown-cmark
  - parser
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
  - id: md-ast
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/markdown/ast.rs
    title: MarkdownDocument, BlockKind, Inline, Frontmatter, and AlertKind AST
    last_modified: 2026-12-06
  - id: md-parser
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/markdown/parser.rs
    title: SIMD Markdown parser with dialect extensions and source-range tracking
    last_modified: 2026-12-06
  - id: md-highlight
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/markdown/highlight.rs
    title: Fast keyword and token highlighter for rendered code blocks
    last_modified: 2026-12-06
---

# Summary

Transforms raw UTF-8 Markdown into a rich `MarkdownDocument` AST preserving exact byte `source_range` spans for every block, heading, and task item[^md-ast][^md-parser].

## Key Responsibilities

- **Frontmatter Extraction**: Strips leading `---` YAML blocks into `Frontmatter { entries, raw }` so flat properties render in the Properties editor while nested v0.2 OKF structures remain intact in `raw` for [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)[^md-ast].
- **Dialect-Aware Parsing (`DialectOptions`)**:
  - Classifies fenced code blocks into `DiagramDialect::Mermaid`, `GraphvizDot(engine)`, `LatexMath`, or `Custom(plugin)` with deterministic content hashes for [Mermaid & Visual Dialect Backends](/systems/mermaid-and-visual-dialects.md)[^md-parser].
  - Parses GitHub alerts and extended foldable Obsidian callouts (`> [!tip]- Custom Title`) into `BlockKind::Alert`[^md-ast].
  - Splits text runs for inline `$...$` LaTeX (ignoring currency like `$5 and $10`), `[[wikilinks]]`, `![[embeds]]`, and `#tags`[^md-parser].
- **Surgical Source Mutations**: `toggle_task_checkbox_in_source()` flips `- [ ]` / `- [x]` directly by byte span without reformatting surrounding Markdown, and `highlight.rs` colorizes code fences in View mode[^md-highlight].

## Related

- [Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)
- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [Mermaid & Visual Dialect Backends](/systems/mermaid-and-visual-dialects.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
