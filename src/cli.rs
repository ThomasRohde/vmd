use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::app::LaunchTarget;
use crate::diagrams::mermaid::MermaidBackend;
use crate::diagrams::{render_diagram_blocking, render_diagram_svg_blocking};
use crate::ipc::{IpcRequest, IpcResponse, try_send_ipc};
use crate::markdown::{Block, BlockKind, DiagramDialect, Inline, MarkdownDocument, parse_markdown};
use crate::state::{
    HistoryCache, MermaidPreset, ReviewStore, ViewMode, VmdSettings, normalize_path,
};
use crate::workspace::{
    SectionWriteOp, add_task_to_content, approx_tokens, build_context_pack, build_markdown_graph,
    collect_tasks_across_target, collect_workspace_markdown_files, extract_file_tasks,
    mutate_frontmatter, mutate_section, relative_display, search_markdown,
    set_task_state_in_content,
};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Options that customize a GUI launch when opening files/folders visually.
#[derive(Debug, Clone, Default)]
pub struct GuiLaunchOptions {
    pub target: LaunchTarget,
    pub mode: Option<ViewMode>,
    pub dark_mode: Option<bool>,
    pub sidebar_open: Option<bool>,
    pub section: Option<String>,
    pub line: Option<usize>,
    pub follow_agent: Option<bool>,
    pub always_on_top: Option<bool>,
    pub zen_mode: Option<bool>,
    pub no_restore: bool,
    pub open_settings: bool,
    pub new_window: bool,
}

/// Outcome of parsing CLI arguments before initializing GPUI.
pub enum CliOutcome {
    /// Proceed to launch (or IPC-forward to) the GPU GUI window with these options.
    LaunchGui(GuiLaunchOptions),
    /// A headless CLI command executed; exit immediately with this status code.
    Exit(i32),
}

/// On Windows GUI-subsystem builds, attach to the parent console ONLY when stdout is not
/// already redirected/piped (preserving piped stdio for `vmd mcp`, `vmd-cli`, and shell pipes).
#[cfg(windows)]
fn attach_parent_console_if_needed() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
        fn GetStdHandle(nStdHandle: u32) -> *mut std::ffi::c_void;
        fn GetFileType(hFile: *mut std::ffi::c_void) -> u32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // (DWORD)-11
    const INVALID_HANDLE_VALUE: isize = -1;
    const FILE_TYPE_UNKNOWN: u32 = 0x0000;

    unsafe {
        let out_h = GetStdHandle(STD_OUTPUT_HANDLE);
        if !out_h.is_null()
            && (out_h as isize) != INVALID_HANDLE_VALUE
            && GetFileType(out_h) != FILE_TYPE_UNKNOWN
        {
            return;
        }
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
    if first == "mcp" {
        let code = crate::mcp::run_mcp_stdio_server();
        return CliOutcome::Exit(code);
    }

    let is_cli_subcommand = matches!(
        first,
        "-h" | "--help"
            | "help"
            | "-V"
            | "--version"
            | "version"
            | "mcp-config"
            | "present"
            | "status"
            | "review"
            | "inspect"
            | "outline"
            | "section"
            | "frontmatter"
            | "validate"
            | "render-diagram"
            | "export"
            | "tasks"
            | "search"
            | "graph"
            | "backlinks"
            | "rename"
            | "okf"
            | "context"
            | "query"
            | "history"
            | "settings"
            | "update"
            | "context-menu"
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
    let mut section = None;
    let mut line = None;
    let mut follow_agent = None;
    let mut always_on_top = None;
    let mut zen_mode = None;
    let mut no_restore = false;
    let mut open_settings = false;
    let mut new_window = false;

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
                            eprintln!(
                                "error: invalid --mode `{val}` (expected: view, split, edit)"
                            );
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
            "--section" | "-s" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    section = Some(val.clone());
                }
            }
            "--line" | "-l" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    line = val.parse::<usize>().ok();
                }
            }
            "--follow" => {
                follow_agent = Some(true);
            }
            "--pin" | "--always-on-top" => {
                always_on_top = Some(true);
            }
            "--zen" | "--fullscreen" => {
                zen_mode = Some(true);
            }
            "--no-restore" | "--new" => {
                no_restore = true;
            }
            "--new-window" => {
                new_window = true;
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
                // Sanitize trailing quote caused by Windows Explorer passing `"C:\"` for drive roots.
                let cleaned = sanitize_explorer_path_arg(positional);
                let path = PathBuf::from(&cleaned);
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
        section,
        line,
        follow_agent,
        always_on_top,
        zen_mode,
        no_restore,
        open_settings,
        new_window,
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
                        "dialects": [
                            "commonmark",
                            "gfm",
                            "mermaid",
                            "latex-math",
                            "graphviz-dot",
                            "obsidian-wikilinks",
                            "obsidian-callouts",
                            "okf"
                        ],
                        "renderer": "pure-rust-multi-dialect",
                        "mcp": true,
                        "live_sidecar_ipc": true
                    })
                );
            } else {
                println!("vmd {APP_VERSION}");
            }
            0
        }
        "mcp-config" => cmd_mcp_config(args),
        "present" => cmd_present(args),
        "status" => cmd_status(args),
        "review" => cmd_review(args),
        "inspect" => cmd_inspect(args),
        "outline" => cmd_outline(args),
        "section" => cmd_section(args),
        "frontmatter" => cmd_frontmatter(args),
        "validate" => cmd_validate(args),
        "render-diagram" => cmd_render_diagram(args),
        "export" => cmd_export(args),
        "tasks" => cmd_tasks(args),
        "search" => cmd_search(args),
        "graph" => cmd_graph(args),
        "backlinks" => cmd_backlinks(args),
        "rename" => cmd_rename(args),
        "okf" => cmd_okf(args),
        "context" => cmd_context(args),
        "query" => cmd_query(args),
        "history" => cmd_history(args),
        "settings" => cmd_settings(args),
        "update" => cmd_update(args),
        "context-menu" => cmd_context_menu(args),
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

fn flag_values<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
    let mut vals = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            if let Some(v) = args.get(i + 1) {
                vals.push(v.as_str());
                i += 2;
                continue;
            }
        } else if let Some(rest) = args[i].strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
            vals.push(rest);
        }
        i += 1;
    }
    vals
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

fn resolve_inline_or_stdin(val: &str) -> Result<String, String> {
    if val == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed to read stdin: {e}"))?;
        Ok(buf)
    } else {
        Ok(val.replace("\\n", "\n"))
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
// Subcommands: mcp-config, present, status, review
// ============================================================================

fn cmd_mcp_config(args: &[String]) -> i32 {
    let client = flag_value(args, "--client").unwrap_or("antigravity");
    let valid = matches!(
        client.to_ascii_lowercase().as_str(),
        "antigravity" | "claude" | "cursor" | "vscode"
    );
    if !valid {
        eprintln!(
            "error: unknown --client `{client}` (expected: antigravity, claude, cursor, vscode)"
        );
        return 2;
    }
    println!("{}", crate::mcp::mcp_config_snippet(client));
    0
}

fn cmd_present(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let section = flag_value(args, "--section").map(ToString::to_string);
    let line = flag_value(args, "--line").and_then(|v| v.parse::<usize>().ok());
    let mode = flag_value(args, "--mode").and_then(|m| match m.to_ascii_lowercase().as_str() {
        "view" => Some(ViewMode::View),
        "split" => Some(ViewMode::Split),
        "edit" => Some(ViewMode::Edit),
        _ => None,
    });
    let follow_agent = has_flag(args, "--follow").then_some(true);
    let always_on_top = (has_flag(args, "--pin") || has_flag(args, "--always-on-top")).then_some(true);
    let zen_mode = (has_flag(args, "--zen") || has_flag(args, "--fullscreen")).then_some(true);
    let focus = !has_flag(args, "--no-focus");

    let pos = positional_args(args, &["--section", "--line", "--mode"]);
    let Some(raw_target) = pos.first() else {
        eprintln!(
            "usage: vmd present <file|folder> [--section <heading>] [--line N] [--mode view|split|edit] [--follow] [--pin] [--no-focus] [--json]"
        );
        return 2;
    };

    let norm = normalize_path(Path::new(raw_target));
    let (files, folder) = if norm.is_dir() {
        (Vec::new(), Some(norm.clone()))
    } else {
        (vec![norm.clone()], None)
    };

    let req = IpcRequest::Present {
        files,
        folder,
        section: section.clone(),
        line,
        mode,
        dark_mode: None,
        sidebar_open: None,
        open_settings: false,
        follow_agent,
        always_on_top,
        zen_mode,
        focus,
    };

    if let Some(IpcResponse::Ok { message }) = try_send_ipc(&req, focus) {
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "presented": true,
                    "reused_instance": true,
                    "target": norm,
                    "section": section,
                    "line": line,
                    "message": message
                })
            );
        } else {
            println!("Presented `{}` in live VMD sidecar.", norm.display());
        }
        return 0;
    }

    match crate::mcp::spawn_detached_gui(&norm, section.as_deref(), line, mode, follow_agent) {
        Ok(()) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "presented": true,
                        "reused_instance": false,
                        "spawned_new_window": true,
                        "target": norm,
                        "section": section,
                        "line": line
                    })
                );
            } else {
                println!("Launched VMD sidecar presenting `{}`.", norm.display());
            }
            0
        }
        Err(e) => {
            eprintln!("error: failed to launch VMD sidecar: {e}");
            1
        }
    }
}

fn cmd_status(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let store = ReviewStore::load();
    let open_reviews = store.open_comments(None);

    match try_send_ipc(&IpcRequest::GetStatus, false) {
        Some(IpcResponse::LiveStatus { state }) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("VMD Sidecar:  RUNNING (PID {})", state.pid);
                println!(
                    "Active Tab:   {} ({})",
                    state.active_file.as_deref().unwrap_or("<none>"),
                    state.active_mode.as_deref().unwrap_or("READY")
                );
                if let Some(sec) = &state.active_section {
                    println!("Viewport:     § {sec} (~{}%)", state.approx_scroll_pct);
                }
                println!(
                    "Sidecar Mode: follow_agent={}, always_on_top={}, open_tabs={}",
                    state.follow_agent,
                    state.always_on_top,
                    state.open_tabs.len()
                );
                println!("Open Reviews: {}", state.open_reviews_count);
            }
            0
        }
        _ => {
            if json {
                let session = crate::state::SessionState::load();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "running": false,
                        "last_workspace": session.workspace_root,
                        "last_open_tabs": session.open_tabs,
                        "open_reviews_count": open_reviews.len(),
                        "open_reviews": open_reviews
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("VMD Sidecar:  NOT RUNNING");
                println!("Open Reviews: {}", open_reviews.len());
            }
            0
        }
    }
}

fn cmd_review(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let want_prompt = has_flag(args, "--prompt");
    let include_resolved = has_flag(args, "--include-resolved");
    let resolve_all = has_flag(args, "--resolve-all");
    let clear_resolved = has_flag(args, "--clear-resolved");
    let resolve_id = flag_value(args, "--resolve").and_then(|v| v.parse::<u64>().ok());
    let delete_id = flag_value(args, "--delete").and_then(|v| v.parse::<u64>().ok());
    let add_text = flag_value(args, "--add");
    let line_opt = flag_value(args, "--line").and_then(|v| v.parse::<usize>().ok());
    let section_opt = flag_value(args, "--section");

    let pos = positional_args(
        args,
        &["--resolve", "--delete", "--add", "--line", "--section"],
    );
    let file_filter = pos.first().map(|p| normalize_path(Path::new(p)));

    let mut store = ReviewStore::load();
    let mut mutated = false;

    if let Some(comment_text) = add_text {
        let Some(target_file) = file_filter.as_deref() else {
            eprintln!("error: specify a file path when adding a review comment");
            return 2;
        };
        let line = line_opt.unwrap_or(1);
        let slug = section_opt.map(heading_slug);
        store.add_comment(
            target_file,
            section_opt.map(ToString::to_string),
            slug,
            line,
            line,
            "",
            comment_text,
        );
        mutated = true;
    }

    if let Some(id) = resolve_id {
        mutated |= store.resolve_comment(id, true);
    }
    if resolve_all {
        mutated |= store.resolve_all(file_filter.as_deref()) > 0;
    }
    if let Some(id) = delete_id {
        mutated |= store.delete_comment(id);
    }
    if clear_resolved {
        mutated |= store.clear_resolved(file_filter.as_deref()) > 0;
    }

    if mutated {
        if let Err(err) = store.try_save() {
            eprintln!("error: failed to save review comments: {err}");
            return 1;
        }
        let _ = try_send_ipc(&IpcRequest::ReloadReviews, false);
    }

    let items: Vec<_> = if let Some(f) = file_filter.as_deref() {
        store.comments_for_file(f, include_resolved)
    } else if include_resolved {
        store.comments.clone()
    } else {
        store.open_comments(None)
    };

    if want_prompt {
        let prompt = store.format_agent_prompt(file_filter.as_deref());
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "open_count": items.iter().filter(|c| !c.resolved).count(),
                    "prompt": prompt
                })
            );
        } else if prompt.is_empty() {
            println!("No open review comments.");
        } else {
            println!("{prompt}");
        }
        return 0;
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "count": items.len(),
                "open_count": items.iter().filter(|c| !c.resolved).count(),
                "prompt": store.format_agent_prompt(file_filter.as_deref()),
                "comments": items
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else if items.is_empty() {
        println!("No open review comments.");
    } else {
        for c in &items {
            let state = if c.resolved { "RESOLVED" } else { "OPEN" };
            let sec = c
                .heading
                .as_deref()
                .map(|h| format!(" (§ {h})"))
                .unwrap_or_default();
            println!(
                "#{} [{}] {}:L{}{}: {}",
                c.id,
                state,
                c.file.display(),
                c.start_line,
                sec,
                c.comment
            );
        }
    }
    0
}

// ============================================================================
// Subcommand: inspect
// ============================================================================

#[derive(Serialize)]
struct InspectOutput {
    file: String,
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
    approx_tokens: usize,
    reading_time_mins: usize,
    block_count: usize,
    heading_count: usize,
    diagram_count: usize,
    math_count: usize,
    wikilink_count: usize,
    tag_count: usize,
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

pub fn inspect_document_value(
    source: String,
    content: &str,
    doc: &MarkdownDocument,
) -> serde_json::Value {
    serde_json::to_value(build_inspect_output(source, content, doc)).unwrap_or_default()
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
            .map(|p| relative_display(p, None))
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
        println!("File:         {}", output.file);
        println!(
            "Stats:        {} lines, {} words, ~{} tokens, ~{} min read",
            output.stats.lines,
            output.stats.words,
            output.stats.approx_tokens,
            output.stats.reading_time_mins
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
        approx_tokens: approx_tokens(content),
        reading_time_mins: doc.stats.reading_time_mins,
        block_count: doc.blocks.len(),
        heading_count: headings.len(),
        diagram_count: diagrams.len(),
        math_count: doc.stats.math_count,
        wikilink_count: doc.stats.wikilink_count,
        tag_count: doc.stats.tag_count,
        code_block_count: code_blocks.len(),
        table_count,
        link_count: links.len(),
    };

    InspectOutput {
        file: source,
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
// Subcommand: section (Read & Surgical AST-Safe Write)
// ============================================================================

#[derive(Serialize)]
pub struct SectionOutput {
    pub heading: String,
    pub slug: String,
    pub level: u8,
    pub start_line: usize,
    pub end_line: usize,
    pub approx_tokens: usize,
    pub markdown: String,
}

pub fn extract_section(content: &str, query: &str) -> Option<SectionOutput> {
    let doc = parse_markdown(content);
    let matched_idx = crate::workspace::find_heading_index(&doc, query)?;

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
        slug: heading_slug(&target_heading.text),
        level: target_heading.level,
        start_line,
        end_line,
        approx_tokens: approx_tokens(slice),
        markdown: slice.to_string(),
    })
}

fn cmd_section(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let replace_val = flag_value(args, "--replace");
    let append_val = flag_value(args, "--append");
    let prepend_val = flag_value(args, "--prepend");
    let insert_after_val = flag_value(args, "--insert-after");
    let delete_sec = has_flag(args, "--delete");

    let pos = positional_args(
        args,
        &["--replace", "--append", "--prepend", "--insert-after"],
    );
    if pos.len() < 2 {
        eprintln!(
            "usage: vmd section <file|-> <heading-query> [--replace <text|-> | --append <text|-> | --prepend <text|-> | --insert-after <text|-> | --delete] [--json]"
        );
        return 2;
    }
    let (content, path_opt) = match read_input(pos[0]) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let query = pos[1..].join(" ");

    let write_op: Option<SectionWriteOp> = if let Some(v) = replace_val {
        match resolve_inline_or_stdin(v) {
            Ok(text) => Some(SectionWriteOp::Replace(text)),
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    } else if let Some(v) = append_val {
        match resolve_inline_or_stdin(v) {
            Ok(text) => Some(SectionWriteOp::Append(text)),
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    } else if let Some(v) = prepend_val {
        match resolve_inline_or_stdin(v) {
            Ok(text) => Some(SectionWriteOp::Prepend(text)),
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    } else if let Some(v) = insert_after_val {
        match resolve_inline_or_stdin(v) {
            Ok(text) => Some(SectionWriteOp::InsertAfter(text)),
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    } else if delete_sec {
        Some(SectionWriteOp::Delete)
    } else {
        None
    };

    if let Some(op) = write_op {
        match mutate_section(&content, &query, op) {
            Ok((updated, outcome)) => {
                if let Some(path) = path_opt {
                    if let Err(e) = std::fs::write(&path, &updated) {
                        eprintln!("error: failed to write `{}`: {e}", path.display());
                        return 1;
                    }
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&outcome)
                                .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!(
                            "Updated section `{}` ({}) in `{}` ({} lines, ~{} tokens).",
                            outcome.heading,
                            outcome.operation,
                            relative_display(&path, None),
                            outcome.new_lines_total,
                            outcome.approx_tokens_total
                        );
                    }
                } else {
                    print!("{updated}");
                }
                0
            }
            Err(e) => {
                if json {
                    println!("{}", serde_json::json!({ "error": e }));
                } else {
                    eprintln!("error: {e}");
                }
                1
            }
        }
    } else {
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
}

// ============================================================================
// Subcommand: frontmatter
// ============================================================================

fn cmd_frontmatter(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let get_key = flag_value(args, "--get");
    let set_raw = flag_values(args, "--set");
    let del_raw = flag_values(args, "--delete");

    let pos = positional_args(args, &["--get", "--set", "--delete"]);
    let Some(target) = pos.first() else {
        eprintln!(
            "usage: vmd frontmatter <file|-> [--get <key>] [--set <key=val>...] [--delete <key>...] [--json]"
        );
        return 2;
    };

    let (content, path_opt) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    let mut sets = Vec::new();
    for pair in set_raw {
        let Some((k, v)) = pair.split_once('=') else {
            eprintln!("error: invalid --set `{pair}` (expected `key=value`)");
            return 2;
        };
        sets.push((k.trim().to_string(), v.trim().to_string()));
    }
    let deletes: Vec<String> = del_raw.into_iter().map(ToString::to_string).collect();

    if !sets.is_empty() || !deletes.is_empty() {
        let (updated, entries) = mutate_frontmatter(&content, &sets, &deletes);
        if let Some(p) = &path_opt
            && let Err(e) = std::fs::write(p, &updated)
        {
            eprintln!("error: failed to write `{}`: {e}", p.display());
            return 1;
        }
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
        } else if path_opt.is_some() {
            for (k, v) in entries {
                println!("{k}: {v}");
            }
        } else {
            print!("{updated}");
        }
        return 0;
    }

    let doc = parse_markdown(&content);
    let entries = doc.frontmatter.map(|f| f.entries).unwrap_or_default();

    if let Some(wanted) = get_key {
        let val = entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(wanted))
            .map(|(_, v)| v.clone());
        match val {
            Some(v) => {
                if json {
                    println!("{}", serde_json::json!({ "key": wanted, "value": v }));
                } else {
                    println!("{v}");
                }
                0
            }
            None => 1,
        }
    } else {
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
        0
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

pub fn validate_path_report(path: &Path, strict: bool) -> Result<serde_json::Value, String> {
    let mut targets: Vec<(String, Option<PathBuf>, String)> = Vec::new();
    if path.is_dir() {
        let md_files = collect_workspace_markdown_files(path);
        for f in md_files {
            if let Ok(c) = std::fs::read_to_string(&f) {
                let label = relative_display(&f, Some(path));
                targets.push((label, Some(f), c));
            }
        }
    } else {
        let c = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
        targets.push((relative_display(path, None), Some(path.to_path_buf()), c));
    }

    let mut issues = Vec::new();
    let mut diagrams_checked = 0usize;
    let backend = MermaidBackend;
    for (label, p_opt, content) in &targets {
        let (f_issues, d_count) =
            validate_document(label, p_opt.as_deref(), content, true, true, &backend);
        diagrams_checked += d_count;
        issues.extend(f_issues);
    }

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();
    let ok = errors == 0 && (!strict || warnings == 0);

    serde_json::to_value(ValidateReport {
        files_checked: targets.len(),
        diagrams_checked,
        errors,
        warnings,
        ok,
        issues,
    })
    .map_err(|e| e.to_string())
}

fn cmd_validate(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let strict = has_flag(args, "--strict");
    let okf_flag = has_flag(args, "--okf");
    let no_diagrams = has_flag(args, "--no-diagrams");
    let no_links = has_flag(args, "--no-links");
    let pos = positional_args(args, &[]);

    if pos.is_empty() {
        eprintln!(
            "usage: vmd validate <file|dir>... [--okf] [--strict] [--no-diagrams] [--no-links] [--json]"
        );
        return 2;
    }

    // If `--okf` is requested on a single directory (or an OKF bundle root), delegate to full OKF validation
    if okf_flag && pos.len() == 1 && Path::new(pos[0]).is_dir() {
        let mut okf_args = vec!["validate".to_string(), pos[0].to_string()];
        if strict {
            okf_args.push("--strict".to_string());
        }
        if json {
            okf_args.push("--json".to_string());
        }
        return cmd_okf(&okf_args);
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
                let md_files = collect_workspace_markdown_files(&p);
                for f in md_files {
                    if let Ok(c) = std::fs::read_to_string(&f) {
                        let label = relative_display(&f, Some(&p));
                        targets.push((label, Some(f), c));
                    }
                }
            } else {
                match std::fs::read_to_string(&p) {
                    Ok(c) => targets.push((relative_display(&p, None), Some(p), c)),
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

fn cmd_okf(args: &[String]) -> i32 {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        println!(
            "usage:\n  vmd okf status <bundle-dir> [--json]\n  vmd okf concepts <bundle-dir> [--type <T>] [--tag <T>] [--status <S>] [--stale] [--unindexed] [--json]\n  vmd okf validate <bundle-dir> [--strict] [--json]"
        );
        return if args.is_empty() { 2 } else { 0 };
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    let json = has_flag(rest, "--json");

    match sub {
        "status" => {
            let pos = positional_args(rest, &[]);
            let dir = pos.first().copied().unwrap_or(".");
            match crate::dialects::okf::analyze_okf_bundle(Path::new(dir)) {
                Ok(analysis) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&analysis.status)
                                .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        let s = &analysis.status;
                        println!("OKF Bundle: {} ({})", s.root, s.profile);
                        println!(
                            "  Files: {} | Concepts: {} ({} indexed, {} unindexed)",
                            s.total_files, s.concept_count, s.indexed_concepts, s.unindexed_concepts
                        );
                        println!(
                            "  Health: {} broken link(s), {} stale, {} deprecated{}",
                            s.broken_links,
                            s.stale_concepts,
                            s.deprecated_concepts,
                            s.last_log_date
                                .as_deref()
                                .map(|d| format!(" | Last log: {d}"))
                                .unwrap_or_default()
                        );
                        if !s.type_counts.is_empty() {
                            let types = s
                                .type_counts
                                .iter()
                                .map(|(k, v)| format!("{k} ({v})"))
                                .collect::<Vec<_>>()
                                .join(", ");
                            println!("  Types: {types}");
                        }
                    }
                    0
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    1
                }
            }
        }
        "concepts" => {
            let type_filter = flag_value(rest, "--type");
            let tag_filter = flag_value(rest, "--tag");
            let status_filter = flag_value(rest, "--status");
            let stale_only = has_flag(rest, "--stale");
            let unindexed_only = has_flag(rest, "--unindexed");
            let pos = positional_args(rest, &["--type", "--tag", "--status"]);
            let dir = pos.first().copied().unwrap_or(".");

            match crate::dialects::okf::analyze_okf_bundle(Path::new(dir)) {
                Ok(analysis) => {
                    let filtered: Vec<_> = analysis
                        .concepts
                        .into_iter()
                        .filter(|c| {
                            if let Some(tf) = type_filter
                                && !c
                                    .concept_type
                                    .as_deref()
                                    .is_some_and(|t| t.eq_ignore_ascii_case(tf))
                            {
                                return false;
                            }
                            if let Some(tagf) = tag_filter
                                && !c.tags.iter().any(|t| t.eq_ignore_ascii_case(tagf))
                            {
                                return false;
                            }
                            if let Some(sf) = status_filter
                                && !c.status.eq_ignore_ascii_case(sf)
                            {
                                return false;
                            }
                            if stale_only && !c.is_stale {
                                return false;
                            }
                            if unindexed_only && c.indexed {
                                return false;
                            }
                            true
                        })
                        .collect();

                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "root": analysis.status.root,
                                "profile": analysis.status.profile,
                                "count": filtered.len(),
                                "concepts": filtered,
                            }))
                            .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        for c in &filtered {
                            let ty = c.concept_type.as_deref().unwrap_or("-");
                            let stale_tag = if c.is_stale { " [STALE]" } else { "" };
                            println!(
                                "/{}  [{}]  {}  ({} in / {} out){stale_tag}",
                                c.id, ty, c.title, c.inbound_links, c.outbound_links
                            );
                        }
                        println!("{} concept(s).", filtered.len());
                    }
                    0
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    1
                }
            }
        }
        "validate" => {
            let strict = has_flag(rest, "--strict");
            let pos = positional_args(rest, &[]);
            let dir = pos.first().copied().unwrap_or(".");
            match crate::dialects::okf::analyze_okf_bundle(Path::new(dir)) {
                Ok(mut analysis) => {
                    let ok = analysis.validation.errors == 0
                        && (!strict || analysis.validation.warnings == 0);
                    analysis.validation.ok = ok;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&analysis.validation)
                                .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        for issue in &analysis.validation.issues {
                            println!(
                                "{}:{}: [{}] ({}) {}",
                                issue.file,
                                issue.line,
                                issue.severity,
                                issue.code,
                                issue.message
                            );
                        }
                        println!(
                            "OKF {} validated {} file(s), {} concept(s): {} error(s), {} warning(s).",
                            analysis.validation.profile,
                            analysis.validation.files_checked,
                            analysis.validation.concept_count,
                            analysis.validation.errors,
                            analysis.validation.warnings
                        );
                    }
                    if ok { 0 } else { 1 }
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    1
                }
            }
        }
        other => {
            eprintln!(
                "error: unknown `vmd okf` subcommand `{other}` (expected: status, concepts, validate)"
            );
            2
        }
    }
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

    // Duplicate-heading rule:
    // 1. Warn (`duplicate-heading`) only when two headings share the SAME parent section
    //    (so Keep a Changelog's `### Added` / `### Fixed` under different `## [version]`
    //    sections do not generate false-positive noise).
    // 2. Also track total slug counts across the document so any link pointing to a
    //    duplicated anchor (same-file or cross-file) warns as `ambiguous-anchor`.
    let mut slug_counts: HashMap<String, usize> = HashMap::new();
    let mut parent_stack: Vec<(u8, usize)> = Vec::new();
    let mut seen_in_parent: HashSet<(Option<usize>, String)> = HashSet::new();
    for (idx, h) in doc.headings.iter().enumerate() {
        while parent_stack.last().is_some_and(|&(lvl, _)| lvl >= h.level) {
            parent_stack.pop();
        }
        let parent_idx = parent_stack.last().map(|&(_, p_idx)| p_idx);
        parent_stack.push((h.level, idx));

        let slug = heading_slug(&h.text);
        if slug.is_empty() {
            continue;
        }
        *slug_counts.entry(slug.clone()).or_insert(0) += 1;
        if !seen_in_parent.insert((parent_idx, slug.clone())) {
            issues.push(ValidationIssue {
                file: file_label.to_string(),
                line: byte_offset_to_line(content, h.source_range.start),
                severity: "warning",
                code: "duplicate-heading",
                message: format!("duplicate heading anchor `#{slug}` under the same parent section"),
            });
        }
    }

    if check_diagrams {
        let mut raw_diagrams = Vec::new();
        collect_raw_diagrams(&doc.blocks, content, &mut raw_diagrams);
        for (line, dialect, source) in raw_diagrams {
            diagrams_checked += 1;
            let res = match &dialect {
                DiagramDialect::Mermaid => backend.render_svg(&source, true).map(|_| ()),
                other => crate::dialects::validate_visual_dialect(other, &source),
            };
            if let Err(err) = res {
                let code = match &dialect {
                    DiagramDialect::Mermaid => "mermaid-syntax",
                    DiagramDialect::GraphvizDot(_) => "graphviz-syntax",
                    DiagramDialect::LatexMath => "latex-syntax",
                    DiagramDialect::Custom(_) => "dialect-syntax",
                };
                issues.push(ValidationIssue {
                    file: file_label.to_string(),
                    line,
                    severity: "error",
                    code,
                    message: format!("{} failed to render: {err}", dialect.display_name()),
                });
            }
        }

        // Also validate inline LaTeX `$...$` expressions in pure Rust
        let mut inline_maths = Vec::new();
        collect_inline_math_spans(&doc.blocks, content, &mut inline_maths);
        for (line, tex) in inline_maths {
            if let Err(err) = crate::dialects::latex::validate_latex(&tex) {
                issues.push(ValidationIssue {
                    file: file_label.to_string(),
                    line,
                    severity: "error",
                    code: "latex-syntax",
                    message: format!("Inline LaTeX math `${tex}$` parse error: {err}"),
                });
            }
        }
    }

    let norm_file_path = file_path.map(normalize_path);
    let effective_file_path = norm_file_path.as_deref();
    let okf_root = effective_file_path.and_then(crate::dialects::okf::find_okf_bundle_root);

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
                if !target_slug.is_empty() {
                    match slug_counts.get(&target_slug).copied().unwrap_or(0) {
                        0 => {
                            issues.push(ValidationIssue {
                                file: file_label.to_string(),
                                line: link.line,
                                severity: "error",
                                code: "broken-anchor",
                                message: format!("anchor `#{anchor}` does not match any heading"),
                            });
                        }
                        n if n > 1 => {
                            issues.push(ValidationIssue {
                                file: file_label.to_string(),
                                line: link.line,
                                severity: "warning",
                                code: "ambiguous-anchor",
                                message: format!(
                                    "anchor `#{anchor}` is ambiguous (matches {n} headings in this document)"
                                ),
                            });
                        }
                        _ => {}
                    }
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
            if let Some(resolved) = crate::dialects::okf::resolve_markdown_link_path(
                url,
                effective_file_path,
                okf_root.as_deref(),
            ) {
                let target_path = resolved.path;
                let anchor_part = resolved.anchor;
                let clean = url
                    .split('#')
                    .next()
                    .unwrap_or(url)
                    .split('?')
                    .next()
                    .unwrap_or("");
                if !target_path.exists() {
                    issues.push(ValidationIssue {
                        file: file_label.to_string(),
                        line: link.line,
                        severity: "error",
                        code: "broken-link",
                        message: format!("relative target `{clean}` does not exist"),
                    });
                } else if let Some(anchor) = anchor_part
                    && target_path.is_file()
                    && crate::state::explorer::is_markdown_path(&target_path)
                {
                    let target_slug = heading_slug(&anchor);
                    if !target_slug.is_empty()
                        && let Ok(target_src) = std::fs::read_to_string(&target_path)
                    {
                        let target_doc = parse_markdown(&target_src);
                        let match_count = target_doc
                            .headings
                            .iter()
                            .filter(|h| heading_slug(&h.text) == target_slug)
                            .count();
                        if match_count == 0 {
                            issues.push(ValidationIssue {
                                file: file_label.to_string(),
                                line: link.line,
                                severity: "error",
                                code: "broken-anchor",
                                message: format!(
                                    "anchor `#{anchor}` not found in target `{clean}`"
                                ),
                            });
                        } else if match_count > 1 {
                            issues.push(ValidationIssue {
                                file: file_label.to_string(),
                                line: link.line,
                                severity: "warning",
                                code: "ambiguous-anchor",
                                message: format!(
                                    "anchor `#{anchor}` is ambiguous (matches {match_count} headings in target `{clean}`)"
                                ),
                            });
                        }
                    }
                }
            }
        }
    }

    // Auto-run OKF frontmatter checks when validating a document inside an OKF bundle
    if let Some(bundle_root) = okf_root {
        for okf_issue in crate::dialects::okf::validate_single_okf_document(
            file_label,
            effective_file_path,
            &bundle_root,
            &doc,
        ) {
            issues.push(ValidationIssue {
                file: okf_issue.file,
                line: okf_issue.line,
                severity: okf_issue.severity,
                code: okf_issue.code,
                message: okf_issue.message,
            });
        }
    }

    (issues, diagrams_checked)
}

fn collect_raw_diagrams(
    blocks: &[Block],
    content: &str,
    out: &mut Vec<(usize, DiagramDialect, String)>,
) {
    for b in blocks {
        match &b.kind {
            BlockKind::Diagram {
                dialect, source, ..
            } => {
                out.push((
                    byte_offset_to_line(content, b.source_range.start),
                    dialect.clone(),
                    source.clone(),
                ));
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

fn collect_inline_math_spans(
    blocks: &[Block],
    content: &str,
    out: &mut Vec<(usize, String)>,
) {
    fn scan_unparsed_tex_dollars(text: &str, line: usize, out: &mut Vec<(usize, String)>) {
        // Catch malformed inline `$...$` expressions (like `$\frac{1}{$`) that pulldown-cmark
        // leaves as plain text due to unbalanced braces/delimiters, without false positives on currency.
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'$' && (i == 0 || bytes[i - 1] != b'\\') {
                // Skip `$$`
                if i + 1 < bytes.len() && bytes[i + 1] == b'$' {
                    i += 2;
                    continue;
                }
                let start = i + 1;
                if let Some(rel_end) = text[start..].find('$') {
                    let candidate = &text[start..start + rel_end];
                    // Only treat as intended LaTeX if it contains a TeX command backslash or braces
                    if !candidate.contains('\n')
                        && (candidate.contains('\\') || candidate.contains('{'))
                    {
                        out.push((line, candidate.to_string()));
                    }
                    i = start + rel_end + 1;
                    continue;
                }
            }
            i += 1;
        }
    }

    fn walk_inlines(inlines: &[Inline], line: usize, out: &mut Vec<(usize, String)>) {
        for inline in inlines {
            match inline {
                Inline::Math(tex) => out.push((line, tex.clone())),
                Inline::Text(text) => scan_unparsed_tex_dollars(text, line, out),
                Inline::Strong(c)
                | Inline::Emphasis(c)
                | Inline::Strikethrough(c)
                | Inline::Link { children: c, .. } => walk_inlines(c, line, out),
                _ => {}
            }
        }
    }
    for b in blocks {
        let line = byte_offset_to_line(content, b.source_range.start);
        match &b.kind {
            BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                walk_inlines(inlines, line, out);
            }
            BlockKind::BlockQuote(c) | BlockKind::Alert { blocks: c, .. } => {
                collect_inline_math_spans(c, content, out);
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_inline_math_spans(&item.blocks, content, out);
                }
            }
            BlockKind::Table(table) => {
                for cell in &table.headers {
                    walk_inlines(cell, line, out);
                }
                for row in &table.rows {
                    for cell in row {
                        walk_inlines(cell, line, out);
                    }
                }
            }
            _ => {}
        }
    }
}

// ============================================================================
// Subcommand: render-diagram (Headless Pure-Rust Multi-Dialect -> PNG/SVG)
// ============================================================================

#[derive(Serialize)]
struct RenderedDiagramFile {
    index: usize,
    dialect: String,
    format: String,
    output: String,
    width: Option<f32>,
    height: Option<f32>,
    bytes: usize,
}

fn parse_cli_dialect(raw: &str) -> DiagramDialect {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "mermaid" | "mmd" => DiagramDialect::Mermaid,
        "latex" | "math" | "tex" => DiagramDialect::LatexMath,
        other => {
            if let Some(engine) = crate::dialects::graphviz::resolve_engine(other) {
                DiagramDialect::GraphvizDot(engine.to_string())
            } else {
                DiagramDialect::Custom(other.to_string())
            }
        }
    }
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
    let dialect_override = flag_value(args, "--dialect").map(parse_cli_dialect);
    let out_arg = flag_value(args, "--out").map(PathBuf::from);
    let index_opt: Option<usize> = flag_value(args, "--index").and_then(|v| v.parse().ok());
    let render_all = has_flag(args, "--all");

    let pos = positional_args(
        args,
        &[
            "--format",
            "--theme",
            "--scale",
            "--out",
            "--index",
            "--dialect",
        ],
    );
    let Some(target) = pos.first() else {
        eprintln!(
            "usage: vmd render-diagram <file.md|file.mmd|file.dot|file.tex|-> [--dialect mermaid|dot|neato|circo|latex] [--index N | --all] [--out <path|dir>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]"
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

    let is_markdown = dialect_override.is_none()
        && (path_opt
            .as_deref()
            .is_some_and(crate::state::explorer::is_markdown_path)
            || content.contains("```mermaid")
            || content.contains("```dot")
            || content.contains("```graphviz")
            || content.contains("```math")
            || content.contains("$$"));

    let sources: Vec<(usize, DiagramDialect, String)> = if is_markdown {
        let doc = parse_markdown(&content);
        let mut raw = Vec::new();
        collect_raw_diagrams(&doc.blocks, &content, &mut raw);
        let all: Vec<(usize, DiagramDialect, String)> = raw
            .into_iter()
            .enumerate()
            .map(|(i, (_, d, s))| (i, d, s))
            .collect();
        if all.is_empty() {
            eprintln!("error: no visual diagrams or math blocks found in `{target}`");
            return 1;
        }
        if render_all {
            all
        } else {
            let idx = index_opt.unwrap_or(0);
            match all.into_iter().find(|(i, _, _)| *i == idx) {
                Some(found) => vec![found],
                None => {
                    eprintln!("error: diagram index {idx} out of range");
                    return 1;
                }
            }
        }
    } else {
        let detected = dialect_override.unwrap_or_else(|| {
            let ext = path_opt
                .as_deref()
                .and_then(Path::extension)
                .and_then(|e| e.to_str())
                .unwrap_or("");
            match ext.to_ascii_lowercase().as_str() {
                "dot" | "gv" => DiagramDialect::GraphvizDot("dot".to_string()),
                "tex" | "math" => DiagramDialect::LatexMath,
                _ => DiagramDialect::Mermaid,
            }
        });
        vec![(0, detected, content)]
    };

    let settings = VmdSettings::load();
    let mut results = Vec::new();

    for (idx, dialect, src) in sources {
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
            None if format == "png" => Some(PathBuf::from(format!("diagram-{idx}.png"))),
            None => None,
        };

        if format == "svg" {
            match render_diagram_svg_blocking(
                &dialect,
                &src,
                MermaidPreset::Studio,
                dark_mode,
                settings.dialect_external_plugins,
            ) {
                Ok(svg) => {
                    let bytes = svg.len();
                    if let Some(p) = out_path {
                        if let Err(e) = std::fs::write(&p, &svg) {
                            eprintln!("error: failed to write `{}`: {e}", p.display());
                            return 1;
                        }
                        results.push(RenderedDiagramFile {
                            index: idx,
                            dialect: dialect.display_name(),
                            format: "svg".to_string(),
                            output: p.to_string_lossy().to_string(),
                            width: None,
                            height: None,
                            bytes,
                        });
                    } else if json {
                        println!(
                            "{}",
                            serde_json::json!({ "index": idx, "dialect": dialect.display_name(), "format": "svg", "svg": svg, "bytes": bytes })
                        );
                        return 0;
                    } else {
                        println!("{svg}");
                        return 0;
                    }
                }
                Err(err) => {
                    eprintln!("error: failed to render {} #{idx}: {err}", dialect.display_name());
                    return 1;
                }
            }
        } else {
            match render_diagram_blocking(
                &dialect,
                &src,
                MermaidPreset::Studio,
                dark_mode,
                scale,
                settings.dialect_external_plugins,
            ) {
                Ok(rendered) => {
                    let p = out_path.expect("png always has output path");
                    let bytes = rendered.png_bytes.len();
                    if let Err(e) = std::fs::write(&p, &rendered.png_bytes) {
                        eprintln!("error: failed to write `{}`: {e}", p.display());
                        return 1;
                    }
                    results.push(RenderedDiagramFile {
                        index: idx,
                        dialect: dialect.display_name(),
                        format: "png".to_string(),
                        output: p.to_string_lossy().to_string(),
                        width: Some(rendered.logical_width),
                        height: Some(rendered.logical_height),
                        bytes,
                    });
                }
                Err(err) => {
                    eprintln!("error: failed to render {} #{idx}: {err}", dialect.display_name());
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
            println!(
                "Rendered {} #{} -> {} ({} bytes)",
                r.dialect, r.index, r.output, r.bytes
            );
        }
    }
    0
}

// ============================================================================
// Subcommand: backlinks (Obsidian [[wikilinks]] & Markdown incoming links)
// ============================================================================

fn cmd_backlinks(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let root_opt = flag_value(args, "--root").map(PathBuf::from);
    let pos = positional_args(args, &["--root"]);
    let Some(target) = pos.first() else {
        eprintln!("usage: vmd backlinks <file.md> [--root <dir>] [--json]");
        return 2;
    };
    let target_path = normalize_path(Path::new(target));
    if !target_path.is_file() {
        eprintln!("error: `{target}` is not an existing file");
        return 1;
    }
    let root = root_opt
        .or_else(|| {
            pos.get(1)
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
        })
        .map(|p| normalize_path(&p))
        .unwrap_or_else(|| {
            target_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        });

    let target_rel = relative_display(&target_path, Some(&root));
    let root_display = relative_display(&root, None);
    let entries = crate::dialects::obsidian::collect_backlinks(&root, &target_path);
    if json {
        let json_entries: Vec<serde_json::Value> = entries
            .iter()
            .map(|e| {
                serde_json::json!({
                    "file": e.source_rel,
                    "line": e.line,
                    "kind": e.kind,
                    "snippet": e.snippet,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "file": target_rel,
                "root": root_display,
                "count": json_entries.len(),
                "backlinks": json_entries
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else if entries.is_empty() {
        println!("No incoming links found for `{target_rel}` under `{root_display}`.");
    } else {
        println!("Backlinks to `{target_rel}` ({}):", entries.len());
        for e in &entries {
            println!("  {}:L{}  [{:?}]  {}", e.source_rel, e.line, e.kind, e.snippet);
        }
    }
    0
}

// ============================================================================
// Subcommand: tasks (Single File & Workspace-Wide Task Board)
// ============================================================================

fn cmd_tasks(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let todo_only = has_flag(args, "--todo-only");
    let toggle_idx: Option<usize> = flag_value(args, "--toggle").and_then(|v| v.parse().ok());
    let check_idx: Option<usize> = flag_value(args, "--check").and_then(|v| v.parse().ok());
    let uncheck_idx: Option<usize> = flag_value(args, "--uncheck").and_then(|v| v.parse().ok());
    let add_text = flag_value(args, "--add");
    let under_heading = flag_value(args, "--under");

    let pos = positional_args(
        args,
        &["--toggle", "--check", "--uncheck", "--add", "--under"],
    );
    let target = pos.first().copied().unwrap_or(".");

    // Directory-wide task listing
    if target != "-" && Path::new(target).is_dir() {
        let items = collect_tasks_across_target(Path::new(target), todo_only);
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".to_string())
            );
        } else if items.is_empty() {
            println!("No matching tasks found in `{target}`.");
        } else {
            for t in &items {
                let box_str = if t.checked { "[x]" } else { "[ ]" };
                let sec = t
                    .section
                    .as_deref()
                    .map(|s| format!(" ({s})"))
                    .unwrap_or_default();
                println!(
                    "{}:L{} #{} {} {}{}",
                    t.file, t.line, t.index_in_file, box_str, t.text, sec
                );
            }
        }
        return 0;
    }

    let (mut content, path_opt) = match read_input(target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    let mut mutated = false;
    if let Some(text) = add_text {
        match add_task_to_content(&content, text, under_heading) {
            Ok(updated) => {
                content = updated;
                mutated = true;
            }
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    }

    let state_mutation = if let Some(idx) = check_idx {
        Some((idx, Some(true)))
    } else if let Some(idx) = uncheck_idx {
        Some((idx, Some(false)))
    } else {
        toggle_idx.map(|idx| (idx, None))
    };

    if let Some((idx, desired)) = state_mutation {
        match set_task_state_in_content(target, &content, idx, desired) {
            Ok((updated, _)) => {
                content = updated;
                mutated = true;
            }
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    }

    if mutated
        && let Some(path) = &path_opt
        && let Err(e) = std::fs::write(path, &content)
    {
        eprintln!("error: failed to write `{}`: {e}", path.display());
        return 1;
    }

    if mutated && path_opt.is_none() && !json {
        print!("{content}");
        return 0;
    }

    let file_label = if target == "-" {
        "<stdin>".to_string()
    } else {
        relative_display(Path::new(target), None)
    };
    let doc = parse_markdown(&content);
    let mut tasks = extract_file_tasks(&file_label, &content, &doc);
    if todo_only {
        tasks.retain(|t| !t.checked);
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&tasks).unwrap_or_else(|_| "[]".to_string())
        );
    } else {
        for t in &tasks {
            let box_str = if t.checked { "[x]" } else { "[ ]" };
            println!("#{} [L{}] {} {}", t.index_in_file, t.line, box_str, t.text);
        }
    }
    0
}

// ============================================================================
// Subcommands: search, graph, context
// ============================================================================

fn cmd_search(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let max_results: usize = flag_value(args, "--max")
        .and_then(|v| v.parse().ok())
        .unwrap_or(30)
        .clamp(1, 500);
    let pos = positional_args(args, &["--max"]);
    if pos.is_empty() {
        eprintln!("usage: vmd search [<dir|file>] <query> [--max N] [--json]");
        return 2;
    }

    let (target_path, query) = if pos.len() == 1 {
        (Path::new("."), pos[0].to_string())
    } else if Path::new(pos[0]).exists() {
        (Path::new(pos[0]), pos[1..].join(" "))
    } else {
        (Path::new("."), pos.join(" "))
    };

    let report = search_markdown(target_path, &query, max_results);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else if report.hits.is_empty() {
        println!("No Markdown matches for `{}`.", report.query);
    } else {
        for h in &report.hits {
            println!("{}:L{} [{}]", h.file, h.line, h.breadcrumb);
            println!("  {}", h.snippet);
        }
        println!(
            "\n{} match(es) across {} Markdown file(s).",
            report.total_matches, report.files_scanned
        );
    }
    0
}

fn cmd_graph(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let want_mermaid = has_flag(args, "--mermaid");
    let pos = positional_args(args, &[]);
    let target = pos.first().copied().unwrap_or(".");

    let report = build_markdown_graph(Path::new(target));
    if want_mermaid && !json {
        print!("{}", report.to_mermaid_flowchart());
        return 0;
    }

    if json {
        if want_mermaid {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "graph": report,
                    "mermaid": report.to_mermaid_flowchart()
                }))
                .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
            );
        }
    } else {
        println!(
            "Workspace Graph: {} Markdown doc(s), {} cross-doc link(s), {} broken, {} orphan(s)",
            report.nodes.len(),
            report.edges.len(),
            report.broken_edges,
            report.orphan_files.len()
        );
        for n in &report.nodes {
            println!(
                "  {} (~{} tok, in:{}, out:{}, tasks:{}/{})",
                n.file,
                n.approx_tokens,
                n.inbound_links,
                n.outbound_links,
                n.tasks_done,
                n.tasks_done + n.tasks_todo
            );
        }
    }
    0
}

fn cmd_context(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let budget: usize = flag_value(args, "--budget")
        .and_then(|v| v.parse().ok())
        .unwrap_or(4000)
        .clamp(250, 100_000);
    let pos = positional_args(args, &["--budget"]);
    let target = pos.first().copied().unwrap_or(".");

    let pack = build_context_pack(Path::new(target), budget);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&pack).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!(
            "# VMD Agent Context Pack (`{}`)\nFiles: {} (~{} total doc tokens, pack ~{} tokens, {} open tasks)\n",
            pack.root,
            pack.total_markdown_files,
            pack.total_repo_doc_tokens,
            pack.pack_approx_tokens,
            pack.open_tasks_total
        );
        for doc in &pack.documents {
            println!(
                "## {} [{}] (~{} tokens, {} diagrams)",
                doc.file, doc.role, doc.approx_tokens, doc.diagrams
            );
            for h in &doc.outline {
                let indent = "  ".repeat(h.level.saturating_sub(1) as usize);
                println!("  {indent}- L{}: {} (#{})", h.line, h.text, h.slug);
            }
            for t in &doc.open_tasks {
                println!("  - [ ] {t}");
            }
            println!();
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
                    headers: table
                        .headers
                        .iter()
                        .map(|c| Inline::plain_text(c))
                        .collect(),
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
            .map(|(i, (line, dialect, source))| QueryDiagramOut {
                index: i,
                dialect: dialect.display_name(),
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
                println!(
                    "--- Diagram #{} [L{}] ({}) ---\n{}\n",
                    d.index, d.line, d.dialect, d.source
                );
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
// Subcommand: export (Standalone HTML & Print/PDF)
// ============================================================================

pub(crate) fn parse_cli_export_theme(raw: &str) -> Option<crate::state::AppTheme> {
    use crate::state::AppTheme;
    match raw.trim().to_ascii_lowercase().as_str() {
        "dark" | "dark+" | "darkplus" | "dark-plus" => Some(AppTheme::DarkPlus),
        "tokyo" | "tokyonight" | "tokyo-night" => Some(AppTheme::TokyoNight),
        "catppuccin" | "mocha" | "catppuccin-mocha" => Some(AppTheme::CatppuccinMocha),
        "nord" => Some(AppTheme::Nord),
        "onedark" | "one-dark" => Some(AppTheme::OneDark),
        "gruvbox" | "gruvbox-dark" => Some(AppTheme::GruvboxDark),
        "dracula" => Some(AppTheme::Dracula),
        "light" | "light+" | "lightplus" | "light-plus" => Some(AppTheme::LightPlus),
        "github" | "github-light" => Some(AppTheme::GitHubLight),
        "latte" | "catppuccin-latte" => Some(AppTheme::CatppuccinLatte),
        "solarized" | "solarized-light" => Some(AppTheme::SolarizedLight),
        _ => None,
    }
}

fn cmd_export(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let no_embed_images = has_flag(args, "--no-embed-images");
    let to_flag = flag_value(args, "--to").or_else(|| flag_value(args, "--format"));
    let out_flag = flag_value(args, "--out").or_else(|| flag_value(args, "-o"));
    let theme_flag = flag_value(args, "--theme").or_else(|| flag_value(args, "-t"));

    let pos = positional_args(
        args,
        &["--to", "--format", "--out", "-o", "--theme", "-t"],
    );
    let Some(&target) = pos.first() else {
        eprintln!(
            "usage: vmd export <file|-> [--to html|pdf] [--out <path>] [--theme dark|light|...] [--no-embed-images] [--json]"
        );
        return 2;
    };

    let format = if let Some(raw) = to_flag {
        match crate::export::ExportFormat::parse(raw) {
            Some(f) => f,
            None => {
                eprintln!("error: unsupported export format `{raw}` (expected `html` or `pdf`)");
                return 2;
            }
        }
    } else if let Some(out) = out_flag {
        Path::new(out)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(crate::export::ExportFormat::parse)
            .unwrap_or(crate::export::ExportFormat::Html)
    } else {
        crate::export::ExportFormat::Html
    };

    let (markdown, source_path, default_title) = if target == "-" {
        let mut buf = String::new();
        if let Err(err) = std::io::stdin().read_to_string(&mut buf) {
            eprintln!("error: failed to read stdin: {err}");
            return 1;
        }
        (buf, None, "Document".to_string())
    } else {
        let p = PathBuf::from(target);
        match std::fs::read_to_string(&p) {
            Ok(text) => {
                let norm = normalize_path(&p);
                let title = norm
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Document".to_string());
                (text, Some(norm), title)
            }
            Err(err) => {
                eprintln!("error: failed to read {}: {err}", p.display());
                return 1;
            }
        }
    };

    let settings = VmdSettings::load();
    let mut opts = match format {
        crate::export::ExportFormat::Html => {
            crate::export::ExportOptions::from_settings(&settings, default_title, source_path.clone())
        }
        crate::export::ExportFormat::Pdf => {
            crate::export::ExportOptions::for_pdf(&settings, default_title, source_path.clone())
        }
    };
    if no_embed_images {
        opts.embed_local_images = false;
    }
    if let Some(theme_raw) = theme_flag {
        match parse_cli_export_theme(theme_raw) {
            Some(t) => {
                opts.app_theme = t;
                opts.print_light = !t.is_dark();
            }
            None => {
                eprintln!("error: unknown theme `{theme_raw}`");
                return 2;
            }
        }
    }

    match format {
        crate::export::ExportFormat::Html => {
            let out_path: Option<PathBuf> = if let Some(out) = out_flag {
                Some(PathBuf::from(out))
            } else {
                source_path.as_ref().map(|p| p.with_extension("html"))
            };

            if let Some(out) = out_path {
                match crate::export::export_markdown_to_html_file(&markdown, &out, &opts) {
                    Ok(report) => {
                        let out_display = out.to_string_lossy().replace('\\', "/");
                        if json {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&serde_json::json!({
                                    "format": "html",
                                    "output": out_display,
                                    "bytes": report.html.len(),
                                    "diagrams_rendered": report.diagrams_rendered,
                                    "diagrams_failed": report.diagrams_failed,
                                    "images_embedded": report.images_embedded
                                }))
                                .unwrap_or_else(|_| "{}".to_string())
                            );
                        } else {
                            println!(
                                "Exported HTML -> {} ({} bytes, {} diagram(s), {} image(s))",
                                out_display,
                                report.html.len(),
                                report.diagrams_rendered,
                                report.images_embedded
                            );
                        }
                        0
                    }
                    Err(err) => {
                        eprintln!("error: {err}");
                        1
                    }
                }
            } else {
                let report = crate::export::export_markdown_to_html(&markdown, &opts);
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "format": "html",
                            "output": "stdout",
                            "bytes": report.html.len(),
                            "diagrams_rendered": report.diagrams_rendered,
                            "diagrams_failed": report.diagrams_failed,
                            "images_embedded": report.images_embedded,
                            "html": report.html
                        }))
                        .unwrap_or_else(|_| "{}".to_string())
                    );
                } else {
                    print!("{}", report.html);
                }
                0
            }
        }
        crate::export::ExportFormat::Pdf => {
            let Some(out) = out_flag
                .map(PathBuf::from)
                .or_else(|| source_path.as_ref().map(|p| p.with_extension("pdf")))
            else {
                eprintln!("error: --out <file.pdf> is required when exporting PDF from stdin");
                return 2;
            };
            match crate::export::export_markdown_to_pdf(&markdown, &out, &opts) {
                Ok(report) => {
                    let out_display = report.output_path.to_string_lossy().replace('\\', "/");
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "format": "pdf",
                                "output": out_display,
                                "bytes": report.bytes,
                                "diagrams_rendered": report.diagrams_rendered,
                                "diagrams_failed": report.diagrams_failed,
                                "images_embedded": report.images_embedded,
                                "engine": report.engine
                            }))
                            .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!(
                            "Exported PDF -> {} ({} bytes via {}, {} diagram(s))",
                            out_display, report.bytes, report.engine, report.diagrams_rendered
                        );
                    }
                    0
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    1
                }
            }
        }
    }
}

// ============================================================================
// Subcommands: history & settings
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
        let files = cache.clear_files();
        let folders = cache.clear_folders();
        cache.save();
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "cleared": true,
                    "cleared_files": files,
                    "cleared_folders": folders
                })
            );
        } else {
            println!("Cleared {files} recent file(s) and {folders} recent folder(s).");
        }
        return 0;
    }

    if has_flag(args, "--clear-files") || has_flag(args, "--clear-folders") {
        let files = if has_flag(args, "--clear-files") {
            cache.clear_files()
        } else {
            0
        };
        let folders = if has_flag(args, "--clear-folders") {
            cache.clear_folders()
        } else {
            0
        };
        cache.save();
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "cleared": true,
                    "cleared_files": files,
                    "cleared_folders": folders
                })
            );
        } else {
            println!("Cleared {files} recent file(s) and {folders} recent folder(s).");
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

fn cmd_update(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let check_only = has_flag(args, "--check");
    let include_pre = has_flag(args, "--pre") || VmdSettings::load().update_include_prereleases;

    match crate::updater::check_for_updates_blocking(APP_VERSION, include_pre) {
        Ok(None) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "current_version": APP_VERSION,
                        "update_available": false
                    })
                );
            } else {
                println!("VMD {APP_VERSION} is already up to date.");
            }
            0
        }
        Ok(Some(info)) => {
            if check_only {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "current_version": APP_VERSION,
                            "update_available": true,
                            "release": info
                        }))
                        .unwrap_or_default()
                    );
                } else {
                    println!(
                        "Update available: VMD {} -> {} ({})",
                        APP_VERSION, info.version, info.html_url
                    );
                }
                return 0;
            }

            if !json {
                println!(
                    "Downloading {} ({:.1} MB) and verifying SHA-256...",
                    info.installer_name,
                    info.installer_size as f64 / 1_048_576.0
                );
            }
            match crate::updater::download_and_verify_update_blocking(&info) {
                Ok(installer_path) => {
                    match crate::updater::spawn_silent_update_and_relaunch(&installer_path, false) {
                        Ok(()) => {
                            if json {
                                println!(
                                    "{}",
                                    serde_json::json!({
                                        "updating": true,
                                        "from": APP_VERSION,
                                        "to": info.version,
                                        "installer": installer_path
                                    })
                                );
                            } else {
                                println!(
                                    "SHA-256 verified. Applying VMD {} update silently in the background...",
                                    info.version
                                );
                            }
                            0
                        }
                        Err(e) => {
                            eprintln!("error: {e}");
                            1
                        }
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        Err(e) => {
            if json {
                println!("{}", serde_json::json!({ "error": e }));
            } else {
                eprintln!("error: update check failed: {e}");
            }
            1
        }
    }
}

fn sanitize_explorer_path_arg(raw: &str) -> String {
    // When Windows Explorer invokes `"vmd.exe" "%V"` on a drive root like `C:\`,
    // the trailing backslash before the quote is parsed as a literal `"` (`C:"`).
    let bytes = raw.as_bytes();
    if bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'"' {
        return format!("{}:\\", raw.chars().next().unwrap());
    }
    raw.trim_end_matches('"').to_string()
}

fn cmd_rename(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let update_links = !has_flag(args, "--no-update-links");
    let root = flag_value(args, "--root").map(PathBuf::from);
    let pos = positional_args(args, &["--root"]);
    if pos.len() < 2 {
        eprintln!(
            "usage: vmd rename <old.md> <new.md> [--root <dir>] [--no-update-links] [--json]"
        );
        return 2;
    }
    let old_path = PathBuf::from(pos[0]);
    let new_path = PathBuf::from(pos[1]);
    match crate::vault_ops::rename_with_link_update(
        root.as_deref(),
        &old_path,
        &new_path,
        update_links,
    ) {
        Ok(report) => {
            let base_opt = root
                .as_deref()
                .map(normalize_path)
                .or_else(|| report.old_path.parent().map(Path::to_path_buf));
            let base_ref = base_opt.as_deref();
            let old_file = relative_display(&report.old_path, base_ref);
            let new_file = relative_display(&report.new_path, base_ref);
            let updated_files: Vec<String> = report
                .updated_files
                .iter()
                .map(|p| relative_display(p, base_ref))
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "file": new_file,
                        "old_file": old_file,
                        "new_file": new_file,
                        "updated_files": updated_files,
                        "links_updated": report.links_updated,
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                );
            } else if report.links_updated > 0 {
                println!(
                    "Renamed `{old_file}` -> `{new_file}` (updated {} link(s) across {} file(s)).",
                    report.links_updated,
                    updated_files.len()
                );
            } else {
                println!("Renamed `{old_file}` -> `{new_file}`.");
            }
            0
        }
        Err(e) => {
            if json {
                println!("{}", serde_json::json!({ "error": e }));
            } else {
                eprintln!("error: {e}");
            }
            1
        }
    }
}

fn cmd_context_menu(args: &[String]) -> i32 {
    let json = has_flag(args, "--json");
    let explicit_exe = flag_value(args, "--exe").map(PathBuf::from);
    let pos = positional_args(args, &["--exe"]);
    let action = pos
        .first()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "status".to_string());

    match action.as_str() {
        "status" => {
            let st = crate::shell_menu::explorer_context_menu_status();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&st).unwrap_or_else(|_| "{}".to_string())
                );
            } else if !st.supported {
                println!("{}", st.windows_11_note);
            } else if st.registered {
                println!(
                    "Windows Explorer context menu: REGISTERED\n  Label:   {}\n  Command: {}\n  Note:    {}",
                    st.label.as_deref().unwrap_or(crate::shell_menu::CONTEXT_MENU_LABEL),
                    st.command.as_deref().unwrap_or(""),
                    st.windows_11_note
                );
            } else {
                println!(
                    "Windows Explorer context menu: NOT REGISTERED\n  Run `vmd context-menu install` to add \"Open in VMD\" for folders and files."
                );
            }
            0
        }
        "install" | "register" | "enable" => {
            match crate::shell_menu::register_explorer_context_menu(explicit_exe.as_deref()) {
                Ok(exe) => {
                    let st = crate::shell_menu::explorer_context_menu_status();
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "action": "install",
                                "exe": exe,
                                "status": st
                            }))
                            .unwrap_or_default()
                        );
                    } else {
                        println!(
                            "Registered \"Open in VMD\" in Windows Explorer for folders, folder backgrounds, drives, and files.\n  Target: {}\n  Note:   {}",
                            exe.display(),
                            st.windows_11_note
                        );
                    }
                    0
                }
                Err(e) => {
                    if json {
                        println!("{}", serde_json::json!({ "error": e }));
                    } else {
                        eprintln!("error: {e}");
                    }
                    1
                }
            }
        }
        "uninstall" | "unregister" | "remove" | "disable" => {
            match crate::shell_menu::unregister_explorer_context_menu() {
                Ok(()) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({
                                "action": "uninstall",
                                "registered": false
                            })
                        );
                    } else {
                        println!("Removed \"Open in VMD\" from Windows Explorer context menus.");
                    }
                    0
                }
                Err(e) => {
                    if json {
                        println!("{}", serde_json::json!({ "error": e }));
                    } else {
                        eprintln!("error: {e}");
                    }
                    1
                }
            }
        }
        other => {
            eprintln!(
                "error: unknown context-menu action `{other}` (expected: status, install, uninstall)"
            );
            2
        }
    }
}

fn print_help(json: bool) {
    if json {
        let schema = serde_json::json!({
            "name": "vmd",
            "version": APP_VERSION,
            "description": "Ultra-fast native Markdown sidecar, viewer, editor, MCP server & pure-Rust Mermaid CLI",
            "gui_flags": [
                "--mode <view|split|edit>",
                "--theme <dark|light>",
                "--sidebar <open|closed>",
                "--section <heading|slug>",
                "--line <N>",
                "--follow",
                "--pin",
                "--zen",
                "--no-restore",
                "--new-window",
                "--settings"
            ],
            "commands": [
                {
                    "name": "mcp",
                    "usage": "vmd mcp",
                    "description": "Run the built-in Model Context Protocol (MCP) JSON-RPC 2.0 stdio server"
                },
                {
                    "name": "mcp-config",
                    "usage": "vmd mcp-config [--client antigravity|claude|cursor|vscode]",
                    "description": "Print ready-to-paste MCP server configuration JSON (points directly to VMD\\vmd.exe so MCP hosts start in ~8ms without spawning the console wrapper or flashing a window)"
                },
                {
                    "name": "present",
                    "usage": "vmd present <file|folder> [--section <heading>] [--line N] [--mode view|split|edit] [--follow] [--pin] [--no-focus] [--json]",
                    "description": "Open or navigate a document in the human's live VMD sidecar window (<2ms IPC)"
                },
                {
                    "name": "status",
                    "usage": "vmd status [--json]",
                    "description": "Query the live VMD sidecar window state (active file, section in viewport, open tabs, pending reviews)"
                },
                {
                    "name": "review",
                    "usage": "vmd review [<file>] [--prompt] [--add <text> --line N] [--resolve <id>|--resolve-all] [--clear-resolved] [--json]",
                    "description": "Read, format as an agent prompt, add, or resolve human Markdown review comments"
                },
                {
                    "name": "context",
                    "usage": "vmd context [<dir|file>] [--budget 4000] [--json]",
                    "description": "Build a token-budgeted workspace documentation map (AGENTS.md, PLAN.md, README.md, outlines & open tasks)"
                },
                {
                    "name": "search",
                    "usage": "vmd search [<dir|file>] <query> [--max 30] [--json]",
                    "description": "Heading-scoped full-text Markdown search with H1 › H2 › H3 section breadcrumbs"
                },
                {
                    "name": "graph",
                    "usage": "vmd graph [<dir>] [--mermaid] [--json]",
                    "description": "Analyze workspace Markdown & Obsidian wikilink graph, broken cross-doc links, orphans, and emit Mermaid diagram"
                },
                {
                    "name": "backlinks",
                    "usage": "vmd backlinks <file.md> [--root <dir>] [--json]",
                    "description": "Discover all workspace Markdown files linking to a note via Obsidian [[wikilinks]], ![[embeds]], or relative links"
                },
                {
                    "name": "inspect",
                    "usage": "vmd inspect <file|-> [--json]",
                    "description": "Inspect frontmatter, token/word stats, headings, diagrams, code blocks, links, and tasks (fenced diagram blocks such as mermaid, dot/graphviz, and math/latex are counted under diagrams, not code_blocks)"
                },
                {
                    "name": "outline",
                    "usage": "vmd outline <file|-> [--max-depth N] [--json]",
                    "description": "Extract heading hierarchy with slugs and line numbers"
                },
                {
                    "name": "section",
                    "usage": "vmd section <file|-> <heading-query> [--replace <text|->|--append <text|->|--prepend <text|->|--insert-after <text|->|--delete] [--json]",
                    "description": "Surgically read or AST-safely mutate a Markdown section by heading title or slug"
                },
                {
                    "name": "frontmatter",
                    "usage": "vmd frontmatter <file|-> [--get <key>] [--set <key=val>...] [--delete <key>...] [--json]",
                    "description": "Read, set, or delete YAML frontmatter properties"
                },
                {
                    "name": "tasks",
                    "usage": "vmd tasks [<file|dir|->] [--toggle N|--check N|--uncheck N] [--add <text> [--under <heading>]] [--todo-only] [--json]",
                    "description": "List, toggle, check/uncheck, or add GFM checklist tasks across a file or entire workspace"
                },
                {
                    "name": "validate",
                    "usage": "vmd validate <file|dir>... [--strict] [--no-diagrams] [--no-links] [--json]",
                    "description": "Validate Mermaid, Graphviz DOT, and LaTeX Math in pure Rust, plus local file links, anchors, and headings (warns on duplicate-heading only under the same parent section, and warns on ambiguous-anchor whenever a link targets a duplicated heading slug)"
                },
                {
                    "name": "render-diagram",
                    "usage": "vmd render-diagram <file.md|file.mmd|file.dot|file.tex|-> [--dialect mermaid|dot|neato|circo|latex] [--index N|--all] [--out <path|dir>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]",
                    "description": "Headlessly render Mermaid, Graphviz DOT, or LaTeX Math to PNG or SVG in pure Rust"
                },
                {
                    "name": "export",
                    "usage": "vmd export <file|-> [--to html|pdf] [--out <path>] [--theme dark|light|<theme>] [--no-embed-images] [--json]",
                    "description": "Export Markdown to a self-contained single-file HTML document (with theme CSS, highlighted code, OKF cards, embedded images & inline SVG diagrams) or print-ready vector PDF"
                },
                {
                    "name": "query",
                    "usage": "vmd query <file|-> <--frontmatter|--code [--lang X]|--links|--tables|--diagrams> [--json]",
                    "description": "Extract structured frontmatter, code blocks, tables, links, or Mermaid sources"
                },
                {
                    "name": "history",
                    "usage": "vmd history [--remove <path>] [--clear|--clear-files|--clear-folders] [--json]",
                    "description": "View or manage cached recent files and parent folders"
                },
                {
                    "name": "settings",
                    "usage": "vmd settings [--reset] [--json]",
                    "description": "Inspect or reset VMD user settings (settings.json)"
                },
                {
                    "name": "update",
                    "usage": "vmd update [--check] [--pre] [--json]",
                    "description": "Check GitHub Releases for VMD updates, verify SHA-256, and install silently"
                },
                {
                    "name": "context-menu",
                    "usage": "vmd context-menu [status|install|uninstall] [--exe <path>] [--json]",
                    "description": "Register, inspect, or remove the Windows Explorer 'Open in VMD' context menu for folders and files"
                },
                {
                    "name": "rename",
                    "usage": "vmd rename <old.md> <new.md> [--root <dir>] [--no-update-links] [--json]",
                    "description": "Rename or move a note and automatically rewrite vault-wide [[wikilinks]], ![[embeds]], and Markdown links"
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
        r#"VMD {APP_VERSION} — Native Markdown Sidecar, Viewer, Editor, MCP Server & Agent CLI

USAGE:
  vmd [OPTIONS] [FILE|FOLDER...]           Open GUI sidecar (wakes running/tray instance in <2ms)
  vmd <COMMAND> [ARGS...]                  Run headless CLI / MCP tool (supports --json and `-` stdin)

GUI SIDECAR OPTIONS:
  -m, --mode <view|split|edit>             Initial mode for opened file(s)
  -s, --section <heading|slug>             Scroll straight to matching heading section
  -l, --line <N>                           Scroll straight to 1-based line number
      --follow                             Enable live Follow Agent auto-scroll on external writes
      --pin, --always-on-top               Pin VMD window always-on-top as a floating sidecar
      --zen, --fullscreen                  Start in Distraction-Free Full-Screen (Zen) Mode (View & Edit)
  -t, --theme <dark|light>                 Override UI & diagram theme
      --sidebar <open|closed>              Override primary sidebar state
      --no-restore                         Skip restoring previous session on empty launch
      --new-window                         Open a separate VMD window instead of reusing running instance
      --settings                           Open directly in VS Code-style Settings

LIVE SIDECAR & MCP COMMANDS:
  mcp                                      Start built-in Model Context Protocol (MCP) stdio server
  mcp-config [--client antigravity|claude|cursor|vscode]
                                           Print ready-to-paste MCP configuration JSON
  present <file|dir> [--section <h>] [--line N] [--mode M] [--follow] [--pin] [--no-focus] [--json]
                                           Drive the human's live VMD sidecar window remotely
  status [--json]                          Inspect live VMD sidecar window tabs, viewport & reviews
  review [<file>] [--prompt] [--add <txt> --line N] [--resolve <id>|--resolve-all] [--clear-resolved] [--json]
                                           Inspect, export prompt for, or resolve human review comments

WORKSPACE & SURGICAL AST COMMANDS:
  context [<dir|file>] [--budget 4000] [--json]
                                           Token-budgeted workspace doc map (AGENTS.md, PLAN.md, tasks)
  search [<dir|file>] <query> [--max 30] [--json]
                                           Heading-scoped Markdown search with section breadcrumbs
  graph [<dir>] [--mermaid] [--json]       Workspace Markdown & Obsidian link graph, broken links & Mermaid
  backlinks <file.md> [--root <dir>] [--json]
                                           Find incoming Obsidian [[wikilinks]], ![[embeds]] & Markdown links
  rename <old.md> <new.md> [--root <dir>] [--no-update-links] [--json]
                                           Rename/move a note and auto-rewrite vault-wide links
  inspect <file|-> [--json]                Frontmatter, token/word stats, headings, diagrams & tasks
                                           (fenced mermaid/dot/math blocks count as diagrams, not code blocks)
  outline <file|-> [--max-depth N] [--json] Heading tree with slugs and line numbers
  section <file|-> <query> [--replace|--append|--prepend|--insert-after <txt|->|--delete] [--json]
                                           Surgically read or AST-safely mutate a heading section
  frontmatter <file|-> [--get K] [--set K=V...] [--delete K...] [--json]
                                           Read, set, or delete YAML frontmatter (preserves multi-line YAML)
  tasks [<file|dir|->] [--toggle|--check|--uncheck N] [--add <txt> [--under <h>]] [--todo-only] [--json]
                                           List or mutate GFM checklist items across a file or repo
  validate <file|dir>... [--strict] [--no-diagrams] [--no-links] [--json]
                                           Lint links, anchors, Mermaid, Graphviz DOT & LaTeX Math
                                           (duplicate-heading warns only within the same parent section;
                                           any link targeting a duplicated slug warns as ambiguous-anchor)
  render-diagram <file|-> [--dialect mermaid|dot|neato|circo|latex] [--index N|--all] [--out <path>] [--format png|svg] [--theme dark|light] [--scale 2.0] [--json]
                                           Headlessly render Mermaid, Graphviz DOT & LaTeX Math to PNG or SVG
  export <file|-> [--to html|pdf] [--out <path>] [--theme dark|light|<preset>] [--no-embed-images] [--json]
                                           Export Markdown to self-contained single-file HTML or print-ready PDF
  query <file|-> <--frontmatter|--code [--lang X]|--links|--tables|--diagrams> [--json]
                                           Extract structured blocks as text or JSON
  history [--remove <path>] [--clear|--clear-files|--clear-folders] [--json]
                                           Inspect or clear cached recent files & folders
  settings [--reset] [--json]              Inspect or reset VMD user settings (settings.json)
  update [--check] [--pre] [--json]        Check GitHub Releases, verify SHA-256 & self-update
  context-menu [status|install|uninstall] [--exe <path>] [--json]
                                           Manage Windows Explorer "Open in VMD" folder/file menu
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
        let sec =
            extract_section(md, "architecture-overview").expect("section should match slug");
        assert_eq!(sec.heading, "Architecture Overview");
        assert_eq!(sec.level, 2);
        assert!(sec.approx_tokens > 5);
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

        let bad = "# Intro\n\nBroken [ref](#missing-heading) and inline $\\frac{1}{$.\n\n```mermaid\nflowchart LR\nA --> -->\n```\n";
        let (issues, count) = validate_document("bad.md", None, bad, true, true, &backend);
        assert_eq!(count, 1);
        assert!(issues.iter().any(|i| i.code == "broken-anchor"));
        assert!(issues.iter().any(|i| i.code == "mermaid-syntax"));
        assert!(issues.iter().any(|i| i.code == "latex-syntax"));

        // Cross-file broken anchor check
        let dir = std::env::temp_dir().join("vmd_cross_anchor_test");
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("target.md");
        let caller = dir.join("caller.md");
        std::fs::write(&target, "# Real Heading\n\nBody.\n").unwrap();
        let caller_src = "See [ok](target.md#real-heading) and [bad](target.md#missing-sec).\n";
        let (cross_issues, _) =
            validate_document("caller.md", Some(&caller), caller_src, false, true, &backend);
        assert_eq!(cross_issues.len(), 1);
        assert_eq!(cross_issues[0].code, "broken-anchor");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_gui_launch_flags_including_sidecar_options() {
        let args: Vec<String> = vec![
            "--mode".into(),
            "split".into(),
            "--theme".into(),
            "light".into(),
            "--sidebar".into(),
            "open".into(),
            "--section".into(),
            "auth-flow".into(),
            "--follow".into(),
            "--pin".into(),
            "--zen".into(),
            "README.md".into(),
        ];
        match handle_cli_args(&args) {
            CliOutcome::LaunchGui(opts) => {
                assert_eq!(opts.mode, Some(ViewMode::Split));
                assert_eq!(opts.dark_mode, Some(false));
                assert_eq!(opts.sidebar_open, Some(true));
                assert_eq!(opts.section.as_deref(), Some("auth-flow"));
                assert_eq!(opts.follow_agent, Some(true));
                assert_eq!(opts.always_on_top, Some(true));
                assert_eq!(opts.zen_mode, Some(true));
                assert!(matches!(opts.target, LaunchTarget::Files(f) if f.len() == 1));
            }
            CliOutcome::Exit(code) => panic!("expected GUI launch, got Exit({code})"),
        }
    }

    #[test]
    fn sanitizes_explorer_drive_root_quote_escape() {
        assert_eq!(sanitize_explorer_path_arg(r#"C:""#), r"C:\");
        assert_eq!(sanitize_explorer_path_arg(r#"D:""#), r"D:\");
        assert_eq!(
            sanitize_explorer_path_arg(r"C:\Users\thoma\Projects\vmd"),
            r"C:\Users\thoma\Projects\vmd"
        );
    }

    #[test]
    fn validates_individual_relative_okf_files_consistently_with_dir_and_graph() {
        let dir = std::env::temp_dir().join(format!(
            "vmd_okf_validate_rel_files_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("concepts")).unwrap();
        std::fs::create_dir_all(dir.join("systems")).unwrap();

        std::fs::write(
            dir.join("index.md"),
            "# Test OKF Bundle\n\n- [Denon](/systems/denon-desktop.md)\n- [Alpha](/concepts/alpha.md#summary)\n",
        )
        .unwrap();
        std::fs::write(dir.join("log.md"), "# Log\n\n## 2026-12-06\n\nInit.\n").unwrap();
        std::fs::write(
            dir.join("concepts").join("alpha.md"),
            "---\ntype: Principle\ntitle: Alpha\n---\n\n# Summary\n\nSee [Denon](/systems/denon-desktop.md).\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("systems").join("codex-desktop-local-tooling.md"),
            "---\ntype: System\ntitle: Codex Desktop and Local Tooling\n---\n\n# Summary\n\nTooling.\n",
        )
        .unwrap();
        let denon_src = "---\ntype: System\ntitle: DENON Desktop\n---\n\n# Summary\n\n- [Codex Desktop and Local Tooling](/systems/codex-desktop-local-tooling.md)\n- [Sibling relative](codex-desktop-local-tooling.md)\n- [Parent relative](../concepts/alpha.md#summary)\n";
        std::fs::write(dir.join("systems").join("denon-desktop.md"), denon_src).unwrap();

        // 1. Directory graph has zero broken edges
        let graph = crate::workspace::build_markdown_graph(&dir);
        assert_eq!(graph.broken_edges, 0);

        // 2. Directory validation passes with zero errors
        let dir_report = validate_path_report(&dir, false).unwrap();
        assert_eq!(dir_report["errors"], 0);

        // 3. Individual files passed as *relative* paths from the bundle root (like
        // `vmd validate index.md systems/denon-desktop.md --json`) must resolve identically!
        let prev_cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(&dir).unwrap();
        let backend = MermaidBackend;
        let idx_src = std::fs::read_to_string("index.md").unwrap();
        let (idx_issues, _) = validate_document(
            "index.md",
            Some(Path::new("index.md")),
            &idx_src,
            false,
            true,
            &backend,
        );
        let (denon_issues, _) = validate_document(
            "systems/denon-desktop.md",
            Some(Path::new("systems/denon-desktop.md")),
            denon_src,
            false,
            true,
            &backend,
        );

        // 4. Genuine broken root-relative and ordinary relative links must still fail
        let broken_src = "---\ntype: System\ntitle: Broken\n---\n\n# Summary\n\n- [Missing root](/systems/does-not-exist.md)\n- [Missing rel](../concepts/nope.md)\n";
        let (broken_issues, _) = validate_document(
            "systems/denon-desktop.md",
            Some(Path::new("systems/denon-desktop.md")),
            broken_src,
            false,
            true,
            &backend,
        );

        let _ = std::env::set_current_dir(&prev_cwd);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            idx_issues.iter().all(|i| i.severity != "error"),
            "unexpected errors validating relative index.md: {idx_issues:?}"
        );
        assert!(
            denon_issues.iter().all(|i| i.severity != "error"),
            "unexpected errors validating relative systems/denon-desktop.md: {denon_issues:?}"
        );
        let broken_count = broken_issues
            .iter()
            .filter(|i| i.code == "broken-link")
            .count();
        assert_eq!(
            broken_count, 2,
            "expected both broken root-relative and ordinary relative links to be reported: {broken_issues:?}"
        );
    }

    #[test]
    fn validate_changelog_suppresses_cross_parent_duplicates_but_warns_same_parent_and_ambiguous_links() {
        let backend = MermaidBackend;

        // 1. Keep a Changelog repeats Added/Changed/Fixed under separate version headings -> 0 warnings
        let changelog = "\
# Changelog

## [1.1.0] - 2026-12-01

### Added
- New MCP tool.

### Changed
- Faster parser.

### Fixed
- Crash on empty file.

## [1.0.0] - 2026-11-01

### Added
- Initial release.

### Changed
- Layout defaults.

### Fixed
- Link resolution.
";
        let (cl_issues, _) =
            validate_document("CHANGELOG.md", None, changelog, false, true, &backend);
        assert!(
            cl_issues.is_empty(),
            "Keep a Changelog headings under different versions should not warn: {cl_issues:?}"
        );

        // 2. Same-parent duplicate headings MUST still warn with `duplicate-heading`
        let same_parent = "\
# API

## Endpoints

### Auth

First auth section.

### Auth

Second auth section under the same parent.
";
        let (sp_issues, _) =
            validate_document("API.md", None, same_parent, false, true, &backend);
        assert_eq!(sp_issues.len(), 1, "expected 1 same-parent duplicate warning: {sp_issues:?}");
        assert_eq!(sp_issues[0].severity, "warning");
        assert_eq!(sp_issues[0].code, "duplicate-heading");

        // 3. Linking to a duplicated anchor inside the same document emits `ambiguous-anchor`
        let linked_changelog = format!("{changelog}\nSee [what changed](#added) for details.\n");
        let (ambig_issues, _) =
            validate_document("CHANGELOG.md", None, &linked_changelog, false, true, &backend);
        assert_eq!(
            ambig_issues.len(),
            1,
            "expected 1 ambiguous-anchor warning: {ambig_issues:?}"
        );
        assert_eq!(ambig_issues[0].severity, "warning");
        assert_eq!(ambig_issues[0].code, "ambiguous-anchor");

        // 4. Cross-file link `CHANGELOG.md#fixed` targeting a duplicated heading also warns
        let dir = std::env::temp_dir().join(format!(
            "vmd_ambig_cross_anchor_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cl_path = dir.join("CHANGELOG.md");
        let readme_path = dir.join("README.md");
        std::fs::write(&cl_path, changelog).unwrap();
        let readme = "# Project\n\nSee [recent fixes](CHANGELOG.md#fixed).\n";
        std::fs::write(&readme_path, readme).unwrap();

        let (cross_issues, _) =
            validate_document("README.md", Some(&readme_path), readme, false, true, &backend);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            cross_issues.len(),
            1,
            "expected 1 cross-file ambiguous-anchor warning: {cross_issues:?}"
        );
        assert_eq!(cross_issues[0].severity, "warning");
        assert_eq!(cross_issues[0].code, "ambiguous-anchor");
    }

    #[test]
    fn directory_commands_agree_on_file_count_forward_slashes_and_file_key() {
        let dir = std::env::temp_dir().join(format!(
            "vmd_dir_consistency_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("external-plugins").join("apple")).unwrap();
        std::fs::create_dir_all(dir.join(".agents").join("skills")).unwrap();
        std::fs::create_dir_all(dir.join("Tests").join("bin").join("Debug")).unwrap();

        std::fs::write(dir.join(".gitignore"), "[Bb]in/\n[Oo]bj/\n").unwrap();
        std::fs::write(
            dir.join("README.md"),
            "# Repo\n\n```mermaid\nflowchart LR\n  A --> B\n```\n",
        )
        .unwrap();
        std::fs::write(dir.join("TODO.md"), "# Board\n\n- [ ] Check CLI\n").unwrap();
        std::fs::write(
            dir.join("external-plugins").join("apple").join("README.md"),
            "# Apple Plugin\n\nSee [missing](nope.md).\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("external-plugins").join("apple").join("CHANGELOG.md"),
            "# Changelog\n\n## [1.1.0]\n### Added\n- A\n## [1.0.0]\n### Added\n- B\n",
        )
        .unwrap();
        // Ignored extras (must not be counted by ANY command)
        std::fs::write(dir.join(".agents").join("skills").join("SKILL.md"), "# Skill\n").unwrap();
        std::fs::write(
            dir.join("Tests").join("bin").join("Debug").join("README.md"),
            "# Build output\n",
        )
        .unwrap();

        let val = validate_path_report(&dir, false).unwrap();
        let ctx = build_context_pack(&dir, 10_000);
        let search = search_markdown(&dir, "Apple", 20);
        let graph = build_markdown_graph(&dir);

        assert_eq!(val["files_checked"], 4);
        assert_eq!(ctx.total_markdown_files, 4);
        assert_eq!(search.files_scanned, 4);
        assert_eq!(graph.nodes.len(), 4);

        // Validate reports the broken link with clean root-relative forward-slash path & `"file"` key
        let issues = val["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["file"], "external-plugins/apple/README.md");
        assert_eq!(issues[0]["code"], "broken-link");

        // Inspect uses `"file"` key (not `"source"`) and counts fenced mermaid under diagrams, not code blocks
        let readme_src = std::fs::read_to_string(dir.join("README.md")).unwrap();
        let doc = parse_markdown(&readme_src);
        let inspected = inspect_document_value("README.md".to_string(), &readme_src, &doc);
        assert_eq!(inspected["file"], "README.md");
        assert!(inspected.get("source").is_none());
        assert_eq!(inspected["stats"]["diagram_count"], 1);
        assert_eq!(inspected["stats"]["code_block_count"], 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mutations_preserve_exact_bytes_bom_crlf_and_trailing_newline() {
        let assert_no_bare_lf = |s: &str, label: &str| {
            let bytes = s.as_bytes();
            for (i, &b) in bytes.iter().enumerate() {
                if b == b'\n' {
                    assert!(
                        i > 0 && bytes[i - 1] == b'\r',
                        "{label}: found bare LF at byte {i} in {s:?}"
                    );
                }
            }
        };

        // 1. Keep a Changelog with UTF-8 BOM + CRLF + trailing newline
        let cl_head = "\u{feff}# Changelog\r\n\r\nAll notable changes.\r\n\r\n";
        let cl_mid = "## [1.1.0]\r\n\r\n### Added\r\n- Item A\r\n\r\n";
        let cl_tail = "## [1.0.0]\r\n\r\n### Fixed\r\n- Legacy bug\r\n";
        let cl_crlf = format!("{cl_head}{cl_mid}{cl_tail}");

        // --replace
        let (replaced, _) = mutate_section(
            &cl_crlf,
            "1.1.0",
            SectionWriteOp::Replace("### Added\n- Replaced item".to_string()),
        )
        .unwrap();
        assert!(replaced.starts_with(cl_head));
        assert!(replaced.ends_with(cl_tail));
        assert_no_bare_lf(&replaced, "section replace");

        // --append
        let (appended, _) = mutate_section(
            &cl_crlf,
            "1.1.0",
            SectionWriteOp::Append("### Changed\n- Extra item".to_string()),
        )
        .unwrap();
        assert!(appended.starts_with(&format!("{cl_head}## [1.1.0]\r\n\r\n### Added\r\n- Item A")));
        assert!(appended.ends_with(cl_tail));
        assert_no_bare_lf(&appended, "section append");

        // --prepend
        let (prepended, _) = mutate_section(
            &cl_crlf,
            "1.1.0",
            SectionWriteOp::Prepend("Release highlights.".to_string()),
        )
        .unwrap();
        assert!(prepended.starts_with(&format!("{cl_head}## [1.1.0]\r\n\r\nRelease highlights.\r\n\r\n### Added\r\n- Item A")));
        assert!(prepended.ends_with(cl_tail));
        assert_no_bare_lf(&prepended, "section prepend");

        // --insert-after
        let (inserted, _) = mutate_section(
            &cl_crlf,
            "1.1.0",
            SectionWriteOp::InsertAfter("## [1.0.5]\n\n### Fixed\n- Hotfix".to_string()),
        )
        .unwrap();
        assert!(inserted.starts_with(&format!("{cl_head}## [1.1.0]\r\n\r\n### Added\r\n- Item A\r\n\r\n## [1.0.5]\r\n\r\n### Fixed\r\n- Hotfix\r\n\r\n")));
        assert!(inserted.ends_with(cl_tail));
        assert_no_bare_lf(&inserted, "section insert-after");

        // --delete
        let (deleted, _) = mutate_section(&cl_crlf, "1.1.0", SectionWriteOp::Delete).unwrap();
        assert_eq!(deleted, format!("{cl_head}{cl_tail}"));
        assert_no_bare_lf(&deleted, "section delete");

        // No trailing newline preserved on last section
        let cl_no_nl = cl_crlf.trim_end_matches("\r\n");
        let (replaced_no_nl, _) = mutate_section(
            cl_no_nl,
            "1.0.0",
            SectionWriteOp::Append("- Second fix".to_string()),
        )
        .unwrap();
        assert!(!replaced_no_nl.ends_with('\n'));
        assert!(replaced_no_nl.starts_with(cl_head));
        assert_no_bare_lf(&replaced_no_nl, "section append no trailing nl");

        // 2. YAML frontmatter with multi-line values + BOM + CRLF
        let fm_body = "# Architecture\r\n\r\nBody stays byte-identical.\r\n";
        let fm_doc = format!(
            "\u{feff}---\r\ntitle: Core Service\r\nstatus: draft\r\ntags:\r\n  - dotnet\r\n  - audio\r\ngenerated:\r\n  by: human:thomas\r\n  at: 2026-12-01\r\n---\r\n\r\n{fm_body}"
        );
        let (fm_updated, _) = mutate_frontmatter(
            &fm_doc,
            &[("status".to_string(), "stable".to_string())],
            &["title".to_string()],
        );
        assert!(fm_updated.starts_with("\u{feff}---\r\n"));
        assert!(!fm_updated.contains("title:"));
        assert!(fm_updated.contains("status: stable\r\n"));
        assert!(fm_updated.contains("tags:\r\n  - dotnet\r\n  - audio\r\n"));
        assert!(fm_updated.contains("generated:\r\n  by: human:thomas\r\n  at: 2026-12-01\r\n"));
        assert!(fm_updated.ends_with(fm_body));
        assert_no_bare_lf(&fm_updated, "frontmatter mutate");

        // 3. TODO board with BOM + CRLF + trailing newline
        let todo_prefix = "\u{feff}# Engineering Board\r\n\r\n## In Progress\r\n\r\n";
        let todo_suffix = "\r\n\r\n## Done\r\n\r\n- [x] Ship v1.0.5\r\n";
        let todo_doc = format!("{todo_prefix}- [ ] Fix validate noise\r\n- [ ] Unify walker{todo_suffix}");

        let (toggled, item) =
            set_task_state_in_content("TODO.md", &todo_doc, 0, None).unwrap();
        assert!(item.checked);
        assert_eq!(
            toggled,
            format!("{todo_prefix}- [x] Fix validate noise\r\n- [ ] Unify walker{todo_suffix}")
        );
        assert_no_bare_lf(&toggled, "tasks toggle");

        let added = add_task_to_content(&toggled, "Add regression tests", Some("In Progress"))
            .unwrap();
        assert_eq!(
            added,
            format!(
                "{todo_prefix}- [x] Fix validate noise\r\n- [ ] Unify walker\r\n- [ ] Add regression tests{todo_suffix}"
            )
        );
        assert_no_bare_lf(&added, "tasks add under");

        // 4. Link-safe rename preserves BOM, CRLF, trailing newline, and untouched lines/files
        let dir = std::env::temp_dir().join(format!("vmd_rename_bytes_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old_note = dir.join("old-guide.md");
        let new_note = dir.join("new-guide.md");
        let index = dir.join("README.md");
        let untouched = dir.join("NOTES.md");

        let old_note_bytes = "\u{feff}# Guide\r\n\r\nHello.\r\n";
        let index_before = "\u{feff}# Index\r\n\r\nRead [the guide](old-guide.md#intro) and [[old-guide]].\r\n\r\n```md\r\n[untouched](old-guide.md)\r\n```\r\n";
        let untouched_bytes = "\u{feff}# Untouched\r\n\r\nNo links here";
        std::fs::write(&old_note, old_note_bytes).unwrap();
        std::fs::write(&index, index_before).unwrap();
        std::fs::write(&untouched, untouched_bytes).unwrap();

        let rep = crate::vault_ops::rename_with_link_update(
            Some(&dir),
            &old_note,
            &new_note,
            true,
        )
        .unwrap();
        assert_eq!(rep.links_updated, 2);
        let index_after = std::fs::read_to_string(&index).unwrap();
        let expected_index = "\u{feff}# Index\r\n\r\nRead [the guide](new-guide.md#intro) and [[new-guide]].\r\n\r\n```md\r\n[untouched](old-guide.md)\r\n```\r\n";
        assert_eq!(index_after, expected_index);
        assert_no_bare_lf(&index_after, "rename referring file");
        assert_eq!(std::fs::read_to_string(&new_note).unwrap(), old_note_bytes);
        assert_eq!(std::fs::read_to_string(&untouched).unwrap(), untouched_bytes);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
