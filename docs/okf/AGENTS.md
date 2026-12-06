# Agent Guide for the VMD OKF Bundle

This directory (`docs/okf/`) is an **Open Knowledge Format (OKF v0.2)** bundle documenting the VMD application.

## How Agents Should Consume This Bundle

1. **Start with progressive disclosure** — inspect `docs/okf/index.md` or call `vmd_okf_bundle_overview` / `vmd_okf_query_concepts` (or `vmd okf concepts docs/okf --json`) before reading full concept files.
2. **Follow leading-`/` root-relative links** — paths like `/systems/okf-knowledge-engine.md` resolve relative to `docs/okf/`.
3. **Check `sources:` and `stale_after`** — every concept cites exact source paths in `src/`, `shell-ext/`, `installer/`, or `.github/workflows/`; verify live source files before relying on line numbers after large refactors.

## Maintenance Contract

- Every concept note in `concepts/`, `systems/`, `interfaces/`, `processes/`, or `data/` must include valid OKF YAML frontmatter (`type`, `title`, `description`, `tags`, `timestamp`, `status`) and be listed in its area `index.md`.
- Every declared entry in `sources:` must be cited in the body using `[^source-id]`.
- Run `vmd okf validate docs/okf --strict` after edits and append a newest-first date entry to `docs/okf/log.md`.
