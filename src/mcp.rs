//! Embedded Model Context Protocol (MCP) stdio server (`vmd mcp`).
//!
//! Exposes VMD's structural Markdown AST tools, pure-Rust Mermaid validator, workspace
//! knowledge graph, human review queue, and live GUI sidecar remote control over JSON-RPC 2.0
//! with zero external runtime dependencies.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::cli::{extract_section, validate_path_report};
use crate::ipc::{IpcRequest, IpcResponse, try_send_ipc};
use crate::markdown::parse_markdown;
use crate::state::{ReviewStore, ViewMode, normalize_path};
use crate::workspace::{
    SectionWriteOp, add_task_to_content, approx_tokens, build_context_pack, build_markdown_graph,
    collect_tasks_across_target, mutate_frontmatter, mutate_section, search_markdown,
    set_task_state_in_content,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FramingMode {
    NewlineJson,
    ContentLength,
}

/// Runs the blocking MCP JSON-RPC 2.0 server over stdin/stdout.
pub fn run_mcp_stdio_server() -> i32 {
    disable_stdio_handle_inheritance();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    while let Some((raw_msg, framing)) = read_next_rpc_message(&mut reader) {
        let Ok(msg) = serde_json::from_str::<Value>(&raw_msg) else {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Parse error" }
            });
            let _ = write_rpc_message(&mut writer, &err_resp, framing);
            continue;
        };

        if let Some(resp) = handle_rpc_value(&msg)
            && write_rpc_message(&mut writer, &resp, framing).is_err()
        {
            break;
        }
    }
    0
}

/// Reads either a newline-delimited JSON-RPC line or an LSP-style `Content-Length` frame.
fn read_next_rpc_message(reader: &mut impl BufRead) -> Option<(String, FramingMode)> {
    loop {
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).ok()?;
        if bytes == 0 {
            return None; // EOF
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            return Some((trimmed.to_string(), FramingMode::NewlineJson));
        }

        // Content-Length header framing
        let mut content_length: Option<usize> = None;
        if let Some(val) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_length = val.trim().parse::<usize>().ok();
        }
        // Consume remaining headers until blank line
        loop {
            let mut hdr = String::new();
            let n = reader.read_line(&mut hdr).ok()?;
            if n == 0 || hdr == "\r\n" || hdr == "\n" {
                break;
            }
            if let Some(val) = hdr
                .trim()
                .strip_prefix("Content-Length:")
                .or_else(|| hdr.trim().strip_prefix("content-length:"))
            {
                content_length = val.trim().parse::<usize>().ok();
            }
        }
        if let Some(len) = content_length {
            let mut buf = vec![0u8; len];
            reader.read_exact(&mut buf).ok()?;
            let body = String::from_utf8(buf).ok()?;
            return Some((body, FramingMode::ContentLength));
        }
    }
}

fn write_rpc_message(
    writer: &mut impl Write,
    payload: &Value,
    framing: FramingMode,
) -> io::Result<()> {
    let serialized = serde_json::to_string(payload)?;
    match framing {
        FramingMode::NewlineJson => {
            writer.write_all(serialized.as_bytes())?;
            writer.write_all(b"\n")?;
        }
        FramingMode::ContentLength => {
            write!(
                writer,
                "Content-Length: {}\r\n\r\n{}",
                serialized.len(),
                serialized
            )?;
        }
    }
    writer.flush()
}

pub fn handle_rpc_value(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = msg.get("id").cloned();
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications have no `id` and expect no response.
    let id = id?;

    let result = match method {
        "initialize" => {
            let client_proto = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            Ok(json!({
                "protocolVersion": client_proto,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "vmd",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": "VMD is the native Markdown & pure-Rust Mermaid sidecar for human and agentic software engineering. Use vmd_active_context to see what the human is reading and check for pending review comments, vmd_context_pack/vmd_read_section/vmd_search for token-efficient reading, vmd_write_section/vmd_manage_tasks/vmd_frontmatter for AST-safe Markdown mutations, vmd_validate before presenting Mermaid diagrams, and vmd_present to display docs in the human's live sidecar window."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            Ok(dispatch_tool_call(name, &arguments))
        }
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "vmd://active",
                    "name": "Live VMD Sidecar Context",
                    "description": "Currently open tabs, active section, and live window state in the user's VMD sidecar.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "vmd://reviews",
                    "name": "Human Review Comments Queue",
                    "description": "Open block/section review comments anchored by the human engineer in VMD.",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            match uri {
                "vmd://active" => {
                    let body = build_active_context_json();
                    Ok(json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&body).unwrap_or_default()
                        }]
                    }))
                }
                "vmd://reviews" => {
                    let store = ReviewStore::load();
                    let open = store.open_comments(None);
                    let body = json!({
                        "open_count": open.len(),
                        "prompt": store.format_agent_prompt(None),
                        "comments": open,
                    });
                    Ok(json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&body).unwrap_or_default()
                        }]
                    }))
                }
                _ => Err((-32602, format!("Unknown resource URI `{uri}`"))),
            }
        }
        _ => Err((-32601, format!("Method not found: `{method}`"))),
    };

    match result {
        Ok(res) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": res
        })),
        Err((code, message)) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        })),
    }
}

fn tool_ok(payload: Value) -> Value {
    let text = if let Some(s) = payload.as_str() {
        s.to_string()
    } else {
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_err(msg: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": msg.into() }],
        "isError": true
    })
}

fn build_active_context_json() -> Value {
    let store = ReviewStore::load();
    let open_reviews = store.open_comments(None);
    let prompt = store.format_agent_prompt(None);

    match try_send_ipc(&IpcRequest::GetStatus, false) {
        Some(IpcResponse::LiveStatus { state }) => json!({
            "gui_running": true,
            "sidecar": state,
            "open_reviews_count": open_reviews.len(),
            "review_prompt": prompt,
        }),
        _ => {
            let session = crate::state::SessionState::load();
            json!({
                "gui_running": false,
                "last_session_workspace": session.workspace_root,
                "last_session_tabs": session.open_tabs.iter().map(|t| t.path.to_string_lossy().to_string()).collect::<Vec<_>>(),
                "open_reviews_count": open_reviews.len(),
                "open_reviews": open_reviews,
                "review_prompt": prompt,
            })
        }
    }
}

fn dispatch_tool_call(name: &str, args: &Value) -> Value {
    match name {
        "vmd_active_context" => tool_ok(build_active_context_json()),

        "vmd_present" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let path = normalize_path(Path::new(raw_path));
            let section = args
                .get("section")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let line = args
                .get("line")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let mode = args
                .get("mode")
                .and_then(Value::as_str)
                .and_then(|m| match m.to_ascii_lowercase().as_str() {
                    "view" => Some(ViewMode::View),
                    "split" => Some(ViewMode::Split),
                    "edit" => Some(ViewMode::Edit),
                    _ => None,
                });
            let follow_agent = args.get("follow_agent").and_then(Value::as_bool);
            let always_on_top = args.get("always_on_top").and_then(Value::as_bool);
            let focus = args.get("focus").and_then(Value::as_bool).unwrap_or(false);

            let (files, folder) = if path.is_dir() {
                (Vec::new(), Some(path.clone()))
            } else {
                (vec![path.clone()], None)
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
                zen_mode: None,
                focus,
            };

            if let Some(IpcResponse::Ok { message }) = try_send_ipc(&req, focus) {
                return tool_ok(json!({
                    "presented": true,
                    "reused_running_instance": true,
                    "path": path,
                    "section": section,
                    "message": message
                }));
            }

            // Spawn a fresh GUI sidecar instance detached
            match spawn_detached_gui(&path, section.as_deref(), line, mode, follow_agent) {
                Ok(()) => tool_ok(json!({
                    "presented": true,
                    "reused_running_instance": false,
                    "spawned_new_window": true,
                    "path": path,
                    "section": section
                })),
                Err(e) => tool_err(format!("failed to launch VMD sidecar window: {e}")),
            }
        }

        "vmd_context_pack" => {
            let target = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or(".");
            let budget = args
                .get("budget")
                .and_then(Value::as_u64)
                .map(|b| b as usize)
                .unwrap_or(4000)
                .clamp(250, 50_000);
            let pack = build_context_pack(Path::new(target), budget);
            tool_ok(serde_json::to_value(pack).unwrap_or_default())
        }

        "vmd_inspect" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let content = match std::fs::read_to_string(raw_path) {
                Ok(c) => c,
                Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
            };
            let doc = parse_markdown(&content);
            let out = crate::cli::inspect_document_value(raw_path.to_string(), &content, &doc);
            tool_ok(out)
        }

        "vmd_read_section" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let Some(heading) = args.get("heading").and_then(Value::as_str) else {
                return tool_err("missing required parameter `heading`");
            };
            let content = match std::fs::read_to_string(raw_path) {
                Ok(c) => c,
                Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
            };
            match extract_section(&content, heading) {
                Some(sec) => tool_ok(serde_json::to_value(sec).unwrap_or_default()),
                None => tool_err(format!("no heading matching `{heading}` in `{raw_path}`")),
            }
        }

        "vmd_write_section" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let Some(heading) = args.get("heading").and_then(Value::as_str) else {
                return tool_err("missing required parameter `heading`");
            };
            let op_str = args
                .get("operation")
                .and_then(Value::as_str)
                .unwrap_or("replace");
            let content_opt = args.get("content").and_then(Value::as_str);

            let op = match op_str {
                "replace" => {
                    let Some(body) = content_opt else {
                        return tool_err("missing required parameter `content` for operation `replace`");
                    };
                    SectionWriteOp::Replace(body.to_string())
                }
                "append" => {
                    let Some(body) = content_opt else {
                        return tool_err("missing required parameter `content` for operation `append`");
                    };
                    SectionWriteOp::Append(body.to_string())
                }
                "prepend" => {
                    let Some(body) = content_opt else {
                        return tool_err("missing required parameter `content` for operation `prepend`");
                    };
                    SectionWriteOp::Prepend(body.to_string())
                }
                "insert_after" => {
                    let Some(body) = content_opt else {
                        return tool_err(
                            "missing required parameter `content` for operation `insert_after`",
                        );
                    };
                    SectionWriteOp::InsertAfter(body.to_string())
                }
                "delete" => SectionWriteOp::Delete,
                other => {
                    return tool_err(format!(
                        "invalid operation `{other}` (expected: replace, append, prepend, insert_after, delete)"
                    ));
                }
            };

            let existing = match std::fs::read_to_string(raw_path) {
                Ok(c) => c,
                Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
            };
            let (updated, outcome) = match mutate_section(&existing, heading, op) {
                Ok(v) => v,
                Err(e) => return tool_err(e),
            };
            if let Err(e) = std::fs::write(raw_path, &updated) {
                return tool_err(format!("failed to write `{raw_path}`: {e}"));
            }
            tool_ok(serde_json::to_value(outcome).unwrap_or_default())
        }

        "vmd_manage_tasks" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("list");
            let path = Path::new(raw_path);

            match action {
                "list" => {
                    let todo_only = args
                        .get("todo_only")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let items = collect_tasks_across_target(path, todo_only);
                    let done = items.iter().filter(|t| t.checked).count();
                    tool_ok(json!({
                        "total": items.len(),
                        "done": done,
                        "todo": items.len().saturating_sub(done),
                        "items": items
                    }))
                }
                "check" | "uncheck" | "toggle" => {
                    let Some(idx) = args.get("index").and_then(Value::as_u64) else {
                        return tool_err("`index` is required for check/uncheck/toggle");
                    };
                    let desired = match action {
                        "check" => Some(true),
                        "uncheck" => Some(false),
                        _ => None,
                    };
                    let existing = match std::fs::read_to_string(path) {
                        Ok(c) => c,
                        Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
                    };
                    let (updated, item) =
                        match set_task_state_in_content(raw_path, &existing, idx as usize, desired)
                        {
                            Ok(v) => v,
                            Err(e) => return tool_err(e),
                        };
                    if let Err(e) = std::fs::write(path, &updated) {
                        return tool_err(format!("failed to write `{raw_path}`: {e}"));
                    }
                    tool_ok(json!({ "updated": true, "task": item }))
                }
                "add" => {
                    let Some(text) = args.get("text").and_then(Value::as_str) else {
                        return tool_err("`text` is required when action is `add`");
                    };
                    let under = args.get("under_heading").and_then(Value::as_str);
                    let existing = match std::fs::read_to_string(path) {
                        Ok(c) => c,
                        Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
                    };
                    let updated = match add_task_to_content(&existing, text, under) {
                        Ok(u) => u,
                        Err(e) => return tool_err(e),
                    };
                    if let Err(e) = std::fs::write(path, &updated) {
                        return tool_err(format!("failed to write `{raw_path}`: {e}"));
                    }
                    tool_ok(json!({
                        "added": true,
                        "text": text,
                        "under_heading": under
                    }))
                }
                other => tool_err(format!(
                    "unknown task action `{other}` (expected: list, check, uncheck, toggle, add)"
                )),
            }
        }

        "vmd_frontmatter" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let existing = match std::fs::read_to_string(raw_path) {
                Ok(c) => c,
                Err(e) => return tool_err(format!("failed to read `{raw_path}`: {e}")),
            };

            let mut sets = Vec::new();
            if let Some(obj) = args.get("set").and_then(Value::as_object) {
                for (k, v) in obj {
                    let val_str = match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    sets.push((k.clone(), val_str));
                }
            }
            let mut deletes = Vec::new();
            if let Some(arr) = args.get("delete").and_then(Value::as_array) {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        deletes.push(s.to_string());
                    }
                }
            }

            if sets.is_empty() && deletes.is_empty() {
                let doc = parse_markdown(&existing);
                let entries = doc.frontmatter.map(|fm| fm.entries).unwrap_or_default();
                return tool_ok(json!({ "path": raw_path, "frontmatter": entries }));
            }

            let (updated, entries) = mutate_frontmatter(&existing, &sets, &deletes);
            if let Err(e) = std::fs::write(raw_path, &updated) {
                return tool_err(format!("failed to write `{raw_path}`: {e}"));
            }
            tool_ok(json!({
                "updated": true,
                "path": raw_path,
                "frontmatter": entries,
                "approx_tokens": approx_tokens(&updated)
            }))
        }

        "vmd_search" => {
            let target = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let Some(query) = args.get("query").and_then(Value::as_str) else {
                return tool_err("missing required parameter `query`");
            };
            let max_results = args
                .get("max_results")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(30)
                .clamp(1, 200);
            let report = search_markdown(Path::new(target), query, max_results);
            tool_ok(serde_json::to_value(report).unwrap_or_default())
        }

        "vmd_graph" => {
            let target = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let include_mermaid = args
                .get("include_mermaid")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let graph = build_markdown_graph(Path::new(target));
            let mermaid = include_mermaid.then(|| graph.to_mermaid_flowchart());
            tool_ok(json!({
                "graph": graph,
                "mermaid": mermaid
            }))
        }

        "vmd_validate" => {
            let target = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let strict = args
                .get("strict")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match validate_path_report(Path::new(target), strict) {
                Ok(val) => tool_ok(val),
                Err(e) => tool_err(e),
            }
        }

        "vmd_backlinks" => {
            let Some(raw_path) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let target = normalize_path(Path::new(raw_path));
            let root = args
                .get("root")
                .and_then(Value::as_str)
                .map(|r| normalize_path(Path::new(r)))
                .unwrap_or_else(|| {
                    target
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."))
                });
            let entries = crate::dialects::obsidian::collect_backlinks(&root, &target);
            tool_ok(json!({
                "target": target.to_string_lossy(),
                "root": root.to_string_lossy(),
                "count": entries.len(),
                "backlinks": entries
            }))
        }

        "vmd_resolve_review" => {
            let mut store = ReviewStore::load();
            let all = args.get("all").and_then(Value::as_bool).unwrap_or(false);
            let file_filter = args
                .get("file")
                .and_then(Value::as_str)
                .map(|p| normalize_path(Path::new(p)));

            let resolved_count = if all {
                store.resolve_all(file_filter.as_deref())
            } else if let Some(id) = args.get("id").and_then(Value::as_u64) {
                usize::from(store.resolve_comment(id, true))
            } else {
                return tool_err("provide `id` or `all: true`");
            };
            if let Err(err) = store.try_save() {
                return tool_err(format!("failed to persist reviews.json: {err}"));
            }
            let _ = try_send_ipc(&IpcRequest::ReloadReviews, false);
            tool_ok(json!({
                "resolved_count": resolved_count,
                "remaining_open": store.open_comments(None).len()
            }))
        }

        "vmd_rename_note" => {
            let Some(old_raw) = args.get("old_path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `old_path`");
            };
            let Some(new_raw) = args.get("new_path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `new_path`");
            };
            let vault_root = args.get("vault_root").and_then(Value::as_str).map(PathBuf::from);
            let update_links = args
                .get("update_links")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            match crate::vault_ops::rename_with_link_update(
                vault_root.as_deref(),
                Path::new(old_raw),
                Path::new(new_raw),
                update_links,
            ) {
                Ok(report) => tool_ok(serde_json::to_value(report).unwrap_or_default()),
                Err(e) => tool_err(e),
            }
        }

        "vmd_okf_bundle_overview" => {
            let Some(path_raw) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let include_issues = args
                .get("include_issues")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            match crate::dialects::okf::analyze_okf_bundle(Path::new(path_raw)) {
                Ok(analysis) => {
                    let mut payload = json!({
                        "status": analysis.status,
                        "validation_summary": {
                            "ok": analysis.validation.ok,
                            "errors": analysis.validation.errors,
                            "warnings": analysis.validation.warnings,
                        }
                    });
                    if include_issues {
                        payload["issues"] =
                            serde_json::to_value(analysis.validation.issues).unwrap_or_default();
                    }
                    tool_ok(payload)
                }
                Err(e) => tool_err(e),
            }
        }

        "vmd_okf_query_concepts" => {
            let Some(path_raw) = args.get("path").and_then(Value::as_str) else {
                return tool_err("missing required parameter `path`");
            };
            let type_filter = args.get("type").and_then(Value::as_str);
            let tag_filter = args.get("tag").and_then(Value::as_str);
            let status_filter = args.get("status").and_then(Value::as_str);
            let query_filter = args
                .get("query")
                .and_then(Value::as_str)
                .map(|q| q.trim().to_ascii_lowercase())
                .filter(|q| !q.is_empty());
            let stale_only = args
                .get("stale_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let unindexed_only = args
                .get("unindexed_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(100)
                .clamp(1, 500) as usize;

            match crate::dialects::okf::analyze_okf_bundle(Path::new(path_raw)) {
                Ok(analysis) => {
                    let concepts: Vec<_> = analysis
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
                            if let Some(q) = &query_filter {
                                let matched = c.id.to_ascii_lowercase().contains(q)
                                    || c.title.to_ascii_lowercase().contains(q)
                                    || c.description
                                        .as_deref()
                                        .is_some_and(|d| d.to_ascii_lowercase().contains(q))
                                    || c.tags.iter().any(|t| t.to_ascii_lowercase().contains(q));
                                if !matched {
                                    return false;
                                }
                            }
                            true
                        })
                        .take(limit)
                        .collect();
                    tool_ok(json!({
                        "root": analysis.status.root,
                        "profile": analysis.status.profile,
                        "count": concepts.len(),
                        "concepts": concepts,
                    }))
                }
                Err(e) => tool_err(e),
            }
        }

        "vmd_export" => {
            let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                return tool_err("`path` is required");
            };
            let format_raw = args.get("format").and_then(Value::as_str).unwrap_or("html");
            let Some(format) = crate::export::ExportFormat::parse(format_raw) else {
                return tool_err(format!(
                    "unsupported format `{format_raw}` (expected `html` or `pdf`)"
                ));
            };
            let src = PathBuf::from(path_str);
            let markdown = match std::fs::read_to_string(&src) {
                Ok(t) => t,
                Err(err) => return tool_err(format!("failed to read {}: {err}", src.display())),
            };
            let norm = normalize_path(&src);
            let title = norm
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Document".to_string());
            let out_path = args
                .get("out_path")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| norm.with_extension(format.extension()));
            let settings = crate::state::VmdSettings::load();
            let mut opts = match format {
                crate::export::ExportFormat::Html => {
                    crate::export::ExportOptions::from_settings(&settings, title, Some(norm))
                }
                crate::export::ExportFormat::Pdf => {
                    crate::export::ExportOptions::for_pdf(&settings, title, Some(norm))
                }
            };
            if let Some(theme_str) = args.get("theme").and_then(Value::as_str) {
                match crate::cli::parse_cli_export_theme(theme_str) {
                    Some(t) => {
                        opts.app_theme = t;
                        opts.print_light = !t.is_dark();
                    }
                    None => return tool_err(format!("unknown theme `{theme_str}`")),
                }
            }
            match format {
                crate::export::ExportFormat::Html => {
                    match crate::export::export_markdown_to_html_file(&markdown, &out_path, &opts) {
                        Ok(report) => tool_ok(json!({
                            "format": format.as_str(),
                            "output": out_path.to_string_lossy().replace('\\', "/"),
                            "bytes": report.html.len(),
                            "diagrams_rendered": report.diagrams_rendered,
                            "diagrams_failed": report.diagrams_failed,
                            "images_embedded": report.images_embedded
                        })),
                        Err(e) => tool_err(e),
                    }
                }
                crate::export::ExportFormat::Pdf => {
                    match crate::export::export_markdown_to_pdf(&markdown, &out_path, &opts) {
                        Ok(report) => tool_ok(json!({
                            "format": format.as_str(),
                            "output": report.output_path.to_string_lossy().replace('\\', "/"),
                            "bytes": report.bytes,
                            "diagrams_rendered": report.diagrams_rendered,
                            "diagrams_failed": report.diagrams_failed,
                            "images_embedded": report.images_embedded,
                            "engine": report.engine
                        })),
                        Err(e) => tool_err(e),
                    }
                }
            }
        }

        other => tool_err(format!("unknown tool `{other}`")),
    }
}

/// Clears `HANDLE_FLAG_INHERIT` on this process's stdin/stdout/stderr handles on Windows so
/// detached child processes (like the VMD GUI spawned by `vmd_present`) never inherit the
/// MCP host's JSON-RPC pipes and block EOF after `vmd mcp` exits.
#[cfg(windows)]
fn disable_stdio_handle_inheritance() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(nStdHandle: u32) -> *mut std::ffi::c_void;
        fn SetHandleInformation(
            hObject: *mut std::ffi::c_void,
            dwMask: u32,
            dwFlags: u32,
        ) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;
    const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
    const INVALID_HANDLE_VALUE: isize = -1;

    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            let h = GetStdHandle(id);
            if !h.is_null() && (h as isize) != INVALID_HANDLE_VALUE {
                let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(not(windows))]
fn disable_stdio_handle_inheritance() {}

pub fn spawn_detached_gui(
    target: &Path,
    section: Option<&str>,
    line: Option<usize>,
    mode: Option<ViewMode>,
    follow_agent: Option<bool>,
) -> io::Result<()> {
    disable_stdio_handle_inheritance();
    let current_exe = std::env::current_exe()?;
    let gui_exe = resolve_gui_executable(&current_exe);

    let mut cmd = std::process::Command::new(gui_exe);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.arg("--new-window");
    cmd.arg(target);
    if let Some(sec) = section {
        cmd.arg("--section").arg(sec);
    }
    if let Some(ln) = line {
        cmd.arg("--line").arg(ln.to_string());
    }
    if let Some(m) = mode {
        cmd.arg("--mode").arg(m.label().to_ascii_lowercase());
    }
    if follow_agent == Some(true) {
        cmd.arg("--follow");
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let _ = cmd.spawn()?;
    Ok(())
}

fn resolve_gui_executable(current_exe: &Path) -> PathBuf {
    if let Some(dir) = current_exe.parent() {
        // When invoked via `$INSTDIR\bin\vmd.exe`, the GUI exe lives at `$INSTDIR\vmd.exe`.
        if dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            && let Some(parent) = dir.parent()
        {
            let candidate = parent.join("vmd.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
        let sibling = dir.join("vmd.exe");
        if sibling.is_file() {
            return sibling;
        }
    }
    current_exe.to_path_buf()
}

pub fn mcp_config_snippet(client: &str) -> String {
    let exe_str = std::env::current_exe()
        .ok()
        .map(|p| {
            // Prefer `vmd` if installed on PATH, otherwise full executable path
            p.to_string_lossy().to_string()
        })
        .unwrap_or_else(|| "vmd".to_string());

    match client.to_ascii_lowercase().as_str() {
        "vscode" => serde_json::to_string_pretty(&json!({
            "servers": {
                "vmd": {
                    "type": "stdio",
                    "command": exe_str,
                    "args": ["mcp"]
                }
            }
        }))
        .unwrap_or_default(),
        _ => serde_json::to_string_pretty(&json!({
            "mcpServers": {
                "vmd": {
                    "command": exe_str,
                    "args": ["mcp"]
                }
            }
        }))
        .unwrap_or_default(),
    }
}

fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "vmd_active_context",
            "description": "Inspect what the human engineer currently has open in their live VMD sidecar window (active file, section in viewport, open tabs, task progress) plus any pending human review comments.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "vmd_present",
            "description": "Open or navigate a Markdown file (or folder) in the human's live VMD sidecar window, jumping directly to a heading section or line without stealing terminal focus unless requested.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "File or folder path to display in VMD." },
                    "section": { "type": "string", "description": "Optional heading title or slug to scroll directly to." },
                    "line": { "type": "integer", "description": "Optional 1-based line number to jump to." },
                    "mode": { "type": "string", "enum": ["view", "split", "edit"], "description": "Optional view mode." },
                    "follow_agent": { "type": "boolean", "description": "Enable live Follow Agent auto-scrolling for subsequent disk writes." },
                    "always_on_top": { "type": "boolean", "description": "Pin or unpin the VMD sidecar window always-on-top." },
                    "focus": { "type": "boolean", "description": "Bring VMD to foreground focus (defaults to false so terminal keeps focus)." }
                }
            }
        },
        {
            "name": "vmd_context_pack",
            "description": "Build a token-budgeted workspace documentation map prioritizing AGENTS.md, CLAUDE.md, PLAN.md, SPEC.md, TASKS.md, README.md, and docs/ with outlines and open tasks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace directory or file path (defaults to `.`)." },
                    "budget": { "type": "integer", "description": "Approximate token budget for the returned pack (default: 4000)." }
                }
            }
        },
        {
            "name": "vmd_inspect",
            "description": "Extract structural AST metadata for a Markdown file: frontmatter, word/line/token stats, headings with slugs & lines, Mermaid diagrams, code blocks, tasks, and links.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the Markdown file." }
                }
            }
        },
        {
            "name": "vmd_read_section",
            "description": "Surgically read a single heading section (and its subsections) from a Markdown document by heading title or slug to save context tokens.",
            "inputSchema": {
                "type": "object",
                "required": ["path", "heading"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the Markdown file." },
                    "heading": { "type": "string", "description": "Heading title, slug, or substring." }
                }
            }
        },
        {
            "name": "vmd_write_section",
            "description": "AST-safe surgical mutation of a Markdown section by heading title or slug (replace, append, prepend, insert_after, or delete) without rewriting the rest of the document.",
            "inputSchema": {
                "type": "object",
                "required": ["path", "heading", "operation"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the Markdown file." },
                    "heading": { "type": "string", "description": "Target heading title or slug." },
                    "operation": { "type": "string", "enum": ["replace", "append", "prepend", "insert_after", "delete"] },
                    "content": { "type": "string", "description": "Markdown content for replace/append/prepend/insert_after." }
                }
            }
        },
        {
            "name": "vmd_manage_tasks",
            "description": "List, check, uncheck, toggle, or add GFM `- [ ]` checklist tasks in a Markdown file or across an entire workspace directory.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Markdown file or workspace directory." },
                    "action": { "type": "string", "enum": ["list", "check", "uncheck", "toggle", "add"], "default": "list" },
                    "index": { "type": "integer", "description": "0-based task index in the file (for check/uncheck/toggle)." },
                    "text": { "type": "string", "description": "New task description (for add)." },
                    "under_heading": { "type": "string", "description": "Optional section heading to append the new task under." },
                    "todo_only": { "type": "boolean", "description": "Return only incomplete tasks when listing." }
                }
            }
        },
        {
            "name": "vmd_frontmatter",
            "description": "Read, set, or delete YAML frontmatter key-value metadata at the top of a Markdown file.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the Markdown file." },
                    "set": { "type": "object", "description": "Key-value pairs to insert or update in frontmatter." },
                    "delete": { "type": "array", "items": { "type": "string" }, "description": "Frontmatter keys to delete." }
                }
            }
        },
        {
            "name": "vmd_search",
            "description": "Heading-scoped full-text search across Markdown files, returning matches with full `H1 › H2 › H3` section breadcrumbs and line numbers.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "path": { "type": "string", "description": "Workspace directory or file to search (defaults to `.`)." },
                    "query": { "type": "string", "description": "Search terms." },
                    "max_results": { "type": "integer", "description": "Max hits to return (default: 30)." }
                }
            }
        },
        {
            "name": "vmd_graph",
            "description": "Analyze the workspace Markdown link & knowledge graph (nodes, token weights, broken doc links, orphaned files) and emit a Mermaid architecture flowchart.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace directory (defaults to `.`)." },
                    "include_mermaid": { "type": "boolean", "description": "Include a ready-to-render Mermaid flowchart (default: true)." }
                }
            }
        },
        {
            "name": "vmd_validate",
            "description": "Lint Markdown files for broken relative links, invalid heading anchors, and compile-verify every Mermaid, Graphviz DOT, and LaTeX Math block in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File or directory to validate (defaults to `.`)." },
                    "strict": { "type": "boolean", "description": "Treat warnings as errors." }
                }
            }
        },
        {
            "name": "vmd_backlinks",
            "description": "Discover all workspace Markdown files that link to a target note via Obsidian [[wikilinks]], ![[embeds]], or standard relative Markdown links.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Target Markdown file path." },
                    "root": { "type": "string", "description": "Optional workspace/vault root directory to scan (defaults to target's parent directory)." }
                }
            }
        },
        {
            "name": "vmd_resolve_review",
            "description": "Mark one or all human review comments in VMD as resolved after addressing the feedback, live-updating the human's VMD sidecar UI.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Review comment ID to mark resolved." },
                    "all": { "type": "boolean", "description": "Resolve all open review comments (optionally filtered by `file`)." },
                    "file": { "type": "string", "description": "Optional file filter when `all` is true." }
                }
            }
        },
        {
            "name": "vmd_rename_note",
            "description": "Rename or move a Markdown note and automatically rewrite all vault-wide Obsidian [[wikilinks]], ![[embeds]], OKF root-relative (`/dir/file.md`), and relative Markdown links pointing to it (skipping code blocks).",
            "inputSchema": {
                "type": "object",
                "required": ["old_path", "new_path"],
                "properties": {
                    "old_path": { "type": "string", "description": "Existing note file path." },
                    "new_path": { "type": "string", "description": "Destination file path." },
                    "vault_root": { "type": "string", "description": "Optional vault/workspace root directory to scan for links (defaults to old_path's parent directory)." },
                    "update_links": { "type": "boolean", "description": "Rewrite incoming wikilinks and Markdown links across the vault (default: true)." }
                }
            }
        },
        {
            "name": "vmd_okf_bundle_overview",
            "description": "Inspect an Open Knowledge Format (OKF v0.1/v0.2) bundle: returns spec profile, concept counts by type, index coverage, broken link count, stale/deprecated counts, last log date, and optional spec lint issues.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the OKF bundle root directory." },
                    "include_issues": { "type": "boolean", "description": "Include detailed OKF validation issues array (default: true)." }
                }
            }
        },
        {
            "name": "vmd_okf_query_concepts",
            "description": "Progressive-disclosure query over an OKF bundle's concepts, filtering by concept type, tag, status, freshness, index coverage, or text query without reading full document bodies.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the OKF bundle root directory." },
                    "type": { "type": "string", "description": "Filter by OKF frontmatter `type` (case-insensitive)." },
                    "tag": { "type": "string", "description": "Filter by frontmatter tag (case-insensitive)." },
                    "status": { "type": "string", "description": "Filter by OKF `status` (`draft`, `stable`, or `deprecated`)." },
                    "query": { "type": "string", "description": "Case-insensitive substring match against concept id, title, description, or tags." },
                    "stale_only": { "type": "boolean", "description": "Return only concepts past their `stale_after` timestamp." },
                    "unindexed_only": { "type": "boolean", "description": "Return only concepts not linked from root/area `index.md`." },
                    "limit": { "type": "integer", "description": "Maximum concepts to return (default: 100, max: 500)." }
                }
            }
        },
        {
            "name": "vmd_export",
            "description": "Export a Markdown file to a self-contained single-file HTML document (bundling theme CSS, Tree-sitter syntax highlighting, OKF Concept Cards, embedded local images, and inline SVG Mermaid/Graphviz/LaTeX diagrams) or a print-ready vector PDF.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path to the source Markdown file." },
                    "format": { "type": "string", "enum": ["html", "pdf"], "description": "Target export format (default: html)." },
                    "out_path": { "type": "string", "description": "Optional destination output file path (defaults to sibling .html or .pdf)." },
                    "theme": { "type": "string", "description": "Optional theme override (dark, light, dark+, tokyo, catppuccin, nord, onedark, gruvbox, dracula, light+, github, latte, solarized)." }
                }
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_and_tools_list_roundtrip() {
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05" }
        });
        let init_resp = handle_rpc_value(&init_req).unwrap();
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "vmd");

        let list_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        });
        let list_resp = handle_rpc_value(&list_req).unwrap();
        let tools = list_resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 17);

        // Guard: vmd_write_section replace without `content` must return isError: true
        let call_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "vmd_write_section",
                "arguments": { "path": "nonexistent.md", "heading": "Beta", "operation": "replace" }
            }
        });
        let call_resp = handle_rpc_value(&call_req).unwrap();
        assert_eq!(call_resp["result"]["isError"], true);
    }
}
