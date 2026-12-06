//! Vault file-system operations & link-safe refactoring shared by GUI, CLI, and MCP.
//!
//! - Create note / folder with safe filename validation
//! - Duplicate note
//! - Move to Windows Recycle Bin (`SHFileOperationW` + `FOF_ALLOWUNDO`, zero extra crates)
//! - Rename / move notes with automatic vault-wide `[[wikilink]]`, `![[embed]]`, and
//!   relative Markdown `[text](path.md)` link rewriting (skipping fenced & inline code)

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::state::explorer::is_markdown_path;
use crate::state::{normalize_path, paths_equal};
use crate::workspace::collect_workspace_markdown_files;

#[derive(Debug, Clone, Serialize)]
pub struct RenameReport {
    pub old_path: PathBuf,
    pub new_path: PathBuf,
    pub updated_files: Vec<PathBuf>,
    pub links_updated: usize,
}

/// Validates a relative note/folder name entered by the user (blocks `..`, empty, and illegal Win32 chars).
fn validate_relative_name(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim().trim_matches(|c| c == '/' || c == '\\');
    if trimmed.is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    let rel = PathBuf::from(trimmed);
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                let s_trim = s.trim();
                if s_trim.is_empty() || s_trim == "." || s_trim == ".." {
                    return Err("Invalid path segment".to_string());
                }
                if s_trim
                    .chars()
                    .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control())
                {
                    return Err(format!("Invalid character in name `{s_trim}`"));
                }
                clean.push(s_trim);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Path must be relative inside the target folder".to_string());
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    Ok(clean)
}

/// Creates a new Markdown note inside `parent_dir` (auto-appending `.md` when no extension is given).
pub fn create_note(parent_dir: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let mut rel = validate_relative_name(raw_name)?;
    if rel.extension().is_none() {
        rel.set_extension("md");
    }
    let target = parent_dir.join(&rel);
    if target.exists() {
        return Err(format!("Already exists: {}", target.display()));
    }
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("Failed to create parent folder: {e}"))?;
    }
    let heading = target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Untitled".to_string());
    let starter = format!("# {heading}\n\n");
    std::fs::write(&target, starter).map_err(|e| format!("Failed to create note: {e}"))?;
    Ok(normalize_path(&target))
}

/// Creates a new folder inside `parent_dir`.
pub fn create_folder(parent_dir: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let rel = validate_relative_name(raw_name)?;
    let target = parent_dir.join(&rel);
    if target.exists() {
        return Err(format!("Folder already exists: {}", target.display()));
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("Failed to create folder: {e}"))?;
    Ok(normalize_path(&target))
}

/// Duplicates a file in the same directory as `<stem> (copy).ext` (or `(copy 2)`, etc.).
pub fn duplicate_file(src: &Path) -> Result<PathBuf, String> {
    if !src.is_file() {
        return Err(format!("Source file not found: {}", src.display()));
    }
    let parent = src
        .parent()
        .ok_or_else(|| "Cannot determine parent folder".to_string())?;
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "note".to_string());
    let ext = src
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for n in 1..=999usize {
        let candidate_name = if n == 1 {
            format!("{stem} (copy){ext}")
        } else {
            format!("{stem} (copy {n}){ext}")
        };
        let dest = parent.join(candidate_name);
        if !dest.exists() {
            std::fs::copy(src, &dest).map_err(|e| format!("Failed to duplicate file: {e}"))?;
            return Ok(normalize_path(&dest));
        }
    }
    Err("Could not find an available filename for duplicate".to_string())
}

/// Moves a file or folder safely to the Windows Recycle Bin (`FOF_ALLOWUNDO`).
#[cfg(windows)]
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::ffi::c_void;
    use std::ptr::null;

    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
    }

    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    let norm = normalize_path(path);
    // Double-NUL terminated UTF-16 string required by SHFileOperationW.
    let mut from_w: Vec<u16> = norm.to_string_lossy().encode_utf16().collect();
    from_w.push(0);
    from_w.push(0);

    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: from_w.as_ptr(),
        p_to: null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: null(),
    };

    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 || op.f_any_operations_aborted != 0 {
        return Err(format!(
            "Failed to move {} to Recycle Bin (error code {rc})",
            norm.display()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| format!("Failed to delete folder: {e}"))
    } else {
        std::fs::remove_file(path).map_err(|e| format!("Failed to delete file: {e}"))
    }
}

/// Computes the destination path for an inline rename inside the same parent directory.
pub fn resolve_sibling_rename(old_path: &Path, new_name_raw: &str) -> Result<PathBuf, String> {
    let parent = old_path
        .parent()
        .ok_or_else(|| "Cannot determine parent directory".to_string())?;
    let mut rel = validate_relative_name(new_name_raw)?;
    if old_path.is_file() && is_markdown_path(old_path) && rel.extension().is_none() {
        rel.set_extension("md");
    }
    Ok(parent.join(rel))
}

/// Renames or moves a file/folder and optionally rewrites all vault-wide Obsidian `[[wikilinks]]`,
/// `![[embeds]]`, and relative Markdown links pointing at the renamed Markdown note.
pub fn rename_with_link_update(
    vault_root: Option<&Path>,
    old_path: &Path,
    new_path: &Path,
    update_links: bool,
) -> Result<RenameReport, String> {
    if !old_path.exists() {
        return Err(format!("Source path does not exist: {}", old_path.display()));
    }
    let old_norm = normalize_path(old_path);
    let was_file = old_norm.is_file();
    let was_md = was_file && is_markdown_path(&old_norm);

    // Prevent overwriting an unrelated existing file/folder (while permitting case-only rename on Windows).
    let case_only_same = paths_equal(&old_norm, new_path);
    if !case_only_same && new_path.exists() {
        return Err(format!("Destination already exists: {}", new_path.display()));
    }
    if let Some(parent) = new_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create destination folder: {e}"))?;
    }

    std::fs::rename(&old_norm, new_path).map_err(|e| format!("Rename failed: {e}"))?;
    let new_norm = normalize_path(new_path);

    let mut updated_files = Vec::new();
    let mut links_updated = 0usize;

    if update_links && was_md {
        let root_buf = vault_root
            .map(normalize_path)
            .or_else(|| old_norm.parent().map(normalize_path));
        if let Some(root) = root_buf {
            let md_files = collect_workspace_markdown_files(&root);
            for file in md_files {
                let Ok(content) = std::fs::read_to_string(&file) else {
                    continue;
                };
                let (rewritten, count) =
                    rewrite_links_for_rename(&content, &file, &root, &old_norm, &new_norm);
                if count > 0 && rewritten != content && std::fs::write(&file, &rewritten).is_ok() {
                    updated_files.push(normalize_path(&file));
                    links_updated += count;
                }
            }
        }
    }

    Ok(RenameReport {
        old_path: old_norm,
        new_path: new_norm,
        updated_files,
        links_updated,
    })
}

/// Rewrites all Obsidian `[[wikilinks]]`/`![[embeds]]` and standard Markdown links `[text](url)`
/// inside `content` that reference `old_target`, updating them to `new_target`.
/// Skips fenced code blocks (` ``` ` / `~~~`) and inline backtick spans.
pub fn rewrite_links_for_rename(
    content: &str,
    referring_file: &Path,
    vault_root: &Path,
    old_target: &Path,
    new_target: &Path,
) -> (String, usize) {
    let old_stem = old_target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let new_stem = new_target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let old_file_name = old_target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let new_file_name = new_target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let old_rel_no_ext = rel_slash_no_ext(old_target, vault_root);
    let new_rel_no_ext = rel_slash_no_ext(new_target, vault_root);
    let old_rel_with_ext = rel_slash(old_target, vault_root);
    let new_rel_with_ext = rel_slash(new_target, vault_root);

    let mut out = String::with_capacity(content.len());
    let mut total_updates = 0usize;
    let mut in_fence = false;
    let mut fence_char = b'`';
    let mut fence_len = 0usize;

    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    for line in lines {
        let trimmed = line.trim_start();
        if let Some((fc, fl)) = detect_fence(trimmed) {
            if !in_fence {
                in_fence = true;
                fence_char = fc;
                fence_len = fl;
            } else if fc == fence_char && fl >= fence_len && trimmed[fl..].trim().is_empty() {
                in_fence = false;
            }
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }

        let (rewritten_line, count) = rewrite_line_outside_code(
            line,
            vault_root,
            referring_file,
            old_target,
            new_target,
            &old_stem,
            &new_stem,
            &old_file_name,
            &new_file_name,
            old_rel_no_ext.as_deref(),
            new_rel_no_ext.as_deref(),
            old_rel_with_ext.as_deref(),
            new_rel_with_ext.as_deref(),
        );
        out.push_str(&rewritten_line);
        total_updates += count;
    }

    (out, total_updates)
}

fn detect_fence(trimmed: &str) -> Option<(u8, usize)> {
    let b = trimmed.as_bytes();
    if b.len() < 3 {
        return None;
    }
    let ch = b[0];
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let count = b.iter().take_while(|&&c| c == ch).count();
    if count >= 3 {
        Some((ch, count))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn rewrite_line_outside_code(
    line: &str,
    vault_root: &Path,
    referring_file: &Path,
    old_target: &Path,
    new_target: &Path,
    old_stem: &str,
    new_stem: &str,
    old_file_name: &str,
    new_file_name: &str,
    old_rel_no_ext: Option<&str>,
    new_rel_no_ext: Option<&str>,
    old_rel_with_ext: Option<&str>,
    new_rel_with_ext: Option<&str>,
) -> (String, usize) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut updates = 0usize;
    let mut i = 0usize;

    while i < len {
        // 1. Inline code span (`...` or ``...``) — copy verbatim without rewriting
        if bytes[i] == b'`' {
            let tick_count = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let start = i;
            i += tick_count;
            let mut closed = false;
            while i < len {
                if bytes[i] == b'`' {
                    let close_count = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                    i += close_count;
                    if close_count == tick_count {
                        closed = true;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            if !closed {
                out.push_str(&line[start..start + tick_count]);
                i = start + tick_count;
            } else {
                out.push_str(&line[start..i]);
            }
            continue;
        }

        // 2. Obsidian `[[...]]` or `![[...]]`
        let is_embed =
            i + 2 < len && bytes[i] == b'!' && bytes[i + 1] == b'[' && bytes[i + 2] == b'[';
        let is_wiki = !is_embed && i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[';
        if is_embed || is_wiki {
            let prefix_len = if is_embed { 3 } else { 2 };
            let inner_start = i + prefix_len;
            if let Some(rel_close) = line[inner_start..].find("]]") {
                let inner = &line[inner_start..inner_start + rel_close];
                if !inner.contains('[') && !inner.contains('\n') {
                    if let Some(new_inner) = rewrite_wikilink_inner(
                        inner,
                        old_stem,
                        new_stem,
                        old_file_name,
                        new_file_name,
                        old_rel_no_ext,
                        new_rel_no_ext,
                        old_rel_with_ext,
                        new_rel_with_ext,
                    ) {
                        if is_embed {
                            out.push('!');
                        }
                        out.push_str("[[");
                        out.push_str(&new_inner);
                        out.push_str("]]");
                        updates += 1;
                        i = inner_start + rel_close + 2;
                        continue;
                    }
                }
            }
        }

        // 3. Standard Markdown link `[text](dest)` or image `![alt](dest)`
        if bytes[i] == b']' && i + 1 < len && bytes[i + 1] == b'(' {
            let dest_start = i + 2;
            if let Some(rel_close) = line[dest_start..].find(')') {
                let raw_dest = &line[dest_start..dest_start + rel_close];
                if !raw_dest.contains('\n') {
                    if let Some(new_dest) = rewrite_md_link_dest(
                        raw_dest,
                        vault_root,
                        referring_file,
                        old_target,
                        new_target,
                    ) {
                        out.push_str("](");
                        out.push_str(&new_dest);
                        out.push(')');
                        updates += 1;
                        i = dest_start + rel_close + 1;
                        continue;
                    }
                }
            }
        }

        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, updates)
}

#[allow(clippy::too_many_arguments)]
fn rewrite_wikilink_inner(
    inner: &str,
    old_stem: &str,
    new_stem: &str,
    old_file_name: &str,
    new_file_name: &str,
    old_rel_no_ext: Option<&str>,
    new_rel_no_ext: Option<&str>,
    old_rel_with_ext: Option<&str>,
    new_rel_with_ext: Option<&str>,
) -> Option<String> {
    let (target_and_anchor, alias_suffix) = match inner.split_once('|') {
        Some((lhs, rhs)) => (lhs, Some(rhs)),
        None => (inner, None),
    };
    let (raw_target, anchor_suffix) = match target_and_anchor.split_once('#') {
        Some((lhs, rhs)) => (lhs, Some(rhs)),
        None => (target_and_anchor, None),
    };
    let trimmed = raw_target.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized_target = trimmed.replace('\\', "/");
    let normalized_target = normalized_target
        .strip_prefix("./")
        .unwrap_or(&normalized_target);

    let replacement = if normalized_target.eq_ignore_ascii_case(old_stem) {
        new_stem.to_string()
    } else if normalized_target.eq_ignore_ascii_case(old_file_name) {
        new_file_name.to_string()
    } else if let (Some(old_r), Some(new_r)) = (old_rel_no_ext, new_rel_no_ext)
        && normalized_target.eq_ignore_ascii_case(old_r)
    {
        new_r.to_string()
    } else if let (Some(old_r), Some(new_r)) = (old_rel_with_ext, new_rel_with_ext)
        && normalized_target.eq_ignore_ascii_case(old_r)
    {
        new_r.to_string()
    } else {
        return None;
    };

    let mut rebuilt = replacement;
    if let Some(anchor) = anchor_suffix {
        rebuilt.push('#');
        rebuilt.push_str(anchor);
    }
    if let Some(alias) = alias_suffix {
        rebuilt.push('|');
        rebuilt.push_str(alias);
    }
    if rebuilt == inner {
        return None;
    }
    Some(rebuilt)
}

fn rewrite_md_link_dest(
    raw_dest: &str,
    vault_root: &Path,
    referring_file: &Path,
    old_target: &Path,
    new_target: &Path,
) -> Option<String> {
    let trimmed = raw_dest.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:")
    {
        return None;
    }

    // Separate optional title (`path.md "Title"`) and `#anchor`
    let (url_part, title_suffix) = match trimmed.split_once(char::is_whitespace) {
        Some((u, _)) => (u, Some(&trimmed[u.len()..])),
        None => (trimmed, None),
    };
    let (path_part, anchor_suffix) = match url_part.split_once('#') {
        Some((p, a)) => (p, Some(a)),
        None => (url_part, None),
    };
    if path_part.is_empty() {
        return None;
    }

    let base_dir = referring_file.parent()?;
    let decoded = path_part.replace("%20", " ");
    let is_root_rel = crate::dialects::okf::is_root_relative_md_link(&decoded);
    let candidate = if is_root_rel {
        let stripped = decoded.trim_start_matches('/');
        let root = crate::dialects::okf::find_okf_bundle_root(referring_file)
            .unwrap_or_else(|| vault_root.to_path_buf());
        lexical_normalize(&root.join(stripped))
    } else if Path::new(&decoded).is_absolute() {
        PathBuf::from(&decoded)
    } else {
        lexical_normalize(&base_dir.join(&decoded))
    };

    if !paths_equal(&candidate, old_target) {
        return None;
    }

    let mut rel_new = if is_root_rel {
        let root = crate::dialects::okf::find_okf_bundle_root(referring_file)
            .unwrap_or_else(|| vault_root.to_path_buf());
        let slash = rel_slash(new_target, &root)?;
        format!("/{slash}")
    } else {
        let had_dot_slash = path_part.starts_with("./");
        let mut r = compute_relative_path(base_dir, new_target)?;
        if had_dot_slash && !r.starts_with("../") && !r.starts_with("./") {
            r = format!("./{r}");
        }
        r
    };
    if path_part.contains("%20") || rel_new.contains(' ') {
        rel_new = rel_new.replace(' ', "%20");
    }

    let mut rebuilt = rel_new;
    if let Some(anchor) = anchor_suffix {
        rebuilt.push('#');
        rebuilt.push_str(anchor);
    }
    if let Some(title) = title_suffix {
        rebuilt.push_str(title);
    }
    if rebuilt == raw_dest {
        return None;
    }
    Some(rebuilt)
}

fn rel_slash(path: &Path, root: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
}

fn rel_slash_no_ext(path: &Path, root: &Path) -> Option<String> {
    let mut rel = path.strip_prefix(root).ok()?.to_path_buf();
    rel.set_extension("");
    Some(rel.to_string_lossy().replace('\\', "/"))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut stack: Vec<Component<'_>> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(stack.last(), Some(Component::Normal(_))) {
                    stack.pop();
                } else {
                    stack.push(comp);
                }
            }
            other => stack.push(other),
        }
    }
    let mut out = PathBuf::new();
    for c in stack {
        out.push(c.as_os_str());
    }
    out
}

fn compute_relative_path(from_dir: &Path, to_file: &Path) -> Option<String> {
    let from_comps: Vec<Component<'_>> = from_dir.components().collect();
    let to_comps: Vec<Component<'_>> = to_file.components().collect();

    // Must share prefix/root on Windows
    if from_comps.first() != to_comps.first() {
        return Some(to_file.to_string_lossy().replace('\\', "/"));
    }

    let mut common = 0usize;
    while common < from_comps.len() && common < to_comps.len() {
        let eq = {
            #[cfg(windows)]
            {
                from_comps[common]
                    .as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&to_comps[common].as_os_str().to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                from_comps[common] == to_comps[common]
            }
        };
        if !eq {
            break;
        }
        common += 1;
    }

    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_comps.len() {
        parts.push("..".to_string());
    }
    for comp in &to_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().to_string());
    }
    Some(parts.join("/"))
}

// ============================================================================
// Daily Notes & Templates (Milestone 4)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub weekday: &'static str,
}

impl LocalDateTime {
    pub fn iso_date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn hh_mm(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

pub fn current_local_datetime() -> LocalDateTime {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            year: 2026,
            month: 1,
            day_of_week: 0,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        let weekday = match st.day_of_week {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            6 => "Saturday",
            _ => "Day",
        };
        LocalDateTime {
            year: st.year,
            month: st.month,
            day: st.day,
            hour: st.hour,
            minute: st.minute,
            weekday,
        }
    }
    #[cfg(not(windows))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        let hour = (rem / 3600) as u16;
        let minute = ((rem % 3600) / 60) as u16;
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u16;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u16;
        let year = (y + if month <= 2 { 1 } else { 0 }) as u16;
        let weekday = match (days + 4).rem_euclid(7) {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            _ => "Saturday",
        };
        LocalDateTime {
            year,
            month,
            day,
            hour,
            minute,
            weekday,
        }
    }
}

/// Expands `{{date}}`, `{{time}}`, `{{datetime}}`, `{{title}}`, and `{{weekday}}` variables.
pub fn expand_template_vars(template: &str, title: &str, dt: &LocalDateTime) -> String {
    let date = dt.iso_date();
    let time = dt.hh_mm();
    let datetime = format!("{date} {time}");
    template
        .replace("{{date}}", &date)
        .replace("{{time}}", &time)
        .replace("{{datetime}}", &datetime)
        .replace("{{title}}", title)
        .replace("{{weekday}}", dt.weekday)
}

/// Opens today's Daily Note `<vault>/<daily_folder>/YYYY-MM-DD.md`, creating it from
/// `<vault>/<templates_folder>/Daily.md` (or a clean default starter) if it does not exist yet.
/// Returns `(path, created_new)`.
pub fn open_or_create_daily_note(
    vault_root: &Path,
    daily_folder: &str,
    templates_folder: &str,
) -> Result<(PathBuf, bool), String> {
    let dt = current_local_datetime();
    let date_str = dt.iso_date();
    let folder_trimmed = daily_folder.trim().trim_matches(|c| c == '/' || c == '\\');
    let dir = if folder_trimmed.is_empty() {
        vault_root.to_path_buf()
    } else {
        vault_root.join(folder_trimmed)
    };
    let target = dir.join(format!("{date_str}.md"));
    if target.is_file() {
        return Ok((normalize_path(&target), false));
    }

    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create daily notes folder: {e}"))?;

    let tpl_content = find_daily_template(vault_root, templates_folder)
        .and_then(|p| std::fs::read_to_string(p).ok());

    let content = match tpl_content {
        Some(raw) => expand_template_vars(&raw, &date_str, &dt),
        None => format!(
            "---\ndate: {date_str}\ntags: [daily]\n---\n\n# {date_str} ({})\n\n## Today\n\n- [ ] \n\n## Notes\n\n",
            dt.weekday
        ),
    };

    std::fs::write(&target, content)
        .map_err(|e| format!("Failed to create daily note: {e}"))?;
    Ok((normalize_path(&target), true))
}

fn find_daily_template(vault_root: &Path, templates_folder: &str) -> Option<PathBuf> {
    let tpl_dir = resolve_templates_dir(vault_root, templates_folder);
    for candidate in ["Daily.md", "daily.md", "Daily Note.md"] {
        let p = tpl_dir.join(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn resolve_templates_dir(vault_root: &Path, templates_folder: &str) -> PathBuf {
    let trimmed = templates_folder
        .trim()
        .trim_matches(|c| c == '/' || c == '\\');
    if trimmed.is_empty() {
        vault_root.join("Templates")
    } else {
        vault_root.join(trimmed)
    }
}

/// Lists all Markdown templates in `<vault>/<templates_folder>/`.
pub fn list_vault_templates(vault_root: &Path, templates_folder: &str) -> Vec<PathBuf> {
    let dir = resolve_templates_dir(vault_root, templates_folder);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_markdown_path(p))
        .map(|p| normalize_path(&p))
        .collect();
    out.sort();
    out
}

/// Creates a starter `Daily.md` template inside `<vault>/<templates_folder>/`.
pub fn create_starter_template(
    vault_root: &Path,
    templates_folder: &str,
) -> Result<PathBuf, String> {
    let dir = resolve_templates_dir(vault_root, templates_folder);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create templates folder: {e}"))?;
    let path = dir.join("Daily.md");
    if !path.exists() {
        let starter = concat!(
            "---\n",
            "date: {{date}}\n",
            "tags: [daily]\n",
            "---\n\n",
            "# {{date}} ({{weekday}})\n\n",
            "## Focus\n\n",
            "- [ ] \n\n",
            "## Notes\n\n",
        );
        std::fs::write(&path, starter)
            .map_err(|e| format!("Failed to write starter template: {e}"))?;
    }
    Ok(normalize_path(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_wikilinks_embeds_and_markdown_links_while_preserving_code() {
        let root = PathBuf::from(r"C:\Vault");
        let referring = PathBuf::from(r"C:\Vault\index.md");
        let old_target = PathBuf::from(r"C:\Vault\notes\Design.md");
        let new_target = PathBuf::from(r"C:\Vault\notes\Architecture.md");

        let src = concat!(
            "# Index\n",
            "\n",
            "See [[Design]], [[Design#API|API Spec]], ![[Design]], [[notes/Design]],\n",
            "and [md link](notes/Design.md) or [sec](./notes/Design.md#overview).\n",
            "Keep inline code `[[Design]]` and `[md](notes/Design.md)` untouched.\n",
            "\n",
            "```markdown\n",
            "[[Design]]\n",
            "[code](notes/Design.md)\n",
            "```\n",
        );

        let (rewritten, count) =
            rewrite_links_for_rename(src, &referring, &root, &old_target, &new_target);

        assert_eq!(count, 6);
        assert!(rewritten.contains("[[Architecture]]"));
        assert!(rewritten.contains("[[Architecture#API|API Spec]]"));
        assert!(rewritten.contains("![[Architecture]]"));
        assert!(rewritten.contains("[[notes/Architecture]]"));
        assert!(rewritten.contains("[md link](notes/Architecture.md)"));
        assert!(rewritten.contains("[sec](./notes/Architecture.md#overview)"));
        // Inline and fenced code preserved verbatim
        assert!(rewritten.contains("`[[Design]]`"));
        assert!(rewritten.contains("`[md](notes/Design.md)`"));
        assert!(rewritten.contains("```markdown\n[[Design]]\n[code](notes/Design.md)\n```"));
    }

    #[test]
    fn creates_duplicates_and_renames_vault_notes_end_to_end() {
        let dir = std::env::temp_dir().join("vmd_vault_ops_e2e_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let sub = create_folder(&dir, "notes").unwrap();
        let note = create_note(&sub, "OldTitle").unwrap();
        assert!(note.is_file());
        assert_eq!(
            note.file_name().unwrap().to_string_lossy(),
            "OldTitle.md"
        );

        let index = create_note(&dir, "index").unwrap();
        std::fs::write(
            &index,
            "# Home\n\nLink: [[OldTitle]] and [rel](notes/OldTitle.md).\n",
        )
        .unwrap();

        let dup = duplicate_file(&note).unwrap();
        assert!(dup.is_file());
        assert_eq!(
            dup.file_name().unwrap().to_string_lossy(),
            "OldTitle (copy).md"
        );

        let renamed_dest = resolve_sibling_rename(&note, "NewTitle").unwrap();
        let report = rename_with_link_update(Some(&dir), &note, &renamed_dest, true).unwrap();
        assert_eq!(report.links_updated, 2);
        assert_eq!(report.updated_files.len(), 1);
        assert!(!note.exists());
        assert!(report.new_path.is_file());

        let updated_index = std::fs::read_to_string(&index).unwrap();
        assert!(updated_index.contains("[[NewTitle]]"));
        assert!(updated_index.contains("[rel](notes/NewTitle.md)"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_path_traversal_and_invalid_names() {
        assert!(validate_relative_name("").is_err());
        assert!(validate_relative_name("../escape.md").is_err());
        assert!(validate_relative_name("bad:name.md").is_err());
        assert!(validate_relative_name("sub/good-note").is_ok());
    }

    #[test]
    fn expands_template_variables_and_creates_daily_note() {
        let dt = LocalDateTime {
            year: 2026,
            month: 12,
            day: 6,
            hour: 9,
            minute: 15,
            weekday: "Sunday",
        };
        let expanded = expand_template_vars(
            "# {{title}} — {{date}} {{time}} ({{weekday}})",
            "Design Review",
            &dt,
        );
        assert_eq!(expanded, "# Design Review — 2026-12-06 09:15 (Sunday)");

        let dir = std::env::temp_dir().join("vmd_daily_note_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let tpl = create_starter_template(&dir, "Templates").unwrap();
        assert!(tpl.is_file());
        assert_eq!(list_vault_templates(&dir, "Templates").len(), 1);

        let (daily, created) = open_or_create_daily_note(&dir, "Daily", "Templates").unwrap();
        assert!(created);
        assert!(daily.is_file());
        let body = std::fs::read_to_string(&daily).unwrap();
        assert!(body.contains("## Focus"));

        let (daily2, created2) = open_or_create_daily_note(&dir, "Daily", "Templates").unwrap();
        assert!(!created2);
        assert_eq!(daily, daily2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rewrites_okf_leading_slash_links_preserving_root_relative_style() {
        let dir = std::env::temp_dir().join(format!(
            "vmd_okf_rename_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("systems")).unwrap();
        std::fs::create_dir_all(dir.join("concepts")).unwrap();

        std::fs::write(
            dir.join("index.md"),
            "# Bundle\n\n- [Denon](/systems/denon-old.md#summary)\n",
        )
        .unwrap();
        std::fs::write(dir.join("log.md"), "# Log\n").unwrap();
        let old_sys = dir.join("systems").join("denon-old.md");
        let new_sys = dir.join("systems").join("denon-desktop.md");
        std::fs::write(&old_sys, "---\ntype: System\ntitle: DENON\n---\n").unwrap();
        let concept = dir.join("concepts").join("overview.md");
        std::fs::write(
            &concept,
            "---\ntype: Concept\ntitle: Overview\n---\nSee [DENON](/systems/denon-old.md).\n",
        )
        .unwrap();

        let report = rename_with_link_update(Some(&dir), &old_sys, &new_sys, true).unwrap();
        assert_eq!(report.links_updated, 2);
        let index_after = std::fs::read_to_string(dir.join("index.md")).unwrap();
        assert!(index_after.contains("(/systems/denon-desktop.md#summary)"));
        let concept_after = std::fs::read_to_string(&concept).unwrap();
        assert!(concept_after.contains("(/systems/denon-desktop.md)"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
