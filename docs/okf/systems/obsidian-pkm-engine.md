---
type: System
title: Obsidian PKM & Vault Operations Engine
description: VaultIndex wikilink resolution, cycle-safe note embeds, backlinks, unlinked mentions, hierarchical tag trees, Daily Notes, Templates, and link-safe rename.
resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/obsidian.rs
tags:
  - obsidian
  - pkm
  - backlinks
  - templates
  - daily-notes
timestamp: 2026-12-06
status: stable
stale_after: 2027-06-01
generated:
  by: machine:antigravity
  at: 2026-12-06T12:12:00Z
verified:
  - by: human:thomas
    at: 2026-12-06T12:12:00Z
sources:
  - id: obsidian-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/dialects/obsidian.rs
    title: VaultIndex, backlinks, unlinked mentions, and hierarchical vault tags
    last_modified: 2026-12-06
  - id: vault-ops-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/vault_ops.rs
    title: File CRUD, Recycle Bin deletion, link-safe rename, Daily Notes, and Templates
    last_modified: 2026-12-06
---

# Summary

Delivers full local-first PKM workflows compatible with Obsidian vaults while keeping zero background daemon or Electron overhead[^obsidian-rs][^vault-ops-rs].

## Core Capabilities

- **Vault Resolution & Backlinks (`src/dialects/obsidian.rs`)**: `VaultIndex` maps note stems and relative paths for `[[Note]]`, `[[Note|Alias]]`, `[[Note#Heading]]`, and `![[embeds]]`. `collect_backlinks()` discovers incoming wikilinks, embeds, standard relative links, and OKF `/dir/file.md` links with exact line numbers and snippets[^obsidian-rs].
- **Unlinked Mentions & Hierarchical Tags**: Scans the vault outside code blocks and existing links for whole-word matches of the active note's title or YAML `aliases:` (with 1-click `Link` conversion) and builds an expandable nested `#topic/subtopic` tag tree from both body tags and YAML `tags:`[^obsidian-rs].
- **Vault CRUD & Link-Safe Rename (`src/vault_ops.rs`)**: Validates relative names against path traversal, moves deleted files to the Windows Recycle Bin (`SHFileOperationW` + `FOF_ALLOWUNDO`), and rewrites all incoming wikilinks, relative links, and OKF root-relative links on rename (`F2`, `vmd rename`, MCP `vmd_rename_note`)[^vault-ops-rs].
- **Daily Notes & Templates**: `open_or_create_daily_note()` (`Ctrl+Shift+D`) opens `<vault>/<Daily>/YYYY-MM-DD.md` using Windows `GetLocalTime`, expanding `<Templates>/Daily.md` variables (`{{date}}`, `{{time}}`, `{{datetime}}`, `{{title}}`, `{{weekday}}`)[^vault-ops-rs].

## Related

- [Link-Safe Vault & Bundle Model](/concepts/link-safe-vault-model.md)
- [OKF Knowledge Engine](/systems/okf-knowledge-engine.md)
- [Editor Ergonomics, LSP & Clipboard Imaging](/systems/editor-ergonomics-and-lsp.md)
- [Reviews, History, Bookmarks & Navigation Stores](/data/review-and-history-stores.md)
