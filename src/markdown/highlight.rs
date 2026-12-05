use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui_kit::component::highlighter::{HighlightTheme, LanguageRegistry, SyntaxHighlighter};
use gpui_kit::component::input::Rope;
use gpui_kit::{HighlightStyle, SharedString};

/// Highlights a fenced code block using GPUI Kit's built-in Tree-sitter highlighters.
/// Reuses thread-local parser instances for zero startup allocation and sub-millisecond highlighting.
pub fn highlight_code_block(
    language: Option<&str>,
    code: &str,
    theme: &Arc<HighlightTheme>,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let Some(raw_lang) = language else {
        return Vec::new();
    };
    let lang = normalize_language(raw_lang);
    if lang.is_empty() || code.is_empty() {
        return Vec::new();
    }

    thread_local! {
        static HIGHLIGHTERS: RefCell<HashMap<String, SyntaxHighlighter>> =
            RefCell::new(HashMap::new());
    }

    HIGHLIGHTERS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = lang.to_string();
        let highlighter = cache
            .entry(key)
            .or_insert_with(|| SyntaxHighlighter::new(lang));

        if let Some(config) = LanguageRegistry::singleton().language(lang)
            && highlighter.language() != &config.name
        {
            *highlighter = SyntaxHighlighter::new(lang);
        }

        let code_rope = Rope::from_str(code);
        highlighter.update(None, &code_rope, None);

        highlighter.styles(&(0..code.len()), theme.as_ref())
    })
}

fn normalize_language(lang: &str) -> &str {
    let token = lang.split_whitespace().next().unwrap_or("");
    match token.to_ascii_lowercase().as_str() {
        "rs" | "rust" => "rust",
        "js" | "javascript" | "mjs" | "cjs" => "javascript",
        "ts" | "typescript" => "typescript",
        "tsx" => "tsx",
        "py" | "python" => "python",
        "sh" | "bash" | "zsh" | "shell" => "bash",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "html" | "htm" => "html",
        "css" => "css",
        "go" | "golang" => "go",
        "c" => "c",
        "cpp" | "cc" | "cxx" | "c++" | "hpp" => "cpp",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "md" | "markdown" => "markdown",
        "json" | "jsonc" => "json",
        _ => token,
    }
}

/// Converts raw highlight spans into GPUI `TextRun`s cleanly without overlapping ranges.
pub fn build_code_runs(
    code: &str,
    highlights: &[(Range<usize>, HighlightStyle)],
    default_color: gpui_kit::Hsla,
    font: &gpui_kit::Font,
) -> Vec<gpui_kit::TextRun> {
    if code.is_empty() {
        return Vec::new();
    }
    let mut runs = Vec::new();
    let mut cursor = 0usize;

    for (range, style) in highlights {
        let start = range.start.clamp(0, code.len());
        let end = range.end.clamp(start, code.len());
        if start >= end || end <= cursor {
            continue;
        }
        let effective_start = start.max(cursor);
        if effective_start > cursor {
            runs.push(gpui_kit::TextRun {
                len: effective_start - cursor,
                font: font.clone(),
                color: default_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let mut run_font = font.clone();
        if let Some(weight) = style.font_weight {
            run_font.weight = weight;
        }
        if let Some(fstyle) = style.font_style {
            run_font.style = fstyle;
        }
        runs.push(gpui_kit::TextRun {
            len: end - effective_start,
            font: run_font,
            color: style.color.unwrap_or(default_color),
            background_color: style.background_color,
            underline: style.underline,
            strikethrough: style.strikethrough,
        });
        cursor = end;
    }

    if cursor < code.len() {
        runs.push(gpui_kit::TextRun {
            len: code.len() - cursor,
            font: font.clone(),
            color: default_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }

    runs
}

#[allow(dead_code)]
pub fn language_label(language: Option<&str>) -> SharedString {
    match language.and_then(|l| l.split_whitespace().next()) {
        Some(l) if !l.is_empty() => SharedString::from(l.to_string()),
        _ => SharedString::from("text"),
    }
}
