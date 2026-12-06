---
type: Interface
title: Keyboard Shortcuts & Key Contexts
description: Complete VmdWorkspace and VmdEditor keybinding contract governing navigation, sidecar controls, PKM workflows, and editor-scoped formatting hotkeys.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/app.rs
tags:
  - shortcuts
  - keybindings
  - ux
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
  - id: app-keys
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/app.rs
    title: KeyBinding registration for VmdWorkspace and VmdEditor contexts
    last_modified: 2026-12-06
---

# Summary

VMD separates global workspace navigation bindings (`VmdWorkspace`) from editor formatting bindings (`VmdEditor`) so keys like `Ctrl+B` toggle the primary sidebar in View mode and format **bold** text when editing[^app-keys].

## Primary Bindings

- **Navigation & Views**: `Ctrl+P` (Quick Open), `Ctrl+Shift+P` / `F1` (Command Palette), `Alt+Left` / `Alt+Right` (Back/Forward), `Ctrl+Shift+G` (GPU Vault Graph), `Ctrl+D` (Bookmark), `Ctrl+1/2/3` (View/Split/Edit), `Ctrl+,` (Settings).
- **Sidecar & Reviews**: `Ctrl+Shift+L` (Follow Agent), `Ctrl+Shift+A` (Pin Always-on-Top), `Ctrl+Shift+R` (Copy Review Prompt), `Ctrl+Shift+C` (Copy `@Context`), `Esc` (close overlay or minimize to tray).
- **Vault PKM**: `Ctrl+Shift+N` (New Note), `F2` (Link-Safe Rename), `Ctrl+Shift+D` (Daily Note), `Ctrl+Shift+I` (Templates Picker), `Ctrl+Shift+F` (Workspace Search).
- **Editor (`VmdEditor` context)**: `Ctrl+Space` (LSP Autocomplete for `[[`, `#tag`, `](/`), `Ctrl+B` (Bold), `Ctrl+I` (Italic), `Ctrl+K` (Link), `Ctrl+Shift+K` (Inline Code), `Ctrl+Shift+X` (Toggle Task), `Ctrl+V` / `Ctrl+Shift+V` (Clipboard PNG Paste)[^app-keys].

## Related

- [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md)
- [Editor Ergonomics, LSP & Clipboard Imaging](/systems/editor-ergonomics-and-lsp.md)
- [Astro Documentation Manual Site](/interfaces/astro-manual-site.md)
