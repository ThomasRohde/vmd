---
type: Process
title: OKF Bundle Authoring & Maintenance
description: Scaffolding concepts with + Concept, keeping root and area indexes aligned, tracking stale_after freshness, and gating updates with vmd okf validate --strict.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
tags:
  - okf
  - authoring
  - validation
  - maintenance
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
  - id: okf-scaffold
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
    title: create_okf_concept_file scaffolding and analyze_okf_bundle linter
    last_modified: 2026-12-06
---

# Summary

Establishes the repeatable workflow for evolving OKF knowledge bundles (both human-authored and scheduled agent-maintained bundles) without link drift or unindexed orphans[^okf-scaffold].

## Routine Maintenance Steps

1. **Scaffold New Concepts**: Click **`+ Concept`** in VMD's OKF Explorer bar (or right-click any folder -> **New OKF Concept…**) and enter `Title | Type`. VMD creates the slugified `.md` file with valid frontmatter and appends a link entry to that area's `index.md` automatically[^okf-scaffold].
2. **Cross-Link with Autocomplete**: Type `](/` inside the editor to trigger native LSP completion of `/area/concept.md` paths ([Editor Ergonomics, LSP & Clipboard Imaging](/systems/editor-ergonomics-and-lsp.md)), or right-click any file in Explorer -> **Copy OKF Link (`/dir/file.md`)**.
3. **Rename Safely**: Rename concepts with `F2` or `vmd rename` — VMD rewrites all incoming links while preserving leading-`/` OKF syntax ([Link-Safe Vault & Bundle Model](/concepts/link-safe-vault-model.md)).
4. **Refresh Freshness & Log**: Query expired entries via `vmd okf concepts <bundle> --stale --json`, update `timestamp` / `stale_after` / `verified`, append a newest-first date entry to `log.md`, and run `vmd okf validate <bundle> --strict`[^okf-scaffold].

## Related

- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [OKF v0.1 & v0.2 Frontmatter Schema](/data/okf-frontmatter-schema.md)
- [Local Build, Test & Validation Workflow](/processes/local-build-and-testing.md)
- [Vault Graph & Layout Engine](/systems/vault-graph-engine.md)
