---
type: Dataset
title: External Dialect Plugin Manifest Schema
description: Declarative %APPDATA%/vmd/plugins/*.json manifest contract for opt-in local CLI diagram renderers (D2, PlantUML, Typst) using stdin/stdout SVG without shell interpolation.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/external.rs
tags:
  - plugins
  - json
  - diagrams
  - security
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
  - id: external-plugin-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/external.rs
    title: ExternalDialectManifest schema and direct Command execution runner
    last_modified: 2026-12-06
---

# Summary

Allows power users to extend VMD beyond its built-in pure-Rust backends by dropping declarative JSON manifests into `%APPDATA%\vmd\plugins\*.json` once `dialects.externalPlugins` is explicitly enabled[^external-plugin-rs].

## Manifest Format

```json
{
  "name": "d2",
  "languages": ["d2"],
  "command": "d2",
  "args": ["-", "-"],
  "output": "svg",
  "timeout_ms": 5000
}
```

- **Security Model**: Disabled by default (`dialects.externalPlugins: false`); invokes `command` directly via `std::process::Command` with zero shell interpolation and bounded execution timeout (`timeout_ms`)[^external-plugin-rs].
- **Theme Propagation**: Sets `VMD_THEME=dark` or `VMD_THEME=light` in the child process environment so external renderers can match Dark+/Light+ automatically.
- **Unified Output**: Returned SVG bytes pass directly into `rasterize_svg_to_png()` ([Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)) for zoom lightbox, SVG copy, PNG export, and `+ Review` anchoring[^external-plugin-rs].

## Related

- [Pure-Rust Rendering Pipeline](/concepts/pure-rust-rendering.md)
- [Mermaid & Visual Dialect Backends](/systems/mermaid-and-visual-dialects.md)
- [Live Settings Surface](/systems/settings-surface.md)
