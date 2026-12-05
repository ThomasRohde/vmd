use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::app::LaunchTarget;
use crate::diagrams::mermaid::MermaidBackend;
use crate::markdown::{
    Block, BlockKind, Inline, MarkdownDocument, parse_markdown, toggle_task_checkbox,
};
use crate::state::{HistoryCache, ViewMode, VmdSettings, normalize_path};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Options that customize a GUI launch when opening files/folders visually.
#[derive(Debug, Clone, Default)]
pub struct GuiLaunchOptions {
    pub target: LaunchTarget,
    pub mode: Option<ViewMode>,
    pub dark_mode: Option<bool>,
    pub sidebar_open: Option<bool>,
    pub no_restore: bool,
    pub open_settings: bool,
}

/// Outcome of parsing CLI arguments before initializing GPUI.
pub enum CliOutcome {
    /// Proceed to launch the GPU GUI window with these options.
    LaunchGui(GuiLaunchOptions),
    /// A headless CLI command executed; exit immediately with this status code.
    Exit(i32),
}

/// On Windows GUI-subsystem builds, attach to the parent console (if any) when executing
/// headless CLI commands so interactive terminals receive stdout/stderr cleanly.
#[cfg(windows)]
fn attach_parent_console_if_needed() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console_if_needed() {}

/// Parses `std::env::args()` and either runs a headless CLI command (exiting before
/// touching the GPU/windowing stack) or returns `CliOutcome::LaunchGui`.
pub fn handle_cli_args(args: &[String]) -> CliOutcome {
    if args.is_empty() {
        return CliOutcome::LaunchGui(GuiLaunchOptions {
            target: LaunchTarget::Empty,
            ..Default::default()
        });
    }

    let first = args[0].as_str();
    let is_cli_subcommand = matches!(
        first,
        "-h" | "--help"
            | "help"
            | "-V"
            | "--version"
            | "version"
            | "inspect"
            | "outline"
            | "section"
            | "validate"
            | "render-diagram"
            | "tasks"
            | "query"
            | "history"
            | "settings"
    );

    if is_cli_subcommand {
        attach_parent_console_if_needed();
        let code = run_subcommand(first, &args[1..]);
        return CliOutcome::Exit(code);
    }

    // Parse GUI launch flags + positional files/folders
    let mut files = Vec::new();
    let mut folder = None;
    let mut mode = None;
    let mut dark_mode = None;
    let mut sidebar_open = None;
    let mut no_restore = false;
    let mut open_settings = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                attach_parent_console_if_needed();
                print_help(false);
                return CliOutcome::Exit(0);
            }
            "-V" | "--version" => {
                attach_parent_console_if_needed();
                println!("vmd {APP_VERSION}");
                return CliOutcome::Exit(0);
            }
            "--mode" | "-m" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    mode = match val.to_ascii_lowercase().as_str() {
                        "view" => Some(ViewMode::View),
                        "split" => Some(ViewMode::Split),
                        "edit" => Some(ViewMode::Edit),
                        _ => {
                            attach_parent_console_if_needed();
                            eprintln!("error: invalid --mode `{val}` (expected: view, split, edit)");
                            return CliOutcome::Exit(2);
                        }
                    };
                }
            }
            "--theme" | "-t" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    dark_mode = match val.to_ascii_lowercase().as_str() {
                        "dark" => Some(true),
                        "light" => Some(false),
                        _ => {
                            attach_parent_console_if_needed();
                            eprintln!("error: invalid --theme `{val}` (expected: dark, light)");
                            return CliOutcome::Exit(2);
                        }
                    };
                }
            }
            "--sidebar" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    sidebar_open = match val.to_ascii_lowercase().as_str() {
                        "open" | "show" | "true" => Some(true),
                        "closed" | "hide" | "false" => Some(false),
                        _ => {
                            attach_parent_console_if_needed();
                            eprintln!("error: invalid --sidebar `{val}` (expected: open, closed)");
                            return CliOutcome::Exit(2);
                        }
                    };
                }
            }
            "--no-restore" | "--new" => {
                no_restore = true;
            }
            "--settings" => {
                open_settings = true;
            }
            arg if arg.starts_with("--") => {
                attach_parent_console_if_needed();
                eprintln!("error: unknown option `{arg}` (run `vmd --help` for usage)");
                return CliOutcome::Exit(2);
            }
            positional => {
                let path = PathBuf::from(positional);
                if path.is_dir() {
                    folder = Some(path);
                } else {
                    files.push(path);
                }
            }
        }
        i += 1;
    }

    let target = if !files.is_empty() {
        LaunchTarget::Files(files)
    } else if let Some(dir) = folder {
        LaunchTarget::Folder(dir)
    } else {
        LaunchTarget::Empty
    };

    CliOutcome::LaunchGui(GuiLaunchOptions {
        target,
        mode,
        dark_mode,
        sidebar_open,
        no_restore,
        open_settings,
    })
}

fn run_subcommand(cmd: &str, args: &[String]) -> i32 {
    match cmd {
        "-h" | "--help" | "help" => {
            let json = has_flag(args, "--json");
            print_help(json);
            0
        }
        "-V" | "--version" | "version" => {
            if has_flag(args, "--json") {
                println!(
                    "{}",
                    serde_json::json!({
                        "name": "vmd",
                        "version": APP_VERSION,
                        "dialects": ["commonmark", "gfm", "mermaid"],
                        "renderer": "pure-rust-merman"
                    })
                );
            } else {
                println!("vmd {APP_VERSION}");
            }
            0
        }
        "inspect" => cmd_inspect(args),
        "outline" => cmd_outline(args),
        "section" => cmd_section(args),
        "validate" => cmd_validate(args),
        "render-diagram" => cmd_render_diagram(args),
        "tasks" => cmd_tasks(args),
        "query" => cmd_query(args),
        "history" => cmd_history(args),
        "settings" => cmd_settings(args),
        _ => {
            eprintln!("error: unknown command `{cmd}`");
            2
        }
    }
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).map(String::as_str);
        }
        if let Some(rest) = args[i].strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
            return Some(rest);
        }
        i += 1;
    }
    None
}

fn positional_args<'a>(args: &'a [String], value_flags: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if value_flags.contains(&a) {
            i += 2;
            continue;
        }
        if a.starts_with('-') && a != "-" {
            i += 1;
            continue;
        }
        out.push(a);
        i += 1;
    }
    out
}

fn read_input(target: &str) -> Result<(String, Option<PathBuf>), String> {
    if target == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed to read stdin: {e}"))?;
        Ok((buf, None))
    } else {
        let path = PathBuf::from(target);
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
        Ok((content, Some(path)))
    }
}

fn byte_offset_to_line(content: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(content.len());
    content[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

pub fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for low in ch.to_lowercase() {
                slug.push(low);
            }
            prev_dash = false;
        } else if (ch == ' ' || ch == '-' || ch == '_') && !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_string()
}

// ============================================================================
// Subcommand: inspect
// ============================================================================

#[derive(Serialize)]
struct InspectOutput {
    source: String,
    frontmatter: Option<Vec<(String, String)>>,
    stats: InspectStats,
    headings: Vec<HeadingEntry>,
    diagrams: Vec<DiagramSummary>,
    code_blocks: Vec<CodeBlockSummary>,
    tasks: TaskSummary,
    links: Vec<LinkEntry>,
    footnotes: Vec<String>,
}

#[derive(Serialize)]
struct InspectStats {
    lines: usize,
    words: usize,
    chars: usize,
    reading_time_mins: usize,
    block_count: usize,
    heading_count: usize,
    diagram_count: usize,
    code_block_count: usize,
    table_count: usize,
    link_count: usize,
}

#[derive(Serialize)]
struct HeadingEntry {
    level: u8,
    text: String,
    slug: String,
    line: usize,
}

#[derive(Serialize)]
struct DiagramSummary {
    index: usize,
    dialect: String,
    line: usize,
    content_hash: String,
    lines: usize,
}

#[derive(Serialize)]
struct CodeBlockSummary {
    index: usize,
    language: Option<String>,
    line: usize,
    lines: usize,
}

#[derive(Serialize)]
struct TaskSummary {
    total: usize,
    done: usize,
    todo: usize,
}

#[derive(Serialize, Clone)]
struct LinkEntry {
    url: String,
    text: String,
    line: usize,
}

fn cmd_inspect(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let pos = positional_args(args, &[]);
    let Some(target) = pos.first() else {
        eprintln!("usage: vmd inspect <file|-> [--json]");
        return 2;
    };
    let (content, path) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let doc = parse_markdown(&content);
    let output = build_inspect_output(
        path.as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "<stdin>".to_string()),
        &content,
        &doc,
    );

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&output).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("Source:       {}", output.source);
        println!(
            "Stats:        {} lines, {} words, ~{} min read",
            output.stats.lines, output.stats.words, output.stats.reading_time_mins
        );
        println!(
            "Structure:    {} headings, {} tables, {} code blocks, {} diagrams, {} links",
            output.stats.heading_count,
            output.stats.table_count,
            output.stats.code_block_count,
            output.stats.diagram_count,
            output.stats.link_count
        );
        if output.tasks.total > 0 {
            println!(
                "Tasks:        {}/{} completed ({} remaining)",
                output.tasks.done, output.tasks.total, output.tasks.todo
            );
        }
        if let Some(fm) = &output.frontmatter {
            println!("Frontmatter:");
            for (k, v) in fm {
                println!("  {k}: {v}");
            }
        }
    }
    0
}

fn build_inspect_output(source: String, content: &str, doc: &MarkdownDocument) -> InspectOutput {
    let headings: Vec<HeadingEntry> = doc
        .headings
        .iter()
        .map(|h| HeadingEntry {
            level: h.level,
            text: h.text.clone(),
            slug: heading_slug(&h.text),
            line: byte_offset_to_line(content, h.source_range.start),
        })
        .collect();

    let mut diagrams = Vec::new();
    let mut code_blocks = Vec::new();
    let mut links = Vec::new();
    let mut table_count = 0usize;
    let mut tasks_done = 0usize;
    let mut tasks_todo = 0usize;

    walk_blocks_for_inspect(
        &doc.blocks,
        content,
        &mut diagrams,
        &mut code_blocks,
        &mut links,
        &mut table_count,
        &mut tasks_done,
        &mut tasks_todo,
    );

    let stats = InspectStats {
        lines: doc.stats.lines,
        words: doc.stats.words,
        chars: doc.stats.chars,
        reading_time_mins: doc.stats.reading_time_mins,
        block_count: doc.blocks.len(),
        heading_count: headings.len(),
        diagram_count: diagrams.len(),
        code_block_count: code_blocks.len(),
        table_count,
        link_count: links.len(),
    };

    InspectOutput {
        source,
        frontmatter: doc.frontmatter.as_ref().map(|fm| fm.entries.clone()),
        stats,
        headings,
        diagrams,
        code_blocks,
        tasks: TaskSummary {
            total: tasks_done + tasks_todo,
            done: tasks_done,
            todo: tasks_todo,
        },
        links,
        footnotes: doc.footnotes.iter().map(|f| f.label.clone()).collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_blocks_for_inspect(
    blocks: &[Block],
    content: &str,
    diagrams: &mut Vec<DiagramSummary>,
    code_blocks: &mut Vec<CodeBlockSummary>,
    links: &mut Vec<LinkEntry>,
    table_count: &mut usize,
    tasks_done: &mut usize,
    tasks_todo: &mut usize,
) {
    for block in blocks {
        let line = byte_offset_to_line(content, block.source_range.start);
        match &block.kind {
            BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                collect_inline_links(inlines, line, links);
            }
            BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
                walk_blocks_for_inspect(
                    children,
                    content,
                    diagrams,
                    code_blocks,
                    links,
                    table_count,
                    tasks_done,
                    tasks_todo,
                );
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    match item.checked {
                        Some(true) => *tasks_done += 1,
                        Some(false) => *tasks_todo += 1,
                        None => {}
                    }
                    walk_blocks_for_inspect(
                        &item.blocks,
                        content,
                        diagrams,
                        code_blocks,
                        links,
                        table_count,
                        tasks_done,
                        tasks_todo,
                    );
                }
            }
            BlockKind::CodeBlock { language, code } => {
                let idx = code_blocks.len();
                code_blocks.push(CodeBlockSummary {
                    index: idx,
                    language: language.clone(),
                    line,
                    lines: code.lines().count(),
                });
            }
            BlockKind::Diagram {
                dialect,
                source,
                content_hash,
            } => {
                let idx = diagrams.len();
                diagrams.push(DiagramSummary {
                    index: idx,
                    dialect: dialect.display_name().to_string(),
                    line,
                    content_hash: format!("{content_hash:016x}"),
                    lines: source.lines().count(),
                });
            }
            BlockKind::Table(table) => {
                *table_count += 1;
                for cell in &table.headers {
                    collect_inline_links(cell, line, links);
                }
                for row in &table.rows {
                    for cell in row {
                        collect_inline_links(cell, line, links);
                    }
                }
            }
            BlockKind::ThematicBreak | BlockKind::HtmlBlock(_) => {}
        }
    }
}

fn collect_inline_links(inlines: &[Inline], line: usize, out: &mut Vec<LinkEntry>) {
    for inline in inlines {
        match inline {
            Inline::Link { url, children, .. } => {
                out.push(LinkEntry {
                    url: url.clone(),
                    text: Inline::plain_text(children),
                    line,
                });
                collect_inline_links(children, line, out);
            }
            Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strikethrough(c) => {
                collect_inline_links(c, line, out);
            }
            _ => {}
        }
    }
}

// ============================================================================
// Subcommand: outline
// ============================================================================

fn cmd_outline(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let max_depth: u8 = flag_value(args, "--max-depth")
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let pos = positional_args(args, &["--max-depth"]);
    let Some(target) = pos.first() else {
        eprintln!("usage: vmd outline <file|-> [--max-depth N] [--json]");
        return 2;
    };
    let (content, _) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let doc = parse_markdown(&content);
    let entries: Vec<HeadingEntry> = doc
        .headings
        .iter()
        .filter(|h| h.level <= max_depth)
        .map(|h| HeadingEntry {
            level: h.level,
            text: h.text.clone(),
            slug: heading_slug(&h.text),
            line: byte_offset_to_line(&content, h.source_range.start),
        })
        .collect();

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_string())
        );
    } else {
        for h in &entries {
            let indent = "  ".repeat(h.level.saturating_sub(1) as usize);
            println!("{indent}H{} [L{}] {}", h.level, h.line, h.text);
        }
    }
    0
}

// ============================================================================
// Subcommand: section
// ============================================================================

#[derive(Serialize)]
pub struct SectionOutput {
    pub heading: String,
    pub level: u8,
    pub start_line: usize,
    pub end_line: usize,
    pub markdown: String,
}

pub fn extract_section(content: &str, query: &str) -> Option<SectionOutput> {
    let doc = parse_markdown(content);
    let q_lower = query.trim().to_ascii_lowercase();
    let q_slug = heading_slug(query);

    // Prefer exact text or exact slug match, then substring match
    let matched_idx = doc
        .headings
        .iter()
        .position(|h| {
            h.text.to_ascii_lowercase() == q_lower || heading_slug(&h.text) == q_slug
        })
        .or_else(|| {
            doc.headings
                .iter()
                .position(|h| h.text.to_ascii_lowercase().contains(&q_lower))
        })?;

    let target_heading = &doc.headings[matched_idx];
    let start_byte = target_heading.source_range.start;

    let end_byte = doc.headings[matched_idx + 1..]
        .iter()
        .find(|h| h.level <= target_heading.level)
        .map(|h| h.source_range.start)
        .unwrap_or(content.len());

    let slice = content[start_byte..end_byte].trim_end();
    let start_line = byte_offset_to_line(content, start_byte);
    let end_line = byte_offset_to_line(content, start_byte + slice.len());

    Some(SectionOutput {
        heading: target_heading.text.clone(),
        level: target_heading.level,
        start_line,
        end_line,
        markdown: slice.to_string(),
    })
}

fn cmd_section(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let pos = positional_args(args, &[]);
    if pos.len() < 2 {
        eprintln!("usage: vmd section <file|-> <heading-query> [--json]");
        return 2;
    }
    let (content, _) = match read_input(pos[0]) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let query = pos[1..].join(" ");
    match extract_section(&content, &query) {
        Some(sec) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&sec).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("{}", sec.markdown);
            }
            0
        }
        None => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "error": format!("section not found matching `{query}`") })
                );
            } else {
                eprintln!("error: no heading matching `{query}`");
            }
            1
        }
    }
}

// ============================================================================
// Subcommand: validate (Markdown + Pure-Rust Mermaid + Link Verifier)
// ============================================================================

#[derive(Debug, Serialize)]
pub struct ValidationIssue {
    pub file: String,
    pub line: usize,
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
}

#[derive(Serialize)]
struct ValidateReport {
    files_checked: usize,
    diagrams_checked: usize,
    errors: usize,
    warnings: usize,
    ok: bool,
    issues: Vec<ValidationIssue>,
}

fn cmd_validate(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let strict = has_flag(args, "--strict");
    let no_diagrams = has_flag(args, "--no-diagrams");
    let no_links = has_flag(args, "--no-links");
    let pos = positional_args(args, &[]);

    if pos.is_empty() {
        eprintln!(
            "usage: vmd validate <file|dir>... [--strict] [--no-diagrams] [--no-links] [--json]"
        );
        return 2;
    }

    let mut targets: Vec<(String, Option<PathBuf>, String)> = Vec::new();
    for item in pos {
        if item == "-" {
            match read_input("-") {
                Ok((c, _)) => targets.push(("<stdin>".to_string(), None, c)),
                Err(e) => {
                    eprintln!("error: {e}");
                    return 1;
                }
            }
        } else {
            let p = PathBuf::from(item);
            if p.is_dir() {
                let mut md_files = Vec::new();
                collect_markdown_files(&p, &mut md_files);
                for f in md_files {
                    if let Ok(c) = std::fs::read_to_string(&f) {
                        targets.push((f.to_string_lossy().to_string(), Some(f), c));
                    }
                }
            } else {
                match std::fs::read_to_string(&p) {
                    Ok(c) => targets.push((p.to_string_lossy().to_string(), Some(p), c)),
                    Err(e) => {
                        eprintln!("error: failed to read `{}`: {e}", p.display());
                        return 1;
                    }
                }
            }
        }
    }

    let mut issues = Vec::new();
    let mut diagrams_checked = 0usize;
    let backend = MermaidBackend;

    for (label, path_opt, content) in &targets {
        let (file_issues, diag_count) = validate_document(
            label,
            path_opt.as_deref(),
            content,
            !no_diagrams,
            !no_links,
            &backend,
        );
        diagrams_checked += diag_count;
        issues.extend(file_issues);
    }

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();
    let ok = errors == 0 && (!strict || warnings == 0);

    let report = ValidateReport {
        files_checked: targets.len(),
        diagrams_checked,
        errors,
        warnings,
        ok,
        issues,
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        for issue in &report.issues {
            println!(
                "{}:{}: [{}] ({}) {}",
                issue.file, issue.line, issue.severity, issue.code, issue.message
            );
        }
        println!(
            "Checked {} file(s), {} diagram(s): {} error(s), {} warning(s).",
            report.files_checked, report.diagrams_checked, report.errors, report.warnings
        );
    }

    if ok { 0 } else { 1 }
}

pub fn validate_document(
    file_label: &str,
    file_path: Option<&Path>,
    content: &str,
    check_diagrams: bool,
    check_links: bool,
    backend: &MermaidBackend,
) -> (Vec<ValidationIssue>, usize) {
    let doc = parse_markdown(content);
    let mut issues = Vec::new();
    let mut diagrams_checked = 0usize;

    // Heading slugs for anchor link checking + duplicate heading warning
    let mut slugs = HashSet::new();
    for h in &doc.headings {
        let slug = heading_slug(&h.text);
        if !slug.is_empty() && !slugs.insert(slug.clone()) {
            issues.push(ValidationIssue {
                file: file_label.to_string(),
                line: byte_offset_to_line(content, h.source_range.start),
                severity: "warning",
                code: "duplicate-heading",
                message: format!("duplicate heading anchor `#{slug}`"),
            });
        }
    }

    // Validate Mermaid diagrams in pure Rust
    if check_diagrams {
        let mut raw_diagrams = Vec::new();
        collect_raw_diagrams(&doc.blocks, content, &mut raw_diagrams);
        for (line, source) in raw_diagrams {
            diagrams_checked += 1;
            if let Err(err) = backend.render_svg(&source, true) {
                issues.push(ValidationIssue {
                    file: file_label.to_string(),
                    line,
                    severity: "error",
                    code: "mermaid-syntax",
                    message: format!("Mermaid diagram failed to render: {err}"),
                });
            }
        }
    }

    // Validate links (empty URLs, broken #anchors, broken relative local file paths)
    if check_links {
        let mut links = Vec::new();
        let mut _d = Vec::new();
        let mut _c = Vec::new();
        let mut _t = 0;
        let mut _td = 0;
        let mut _tt = 0;
        walk_blocks_for_inspect(
            &doc.blocks,
            content,
            &mut _d,
            &mut _c,
            &mut links,
            &mut _t,
            &mut _td,
            &mut _tt,
        );
        let base_dir = file_path.and_then(Path::parent);
        for link in links {
            let url = link.url.trim();
            if url.is_empty() {
                issues.push(ValidationIssue {
                    file: file_label.to_string(),
                    line: link.line,
                    severity: "warning",
                    code: "empty-link",
                    message: format!("link `{}` has an empty target", link.text),
                });
                continue;
            }
            if let Some(anchor) = url.strip_prefix('#') {
                let target_slug = heading_slug(anchor);
                if !target_slug.is_empty() && !slugs.contains(&target_slug) {
                    issues.push(ValidationIssue {
                        file: file_label.to_string(),
                        line: link.line,
                        severity: "error",
                        code: "broken-anchor",
                        message: format!("anchor `#{anchor}` does not match any heading"),
                    });
                }
                continue;
            }
            if url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("mailto:")
                || url.starts_with("tel:")
                || url.starts_with("data:")
            {
                continue;
            }
            // Local relative path check (strip #fragment and ?query)
            if let Some(dir) = base_dir {
                let clean = url.split(['#', '?']).next().unwrap_or("");
                if !clean.is_empty() {
                    let target_path = dir.join(clean);
                    if !target_path.exists() {
                        issues.push(ValidationIssue {
                            file: file_label.to_string(),
                            line: link.line,
                            severity: "error",
                            code: "broken-link",
                            message: format!("relative target `{clean}` does not exist"),
                        });
                    }
                }
            }
        }
    }

    (issues, diagrams_checked)
}

fn collect_raw_diagrams(blocks: &[Block], content: &str, out: &mut Vec<(usize, String)>) {
    for b in blocks {
        match &b.kind {
            BlockKind::Diagram { source, .. } => {
                out.push((byte_offset_to_line(content, b.source_range.start), source.clone()));
            }
            BlockKind::BlockQuote(c) | BlockKind::Alert { blocks: c, .. } => {
                collect_raw_diagrams(c, content, out);
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_raw_diagrams(&item.blocks, content, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    const SKIP: &[&str] = &[".git", "target", "node_modules", "dist", "build", ".venv"];
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str())
                && SKIP.contains(&name)
            {
                continue;
            }
            collect_markdown_files(&p, out);
        } else if crate::state::explorer::is_markdown_path(&p) {
            out.push(p);
        }
    }
}

// ============================================================================
// Subcommand: render-diagram (Headless Pure-Rust Mermaid -> PNG/SVG)
// ============================================================================

#[derive(Serialize)]
struct RenderedDiagramFile {
    index: usize,
    format: String,
    output: String,
    width: Option<f32>,
    height: Option<f32>,
    bytes: usize,
}

fn cmd_render_diagram(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let format = flag_value(args, "--format")
        .unwrap_or("png")
        .to_ascii_lowercase();
    let dark_mode = flag_value(args, "--theme").unwrap_or("dark") != "light";
    let scale: f32 = flag_value(args, "--scale")
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    let out_arg = flag_value(args, "--out").map(PathBuf::from);
    let index_opt: Option<usize> = flag_value(args, "--index").and_then(|v| v.parse().ok());
    let render_all = has_flag(args, "--all");

    let pos = positional_args(args, &["--format", "--theme", "--scale", "--out", "--index"]);
    let Some(target) = pos.first() else {
        eprintln!(
            "usage: vmd render-diagram <file.md|file.mmd|-> [--index N | --all] [--out <path|dir>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]"
        );
        return 2;
    };

    if format != "png" && format != "svg" {
        eprintln!("error: unsupported --format `{format}` (expected: png, svg)");
        return 2;
    }

    let (content, path_opt) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    let is_markdown = path_opt
        .as_deref()
        .is_some_and(crate::state::explorer::is_markdown_path)
        || content.contains("```mermaid");

    let sources: Vec<(usize, String)> = if is_markdown {
        let doc = parse_markdown(&content);
        let mut raw = Vec::new();
        collect_raw_diagrams(&doc.blocks, &content, &mut raw);
        let all: Vec<(usize, String)> = raw
            .into_iter()
            .enumerate()
            .map(|(i, (_, s))| (i, s))
            .collect();
        if all.is_empty() {
            eprintln!("error: no Mermaid diagrams found in `{target}`");
            return 1;
        }
        if render_all {
            all
        } else {
            let idx = index_opt.unwrap_or(0);
            match all.into_iter().find(|(i, _)| *i == idx) {
                Some(found) => vec![found],
                None => {
                    eprintln!("error: diagram index {idx} out of range");
                    return 1;
                }
            }
        }
    } else {
        vec![(0, content)]
    };

    let backend = MermaidBackend;
    let mut results = Vec::new();

    for (idx, src) in sources {
        let out_path: Option<PathBuf> = match &out_arg {
            Some(p) if render_all || p.is_dir() => {
                let _ = std::fs::create_dir_all(p);
                Some(p.join(format!("diagram-{idx}.{format}")))
            }
            Some(p) => {
                if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                Some(p.clone())
            }
            None if format == "png" => {
                Some(PathBuf::from(format!("diagram-{idx}.png")))
            }
            None => None, // SVG without --out prints directly to stdout!
        };

        if format == "svg" {
            match backend.render_svg(&src, dark_mode) {
                Ok(svg) => {
                    let bytes = svg.len();
                    if let Some(p) = out_path {
                        if let Err(e) = std::fs::write(&p, &svg) {
                            eprintln!("error: failed to write `{}`: {e}", p.display());
                            return 1;
                        }
                        results.push(RenderedDiagramFile {
                            index: idx,
                            format: "svg".to_string(),
                            output: p.to_string_lossy().to_string(),
                            width: None,
                            height: None,
                            bytes,
                        });
                    } else if json {
                        println!(
                            "{}",
                            serde_json::json!({ "index": idx, "format": "svg", "svg": svg, "bytes": bytes })
                        );
                        return 0;
                    } else {
                        println!("{svg}");
                        return 0;
                    }
                }
                Err(err) => {
                    eprintln!("error: failed to render diagram #{idx}: {err}");
                    return 1;
                }
            }
        } else {
            match backend.render_png_with_scale(&src, dark_mode, scale) {
                Ok(rendered) => {
                    let p = out_path.expect("png always has output path");
                    let bytes = rendered.png_bytes.len();
                    if let Err(e) = std::fs::write(&p, &rendered.png_bytes) {
                        eprintln!("error: failed to write `{}`: {e}", p.display());
                        return 1;
                    }
                    results.push(RenderedDiagramFile {
                        index: idx,
                        format: "png".to_string(),
                        output: p.to_string_lossy().to_string(),
                        width: Some(rendered.logical_width),
                        height: Some(rendered.logical_height),
                        bytes,
                    });
                }
                Err(err) => {
                    eprintln!("error: failed to render diagram #{idx}: {err}");
                    return 1;
                }
            }
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&results).unwrap_or_else(|_| "[]".to_string())
        );
    } else {
        for r in &results {
            println!("Rendered diagram #{} -> {} ({} bytes)", r.index, r.output, r.bytes);
        }
    }
    0
}

// ============================================================================
// Subcommand: tasks (List & Surgically Toggle GFM Checklists)
// ============================================================================

#[derive(Serialize)]
struct TaskItemOut {
    index: usize,
    checked: bool,
    line: usize,
    text: String,
    #[serde(skip)]
    source_range: std::ops::Range<usize>,
}

fn collect_tasks(blocks: &[Block], content: &str, out: &mut Vec<TaskItemOut>) {
    for b in blocks {
        match &b.kind {
            BlockKind::List { items, .. } => {
                for item in items {
                    if let Some(checked) = item.checked {
                        let text = item
                            .blocks
                            .first()
                            .map(|first| match &first.kind {
                                BlockKind::Paragraph(inlines) => Inline::plain_text(inlines),
                                _ => String::new(),
                            })
                            .unwrap_or_default();
                        let index = out.len();
                        out.push(TaskItemOut {
                            index,
                            checked,
                            line: byte_offset_to_line(content, item.source_range.start),
                            text,
                            source_range: item.source_range.clone(),
                        });
                    }
                    collect_tasks(&item.blocks, content, out);
                }
            }
            BlockKind::BlockQuote(c) | BlockKind::Alert { blocks: c, .. } => {
                collect_tasks(c, content, out);
            }
            _ => {}
        }
    }
}

fn cmd_tasks(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let toggle_idx: Option<usize> = flag_value(args, "--toggle").and_then(|v| v.parse().ok());
    let pos = positional_args(args, &["--toggle"]);
    let Some(target) = pos.first() else {
        eprintln!("usage: vmd tasks <file|-> [--toggle N] [--json]");
        return 2;
    };

    let (mut content, path_opt) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    let doc = parse_markdown(&content);
    let mut tasks = Vec::new();
    collect_tasks(&doc.blocks, &content, &mut tasks);

    if let Some(idx) = toggle_idx {
        let Some(task) = tasks.get(idx) else {
            eprintln!("error: task index {idx} out of range (found {} tasks)", tasks.len());
            return 1;
        };
        let Some(updated) = toggle_task_checkbox(&content, task.source_range.clone()) else {
            eprintln!("error: failed to toggle task #{idx}");
            return 1;
        };
        content = updated;
        if let Some(path) = &path_opt
            && let Err(e) = std::fs::write(path, &content)
        {
            eprintln!("error: failed to write `{}`: {e}", path.display());
            return 1;
        }
        // Re-collect updated state
        let new_doc = parse_markdown(&content);
        tasks.clear();
        collect_tasks(&new_doc.blocks, &content, &mut tasks);
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&tasks).unwrap_or_else(|_| "[]".to_string())
        );
    } else {
        for t in &tasks {
            let box_str = if t.checked { "[x]" } else { "[ ]" };
            println!("#{} [L{}] {} {}", t.index, t.line, box_str, t.text);
        }
    }
    0
}

// ============================================================================
// Subcommand: query (Structured Frontmatter / Code / Links / Tables / Diagrams)
// ============================================================================

#[derive(Serialize)]
struct QueryCodeOut {
    index: usize,
    language: Option<String>,
    line: usize,
    code: String,
}

#[derive(Serialize)]
struct QueryTableOut {
    index: usize,
    line: usize,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

#[derive(Serialize)]
struct QueryDiagramOut {
    index: usize,
    dialect: String,
    line: usize,
    source: String,
}

fn cmd_query(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let want_fm = has_flag(args, "--frontmatter");
    let want_links = has_flag(args, "--links");
    let want_tables = has_flag(args, "--tables");
    let want_diagrams = has_flag(args, "--diagrams");
    let want_code = has_flag(args, "--code");
    let code_lang_filter = flag_value(args, "--lang").map(|s| s.to_ascii_lowercase());

    let pos = positional_args(args, &["--lang"]);
    let Some(target) = pos.first() else {
        eprintln!(
            "usage: vmd query <file|-> [--frontmatter | --code [--lang rust] | --links | --tables | --diagrams] [--json]"
        );
        return 2;
    };

    let (content, _) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let doc = parse_markdown(&content);

    if want_fm {
        let entries = doc.frontmatter.map(|f| f.entries).unwrap_or_default();
        if json {
            let map: serde_json::Map<String, serde_json::Value> = entries
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(v)))
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::Value::Object(map))
                    .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            for (k, v) in entries {
                println!("{k}: {v}");
            }
        }
        return 0;
    }

    if want_code {
        let mut out = Vec::new();
        for b in &doc.blocks {
            if let BlockKind::CodeBlock { language, code } = &b.kind {
                if let Some(filter) = &code_lang_filter {
                    let lang_ok = language
                        .as_deref()
                        .is_some_and(|l| l.to_ascii_lowercase().starts_with(filter));
                    if !lang_ok {
                        continue;
                    }
                }
                let index = out.len();
                out.push(QueryCodeOut {
                    index,
                    language: language.clone(),
                    line: byte_offset_to_line(&content, b.source_range.start),
                    code: code.clone(),
                });
            }
        }
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&out).unwrap_or_else(|_| "[]".to_string())
            );
        } else {
            for c in &out {
                println!(
                    "--- #{} [L{}] ({}) ---\n{}\n",
                    c.index,
                    c.line,
                    c.language.as_deref().unwrap_or("text"),
                    c.code
                );
            }
        }
        return 0;
    }

    if want_tables {
        let mut out = Vec::new();
        for b in &doc.blocks {
            if let BlockKind::Table(table) = &b.kind {
                let index = out.len();
                out.push(QueryTableOut {
                    index,
                    line: byte_offset_to_line(&content, b.source_range.start),
                    headers: table.headers.iter().map(|c| Inline::plain_text(c)).collect(),
                    rows: table
                        .rows
                        .iter()
                        .map(|r| r.iter().map(|c| Inline::plain_text(c)).collect())
                        .collect(),
                });
            }
        }
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&out).unwrap_or_else(|_| "[]".to_string())
            );
        } else {
            for t in &out {
                println!("Table #{} [L{}]: {:?}", t.index, t.line, t.headers);
                for r in &t.rows {
                    println!("  {:?}", r);
                }
            }
        }
        return 0;
    }

    if want_diagrams {
        let mut raw = Vec::new();
        collect_raw_diagrams(&doc.blocks, &content, &mut raw);
        let out: Vec<QueryDiagramOut> = raw
            .into_iter()
            .enumerate()
            .map(|(i, (line, source))| QueryDiagramOut {
                index: i,
                dialect: "mermaid".to_string(),
                line,
                source,
            })
            .collect();
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&out).unwrap_or_else(|_| "[]".to_string())
            );
        } else {
            for d in &out {
                println!("--- Diagram #{} [L{}] ({}) ---\n{}\n", d.index, d.line, d.dialect, d.source);
            }
        }
        return 0;
    }

    if want_links {
        let mut links = Vec::new();
        let mut _d = Vec::new();
        let mut _c = Vec::new();
        let mut _t = 0;
        let mut _td = 0;
        let mut _tt = 0;
        walk_blocks_for_inspect(
            &doc.blocks,
            &content,
            &mut _d,
            &mut _c,
            &mut links,
            &mut _t,
            &mut _td,
            &mut _tt,
        );
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&links).unwrap_or_else(|_| "[]".to_string())
            );
        } else {
            for l in &links {
                println!("[L{}] {} -> {}", l.line, l.text, l.url);
            }
        }
        return 0;
    }

    eprintln!(
        "error: specify at least one selector: --frontmatter, --code, --links, --tables, or --diagrams"
    );
    2
}

// ============================================================================
// Subcommand: history
// ============================================================================

fn cmd_history(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let mut cache = HistoryCache::load();

    if let Some(rm) = flag_value(args, "--remove") {
        let p = normalize_path(Path::new(rm));
        let removed = cache.remove_file(&p) | cache.remove_folder(&p);
        cache.save();
        if json {
            println!("{}", serde_json::json!({ "removed": removed, "path": rm }));
        } else if removed {
            println!("Removed `{rm}` from VMD history.");
        } else {
            println!("Path `{rm}` was not in VMD history.");
        }
        return 0;
    }

    if has_flag(args, "--clear") {
        cache.clear_files();
        cache.clear_folders();
        cache.save();
        if json {
            println!("{}", serde_json::json!({ "cleared": true }));
        } else {
            println!("Cleared VMD recent files and folders.");
        }
        return 0;
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&cache).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("Recent Files ({}):", cache.recent_files.len());
        for f in &cache.recent_files {
            println!("  {}", f.display());
        }
        println!("Recent Folders ({}):", cache.recent_folders.len());
        for d in &cache.recent_folders {
            println!("  {}", d.display());
        }
    }
    0
}

fn cmd_settings(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    if has_flag(args, "--reset") {
        let defaults = VmdSettings::default();
        defaults.save();
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&defaults).unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            println!("Reset VMD settings to defaults.");
        }
        return 0;
    }

    let settings = VmdSettings::load();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&settings).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        let path = VmdSettings::storage_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "settings.json".to_string());
        println!("Settings file: {path}");
        println!(
            "{}",
            serde_json::to_string_pretty(&settings).unwrap_or_else(|_| "{}".to_string())
        );
    }
    0
}

fn print_help(json: bool) {
    if json {
        let schema = serde_json::json!({
            "name": "vmd",
            "version": APP_VERSION,
            "description": "Ultra-fast native Markdown viewer, editor, and pure-Rust Mermaid CLI",
            "gui_flags": [
                "--mode <view|split|edit>",
                "--theme <dark|light>",
                "--sidebar <open|closed>",
                "--no-restore"
            ],
            "commands": [
                {
                    "name": "inspect",
                    "usage": "vmd inspect <file|-> [--json]",
                    "description": "Inspect frontmatter, stats, headings, diagrams, code blocks, links, and tasks"
                },
                {
                    "name": "outline",
                    "usage": "vmd outline <file|-> [--max-depth N] [--json]",
                    "description": "Extract heading hierarchy with slugs and line numbers"
                },
                {
                    "name": "section",
                    "usage": "vmd section <file|-> <heading-query> [--json]",
                    "description": "Surgically extract the Markdown content under a matching heading"
                },
                {
                    "name": "validate",
                    "usage": "vmd validate <file|dir>... [--strict] [--no-diagrams] [--no-links] [--json]",
                    "description": "Validate Mermaid diagrams in pure Rust, local file links, anchors, and duplicate headings"
                },
                {
                    "name": "render-diagram",
                    "usage": "vmd render-diagram <file.md|file.mmd|-> [--index N|--all] [--out <path|dir>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]",
                    "description": "Headlessly render Mermaid diagrams to PNG or SVG using pure-Rust merman"
                },
                {
                    "name": "tasks",
                    "usage": "vmd tasks <file|-> [--toggle N] [--json]",
                    "description": "List or surgically toggle GFM checklist items"
                },
                {
                    "name": "query",
                    "usage": "vmd query <file|-> <--frontmatter|--code [--lang X]|--links|--tables|--diagrams> [--json]",
                    "description": "Extract structured frontmatter, code blocks, tables, links, or Mermaid sources"
                },
                {
                    "name": "history",
                    "usage": "vmd history [--remove <path>] [--clear] [--json]",
                    "description": "View or manage cached recent files and parent folders"
                },
                {
                    "name": "settings",
                    "usage": "vmd settings [--reset] [--json]",
                    "description": "Inspect or reset VMD user settings (settings.json)"
                }
            ]
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&schema).unwrap_or_else(|_| "{}".to_string())
        );
        return;
    }

    println!(
        r#"VMD {APP_VERSION} — Ultra-Fast Native Markdown Viewer, Editor & Agent CLI

USAGE:
  vmd [OPTIONS] [FILE|FOLDER...]           Open GUI viewer/editor (resumes last session if empty)
  vmd <COMMAND> [ARGS...]                  Run fast headless CLI tool (supports --json and `-` stdin)

GUI OPTIONS:
  -m, --mode <view|split|edit>             Initial mode for opened file(s)
  -t, --theme <dark|light>                 Override UI & diagram theme
      --sidebar <open|closed>              Override Explorer sidebar state
      --no-restore                         Skip restoring previous session on empty launch

HEADLESS CLI COMMANDS (Agent & Automation Friendly):
  inspect <file|-> [--json]                Document metadata, stats, headings, diagrams, code & tasks
  outline <file|-> [--max-depth N] [--json] Heading tree with slugs and line numbers
  section <file|-> <query> [--json]        Extract a single section by heading name or slug
  validate <file|dir>... [--strict] [--no-diagrams] [--no-links] [--json]
                                           Lint Markdown links, anchors & render-check Mermaid in pure Rust
  render-diagram <file|-> [--index N|--all] [--out <path|dir>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]
                                           Render Mermaid diagrams headlessly to PNG or SVG
  tasks <file|-> [--toggle N] [--json]     List or toggle GFM task list checkboxes
  query <file|-> <--frontmatter|--code [--lang X]|--links|--tables|--diagrams> [--json]
                                           Extract structured blocks as text or JSON
  history [--remove <path>] [--clear] [--json]
                                           Inspect or prune cached recent files & folders
  settings [--reset] [--json]              Inspect or reset VMD user settings (settings.json)
  help [--json]                            Show this help (or machine-readable CLI schema with --json)
  version [--json]                         Show version and capabilities"#
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_section_by_heading_or_slug() {
        let md = "# Title\n\nIntro\n\n## Architecture Overview\n\nDetails here.\n\n### Sub\n\nMore.\n\n## Next\n\nEnd.\n";
        let sec = extract_section(md, "architecture-overview").expect("section should match slug");
        assert_eq!(sec.heading, "Architecture Overview");
        assert_eq!(sec.level, 2);
        assert!(sec.markdown.contains("Details here."));
        assert!(sec.markdown.contains("### Sub"));
        assert!(!sec.markdown.contains("## Next"));
    }

    #[test]
    fn validates_good_and_bad_mermaid_and_anchors() {
        let good = "# Intro\n\nSee [intro](#intro).\n\n```mermaid\nflowchart LR\nA --> B\n```\n";
        let backend = MermaidBackend;
        let (issues, count) = validate_document("good.md", None, good, true, true, &backend);
        assert_eq!(count, 1);
        assert!(issues.is_empty(), "expected no issues, got: {issues:?}");

        let bad = "# Intro\n\nBroken [ref](#missing-heading).\n\n```mermaid\nflowchart LR\nA --> -->\n```\n";
        let (issues, count) = validate_document("bad.md", None, bad, true, true, &backend);
        assert_eq!(count, 1);
        assert!(issues.iter().any(|i| i.code == "broken-anchor"));
        assert!(issues.iter().any(|i| i.code == "mermaid-syntax"));
    }

    #[test]
    fn parses_gui_launch_flags() {
        let args: Vec<String> = vec![
            "--mode".into(),
            "split".into(),
            "--theme".into(),
            "light".into(),
            "--sidebar".into(),
            "open".into(),
            "README.md".into(),
        ];
        match handle_cli_args(&args) {
            CliOutcome::LaunchGui(opts) => {
                assert_eq!(opts.mode, Some(ViewMode::Split));
                assert_eq!(opts.dark_mode, Some(false));
                assert_eq!(opts.sidebar_open, Some(true));
                assert!(matches!(opts.target, LaunchTarget::Files(f) if f.len() == 1));
            }
            CliOutcome::Exit(code) => panic!("expected GUI launch, got Exit({code})"),
        }
    }
}
