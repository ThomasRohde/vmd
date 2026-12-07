//! Pure-Rust Git status, commit history, Markdown block-level LCS differ, and surgical hunk revert.
//!
//! Zero external crate dependencies: invokes `git` off-thread with `CREATE_NO_WINDOW` and degrades
//! gracefully when a workspace is not a Git repository or `git` is not installed.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::dialects::DialectOptions;
use crate::markdown::{MarkdownDocument, parse_markdown_with_options};
use crate::state::{is_strict_descendant, normalize_path};

/// Git status badge shown on Explorer tree files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GitFileBadge {
    Modified,
    Added,
    Untracked,
    Renamed,
    Conflict,
}

impl GitFileBadge {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Untracked => "?",
            Self::Renamed => "R",
            Self::Conflict => "!",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Modified => "Modified",
            Self::Added => "Added (staged)",
            Self::Untracked => "Untracked",
            Self::Renamed => "Renamed",
            Self::Conflict => "Merge conflict",
        }
    }
}

/// Summary of a Git repository's active branch and dirty working-tree files.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceGitInfo {
    #[allow(dead_code)]
    pub repo_root: PathBuf,
    pub branch: String,
    pub file_statuses: HashMap<PathBuf, GitFileBadge>,
    /// Normalized directory paths that contain at least one modified/untracked file.
    pub dirty_dirs: HashSet<PathBuf>,
}

impl WorkspaceGitInfo {
    pub fn status_for_path(&self, path: &Path) -> Option<GitFileBadge> {
        let norm = normalize_path(path);
        if let Some(&badge) = self.file_statuses.get(&norm) {
            return Some(badge);
        }
        #[cfg(windows)]
        {
            for (k, &v) in &self.file_statuses {
                if crate::state::paths_equal(k, &norm) {
                    return Some(v);
                }
            }
        }
        None
    }

    pub fn dir_has_changes(&self, dir: &Path) -> bool {
        let norm = normalize_path(dir);
        if self.dirty_dirs.contains(&norm) {
            return true;
        }
        self.file_statuses
            .keys()
            .any(|p| is_strict_descendant(p, &norm))
    }

    pub fn dirty_count(&self) -> usize {
        self.file_statuses.len()
    }
}

/// Recent commit entry for selecting a comparison baseline in Rich Git Diff Mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommitSummary {
    pub sha: String,
    pub subject: String,
    pub relative_date: String,
}

/// Source baseline being compared against the active Markdown document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffBaseline {
    GitRef { git_ref: String, label: String },
    LiveAgent,
}

impl DiffBaseline {
    pub fn head() -> Self {
        Self::GitRef {
            git_ref: "HEAD".to_string(),
            label: "HEAD".to_string(),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::GitRef { label, .. } => label,
            Self::LiveAgent => "Live Agent Baseline",
        }
    }
}

/// One aligned block hunk produced by [`diff_markdown_blocks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffHunk {
    Unchanged {
        old_block_idx: usize,
        new_block_idx: usize,
    },
    Added {
        new_block_idx: usize,
        new_range: Range<usize>,
    },
    Removed {
        old_block_idx: usize,
        old_range: Range<usize>,
        /// Byte offset inside the current document where restoring this block should insert it.
        insert_at_new_byte: usize,
    },
    Modified {
        old_block_idx: usize,
        old_range: Range<usize>,
        new_block_idx: usize,
        new_range: Range<usize>,
    },
}

/// Complete block-level diff result ready for GPU rendering in Rich Git Diff Mode.
#[derive(Debug, Clone)]
pub struct RichMarkdownDiff {
    pub base_content: String,
    pub base_parsed: MarkdownDocument,
    pub hunks: Vec<DiffHunk>,
    pub added_count: usize,
    pub modified_count: usize,
    pub removed_count: usize,
}

impl RichMarkdownDiff {
    pub fn total_changes(&self) -> usize {
        self.added_count + self.modified_count + self.removed_count
    }
}

fn run_git(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("git unavailable: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("git exited with {}", out.status)
        } else {
            stderr
        });
    }
    Ok(out.stdout)
}

/// Queries Git repo root, branch name, and working-tree statuses for `dir`.
/// Returns `None` when `dir` is not inside a Git repository or `git` is unavailable.
pub fn query_workspace_git_info(dir: &Path) -> Option<WorkspaceGitInfo> {
    if !dir.is_dir() {
        return None;
    }
    let root_bytes = run_git(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let root_str = String::from_utf8_lossy(&root_bytes).trim().to_string();
    if root_str.is_empty() {
        return None;
    }
    let repo_root = normalize_path(Path::new(&root_str));

    let branch = run_git(&repo_root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .filter(|s| !s.is_empty() && s != "HEAD")
        .or_else(|| {
            run_git(&repo_root, &["rev-parse", "--short", "HEAD"])
                .ok()
                .map(|b| format!("@{}", String::from_utf8_lossy(&b).trim()))
        })
        .unwrap_or_else(|| "HEAD".to_string());

    let status_bytes = run_git(
        &repo_root,
        &["status", "--porcelain=v1", "-z", "-uall"],
    )
    .unwrap_or_default();

    let parsed = parse_git_status_porcelain_z(&status_bytes, &repo_root);
    let mut dirty_dirs = HashSet::new();
    for file_path in parsed.keys() {
        let mut cur = file_path.parent();
        while let Some(parent) = cur {
            if parent.as_os_str().is_empty() {
                break;
            }
            dirty_dirs.insert(parent.to_path_buf());
            if crate::state::paths_equal(parent, &repo_root) {
                break;
            }
            cur = parent.parent();
        }
    }

    Some(WorkspaceGitInfo {
        repo_root,
        branch,
        file_statuses: parsed,
        dirty_dirs,
    })
}

/// Parses `git status --porcelain=v1 -z` output into normalized absolute path -> [`GitFileBadge`].
pub fn parse_git_status_porcelain_z(raw: &[u8], repo_root: &Path) -> HashMap<PathBuf, GitFileBadge> {
    let mut map = HashMap::new();
    let entries: Vec<&[u8]> = raw.split(|&b| b == 0).filter(|s| !s.is_empty()).collect();
    let mut i = 0usize;
    while i < entries.len() {
        let entry = entries[i];
        if entry.len() < 4 || entry[2] != b' ' {
            i += 1;
            continue;
        }
        let x = entry[0];
        let y = entry[1];
        let rel = String::from_utf8_lossy(&entry[3..]);
        let badge = match (x, y) {
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => GitFileBadge::Conflict,
            (b'?', b'?') => GitFileBadge::Untracked,
            (b'R', _) | (_, b'R') => {
                // Porcelain -z for rename emits `R  new_path\0old_path\0` -> skip old_path next
                i += 1;
                GitFileBadge::Renamed
            }
            (b'A', _) => GitFileBadge::Added,
            (b'M', _) | (_, b'M') | (b'D', _) | (_, b'D') | (b'C', _) => GitFileBadge::Modified,
            _ => {
                i += 1;
                continue;
            }
        };
        let abs = normalize_path(&repo_root.join(rel.as_ref()));
        map.insert(abs, badge);
        i += 1;
    }
    map
}

/// Lists up to `limit` recent Git commits touching `file`.
pub fn list_recent_commits_for_file(file: &Path, limit: usize) -> Vec<GitCommitSummary> {
    let Some(parent) = file.parent() else {
        return Vec::new();
    };
    let limit_arg = format!("-n{}", limit.clamp(1, 25));
    let file_str = file.to_string_lossy().to_string();
    let Ok(out) = run_git(
        parent,
        &[
            "log",
            &limit_arg,
            "--format=%h%x1f%s%x1f%cr",
            "--",
            &file_str,
        ],
    ) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out);
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\x1f');
            let sha = parts.next()?.trim().to_string();
            let subject = parts.next()?.trim().to_string();
            let relative_date = parts.next().unwrap_or("").trim().to_string();
            if sha.is_empty() {
                None
            } else {
                Some(GitCommitSummary {
                    sha,
                    subject,
                    relative_date,
                })
            }
        })
        .collect()
}

/// Reads the contents of `file` at the given `git_ref` (e.g. `"HEAD"`, `"HEAD~1"`, or commit SHA).
pub fn read_file_at_git_ref(file: &Path, git_ref: &str) -> Result<String, String> {
    let parent = file
        .parent()
        .ok_or_else(|| "File has no parent directory".to_string())?;
    let root_bytes = run_git(parent, &["rev-parse", "--show-toplevel"])?;
    let repo_root = normalize_path(Path::new(String::from_utf8_lossy(&root_bytes).trim()));
    let norm_file = normalize_path(file);

    let rel = strip_prefix_case_aware(&norm_file, &repo_root).ok_or_else(|| {
        format!(
            "File {} is outside Git repository {}",
            norm_file.display(),
            repo_root.display()
        )
    })?;
    let rel_posix = rel.to_string_lossy().replace('\\', "/");
    let spec = format!("{git_ref}:{rel_posix}");
    let bytes = run_git(&repo_root, &["show", &spec])?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

fn strip_prefix_case_aware(path: &Path, root: &Path) -> Option<PathBuf> {
    if let Ok(rel) = path.strip_prefix(root) {
        return Some(rel.to_path_buf());
    }
    #[cfg(windows)]
    {
        let p_comps: Vec<_> = path.components().collect();
        let r_comps: Vec<_> = root.components().collect();
        if p_comps.len() >= r_comps.len()
            && r_comps.iter().zip(p_comps.iter()).all(|(a, b)| {
                a.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
            })
        {
            let mut rel = PathBuf::new();
            for comp in &p_comps[r_comps.len()..] {
                rel.push(comp.as_os_str());
            }
            return Some(rel);
        }
    }
    None
}

/// Computes an exact block-level LCS diff between `base_md` and `current_md`.
/// Adjacent removed/added runs are paired into `DiffHunk::Modified` so before/after prose,
/// tables, code blocks, and Mermaid/Graphviz diagrams display cleanly side by side.
pub fn diff_markdown_blocks(
    base_md: &str,
    current_md: &str,
    current_parsed: &MarkdownDocument,
    dialect_opts: DialectOptions,
) -> RichMarkdownDiff {
    let base_parsed = parse_markdown_with_options(base_md, dialect_opts);

    let old_keys: Vec<&str> = base_parsed
        .blocks
        .iter()
        .map(|b| slice_trimmed(base_md, &b.source_range))
        .collect();
    let new_keys: Vec<&str> = current_parsed
        .blocks
        .iter()
        .map(|b| slice_trimmed(current_md, &b.source_range))
        .collect();

    let n = old_keys.len();
    let m = new_keys.len();

    // Standard bottom-up LCS DP table (for typical Markdown docs with 10..800 blocks this is <0.5ms)
    let mut dp = vec![0u32; (n + 1) * (m + 1)];
    let stride = m + 1;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * stride + j] = if old_keys[i] == new_keys[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }

    #[derive(Debug, Clone, Copy)]
    enum Op {
        Equal(usize, usize),
        Remove(usize),
        Add(usize),
    }

    let mut ops = Vec::with_capacity(n + m);
    let mut i = 0usize;
    let mut j = 0usize;
    while i < n && j < m {
        if old_keys[i] == new_keys[j] {
            ops.push(Op::Equal(i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            ops.push(Op::Remove(i));
            i += 1;
        } else {
            ops.push(Op::Add(j));
            j += 1;
        }
    }
    while i < n {
        ops.push(Op::Remove(i));
        i += 1;
    }
    while j < m {
        ops.push(Op::Add(j));
        j += 1;
    }

    // Group contiguous non-equal runs and pair removals with additions into Modified hunks
    let mut hunks = Vec::with_capacity(ops.len());
    let mut added_count = 0usize;
    let mut modified_count = 0usize;
    let mut removed_count = 0usize;

    let mut k = 0usize;
    while k < ops.len() {
        match ops[k] {
            Op::Equal(oi, nj) => {
                hunks.push(DiffHunk::Unchanged {
                    old_block_idx: oi,
                    new_block_idx: nj,
                });
                k += 1;
            }
            _ => {
                let mut rems = Vec::new();
                let mut adds = Vec::new();
                while k < ops.len() {
                    match ops[k] {
                        Op::Remove(oi) => {
                            rems.push(oi);
                            k += 1;
                        }
                        Op::Add(nj) => {
                            adds.push(nj);
                            k += 1;
                        }
                        Op::Equal(_, _) => break,
                    }
                }
                let next_equal_new_byte = match ops.get(k) {
                    Some(Op::Equal(_, nj)) => current_parsed.blocks[*nj].source_range.start,
                    _ => current_md.len(),
                };
                let paired = rems.len().min(adds.len());
                for p in 0..paired {
                    let oi = rems[p];
                    let nj = adds[p];
                    hunks.push(DiffHunk::Modified {
                        old_block_idx: oi,
                        old_range: base_parsed.blocks[oi].source_range.clone(),
                        new_block_idx: nj,
                        new_range: current_parsed.blocks[nj].source_range.clone(),
                    });
                    modified_count += 1;
                }
                for &oi in &rems[paired..] {
                    hunks.push(DiffHunk::Removed {
                        old_block_idx: oi,
                        old_range: base_parsed.blocks[oi].source_range.clone(),
                        insert_at_new_byte: next_equal_new_byte,
                    });
                    removed_count += 1;
                }
                for &nj in &adds[paired..] {
                    hunks.push(DiffHunk::Added {
                        new_block_idx: nj,
                        new_range: current_parsed.blocks[nj].source_range.clone(),
                    });
                    added_count += 1;
                }
            }
        }
    }

    RichMarkdownDiff {
        base_content: base_md.to_string(),
        base_parsed,
        hunks,
        added_count,
        modified_count,
        removed_count,
    }
}

/// Surgically reverts one [`DiffHunk`] inside `current_md` back to `base_md`, preserving
/// line-ending style (`\r\n` vs `\n`), UTF-8 BOM, and every byte of untouched blocks.
pub fn revert_diff_hunk(base_md: &str, current_md: &str, hunk: &DiffHunk) -> String {
    let eol = detect_eol(current_md);
    match hunk {
        DiffHunk::Unchanged { .. } => current_md.to_string(),
        DiffHunk::Modified {
            old_range,
            new_range,
            ..
        } => {
            let old_slice = slice_clamped(base_md, old_range);
            let old_norm = normalize_eol_preserving_style(old_slice.trim_end_matches(['\r', '\n']), eol);
            let ns = new_range.start.min(current_md.len());
            let mut ne = new_range.end.min(current_md.len()).max(ns);
            // Preserve the exact trailing newline(s) of the current slice so surrounding spacing stays untouched
            while ne > ns && matches!(current_md.as_bytes()[ne - 1], b'\n' | b'\r') {
                ne -= 1;
            }
            let mut out = String::with_capacity(current_md.len() + old_norm.len());
            out.push_str(&current_md[..ns]);
            out.push_str(&old_norm);
            out.push_str(&current_md[ne..]);
            out
        }
        DiffHunk::Added { new_range, .. } => {
            let mut start = new_range.start.min(current_md.len());
            let mut end = new_range.end.min(current_md.len()).max(start);

            // Consume trailing newlines belonging to the added block (including one blank separator line)
            let mut consumed_newlines = 0usize;
            while end < current_md.len() && consumed_newlines < 2 {
                if current_md[end..].starts_with("\r\n") {
                    end += 2;
                    consumed_newlines += 1;
                } else if current_md.as_bytes()[end] == b'\n' {
                    end += 1;
                    consumed_newlines += 1;
                } else {
                    break;
                }
            }
            // If removing a block at the very end of the file, trim one redundant blank line before it
            if end == current_md.len() && start > 0 {
                let double_eol = format!("{eol}{eol}");
                if current_md[..start].ends_with(&double_eol) {
                    start -= eol.len();
                }
            }

            let mut out = String::with_capacity(current_md.len());
            out.push_str(&current_md[..start]);
            out.push_str(&current_md[end..]);
            out
        }
        DiffHunk::Removed {
            old_range,
            insert_at_new_byte,
            ..
        } => {
            let old_slice = slice_clamped(base_md, old_range).trim_matches(['\r', '\n']);
            let restored = normalize_eol_preserving_style(old_slice, eol);
            let pos = (*insert_at_new_byte).min(current_md.len());
            let before = &current_md[..pos];
            let after = &current_md[pos..];

            let mut out = String::with_capacity(current_md.len() + restored.len() + 8);
            out.push_str(before);
            if !before.is_empty() && !before.ends_with(&format!("{eol}{eol}")) {
                if before.ends_with(eol) {
                    out.push_str(eol);
                } else {
                    out.push_str(eol);
                    out.push_str(eol);
                }
            }
            out.push_str(&restored);
            if after.is_empty() {
                if current_md.ends_with(eol) {
                    out.push_str(eol);
                }
            } else {
                out.push_str(eol);
                if !after.starts_with(eol) {
                    out.push_str(eol);
                }
                out.push_str(after);
            }
            out
        }
    }
}

fn slice_clamped<'a>(src: &'a str, range: &Range<usize>) -> &'a str {
    let s = range.start.min(src.len());
    let e = range.end.min(src.len()).max(s);
    if src.is_char_boundary(s) && src.is_char_boundary(e) {
        &src[s..e]
    } else {
        ""
    }
}

fn slice_trimmed<'a>(src: &'a str, range: &Range<usize>) -> &'a str {
    slice_clamped(src, range).trim()
}

fn detect_eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn normalize_eol_preserving_style(text: &str, eol: &str) -> String {
    let lf = text.replace("\r\n", "\n");
    if eol == "\r\n" {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_and_surgical_revert_preserve_bom_crlf_and_untouched_blocks() {
        let base = "\u{feff}# Spec\r\n\r\nIntro stays exact.\r\n\r\nOld paragraph to delete.\r\n\r\n## Architecture\r\n\r\nOriginal design.\r\n";
        let current = "\u{feff}# Spec\r\n\r\nIntro stays exact.\r\n\r\n## Architecture\r\n\r\nAgent updated design!\r\n\r\nBrand new block added by agent.\r\n";

        let cur_parsed = parse_markdown_with_options(current, DialectOptions::default());
        let diff = diff_markdown_blocks(base, current, &cur_parsed, DialectOptions::default());

        assert_eq!(diff.removed_count, 1);
        assert_eq!(diff.modified_count, 1);
        assert_eq!(diff.added_count, 1);

        // 1. Revert ONLY the Modified hunk -> restores "Original design." while keeping BOM, CRLF, and added block
        let mod_hunk = diff
            .hunks
            .iter()
            .find(|h| matches!(h, DiffHunk::Modified { .. }))
            .unwrap();
        let after_mod_revert = revert_diff_hunk(base, current, mod_hunk);
        assert!(after_mod_revert.starts_with("\u{feff}# Spec\r\n\r\nIntro stays exact.\r\n"));
        assert!(after_mod_revert.contains("Original design.\r\n"));
        assert!(!after_mod_revert.contains("Agent updated design!"));
        assert!(after_mod_revert.contains("Brand new block added by agent.\r\n"));
        // Zero bare LF
        assert!(!after_mod_revert.replace("\r\n", "").contains('\n'));

        // 2. Revert ONLY the Added hunk -> removes added block cleanly
        let add_hunk = diff
            .hunks
            .iter()
            .find(|h| matches!(h, DiffHunk::Added { .. }))
            .unwrap();
        let after_add_revert = revert_diff_hunk(base, current, add_hunk);
        assert!(!after_add_revert.contains("Brand new block added by agent."));
        assert!(after_add_revert.contains("Agent updated design!\r\n"));
        assert!(!after_add_revert.replace("\r\n", "").contains('\n'));

        // 3. Restore ONLY the Removed hunk -> re-inserts "Old paragraph to delete." before "## Architecture"
        let rem_hunk = diff
            .hunks
            .iter()
            .find(|h| matches!(h, DiffHunk::Removed { .. }))
            .unwrap();
        let after_rem_restore = revert_diff_hunk(base, current, rem_hunk);
        assert!(after_rem_restore.contains("Intro stays exact.\r\n\r\nOld paragraph to delete.\r\n\r\n## Architecture"));
        assert!(!after_rem_restore.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn parses_git_porcelain_z_statuses() {
        let root = Path::new(r"C:\Repo");
        let raw = b" M README.md\0A  docs/new.md\0?? notes.md\0R  docs/after.md\0docs/before.md\0UU conflict.md\0";
        let statuses = parse_git_status_porcelain_z(raw, root);

        assert_eq!(
            statuses.get(&normalize_path(&root.join("README.md"))),
            Some(&GitFileBadge::Modified)
        );
        assert_eq!(
            statuses.get(&normalize_path(&root.join("docs/new.md"))),
            Some(&GitFileBadge::Added)
        );
        assert_eq!(
            statuses.get(&normalize_path(&root.join("notes.md"))),
            Some(&GitFileBadge::Untracked)
        );
        assert_eq!(
            statuses.get(&normalize_path(&root.join("docs/after.md"))),
            Some(&GitFileBadge::Renamed)
        );
        assert!(!statuses.contains_key(&normalize_path(&root.join("docs/before.md"))));
        assert_eq!(
            statuses.get(&normalize_path(&root.join("conflict.md"))),
            Some(&GitFileBadge::Conflict)
        );
    }
}
