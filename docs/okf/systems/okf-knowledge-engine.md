---
type: System
title: OKF Knowledge Engine
description: Native Open Knowledge Format (OKF v0.1 and v0.2) bundle detection, YAML frontmatter parser, unified root-relative link resolver, Concept Cards, spec linter, and scaffolding.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
tags:
  - okf
  - knowledge-graph
  - validation
  - provenance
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
  - id: okf-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
    title: Complete zero-dependency OKF v0.1/v0.2 dialect module
    last_modified: 2026-12-06
  - id: viewer-okf
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/ui/viewer.rs
    title: render_okf_concept_card UI component
    last_modified: 2026-12-06
---

# Summary

Provides first-class native support for [OKF (okf.md)](https://okf.md/) bundles across both OKF v0.1 and OKF v0.2 with zero extra crate dependencies[^okf-rs].

## Engine Components

- **Bundle Detection (`detect_okf_bundle`, `find_okf_bundle_root`)**: Identifies directories containing root `index.md` plus `log.md` or subdirectory concept files with YAML `type:` frontmatter. Upward discovery walks up to 8 ancestors (stopping at `.git`) so opening a single nested `.md` file still enables full bundle resolution[^okf-rs].
- **v0.1 + v0.2 Frontmatter Parser (`parse_okf_frontmatter`)**: Parses flat v0.1 metadata (`type`, `title`, `description`, `resource`, `tags`, `timestamp`) and nested v0.2 structures (`status`, `stale_after`, `generated`, `verified`, `sources`), computing UTC freshness via Howard Hinnant's civil-date algorithm and advisory trust tiers (`HumanReviewed`, `MachineConfirmed`, `Unverified`) — see [OKF v0.1 & v0.2 Frontmatter Schema](/data/okf-frontmatter-schema.md)[^okf-rs].
- **Unified Link Resolver (`resolve_markdown_link_path`)**: Shared by click navigation, graph builder, backlinks, validator, and link-safe rename to resolve `/dir/concept.md` and bare concept IDs reliably on Windows[^okf-rs].
- **UI & Authoring Integration**: Renders the **OKF Concept Card** in View mode[^viewer-okf], pins the Explorer quick-jump bar (`OKF v0.1/v0.2`, `index.md`, `log.md`, `+ Concept`), powers `](/...` editor completion, and drives `vmd okf status|concepts|validate` + MCP `vmd_okf_bundle_overview` / `vmd_okf_query_concepts`.
- **Bundle Linter (`analyze_okf_bundle`)**: Validates root/area indexes, unindexed concepts, broken links, invalid status enums, expired `stale_after` dates, and `[^source-id]` <-> `sources:` citation consistency (including inline text citations when no bottom Markdown footnote definition is present)[^okf-rs].

## Related

- [Link-Safe Vault & Bundle Model](/concepts/link-safe-vault-model.md)
- [Vault Graph & Layout Engine](/systems/vault-graph-engine.md)
- [OKF v0.1 & v0.2 Frontmatter Schema](/data/okf-frontmatter-schema.md)
- [OKF Bundle Authoring & Maintenance](/processes/okf-bundle-maintenance.md)
