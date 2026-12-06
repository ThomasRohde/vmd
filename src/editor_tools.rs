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

use crate::dialects::obsidian::{VaultIndex, VaultTagRow};
use crate::markdown::parse_markdown;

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

    None
}

fn byte_offset_to_lsp_pos(text: &str, offset: usize) -> Position {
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
    }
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
}
