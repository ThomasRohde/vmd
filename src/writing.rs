//! Offline-first pure-Rust Spell & Grammar Checking (`harper-core`) with optional
//! LanguageTool HTTP (`/v2/check`) multi-language backend.
//!
//! Integrates natively with `gpui-kit`'s `Editor` (`SpellChecker` red wavy squiggles,
//! `DiagnosticSet` amber/blue grammar & style squiggles + hover popovers, `CodeActionProvider`
//! `Ctrl+.` quick fixes, and right-click context menu suggestions) as well as VMD's View mode
//! wavy underlines and Status Bar Writing Suggestions popover.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::Result;
use gpui_kit::component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_kit::component::input::{
    CodeActionProvider, EditorState, Position, SpellChecker, default_context_menu,
};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::{Action, App, Entity, SharedString, Task, Window};
use harper_core::linting::{LintGroup, LintKind, Linter, Suggestion};
use harper_core::parsers::Markdown as HarperMarkdown;
use harper_core::spell::{Dictionary, FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect as HarperDialect, DictWordMetadata, Document as HarperDocument};
use lsp_types::{CodeAction, CodeActionKind, Range as LspRange, TextEdit, Uri, WorkspaceEdit};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::workspace::byte_offset_to_line;

/// Spell & grammar checking engine selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WritingEngine {
    /// Built-in pure-Rust offline engine (`harper-core`) with native Markdown & Obsidian wikilink support.
    #[default]
    Harper,
    /// Optional HTTP LanguageTool server (`/v2/check`, e.g. `http://localhost:8081` or `https://api.languagetool.org`)
    /// for 30+ languages.
    LanguageTool,
}

impl WritingEngine {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Harper => "Harper (Offline Rust)",
            Self::LanguageTool => "LanguageTool Server",
        }
    }
}

/// English regional dialect for the offline Harper engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WritingDialect {
    #[default]
    American,
    British,
    Canadian,
    Australian,
    Indian,
}

impl WritingDialect {
    pub const fn label(self) -> &'static str {
        match self {
            Self::American => "American (en-US)",
            Self::British => "British (en-GB)",
            Self::Canadian => "Canadian (en-CA)",
            Self::Australian => "Australian (en-AU)",
            Self::Indian => "Indian (en-IN)",
        }
    }

    pub fn to_harper(self) -> HarperDialect {
        match self {
            Self::American => HarperDialect::American,
            Self::British => HarperDialect::British,
            Self::Canadian => HarperDialect::Canadian,
            Self::Australian => HarperDialect::Australian,
            Self::Indian => HarperDialect::Indian,
        }
    }
}

/// Built-in LanguageTool language presets selectable in Settings.
pub const LANGUAGETOOL_LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Auto-Detect"),
    ("en-US", "English (US)"),
    ("en-GB", "English (UK)"),
    ("da-DK", "Danish"),
    ("de-DE", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("nl", "Dutch"),
];

pub const DEFAULT_LANGUAGETOOL_URL: &str = "http://localhost:8081";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WritingIssueKind {
    Spelling,
    Grammar,
    Style,
}

impl WritingIssueKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Spelling => "Spelling",
            Self::Grammar => "Grammar",
            Self::Style => "Style",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingSuggestion {
    /// Human-readable menu/chip label (e.g. `"the"`, `"Remove"`, `"Insert “,”"`).
    pub label: String,
    /// Exact text that replaces `issue.byte_range`.
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingIssue {
    pub kind: WritingIssueKind,
    /// Exact UTF-8 byte range in the full Markdown document.
    pub byte_range: Range<usize>,
    /// 1-based line number in the full Markdown document.
    pub line: usize,
    /// Original offending slice in the document.
    pub original: String,
    /// Explanation shown in hover popovers, context menu headers, and the suggestions popover.
    pub message: String,
    /// Rule / lint category identifier.
    pub rule_id: String,
    /// Ranked replacement suggestions (best first).
    pub suggestions: Vec<WritingSuggestion>,
}

/// Snapshot of settings needed to run a background writing check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritingCheckConfig {
    pub engine: WritingEngine,
    pub spell_check: bool,
    pub grammar_check: bool,
    pub dialect: WritingDialect,
    pub languagetool_url: String,
    pub languagetool_language: String,
}

impl WritingCheckConfig {
    pub fn is_enabled(&self) -> bool {
        self.spell_check || self.grammar_check
    }
}

// ============================================================================
// Persistent Custom User Dictionary (`<config_dir>/vmd/dictionary.txt`)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct UserDictionary {
    words: Vec<String>,
    lower_set: HashSet<String>,
}

impl UserDictionary {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("dictionary.txt"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::storage_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let mut dict = Self::default();
        if let Ok(raw) = std::fs::read_to_string(path) {
            for line in raw.lines() {
                let w = line.trim();
                if !w.is_empty() && !w.starts_with('#') {
                    let lower = w.to_lowercase();
                    if dict.lower_set.insert(lower) {
                        dict.words.push(w.to_string());
                    }
                }
            }
            dict.words.sort_by_key(|w| w.to_lowercase());
        }
        dict
    }

    pub fn save(&self) {
        if let Some(path) = Self::storage_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for w in &self.words {
            out.push_str(w);
            out.push('\n');
        }
        let tmp = path.with_extension("txt.tmp");
        std::fs::write(&tmp, &out)?;
        if std::fs::rename(&tmp, path).is_err() {
            std::fs::write(path, &out)?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }

    pub fn add_word(&mut self, word: &str) -> bool {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return false;
        }
        let lower = trimmed.to_lowercase();
        if self.lower_set.insert(lower) {
            self.words.push(trimmed.to_string());
            self.words.sort_by_key(|w| w.to_lowercase());
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub fn contains(&self, word: &str) -> bool {
        self.lower_set.contains(&word.trim().to_lowercase())
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }
}

// ============================================================================
// Core Checking Pipeline (Harper Pure-Rust + LanguageTool HTTP)
// ============================================================================

/// Returns the byte offset immediately after a leading YAML frontmatter block (`---\n...\n---`),
/// or `0` when the document has no top-of-file YAML frontmatter.
pub fn skip_yaml_frontmatter_bytes(text: &str) -> usize {
    let bom_len = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let rest = &text[bom_len..];
    let after_open = if let Some(s) = rest.strip_prefix("---\r\n") {
        s
    } else if let Some(s) = rest.strip_prefix("---\n") {
        s
    } else {
        return 0;
    };
    let open_len = rest.len() - after_open.len();
    let mut offset = 0usize;
    for line in after_open.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        offset += line.len();
        if trimmed == "---" || trimmed == "..." {
            return bom_len + open_len + offset;
        }
    }
    0
}

fn build_char_to_byte_map(s: &str) -> Vec<usize> {
    let mut map: Vec<usize> = s.char_indices().map(|(b, _)| b).collect();
    map.push(s.len());
    map
}

/// Runs spell & grammar checking over a Markdown document using the configured engine.
pub fn check_markdown_writing(
    text: &str,
    cfg: &WritingCheckConfig,
    user_words: &[String],
    ignored_words: &HashSet<String>,
) -> Result<Vec<WritingIssue>, String> {
    if !cfg.is_enabled() || text.trim().is_empty() {
        return Ok(Vec::new());
    }
    match cfg.engine {
        WritingEngine::Harper => Ok(check_with_harper(text, cfg, user_words, ignored_words)),
        WritingEngine::LanguageTool => {
            check_with_languagetool(text, cfg, user_words, ignored_words)
        }
    }
}

fn check_with_harper(
    text: &str,
    cfg: &WritingCheckConfig,
    user_words: &[String],
    ignored_words: &HashSet<String>,
) -> Vec<WritingIssue> {
    let fm_offset = skip_yaml_frontmatter_bytes(text);
    let body = &text[fm_offset..];
    if body.trim().is_empty() {
        return Vec::new();
    }

    let mut merged = MergedDictionary::new();
    if !user_words.is_empty() {
        let mut user_dict = MutableDictionary::new();
        for w in user_words {
            user_dict.append_word_str(w, DictWordMetadata::default());
        }
        merged.add_dictionary(Arc::new(user_dict));
    }
    merged.add_dictionary(FstDictionary::curated());
    let dict = Arc::new(merged);

    let parser = HarperMarkdown::default();
    let document = HarperDocument::new(body, &parser, dict.as_ref());
    let mut linter = LintGroup::new_curated(dict, cfg.dialect.to_harper());
    let lints = linter.lint(&document);

    let char_to_byte = build_char_to_byte_map(body);
    let user_lower: HashSet<String> = user_words.iter().map(|w| w.to_lowercase()).collect();

    let mut issues = Vec::new();
    for lint in lints {
        let kind = classify_harper_lint_kind(lint.lint_kind);
        match kind {
            WritingIssueKind::Spelling if !cfg.spell_check => continue,
            WritingIssueKind::Grammar | WritingIssueKind::Style if !cfg.grammar_check => continue,
            _ => {}
        }

        let Some(&rel_start) = char_to_byte.get(lint.span.start) else {
            continue;
        };
        let Some(&rel_end) = char_to_byte.get(lint.span.end) else {
            continue;
        };
        if rel_start >= rel_end || rel_end > body.len() {
            continue;
        }
        let abs_start = fm_offset + rel_start;
        let abs_end = fm_offset + rel_end;
        if !text.is_char_boundary(abs_start) || !text.is_char_boundary(abs_end) {
            continue;
        }
        let original = text[abs_start..abs_end].to_string();
        let orig_lower = original.trim().to_lowercase();
        if ignored_words.contains(&orig_lower) {
            continue;
        }
        if kind == WritingIssueKind::Spelling && user_lower.contains(&orig_lower) {
            continue;
        }

        let mut suggestions: Vec<WritingSuggestion> = Vec::new();
        let mut seen_repl = HashSet::new();
        for s in lint.suggestions.iter().take(6) {
            let ws = match s {
                Suggestion::ReplaceWith(chars) => {
                    let repl: String = chars.iter().collect();
                    WritingSuggestion {
                        label: repl.clone(),
                        replacement: repl,
                    }
                }
                Suggestion::Remove => WritingSuggestion {
                    label: "Remove".to_string(),
                    replacement: String::new(),
                },
                Suggestion::InsertAfter(chars) => {
                    let ins: String = chars.iter().collect();
                    WritingSuggestion {
                        label: format!("Insert “{ins}”"),
                        replacement: format!("{original}{ins}"),
                    }
                }
            };
            if seen_repl.insert(ws.replacement.clone()) {
                suggestions.push(ws);
            }
        }

        let line = byte_offset_to_line(text, abs_start);
        issues.push(WritingIssue {
            kind,
            byte_range: abs_start..abs_end,
            line,
            original,
            message: lint.message,
            rule_id: lint.lint_kind.to_string_key(),
            suggestions,
        });
    }

    issues.sort_by(|a, b| {
        a.byte_range
            .start
            .cmp(&b.byte_range.start)
            .then_with(|| a.byte_range.end.cmp(&b.byte_range.end))
    });
    issues
}

fn classify_harper_lint_kind(kind: LintKind) -> WritingIssueKind {
    match kind {
        LintKind::Spelling | LintKind::Typo => WritingIssueKind::Spelling,
        LintKind::Style
        | LintKind::Readability
        | LintKind::Enhancement
        | LintKind::Redundancy
        | LintKind::WordChoice
        | LintKind::Regionalism => WritingIssueKind::Style,
        _ => WritingIssueKind::Grammar,
    }
}

/// Masks YAML frontmatter, fenced code blocks, inline backtick spans, and URLs with spaces of
/// identical character count so LanguageTool checks prose without shifting char offsets.
pub fn mask_markdown_non_prose_preserving_offsets(text: &str) -> String {
    let fm_offset = skip_yaml_frontmatter_bytes(text);
    let mut out = String::with_capacity(text.len());
    for ch in text[..fm_offset].chars() {
        out.push(if ch == '\n' || ch == '\r' { ch } else { ' ' });
    }

    let mut in_fence = false;
    let mut fence_ch = '`';
    let mut fence_len = 0usize;

    for line in text[fm_offset..].split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence_marker = detect_fence_marker(trimmed);
        if let Some((fc, fl)) = fence_marker {
            if !in_fence {
                in_fence = true;
                fence_ch = fc;
                fence_len = fl;
            } else if fc == fence_ch && fl >= fence_len && trimmed[fl..].trim().is_empty() {
                in_fence = false;
            }
            for ch in line.chars() {
                out.push(if ch == '\n' || ch == '\r' { ch } else { ' ' });
            }
            continue;
        }
        if in_fence {
            for ch in line.chars() {
                out.push(if ch == '\n' || ch == '\r' { ch } else { ' ' });
            }
            continue;
        }

        // Mask inline `code` spans and Markdown link destinations `(url)` while keeping char counts identical
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i] == '`' {
                let start = i;
                while i < chars.len() && chars[i] == '`' {
                    i += 1;
                }
                let ticks = i - start;
                let mut closed = false;
                while i < chars.len() {
                    if chars[i] == '`' {
                        let c_start = i;
                        while i < chars.len() && chars[i] == '`' {
                            i += 1;
                        }
                        if i - c_start == ticks {
                            closed = true;
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                if closed {
                    for _ in start..i {
                        out.push(' ');
                    }
                } else {
                    for &c in &chars[start..start + ticks] {
                        out.push(c);
                    }
                    i = start + ticks;
                }
                continue;
            }

            // Mask Markdown link URLs `](...)` so URLs/file paths aren't spellchecked
            if chars[i] == ']' && i + 1 < chars.len() && chars[i + 1] == '(' {
                out.push(']');
                out.push('(');
                i += 2;
                while i < chars.len() && chars[i] != ')' && chars[i] != '\n' && chars[i] != '\r' {
                    out.push(' ');
                    i += 1;
                }
                continue;
            }

            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn detect_fence_marker(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        Some((first, count))
    } else {
        None
    }
}

fn check_with_languagetool(
    text: &str,
    cfg: &WritingCheckConfig,
    user_words: &[String],
    ignored_words: &HashSet<String>,
) -> Result<Vec<WritingIssue>, String> {
    let base = cfg.languagetool_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("LanguageTool server URL is empty".to_string());
    }
    let endpoint = if base.ends_with("/v2/check") {
        base.to_string()
    } else {
        format!("{base}/v2/check")
    };
    let lang = if cfg.languagetool_language.trim().is_empty() {
        "auto"
    } else {
        cfg.languagetool_language.trim()
    };

    let masked = mask_markdown_non_prose_preserving_offsets(text);
    // Cap payload to 60 KB for public LanguageTool API friendliness
    let check_slice = if masked.len() > 60_000 {
        let mut end = 60_000;
        while end > 0 && !masked.is_char_boundary(end) {
            end -= 1;
        }
        &masked[..end]
    } else {
        masked.as_str()
    };

    let raw_json = post_languagetool_check(&endpoint, check_slice, lang)?;
    parse_languagetool_response(text, &raw_json, cfg, user_words, ignored_words)
}

fn post_languagetool_check(endpoint: &str, text: &str, language: &str) -> Result<String, String> {
    let mut cmd = std::process::Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--max-time",
        "10",
        "--request",
        "POST",
        "--header",
        "Accept: application/json",
        "--data-urlencode",
        &format!("language={language}"),
        "--data-urlencode",
        "text@-",
        endpoint,
    ])
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to launch curl.exe for LanguageTool: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("LanguageTool request failed: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("LanguageTool server error (exit {})", output.status)
        } else {
            format!("LanguageTool error: {stderr}")
        });
    }
    String::from_utf8(output.stdout)
        .map_err(|e| format!("LanguageTool returned invalid UTF-8: {e}"))
}

pub fn parse_languagetool_response(
    original_text: &str,
    raw_json: &str,
    cfg: &WritingCheckConfig,
    user_words: &[String],
    ignored_words: &HashSet<String>,
) -> Result<Vec<WritingIssue>, String> {
    let parsed: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("invalid LanguageTool JSON: {e}"))?;
    let Some(matches) = parsed.get("matches").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let char_to_byte = build_char_to_byte_map(original_text);
    let user_lower: HashSet<String> = user_words.iter().map(|w| w.to_lowercase()).collect();
    let mut issues = Vec::new();

    for m in matches {
        let Some(offset) = m.get("offset").and_then(Value::as_u64).map(|v| v as usize) else {
            continue;
        };
        let Some(length) = m.get("length").and_then(Value::as_u64).map(|v| v as usize) else {
            continue;
        };
        if length == 0 {
            continue;
        }
        let Some(&abs_start) = char_to_byte.get(offset) else {
            continue;
        };
        let Some(&abs_end) = char_to_byte.get(offset + length) else {
            continue;
        };
        if abs_start >= abs_end || abs_end > original_text.len() {
            continue;
        }

        let rule_obj = m.get("rule");
        let issue_type = rule_obj
            .and_then(|r| r.get("issueType"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let category_id = rule_obj
            .and_then(|r| r.get("category"))
            .and_then(|c| c.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_uppercase();
        let rule_id = rule_obj
            .and_then(|r| r.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("LANGUAGETOOL")
            .to_string();

        let kind = if issue_type == "misspelling" || category_id == "TYPOS" {
            WritingIssueKind::Spelling
        } else if issue_type == "style" || category_id == "STYLE" {
            WritingIssueKind::Style
        } else {
            WritingIssueKind::Grammar
        };

        match kind {
            WritingIssueKind::Spelling if !cfg.spell_check => continue,
            WritingIssueKind::Grammar | WritingIssueKind::Style if !cfg.grammar_check => continue,
            _ => {}
        }

        let original = original_text[abs_start..abs_end].to_string();
        let orig_lower = original.trim().to_lowercase();
        if ignored_words.contains(&orig_lower) {
            continue;
        }
        if kind == WritingIssueKind::Spelling && user_lower.contains(&orig_lower) {
            continue;
        }

        let message = m
            .get("shortMessage")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| m.get("message").and_then(Value::as_str))
            .unwrap_or("Writing suggestion")
            .to_string();

        let mut suggestions = Vec::new();
        if let Some(repls) = m.get("replacements").and_then(Value::as_array) {
            for r in repls.iter().take(6) {
                if let Some(val) = r.get("value").and_then(Value::as_str) {
                    let label = if val.is_empty() {
                        "Remove".to_string()
                    } else {
                        val.to_string()
                    };
                    suggestions.push(WritingSuggestion {
                        label,
                        replacement: val.to_string(),
                    });
                }
            }
        }

        let line = byte_offset_to_line(original_text, abs_start);
        issues.push(WritingIssue {
            kind,
            byte_range: abs_start..abs_end,
            line,
            original,
            message,
            rule_id,
            suggestions,
        });
    }

    issues.sort_by(|a, b| {
        a.byte_range
            .start
            .cmp(&b.byte_range.start)
            .then_with(|| a.byte_range.end.cmp(&b.byte_range.end))
    });
    Ok(issues)
}

/// Applies a single writing suggestion cleanly to a Markdown string, preserving exact bytes
/// outside `byte_range` (UTF-8 BOM, CRLF line endings, trailing newline).
pub fn apply_writing_suggestion_to_text(
    content: &str,
    byte_range: Range<usize>,
    replacement: &str,
) -> Option<String> {
    if byte_range.start > byte_range.end
        || byte_range.end > content.len()
        || !content.is_char_boundary(byte_range.start)
        || !content.is_char_boundary(byte_range.end)
    {
        return None;
    }
    let mut out = String::with_capacity(content.len() + replacement.len());
    out.push_str(&content[..byte_range.start]);
    out.push_str(replacement);
    out.push_str(&content[byte_range.end..]);
    Some(out)
}

// ============================================================================
// GPUI Kit Editor Integration (Squigglies, Code Actions & Right-Click Menu)
// ============================================================================

/// Shared per-tab writing state accessed by `VmdSpellChecker`, `VmdWritingCodeActionProvider`,
/// and the editor right-click context menu builder.
#[derive(Debug, Default)]
pub struct TabWritingShared {
    pub issues: Vec<WritingIssue>,
    pub show_squigglies: bool,
    pub spell_check: bool,
}

/// Custom actions dispatched from the Editor right-click context menu for spelling & grammar fixes.
#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = vmd_writing, no_json)]
pub struct ApplyWritingFixAction {
    pub start: usize,
    pub end: usize,
    pub replacement: SharedString,
}

#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = vmd_writing, no_json)]
pub struct LearnWritingWordAction {
    pub word: SharedString,
}

#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = vmd_writing, no_json)]
pub struct IgnoreWritingWordAction {
    pub word: SharedString,
}

/// Native `gpui-kit` `SpellChecker` powering red wavy underlines for spelling issues.
pub struct VmdSpellChecker {
    pub shared: Arc<RwLock<TabWritingShared>>,
    pub user_dict: Arc<RwLock<UserDictionary>>,
}

impl SpellChecker for VmdSpellChecker {
    fn misspelled_words(&self, text: &str, _cx: &App) -> Vec<Range<usize>> {
        let Ok(guard) = self.shared.read() else {
            return Vec::new();
        };
        if !guard.show_squigglies || !guard.spell_check {
            return Vec::new();
        }
        guard
            .issues
            .iter()
            .filter(|i| i.kind == WritingIssueKind::Spelling)
            .filter(|i| {
                i.byte_range.start < i.byte_range.end
                    && i.byte_range.end <= text.len()
                    && text.is_char_boundary(i.byte_range.start)
                    && text.is_char_boundary(i.byte_range.end)
            })
            .map(|i| i.byte_range.clone())
            .collect()
    }

    fn guesses(&self, word: &str, _cx: &App) -> Vec<SharedString> {
        if let Ok(guard) = self.shared.read()
            && let Some(issue) = guard
                .issues
                .iter()
                .find(|i| i.kind == WritingIssueKind::Spelling && i.original == word)
            && !issue.suggestions.is_empty()
        {
            return issue
                .suggestions
                .iter()
                .map(|s| SharedString::from(s.replacement.clone()))
                .collect();
        }
        let chars: Vec<char> = word.chars().collect();
        let dict = FstDictionary::curated();
        dict.fuzzy_match(&chars, 2, 5)
            .into_iter()
            .map(|m| SharedString::from(m.word.iter().collect::<String>()))
            .collect()
    }

    fn learn(&self, word: &str, _cx: &mut App) {
        if let Ok(mut dict) = self.user_dict.write()
            && dict.add_word(word)
        {
            dict.save();
        }
        let lower = word.trim().to_lowercase();
        if let Ok(mut guard) = self.shared.write() {
            guard.issues.retain(|i| {
                !(i.kind == WritingIssueKind::Spelling && i.original.trim().to_lowercase() == lower)
            });
        }
    }
}

/// Native `gpui-kit` `CodeActionProvider` powering `Ctrl+.` / "Show Code Actions" quick fixes
/// for every spelling, grammar, and style issue under the caret or selection.
pub struct VmdWritingCodeActionProvider {
    pub shared: Arc<RwLock<TabWritingShared>>,
}

impl CodeActionProvider for VmdWritingCodeActionProvider {
    fn id(&self) -> SharedString {
        "vmd-writing".into()
    }

    fn code_actions(
        &self,
        state: Entity<EditorState>,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<CodeAction>>> {
        let issues: Vec<WritingIssue> = self
            .shared
            .read()
            .map(|g| g.issues.clone())
            .unwrap_or_default();
        if issues.is_empty() {
            return Task::ready(Ok(Vec::new()));
        }

        let text = state.read(cx).value().to_string();
        let uri: Uri = "file:///vmd-document.md".parse().unwrap();
        let mut actions = Vec::new();

        for issue in &issues {
            let overlaps = issue.byte_range.start <= range.end && range.start <= issue.byte_range.end;
            if !overlaps {
                continue;
            }
            let lsp_range = LspRange {
                start: byte_offset_to_lsp_position(&text, issue.byte_range.start),
                end: byte_offset_to_lsp_position(&text, issue.byte_range.end),
            };
            for s in &issue.suggestions {
                #[allow(clippy::mutable_key_type)]
                let mut changes = HashMap::new();
                changes.insert(
                    uri.clone(),
                    vec![TextEdit {
                        range: lsp_range,
                        new_text: s.replacement.clone(),
                    }],
                );
                let title = if s.replacement.is_empty() {
                    format!("{}: Remove “{}”", issue.kind.label(), issue.original)
                } else {
                    format!("{}: Replace with “{}”", issue.kind.label(), s.label)
                };
                actions.push(CodeAction {
                    title,
                    kind: Some(CodeActionKind::QUICKFIX),
                    edit: Some(WorkspaceEdit {
                        changes: Some(changes),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            }
        }
        Task::ready(Ok(actions))
    }

    fn perform_code_action(
        &self,
        state: Entity<EditorState>,
        action: CodeAction,
        _push_to_history: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<()>> {
        if let Some(changes) = action.edit.and_then(|e| e.changes)
            && let Some(edits) = changes.values().next()
        {
            let edits_vec = edits.clone();
            state.update(cx, |editor, cx| {
                editor.apply_lsp_edits(&edits_vec, window, cx);
            });
        }
        Task::ready(Ok(()))
    }
}

/// Pushes Grammar (Warning amber wavy) and Style (Info blue wavy) diagnostics into `EditorState`,
/// or clears all diagnostics when `show_squigglies` is false.
pub fn sync_editor_writing_diagnostics(
    editor: &mut EditorState,
    issues: &[WritingIssue],
    show_squigglies: bool,
) {
    let rope = editor.text().clone();
    let Some(diag_set) = editor.diagnostics_mut() else {
        return;
    };
    diag_set.reset(&rope);
    if !show_squigglies {
        return;
    }

    let full_text = rope.to_string();
    for issue in issues {
        // Spelling issues already get GPUI Kit's native red wavy underline via `VmdSpellChecker`.
        if issue.kind == WritingIssueKind::Spelling {
            continue;
        }
        if issue.byte_range.start >= issue.byte_range.end || issue.byte_range.end > full_text.len()
        {
            continue;
        }
        let start = byte_offset_to_lsp_position(&full_text, issue.byte_range.start);
        let end = byte_offset_to_lsp_position(&full_text, issue.byte_range.end);
        let severity = match issue.kind {
            WritingIssueKind::Grammar => DiagnosticSeverity::Warning,
            WritingIssueKind::Style => DiagnosticSeverity::Info,
            WritingIssueKind::Spelling => DiagnosticSeverity::Error,
        };
        let suggestion_hint = if !issue.suggestions.is_empty() {
            let preview: Vec<&str> = issue
                .suggestions
                .iter()
                .take(3)
                .map(|s| s.label.as_str())
                .collect();
            format!(
                "{}\n\nSuggestions: {} *(Right-click or press `Ctrl+.` to apply)*",
                issue.message,
                preview.join(" · ")
            )
        } else {
            issue.message.clone()
        };
        diag_set.push(
            Diagnostic::new(start..end, suggestion_hint)
                .with_severity(severity)
                .with_code(issue.rule_id.clone())
                .with_source(issue.kind.label()),
        );
    }
}

/// Builds the Editor right-click context menu with context-aware spelling & grammar suggestions
/// directly above the standard Cut/Copy/Paste/Select All items.
pub fn build_editor_writing_context_menu(
    mut menu: NativeMenu,
    editor: &EditorState,
    shared: &Arc<RwLock<TabWritingShared>>,
) -> NativeMenu {
    let offset = editor.context_menu_offset().unwrap_or_else(|| editor.cursor());
    let issue_opt = shared.read().ok().and_then(|g| {
        g.issues
            .iter()
            .find(|i| i.byte_range.start <= offset && offset <= i.byte_range.end)
            .cloned()
    });

    if let Some(issue) = issue_opt {
        let header = format!(
            "{}: {}",
            issue.kind.label(),
            crate::state::review::compact_excerpt(&issue.message, 68)
        );
        menu = menu.menu_with_disabled(
            header,
            true,
            Box::new(IgnoreWritingWordAction {
                word: SharedString::default(),
            }),
        );

        if issue.suggestions.is_empty() {
            menu = menu.menu_with_disabled(
                "No suggestions available",
                true,
                Box::new(IgnoreWritingWordAction {
                    word: SharedString::default(),
                }),
            );
        } else {
            for s in issue.suggestions.iter().take(6) {
                let item_label = if s.replacement.is_empty() {
                    format!("Remove “{}”", issue.original)
                } else {
                    format!("Replace with “{}”", s.label)
                };
                menu = menu.menu(
                    item_label,
                    Box::new(ApplyWritingFixAction {
                        start: issue.byte_range.start,
                        end: issue.byte_range.end,
                        replacement: SharedString::from(s.replacement.clone()),
                    }),
                );
            }
        }

        menu = menu.separator();
        if issue.kind == WritingIssueKind::Spelling {
            menu = menu.menu(
                format!("Add “{}” to Dictionary", issue.original),
                Box::new(LearnWritingWordAction {
                    word: SharedString::from(issue.original.clone()),
                }),
            );
        }
        menu = menu
            .menu(
                format!("Ignore “{}” (Session)", issue.original),
                Box::new(IgnoreWritingWordAction {
                    word: SharedString::from(issue.original),
                }),
            )
            .separator();
    }

    default_context_menu(menu, editor.context_menu_capabilities())
}

pub fn byte_offset_to_lsp_position(text: &str, offset: usize) -> Position {
    let clamped = offset.min(text.len());
    let prefix = &text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let col_utf16 = prefix[line_start..].encode_utf16().count() as u32;
    Position::new(line, col_utf16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_harper_cfg() -> WritingCheckConfig {
        WritingCheckConfig {
            engine: WritingEngine::Harper,
            spell_check: true,
            grammar_check: true,
            dialect: WritingDialect::American,
            languagetool_url: DEFAULT_LANGUAGETOOL_URL.to_string(),
            languagetool_language: "auto".to_string(),
        }
    }

    #[test]
    fn harper_detects_spelling_and_grammar_while_skipping_frontmatter_and_code() {
        let doc = "\
---
title: MyCustmOkfTitle
status: draft
---

# Overview

This is an test with a speling mistake.

```rust
let teh_var = an_identifier;
```
";
        let cfg = default_harper_cfg();
        let issues = check_markdown_writing(doc, &cfg, &[], &HashSet::new()).unwrap();

        // Should NOT flag YAML frontmatter (`MyCustmOkfTitle`) or fenced Rust code (`teh_var`)
        assert!(
            issues.iter().all(|i| i.original != "MyCustmOkfTitle" && i.original != "teh_var"),
            "unexpected frontmatter/code lints: {issues:?}"
        );

        // Should catch spelling error (`speling`) with suggestion `spelling`
        let spell = issues
            .iter()
            .find(|i| i.kind == WritingIssueKind::Spelling && i.original == "speling")
            .expect("expected spelling issue for `speling`");
        assert!(
            spell.suggestions.iter().any(|s| s.replacement == "spelling"),
            "expected `spelling` suggestion, got {:?}",
            spell.suggestions
        );
        assert_eq!(&doc[spell.byte_range.clone()], "speling");

        // Should catch grammar error (`an test` -> `a`)
        let grammar = issues
            .iter()
            .find(|i| i.kind == WritingIssueKind::Grammar && i.original.contains("an"))
            .expect("expected grammar issue for `an test`");
        assert!(
            !grammar.suggestions.is_empty(),
            "expected grammar suggestion for `an test`"
        );

        // Applying a suggestion preserves exact bytes everywhere else
        let fixed = apply_writing_suggestion_to_text(doc, spell.byte_range.clone(), "spelling")
            .expect("apply suggestion");
        assert!(fixed.contains("with a spelling mistake."));
        assert!(fixed.contains("let teh_var = an_identifier;"));

        // Learning the word suppresses the spelling issue
        let learned = vec!["speling".to_string()];
        let after_learn = check_markdown_writing(doc, &cfg, &learned, &HashSet::new()).unwrap();
        assert!(
            after_learn
                .iter()
                .all(|i| !(i.kind == WritingIssueKind::Spelling && i.original == "speling"))
        );
    }

    #[test]
    fn user_dictionary_persists_roundtrip_and_deduplicates_case_insensitively() {
        let dir = std::env::temp_dir().join(format!("vmd_dict_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("dictionary.txt");

        let mut dict = UserDictionary::default();
        assert!(dict.add_word("GPUI"));
        assert!(!dict.add_word("gpui"));
        assert!(dict.add_word("Mermaid"));
        dict.save_to(&path).unwrap();

        let loaded = UserDictionary::load_from(&path);
        assert!(loaded.contains("gpui"));
        assert!(loaded.contains("Mermaid"));
        assert_eq!(loaded.words().len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn languagetool_response_parser_maps_char_offsets_and_filters_rules() {
        let src = "\u{feff}---\r\ntitle: Spec\r\n---\r\n\r\nHello — teh world.\r\n";
        // Verify masking preserves exact char length
        let masked = mask_markdown_non_prose_preserving_offsets(src);
        assert_eq!(masked.chars().count(), src.chars().count());

        let teh_char_offset = src
            .char_indices()
            .enumerate()
            .find(|(_, (b, _))| src[*b..].starts_with("teh"))
            .map(|(ci, _)| ci)
            .unwrap();

        let fake_json = serde_json::json!({
            "matches": [
                {
                    "message": "Possible spelling mistake found.",
                    "shortMessage": "Spelling mistake",
                    "offset": teh_char_offset,
                    "length": 3,
                    "replacements": [{ "value": "the" }, { "value": "tea" }],
                    "rule": {
                        "id": "MORFOLOGIK_RULE_EN_US",
                        "issueType": "misspelling",
                        "category": { "id": "TYPOS" }
                    }
                }
            ]
        })
        .to_string();

        let cfg = WritingCheckConfig {
            engine: WritingEngine::LanguageTool,
            spell_check: true,
            grammar_check: true,
            dialect: WritingDialect::American,
            languagetool_url: DEFAULT_LANGUAGETOOL_URL.to_string(),
            languagetool_language: "en-US".to_string(),
        };
        let issues = parse_languagetool_response(src, &fake_json, &cfg, &[], &HashSet::new()).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, WritingIssueKind::Spelling);
        assert_eq!(issues[0].original, "teh");
        assert_eq!(&src[issues[0].byte_range.clone()], "teh");
        assert_eq!(issues[0].suggestions[0].replacement, "the");

        let fixed = apply_writing_suggestion_to_text(src, issues[0].byte_range.clone(), "the").unwrap();
        assert_eq!(fixed, "\u{feff}---\r\ntitle: Spec\r\n---\r\n\r\nHello — the world.\r\n");
    }
}
