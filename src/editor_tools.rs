//! Markdown writing ergonomics & native LSP-backed Obsidian autocomplete (`[[`, `[[Note#`, `#tag`).

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::Result;
use gpui_kit::component::input::{CompletionProvider, Rope};
use gpui_kit::{App, Task, Window};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Position, Range as LspRange, TextEdit,
};

use crate::cli::heading_slug;
use crate::dialects::obsidian::{VaultIndex, VaultTagRow};
use crate::markdown::{ColumnAlign, Inline, Table, parse_markdown};

/// Lightweight snapshot shared between `VmdApp` and every editor's `VmdCompletionProvider`.
#[derive(Debug, Clone, Default)]
pub struct CompletionSnapshot {
    /// `(stem, rel_display, abs_path)` for all Markdown notes in the vault.
    pub notes: Vec<(String, String, PathBuf)>,
    /// `(full_tag, file_count)` for all vault tags.
    pub tags: Vec<(String, usize)>,
    /// OKF bundle-root-relative completion candidates (`/systems/denon-desktop.md`, etc.).
    pub okf_entries: Vec<crate::dialects::okf::OkfCompletionEntry>,
}

impl CompletionSnapshot {
    pub fn from_vault(index: Option<&VaultIndex>, tags: &[VaultTagRow]) -> Self {
        let mut notes = Vec::new();
        if let Some(idx) = index {
            for file in &idx.files {
                if !crate::state::explorer::is_markdown_path(file) {
                    continue;
                }
                let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let rel = file
                    .strip_prefix(&idx.root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| {
                        file.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| file.to_string_lossy().to_string())
                    });
                notes.push((stem.to_string(), rel, file.clone()));
            }
        }
        let tag_items = tags
            .iter()
            .map(|t| (t.full_tag.clone(), t.file_count))
            .collect();
        Self {
            notes,
            tags: tag_items,
            okf_entries: Vec::new(),
        }
    }
}

/// Native `gpui-kit` `CompletionProvider` powering Obsidian `[[wikilink]]`, `[[note#heading]]`,
/// and `#tag` autocomplete directly at the editor caret.
pub struct VmdCompletionProvider {
    pub snapshot: Arc<RwLock<CompletionSnapshot>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TriggerKind {
    /// Inside `[[query` (replace_start is byte offset right after `[[`).
    Wikilink {
        replace_start: usize,
        query: String,
        needs_closing_brackets: bool,
    },
    /// Inside `[[Note#heading_query` or `[[#heading_query` (replace_start is byte offset right after `#`).
    WikilinkHeading {
        replace_start: usize,
        note_target: String,
        query: String,
        needs_closing_brackets: bool,
    },
    /// `#tag_query` at start-of-line or after whitespace (replace_start is byte offset right after `#`).
    Tag {
        replace_start: usize,
        query: String,
    },
    /// OKF bundle-root-relative Markdown link target inside `](/query` (replace_start is byte offset of `/`).
    OkfPath {
        replace_start: usize,
        query: String,
        needs_closing_paren: bool,
    },
    /// Floating `/` Slash Command menu at start-of-line or after whitespace (`replace_start` is byte offset of `/`).
    SlashCommand {
        replace_start: usize,
        query: String,
    },
}

/// Detects whether the cursor at `offset` (in `text`) is inside a `[[wikilink]]`, `[[note#heading]]`,
/// or `#tag` completion context.
pub fn detect_completion_trigger(text: &str, offset: usize) -> Option<TriggerKind> {
    let clamped = offset.min(text.len());
    let before = &text[..clamped];
    let after = &text[clamped..];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line_before = &before[line_start..];

    // 1. Check for an unclosed `[[` on the current line
    if let Some(rel_open) = line_before.rfind("[[") {
        let after_open = &line_before[rel_open + 2..];
        if !after_open.contains("]]") && !after_open.contains('|') {
            let needs_closing_brackets = !after.starts_with("]]");
            if let Some(rel_hash) = after_open.find('#') {
                let note_target = after_open[..rel_hash].trim().to_string();
                let query = after_open[rel_hash + 1..].to_string();
                let replace_start = line_start + rel_open + 2 + rel_hash + 1;
                return Some(TriggerKind::WikilinkHeading {
                    replace_start,
                    note_target,
                    query,
                    needs_closing_brackets,
                });
            }
            let replace_start = line_start + rel_open + 2;
            return Some(TriggerKind::Wikilink {
                replace_start,
                query: after_open.to_string(),
                needs_closing_brackets,
            });
        }
    }

    // 2. Check for an unclosed Markdown link `](/query` for OKF bundle-root-relative completion
    if let Some(rel_link) = line_before.rfind("](/") {
        let after_paren = &line_before[rel_link + 2..]; // starts with `/`
        if !after_paren.contains(')') && !after_paren.contains(char::is_whitespace) {
            let needs_closing_paren = !after.starts_with(')');
            return Some(TriggerKind::OkfPath {
                replace_start: line_start + rel_link + 2,
                query: after_paren.to_string(),
                needs_closing_paren,
            });
        }
    }

    // 3. Check for `#tag` at start-of-line or preceded by whitespace/punctuation (excluding Markdown headings `# `)
    if let Some(rel_hash) = line_before.rfind('#') {
        let valid_boundary = if rel_hash == 0 {
            true
        } else {
            let prev = line_before[..rel_hash].chars().next_back().unwrap_or(' ');
            prev.is_whitespace() || matches!(prev, '(' | '[' | ',' | ':')
        };
        let after_hash = &line_before[rel_hash + 1..];
        let valid_tag_chars = after_hash
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'));
        // Do not trigger on Markdown ATX headings (`# `, `## `)
        if valid_boundary && valid_tag_chars && !after_hash.starts_with('#') {
            return Some(TriggerKind::Tag {
                replace_start: line_start + rel_hash + 1,
                query: after_hash.to_string(),
            });
        }
    }

    // 4. Check for floating `/` Slash Command at start-of-line (with optional indent) or after whitespace
    if let Some(rel_slash) = line_before.rfind('/') {
        let valid_boundary = if rel_slash == 0 {
            true
        } else {
            let prev = line_before[..rel_slash].chars().next_back().unwrap_or(' ');
            prev.is_whitespace()
        };
        let after_slash = &line_before[rel_slash + 1..];
        let valid_cmd_chars = after_slash
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        if valid_boundary && valid_cmd_chars {
            return Some(TriggerKind::SlashCommand {
                replace_start: line_start + rel_slash,
                query: after_slash.to_string(),
            });
        }
    }

    None
}

pub fn byte_offset_to_lsp_pos(text: &str, offset: usize) -> Position {
    let clamped = offset.min(text.len());
    let prefix = &text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let col_utf16 = prefix[line_start..].encode_utf16().count() as u32;
    Position::new(line, col_utf16)
}

fn build_completion_items(
    text: &str,
    offset: usize,
    snapshot: &CompletionSnapshot,
) -> Vec<CompletionItem> {
    let Some(trigger) = detect_completion_trigger(text, offset) else {
        return Vec::new();
    };
    let end_pos = byte_offset_to_lsp_pos(text, offset);

    match trigger {
        TriggerKind::Wikilink {
            replace_start,
            query,
            needs_closing_brackets,
        } => {
            let start_pos = byte_offset_to_lsp_pos(text, replace_start);
            let q_low = query.to_ascii_lowercase();
            let mut items = Vec::new();
            for (stem, rel, _abs) in &snapshot.notes {
                if !q_low.is_empty()
                    && !stem.to_ascii_lowercase().contains(&q_low)
                    && !rel.to_ascii_lowercase().contains(&q_low)
                {
                    continue;
                }
                let new_text = if needs_closing_brackets {
                    format!("{stem}]]")
                } else {
                    stem.clone()
                };
                items.push(CompletionItem {
                    label: stem.clone(),
                    kind: Some(CompletionItemKind::FILE),
                    detail: Some(rel.clone()),
                    filter_text: Some(stem.clone()),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: LspRange::new(start_pos, end_pos),
                        new_text,
                    })),
                    ..Default::default()
                });
                if items.len() >= 40 {
                    break;
                }
            }
            items
        }
        TriggerKind::WikilinkHeading {
            replace_start,
            note_target,
            query,
            needs_closing_brackets,
        } => {
            let start_pos = byte_offset_to_lsp_pos(text, replace_start);
            let q_low = query.to_ascii_lowercase();
            let source_text: Option<String> = if note_target.is_empty() {
                Some(text.to_string())
            } else {
                let target_low = note_target.to_ascii_lowercase();
                snapshot
                    .notes
                    .iter()
                    .find(|(stem, rel, _)| {
                        stem.eq_ignore_ascii_case(&target_low)
                            || rel.trim_end_matches(".md").eq_ignore_ascii_case(&target_low)
                    })
                    .and_then(|(_, _, abs)| std::fs::read_to_string(abs).ok())
            };
            let Some(src) = source_text else {
                return Vec::new();
            };
            let parsed = parse_markdown(&src);
            let mut items = Vec::new();
            for h in parsed.headings {
                if !q_low.is_empty() && !h.text.to_ascii_lowercase().contains(&q_low) {
                    continue;
                }
                let new_text = if needs_closing_brackets {
                    format!("{}]]", h.text)
                } else {
                    h.text.clone()
                };
                items.push(CompletionItem {
                    label: h.text.clone(),
                    kind: Some(CompletionItemKind::REFERENCE),
                    detail: Some(format!("H{}", h.level)),
                    filter_text: Some(h.text),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: LspRange::new(start_pos, end_pos),
                        new_text,
                    })),
                    ..Default::default()
                });
                if items.len() >= 40 {
                    break;
                }
            }
            items
        }
        TriggerKind::Tag {
            replace_start,
            query,
        } => {
            let start_pos = byte_offset_to_lsp_pos(text, replace_start);
            let q_low = query.to_ascii_lowercase();
            let mut items = Vec::new();
            for (tag, count) in &snapshot.tags {
                if !q_low.is_empty() && !tag.to_ascii_lowercase().contains(&q_low) {
                    continue;
                }
                items.push(CompletionItem {
                    label: format!("#{tag}"),
                    kind: Some(CompletionItemKind::KEYWORD),
                    detail: Some(format!("{count} note(s)")),
                    filter_text: Some(tag.clone()),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: LspRange::new(start_pos, end_pos),
                        new_text: tag.clone(),
                    })),
                    ..Default::default()
                });
                if items.len() >= 40 {
                    break;
                }
            }
            items
        }
        TriggerKind::OkfPath {
            replace_start,
            query,
            needs_closing_paren,
        } => {
            let start_pos = byte_offset_to_lsp_pos(text, replace_start);
            let q_low = query.to_ascii_lowercase();
            let mut items = Vec::new();
            for entry in &snapshot.okf_entries {
                if !q_low.is_empty()
                    && !entry.root_rel_path.to_ascii_lowercase().contains(&q_low)
                    && !entry.title.to_ascii_lowercase().contains(&q_low)
                    && !entry
                        .concept_type
                        .as_deref()
                        .is_some_and(|t| t.to_ascii_lowercase().contains(&q_low))
                {
                    continue;
                }
                let detail = match (&entry.concept_type, &entry.title, &entry.description) {
                    (Some(ct), t, Some(d)) => format!("[{ct}] {t} — {d}"),
                    (Some(ct), t, None) => format!("[{ct}] {t}"),
                    (None, t, Some(d)) => format!("{t} — {d}"),
                    (None, t, None) => t.clone(),
                };
                let new_text = if needs_closing_paren {
                    format!("{})", entry.root_rel_path)
                } else {
                    entry.root_rel_path.clone()
                };
                items.push(CompletionItem {
                    label: entry.root_rel_path.clone(),
                    kind: Some(CompletionItemKind::FILE),
                    detail: Some(detail),
                    filter_text: Some(format!("{} {}", entry.root_rel_path, entry.title)),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: LspRange::new(start_pos, end_pos),
                        new_text,
                    })),
                    ..Default::default()
                });
                if items.len() >= 40 {
                    break;
                }
            }
            items
        }
        TriggerKind::SlashCommand {
            replace_start,
            query,
        } => {
            let start_pos = byte_offset_to_lsp_pos(text, replace_start);
            let q_low = query.to_ascii_lowercase();
            let mut items = Vec::new();
            for cmd in build_slash_commands(text) {
                let hay = format!("{} {} {}", cmd.name, cmd.detail, cmd.keywords).to_ascii_lowercase();
                if !q_low.is_empty() && !hay.contains(&q_low) {
                    continue;
                }
                items.push(CompletionItem {
                    label: format!("/{}", cmd.name),
                    kind: Some(CompletionItemKind::SNIPPET),
                    detail: Some(cmd.detail.to_string()),
                    filter_text: Some(format!("/{} {}", cmd.name, cmd.keywords)),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: LspRange::new(start_pos, end_pos),
                        new_text: cmd.snippet,
                    })),
                    ..Default::default()
                });
            }
            items
        }
    }
}

struct SlashCommandDef {
    name: &'static str,
    detail: &'static str,
    keywords: &'static str,
    snippet: String,
}

fn generate_toc_snippet(doc_text: &str) -> String {
    let parsed = parse_markdown(doc_text);
    if parsed.headings.is_empty() {
        return "## Table of Contents\n\n- [Section 1](#section-1)\n- [Section 2](#section-2)\n"
            .to_string();
    }
    let min_level = parsed
        .headings
        .iter()
        .map(|h| h.level)
        .min()
        .unwrap_or(1);
    let mut out = String::from("## Table of Contents\n\n");
    for h in &parsed.headings {
        if h.text.eq_ignore_ascii_case("table of contents") {
            continue;
        }
        let indent = "  ".repeat(h.level.saturating_sub(min_level) as usize);
        let slug = heading_slug(&h.text);
        out.push_str(&format!("{indent}- [{}](#{slug})\n", h.text));
    }
    out
}

fn today_iso_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

fn build_slash_commands(doc_text: &str) -> Vec<SlashCommandDef> {
    let today = today_iso_date();
    vec![
        SlashCommandDef {
            name: "mermaid",
            detail: "Mermaid flowchart diagram",
            keywords: "diagram chart flow architecture",
            snippet: "```mermaid\nflowchart TD\n    A[Start] --> B{Decision}\n    B -->|Yes| C[Done]\n    B -->|No| D[Retry]\n```\n".to_string(),
        },
        SlashCommandDef {
            name: "mermaid-seq",
            detail: "Mermaid sequence diagram",
            keywords: "diagram sequence interaction api",
            snippet: "```mermaid\nsequenceDiagram\n    participant Client\n    participant Service\n    Client->>Service: Request\n    Service-->>Client: Response\n```\n".to_string(),
        },
        SlashCommandDef {
            name: "graphviz",
            detail: "Graphviz DOT diagram",
            keywords: "dot graph network nodes edges",
            snippet: "```dot\ndigraph G {\n    rankdir=LR;\n    Client -> API -> Database;\n}\n```\n".to_string(),
        },
        SlashCommandDef {
            name: "math",
            detail: "LaTeX display math block",
            keywords: "latex equation formula stix tex",
            snippet: "$$\n\\sum_{i=1}^{n} x_i = \\frac{n(n+1)}{2}\n$$\n".to_string(),
        },
        SlashCommandDef {
            name: "callout",
            detail: "Obsidian / GFM Note callout",
            keywords: "alert note admonition box info",
            snippet: "> [!NOTE] Title\n> Write callout details here.\n".to_string(),
        },
        SlashCommandDef {
            name: "callout-tip",
            detail: "Tip callout block",
            keywords: "alert hint best practice",
            snippet: "> [!TIP] Tip\n> Helpful shortcut or best practice.\n".to_string(),
        },
        SlashCommandDef {
            name: "callout-warning",
            detail: "Warning callout block",
            keywords: "alert caution danger risk",
            snippet: "> [!WARNING] Warning\n> Important caveat or breaking change.\n".to_string(),
        },
        SlashCommandDef {
            name: "table",
            detail: "Aligned 3×3 GFM Markdown table",
            keywords: "grid matrix columns rows data",
            snippet: default_markdown_table(3, 2),
        },
        SlashCommandDef {
            name: "toc",
            detail: "Generate Table of Contents from document headings",
            keywords: "outline index headings links",
            snippet: generate_toc_snippet(doc_text),
        },
        SlashCommandDef {
            name: "okf-frontmatter",
            detail: "OKF v0.2 concept YAML frontmatter",
            keywords: "yaml metadata knowledge bundle concept properties",
            snippet: format!(
                "---\nid: /concepts/new-concept\ntype: system\ntitle: New Concept\nstatus: draft\nverified: unverified\nupdated: {today}\ntags:\n  - architecture\n---\n\n"
            ),
        },
        SlashCommandDef {
            name: "code",
            detail: "Fenced code block",
            keywords: "snippet rust typescript python bash",
            snippet: "```rust\n\n```\n".to_string(),
        },
        SlashCommandDef {
            name: "tasks",
            detail: "GFM task checklist",
            keywords: "todo checkbox list items",
            snippet: "- [ ] First task\n- [ ] Second task\n- [ ] Third task\n".to_string(),
        },
        SlashCommandDef {
            name: "query",
            detail: "Live embedded OKF / Vault query table (vmd-query)",
            keywords: "dataview table okf vault filter live dashboard",
            snippet: "```vmd-query\ntitle: Vault Catalog\ntype: system, architecture\ncolumns: title, type, status, trust, updated\nsort: updated desc\n```\n".to_string(),
        },
        SlashCommandDef {
            name: "slide",
            detail: "Slide break with centered layout hint",
            keywords: "presentation deck divider hr",
            snippet: "\n---\n\n<!-- layout: center -->\n\n# Slide Title\n\n".to_string(),
        },
    ]
}

impl CompletionProvider for VmdCompletionProvider {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let full = text.to_string();
        let snap = self
            .snapshot
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        let items = build_completion_items(&full, offset, &snap);
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, _cx: &mut App) -> bool {
        matches!(new_text, "[" | "#" | "/")
            || new_text
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '[' | '#'))
    }
}

// ============================================================================
// Pure Markdown Formatting & Smart Editing Helpers
// ============================================================================

/// Wraps or unwraps the selected text with `prefix` / `suffix` (e.g., `**`, `*`, `` ` ``).
/// Returns `(replacement_text, should_replace_existing_selection)`.
pub fn format_wrapped_selection(
    selected: &str,
    prefix: &str,
    suffix: &str,
    placeholder: &str,
) -> String {
    if selected.is_empty() {
        return format!("{prefix}{placeholder}{suffix}");
    }
    if selected.len() >= prefix.len() + suffix.len()
        && selected.starts_with(prefix)
        && selected.ends_with(suffix)
    {
        return selected[prefix.len()..selected.len() - suffix.len()].to_string();
    }
    format!("{prefix}{selected}{suffix}")
}

/// Formats selected text as a Markdown link `[selected](url)` (or `[text](url)` if empty).
pub fn format_link_selection(selected: &str) -> String {
    let trimmed = selected.trim();
    if trimmed.is_empty() {
        "[link text](https://)".to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        format!("[link]({trimmed})")
    } else {
        format!("[{selected}](https://)")
    }
}

/// Toggles `- [ ] ` / `- [x] ` on the line containing `cursor_byte`.
/// Returns `(updated_full_document, new_cursor_byte)`.
pub fn toggle_checkbox_on_cursor_line(content: &str, cursor_byte: usize) -> (String, usize) {
    let clamped = cursor_byte.min(content.len());
    let line_start = content[..clamped].rfind('\n').map_or(0, |i| i + 1);
    let line_end = content[clamped..]
        .find('\n')
        .map_or(content.len(), |i| clamped + i);
    let line = &content[line_start..line_end];

    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let indent = &line[..indent_len];
    let rest = &line[indent_len..];

    let (new_line, delta): (String, isize) = if let Some(after) = rest
        .strip_prefix("- [ ] ")
        .or_else(|| rest.strip_prefix("* [ ] "))
    {
        (format!("{indent}- [x] {after}"), 0)
    } else if let Some(after) = rest
        .strip_prefix("- [x] ")
        .or_else(|| rest.strip_prefix("- [X] "))
        .or_else(|| rest.strip_prefix("* [x] "))
        .or_else(|| rest.strip_prefix("* [X] "))
    {
        (format!("{indent}- [ ] {after}"), 0)
    } else if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
    {
        (format!("{indent}- [ ] {after}"), 4)
    } else {
        (format!("{indent}- [ ] {rest}"), 6)
    };

    let mut out = String::with_capacity(content.len() + 8);
    out.push_str(&content[..line_start]);
    out.push_str(&new_line);
    out.push_str(&content[line_end..]);

    let new_cursor = (clamped as isize + delta).clamp(line_start as isize, out.len() as isize) as usize;
    (out, new_cursor)
}

/// Formats a pasted image path as either Obsidian `![[filename]]` or portable Markdown `![](rel/path)`.
pub fn format_pasted_image_markdown(
    saved_path: &Path,
    note_dir: &Path,
    obsidian_embed: bool,
) -> String {
    let file_name = saved_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "image.png".to_string());
    if obsidian_embed {
        format!("![[{file_name}]]")
    } else {
        let rel = saved_path
            .strip_prefix(note_dir)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or(file_name);
        format!("![]({rel})")
    }
}

/// Computes smart Markdown list/quote continuation when pressing `Enter` on `line_before_cursor`.
#[allow(dead_code)]
#[derive(Debug, PartialEq, Eq)]
pub enum SmartEnterOutcome {
    /// Insert `\n<prefix>` (continuing bullet, checkbox, numbered list, or blockquote).
    Continue(String),
    /// The line had only an empty marker (e.g. `"- "` or `"- [ ] "`) — clear it to exit the list.
    ClearEmptyPrefix(Range<usize>),
    /// Normal newline.
    Default,
}

#[allow(dead_code)]
pub fn compute_smart_enter(line_start: usize, line_before_cursor: &str) -> SmartEnterOutcome {
    let indent_len = line_before_cursor.len() - line_before_cursor.trim_start_matches([' ', '\t']).len();
    let indent = &line_before_cursor[..indent_len];
    let rest = &line_before_cursor[indent_len..];

    // Task list (`- [ ] `, `- [x] `, `* [ ] `)
    for marker in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "* [X] "] {
        if let Some(after) = rest.strip_prefix(marker) {
            if after.trim().is_empty() {
                return SmartEnterOutcome::ClearEmptyPrefix(
                    line_start..line_start + line_before_cursor.len(),
                );
            }
            let bullet = &marker[..1];
            return SmartEnterOutcome::Continue(format!("{indent}{bullet} [ ] "));
        }
    }

    // Unordered list (`- `, `* `, `+ `)
    for marker in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(marker) {
            if after.trim().is_empty() {
                return SmartEnterOutcome::ClearEmptyPrefix(
                    line_start..line_start + line_before_cursor.len(),
                );
            }
            return SmartEnterOutcome::Continue(format!("{indent}{marker}"));
        }
    }

    // Ordered list (`1. `, `2. `, ...)
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len > 0 && rest[digits_len..].starts_with(". ") {
        if let Ok(num) = rest[..digits_len].parse::<usize>() {
            let after = &rest[digits_len + 2..];
            if after.trim().is_empty() {
                return SmartEnterOutcome::ClearEmptyPrefix(
                    line_start..line_start + line_before_cursor.len(),
                );
            }
            return SmartEnterOutcome::Continue(format!("{indent}{}. ", num + 1));
        }
    }

    // Blockquote (`> `)
    if let Some(after) = rest.strip_prefix("> ") {
        if after.trim().is_empty() {
            return SmartEnterOutcome::ClearEmptyPrefix(
                line_start..line_start + line_before_cursor.len(),
            );
        }
        return SmartEnterOutcome::Continue(format!("{indent}> "));
    }

    SmartEnterOutcome::Default
}

// ============================================================================
// Smart GFM Markdown Table Tools (Format, Tab Navigation, Sort, CSV/TSV/MD)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableExportFormat {
    Csv,
    Tsv,
    Markdown,
}

impl TableExportFormat {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Markdown => "Markdown",
        }
    }
}

/// Generates a clean, pre-aligned GFM Markdown table with `cols` columns and `body_rows` rows.
pub fn default_markdown_table(cols: usize, body_rows: usize) -> String {
    let cols = cols.max(1);
    let rows = body_rows.max(1);
    let mut raw = String::new();
    raw.push('|');
    for c in 1..=cols {
        raw.push_str(&format!(" Column {c} |"));
    }
    raw.push('\n');
    raw.push('|');
    for _ in 0..cols {
        raw.push_str(" --- |");
    }
    raw.push('\n');
    for r in 1..=rows {
        raw.push('|');
        for c in 1..=cols {
            raw.push_str(&format!(" Cell {r},{c} |"));
        }
        raw.push('\n');
    }
    format_gfm_table_at_cursor(&raw, 0)
        .map(|(formatted, _, _)| formatted)
        .unwrap_or(raw)
}

#[derive(Debug, Clone)]
struct LineSpan {
    start: usize,
    /// Byte offset right before `\r` or `\n`.
    content_end: usize,
}

fn collect_line_spans(content: &str) -> Vec<LineSpan> {
    let bytes = content.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i <= bytes.len() {
        let start = i;
        while i < bytes.len() && bytes[i] != b'\n' {
            i += 1;
        }
        let content_end = if i > start && bytes[i - 1] == b'\r' {
            i - 1
        } else {
            i
        };
        spans.push(LineSpan { start, content_end });
        if i >= bytes.len() {
            break;
        }
        i += 1;
    }
    spans
}

fn split_gfm_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let mut inner = trimmed;
    if let Some(rest) = inner.strip_prefix('|') {
        inner = rest;
    }
    if inner.ends_with('|') && !inner.ends_with("\\|") {
        inner = &inner[..inner.len() - 1];
    }

    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    let mut in_code = false;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(&next) = chars.peek() {
                    cur.push('\\');
                    cur.push(next);
                    chars.next();
                } else {
                    cur.push('\\');
                }
            }
            '`' => {
                in_code = !in_code;
                cur.push('`');
            }
            '|' if !in_code => {
                cells.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_delimiter_cell(cell: &str) -> Option<ColumnAlign> {
    let t = cell.trim();
    if t.is_empty() {
        return None;
    }
    let left = t.starts_with(':');
    let right = t.ends_with(':');
    let mid = t.trim_start_matches(':').trim_end_matches(':');
    if mid.is_empty() || !mid.chars().all(|c| c == '-') {
        return None;
    }
    Some(match (left, right) {
        (true, true) => ColumnAlign::Center,
        (true, false) => ColumnAlign::Left,
        (false, true) => ColumnAlign::Right,
        (false, false) => ColumnAlign::None,
    })
}

fn parse_delimiter_row(line: &str) -> Option<Vec<ColumnAlign>> {
    if !line.contains('|') {
        return None;
    }
    let cells = split_gfm_table_cells(line);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in &cells {
        aligns.push(parse_delimiter_cell(cell)?);
    }
    Some(aligns)
}

fn is_pipe_table_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.contains('|')
}

/// Finds all `(start_line_idx, end_line_idx_exclusive)` GFM table blocks outside fenced code blocks.
fn find_gfm_table_blocks(content: &str, spans: &[LineSpan]) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut fence_char = b'`';
    let mut i = 0;

    while i < spans.len() {
        let line = &content[spans[i].start..spans[i].content_end];
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fc = trimmed.as_bytes()[0];
            if !in_fence {
                in_fence = true;
                fence_char = fc;
            } else if fc == fence_char {
                in_fence = false;
            }
            i += 1;
            continue;
        }
        if in_fence {
            i += 1;
            continue;
        }

        if i + 1 < spans.len()
            && is_pipe_table_line(line)
            && parse_delimiter_row(&content[spans[i + 1].start..spans[i + 1].content_end]).is_some()
        {
            let start = i;
            let mut end = i + 2;
            while end < spans.len() {
                let row_line = &content[spans[end].start..spans[end].content_end];
                if !is_pipe_table_line(row_line) {
                    break;
                }
                end += 1;
            }
            blocks.push((start, end));
            i = end;
            continue;
        }
        i += 1;
    }

    blocks
}

fn format_table_lines(lines: &[&str], nl: &str) -> String {
    if lines.len() < 2 {
        return lines.join(nl);
    }
    let indent_len = lines[0].len() - lines[0].trim_start().len();
    let indent = &lines[0][..indent_len];

    let aligns = parse_delimiter_row(lines[1]).unwrap_or_default();
    let mut parsed_rows: Vec<Vec<String>> = Vec::with_capacity(lines.len() - 1);
    parsed_rows.push(split_gfm_table_cells(lines[0]));
    for &row in &lines[2..] {
        parsed_rows.push(split_gfm_table_cells(row));
    }

    let col_count = aligns
        .len()
        .max(parsed_rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);

    let mut widths = vec![3usize; col_count];
    for row in &parsed_rows {
        for (c, cell) in row.iter().enumerate() {
            widths[c] = widths[c].max(cell.chars().count());
        }
    }

    let format_row = |cells: &[String]| -> String {
        let mut s = String::from(indent);
        s.push('|');
        for (c, &w) in widths.iter().enumerate() {
            let cell = cells.get(c).map(String::as_str).unwrap_or("");
            let cell_len = cell.chars().count();
            let pad = w.saturating_sub(cell_len);
            let align = aligns.get(c).copied().unwrap_or(ColumnAlign::None);
            s.push(' ');
            match align {
                ColumnAlign::Right => {
                    for _ in 0..pad {
                        s.push(' ');
                    }
                    s.push_str(cell);
                }
                ColumnAlign::Center => {
                    let left_pad = pad / 2;
                    let right_pad = pad - left_pad;
                    for _ in 0..left_pad {
                        s.push(' ');
                    }
                    s.push_str(cell);
                    for _ in 0..right_pad {
                        s.push(' ');
                    }
                }
                ColumnAlign::Left | ColumnAlign::None => {
                    s.push_str(cell);
                    for _ in 0..pad {
                        s.push(' ');
                    }
                }
            }
            s.push_str(" |");
        }
        s
    };

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
    out_lines.push(format_row(&parsed_rows[0]));

    // Delimiter row matching exact column widths and alignments
    let mut delim = String::from(indent);
    delim.push('|');
    for (c, &w) in widths.iter().enumerate() {
        let align = aligns.get(c).copied().unwrap_or(ColumnAlign::None);
        delim.push(' ');
        match align {
            ColumnAlign::Left => {
                delim.push(':');
                for _ in 0..w.saturating_sub(1).max(2) {
                    delim.push('-');
                }
            }
            ColumnAlign::Right => {
                for _ in 0..w.saturating_sub(1).max(2) {
                    delim.push('-');
                }
                delim.push(':');
            }
            ColumnAlign::Center => {
                delim.push(':');
                for _ in 0..w.saturating_sub(2).max(1) {
                    delim.push('-');
                }
                delim.push(':');
            }
            ColumnAlign::None => {
                for _ in 0..w.max(3) {
                    delim.push('-');
                }
            }
        }
        delim.push_str(" |");
    }
    out_lines.push(delim);

    for row in &parsed_rows[1..] {
        out_lines.push(format_row(row));
    }

    out_lines.join(nl)
}

/// Returns `true` if `cursor_byte` is located on a line belonging to a GFM Markdown table.
pub fn is_cursor_in_markdown_table(content: &str, cursor_byte: usize) -> bool {
    let clamped = cursor_byte.min(content.len());
    let spans = collect_line_spans(content);
    let tables = find_gfm_table_blocks(content, &spans);
    tables.iter().any(|&(s, e)| {
        let block_start = spans[s].start;
        let block_end = spans[e - 1].content_end;
        clamped >= block_start && clamped <= block_end
    })
}

/// Auto-formats and aligns the GFM Markdown table containing `cursor_byte`, or all GFM tables
/// in the document when the cursor is outside any table. Preserves UTF-8 BOM and CRLF/LF.
/// Returns `Some((updated_text, new_cursor_byte, formatted_table_count))`.
pub fn format_gfm_table_at_cursor(
    content: &str,
    cursor_byte: usize,
) -> Option<(String, usize, usize)> {
    let (bom, body) = if let Some(stripped) = content.strip_prefix('\u{feff}') {
        ("\u{feff}", stripped)
    } else {
        ("", content)
    };
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let body_cursor = cursor_byte.saturating_sub(bom.len()).min(body.len());

    let spans = collect_line_spans(body);
    let tables = find_gfm_table_blocks(body, &spans);
    if tables.is_empty() {
        return None;
    }

    let cursor_table = tables.iter().copied().find(|&(s, e)| {
        body_cursor >= spans[s].start && body_cursor <= spans[e - 1].content_end
    });
    let targets: Vec<(usize, usize)> = if let Some(single) = cursor_table {
        vec![single]
    } else {
        tables
    };

    let mut out = String::with_capacity(content.len() + 64);
    out.push_str(bom);
    let mut prev_byte = 0usize;
    let mut new_cursor = cursor_byte.min(content.len());
    let mut cursor_delta: isize = 0;

    for &(s, e) in &targets {
        let block_start = spans[s].start;
        let block_end = spans[e - 1].content_end;
        out.push_str(&body[prev_byte..block_start]);
        let lines: Vec<&str> = (s..e)
            .map(|li| &body[spans[li].start..spans[li].content_end])
            .collect();
        let formatted = format_table_lines(&lines, nl);

        if body_cursor > block_end {
            cursor_delta += formatted.len() as isize - (block_end - block_start) as isize;
        } else if body_cursor >= block_start && body_cursor <= block_end {
            let rel = body_cursor - block_start;
            new_cursor = bom.len() + block_start + rel.min(formatted.len());
            cursor_delta = 0;
        }

        out.push_str(&formatted);
        prev_byte = block_end;
    }
    out.push_str(&body[prev_byte..]);

    if cursor_table.is_none() {
        new_cursor = (cursor_byte as isize + cursor_delta)
            .clamp(0, out.len() as isize) as usize;
    }
    while new_cursor > 0 && !out.is_char_boundary(new_cursor) {
        new_cursor -= 1;
    }

    Some((out, new_cursor, targets.len()))
}

/// Finds byte ranges of individual cells on a single GFM pipe line (absolute offsets in `content`).
fn table_line_cell_ranges(content: &str, line_start: usize, content_end: usize) -> Vec<Range<usize>> {
    let line = &content[line_start..content_end];
    let mut pipes: Vec<usize> = Vec::new();
    let mut in_code = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '`' => in_code = !in_code,
            '|' if !in_code => pipes.push(line_start + idx),
            _ => {}
        }
    }
    if pipes.len() < 2 {
        return Vec::new();
    }
    let mut ranges = Vec::with_capacity(pipes.len() - 1);
    for w in pipes.windows(2) {
        let mut s = w[0] + 1;
        let mut e = w[1];
        if s < e && content.as_bytes()[s] == b' ' {
            s += 1;
        }
        if e > s && content.as_bytes()[e - 1] == b' ' {
            e -= 1;
        }
        ranges.push(s..e);
    }
    ranges
}

/// Moves the cursor to the next (`Tab`) or previous (`Shift+Tab`) cell inside a GFM table.
/// Pressing `Tab` on the final cell of the last row appends a new empty aligned row automatically.
/// Returns `None` when the cursor is not inside a Markdown table.
pub fn navigate_table_cell(
    content: &str,
    cursor_byte: usize,
    forward: bool,
) -> Option<(String, usize)> {
    let clamped = cursor_byte.min(content.len());
    let spans = collect_line_spans(content);
    let tables = find_gfm_table_blocks(content, &spans);
    let (s, e) = tables.iter().copied().find(|&(s, e)| {
        clamped >= spans[s].start && clamped <= spans[e - 1].content_end
    })?;

    // Collect navigable cells (header row `s` and body rows `s+2..e`, skipping delimiter `s+1`).
    let mut all_cells: Vec<(usize, Range<usize>)> = Vec::new();
    for (li, span) in spans.iter().enumerate().take(e).skip(s) {
        if li == s + 1 {
            continue;
        }
        for r in table_line_cell_ranges(content, span.start, span.content_end) {
            all_cells.push((li, r));
        }
    }
    if all_cells.is_empty() {
        return None;
    }

    // Determine current cell index
    let cur_idx = all_cells
        .iter()
        .position(|(_, r)| clamped >= r.start.saturating_sub(1) && clamped <= r.end + 1)
        .unwrap_or_else(|| {
            // If cursor sits on delimiter line `s+1`, snap to first body cell or last header cell
            if forward {
                all_cells
                    .iter()
                    .position(|(li, _)| *li >= s + 2)
                    .unwrap_or(0)
                    .saturating_sub(1)
            } else {
                all_cells.len().saturating_sub(1)
            }
        });

    if forward {
        if cur_idx + 1 < all_cells.len() {
            let target = &all_cells[cur_idx + 1].1;
            let trimmed_start = content[target.clone()]
                .find(|c: char| !c.is_whitespace())
                .map_or(target.start, |o| target.start + o);
            return Some((content.to_string(), trimmed_start));
        }
        // At the very last cell of the table: append a fresh empty row and place cursor in its 1st cell!
        let nl = if content.contains("\r\n") { "\r\n" } else { "\n" };
        let header_line = &content[spans[s].start..spans[s].content_end];
        let indent_len = header_line.len() - header_line.trim_start().len();
        let indent = &header_line[..indent_len];
        let col_count = split_gfm_table_cells(header_line).len().max(1);
        let mut new_row = String::from(nl);
        new_row.push_str(indent);
        new_row.push('|');
        for _ in 0..col_count {
            new_row.push_str("     |");
        }
        let insert_at = spans[e - 1].content_end;
        let mut updated = String::with_capacity(content.len() + new_row.len());
        updated.push_str(&content[..insert_at]);
        updated.push_str(&new_row);
        updated.push_str(&content[insert_at..]);

        // Re-align the table cleanly and find first cell of the newly appended last row
        let (formatted, _, _) = format_gfm_table_at_cursor(&updated, insert_at + nl.len())
            .unwrap_or((updated, insert_at + nl.len() + indent.len() + 2, 1));
        let new_spans = collect_line_spans(&formatted);
        let new_last_li = e.min(new_spans.len().saturating_sub(1));
        let new_cursor = table_line_cell_ranges(
            &formatted,
            new_spans[new_last_li].start,
            new_spans[new_last_li].content_end,
        )
        .first()
        .map_or(insert_at + nl.len() + indent.len() + 2, |r| r.start);
        return Some((formatted, new_cursor));
    }

    // Shift+Tab: move to previous cell
    let prev_idx = cur_idx.saturating_sub(1);
    let target = &all_cells[prev_idx].1;
    let trimmed_start = content[target.clone()]
        .find(|c: char| !c.is_whitespace())
        .map_or(target.start, |o| target.start + o);
    Some((content.to_string(), trimmed_start))
}

// ============================================================================
// Contextual Structural Table Editor & Visual Grid Serializer
// ============================================================================

/// Live cursor coordinates inside a GFM table (used to drive the auto-appearing Table Toolbar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCursorContext {
    /// `0` = header row, `1..=body_rows` = body row (`None` if cursor sits on delimiter line).
    pub row_idx: Option<usize>,
    pub col_idx: usize,
    /// Number of body rows (excluding header & delimiter).
    pub body_rows: usize,
    pub col_count: usize,
    pub active_align: ColumnAlign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEditOp {
    InsertRowAbove,
    InsertRowBelow,
    DuplicateRow,
    DeleteRow,
    MoveRowUp,
    MoveRowDown,
    InsertColLeft,
    InsertColRight,
    DeleteCol,
    MoveColLeft,
    MoveColRight,
    SetColAlign(ColumnAlign),
    SortByCol { ascending: bool },
}

/// Normalized `(headers, alignments, body_rows)` extracted from raw GFM table text.
pub type ParsedTableGrid = (Vec<String>, Vec<ColumnAlign>, Vec<Vec<String>>);

/// Parses raw GFM table text (preserving inline Markdown syntax like `**bold**` and `[links](url)`)
/// into `(headers, alignments, body_rows)` with normalized equal column widths.
pub fn parse_raw_gfm_table_grid(raw_table: &str) -> Option<ParsedTableGrid> {
    let raw_table = raw_table.strip_prefix('\u{feff}').unwrap_or(raw_table);
    let lines: Vec<&str> = raw_table
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .collect();
    if lines.len() < 2 {
        return None;
    }
    let mut alignments = parse_delimiter_row(lines[1])?;
    let mut headers = split_gfm_table_cells(lines[0]);
    let mut rows: Vec<Vec<String>> = lines[2..]
        .iter()
        .map(|l| split_gfm_table_cells(l))
        .collect();

    let col_count = alignments
        .len()
        .max(headers.len())
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    headers.resize(col_count, String::new());
    alignments.resize(col_count, ColumnAlign::None);
    for row in &mut rows {
        row.resize(col_count, String::new());
    }
    Some((headers, alignments, rows))
}

/// Serializes `(headers, alignments, body_rows)` into a cleanly padded, aligned GFM table
/// respecting `indent` and line-ending `nl`.
pub fn serialize_gfm_table_grid(
    headers: &[String],
    alignments: &[ColumnAlign],
    rows: &[Vec<String>],
    indent: &str,
    nl: &str,
) -> String {
    let col_count = headers
        .len()
        .max(alignments.len())
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);

    let esc_cell = |s: &str| {
        let mut out = String::with_capacity(s.len());
        let mut in_code = false;
        let mut prev_bs = false;
        for ch in s.chars() {
            match ch {
                '\r' | '\n' => {
                    out.push(' ');
                    prev_bs = false;
                }
                '`' => {
                    in_code = !in_code;
                    out.push('`');
                    prev_bs = false;
                }
                '|' if !in_code && !prev_bs => {
                    out.push_str("\\|");
                    prev_bs = false;
                }
                '\\' => {
                    out.push('\\');
                    prev_bs = !prev_bs;
                }
                _ => {
                    out.push(ch);
                    prev_bs = false;
                }
            }
        }
        out.trim().to_string()
    };

    let norm_headers: Vec<String> = (0..col_count)
        .map(|c| esc_cell(headers.get(c).map(String::as_str).unwrap_or("")))
        .collect();
    let norm_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            (0..col_count)
                .map(|c| esc_cell(r.get(c).map(String::as_str).unwrap_or("")))
                .collect()
        })
        .collect();

    let mut raw_lines = Vec::with_capacity(2 + norm_rows.len());
    let mut hdr_line = String::from(indent);
    hdr_line.push('|');
    for cell in &norm_headers {
        hdr_line.push_str(&format!(" {cell} |"));
    }
    raw_lines.push(hdr_line);

    let mut delim_line = String::from(indent);
    delim_line.push('|');
    for c in 0..col_count {
        let d = match alignments.get(c).copied().unwrap_or(ColumnAlign::None) {
            ColumnAlign::Left => ":---",
            ColumnAlign::Center => ":---:",
            ColumnAlign::Right => "---:",
            ColumnAlign::None => "---",
        };
        delim_line.push_str(&format!(" {d} |"));
    }
    raw_lines.push(delim_line);

    for row in &norm_rows {
        let mut r_line = String::from(indent);
        r_line.push('|');
        for cell in row {
            r_line.push_str(&format!(" {cell} |"));
        }
        raw_lines.push(r_line);
    }

    let refs: Vec<&str> = raw_lines.iter().map(String::as_str).collect();
    format_table_lines(&refs, nl)
}

/// Inspects whether `cursor_byte` sits inside a GFM table and returns live row/column coordinates
/// and active column alignment for the contextual Table Editing Toolbar.
pub fn inspect_table_at_cursor(content: &str, cursor_byte: usize) -> Option<TableCursorContext> {
    let (bom_len, body) = if let Some(stripped) = content.strip_prefix('\u{feff}') {
        ('\u{feff}'.len_utf8(), stripped)
    } else {
        (0, content)
    };
    let clamped = cursor_byte.saturating_sub(bom_len).min(body.len());
    let spans = collect_line_spans(body);
    let tables = find_gfm_table_blocks(body, &spans);
    let (s, e) = tables.iter().copied().find(|&(s, e)| {
        clamped >= spans[s].start && clamped <= spans[e - 1].content_end
    })?;

    let aligns = parse_delimiter_row(&body[spans[s + 1].start..spans[s + 1].content_end])?;
    let col_count = aligns
        .len()
        .max(split_gfm_table_cells(&body[spans[s].start..spans[s].content_end]).len())
        .max(1);
    let body_rows = e.saturating_sub(s + 2);

    // Locate which line contains `clamped`
    let cur_li = (s..e)
        .find(|&li| clamped >= spans[li].start && clamped <= spans[li].content_end)
        .unwrap_or(s);
    let row_idx = if cur_li == s {
        Some(0)
    } else if cur_li == s + 1 {
        None
    } else {
        Some(cur_li - (s + 1)) // 1-based body row index
    };

    let ranges = table_line_cell_ranges(body, spans[cur_li].start, spans[cur_li].content_end);
    let col_idx = ranges
        .iter()
        .position(|r| clamped >= r.start.saturating_sub(1) && clamped <= r.end + 1)
        .unwrap_or(0)
        .min(col_count - 1);
    let active_align = aligns.get(col_idx).copied().unwrap_or(ColumnAlign::None);

    Some(TableCursorContext {
        row_idx,
        col_idx,
        body_rows,
        col_count,
        active_align,
    })
}

/// Applies a structural `TableEditOp` (row/col insert, delete, move, duplicate, alignment, or
/// in-place column sort) to the GFM table containing `cursor_byte`.
/// Preserves UTF-8 BOM, CRLF/LF, indentation, auto-realigns the table, and places the cursor
/// cleanly inside the target cell.
pub fn apply_table_edit_op(
    content: &str,
    cursor_byte: usize,
    op: TableEditOp,
) -> Option<(String, usize)> {
    let (bom, body) = if let Some(stripped) = content.strip_prefix('\u{feff}') {
        ("\u{feff}", stripped)
    } else {
        ("", content)
    };
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let body_cursor = cursor_byte.saturating_sub(bom.len()).min(body.len());

    let spans = collect_line_spans(body);
    let tables = find_gfm_table_blocks(body, &spans);
    let (s, e) = tables.iter().copied().find(|&(s, e)| {
        body_cursor >= spans[s].start && body_cursor <= spans[e - 1].content_end
    })?;

    let ctx = inspect_table_at_cursor(body, body_cursor)?;
    let block_start = spans[s].start;
    let block_end = spans[e - 1].content_end;
    let header_line = &body[spans[s].start..spans[s].content_end];
    let indent_len = header_line.len() - header_line.trim_start().len();
    let indent = &header_line[..indent_len];

    let (mut headers, mut aligns, mut rows) = parse_raw_gfm_table_grid(&body[block_start..block_end])?;
    let mut target_row = ctx.row_idx.unwrap_or(0); // 0 = header, 1.. = body
    let mut target_col = ctx.col_idx.min(headers.len().saturating_sub(1));

    match op {
        TableEditOp::InsertRowAbove => {
            let insert_at = target_row.saturating_sub(1);
            rows.insert(insert_at, vec![String::new(); headers.len()]);
            target_row = insert_at + 1;
        }
        TableEditOp::InsertRowBelow => {
            let insert_at = if target_row == 0 {
                0
            } else {
                target_row.min(rows.len())
            };
            rows.insert(insert_at, vec![String::new(); headers.len()]);
            target_row = insert_at + 1;
        }
        TableEditOp::DuplicateRow => {
            if target_row == 0 {
                rows.insert(0, headers.clone());
                target_row = 1;
            } else {
                let idx = (target_row - 1).min(rows.len().saturating_sub(1));
                if let Some(cloned) = rows.get(idx).cloned() {
                    rows.insert(idx + 1, cloned);
                    target_row = idx + 2;
                }
            }
        }
        TableEditOp::DeleteRow => {
            if target_row >= 1 && rows.len() > 1 {
                let idx = (target_row - 1).min(rows.len() - 1);
                rows.remove(idx);
                target_row = (idx + 1).min(rows.len());
            } else if target_row >= 1 && rows.len() == 1 {
                rows[0].fill(String::new());
            }
        }
        TableEditOp::MoveRowUp => {
            if target_row >= 2 && target_row <= rows.len() {
                rows.swap(target_row - 1, target_row - 2);
                target_row -= 1;
            }
        }
        TableEditOp::MoveRowDown => {
            if target_row >= 1 && target_row < rows.len() {
                rows.swap(target_row - 1, target_row);
                target_row += 1;
            }
        }
        TableEditOp::InsertColLeft => {
            let at = target_col.min(headers.len());
            headers.insert(at, format!("Column {}", headers.len() + 1));
            aligns.insert(at, ColumnAlign::None);
            for r in &mut rows {
                r.insert(at, String::new());
            }
            target_col = at;
        }
        TableEditOp::InsertColRight => {
            let at = (target_col + 1).min(headers.len());
            headers.insert(at, format!("Column {}", headers.len() + 1));
            aligns.insert(at, ColumnAlign::None);
            for r in &mut rows {
                r.insert(at, String::new());
            }
            target_col = at;
        }
        TableEditOp::DeleteCol => {
            if headers.len() > 1 {
                let at = target_col.min(headers.len() - 1);
                headers.remove(at);
                aligns.remove(at);
                for r in &mut rows {
                    if at < r.len() {
                        r.remove(at);
                    }
                }
                target_col = at.min(headers.len() - 1);
            }
        }
        TableEditOp::MoveColLeft => {
            if target_col > 0 && target_col < headers.len() {
                headers.swap(target_col, target_col - 1);
                aligns.swap(target_col, target_col - 1);
                for r in &mut rows {
                    r.swap(target_col, target_col - 1);
                }
                target_col -= 1;
            }
        }
        TableEditOp::MoveColRight => {
            if target_col + 1 < headers.len() {
                headers.swap(target_col, target_col + 1);
                aligns.swap(target_col, target_col + 1);
                for r in &mut rows {
                    r.swap(target_col, target_col + 1);
                }
                target_col += 1;
            }
        }
        TableEditOp::SetColAlign(align) => {
            if let Some(slot) = aligns.get_mut(target_col) {
                *slot = align;
            }
        }
        TableEditOp::SortByCol { ascending } => {
            let c = target_col;
            rows.sort_by(|a, b| {
                let ta = a.get(c).map(String::as_str).unwrap_or("");
                let tb = b.get(c).map(String::as_str).unwrap_or("");
                let ord = match (parse_numeric_cell(ta), parse_numeric_cell(tb)) {
                    (Some(na), Some(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                    _ => ta.trim().to_ascii_lowercase().cmp(&tb.trim().to_ascii_lowercase()),
                };
                if ascending { ord } else { ord.reverse() }
            });
        }
    }

    let formatted = serialize_gfm_table_grid(&headers, &aligns, &rows, indent, nl);
    let mut updated = String::with_capacity(content.len() + formatted.len());
    updated.push_str(bom);
    updated.push_str(&body[..block_start]);
    updated.push_str(&formatted);
    updated.push_str(&body[block_end..]);

    // Map `(target_row, target_col)` back to the exact byte offset inside the formatted table!
    let f_spans = collect_line_spans(&formatted);
    let target_line_in_table = if target_row == 0 {
        0
    } else {
        (target_row + 1).min(f_spans.len().saturating_sub(1))
    };
    let cell_offset = table_line_cell_ranges(
        &formatted,
        f_spans[target_line_in_table].start,
        f_spans[target_line_in_table].content_end,
    )
    .get(target_col)
    .map_or(f_spans[target_line_in_table].start, |r| {
        formatted[r.clone()]
            .find(|c: char| !c.is_whitespace())
            .map_or(r.start, |o| r.start + o)
    });
    let new_cursor = (bom.len() + block_start + cell_offset).min(updated.len());

    Some((updated, new_cursor))
}

fn parse_numeric_cell(s: &str) -> Option<f64> {
    let cleaned: String = s
        .trim()
        .trim_start_matches(['$', '€', '£', '¥', '~', '+'])
        .trim_end_matches(['%', 'x', 'X'])
        .replace([',', '_', ' '], "");
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

/// Returns row indices sorted by `col` using numeric-aware comparison when both cells parse as numbers.
pub fn sort_table_row_indices(table: &Table, col: usize, ascending: bool) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..table.rows.len()).collect();
    let keys: Vec<(Option<f64>, String)> = table
        .rows
        .iter()
        .map(|row| {
            let text = row
                .get(col)
                .map(|c| Inline::plain_text(c))
                .unwrap_or_default();
            let num = parse_numeric_cell(&text);
            (num, text.trim().to_ascii_lowercase())
        })
        .collect();

    indices.sort_by(|&a, &b| {
        let (na, sa) = &keys[a];
        let (nb, sb) = &keys[b];
        let ord = match (na, nb) {
            (Some(fa), Some(fb)) => fa.partial_cmp(fb).unwrap_or(std::cmp::Ordering::Equal),
            _ => sa.cmp(sb),
        };
        if ascending { ord } else { ord.reverse() }
    });
    indices
}

fn csv_escape_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Serializes a parsed Markdown `Table` (in `row_order`) to RFC-4180 CSV.
pub fn table_to_csv(table: &Table, row_order: &[usize]) -> String {
    let mut out = String::new();
    if !table.headers.is_empty() {
        let hdr: Vec<String> = table
            .headers
            .iter()
            .map(|c| csv_escape_field(Inline::plain_text(c).trim()))
            .collect();
        out.push_str(&hdr.join(","));
        out.push('\n');
    }
    for &r_idx in row_order {
        if let Some(row) = table.rows.get(r_idx) {
            let cells: Vec<String> = row
                .iter()
                .map(|c| csv_escape_field(Inline::plain_text(c).trim()))
                .collect();
            out.push_str(&cells.join(","));
            out.push('\n');
        }
    }
    out
}

/// Serializes a parsed Markdown `Table` (in `row_order`) to tab-separated values (TSV).
pub fn table_to_tsv(table: &Table, row_order: &[usize]) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let mut out = String::new();
    if !table.headers.is_empty() {
        let hdr: Vec<String> = table
            .headers
            .iter()
            .map(|c| clean(Inline::plain_text(c).trim()))
            .collect();
        out.push_str(&hdr.join("\t"));
        out.push('\n');
    }
    for &r_idx in row_order {
        if let Some(row) = table.rows.get(r_idx) {
            let cells: Vec<String> = row
                .iter()
                .map(|c| clean(Inline::plain_text(c).trim()))
                .collect();
            out.push_str(&cells.join("\t"));
            out.push('\n');
        }
    }
    out
}

/// Serializes a parsed Markdown `Table` (in `row_order`) to cleanly aligned GFM Markdown.
pub fn table_to_markdown(table: &Table, row_order: &[usize]) -> String {
    let esc = |s: &str| s.replace('|', "\\|").replace(['\r', '\n'], " ");
    let col_count = table
        .headers
        .len()
        .max(table.alignments.len())
        .max(table.rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    let mut raw = String::new();
    raw.push('|');
    for c in 0..col_count {
        let txt = table
            .headers
            .get(c)
            .map(|cell| esc(Inline::plain_text(cell).trim()))
            .unwrap_or_default();
        raw.push_str(&format!(" {txt} |"));
    }
    raw.push('\n');
    raw.push('|');
    for c in 0..col_count {
        let d = match table.alignments.get(c).copied().unwrap_or(ColumnAlign::None) {
            ColumnAlign::Left => ":---",
            ColumnAlign::Center => ":---:",
            ColumnAlign::Right => "---:",
            ColumnAlign::None => "---",
        };
        raw.push_str(&format!(" {d} |"));
    }
    raw.push('\n');
    for &r_idx in row_order {
        if let Some(row) = table.rows.get(r_idx) {
            raw.push('|');
            for c in 0..col_count {
                let txt = row
                    .get(c)
                    .map(|cell| esc(Inline::plain_text(cell).trim()))
                    .unwrap_or_default();
                raw.push_str(&format!(" {txt} |"));
            }
            raw.push('\n');
        }
    }
    format_gfm_table_at_cursor(&raw, 0)
        .map(|(f, _, _)| f)
        .unwrap_or(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_wikilink_heading_and_tag_completion_triggers() {
        let s1 = "Check [[Arch";
        assert_eq!(
            detect_completion_trigger(s1, s1.len()),
            Some(TriggerKind::Wikilink {
                replace_start: 8,
                query: "Arch".into(),
                needs_closing_brackets: true,
            })
        );

        let s2 = "See [[Design#Over]]";
        // Cursor right before `]]`
        assert_eq!(
            detect_completion_trigger(s2, 17),
            Some(TriggerKind::WikilinkHeading {
                replace_start: 13,
                note_target: "Design".into(),
                query: "Over".into(),
                needs_closing_brackets: false,
            })
        );

        let s3 = "Tagged with #proj/vm";
        assert_eq!(
            detect_completion_trigger(s3, s3.len()),
            Some(TriggerKind::Tag {
                replace_start: 13,
                query: "proj/vm".into(),
            })
        );

        // ATX heading `# Title` should NOT trigger tag completion
        assert_eq!(detect_completion_trigger("# Title", 7), None);

        // OKF bundle-root-relative Markdown link `](/sys`
        let line = "See [DENON](/sys";
        assert_eq!(
            detect_completion_trigger(line, line.len()),
            Some(TriggerKind::OkfPath {
                replace_start: 12,
                query: "/sys".into(),
                needs_closing_paren: true,
            })
        );
    }

    #[test]
    fn formats_bold_italic_links_and_toggles_task_checkbox() {
        assert_eq!(format_wrapped_selection("hello", "**", "**", "bold"), "**hello**");
        assert_eq!(format_wrapped_selection("**hello**", "**", "**", "bold"), "hello");
        assert_eq!(format_wrapped_selection("", "*", "*", "italic"), "*italic*");
        assert_eq!(format_link_selection("Docs"), "[Docs](https://)");
        assert_eq!(
            format_link_selection("https://example.com"),
            "[link](https://example.com)"
        );

        let (t1, _) = toggle_checkbox_on_cursor_line("Write tests", 5);
        assert_eq!(t1, "- [ ] Write tests");
        let (t2, _) = toggle_checkbox_on_cursor_line(&t1, 5);
        assert_eq!(t2, "- [x] Write tests");
        let (t3, _) = toggle_checkbox_on_cursor_line(&t2, 5);
        assert_eq!(t3, "- [ ] Write tests");
    }

    #[test]
    fn computes_smart_list_and_checkbox_continuations() {
        assert_eq!(
            compute_smart_enter(0, "  - [x] Ship M3"),
            SmartEnterOutcome::Continue("  - [ ] ".into())
        );
        assert_eq!(
            compute_smart_enter(0, "  - [ ] "),
            SmartEnterOutcome::ClearEmptyPrefix(0..8)
        );
        assert_eq!(
            compute_smart_enter(10, "3. Third item"),
            SmartEnterOutcome::Continue("4. ".into())
        );
        assert_eq!(
            compute_smart_enter(0, "> Quote line"),
            SmartEnterOutcome::Continue("> ".into())
        );
    }

    #[test]
    fn detects_slash_commands_and_generates_dynamic_toc() {
        let doc = "# Overview\n\n## Architecture\n\n/mer";
        assert_eq!(
            detect_completion_trigger(doc, doc.len()),
            Some(TriggerKind::SlashCommand {
                replace_start: doc.len() - 4,
                query: "mer".into(),
            })
        );
        // Should NOT trigger on URLs like https://example.com/foo
        let url = "Visit https://example.com/foo";
        assert_eq!(detect_completion_trigger(url, url.len()), None);

        let snap = CompletionSnapshot::default();
        let items = build_completion_items(doc, doc.len(), &snap);
        assert!(items.iter().any(|it| it.label == "/mermaid"));
        assert!(items.iter().any(|it| it.label == "/mermaid-seq"));

        let toc_doc = "# Intro\n\n## Deep Dive\n\n/toc";
        let toc_items = build_completion_items(toc_doc, toc_doc.len(), &snap);
        let toc = toc_items.iter().find(|it| it.label == "/toc").unwrap();
        let Some(CompletionTextEdit::Edit(edit)) = &toc.text_edit else {
            panic!("expected text edit");
        };
        assert!(edit.new_text.contains("- [Intro](#intro)"));
        assert!(edit.new_text.contains("  - [Deep Dive](#deep-dive)"));
    }

    #[test]
    fn formats_gfm_table_and_navigates_cells_with_tab_append() {
        let raw = "\u{feff}# Budget\r\n\r\n| Item | Cost | Notes |\r\n| :--- | ---: | :---: |\r\n| Cloud | $120 | `a|b` |\r\n| Domain | $15 | ok |\r\n";
        let table_pos = raw.find("Cloud").unwrap();
        assert!(is_cursor_in_markdown_table(raw, table_pos));
        assert!(!is_cursor_in_markdown_table(raw, 5));

        let (formatted, _, count) = format_gfm_table_at_cursor(raw, table_pos).unwrap();
        assert_eq!(count, 1);
        assert!(formatted.starts_with('\u{feff}'));
        assert!(formatted.contains("\r\n"));
        assert!(formatted.contains("| Item   | Cost | Notes |\r\n"));
        assert!(formatted.contains("| :----- | ---: | :---: |\r\n"));
        assert!(formatted.contains("| Cloud  | $120 | `a|b` |\r\n"));
        assert!(formatted.contains("| Domain |  $15 |  ok   |\r\n"));

        // Tab from `Cloud` -> `$120`
        let cloud_pos = formatted.find("Cloud").unwrap();
        let (_, next_pos) = navigate_table_cell(&formatted, cloud_pos, true).unwrap();
        assert!(formatted[next_pos..].starts_with("$120"));

        // Shift+Tab back to `Cloud`
        let (_, back_pos) = navigate_table_cell(&formatted, next_pos, false).unwrap();
        assert!(formatted[back_pos..].starts_with("Cloud"));

        // Tab from very last cell `ok` appends a new aligned row!
        let ok_pos = formatted.find("ok").unwrap();
        let (with_row, new_row_pos) = navigate_table_cell(&formatted, ok_pos, true).unwrap();
        assert_eq!(with_row.lines().count(), formatted.lines().count() + 1);
        assert!(new_row_pos > ok_pos);
    }

    #[test]
    fn sorts_table_numerically_and_exports_csv_tsv_markdown() {
        let md = "| Name | Score |\n| --- | ---: |\n| Beta | $120 |\n| Alpha | $25 |\n| Gamma | $1,000 |\n";
        let doc = parse_markdown(md);
        let crate::markdown::BlockKind::Table(table) = &doc.blocks[0].kind else {
            panic!("expected table");
        };

        let asc = sort_table_row_indices(table, 1, true);
        assert_eq!(asc, vec![1, 0, 2]); // $25, $120, $1,000
        let desc = sort_table_row_indices(table, 1, false);
        assert_eq!(desc, vec![2, 0, 1]);

        let csv = table_to_csv(table, &asc);
        assert_eq!(csv, "Name,Score\nAlpha,$25\nBeta,$120\nGamma,\"$1,000\"\n");

        let tsv = table_to_tsv(table, &asc);
        assert_eq!(tsv, "Name\tScore\nAlpha\t$25\nBeta\t$120\nGamma\t$1,000\n");

        let exported_md = table_to_markdown(table, &asc);
        assert!(exported_md.contains("| Alpha |    $25 |"));
        assert!(exported_md.contains("| Gamma | $1,000 |"));
    }

    #[test]
    fn structural_table_ops_mutate_rows_cols_alignment_and_sort_cleanly() {
        let raw = "\u{feff}| Name | Score |\r\n| :--- | ---: |\r\n| Beta | $120 |\r\n| Alpha | $25 |\r\n";
        let beta_pos = raw.find("Beta").unwrap();
        let ctx = inspect_table_at_cursor(raw, beta_pos).unwrap();
        assert_eq!(ctx.row_idx, Some(1));
        assert_eq!(ctx.col_idx, 0);
        assert_eq!(ctx.body_rows, 2);
        assert_eq!(ctx.col_count, 2);
        assert_eq!(ctx.active_align, ColumnAlign::Left);

        // Insert column to the right
        let (with_col, cur) = apply_table_edit_op(raw, beta_pos, TableEditOp::InsertColRight).unwrap();
        assert!(with_col.starts_with('\u{feff}'));
        assert!(with_col.contains("\r\n"));
        assert!(with_col.contains("Column 3"));
        let ctx2 = inspect_table_at_cursor(&with_col, cur).unwrap();
        assert_eq!(ctx2.col_count, 3);
        assert_eq!(ctx2.col_idx, 1);

        // Set center alignment on new column
        let (centered, cur2) =
            apply_table_edit_op(&with_col, cur, TableEditOp::SetColAlign(ColumnAlign::Center)).unwrap();
        let ctx3 = inspect_table_at_cursor(&centered, cur2).unwrap();
        assert_eq!(ctx3.active_align, ColumnAlign::Center);

        // Sort numerically by Score column ascending
        let score_pos = centered.find("$120").unwrap();
        let (sorted, _) = apply_table_edit_op(
            &centered,
            score_pos,
            TableEditOp::SortByCol { ascending: true },
        )
        .unwrap();
        let pos_alpha = sorted.find("Alpha").unwrap();
        let pos_beta = sorted.find("Beta").unwrap();
        assert!(pos_alpha < pos_beta);

        // Grid round-trip preserves inline Markdown formatting inside cells
        let md_grid = "| **Title** | Link |\n| --- | :---: |\n| `vmd` | [Docs](https://example.com) |\n";
        let (h, a, r) = parse_raw_gfm_table_grid(md_grid).unwrap();
        assert_eq!(h, vec!["**Title**", "Link"]);
        assert_eq!(a, vec![ColumnAlign::None, ColumnAlign::Center]);
        assert_eq!(r[0], vec!["`vmd`", "[Docs](https://example.com)"]);
        let serialized = serialize_gfm_table_grid(&h, &a, &r, "", "\n");
        assert!(serialized.contains("| **Title** |            Link             |"));
        assert!(serialized.contains("| `vmd`     | [Docs](https://example.com) |"));
    }
}
