---
type: Interface
title: Astro Documentation Manual Site
description: 7-chapter static Astro documentation manual hosted on GitHub Pages at thomasrohde.github.io/vmd with interactive HiDPI screenshots, zoom lightbox, and Dark+/Light+ toggle.
resource: https://thomasrohde.github.io/vmd/
tags:
  - astro
  - docs
  - github-pages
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
  - id: astro-config
    resource: https://github.com/ThomasRohde/vmd/blob/master/site/astro.config.mjs
    title: Astro static site configuration for GitHub Pages /vmd base path
    last_modified: 2026-12-06
  - id: pages-yml
    resource: https://github.com/ThomasRohde/vmd/blob/master/.github/workflows/pages.yml
    title: GitHub Actions workflow deploying site/dist to GitHub Pages
    last_modified: 2026-12-06
---

# Summary

Hosts VMD's public interactive user manual at `https://thomasrohde.github.io/vmd/`, built as a zero-bloat static Astro 5 site in `site/` and deployed automatically by GitHub Actions[^astro-config][^pages-yml].

## Structure & Features

- **7 Static Chapters**: Overview (with 7-tab interactive HiDPI GPU screenshot stage), Getting Started, Reading/Editing/PKM, Multi-Dialect Engine, OKF Guide, CLI & MCP Reference, and Searchable Shortcuts & Settings[^astro-config].
- **Design & UX**: Studio Graphite Dark default with 1-click Light+ paper toggle, Plus Jakarta Sans + JetBrains Mono typography, full-window screenshot zoom lightbox, 1-click code-block copy buttons, authentic `M↓` VMD logo (`site/public/favicon.svg`), and responsive mobile drawer.
- **Verbatim Code Hygiene**: Code snippets containing Windows backslashes (`C:\path\to\bundle`) or LaTeX (`\frac`, `\int`) use `String.raw` template literals so characters are never escaped during Astro compilation.

## Related

- [CI, Release & GitHub Pages Automation](/processes/release-and-ci-automation.md)
- [Keyboard Shortcuts & Key Contexts](/interfaces/keyboard-shortcuts-contract.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
