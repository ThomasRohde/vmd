---
type: Interface
title: CLI & Dual-Binary Console Launcher
description: Thin synchronous Windows console launcher (vmd-cli / bin/vmd.exe) and all 23 headless --json CLI subcommands with deterministic exit codes.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/cli.rs
tags:
  - cli
  - launcher
  - json
  - windows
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
  - id: cli-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/cli.rs
    title: Headless subcommand router, JSON serializers, and GUI launch option parser
    last_modified: 2026-12-06
  - id: vmd-cli-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/bin/vmd_cli.rs
    title: Thin Windows console wrapper separating synchronous CLI from detached GUI launches
    last_modified: 2026-12-06
---

# Summary

VMD ships two executables so Windows terminals never suffer GUI-subsystem stdout loss or blocking terminal hangs[^vmd-cli-rs][^cli-rs].

## Dual-Binary Launcher (`bin\vmd.exe` -> `vmd.exe`)

- **`vmd.exe` (Windows GUI subsystem)**: Avoids flashing a console window when launched from Explorer or Start Menu; attaches to parent console only when invoked with a headless subcommand[^cli-rs].
- **`vmd-cli.exe` (installed as `<VMD>\bin\vmd.exe` on User `PATH`)**: Checks `is_headless_cli(&args)` — for headless commands (`mcp`, `okf`, `validate`, `graph`, `backlinks`, `rename`, `inspect`, `section`, etc.) it runs `..\vmd.exe` synchronously with inherited stdio and propagates the exact exit code (`0` = ok, `1` = validation/runtime error, `2` = usage error); for GUI launches (`vmd README.md`, `vmd docs\okf`) it spawns `..\vmd.exe` detached and returns immediately[^vmd-cli-rs].

## Headless Subcommands (23 Total)

`help`, `version`, `mcp`, `mcp-config`, `present`, `status`, `review`, `inspect`, `outline`, `section`, `frontmatter`, `validate`, `render-diagram`, `tasks`, `search`, `graph`, `backlinks`, `rename`, `okf`, `context`, `query`, `history`, `settings`, `update`, `context-menu`[^cli-rs].

## Related

- [Cold-Open & Frame-1 Architecture](/concepts/cold-open-architecture.md)
- [MCP Stdio Server Contract](/interfaces/mcp-stdio-server.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [Local Build, Test & Validation Workflow](/processes/local-build-and-testing.md)
