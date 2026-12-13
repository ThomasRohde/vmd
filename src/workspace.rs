//! Surgical AST-aware Markdown mutations and workspace knowledge intelligence.
//!
//! Shared across the headless CLI (`src/cli.rs`), embedded MCP server (`src/mcp.rs`),
//! and live GPUI workspace (`src/app.rs`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cli::heading_slug;
use crate::markdown::{Block, BlockKind, Inline, MarkdownDocument, parse_markdown};
use crate::state::normalize_path;

/// Fast, reliable token estimate for Markdown & code (~4 chars per token).
pub fn approx_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    chars.div_ceil(4)
}

pub fn byte_offset_to_line(content: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(content.len());
    content[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

fn detect_newline(content: &str) -> &'static str {
    if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn normalize_newlines(text: &str, nl: &str) -> String {
    let unix = text.replace("\r\n", "\n");
    if nl == "\r\n" {
        unix.replace('\n', "\r\n")
    } else {
        unix
    }
}

// ============================================================================
// 1. Surgical AST-Aware Section Mutations
// ============================================================================

#[derive(Debug, Clone)]
pub enum SectionWriteOp {
    /// Replace the body (or full heading + body if replacement starts with `#`) of the section.
    Replace(String),
    /// Append Markdown at the end of the section (before the next sibling/parent heading).
    Append(String),
    /// Prepend Markdown right below the section's heading line.
    Prepend(String),
    /// Insert a new sibling section/block immediately after the entire target section.
    InsertAfter(String),
    /// Delete the target section cleanly.
    Delete,
}

#[derive(Debug, Clone, Serialize)]
pub struct SectionMutationOutcome {
    pub operation: &'static str,
    pub heading: String,
    pub level: u8,
    pub old_start_line: usize,
    pub old_end_line: usize,
    pub new_lines_total: usize,
    pub approx_tokens_total: usize,
}

pub fn find_heading_index(doc: &MarkdownDocument, query: &str) -> Option<usize> {
    let q_lower = query.trim().to_ascii_lowercase();
    let q_slug = heading_slug(query);
    doc.headings
        .iter()
        .position(|h| h.text.to_ascii_lowercase() == q_lower || heading_slug(&h.text) == q_slug)
        .or_else(|| {
            doc.headings
                .iter()
                .position(|h| h.text.to_ascii_lowercase().contains(&q_lower))
        })
}

pub fn mutate_section(
    content: &str,
    heading_query: &str,
    op: SectionWriteOp,
) -> Result<(String, SectionMutationOutcome), String> {
    let doc = parse_markdown(content);
    let Some(matched_idx) = find_heading_index(&doc, heading_query) else {
        return Err(format!("no heading found matching `{heading_query}`"));
    };

    let nl = detect_newline(content);
    let had_trailing_nl = content.ends_with('\n');
    let has_bom = content.starts_with('\u{feff}');
    let target = &doc.headings[matched_idx];
    let sec_start = target.source_range.start.min(content.len());
    let heading_line_end = content[sec_start..]
        .find('\n')
        .map(|off| sec_start + off + 1)
        .unwrap_or(content.len());

    let sec_end = doc.headings[matched_idx + 1..]
        .iter()
        .find(|h| h.level <= target.level)
        .map(|h| h.source_range.start.min(content.len()))
        .unwrap_or(content.len());

    let old_start_line = byte_offset_to_line(content, sec_start);
    let trimmed_slice_len = content[sec_start..sec_end].trim_end().len();
    let old_end_line = byte_offset_to_line(content, sec_start + trimmed_slice_len);

    let (updated, op_name) = match op {
        SectionWriteOp::Replace(raw_body) => {
            let clean = normalize_newlines(raw_body.trim(), nl);
            let starts_with_heading = clean.trim_start().starts_with('#');
            let mut out = String::with_capacity(content.len() + clean.len() + 8);
            if starts_with_heading {
                out.push_str(&content[..sec_start]);
                out.push_str(&clean);
            } else {
                out.push_str(&content[..heading_line_end]);
                if !content[..heading_line_end].ends_with('\n') {
                    out.push_str(nl);
                }
                out.push_str(nl);
                if !clean.is_empty() {
                    out.push_str(&clean);
                }
            }
            if sec_end < content.len() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(content[sec_end..].trim_start_matches(['\r', '\n']));
            } else if had_trailing_nl {
                out.push_str(nl);
            }
            (out, "replace")
        }
        SectionWriteOp::Append(extra) => {
            let clean = normalize_newlines(extra.trim(), nl);
            let existing = content[sec_start..sec_end].trim_end_matches(['\r', '\n']);
            let mut out = String::with_capacity(content.len() + clean.len() + 8);
            out.push_str(&content[..sec_start]);
            out.push_str(existing);
            if !clean.is_empty() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(&clean);
            }
            if sec_end < content.len() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(content[sec_end..].trim_start_matches(['\r', '\n']));
            } else if had_trailing_nl {
                out.push_str(nl);
            }
            (out, "append")
        }
        SectionWriteOp::Prepend(extra) => {
            let clean = normalize_newlines(extra.trim(), nl);
            let body_rest = content[heading_line_end..sec_end].trim_matches(['\r', '\n']);
            let mut out = String::with_capacity(content.len() + clean.len() + 8);
            out.push_str(&content[..heading_line_end]);
            if !content[..heading_line_end].ends_with('\n') {
                out.push_str(nl);
            }
            if !clean.is_empty() {
                out.push_str(nl);
                out.push_str(&clean);
            }
            if !body_rest.is_empty() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(body_rest);
            }
            if sec_end < content.len() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(content[sec_end..].trim_start_matches(['\r', '\n']));
            } else if had_trailing_nl {
                out.push_str(nl);
            }
            (out, "prepend")
        }
        SectionWriteOp::InsertAfter(extra) => {
            let clean = normalize_newlines(extra.trim(), nl);
            let existing = content[sec_start..sec_end].trim_end_matches(['\r', '\n']);
            let mut out = String::with_capacity(content.len() + clean.len() + 8);
            out.push_str(&content[..sec_start]);
            out.push_str(existing);
            if !clean.is_empty() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(&clean);
            }
            if sec_end < content.len() {
                out.push_str(nl);
                out.push_str(nl);
                out.push_str(content[sec_end..].trim_start_matches(['\r', '\n']));
            } else if had_trailing_nl {
                out.push_str(nl);
            }
            (out, "insert_after")
        }
        SectionWriteOp::Delete => {
            let before_raw = content[..sec_start].trim_end_matches(['\r', '\n']);
            let before_no_bom = before_raw.strip_prefix('\u{feff}').unwrap_or(before_raw);
            let after = content[sec_end..].trim_start_matches(['\r', '\n']);
            let mut out = String::with_capacity(content.len());
            if has_bom {
                out.push('\u{feff}');
            }
            if !before_no_bom.is_empty() {
                out.push_str(before_no_bom);
                if !after.is_empty() {
                    out.push_str(nl);
                    out.push_str(nl);
                    out.push_str(after);
                } else if had_trailing_nl {
                    out.push_str(nl);
                }
            } else if !after.is_empty() {
                out.push_str(after);
            }
            (out, "delete")
        }
    };

    let outcome = SectionMutationOutcome {
        operation: op_name,
        heading: target.text.clone(),
        level: target.level,
        old_start_line,
        old_end_line,
        new_lines_total: updated.lines().count(),
        approx_tokens_total: approx_tokens(&updated),
    };
    Ok((updated, outcome))
}

// ============================================================================
// 2. YAML Frontmatter Surgical Mutations (Multi-Line YAML Preserving)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrontmatterPropertyEditMode {
    /// Single-line scalar or flat list property that can be safely edited inline.
    /// Carries the initial text to pre-fill in the inline input box.
    Inline(String),
    /// Multi-line nested YAML map, list of maps, or block scalar (e.g. `generated`,
    /// `verified`, `sources`). Carries the 1-based line number of the key in the document.
    StructuredYaml { line: usize },
}

#[derive(Debug, Clone)]
struct RawFrontmatterEntry {
    key: String,
    /// 1-based line number where this top-level key appears in the Markdown document.
    start_line: usize,
    /// Exact original lines belonging to this top-level key (including multi-line
    /// YAML sequences, nested maps, or block scalars) without trailing newlines.
    raw_lines: Vec<String>,
    /// Compact display value for JSON/summary responses.
    display_value: String,
}

fn is_simple_yaml_block_list(raw_lines: &[String]) -> bool {
    let Some(first) = raw_lines.first() else {
        return false;
    };
    let inline_val = first
        .split_once(':')
        .map(|(_, v)| v.trim())
        .unwrap_or_default();
    if !inline_val.is_empty() {
        return false;
    }
    let mut item_count = 0usize;
    for line in &raw_lines[1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(item) = trimmed.strip_prefix("- ") else {
            return false;
        };
        let item = item.trim();
        // A list item like `- id: main-rs` is a list of nested maps, not a flat scalar list.
        if item.contains(": ") || item.ends_with(':') {
            return false;
        }
        item_count += 1;
    }
    item_count > 0
}

fn format_yaml_scalar_for_write(val_trimmed: &str) -> String {
    if val_trimmed.is_empty() {
        return String::new();
    }
    let already_quoted = (val_trimmed.starts_with('"') && val_trimmed.ends_with('"') && val_trimmed.len() >= 2)
        || (val_trimmed.starts_with('\'') && val_trimmed.ends_with('\'') && val_trimmed.len() >= 2);
    let is_flow_collection = (val_trimmed.starts_with('[') && val_trimmed.ends_with(']'))
        || (val_trimmed.starts_with('{') && val_trimmed.ends_with('}'));
    if already_quoted || is_flow_collection {
        return val_trimmed.to_string();
    }
    let starts_special = val_trimmed.starts_with([
        '#', '&', '*', '!', '|', '>', '%', '@', '`', '?', ',', '[', '{',
    ]) || val_trimmed.starts_with("- ");
    let needs_quotes = starts_special
        || val_trimmed.contains(": ")
        || val_trimmed.ends_with(':')
        || val_trimmed.contains(" #");
    if needs_quotes {
        let escaped = val_trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        val_trimmed.to_string()
    }
}

fn parse_flow_list_items(val_trimmed: &str) -> Option<Vec<String>> {
    let inner = val_trimmed.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    let items: Vec<String> = inner
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Some(items)
}

/// Inspects how a frontmatter key should be edited in the interactive Properties card.
pub fn inspect_frontmatter_property_edit_mode(
    content: &str,
    key: &str,
) -> FrontmatterPropertyEditMode {
    let (entries, _) = split_frontmatter_entries(content);
    let Some(entry) = entries
        .iter()
        .find(|e| e.key.eq_ignore_ascii_case(key.trim()))
    else {
        return FrontmatterPropertyEditMode::Inline(String::new());
    };

    let significant_cont_lines = entry
        .raw_lines
        .iter()
        .skip(1)
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .count();

    if significant_cont_lines == 0 {
        let inline_raw = entry
            .raw_lines
            .first()
            .and_then(|l| l.split_once(':'))
            .map(|(_, v)| v.trim())
            .unwrap_or_default();
        if matches!(inline_raw, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
            return FrontmatterPropertyEditMode::StructuredYaml {
                line: entry.start_line,
            };
        }
        let unquoted = if (inline_raw.starts_with('"')
            && inline_raw.ends_with('"')
            && inline_raw.len() >= 2)
            || (inline_raw.starts_with('\'')
                && inline_raw.ends_with('\'')
                && inline_raw.len() >= 2)
        {
            inline_raw[1..inline_raw.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else {
            inline_raw.to_string()
        };
        return FrontmatterPropertyEditMode::Inline(unquoted);
    }

    if is_simple_yaml_block_list(&entry.raw_lines) {
        return FrontmatterPropertyEditMode::Inline(entry.display_value.clone());
    }

    FrontmatterPropertyEditMode::StructuredYaml {
        line: entry.start_line,
    }
}

/// Parses and mutates top-of-file YAML frontmatter cleanly while preserving key order
/// and multi-line YAML structures (lists, nested maps, block scalars) on untouched keys.
pub fn mutate_frontmatter(
    content: &str,
    sets: &[(String, String)],
    deletes: &[String],
) -> (String, Vec<(String, String)>) {
    let nl = detect_newline(content);
    let has_bom = content.starts_with('\u{feff}');
    let had_trailing_nl = content.ends_with('\n');
    let (mut entries, body_rest) = split_frontmatter_entries(content);

    for del in deletes {
        entries.retain(|e| !e.key.eq_ignore_ascii_case(del.trim()));
    }
    for (k, v) in sets {
        let key_trimmed = k.trim().to_string();
        let val_trimmed = v.trim().to_string();
        let yaml_val = format_yaml_scalar_for_write(&val_trimmed);
        let rendered_line = if yaml_val.is_empty() {
            format!("{key_trimmed}:")
        } else {
            format!("{key_trimmed}: {yaml_val}")
        };
        if let Some(existing) = entries
            .iter_mut()
            .find(|e| e.key.eq_ignore_ascii_case(&key_trimmed))
        {
            if is_simple_yaml_block_list(&existing.raw_lines)
                && let Some(items) = parse_flow_list_items(&val_trimmed)
                && !items.is_empty()
            {
                let mut lines = Vec::with_capacity(items.len() + 1);
                lines.push(format!("{}:", existing.key));
                for item in &items {
                    lines.push(format!("  - {}", format_yaml_scalar_for_write(item)));
                }
                existing.raw_lines = lines;
                existing.display_value = format!("[{}]", items.join(", "));
            } else {
                existing.raw_lines = vec![rendered_line];
                existing.display_value = val_trimmed;
            }
        } else {
            entries.push(RawFrontmatterEntry {
                key: key_trimmed,
                start_line: 0,
                raw_lines: vec![rendered_line],
                display_value: val_trimmed,
            });
        }
    }

    let summary: Vec<(String, String)> = entries
        .iter()
        .map(|e| (e.key.clone(), e.display_value.clone()))
        .collect();

    let clean_body_no_bom = body_rest
        .strip_prefix('\u{feff}')
        .unwrap_or(body_rest)
        .trim_start_matches(['\r', '\n']);

    if entries.is_empty() {
        let mut out = String::with_capacity(clean_body_no_bom.len() + 3);
        if has_bom {
            out.push('\u{feff}');
        }
        out.push_str(clean_body_no_bom);
        return (out, summary);
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{feff}');
    }
    out.push_str("---");
    out.push_str(nl);
    for entry in &entries {
        for raw_line in &entry.raw_lines {
            out.push_str(raw_line);
            out.push_str(nl);
        }
    }
    out.push_str("---");
    if !clean_body_no_bom.is_empty() {
        out.push_str(nl);
        out.push_str(nl);
        out.push_str(clean_body_no_bom);
    } else if had_trailing_nl || content.is_empty() {
        out.push_str(nl);
    }
    (out, summary)
}

fn format_yaml_display_value(inline_val: &str, cont_lines: &[String]) -> String {
    let trimmed = inline_val.trim().trim_matches('"').trim_matches('\'');
    if !trimmed.is_empty() && !matches!(trimmed, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
        return trimmed.to_string();
    }
    let list_items: Vec<String> = cont_lines
        .iter()
        .filter_map(|l| {
            let t = l.trim();
            t.strip_prefix("- ")
                .map(|item| item.trim().trim_matches('"').trim_matches('\'').to_string())
        })
        .collect();
    if !list_items.is_empty() {
        return format!("[{}]", list_items.join(", "));
    }
    let joined: Vec<&str> = cont_lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    joined.join(" ")
}

fn split_frontmatter_entries(content: &str) -> (Vec<RawFrontmatterEntry>, &str) {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let after_open = if let Some(s) = stripped.strip_prefix("---\r\n") {
        s
    } else if let Some(s) = stripped.strip_prefix("---\n") {
        s
    } else {
        return (Vec::new(), content);
    };

    let mut offset = 0usize;
    let mut entries: Vec<RawFrontmatterEntry> = Vec::new();
    let mut current_inline_val = String::new();

    for (line_num, line) in (2usize..).zip(after_open.split_inclusive('\n')) {
        let line_no_nl = line.trim_end_matches(['\r', '\n']);
        offset += line.len();
        if line_no_nl == "---" || line_no_nl == "..." {
            if let Some(last) = entries.last_mut() {
                last.display_value =
                    format_yaml_display_value(&current_inline_val, &last.raw_lines[1..]);
            }
            return (entries, &after_open[offset..]);
        }

        let is_indented = line_no_nl.starts_with([' ', '\t']);
        let trimmed = line_no_nl.trim();

        if !is_indented && !trimmed.is_empty() && !trimmed.starts_with('#')
            && let Some((k, v)) = line_no_nl.split_once(':')
        {
            let key = k.trim();
            if !key.is_empty() {
                if let Some(last) = entries.last_mut() {
                    last.display_value =
                        format_yaml_display_value(&current_inline_val, &last.raw_lines[1..]);
                }
                current_inline_val = v.to_string();
                entries.push(RawFrontmatterEntry {
                    key: key.to_string(),
                    start_line: line_num,
                    raw_lines: vec![line_no_nl.to_string()],
                    display_value: String::new(),
                });
                continue;
            }
        }

        // Preserve indented list items, nested YAML mappings, block scalars, or comments
        // attached to the current top-level key.
        if let Some(last) = entries.last_mut() {
            last.raw_lines.push(line_no_nl.to_string());
        }
    }
    (Vec::new(), content)
}

// ============================================================================
// 3. Single-File & Workspace-Wide Task Management
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceTaskItem {
    pub file: String,
    pub index_in_file: usize,
    pub line: usize,
    pub section: Option<String>,
    pub checked: bool,
    pub text: String,
    #[serde(skip)]
    pub source_range: std::ops::Range<usize>,
}

pub fn extract_file_tasks(file_label: &str, content: &str, doc: &MarkdownDocument) -> Vec<WorkspaceTaskItem> {
    let mut items = Vec::new();
    collect_tasks_in_blocks(&doc.blocks, file_label, content, &doc.headings, &mut items);
    items
}

fn enclosing_heading_for_byte(doc_headings: &[crate::markdown::HeadingOutline], byte_pos: usize) -> Option<String> {
    let mut stack: Vec<(u8, &str)> = Vec::new();
    for h in doc_headings {
        if h.source_range.start > byte_pos {
            break;
        }
        while stack.last().is_some_and(|(lvl, _)| *lvl >= h.level) {
            stack.pop();
        }
        stack.push((h.level, h.text.as_str()));
    }
    if stack.is_empty() {
        None
    } else {
        Some(
            stack
                .into_iter()
                .map(|(_, t)| t)
                .collect::<Vec<_>>()
                .join(" › "),
        )
    }
}

fn collect_tasks_in_blocks(
    blocks: &[Block],
    file_label: &str,
    content: &str,
    headings: &[crate::markdown::HeadingOutline],
    out: &mut Vec<WorkspaceTaskItem>,
) {
    for block in blocks {
        match &block.kind {
            BlockKind::List { items, .. } => {
                for item in items {
                    if let Some(checked) = item.checked {
                        let idx = out.len();
                        let line = byte_offset_to_line(content, item.source_range.start);
                        let section = enclosing_heading_for_byte(headings, item.source_range.start);
                        let text = extract_first_block_text(&item.blocks);
                        out.push(WorkspaceTaskItem {
                            file: file_label.to_string(),
                            index_in_file: idx,
                            line,
                            section,
                            checked,
                            text,
                            source_range: item.source_range.clone(),
                        });
                    }
                    collect_tasks_in_blocks(&item.blocks, file_label, content, headings, out);
                }
            }
            BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
                collect_tasks_in_blocks(children, file_label, content, headings, out);
            }
            _ => {}
        }
    }
}

fn extract_first_block_text(blocks: &[Block]) -> String {
    for b in blocks {
        match &b.kind {
            BlockKind::Paragraph(inlines) | BlockKind::Heading { inlines, .. } => {
                return Inline::plain_text(inlines).trim().to_string();
            }
            _ => {}
        }
    }
    String::new()
}

/// Sets or toggles task #`task_index` in `content`. `desired = None` toggles; `Some(true)` checks; `Some(false)` unchecks.
pub fn set_task_state_in_content(
    file_label: &str,
    content: &str,
    task_index: usize,
    desired: Option<bool>,
) -> Result<(String, WorkspaceTaskItem), String> {
    let doc = parse_markdown(content);
    let tasks = extract_file_tasks(file_label, content, &doc);
    let Some(target) = tasks.get(task_index) else {
        return Err(format!(
            "task index {task_index} out of bounds (file has {} tasks)",
            tasks.len()
        ));
    };

    let target_checked = desired.unwrap_or(!target.checked);
    if target_checked == target.checked {
        return Ok((content.to_string(), target.clone()));
    }

    let updated = crate::markdown::toggle_task_checkbox(content, target.source_range.clone())
        .ok_or_else(|| format!("unable to locate checkbox marker for task #{task_index}"))?;
    let mut updated_item = target.clone();
    updated_item.checked = target_checked;
    Ok((updated, updated_item))
}

/// Appends `- [ ] <task_text>` either under a specific heading section or at the end of the file.
pub fn add_task_to_content(
    content: &str,
    task_text: &str,
    under_heading: Option<&str>,
) -> Result<String, String> {
    let nl = detect_newline(content);
    let had_trailing_nl = content.is_empty() || content.ends_with('\n');
    let clean_task = format!("- [ ] {}", task_text.trim());

    if let Some(heading_query) = under_heading {
        let doc = parse_markdown(content);
        let Some(matched_idx) = find_heading_index(&doc, heading_query) else {
            return Err(format!("no heading found matching `{heading_query}`"));
        };
        let target = &doc.headings[matched_idx];
        let sec_start = target.source_range.start.min(content.len());
        let sec_end = doc.headings[matched_idx + 1..]
            .iter()
            .find(|h| h.level <= target.level)
            .map(|h| h.source_range.start.min(content.len()))
            .unwrap_or(content.len());

        let existing = content[sec_start..sec_end].trim_end_matches(['\r', '\n']);
        let last_line = existing.lines().last().unwrap_or("").trim_start();
        let sep = if last_line.starts_with("- [") || last_line.starts_with("* [") {
            nl.to_string()
        } else {
            format!("{nl}{nl}")
        };

        let mut out = String::with_capacity(content.len() + clean_task.len() + 8);
        out.push_str(&content[..sec_start]);
        out.push_str(existing);
        out.push_str(&sep);
        out.push_str(&clean_task);
        if sec_end < content.len() {
            out.push_str(nl);
            out.push_str(nl);
            out.push_str(content[sec_end..].trim_start_matches(['\r', '\n']));
        } else if had_trailing_nl {
            out.push_str(nl);
        }
        Ok(out)
    } else {
        let trimmed = content.trim_end_matches(['\r', '\n']);
        let last_line = trimmed.lines().last().unwrap_or("").trim_start();
        let mut out = trimmed.to_string();
        if !out.is_empty() {
            out.push_str(nl);
            if !(last_line.starts_with("- [") || last_line.starts_with("* [")) {
                out.push_str(nl);
            }
        }
        out.push_str(&clean_task);
        if had_trailing_nl {
            out.push_str(nl);
        }
        Ok(out)
    }
}

/// Returns `true` if `name` is an always-ignored directory name (dot-folders and build/vendor outputs).
pub fn is_always_ignored_dir_name(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "bin"
            | "obj"
            | "target"
            | "node_modules"
            | "dist"
            | "build"
            | "out"
            | "__pycache__"
            | "vendor"
    )
}

#[derive(Debug, Clone)]
struct GitIgnoreRule {
    base_dir: PathBuf,
    negated: bool,
    dir_only: bool,
    anchored: bool,
    pattern: String,
}

fn parse_gitignore_file(base_dir: &Path, path: &Path) -> Vec<GitIgnoreRule> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut rules = Vec::new();
    for raw_line in raw.lines() {
        let line = raw_line.trim_end_matches(['\r', ' ', '\t']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (negated, rest) = if let Some(stripped) = line.strip_prefix('!') {
            (true, stripped)
        } else {
            (false, line)
        };
        let rest = rest.strip_prefix("\\#").or_else(|| rest.strip_prefix("\\!")).unwrap_or(rest);
        if rest.is_empty() {
            continue;
        }
        let dir_only = rest.ends_with('/');
        let without_trailing = rest.trim_end_matches('/');
        if without_trailing.is_empty() {
            continue;
        }
        let (anchored, pat) = if let Some(stripped) = without_trailing.strip_prefix('/') {
            (true, stripped)
        } else {
            (without_trailing.contains('/'), without_trailing)
        };
        rules.push(GitIgnoreRule {
            base_dir: base_dir.to_path_buf(),
            negated,
            dir_only,
            anchored,
            pattern: pat.to_string(),
        });
    }
    rules
}

fn glob_match_segment(pat: &[char], text: &[char]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < text.len() {
        if pi < pat.len() && pat[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if pi < pat.len() && pat[pi] == '?' {
            pi += 1;
            ti += 1;
        } else if pi < pat.len() && pat[pi] == '[' {
            if let Some((matched, next_pi)) = match_char_class(pat, pi, text[ti])
                && matched
            {
                pi = next_pi;
                ti += 1;
                continue;
            }
            if let Some(sp) = star_pi {
                pi = sp + 1;
                star_ti += 1;
                ti = star_ti;
            } else {
                return false;
            }
        } else if pi < pat.len() && chars_eq(pat[pi], text[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == '*' {
        pi += 1;
    }
    pi == pat.len()
}

fn chars_eq(a: char, b: char) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(&b)
    } else {
        a == b
    }
}

fn match_char_class(pat: &[char], start: usize, ch: char) -> Option<(bool, usize)> {
    let mut i = start + 1;
    if i >= pat.len() {
        return None;
    }
    let invert = pat[i] == '!' || pat[i] == '^';
    if invert {
        i += 1;
    }
    let mut matched = false;
    let mut first = true;
    while i < pat.len() {
        if pat[i] == ']' && !first {
            return Some((if invert { !matched } else { matched }, i + 1));
        }
        first = false;
        if i + 2 < pat.len() && pat[i + 1] == '-' && pat[i + 2] != ']' {
            let lo = pat[i];
            let hi = pat[i + 2];
            if (lo..=hi).contains(&ch)
                || (cfg!(windows)
                    && (lo.to_ascii_lowercase()..=hi.to_ascii_lowercase())
                        .contains(&ch.to_ascii_lowercase()))
            {
                matched = true;
            }
            i += 3;
        } else {
            if chars_eq(pat[i], ch) {
                matched = true;
            }
            i += 1;
        }
    }
    None
}

fn glob_match_path(pattern: &str, rel_slash: &str) -> bool {
    let pat_parts: Vec<&str> = pattern.split('/').collect();
    let path_parts: Vec<&str> = rel_slash.split('/').collect();
    match_path_parts(&pat_parts, &path_parts)
}

fn match_path_parts(pat: &[&str], path: &[&str]) -> bool {
    if pat.is_empty() {
        return path.is_empty();
    }
    if pat[0] == "**" {
        if match_path_parts(&pat[1..], path) {
            return true;
        }
        if !path.is_empty() {
            return match_path_parts(pat, &path[1..]);
        }
        return false;
    }
    if path.is_empty() {
        return false;
    }
    let p_chars: Vec<char> = pat[0].chars().collect();
    let t_chars: Vec<char> = path[0].chars().collect();
    if glob_match_segment(&p_chars, &t_chars) {
        match_path_parts(&pat[1..], &path[1..])
    } else {
        false
    }
}

fn is_ignored_by_gitignore(path: &Path, is_dir: bool, rules: &[GitIgnoreRule]) -> bool {
    let mut ignored = false;
    for rule in rules {
        if rule.dir_only && !is_dir {
            continue;
        }
        let Ok(rel) = path.strip_prefix(&rule.base_dir) else {
            continue;
        };
        let rel_slash = rel.to_string_lossy().replace('\\', "/");
        if rel_slash.is_empty() {
            continue;
        }
        let matched = if rule.anchored {
            glob_match_path(&rule.pattern, &rel_slash)
        } else if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
            let p_chars: Vec<char> = rule.pattern.chars().collect();
            let t_chars: Vec<char> = file_name.chars().collect();
            glob_match_segment(&p_chars, &t_chars)
        } else {
            false
        };
        if matched {
            ignored = !rule.negated;
        }
    }
    ignored
}

fn load_ancestor_gitignore_rules(root: &Path) -> Vec<GitIgnoreRule> {
    let abs = normalize_path(root);
    let mut ancestors = Vec::new();
    let mut cur = abs.as_path();
    while let Some(parent) = cur.parent() {
        ancestors.push(parent.to_path_buf());
        if parent.join(".git").exists() {
            break;
        }
        cur = parent;
    }
    ancestors.reverse();
    let mut rules = Vec::new();
    for dir in ancestors {
        let gi = dir.join(".gitignore");
        if gi.is_file() {
            rules.extend(parse_gitignore_file(&dir, &gi));
        }
    }
    rules
}

/// Shared workspace Markdown file walker used by every directory command
/// (`context`, `search`, `graph`, `tasks`, `validate`, `backlinks`, `rename`, `okf`).
///
/// Honors `.gitignore` files (ancestor up to `.git`, root, and nested subdirectories),
/// skips dot-folders (`.git`, `.vs`, `.agents`, etc.), and skips standard build/vendor
/// directories (`bin`, `obj`, `target`, `node_modules`, `dist`, `build`, `out`, `__pycache__`, `vendor`).
pub fn collect_workspace_markdown_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if root.is_file() {
        out.push(root.to_path_buf());
        return out;
    }
    let norm_root = normalize_path(root);
    let mut rules = load_ancestor_gitignore_rules(&norm_root);
    walk_md_dir(&norm_root, &mut rules, &mut out);
    out.sort();
    out
}

fn walk_md_dir(dir: &Path, rules: &mut Vec<GitIgnoreRule>, out: &mut Vec<PathBuf>) {
    let saved_len = rules.len();
    let local_gi = dir.join(".gitignore");
    if local_gi.is_file() {
        rules.extend(parse_gitignore_file(dir, &local_gi));
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        rules.truncate(saved_len);
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_dir = path.is_dir();
        if is_dir && is_always_ignored_dir_name(name) {
            continue;
        }
        if is_ignored_by_gitignore(&path, is_dir, rules) {
            continue;
        }
        if is_dir {
            walk_md_dir(&path, rules, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "md" | "markdown" | "mdown" | "mkd" | "mdx"
                )
            })
        {
            out.push(path);
        }
    }
    rules.truncate(saved_len);
}

pub fn collect_tasks_across_target(target: &Path, todo_only: bool) -> Vec<WorkspaceTaskItem> {
    let files = collect_workspace_markdown_files(target);
    let base = if target.is_dir() {
        Some(target)
    } else {
        target.parent()
    };
    let mut all = Vec::new();
    for file in files {
        let Ok(content) = std::fs::read_to_string(&file) else {
            continue;
        };
        let label = relative_display(&file, base);
        let doc = parse_markdown(&content);
        for item in extract_file_tasks(&label, &content, &doc) {
            if !todo_only || !item.checked {
                all.push(item);
            }
        }
    }
    all
}

/// Formats `path` consistently as a clean forward-slash path:
/// - When `base` is provided and `path` lies inside `base`, returns the root-relative POSIX path
///   (e.g. `external-plugins/Denon.Plugin.AppleTv/README.md`, with no `./` or `.\` prefix).
/// - Otherwise returns a forward-slash normalized path with any leading `./` stripped.
pub fn relative_display(path: &Path, base: Option<&Path>) -> String {
    if let Some(b) = base {
        if let Ok(rel) = path.strip_prefix(b)
            && !rel.as_os_str().is_empty()
        {
            return clean_display_slashes(&rel.to_string_lossy());
        }
        let norm_p = normalize_path(path);
        let norm_b = normalize_path(b);
        if let Ok(rel) = norm_p.strip_prefix(&norm_b)
            && !rel.as_os_str().is_empty()
        {
            return clean_display_slashes(&rel.to_string_lossy());
        }
    }
    clean_display_slashes(&path.to_string_lossy())
}

fn clean_display_slashes(raw: &str) -> String {
    let forward = raw.replace('\\', "/");
    let stripped = forward.strip_prefix("./").unwrap_or(&forward);
    stripped.to_string()
}

// ============================================================================
// 4. Heading-Scoped Workspace Markdown Search
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub file: String,
    #[serde(skip)]
    pub abs_path: PathBuf,
    pub line: usize,
    pub breadcrumb: String,
    pub heading_slug: Option<String>,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceSearchReport {
    pub query: String,
    pub files_scanned: usize,
    pub total_matches: usize,
    pub truncated: bool,
    pub hits: Vec<SearchHit>,
}

pub fn search_markdown(target: &Path, query: &str, max_results: usize) -> WorkspaceSearchReport {
    let trimmed_q = query.trim();
    if trimmed_q.is_empty() {
        return WorkspaceSearchReport {
            query: String::new(),
            files_scanned: 0,
            total_matches: 0,
            truncated: false,
            hits: Vec::new(),
        };
    }

    let terms: Vec<String> = trimmed_q
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let files = collect_workspace_markdown_files(target);
    let base = if target.is_dir() {
        Some(target)
    } else {
        target.parent()
    };

    let mut hits = Vec::new();
    let mut total_matches = 0usize;

    for file in &files {
        let Ok(content) = std::fs::read_to_string(file) else {
            continue;
        };
        let content_lower = content.to_ascii_lowercase();
        if !terms.iter().all(|t| content_lower.contains(t)) {
            continue;
        }

        let doc = parse_markdown(&content);
        let rel = relative_display(file, base);
        let abs = normalize_path(file);

        let mut byte_cursor = 0usize;
        for (line_idx, raw_line) in content.split_inclusive('\n').enumerate() {
            let line_start = byte_cursor;
            byte_cursor += raw_line.len();
            let line_clean = raw_line.trim();
            if line_clean.is_empty() {
                continue;
            }
            let lower = line_clean.to_ascii_lowercase();
            if terms.iter().any(|t| lower.contains(t)) {
                total_matches += 1;
                if hits.len() < max_results {
                    let breadcrumb = enclosing_heading_for_byte(&doc.headings, line_start)
                        .unwrap_or_else(|| "(Top of document)".to_string());
                    let slug = doc
                        .headings
                        .iter()
                        .rfind(|h| h.source_range.start <= line_start)
                        .map(|h| heading_slug(&h.text));
                    let snippet = crate::state::review::compact_excerpt(line_clean, 140);
                    hits.push(SearchHit {
                        file: rel.clone(),
                        abs_path: abs.clone(),
                        line: line_idx + 1,
                        breadcrumb,
                        heading_slug: slug,
                        snippet,
                    });
                }
            }
        }
    }

    WorkspaceSearchReport {
        query: trimmed_q.to_string(),
        files_scanned: files.len(),
        total_matches,
        truncated: total_matches > hits.len(),
        hits,
    }
}

// ============================================================================
// 5. Workspace Markdown Link & Knowledge Graph
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub file: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concept_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub okf_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_stale: bool,
    pub words: usize,
    pub approx_tokens: usize,
    pub headings: usize,
    pub diagrams: usize,
    pub tasks_todo: usize,
    pub tasks_done: usize,
    pub inbound_links: usize,
    pub outbound_links: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub anchor: Option<String>,
    pub broken: bool,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceGraphReport {
    pub root: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub orphan_files: Vec<String>,
    pub broken_edges: usize,
}

impl WorkspaceGraphReport {
    pub fn to_mermaid_flowchart(&self) -> String {
        let mut m = String::from("flowchart LR\n");
        let mut id_map = HashMap::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let m_id = format!("D{i}");
            id_map.insert(n.file.clone(), m_id.clone());
            let safe_label = n.file.replace('"', "'");
            m.push_str(&format!(
                "    {m_id}[\"{safe_label}\\n({} tok)\"]\n",
                n.approx_tokens
            ));
        }
        let mut seen_pairs = HashSet::new();
        for edge in &self.edges {
            let from_id = id_map.get(&edge.from).cloned().unwrap_or_else(|| "EXT".to_string());
            if let Some(to_id) = id_map.get(&edge.to) {
                if seen_pairs.insert((from_id.clone(), to_id.clone(), edge.broken)) {
                    if edge.broken {
                        m.push_str(&format!("    {from_id} -. broken .-> {to_id}\n"));
                    } else {
                        m.push_str(&format!("    {from_id} --> {to_id}\n"));
                    }
                }
            } else if edge.broken {
                let miss_id = format!("M{}", seen_pairs.len());
                let safe_to = edge.to.replace('"', "'");
                if seen_pairs.insert((from_id.clone(), safe_to.clone(), true)) {
                    m.push_str(&format!("    {miss_id}([\"{safe_to} (missing)\"])\n"));
                    m.push_str(&format!("    {from_id} -. broken .-> {miss_id}\n"));
                }
            }
        }
        m
    }
}

pub fn build_markdown_graph(root: &Path) -> WorkspaceGraphReport {
    let norm_root = normalize_path(root);
    let base = if norm_root.is_dir() {
        norm_root.as_path()
    } else {
        norm_root.parent().unwrap_or(norm_root.as_path())
    };
    let files = collect_workspace_markdown_files(&norm_root);

    let mut path_to_rel: HashMap<PathBuf, String> = HashMap::new();
    let mut file_slugs: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut node_map: BTreeMap<String, GraphNode> = BTreeMap::new();
    type RawFileLinks = (String, PathBuf, Vec<(String, usize)>);
    let mut raw_links_per_file: Vec<RawFileLinks> = Vec::new();

    for file in &files {
        let norm = normalize_path(file);
        let rel = relative_display(&norm, Some(base));
        path_to_rel.insert(norm.clone(), rel.clone());

        let Ok(content) = std::fs::read_to_string(&norm) else {
            continue;
        };
        let doc = parse_markdown(&content);
        let slugs: HashSet<String> = doc
            .headings
            .iter()
            .map(|h| heading_slug(&h.text))
            .filter(|s| !s.is_empty())
            .collect();
        file_slugs.insert(norm.clone(), slugs);
        let okf_meta = doc
            .frontmatter
            .as_ref()
            .map(crate::dialects::okf::parse_okf_frontmatter);
        let okf_role_enum =
            crate::dialects::okf::classify_okf_file_role(&rel, okf_meta.as_ref());
        let okf_role = if matches!(
            okf_role_enum,
            crate::dialects::okf::OkfFileRole::Other
        ) {
            None
        } else {
            Some(okf_role_enum.as_str().to_string())
        };
        let title = okf_meta
            .as_ref()
            .and_then(|m| m.title.clone())
            .or_else(|| doc.headings.first().map(|h| h.text.clone()))
            .unwrap_or_else(|| rel.clone());
        let concept_type = okf_meta.as_ref().and_then(|m| m.concept_type.clone());
        let description = okf_meta.as_ref().and_then(|m| m.description.clone());
        let status = okf_meta
            .as_ref()
            .filter(|m| m.status_explicit)
            .map(|m| m.status.as_str().to_string());
        let is_stale = okf_meta.as_ref().is_some_and(|m| m.is_stale);
        let tasks = extract_file_tasks(&rel, &content, &doc);
        let tasks_done = tasks.iter().filter(|t| t.checked).count();
        let tasks_todo = tasks.len().saturating_sub(tasks_done);

        let mut links = Vec::new();
        collect_block_links(&doc.blocks, &content, &mut links);
        raw_links_per_file.push((rel.clone(), norm, links));

        node_map.insert(
            rel.clone(),
            GraphNode {
                id: heading_slug(&rel),
                file: rel,
                title,
                concept_type,
                description,
                okf_role,
                status,
                is_stale,
                words: doc.stats.words,
                approx_tokens: approx_tokens(&content),
                headings: doc.headings.len(),
                diagrams: doc.stats.diagram_count,
                tasks_todo,
                tasks_done,
                inbound_links: 0,
                outbound_links: 0,
            },
        );
    }

    let mut edges = Vec::new();
    let mut inbound_counts: HashMap<String, usize> = HashMap::new();
    let mut outbound_counts: HashMap<String, usize> = HashMap::new();
    let vault_index = crate::dialects::obsidian::VaultIndex::build(base);

    for (from_rel, from_abs, links) in raw_links_per_file {
        // Also incorporate Obsidian [[wikilinks]] & ![[embeds]] into the workspace knowledge graph
        if let Ok(content) = std::fs::read_to_string(&from_abs) {
            let doc = parse_markdown(&content);
            let (obs_refs, _) = crate::dialects::obsidian::collect_obsidian_metadata(&doc, &content);
            for r in obs_refs {
                if r.target.is_empty() {
                    continue;
                }
                if let Some(resolved) = vault_index.resolve(&r.target, Some(&from_abs)) {
                    if !crate::state::explorer::is_markdown_path(&resolved) {
                        continue;
                    }
                    let to_rel = path_to_rel
                        .get(&resolved)
                        .cloned()
                        .unwrap_or_else(|| relative_display(&resolved, Some(base)));
                    *outbound_counts.entry(from_rel.clone()).or_insert(0) += 1;
                    *inbound_counts.entry(to_rel.clone()).or_insert(0) += 1;
                    edges.push(GraphEdge {
                        from: from_rel.clone(),
                        to: to_rel,
                        anchor: r.anchor,
                        broken: false,
                        line: r.line,
                    });
                } else {
                    // Only count broken wikilink edge if it looks like a note (no non-md asset extension)
                    let ext = Path::new(&r.target)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.to_ascii_lowercase());
                    if ext.is_none() || matches!(ext.as_deref(), Some("md" | "markdown" | "mdx")) {
                        *outbound_counts.entry(from_rel.clone()).or_insert(0) += 1;
                        edges.push(GraphEdge {
                            from: from_rel.clone(),
                            to: r.target,
                            anchor: r.anchor,
                            broken: true,
                            line: r.line,
                        });
                    }
                }
            }
        }

        for (url, line) in links {
            let Some(resolved) = crate::dialects::okf::resolve_markdown_link_path(
                &url,
                Some(&from_abs),
                Some(base),
            ) else {
                continue;
            };
            let candidate = resolved.path;
            let anchor_part = resolved.anchor;
            let ext_is_md = candidate
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "md" | "markdown" | "mdown" | "mkd" | "mdx"
                    )
                });
            if !ext_is_md {
                continue;
            }

            let norm_cand = normalize_path(&candidate);
            let mut broken = !candidate.exists();
            if !broken
                && let Some(anchor) = &anchor_part
            {
                let slug = heading_slug(anchor);
                if !slug.is_empty()
                    && let Some(target_slugs) = file_slugs.get(&norm_cand)
                    && !target_slugs.contains(&slug)
                {
                    broken = true;
                }
            }
            let to_rel = if candidate.exists() {
                path_to_rel
                    .get(&norm_cand)
                    .cloned()
                    .unwrap_or_else(|| relative_display(&norm_cand, Some(base)))
            } else {
                relative_display(&candidate, Some(base))
            };

            *outbound_counts.entry(from_rel.clone()).or_insert(0) += 1;
            if !broken {
                *inbound_counts.entry(to_rel.clone()).or_insert(0) += 1;
            }
            edges.push(GraphEdge {
                from: from_rel.clone(),
                to: to_rel,
                anchor: anchor_part,
                broken,
                line,
            });
        }
    }

    let mut nodes: Vec<GraphNode> = node_map.into_values().collect();
    for n in &mut nodes {
        n.inbound_links = inbound_counts.get(&n.file).copied().unwrap_or(0);
        n.outbound_links = outbound_counts.get(&n.file).copied().unwrap_or(0);
    }

    let orphan_files: Vec<String> = nodes
        .iter()
        .filter(|n| {
            n.inbound_links == 0
                && n.outbound_links == 0
                && !n.file.eq_ignore_ascii_case("README.md")
        })
        .map(|n| n.file.clone())
        .collect();
    let broken_edges = edges.iter().filter(|e| e.broken).count();

    WorkspaceGraphReport {
        root: relative_display(&norm_root, None),
        nodes,
        edges,
        orphan_files,
        broken_edges,
    }
}

fn collect_block_links(blocks: &[Block], content: &str, out: &mut Vec<(String, usize)>) {
    for b in blocks {
        match &b.kind {
            BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                let mut cursor = b.source_range.start;
                collect_inlines_links(inlines, content, &b.source_range, &mut cursor, out);
            }
            BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
                collect_block_links(children, content, out);
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_block_links(&item.blocks, content, out);
                }
            }
            BlockKind::Table(t) => {
                let mut cursor = b.source_range.start;
                for h in &t.headers {
                    collect_inlines_links(h, content, &b.source_range, &mut cursor, out);
                }
                for row in &t.rows {
                    for cell in row {
                        collect_inlines_links(cell, content, &b.source_range, &mut cursor, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_inlines_links(
    inlines: &[Inline],
    content: &str,
    range: &std::ops::Range<usize>,
    cursor: &mut usize,
    out: &mut Vec<(String, usize)>,
) {
    let start = range.start.min(content.len());
    let end = range.end.min(content.len());
    for inline in inlines {
        match inline {
            Inline::Link { url, children, .. } => {
                let search_from = (*cursor).max(start).min(end);
                let line = if !url.is_empty() && search_from < end {
                    if let Some(rel) = content[search_from..end].find(url.as_str()) {
                        let abs = search_from + rel;
                        *cursor = abs + url.len();
                        byte_offset_to_line(content, abs)
                    } else if let Some(rel) = content[start..end].find(url.as_str()) {
                        byte_offset_to_line(content, start + rel)
                    } else {
                        byte_offset_to_line(content, start)
                    }
                } else {
                    byte_offset_to_line(content, start)
                };
                out.push((url.clone(), line));
                collect_inlines_links(children, content, range, cursor, out);
            }
            Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strikethrough(c) => {
                collect_inlines_links(c, content, range, cursor, out);
            }
            _ => {}
        }
    }
}

// ============================================================================
// 6. Token-Budgeted Agent Context Pack (`vmd context`)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct ContextDocSummary {
    pub file: String,
    pub role: &'static str,
    pub approx_tokens: usize,
    pub frontmatter: Option<Vec<(String, String)>>,
    pub outline: Vec<ContextHeadingSummary>,
    pub open_tasks: Vec<String>,
    pub diagrams: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextHeadingSummary {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextPackReport {
    pub root: String,
    pub token_budget: usize,
    pub pack_approx_tokens: usize,
    pub total_repo_doc_tokens: usize,
    pub total_markdown_files: usize,
    pub open_tasks_total: usize,
    pub documents: Vec<ContextDocSummary>,
}

fn classify_doc_priority(rel_path: &str) -> (u8, &'static str) {
    let lower = rel_path.to_ascii_lowercase();
    let base = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    match base {
        "agents.md" | "claude.md" | "gemini.md" | "copilot-instructions.md" => (0, "agent-rules"),
        "plan.md" | "implementation_plan.md" | "spec.md" | "rfc.md" => (1, "active-spec"),
        "tasks.md" | "todo.md" | "roadmap.md" => (2, "task-board"),
        "architecture.md" | "design.md" => (3, "architecture"),
        "readme.md" => {
            if !lower.contains('/') {
                (4, "root-readme")
            } else {
                (7, "module-readme")
            }
        }
        "contributing.md" => (6, "contributing"),
        "changelog.md" => (8, "changelog"),
        _ if lower.starts_with("docs/") || lower.contains("/adr") => (5, "documentation"),
        _ => (9, "markdown"),
    }
}

pub fn build_context_pack(target: &Path, token_budget: usize) -> ContextPackReport {
    let norm = normalize_path(target);
    let base = if norm.is_dir() {
        norm.as_path()
    } else {
        norm.parent().unwrap_or(norm.as_path())
    };
    let files = collect_workspace_markdown_files(&norm);

    let mut ranked: Vec<(u8, &'static str, String, PathBuf)> = files
        .into_iter()
        .map(|p| {
            let rel = relative_display(&p, Some(base));
            let (prio, role) = classify_doc_priority(&rel);
            (prio, role, rel, p)
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));

    let total_markdown_files = ranked.len();
    let mut total_repo_doc_tokens = 0usize;
    let mut open_tasks_total = 0usize;
    let mut pack_approx_tokens = 0usize;
    let mut documents = Vec::new();

    for (_prio, role, rel, path) in ranked {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let file_tokens = approx_tokens(&content);
        total_repo_doc_tokens += file_tokens;

        let doc = parse_markdown(&content);
        let tasks = extract_file_tasks(&rel, &content, &doc);
        let open_tasks: Vec<String> = tasks
            .into_iter()
            .filter(|t| !t.checked)
            .map(|t| format!("L{}: {}", t.line, t.text))
            .collect();
        open_tasks_total += open_tasks.len();

        let outline: Vec<ContextHeadingSummary> = doc
            .headings
            .iter()
            .filter(|h| h.level <= 3)
            .take(24)
            .map(|h| ContextHeadingSummary {
                level: h.level,
                text: h.text.clone(),
                slug: heading_slug(&h.text),
                line: byte_offset_to_line(&content, h.source_range.start),
            })
            .collect();

        let summary = ContextDocSummary {
            file: rel,
            role,
            approx_tokens: file_tokens,
            frontmatter: doc.frontmatter.map(|fm| fm.entries),
            outline,
            open_tasks: open_tasks.into_iter().take(12).collect(),
            diagrams: doc.stats.diagram_count,
        };
        let summary_cost = serde_json::to_string(&summary)
            .map(|s| approx_tokens(&s))
            .unwrap_or(80);
        if pack_approx_tokens + summary_cost <= token_budget || documents.is_empty() {
            pack_approx_tokens += summary_cost;
            documents.push(summary);
        }
    }

    ContextPackReport {
        root: relative_display(&norm, None),
        token_budget,
        pack_approx_tokens,
        total_repo_doc_tokens,
        total_markdown_files,
        open_tasks_total,
        documents,
    }
}

// ============================================================================
// Multi-File Workspace Find & Replace (`Ctrl+Shift+H`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct ReplaceMatchItem {
    #[allow(dead_code)]
    pub file_rel: String,
    pub abs_path: PathBuf,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line_preview: String,
    pub replaced_preview: String,
}

#[derive(Debug, Clone)]
pub struct ReplaceFileGroup {
    pub file_rel: String,
    pub abs_path: PathBuf,
    pub matches: Vec<ReplaceMatchItem>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceReplacePlan {
    #[allow(dead_code)]
    pub query: String,
    pub replacement: String,
    #[allow(dead_code)]
    pub case_sensitive: bool,
    #[allow(dead_code)]
    pub whole_word: bool,
    pub files: Vec<ReplaceFileGroup>,
    pub total_matches: usize,
    #[allow(dead_code)]
    pub truncated: bool,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn find_literal_matches_in_text(
    text: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let bytes = text.as_bytes();

    if case_sensitive {
        let mut start = 0usize;
        while let Some(rel) = text[start..].find(query) {
            let s = start + rel;
            let e = s + query.len();
            let boundary_ok = !whole_word
                || ((s == 0 || !is_word_byte(bytes[s - 1]))
                    && (e == bytes.len() || !is_word_byte(bytes[e])));
            if boundary_ok {
                ranges.push((s, e));
            }
            start = e.max(s + 1);
            while start < text.len() && !text.is_char_boundary(start) {
                start += 1;
            }
        }
    } else if text.is_ascii() && query.is_ascii() {
        let hay = text.to_ascii_lowercase();
        let needle = query.to_ascii_lowercase();
        let mut start = 0usize;
        while let Some(rel) = hay[start..].find(&needle) {
            let s = start + rel;
            let e = s + needle.len();
            let boundary_ok = !whole_word
                || ((s == 0 || !is_word_byte(bytes[s - 1]))
                    && (e == bytes.len() || !is_word_byte(bytes[e])));
            if boundary_ok {
                ranges.push((s, e));
            }
            start = e.max(s + 1);
        }
    } else {
        let needle_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        let char_indices: Vec<(usize, char)> = text.char_indices().collect();
        let mut ci = 0usize;
        while ci < char_indices.len() {
            let mut matched_len = 0usize;
            let mut ok = true;
            let mut ni = 0usize;
            let mut cur = ci;
            while ni < needle_chars.len() {
                if cur >= char_indices.len() {
                    ok = false;
                    break;
                }
                let lower: Vec<char> = char_indices[cur].1.to_lowercase().collect();
                if ni + lower.len() > needle_chars.len()
                    || lower[..] != needle_chars[ni..ni + lower.len()]
                {
                    ok = false;
                    break;
                }
                ni += lower.len();
                cur += 1;
                matched_len += 1;
            }
            if ok && matched_len > 0 {
                let s = char_indices[ci].0;
                let e = if cur < char_indices.len() {
                    char_indices[cur].0
                } else {
                    text.len()
                };
                let boundary_ok = !whole_word
                    || ((s == 0 || !is_word_byte(bytes[s - 1]))
                        && (e == bytes.len() || !is_word_byte(bytes[e])));
                if boundary_ok {
                    ranges.push((s, e));
                    ci = cur;
                    continue;
                }
            }
            ci += 1;
        }
    }

    ranges
}

/// Scans workspace Markdown files (using the unified `.gitignore`-aware walker) and builds a
/// per-file / per-match preview plan ready for selective or bulk replacement.
pub fn plan_workspace_replace(
    target: &Path,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    max_matches: usize,
) -> WorkspaceReplacePlan {
    if query.is_empty() {
        return WorkspaceReplacePlan {
            query: String::new(),
            replacement: replacement.to_string(),
            case_sensitive,
            whole_word,
            files: Vec::new(),
            total_matches: 0,
            truncated: false,
        };
    }

    let files = collect_workspace_markdown_files(target);
    let base = if target.is_dir() {
        Some(target)
    } else {
        target.parent()
    };

    let mut groups = Vec::new();
    let mut total_matches = 0usize;
    let mut kept_matches = 0usize;
    let mut truncated = false;

    for file in &files {
        let Ok(content) = std::fs::read_to_string(file) else {
            continue;
        };
        let ranges = find_literal_matches_in_text(&content, query, case_sensitive, whole_word);
        if ranges.is_empty() {
            continue;
        }
        let rel = relative_display(file, base);
        let abs = normalize_path(file);
        let mut items = Vec::new();

        for (s, e) in ranges {
            total_matches += 1;
            if kept_matches >= max_matches {
                truncated = true;
                continue;
            }
            kept_matches += 1;
            let line = byte_offset_to_line(&content, s);
            let line_start = content[..s].rfind('\n').map_or(0, |i| i + 1);
            let line_end = content[e..].find('\n').map_or(content.len(), |i| e + i);
            let raw_line = content[line_start..line_end].trim_end_matches('\r');
            let rel_s = s.saturating_sub(line_start).min(raw_line.len());
            let rel_e = e.saturating_sub(line_start).min(raw_line.len());
            let mut replaced_line = String::with_capacity(raw_line.len() + replacement.len());
            replaced_line.push_str(&raw_line[..rel_s]);
            replaced_line.push_str(replacement);
            replaced_line.push_str(&raw_line[rel_e..]);

            items.push(ReplaceMatchItem {
                file_rel: rel.clone(),
                abs_path: abs.clone(),
                line,
                byte_start: s,
                byte_end: e,
                line_preview: raw_line.trim().to_string(),
                replaced_preview: replaced_line.trim().to_string(),
            });
        }

        if !items.is_empty() {
            groups.push(ReplaceFileGroup {
                file_rel: rel,
                abs_path: abs,
                matches: items,
            });
        }
    }

    WorkspaceReplacePlan {
        query: query.to_string(),
        replacement: replacement.to_string(),
        case_sensitive,
        whole_word,
        files: groups,
        total_matches,
        truncated,
    }
}

/// Applies selected byte ranges inside `abs_path` in reverse order, preserving UTF-8 BOM,
/// CRLF/LF line endings, and all untouched bytes verbatim.
pub fn apply_workspace_replace_matches(
    abs_path: &Path,
    byte_ranges: &[(usize, usize)],
    replacement: &str,
) -> Result<usize, String> {
    if byte_ranges.is_empty() {
        return Ok(0);
    }
    let mut content =
        std::fs::read_to_string(abs_path).map_err(|e| format!("Failed to read file: {e}"))?;
    let mut sorted = byte_ranges.to_vec();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mut applied = 0usize;
    let mut last_start = usize::MAX;
    for (s, e) in sorted {
        if s > e || e > content.len() || e > last_start {
            continue;
        }
        if !content.is_char_boundary(s) || !content.is_char_boundary(e) {
            continue;
        }
        content.replace_range(s..e, replacement);
        last_start = s;
        applied += 1;
    }

    if applied > 0 {
        std::fs::write(abs_path, content).map_err(|e| format!("Failed to write file: {e}"))?;
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surgical_section_mutations_preserve_neighbors() {
        let src = "# Title\n\nIntro.\n\n## Architecture\n\nOld body.\n\n### Sub\n\nSub details.\n\n## Roadmap\n\n- [ ] Ship v0.2\n";
        let (replaced, info) = mutate_section(
            src,
            "architecture",
            SectionWriteOp::Replace("New clean architecture body.".to_string()),
        )
        .unwrap();
        assert_eq!(info.heading, "Architecture");
        assert!(replaced.contains("## Architecture\n\nNew clean architecture body."));
        assert!(replaced.contains("## Roadmap\n\n- [ ] Ship v0.2"));
        assert!(!replaced.contains("Old body."));

        let (appended, _) = mutate_section(
            &replaced,
            "Roadmap",
            SectionWriteOp::Append("- [ ] Add MCP server".to_string()),
        )
        .unwrap();
        assert!(appended.contains("- [ ] Ship v0.2\n\n- [ ] Add MCP server"));

        let (deleted, _) =
            mutate_section(&appended, "Architecture", SectionWriteOp::Delete).unwrap();
        assert!(!deleted.contains("## Architecture"));
        assert!(deleted.contains("# Title"));
        assert!(deleted.contains("## Roadmap"));
    }

    #[test]
    fn workspace_find_and_replace_supports_selective_apply_preserving_bom_and_crlf() {
        let dir = std::env::temp_dir().join(format!(
            "vmd_ws_replace_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let f1 = dir.join("a.md");
        let f2 = dir.join("b.md");
        std::fs::write(&f1, "\u{feff}# Alpha\r\nfoo bar foo_extra FOO\r\n").unwrap();
        std::fs::write(&f2, "Keep foo here.\n").unwrap();

        let plan = plan_workspace_replace(&dir, "foo", "baz", false, true, 100);
        assert_eq!(plan.total_matches, 3);
        assert_eq!(plan.files.len(), 2);

        let a_group = plan.files.iter().find(|g| g.file_rel == "a.md").unwrap();
        assert_eq!(a_group.matches.len(), 2);
        let first = &a_group.matches[0];
        let count = apply_workspace_replace_matches(
            &a_group.abs_path,
            &[(first.byte_start, first.byte_end)],
            "baz",
        )
        .unwrap();
        assert_eq!(count, 1);

        let updated = std::fs::read_to_string(&f1).unwrap();
        assert_eq!(updated, "\u{feff}# Alpha\r\nbaz bar foo_extra FOO\r\n");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frontmatter_preserves_multiline_yaml_lists() {
        let src = "---\ntitle: Agent Guidelines\nstatus: active\ntags:\n  - agents\n  - workflow\n---\n\n# Body\n\nKeep me.\n";
        let (updated, entries) = mutate_frontmatter(
            src,
            &[("status".to_string(), "reviewed".to_string())],
            &[],
        );
        assert!(updated.contains("status: reviewed\n"));
        assert!(updated.contains("tags:\n  - agents\n  - workflow\n"));
        assert!(updated.contains("# Body\n\nKeep me.\n"));
        assert!(entries.iter().any(|(k, v)| k == "tags" && v == "[agents, workflow]"));

        // Parser also reports multi-line YAML lists cleanly
        let parsed = parse_markdown(&updated);
        let fm = parsed.frontmatter.expect("frontmatter should parse");
        assert!(fm.entries.iter().any(|(k, v)| k == "tags" && v == "[agents, workflow]"));
    }

    #[test]
    fn frontmatter_and_task_mutations_work() {
        let src = "# Spec\n\n## Tasks\n\n- [ ] First task\n- [x] Done task\n";
        let (with_fm, entries) = mutate_frontmatter(
            src,
            &[
                ("status".to_string(), "in-review".to_string()),
                ("owner".to_string(), "thomas".to_string()),
            ],
            &[],
        );
        assert_eq!(entries.len(), 2);
        assert!(with_fm.starts_with("---\nstatus: in-review\nowner: thomas\n---\n\n# Spec"));

        let (added_task, _) = add_task_to_content(&with_fm, "Third task", Some("Tasks"))
            .map(|s| (s, ()))
            .unwrap();
        assert!(added_task.contains("- [x] Done task\n- [ ] Third task"));

        let (checked, item) =
            set_task_state_in_content("SPEC.md", &added_task, 0, Some(true)).unwrap();
        assert!(item.checked);
        assert!(checked.contains("- [x] First task"));
    }

    #[test]
    fn inspects_and_mutates_inline_and_structured_okf_frontmatter_safely() {
        let src = "\
---
type: Architecture
title: \"Cold-Open: Frame-1\"
tags:
  - performance
  - startup
status: stable
generated:
  by: machine:antigravity
  at: 2026-12-06T12:11:00Z
sources:
  - id: main-rs
    resource: https://github.com/ThomasRohde/vmd/blob/master/src/main.rs
    title: VMD binary entry point
---

# Cold-Open
";
        assert_eq!(
            inspect_frontmatter_property_edit_mode(src, "type"),
            FrontmatterPropertyEditMode::Inline("Architecture".to_string())
        );
        assert_eq!(
            inspect_frontmatter_property_edit_mode(src, "title"),
            FrontmatterPropertyEditMode::Inline("Cold-Open: Frame-1".to_string())
        );
        assert_eq!(
            inspect_frontmatter_property_edit_mode(src, "tags"),
            FrontmatterPropertyEditMode::Inline("[performance, startup]".to_string())
        );
        assert_eq!(
            inspect_frontmatter_property_edit_mode(src, "generated"),
            FrontmatterPropertyEditMode::StructuredYaml { line: 8 }
        );
        assert_eq!(
            inspect_frontmatter_property_edit_mode(src, "sources"),
            FrontmatterPropertyEditMode::StructuredYaml { line: 11 }
        );

        // Editing a title with `: ` auto-quotes it safely, and editing a block-list preserves block style
        // while leaving nested `generated` and `sources` untouched.
        let (updated, _) = mutate_frontmatter(
            src,
            &[
                ("title".to_string(), "VMD: Fast Cold-Open".to_string()),
                ("tags".to_string(), "[performance, startup, gpui]".to_string()),
                ("status".to_string(), "draft".to_string()),
            ],
            &[],
        );
        assert!(updated.contains("title: \"VMD: Fast Cold-Open\"\n"));
        assert!(updated.contains("tags:\n  - performance\n  - startup\n  - gpui\n"));
        assert!(updated.contains("status: draft\n"));
        assert!(updated.contains("generated:\n  by: machine:antigravity\n  at: 2026-12-06T12:11:00Z\n"));
        assert!(updated.contains("sources:\n  - id: main-rs\n"));
    }

    #[test]
    fn shared_walker_respects_gitignore_dot_folders_and_build_outputs() {
        let dir = std::env::temp_dir().join(format!("vmd_walker_rules_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::create_dir_all(dir.join("external-plugins").join("plugin-a")).unwrap();
        std::fs::create_dir_all(dir.join("nested").join("secret")).unwrap();
        std::fs::create_dir_all(dir.join("ignored_dir")).unwrap();
        std::fs::create_dir_all(dir.join(".agents").join("skills")).unwrap();
        std::fs::create_dir_all(dir.join(".vs")).unwrap();
        std::fs::create_dir_all(dir.join("App").join("bin").join("Debug")).unwrap();
        std::fs::create_dir_all(dir.join("App").join("obj").join("Release")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules").join("pkg")).unwrap();

        std::fs::write(
            dir.join(".gitignore"),
            "# Build & generated docs\n[Bb]in/\n[Oo]bj/\n*.generated.md\n!keep.generated.md\nignored_dir/\n",
        )
        .unwrap();
        std::fs::write(dir.join("nested").join(".gitignore"), "secret/\n").unwrap();

        // Included Markdown files (6 total)
        std::fs::write(dir.join("README.md"), "# Root\n\nSee [Guide](docs/guide.md).\n").unwrap();
        std::fs::write(dir.join("TODO.md"), "# Tasks\n\n- [ ] Ship walker\n").unwrap();
        std::fs::write(dir.join("docs").join("guide.md"), "# Guide\n\nWalker rules.\n").unwrap();
        std::fs::write(
            dir.join("external-plugins").join("plugin-a").join("CHANGELOG.md"),
            "# Changelog\n\n## [1.0.0]\n\n### Added\n- Initial\n",
        )
        .unwrap();
        std::fs::write(dir.join("keep.generated.md"), "# Kept\n\nNegated gitignore rule.\n").unwrap();
        std::fs::write(dir.join("nested").join("visible.md"), "# Visible\n\nKept.\n").unwrap();

        // Ignored files (must NOT be walked)
        std::fs::write(dir.join("draft.generated.md"), "# Ignored wildcard\n").unwrap();
        std::fs::write(dir.join("ignored_dir").join("notes.md"), "# Ignored dir\n").unwrap();
        std::fs::write(dir.join("nested").join("secret").join("hidden.md"), "# Nested ignored\n")
            .unwrap();
        std::fs::write(dir.join(".agents").join("skills").join("SKILL.md"), "# Dot folder\n")
            .unwrap();
        std::fs::write(dir.join(".vs").join("notes.md"), "# Dot folder\n").unwrap();
        std::fs::write(
            dir.join("App").join("bin").join("Debug").join("README.md"),
            "# Build output bin\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("App").join("obj").join("Release").join("NOTES.md"),
            "# Build output obj\n",
        )
        .unwrap();
        std::fs::write(dir.join("target").join("doc.md"), "# Rust target\n").unwrap();
        std::fs::write(
            dir.join("node_modules").join("pkg").join("README.md"),
            "# Node modules\n",
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "Not markdown\n").unwrap();

        let walked: Vec<String> = collect_workspace_markdown_files(&dir)
            .iter()
            .map(|p| relative_display(p, Some(&dir)))
            .collect();
        let expected = vec![
            "README.md".to_string(),
            "TODO.md".to_string(),
            "docs/guide.md".to_string(),
            "external-plugins/plugin-a/CHANGELOG.md".to_string(),
            "keep.generated.md".to_string(),
            "nested/visible.md".to_string(),
        ];
        assert_eq!(walked, expected);

        // All directory-scoped workspace analyzers agree on the exact same 6 files
        let ctx = build_context_pack(&dir, 20_000);
        let search = search_markdown(&dir, "walker", 50);
        let graph = build_markdown_graph(&dir);
        let tasks = collect_tasks_across_target(&dir, false);
        let backlinks =
            crate::dialects::obsidian::collect_backlinks(&dir, &dir.join("docs").join("guide.md"));

        assert_eq!(ctx.total_markdown_files, 6);
        assert_eq!(search.files_scanned, 6);
        assert_eq!(graph.nodes.len(), 6);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].file, "TODO.md");
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].source_rel, "README.md");

        // No Windows backslashes or `./` prefixes leak into reported paths
        assert!(!ctx.root.contains('\\'));
        assert!(!graph.root.contains('\\'));
        for doc in &ctx.documents {
            assert!(!doc.file.contains('\\') && !doc.file.starts_with("./"));
        }
        for node in &graph.nodes {
            assert!(!node.file.contains('\\') && !node.file.starts_with("./"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
