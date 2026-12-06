---
type: Architecture
title: Link-Safe Vault & Bundle Model
description: Unifies Obsidian wikilinks, standard relative Markdown links, and OKF leading-slash root-relative links across click navigation, backlinks, graphs, validation, and rename.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
tags:
  - links
  - okf
  - obsidian
  - refactoring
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
  - id: okf-resolver
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
    title: Unified resolve_markdown_link_path implementation
    last_modified: 2026-12-06
  - id: vault-ops
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/vault_ops.rs
    title: Link-safe vault rename and link rewriter
    last_modified: 2026-12-06
---

# Summary

VMD treats Markdown folders, Obsidian vaults, and OKF bundles through one consistent link model so navigation, graph topology, backlinks, linting, and refactoring never drift apart[^okf-resolver].

## Resolution Rules

- **Leading-Slash Root-Relative Links (`/dir/concept.md`)**: Stripped of their leading `/` and resolved against the enclosing OKF bundle root (discovered via upward `find_okf_bundle_root()`) or workspace root — avoiding Windows `Path::join` replacing the drive root[^okf-resolver].
- **Bare OKF Concept IDs (`/systems/okf-engine`)**: Extensionless targets automatically fall back to `<path>.md` when that file exists on disk[^okf-resolver].
- **Standard Relative Links (`../other.md#heading`)**: Resolved lexically against the referring file's parent directory, preserving `#anchor`, `#L123`, and `%20` decoding.
- **Obsidian Wikilinks (`[[Note|Alias]]`, `![[Note#Heading]]`)**: Resolved via `VaultIndex` stem/path matching in [Obsidian PKM & Vault Operations Engine](/systems/obsidian-pkm-engine.md).
- **Style-Preserving Rename**: `rename_with_link_update()` rewrites all four link forms across the workspace while skipping fenced and inline code spans, preserving `/dir/new.md` leading-slash format for OKF links[^vault-ops].

## Related

- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [Obsidian PKM & Vault Operations Engine](/systems/obsidian-pkm-engine.md)
- [Vault Graph & Layout Engine](/systems/vault-graph-engine.md)
- [Editor Ergonomics, LSP & Clipboard Imaging](/systems/editor-ergonomics-and-lsp.md)
