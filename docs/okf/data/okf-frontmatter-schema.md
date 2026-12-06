---
type: Dataset
title: OKF v0.1 & v0.2 Frontmatter Schema
description: Complete YAML metadata reference supported by VMD's OKF engine, including status lifecycle, stale_after UTC freshness checks, trust tier derivation, and sources citations.
resource: https://okf.md/
tags:
  - okf
  - yaml
  - schema
  - provenance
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
  - id: okf-parser
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/okf.rs
    title: OkfConceptMeta schema and parse_okf_frontmatter_at implementation
    last_modified: 2026-12-06
---

# Summary

Documents every YAML frontmatter key recognized by [OKF Knowledge Engine](/systems/okf-knowledge-engine.md) across both OKF v0.1 and OKF v0.2[^okf-parser].

## Field Contract

- **v0.1 Core Fields**:
  - `type` (required on non-reserved concepts): Free-text category (e.g., `Architecture`, `System`, `Interface`, `Process`, `Dataset`, `User Preference`) driving color-coded badges and GPU Graph nodes.
  - `title`, `description`: Rendered on the OKF Concept Card and preferred over `# Summary` for graph labels and tooltips.
  - `resource`, `tags` (inline `[a, b]` or block list), `timestamp` (`YYYY-MM-DD` or RFC 3339).
- **v0.2 Lifecycle, Freshness & Provenance Fields**:
  - `status`: `draft` | `stable` (default) | `deprecated`.
  - `stale_after`: ISO-8601 / RFC 3339 date compared against current UTC date; expired entries trigger amber **Stale** pills, graph rings, and `okf-stale-concept` warnings.
  - `generated: { by, at }` and `verified: [{ by, at }]`: Derive advisory trust tiers — any `human:*` verifier yields `human-reviewed`; non-human verifier yields `machine-confirmed`; `generated` without `verified` yields `unverified`[^okf-parser].
  - `sources: [{ id, resource, title, last_modified }]`: Rendered as clickable citation rows and cross-checked against body `[^id]` citations during `vmd okf validate`[^okf-parser].

## Related

- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [OKF Bundle Authoring & Maintenance](/processes/okf-bundle-maintenance.md)
- [Vault Graph & Layout Engine](/systems/vault-graph-engine.md)
