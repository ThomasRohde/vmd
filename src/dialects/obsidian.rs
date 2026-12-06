use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::markdown::{AlertKind, Block, BlockKind, Inline, MarkdownDocument};
use crate::state::normalize_path;

/// Parsed Obsidian / GitHub callout header from line 1 of a blockquote (`> [!tip]- Custom Title`).
#[derive(Debug, Clone)]
pub struct CalloutHeader {
    pub kind: AlertKind,
    pub title: Option<String>,
    /// `None` = non-foldable; `Some(true)` = folded by default (`-`); `Some(false)` = expanded (`+`).
    pub foldable_default_collapsed: Option<bool>,
}

/// Parses `[!TYPE]`, `[!TYPE]-`, `[!TYPE]+`, and optional custom title on the same line.
pub fn parse_callout_header(line: &str, obsidian_callouts: bool) -> Option<CalloutHeader> {
    let trimmed = line.trim();
    if !trimmed.starts_with("[!") {
        return None;
    }
    let close_bracket = trimmed.find(']')?;
    let raw_type = &trimmed[2..close_bracket];
    if raw_type.is_empty() || raw_type.chars().any(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_') {
        return None;
    }

    let kind = AlertKind::from_callout_type(raw_type, obsidian_callouts)?;
    let mut rest = &trimmed[close_bracket + 1..];

    let foldable_default_collapsed = if obsidian_callouts {
        if let Some(after) = rest.strip_prefix('-') {
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                rest = after;
                Some(true)
            } else {
                None
            }
        } else if let Some(after) = rest.strip_prefix('+') {
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                rest = after;
                Some(false)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let rest_trimmed = rest.trim();
    let title = if rest_trimmed.is_empty() {
        None
    } else if obsidian_callouts {
        Some(rest_trimmed.to_string())
    } else {
        // GitHub alerts require the marker alone on line 1.
        return None;
    };

    Some(CalloutHeader {
        kind,
        title,
        foldable_default_collapsed,
    })
}

/// Post-pass over parsed inline sequences to expand Obsidian `[[wikilinks]]`, `![[embeds]]`,
/// and `#tags` inside `Inline::Text` nodes only (never inside code spans, math, or links).
pub fn expand_obsidian_inlines(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            Inline::Text(text) => parse_obsidian_text(&text, &mut out),
            Inline::Strong(children) => out.push(Inline::Strong(expand_obsidian_inlines(children))),
            Inline::Emphasis(children) => {
                out.push(Inline::Emphasis(expand_obsidian_inlines(children)))
            }
            Inline::Strikethrough(children) => {
                out.push(Inline::Strikethrough(expand_obsidian_inlines(children)))
            }
            // Do not rewrite inside existing links, code spans, inline math, images, etc.
            other => out.push(other),
        }
    }
    out
}

fn parse_obsidian_text(text: &str, out: &mut Vec<Inline>) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    while i < len {
        // 1. Check for `![[...]]` embed or `[[...]]` wikilink
        let is_embed = i + 2 < len && bytes[i] == b'!' && bytes[i + 1] == b'[' && bytes[i + 2] == b'[';
        let is_wikilink = !is_embed && i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[';

        if is_embed || is_wikilink {
            let content_start = i + if is_embed { 3 } else { 2 };
            if let Some(rel_close) = text[content_start..].find("]]") {
                let inner = &text[content_start..content_start + rel_close];
                // Reject empty or multiline brackets
                if !inner.trim().is_empty() && !inner.contains('\n') && !inner.contains('[') {
                    if i > plain_start {
                        push_text_merged(out, &text[plain_start..i]);
                    }
                    let (target_part, alias_part) = match inner.split_once('|') {
                        Some((lhs, rhs)) => (lhs.trim(), Some(rhs.trim().to_string())),
                        None => (inner.trim(), None),
                    };
                    let (target, anchor) = match target_part.split_once('#') {
                        Some((t, a)) => (t.trim().to_string(), Some(a.trim().to_string())),
                        None => (target_part.to_string(), None),
                    };
                    if is_embed {
                        out.push(Inline::Embed {
                            target,
                            anchor,
                            alias_or_width: alias_part.filter(|s| !s.is_empty()),
                        });
                    } else {
                        out.push(Inline::Wikilink {
                            target,
                            anchor,
                            alias: alias_part.filter(|s| !s.is_empty()),
                        });
                    }
                    i = content_start + rel_close + 2;
                    plain_start = i;
                    continue;
                }
            }
        }

        // 2. Check for Obsidian `#tag` (must be at start or preceded by whitespace/opening paren)
        if bytes[i] == b'#' {
            let prev_ok = if i == 0 {
                true
            } else {
                let prev = text[..i].chars().next_back().unwrap_or(' ');
                prev.is_whitespace() || matches!(prev, '(' | '[' | ',' | ';')
            };
            if prev_ok && i + 1 < len {
                let after = &text[i + 1..];
                let mut tag_len = 0usize;
                let mut has_alpha = false;
                for ch in after.chars() {
                    if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/') {
                        if ch.is_ascii_alphabetic() {
                            has_alpha = true;
                        }
                        tag_len += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                // Require at least one letter (so `#123` issue refs stay plain text) and don't end with `/`
                let candidate = &after[..tag_len];
                if has_alpha && !candidate.is_empty() && !candidate.ends_with('/') {
                    if i > plain_start {
                        push_text_merged(out, &text[plain_start..i]);
                    }
                    out.push(Inline::Tag(candidate.to_string()));
                    i += 1 + tag_len;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Advance by one UTF-8 character
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }

    if plain_start < len {
        push_text_merged(out, &text[plain_start..]);
    }
}

fn push_text_merged(out: &mut Vec<Inline>, chunk: &str) {
    if chunk.is_empty() {
        return;
    }
    if let Some(Inline::Text(prev)) = out.last_mut() {
        prev.push_str(chunk);
    } else {
        out.push(Inline::Text(chunk.to_string()));
    }
}

/// Extracted Obsidian reference from a parsed `MarkdownDocument`.
#[derive(Debug, Clone, Serialize)]
pub struct ObsidianRef {
    pub target: String,
    pub anchor: Option<String>,
    pub alias: Option<String>,
    pub is_embed: bool,
    pub line: usize,
}

/// Extracts all Obsidian wikilinks, embeds, and tags from a parsed document with exact line numbers.
pub fn collect_obsidian_metadata(
    doc: &MarkdownDocument,
    source: &str,
) -> (Vec<ObsidianRef>, Vec<String>) {
    let mut refs = Vec::new();
    let mut tags = Vec::new();
    let mut seen_tags = HashSet::new();

    for block in &doc.blocks {
        walk_block_obsidian(block, source, &mut refs, &mut tags, &mut seen_tags);
    }

    (refs, tags)
}

fn find_exact_line_in_range(
    source: &str,
    range: &std::ops::Range<usize>,
    cursor: &mut usize,
    needle: &str,
) -> usize {
    let start = range.start.min(source.len());
    let end = range.end.min(source.len());
    let search_from = (*cursor).max(start).min(end);
    if !needle.is_empty() && search_from < end {
        if let Some(rel) = source[search_from..end].find(needle) {
            let abs = search_from + rel;
            *cursor = abs + needle.len();
            return byte_offset_to_line(source, abs);
        }
        // Fallback: search from start of block if earlier cursor advanced past it
        if search_from > start
            && let Some(rel) = source[start..end].find(needle)
        {
            return byte_offset_to_line(source, start + rel);
        }
    }
    byte_offset_to_line(source, start)
}

fn walk_block_obsidian(
    block: &Block,
    source: &str,
    refs: &mut Vec<ObsidianRef>,
    tags: &mut Vec<String>,
    seen_tags: &mut HashSet<String>,
) {
    match &block.kind {
        BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
            let mut cursor = block.source_range.start;
            walk_inlines_obsidian(
                inlines,
                source,
                &block.source_range,
                &mut cursor,
                refs,
                tags,
                seen_tags,
            );
        }
        BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
            for child in children {
                walk_block_obsidian(child, source, refs, tags, seen_tags);
            }
        }
        BlockKind::List { items, .. } => {
            for item in items {
                for child in &item.blocks {
                    walk_block_obsidian(child, source, refs, tags, seen_tags);
                }
            }
        }
        BlockKind::Table(table) => {
            let mut cursor = block.source_range.start;
            for cell in &table.headers {
                walk_inlines_obsidian(
                    cell,
                    source,
                    &block.source_range,
                    &mut cursor,
                    refs,
                    tags,
                    seen_tags,
                );
            }
            for row in &table.rows {
                for cell in row {
                    walk_inlines_obsidian(
                        cell,
                        source,
                        &block.source_range,
                        &mut cursor,
                        refs,
                        tags,
                        seen_tags,
                    );
                }
            }
        }
        _ => {}
    }
}

fn walk_inlines_obsidian(
    inlines: &[Inline],
    source: &str,
    range: &std::ops::Range<usize>,
    cursor: &mut usize,
    refs: &mut Vec<ObsidianRef>,
    tags: &mut Vec<String>,
    seen_tags: &mut HashSet<String>,
) {
    for inline in inlines {
        match inline {
            Inline::Wikilink {
                target,
                anchor,
                alias,
            } => {
                let needle = if target.is_empty() {
                    format!("[[#{}", anchor.as_deref().unwrap_or(""))
                } else {
                    format!("[[{target}")
                };
                let line = find_exact_line_in_range(source, range, cursor, &needle);
                refs.push(ObsidianRef {
                    target: target.clone(),
                    anchor: anchor.clone(),
                    alias: alias.clone(),
                    is_embed: false,
                    line,
                });
            }
            Inline::Embed {
                target,
                anchor,
                alias_or_width,
            } => {
                let needle = format!("![[{target}");
                let line = find_exact_line_in_range(source, range, cursor, &needle);
                refs.push(ObsidianRef {
                    target: target.clone(),
                    anchor: anchor.clone(),
                    alias: alias_or_width.clone(),
                    is_embed: true,
                    line,
                });
            }
            Inline::Tag(tag) => {
                let lower = tag.to_ascii_lowercase();
                if seen_tags.insert(lower) {
                    tags.push(tag.clone());
                }
            }
            Inline::Strong(c)
            | Inline::Emphasis(c)
            | Inline::Strikethrough(c)
            | Inline::Link { children: c, .. } => {
                walk_inlines_obsidian(c, source, range, cursor, refs, tags, seen_tags);
            }
            _ => {}
        }
    }
}

/// Fast vault index for Obsidian wikilink resolution & backlink discovery.
#[derive(Debug, Clone, Default)]
pub struct VaultIndex {
    pub root: PathBuf,
    /// All indexed files (markdown + images/assets), normalized.
    pub files: Vec<PathBuf>,
    /// Case-insensitive file stem -> candidate paths.
    by_stem: HashMap<String, Vec<PathBuf>>,
    /// Case-insensitive file name (with extension) -> candidate paths.
    by_filename: HashMap<String, Vec<PathBuf>>,
}

impl VaultIndex {
    pub fn build(root: &Path) -> Self {
        let root_norm = normalize_path(root);
        let mut files = Vec::new();
        collect_vault_files(&root_norm, 0, &mut files);
        files.sort();

        let mut by_stem: HashMap<String, Vec<PathBuf>> = HashMap::new();
        let mut by_filename: HashMap<String, Vec<PathBuf>> = HashMap::new();

        for path in &files {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                by_stem
                    .entry(stem.to_ascii_lowercase())
                    .or_default()
                    .push(path.clone());
            }
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                by_filename
                    .entry(name.to_ascii_lowercase())
                    .or_default()
                    .push(path.clone());
            }
        }

        Self {
            root: root_norm,
            files,
            by_stem,
            by_filename,
        }
    }

    /// Resolves an Obsidian `[[target]]` or `![[target]]` in standard Obsidian priority order:
    /// 1. Exact relative path from `current_file`'s folder or `vault_root` (with or without `.md`)
    /// 2. Path suffix match (`folder/note` matches `docs/folder/note.md`)
    /// 3. Case-insensitive filename or stem match (closest folder to `current_file` wins)
    pub fn resolve(&self, target: &str, current_file: Option<&Path>) -> Option<PathBuf> {
        let clean = target.trim().replace('\\', "/");
        if clean.is_empty() {
            // Same-file anchor `[[#Heading]]`
            return current_file.map(normalize_path);
        }

        let current_dir = current_file.and_then(|p| p.parent());

        // 1. Exact relative match from current directory or vault root
        let base_dirs: Vec<&Path> = [current_dir, Some(self.root.as_path())]
            .into_iter()
            .flatten()
            .collect();

        for base in &base_dirs {
            let direct = base.join(&clean);
            if direct.is_file() {
                return Some(normalize_path(&direct));
            }
            if direct.extension().is_none() {
                let with_md = direct.with_extension("md");
                if with_md.is_file() {
                    return Some(normalize_path(&with_md));
                }
            }
        }

        let clean_lower = clean.to_ascii_lowercase();
        let clean_md_lower = if clean_lower.ends_with(".md") {
            clean_lower.clone()
        } else {
            format!("{clean_lower}.md")
        };

        // 2. Relative path suffix match (e.g. `notes/design` matches `docs/notes/design.md`)
        if clean.contains('/') {
            let mut suffix_matches: Vec<&PathBuf> = self
                .files
                .iter()
                .filter(|p| {
                    let rel = p
                        .strip_prefix(&self.root)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .replace('\\', "/")
                        .to_ascii_lowercase();
                    rel == clean_lower
                        || rel == clean_md_lower
                        || rel.ends_with(&format!("/{clean_lower}"))
                        || rel.ends_with(&format!("/{clean_md_lower}"))
                })
                .collect();
            if !suffix_matches.is_empty() {
                suffix_matches.sort_by_key(|p| folder_distance(p, current_dir));
                return Some(suffix_matches[0].clone());
            }
        }

        // 3. Exact filename match (for assets like `![[diagram.png]]` or `[[README.md]]`)
        if let Some(candidates) = self.by_filename.get(&clean_lower) {
            return pick_closest(candidates, current_dir);
        }

        // 4. Case-insensitive markdown stem match (`[[Showcase]]` -> `examples/showcase.md`,
        //    and also basename fallback for vault-relative `[[notes/glossary]]` when root is `notes/`).
        let stem_key = clean_lower.trim_end_matches(".md");
        let fallback_basename = stem_key.rsplit('/').next().unwrap_or(stem_key);
        let candidates_opt = self
            .by_stem
            .get(stem_key)
            .or_else(|| self.by_stem.get(fallback_basename));
        if let Some(candidates) = candidates_opt {
            // Prefer Markdown notes over other file extensions when extension is omitted.
            let md_only: Vec<PathBuf> = candidates
                .iter()
                .filter(|p| is_markdown_file(p))
                .cloned()
                .collect();
            if !md_only.is_empty() {
                return pick_closest(&md_only, current_dir);
            }
            return pick_closest(candidates, current_dir);
        }

        None
    }

    /// Computes the default destination path if the user confirms creating an unresolved note.
    pub fn planned_create_path(&self, target: &str, current_file: Option<&Path>) -> PathBuf {
        let clean = target.trim().replace('\\', "/");
        let base = current_file
            .and_then(|p| p.parent())
            .unwrap_or(self.root.as_path());
        let candidate = base.join(&clean);
        if candidate.extension().is_some() {
            normalize_path(&candidate)
        } else {
            normalize_path(&candidate.with_extension("md"))
        }
    }
}

fn pick_closest(candidates: &[PathBuf], current_dir: Option<&Path>) -> Option<PathBuf> {
    candidates
        .iter()
        .min_by_key(|p| (folder_distance(p, current_dir), p.as_os_str().len()))
        .cloned()
}

fn folder_distance(candidate: &Path, current_dir: Option<&Path>) -> usize {
    let Some(cur) = current_dir else {
        return candidate.components().count();
    };
    let Some(cand_dir) = candidate.parent() else {
        return 99;
    };
    let a: Vec<_> = cur.components().collect();
    let b: Vec<_> = cand_dir.components().collect();
    let common = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    (a.len() - common) + (b.len() - common)
}

fn collect_vault_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 7 || out.len() >= 4000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if matches!(
                name.as_str(),
                "target" | "node_modules" | "dist" | "build" | "__pycache__"
            ) {
                continue;
            }
            collect_vault_files(&path, depth + 1, out);
        } else if path.is_file() {
            out.push(normalize_path(&path));
        }
    }
}

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdx"))
}

/// Kind of incoming link recorded in the Backlinks panel / CLI / MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BacklinkKind {
    Wikilink,
    Embed,
    MarkdownLink,
}

/// An incoming reference from another Markdown document in the workspace.
#[derive(Debug, Clone, Serialize)]
pub struct BacklinkEntry {
    pub source_file: String,
    pub source_rel: String,
    pub line: usize,
    pub snippet: String,
    pub kind: BacklinkKind,
}

/// Scans the workspace for all Markdown files linking to `target_file` via either Obsidian
/// `[[wikilinks]]`/`![[embeds]]` or standard Markdown `[label](path.md)` links.
pub fn collect_backlinks(vault_root: &Path, target_file: &Path) -> Vec<BacklinkEntry> {
    let index = VaultIndex::build(vault_root);
    let target_norm = normalize_path(target_file);
    let mut results = Vec::new();

    for file in &index.files {
        if !is_markdown_file(file) || *file == target_norm {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(file) else {
            continue;
        };
        let doc = crate::markdown::parse_markdown(&content);
        let rel = file
            .strip_prefix(&index.root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");

        let lines: Vec<&str> = content.lines().collect();

        // 1. Check Obsidian wikilinks & embeds
        let (obs_refs, _) = collect_obsidian_metadata(&doc, &content);
        for r in obs_refs {
            if r.target.is_empty() {
                continue;
            }
            if let Some(resolved) = index.resolve(&r.target, Some(file))
                && resolved == target_norm
            {
                let snippet = lines
                    .get(r.line.saturating_sub(1))
                    .map(|l| l.trim().chars().take(120).collect::<String>())
                    .unwrap_or_default();
                results.push(BacklinkEntry {
                    source_file: file.to_string_lossy().to_string(),
                    source_rel: rel.clone(),
                    line: r.line,
                    snippet,
                    kind: if r.is_embed {
                        BacklinkKind::Embed
                    } else {
                        BacklinkKind::Wikilink
                    },
                });
            }
        }

        // 2. Check standard Markdown relative links
        let mut md_links = Vec::new();
        for block in &doc.blocks {
            collect_md_links_in_block(block, &content, &mut md_links);
        }
        let parent_dir = file.parent().unwrap_or(&index.root);
        for (url, line) in md_links {
            if url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("mailto:")
                || url.starts_with('#')
            {
                continue;
            }
            let path_part = url.split('#').next().unwrap_or("").trim();
            if path_part.is_empty() {
                continue;
            }
            let candidate = normalize_path(&parent_dir.join(path_part));
            if candidate == target_norm {
                let snippet = lines
                    .get(line.saturating_sub(1))
                    .map(|l| l.trim().chars().take(120).collect::<String>())
                    .unwrap_or_default();
                results.push(BacklinkEntry {
                    source_file: file.to_string_lossy().to_string(),
                    source_rel: rel.clone(),
                    line,
                    snippet,
                    kind: BacklinkKind::MarkdownLink,
                });
            }
        }
    }

    results.sort_by(|a, b| a.source_rel.cmp(&b.source_rel).then(a.line.cmp(&b.line)));
    results
}

fn collect_md_links_in_block(block: &Block, source: &str, out: &mut Vec<(String, usize)>) {
    match &block.kind {
        BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
            let mut cursor = block.source_range.start;
            collect_md_links_in_inlines(inlines, source, &block.source_range, &mut cursor, out);
        }
        BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
            for c in children {
                collect_md_links_in_block(c, source, out);
            }
        }
        BlockKind::List { items, .. } => {
            for item in items {
                for c in &item.blocks {
                    collect_md_links_in_block(c, source, out);
                }
            }
        }
        BlockKind::Table(table) => {
            let mut cursor = block.source_range.start;
            for cell in &table.headers {
                collect_md_links_in_inlines(cell, source, &block.source_range, &mut cursor, out);
            }
            for row in &table.rows {
                for cell in row {
                    collect_md_links_in_inlines(
                        cell,
                        source,
                        &block.source_range,
                        &mut cursor,
                        out,
                    );
                }
            }
        }
        _ => {}
    }
}

fn collect_md_links_in_inlines(
    inlines: &[Inline],
    source: &str,
    range: &std::ops::Range<usize>,
    cursor: &mut usize,
    out: &mut Vec<(String, usize)>,
) {
    for inline in inlines {
        match inline {
            Inline::Link { url, children, .. } => {
                let line = find_exact_line_in_range(source, range, cursor, url);
                out.push((url.clone(), line));
                collect_md_links_in_inlines(children, source, range, cursor, out);
            }
            Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strikethrough(c) => {
                collect_md_links_in_inlines(c, source, range, cursor, out);
            }
            _ => {}
        }
    }
}

fn byte_offset_to_line(src: &str, offset: usize) -> usize {
    let clamped = offset.min(src.len());
    src[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Flattened hierarchical tag node for the Vault Tag Explorer (`#project/vmd` -> `project` -> `vmd`).
#[derive(Debug, Clone, Serialize)]
pub struct VaultTagRow {
    pub full_tag: String,
    pub segment: String,
    pub depth: usize,
    /// Total distinct files matching this tag or any nested sub-tag beneath it.
    pub file_count: usize,
    /// Distinct files containing this tag (or sub-tag), sorted by relative path.
    pub files: Vec<(String, PathBuf)>,
}

/// Scans all Markdown files under `root` and builds a sorted hierarchical tag tree combining
/// inline `#tags` and YAML frontmatter `tags:` values.
pub fn collect_vault_tags(root: &Path) -> Vec<VaultTagRow> {
    let root_norm = normalize_path(root);
    let md_files = crate::workspace::collect_workspace_markdown_files(&root_norm);
    // Map canonical lowercase tag path -> (display casing, set of matching files)
    let mut tag_files: HashMap<String, (String, Vec<PathBuf>)> = HashMap::new();

    for file in md_files {
        let Ok(content) = std::fs::read_to_string(&file) else {
            continue;
        };
        let doc = crate::markdown::parse_markdown(&content);
        let (_refs, inline_tags) = collect_obsidian_metadata(&doc, &content);
        let mut file_tags: HashSet<String> = HashSet::new();
        let mut display_for_lower: HashMap<String, String> = HashMap::new();

        for t in &inline_tags {
            let cleaned = t.trim().trim_start_matches('#');
            if !cleaned.is_empty() {
                let low = cleaned.to_ascii_lowercase();
                display_for_lower
                    .entry(low.clone())
                    .or_insert_with(|| cleaned.to_string());
                file_tags.insert(low);
            }
        }

        if let Some(fm) = &doc.frontmatter {
            for (k, v) in &fm.entries {
                if k.eq_ignore_ascii_case("tags") || k.eq_ignore_ascii_case("tag") {
                    for raw_tag in parse_frontmatter_tag_values(v) {
                        let low = raw_tag.to_ascii_lowercase();
                        display_for_lower.entry(low.clone()).or_insert(raw_tag);
                        file_tags.insert(low);
                    }
                }
            }
        }

        let norm_file = normalize_path(&file);
        // Propagate each tag to all ancestor segments (`project/vmd/ui` -> `project`, `project/vmd`, `project/vmd/ui`).
        let mut expanded_for_file: HashSet<String> = HashSet::new();
        for low_tag in file_tags {
            let display = display_for_lower
                .get(&low_tag)
                .cloned()
                .unwrap_or_else(|| low_tag.clone());
            let disp_parts: Vec<&str> = display.split('/').filter(|s| !s.is_empty()).collect();
            let low_parts: Vec<&str> = low_tag.split('/').filter(|s| !s.is_empty()).collect();
            let mut acc_low = String::new();
            let mut acc_disp = String::new();
            for (i, lp) in low_parts.iter().enumerate() {
                if !acc_low.is_empty() {
                    acc_low.push('/');
                    acc_disp.push('/');
                }
                acc_low.push_str(lp);
                acc_disp.push_str(disp_parts.get(i).copied().unwrap_or(lp));
                if expanded_for_file.insert(acc_low.clone()) {
                    let entry = tag_files
                        .entry(acc_low.clone())
                        .or_insert_with(|| (acc_disp.clone(), Vec::new()));
                    entry.1.push(norm_file.clone());
                }
            }
        }
    }

    let mut keys: Vec<String> = tag_files.keys().cloned().collect();
    keys.sort();

    keys.into_iter()
        .filter_map(|k| {
            let (display, mut files) = tag_files.remove(&k)?;
            files.sort();
            files.dedup();
            let depth = display.matches('/').count();
            let segment = display
                .rsplit('/')
                .next()
                .unwrap_or(&display)
                .to_string();
            let file_pairs: Vec<(String, PathBuf)> = files
                .into_iter()
                .map(|p| {
                    let rel = p
                        .strip_prefix(&root_norm)
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| {
                            p.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| p.to_string_lossy().to_string())
                        });
                    (rel, p)
                })
                .collect();
            let file_count = file_pairs.len();
            Some(VaultTagRow {
                full_tag: display,
                segment,
                depth,
                file_count,
                files: file_pairs,
            })
        })
        .collect()
}

/// An unlinked plain-text mention of a note's title or alias in another vault Markdown file.
#[derive(Debug, Clone, Serialize)]
pub struct UnlinkedMention {
    pub source_file: String,
    pub source_rel: String,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub matched_text: String,
    pub target_stem: String,
    pub snippet: String,
}

/// Scans the vault for whole-word case-insensitive mentions of `target_file`'s title or
/// frontmatter `aliases:` that are NOT already inside wikilinks, Markdown links, or code.
pub fn collect_unlinked_mentions(root: &Path, target_file: &Path) -> Vec<UnlinkedMention> {
    let root_norm = normalize_path(root);
    let target_norm = normalize_path(target_file);
    let Some(target_stem) = target_norm
        .file_stem()
        .and_then(|s| s.to_str())
        .map(ToString::to_string)
    else {
        return Vec::new();
    };

    let mut terms: Vec<String> = Vec::new();
    if target_stem.chars().count() >= 3
        && !target_stem.eq_ignore_ascii_case("readme")
        && !target_stem.eq_ignore_ascii_case("index")
        && !target_stem.to_ascii_lowercase().starts_with("untitled")
    {
        terms.push(target_stem.clone());
    }

    // Also include any YAML frontmatter `aliases:` / `alias:` values from the target note.
    if let Ok(target_src) = std::fs::read_to_string(&target_norm) {
        let doc = crate::markdown::parse_markdown(&target_src);
        if let Some(fm) = &doc.frontmatter {
            for (k, v) in &fm.entries {
                if k.eq_ignore_ascii_case("aliases") || k.eq_ignore_ascii_case("alias") {
                    for alias in parse_frontmatter_list_values(v) {
                        if alias.chars().count() >= 3
                            && !terms.iter().any(|t| t.eq_ignore_ascii_case(&alias))
                        {
                            terms.push(alias);
                        }
                    }
                }
            }
        }
    }

    if terms.is_empty() {
        return Vec::new();
    }
    // Prefer longer terms first so multi-word aliases match before shorter substrings.
    terms.sort_by(|a, b| b.len().cmp(&a.len()));
    let lower_terms: Vec<String> = terms.iter().map(|t| t.to_ascii_lowercase()).collect();

    let md_files = crate::workspace::collect_workspace_markdown_files(&root_norm);
    let mut results = Vec::new();

    for file in md_files {
        let file_norm = normalize_path(&file);
        if crate::state::paths_equal(&file_norm, &target_norm) {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&file_norm) else {
            continue;
        };
        let source_rel = file_norm
            .strip_prefix(&root_norm)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| {
                file_norm
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| file_norm.to_string_lossy().to_string())
            });

        let body_start = skip_yaml_frontmatter_bytes(&content);
        let mut in_fence = false;
        let mut fence_ch = b'`';
        let mut fence_len = 0usize;
        let mut line_offset = body_start;
        let mut line_num = content[..body_start].bytes().filter(|&b| b == b'\n').count() + 1;

        for line in content[body_start..].split_inclusive('\n') {
            let trimmed = line.trim_start();
            let b = trimmed.as_bytes();
            if b.len() >= 3 && (b[0] == b'`' || b[0] == b'~') {
                let cnt = b.iter().take_while(|&&c| c == b[0]).count();
                if cnt >= 3 {
                    if !in_fence {
                        in_fence = true;
                        fence_ch = b[0];
                        fence_len = cnt;
                    } else if b[0] == fence_ch && cnt >= fence_len && trimmed[cnt..].trim().is_empty()
                    {
                        in_fence = false;
                    }
                    line_offset += line.len();
                    line_num += 1;
                    continue;
                }
            }
            if in_fence {
                line_offset += line.len();
                line_num += 1;
                continue;
            }

            // Find plain-text spans on this line (outside inline code, [[wikilinks]], and [md](links))
            for span in plain_text_spans_on_line(line) {
                let slice = &line[span.clone()];
                let slice_lower = slice.to_ascii_lowercase();
                if slice_lower.len() != slice.len() {
                    continue;
                }
                for term_low in &lower_terms {
                    let mut search_from = 0usize;
                    while let Some(pos) = slice_lower[search_from..].find(term_low.as_str()) {
                        let abs_in_slice = search_from + pos;
                        let end_in_slice = abs_in_slice + term_low.len();
                        let prev_ok = abs_in_slice == 0
                            || !slice[..abs_in_slice]
                                .chars()
                                .next_back()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_');
                        let next_ok = end_in_slice == slice.len()
                            || !slice[end_in_slice..]
                                .chars()
                                .next()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_');
                        if prev_ok && next_ok {
                            let byte_start = line_offset + span.start + abs_in_slice;
                            let byte_end = line_offset + span.start + end_in_slice;
                            let matched_text = content[byte_start..byte_end].to_string();
                            let snippet = line.trim().chars().take(120).collect::<String>();
                            results.push(UnlinkedMention {
                                source_file: file_norm.to_string_lossy().to_string(),
                                source_rel: source_rel.clone(),
                                line: line_num,
                                byte_start,
                                byte_end,
                                matched_text,
                                target_stem: target_stem.clone(),
                                snippet,
                            });
                            if results.len() >= 50 {
                                return results;
                            }
                            break; // At most one mention per span/term to keep list crisp
                        }
                        search_from = end_in_slice;
                    }
                }
            }

            line_offset += line.len();
            line_num += 1;
        }
    }

    results
}

/// Converts a single `UnlinkedMention` into an Obsidian `[[wikilink]]` on disk.
pub fn link_unlinked_mention(mention: &UnlinkedMention) -> Result<String, String> {
    let path = Path::new(&mention.source_file);
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    if mention.byte_end > content.len()
        || mention.byte_start > mention.byte_end
        || &content[mention.byte_start..mention.byte_end] != mention.matched_text
    {
        return Err("Mention text changed on disk — click Refresh and try again".to_string());
    }
    let replacement = if mention.matched_text.eq_ignore_ascii_case(&mention.target_stem) {
        format!("[[{}]]", mention.target_stem)
    } else {
        format!("[[{}|{}]]", mention.target_stem, mention.matched_text)
    };
    let mut updated = String::with_capacity(content.len() + replacement.len());
    updated.push_str(&content[..mention.byte_start]);
    updated.push_str(&replacement);
    updated.push_str(&content[mention.byte_end..]);
    std::fs::write(path, &updated)
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(replacement)
}

fn parse_frontmatter_list_values(raw: &str) -> Vec<String> {
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    trimmed
        .split(|c| c == ',' || c == '\n')
        .map(|s| {
            s.trim()
                .trim_start_matches('-')
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

fn skip_yaml_frontmatter_bytes(src: &str) -> usize {
    if !src.starts_with("---\n") && !src.starts_with("---\r\n") {
        return 0;
    }
    let mut offset = 0usize;
    for (idx, line) in src.split_inclusive('\n').enumerate() {
        offset += line.len();
        if idx > 0 && line.trim() == "---" {
            return offset;
        }
    }
    0
}

fn plain_text_spans_on_line(line: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut spans = Vec::new();
    let mut i = 0usize;
    let mut span_start = 0usize;

    while i < len {
        // Inline code span
        if bytes[i] == b'`' {
            if i > span_start {
                spans.push(span_start..i);
            }
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            i += ticks;
            while i < len {
                if bytes[i] == b'`' {
                    let close = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                    i += close;
                    if close == ticks {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            span_start = i;
            continue;
        }
        // Obsidian `[[...]]` or `![[...]]`
        let is_embed =
            i + 2 < len && bytes[i] == b'!' && bytes[i + 1] == b'[' && bytes[i + 2] == b'[';
        let is_wiki = !is_embed && i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[';
        if is_embed || is_wiki {
            let after = i + if is_embed { 3 } else { 2 };
            if let Some(rel_close) = line[after..].find("]]") {
                if i > span_start {
                    spans.push(span_start..i);
                }
                i = after + rel_close + 2;
                span_start = i;
                continue;
            }
        }
        // Standard Markdown link `[text](url)`
        if bytes[i] == b'[' {
            if let Some(rel_mid) = line[i + 1..].find("](") {
                let after_mid = i + 1 + rel_mid + 2;
                if let Some(rel_end) = line[after_mid..].find(')') {
                    if i > span_start {
                        spans.push(span_start..i);
                    }
                    i = after_mid + rel_end + 1;
                    span_start = i;
                    continue;
                }
            }
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }

    if span_start < len {
        spans.push(span_start..len);
    }
    spans
}

fn parse_frontmatter_tag_values(raw: &str) -> Vec<String> {
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    trimmed
        .split(|c| c == ',' || c == '\n')
        .flat_map(|chunk| {
            let c = chunk.trim().trim_start_matches('-').trim();
            if c.contains(' ') && !c.starts_with('"') && !c.starts_with('\'') {
                c.split_whitespace()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
            } else {
                vec![c.to_string()]
            }
        })
        .map(|s| {
            s.trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .trim_start_matches('#')
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty() && s.chars().any(char::is_alphabetic))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wikilinks_embeds_and_tags() {
        let inlines = expand_obsidian_inlines(vec![Inline::Text(
            "See [[Design Doc#Math|the math spec]], ![[diagram.png|480]], and #rust/gpui (not #123)."
                .to_string(),
        )]);

        assert!(inlines.iter().any(|i| matches!(
            i,
            Inline::Wikilink { target, anchor: Some(a), alias: Some(al) }
                if target == "Design Doc" && a == "Math" && al == "the math spec"
        )));
        assert!(inlines.iter().any(|i| matches!(
            i,
            Inline::Embed { target, alias_or_width: Some(w), .. }
                if target == "diagram.png" && w == "480"
        )));
        assert!(inlines.iter().any(|i| matches!(i, Inline::Tag(t) if t == "rust/gpui")));
        assert!(!inlines.iter().any(|i| matches!(i, Inline::Tag(t) if t == "123")));
    }

    #[test]
    fn parses_foldable_obsidian_callout_headers() {
        let folded = parse_callout_header("[!tip]- Hidden Pro Tip", true).unwrap();
        assert_eq!(folded.kind, AlertKind::Tip);
        assert_eq!(folded.foldable_default_collapsed, Some(true));
        assert_eq!(folded.title.as_deref(), Some("Hidden Pro Tip"));

        let expanded = parse_callout_header("[!bug]+ Known Edge Case", true).unwrap();
        assert_eq!(expanded.kind, AlertKind::Bug);
        assert_eq!(expanded.foldable_default_collapsed, Some(false));
        assert_eq!(expanded.title.as_deref(), Some("Known Edge Case"));
    }

    #[test]
    fn resolves_wikilinks_and_discovers_backlinks() {
        let dir = std::env::temp_dir().join("vmd_obsidian_backlinks_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("notes")).unwrap();

        let target = dir.join("notes").join("Architecture.md");
        let caller = dir.join("README.md");
        std::fs::write(&target, "# Architecture\nDetails here.\n").unwrap();
        std::fs::write(
            &caller,
            "# Home\nSee [[Architecture#Overview|Arch]] for details.\n",
        )
        .unwrap();

        let idx = VaultIndex::build(&dir);
        let resolved = idx.resolve("Architecture", Some(&caller)).unwrap();
        assert_eq!(resolved, normalize_path(&target));

        let backlinks = collect_backlinks(&dir, &target);
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].source_rel, "README.md");
        assert_eq!(backlinks[0].kind, BacklinkKind::Wikilink);

        // Multi-line list exact line & snippet verification + nested folder stem resolution
        let plan = dir.join("notes").join("Plan.md");
        std::fs::write(
            &plan,
            "# Plan\n\n- [ ] First task\n- [ ] Verify link to ![[notes/Architecture]]\n",
        )
        .unwrap();
        let nested_backlinks = collect_backlinks(&dir.join("notes"), &target);
        assert_eq!(nested_backlinks.len(), 1);
        assert_eq!(nested_backlinks[0].line, 4);
        assert!(nested_backlinks[0].snippet.contains("![[notes/Architecture]]"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collects_hierarchical_vault_tags_from_body_and_frontmatter() {
        let dir = std::env::temp_dir().join("vmd_obsidian_tags_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(
            dir.join("a.md"),
            "---\ntags: [project/vmd, rust]\n---\n\n# Note A\n\nBody tag #project/vmd/ui.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("b.md"),
            "# Note B\n\nWorking on #project/cli and #rust.\n",
        )
        .unwrap();

        let rows = collect_vault_tags(&dir);
        let find = |t: &str| rows.iter().find(|r| r.full_tag.eq_ignore_ascii_case(t));

        let proj = find("project").expect("parent project tag");
        assert_eq!(proj.depth, 0);
        assert_eq!(proj.file_count, 2);

        let vmd = find("project/vmd").expect("project/vmd tag");
        assert_eq!(vmd.depth, 1);
        assert_eq!(vmd.segment, "vmd");
        assert_eq!(vmd.file_count, 1);

        let ui = find("project/vmd/ui").expect("project/vmd/ui tag");
        assert_eq!(ui.depth, 2);
        assert_eq!(ui.file_count, 1);

        let rust = find("rust").expect("rust tag");
        assert_eq!(rust.file_count, 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discovers_and_links_unlinked_mentions_skipping_links_and_code() {
        let dir = std::env::temp_dir().join("vmd_obsidian_unlinked_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let target = dir.join("Architecture.md");
        std::fs::write(
            &target,
            "---\naliases: [Core Engine]\n---\n\n# Architecture\n",
        )
        .unwrap();

        let note = dir.join("Journal.md");
        std::fs::write(
            &note,
            concat!(
                "# Journal\n\n",
                "Already linked [[Architecture]] and `Architecture` in code.\n",
                "We refactored the Architecture module and Core Engine today.\n",
            ),
        )
        .unwrap();

        let mentions = collect_unlinked_mentions(&dir, &target);
        assert_eq!(mentions.len(), 2);
        assert_eq!(mentions[0].line, 4);

        let arch_mention = mentions
            .iter()
            .find(|m| m.matched_text == "Architecture")
            .expect("Architecture mention");
        let rep = link_unlinked_mention(arch_mention).unwrap();
        assert_eq!(rep, "[[Architecture]]");

        let updated = std::fs::read_to_string(&note).unwrap();
        assert!(updated.contains("We refactored the [[Architecture]] module"));
        assert!(updated.contains("`Architecture` in code"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
