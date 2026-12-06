---
type: System
title: Editor Ergonomics, LSP & Clipboard Imaging
description: Native gpui-kit CompletionProvider for [[wikilinks]], [[Note#headings]], #tags, and OKF ](/ paths, plus Markdown formatting hotkeys, smart list enter, and Win32 PNG/DIB paste.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/editor_tools.rs
tags:
  - editor
  - lsp
  - autocomplete
  - clipboard
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:13:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:13:00Z
sources:
  - id: editor-tools-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/editor_tools.rs
    title: VmdCompletionProvider, trigger detection, formatting helpers, and smart enter
    last_modified: 2026-12-06
  - id: clipboard-img-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/clipboard_img.rs
    title: Zero-dependency Win32 PNG and CF_DIB clipboard screenshot encoder
    last_modified: 2026-12-06
---

# Summary

Upgrades the Tree-sitter Markdown editor with IDE-grade caret completion, Markdown formatting shortcuts, list continuation, and native Windows screenshot pasting[^editor-tools-rs][^clipboard-img-rs].

## Components

- **Native Caret Autocomplete (`VmdCompletionProvider`)**: Reads an `Arc<RwLock<CompletionSnapshot>>` refreshed off-thread whenever the vault updates, triggering on four contexts (`detect_completion_trigger`)[^editor-tools-rs]:
  - `[[query` -> vault note completions (`TriggerKind::Wikilink`).
  - `[[Note#heading` -> live heading completions from the target note (`TriggerKind::WikilinkHeading`).
  - `#tag` -> hierarchical vault tag completions (`TriggerKind::Tag`, skipping ATX `# ` headings).
  - `](/path` -> OKF bundle-root-relative path completions annotated with `[Type] Title — Description` (`TriggerKind::OkfPath`).
- **Formatting & Smart Enter**: Editor-scoped (`VmdEditor`) hotkeys wrap/unwrap bold (`Ctrl+B`), italic (`Ctrl+I`), links (`Ctrl+K`), inline code (`Ctrl+Shift+K`), and line task checkboxes (`Ctrl+Shift+X`), while `compute_smart_enter()` continues bullet, numbered, and checkbox lists cleanly[^editor-tools-rs].
- **Clipboard PNG / DIB Paste (`src/clipboard_img.rs`)**: Intercepts `Ctrl+V` when the Windows clipboard holds an image (`PNG` or `CF_DIB` from Win+Shift+S / browsers), decodes 24-bit and 32-bit bottom-up/top-down DIBs to PNG via `image`, writes `<note_dir>/assets/pasted-YYYYMMDD-HHMMSS.png`, and inserts portable `![](assets/...)` or Obsidian `![[...]]` syntax[^clipboard-img-rs].

## Related

- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [Obsidian PKM & Vault Operations Engine](/systems/obsidian-pkm-engine.md)
- [Keyboard Shortcuts & Key Contexts](/interfaces/keyboard-shortcuts-contract.md)
