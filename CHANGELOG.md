# Changelog

All notable changes to **VMD** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Versioning Regime

VMD follows **Semantic Versioning (`MAJOR.MINOR.PATCH`)** with Git tags prefixed with `v` (e.g. `v0.1.0`):

- **MAJOR (`X.0.0`)**: Breaking CLI JSON schema changes, config/settings format migrations, or major architectural milestones.
- **MINOR (`0.Y.0`)**: New user-facing features, Markdown dialects, diagram engines, CLI subcommands, or settings options (backward compatible).
- **PATCH (`0.1.Z`)**: Bug fixes, rendering polish, performance improvements, and installer tweaks.
- **Pre-releases (`X.Y.Z-rc.N` / `X.Y.Z-beta.N`)**: Marked automatically as GitHub Pre-releases by the release workflow.

`Cargo.toml` is the single source of truth for the version. Pushing a matching `vX.Y.Z` tag triggers `.github/workflows/release.yml`, which builds `vmd.exe`, `vmd-cli.exe`, `VMD-Setup-X.Y.Z-x64.exe`, and `SHA256SUMS.txt` and publishes the GitHub Release automatically.

---

## [Unreleased]

---

## [0.1.0] - 2026-12-05

Initial public release of **VMD** — an ultra-fast native Markdown viewer, editor, and agent-friendly CLI built with Rust, GPUI, GPUI Kit, and pure-Rust Mermaid (`merman`).

### Added

- **Cold-Open Fast Path**:
  - Cold-opening a single `.md` file renders immediately in **View** mode with `pulldown-cmark` SIMD parsing, collapsed Explorer (zero startup directory scanning), lazily created Tree-sitter `EditorState`, and off-thread diagram rendering.
  - Session persistence (`%APPDATA%\vmd\session.json`) restores open tabs, view modes, active Explorer folder, sidebar state, theme, and window geometry when relaunching VMD without file arguments.
- **CommonMark + GFM + Pure-Rust Mermaid**:
  - YAML frontmatter metadata card, GitHub Alerts (`NOTE`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`), aligned GFM tables, footnotes, strikethrough, links, and clickable task list checkboxes.
  - Tree-sitter syntax-highlighted fenced code blocks with one-click Copy.
  - Pure-Rust Mermaid rendering powered by `merman` (zero Node.js, Chromium, or external CLIs) at configurable HiDPI scale (`1.0x`–`3.0x`), 6 native theme presets (`Studio`, `Tokyo`, `Prism`, `Gruvbox`, `Paper`, `High Contrast`), content-hash caching, Source/Diagram toggle, and error diagnostics.
  - Extensible `DiagramBackend` trait ready for additional diagram dialects.
- **VS Code-Inspired Interface**:
  - Custom integrated Dark+ and Light+ `TitleBar` matching the active theme with native Windows controls.
  - Far-left Activity Bar (Explorer, Document Outline/TOC, Open File, Open Folder, Theme toggle, Settings).
  - Resizable Explorer with `.md` filter, lazy folder expansion, and persistent **Recent Folders** & **Recent Files** caches with one-click `×` removal.
  - Multi-tab bar with **View | Split | Edit** switcher, synchronized Split scrolling, dirty indicator, Reload, and Save.
  - Comprehensive **VS Code-style Settings UI** (`Ctrl+,` or gear icon) with live search, 6 categories, 21 live-applying settings persisted to `%APPDATA%\vmd\settings.json`, modified indicators, per-setting/global reset, and `Open settings.json`.
  - Debounced **Auto-Save** (enabled by default, configurable delay, status bar toggle, guaranteed flush on close/tray).
  - **`Esc` Minimizes to Windows System Tray** (`src/tray.rs`) with native tray icon, left-click restore, and right-click Show/Quit menu.
  - Tooltips with keyboard shortcut hints across all interactive controls.
- **Agent & Automation CLI (`vmd` / `vmd-cli`)**:
  - Headless subcommands supporting `--json` and `-` stdin: `inspect`, `outline`, `section`, `validate`, `render-diagram`, `tasks`, `query`, `history`, `settings`, `help --json`, `version --json`.
  - GUI launch flags: `--mode`, `--theme`, `--sidebar`, `--no-restore`, `--settings`.
- **Windows Per-User Installer (`VMD-Setup-0.1.0-x64.exe`)**:
  - NSIS Modern UI 2 per-user installer (`%LOCALAPPDATA%\Programs\VMD`, zero UAC).
  - Optional `.md`/`.markdown`/`.mdown`/`.mkd`/`.mdx` file associations, Windows Explorer right-click menu ("Open with VMD"), User `PATH` CLI launcher (`bin\vmd.exe`), Start Menu & Desktop shortcuts, and Apps & Features uninstaller.
  - Automated GitHub Actions CI & tag-triggered Release pipeline.
