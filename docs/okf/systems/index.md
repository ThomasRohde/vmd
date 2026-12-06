# Systems

## Entries

* [Markdown Parser & AST Engine](markdown-parser-ast.md) - `pulldown-cmark` SIMD parser, frontmatter extractor, inline math/wikilink scanner, GFM task toggling, and syntax highlighter.
* [GPUI Shell & Interactive Viewer](gpui-shell-and-viewer.md) - Main `VmdApp` state machine, View/Split/Edit surfaces, TitleBar non-client click handling, tabs, sidebar, palette, and lightbox.
* [Vault Graph & Layout Engine](vault-graph-engine.md) - Workspace link graph builder, deterministic Fruchterman-Reingold force layout, GPU edge canvas, and OKF typed node filtering.
* [Mermaid & Visual Dialect Backends](mermaid-and-visual-dialects.md) - Pure-Rust `merman`, `latex-rust` (STIX Two Math), `graphviz-pure` (8 engines), shared SVG-to-PNG rasterizer, and external CLI plugins.
* [Obsidian PKM & Vault Operations Engine](obsidian-pkm-engine.md) - `VaultIndex`, wikilinks, cycle-safe embeds, backlinks, unlinked mentions, hierarchical tags, Daily Notes, Templates, and link-safe rename.
* [OKF Knowledge Engine](okf-knowledge-engine.md) - Native OKF v0.1/v0.2 bundle detection, frontmatter parser, unified root-relative link resolver, Concept Cards, linter, and scaffolding.
* [Editor Ergonomics, LSP & Clipboard Imaging](editor-ergonomics-and-lsp.md) - Native `VmdCompletionProvider` (`[[`, `[[Note#`, `#tag`, `](/`), editor formatting hotkeys, smart list continuation, and Win32 PNG/DIB paste.
* [Single-Instance IPC & System Tray](single-instance-ipc-and-tray.md) - Localhost TCP JSON IPC protocol for `<2ms` wakeup and `vmd present`, plus lazy Win32 System Tray and Pin Always-on-Top.
* [Windows 11 Shell Extension](windows-shell-extension.md) - Zero-dependency pure-Rust `IExplorerCommand` COM DLL, Sparse MSIX package manifest, and `HKCU` fallback registration.
* [SHA-256 Verified Auto-Updater](auto-updater.md) - GitHub Releases version polling, pure-Rust FIPS 180-4 SHA-256 verification against `SHA256SUMS.txt`, and detached silent upgrade relaunch.
* [Live Settings Surface](settings-surface.md) - VS Code-style searchable Settings overlay covering 36 live preferences, modified tracking, one-click resets, and MCP config export.
