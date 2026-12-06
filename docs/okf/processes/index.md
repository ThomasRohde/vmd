# Processes

## Entries

* [Local Build, Test & Validation Workflow](local-build-and-testing.md) - Fast incremental Rust builds (warm `target/`), 54-test suite, `vmd validate`, and strict OKF bundle checks.
* [Windows Installer Packaging Workflow](windows-installer-packaging.md) - End-to-end release binary compilation, shell DLL bundling, NSIS packaging, `dist/` cleanup, and UTF-8 no-BOM checksums.
* [CI, Release & GitHub Pages Automation](release-and-ci-automation.md) - GitHub Actions pipelines for Windows CI, SemVer tag-driven releases, and automatic Astro manual deployment.
* [Human-to-Agent Review Workflow](human-agent-review-workflow.md) - Anchoring out-of-band `+ Review` annotations, copying structured prompts, and resolving feedback via CLI or MCP.
* [OKF Bundle Authoring & Maintenance](okf-bundle-maintenance.md) - Scaffolding concepts, keeping area indexes current, tracking `stale_after` freshness, and gating updates with `vmd okf validate`.
