use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use gpui_kit::component::input::EditorState;
use gpui_kit::{App, AppContext as _, Entity, ScrollHandle, Subscription, Window};
use serde::{Deserialize, Serialize};

use crate::dialects::DialectOptions;
use crate::markdown::{MarkdownDocument, parse_markdown_with_options};
use crate::writing::{TabWritingShared, WritingIssue};

/// Editing/viewing mode of a Markdown document tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    /// Pure GPU-rendered Markdown reading experience (default on cold open).
    View,
    /// Side-by-side raw Markdown editor + live rendered preview with synced scroll.
    Split,
    /// Full-width Tree-sitter syntax-highlighted Markdown code editor.
    Edit,
}

impl ViewMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::View => "View",
            Self::Split => "Split",
            Self::Edit => "Edit",
        }
    }

    /// Toggles quickly between View and Edit (or Split -> View).
    pub const fn toggle_edit(self) -> Self {
        match self {
            Self::View => Self::Edit,
            Self::Edit => Self::View,
            Self::Split => Self::View,
        }
    }
}

/// Classification of a top-level block changed during an external hot-reload (e.g. by an AI agent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockChangeKind {
    Added,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl DiskStamp {
    pub fn for_path(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

/// One open Markdown tab.
/// `editor` is lazily initialized (`None` on cold open in View mode) so opening a Markdown
/// file to read allocates zero Tree-sitter/Rope editor state until the user switches to Edit/Split.
pub struct DocumentTab {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub title: String,
    pub content: String,
    pub saved_hash: u64,
    pub disk_stamp: Option<DiskStamp>,
    pub parsed: MarkdownDocument,
    pub mode: ViewMode,
    pub editor: Option<Entity<EditorState>>,
    pub editor_subscription: Option<Subscription>,
    pub viewer_scroll: ScrollHandle,
    /// Diagram blocks whose raw source is currently expanded in View mode.
    pub show_diagram_source: HashSet<u64>,
    /// User-toggled fold state for foldable Obsidian callouts (keyed by block source start byte).
    pub folded_callouts: HashMap<usize, bool>,
    pub frontmatter_expanded: bool,
    /// Suppresses recursive re-parse when programmatically updating `EditorState`.
    pub syncing_editor: bool,
    /// Live external diff markers keyed by top-level block index (`0..parsed.blocks.len()`).
    pub block_changes: HashMap<usize, BlockChangeKind>,
    pub changed_block_indices: Vec<usize>,
    pub change_cursor: usize,
    pub external_reload_count: usize,
    /// Snapshot of content before live external (AI agent) edits for per-block Accept/Revert.
    pub last_accepted_content: Option<String>,
    /// Non-destructive external disk conflict flag when file changed on disk while tab had unsaved edits.
    pub disk_conflict: bool,
    /// Latest spelling, grammar & style diagnostics for this tab.
    pub writing_issues: Vec<WritingIssue>,
    /// Shared view of writing diagnostics consumed by Editor's `SpellChecker`, `CodeActionProvider`, and context menu.
    pub writing_shared: Arc<RwLock<TabWritingShared>>,
    /// Non-fatal error from optional LanguageTool server (e.g. unreachable localhost:8081).
    pub writing_error: Option<String>,
    /// Monotonic counter to discard stale async background writing check results.
    pub writing_generation: u64,
}

impl DocumentTab {
    #[allow(dead_code)]
    pub fn from_content(id: u64, path: Option<PathBuf>, content: String, mode: ViewMode) -> Self {
        Self::from_content_with_options(id, path, content, mode, DialectOptions::default())
    }

    pub fn from_content_with_options(
        id: u64,
        path: Option<PathBuf>,
        content: String,
        mode: ViewMode,
        dialect_opts: DialectOptions,
    ) -> Self {
        let title = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("Untitled-{id}.md"));
        let disk_stamp = path.as_deref().and_then(DiskStamp::for_path);
        let saved_hash = hash_str(&content);
        let parsed = parse_markdown_with_options(&content, dialect_opts);
        let is_okf_page = dialect_opts.okf
            && (parsed
                .frontmatter
                .as_ref()
                .is_some_and(|fm| crate::dialects::okf::parse_okf_frontmatter(fm).is_okf_concept())
                || path
                    .as_deref()
                    .and_then(crate::dialects::okf::find_okf_bundle_root)
                    .is_some());
        Self {
            id,
            path,
            title,
            content,
            saved_hash,
            disk_stamp,
            parsed,
            mode,
            editor: None,
            editor_subscription: None,
            viewer_scroll: ScrollHandle::new(),
            show_diagram_source: HashSet::new(),
            folded_callouts: HashMap::new(),
            frontmatter_expanded: !is_okf_page,
            syncing_editor: false,
            block_changes: HashMap::new(),
            changed_block_indices: Vec::new(),
            change_cursor: 0,
            external_reload_count: 0,
            last_accepted_content: None,
            disk_conflict: false,
            writing_issues: Vec::new(),
            writing_shared: Arc::new(RwLock::new(TabWritingShared::default())),
            writing_error: None,
            writing_generation: 0,
        }
    }

    pub fn is_dirty(&self) -> bool {
        hash_str(&self.content) != self.saved_hash
    }

    pub fn is_okf_page(&self, dialect_okf: bool) -> bool {
        if !dialect_okf {
            return false;
        }
        self.parsed
            .frontmatter
            .as_ref()
            .is_some_and(|fm| crate::dialects::okf::parse_okf_frontmatter(fm).is_okf_concept())
            || self
                .path
                .as_deref()
                .and_then(crate::dialects::okf::find_okf_bundle_root)
                .is_some()
    }

    pub fn mark_saved(&mut self) {
        self.saved_hash = hash_str(&self.content);
        self.disk_stamp = self.path.as_deref().and_then(DiskStamp::for_path);
        self.disk_conflict = false;
    }

    #[allow(dead_code)]
    pub fn update_content_and_reparse(&mut self, new_content: String) {
        self.update_content_and_reparse_with_options(new_content, DialectOptions::default());
    }

    pub fn update_content_and_reparse_with_options(
        &mut self,
        new_content: String,
        dialect_opts: DialectOptions,
    ) {
        self.content = new_content;
        self.parsed = parse_markdown_with_options(&self.content, dialect_opts);
    }

    pub fn reparse_with_options(&mut self, dialect_opts: DialectOptions) {
        self.parsed = parse_markdown_with_options(&self.content, dialect_opts);
    }

    /// Applies an external disk update cleanly, computing shift-resilient block-level diff markers
    /// so blocks added or edited by an AI agent light up in the live diff gutter.
    #[allow(dead_code)]
    pub fn apply_external_disk_content(&mut self, new_content: String, stamp: Option<DiskStamp>) {
        self.apply_external_disk_content_with_options(new_content, stamp, DialectOptions::default());
    }

    pub fn apply_external_disk_content_with_options(
        &mut self,
        new_content: String,
        stamp: Option<DiskStamp>,
        dialect_opts: DialectOptions,
    ) {
        if self.last_accepted_content.is_none() {
            self.last_accepted_content = Some(self.content.clone());
        }
        let old_block_hashes: HashSet<u64> = self
            .parsed
            .blocks
            .iter()
            .map(|b| hash_block_slice(&self.content, &b.source_range))
            .collect();
        let old_block_count = self.parsed.blocks.len();

        self.content = new_content;
        self.parsed = parse_markdown_with_options(&self.content, dialect_opts);
        self.saved_hash = hash_str(&self.content);
        self.disk_stamp = stamp.or_else(|| self.path.as_deref().and_then(DiskStamp::for_path));
        self.disk_conflict = false;
        self.external_reload_count += 1;

        self.block_changes.clear();
        self.changed_block_indices.clear();
        let grew = self.parsed.blocks.len() > old_block_count;

        for (idx, block) in self.parsed.blocks.iter().enumerate() {
            let h = hash_block_slice(&self.content, &block.source_range);
            if !old_block_hashes.contains(&h) {
                let kind = if grew && idx >= old_block_count.saturating_sub(1) {
                    BlockChangeKind::Added
                } else {
                    BlockChangeKind::Modified
                };
                self.block_changes.insert(idx, kind);
                self.changed_block_indices.push(idx);
            }
        }
        self.change_cursor = self.changed_block_indices.len().saturating_sub(1);
    }

    pub fn clear_diff_markers(&mut self) {
        self.block_changes.clear();
        self.changed_block_indices.clear();
        self.change_cursor = 0;
    }

    /// Lazily instantiates the GPUI Kit Tree-sitter `EditorState` on first switch to Edit/Split.
    pub fn ensure_editor(
        &mut self,
        settings: &super::VmdSettings,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<EditorState> {
        if let Some(editor) = &self.editor {
            return editor.clone();
        }
        let initial = self.content.clone();
        let word_wrap = settings.editor_word_wrap;
        let line_number = settings.editor_line_numbers;
        let show_whitespaces = settings.editor_show_whitespaces;
        let lang = self
            .path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            .then_some("json")
            .unwrap_or("markdown");
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(lang)
                .soft_wrap(word_wrap)
                .line_number(line_number)
                .show_whitespaces(show_whitespaces)
                .searchable(true);
            state.set_value(initial, window, cx);
            state
        });
        self.editor = Some(editor.clone());
        editor
    }

    pub fn apply_editor_settings(
        &self,
        settings: &super::VmdSettings,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(editor) = &self.editor {
            editor.update(cx, |state, cx| {
                state.set_soft_wrap(settings.editor_word_wrap, window, cx);
                state.set_line_number(settings.editor_line_numbers, window, cx);
                state.set_show_whitespaces(settings.editor_show_whitespaces, window, cx);
            });
        }
    }

    /// Keeps an already-initialized `EditorState` in sync after programmatic edits that should
    /// reset undo history (such as reloading from disk).
    pub fn sync_editor_value(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(editor) = self.editor.clone() {
            let content = self.content.clone();
            self.syncing_editor = true;
            editor.update(cx, |state, cx| {
                if state.value().as_ref() != content.as_str() {
                    state.set_value(content, window, cx);
                }
            });
            self.syncing_editor = false;
        }
    }

    /// Keeps an already-initialized `EditorState` in sync after an interactive editing command
    /// (table picker, contextual table controls, visual table editor, auto-format, checkbox toggle)
    /// while recording an atomic undo entry so `Ctrl+Z` / `Ctrl+Y` work cleanly.
    pub fn sync_editor_value_undoable(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(editor) = self.editor.clone() {
            let content = self.content.clone();
            self.syncing_editor = true;
            editor.update(cx, |state, cx| {
                if state.value().as_ref() != content.as_str() {
                    state.replace_all(content, window, cx);
                }
            });
            self.syncing_editor = false;
        }
    }

    pub fn toggle_diagram_source(&mut self, hash: u64) {
        if !self.show_diagram_source.remove(&hash) {
            self.show_diagram_source.insert(hash);
        }
    }
}

fn hash_block_slice(content: &str, range: &std::ops::Range<usize>) -> u64 {
    let start = range.start.min(content.len());
    let end = range.end.min(content.len()).max(start);
    hash_str(content[start..end].trim())
}

pub fn hash_str(s: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_reload_marks_only_changed_and_added_blocks() {
        let initial = "# Plan\n\nUnchanged intro.\n\n## Step 1\n\nOriginal details.\n";
        let mut tab = DocumentTab::from_content(1, None, initial.to_string(), ViewMode::View);

        let updated = "# Plan\n\nUnchanged intro.\n\n## Step 1\n\nUpdated by agent!\n\n## Step 2\n\nBrand new section.\n";
        tab.apply_external_disk_content(updated.to_string(), None);

        // `# Plan`, `Unchanged intro.`, and `## Step 1` did not change!
        assert!(!tab.block_changes.contains_key(&0));
        assert!(!tab.block_changes.contains_key(&1));
        assert!(!tab.block_changes.contains_key(&2));
        // `Updated by agent!`, `## Step 2`, and `Brand new section.` should be marked changed/added!
        assert_eq!(tab.changed_block_indices, vec![3, 4, 5]);
        assert_eq!(tab.block_changes.get(&5), Some(&BlockChangeKind::Added));
    }

    #[test]
    fn okf_pages_start_with_properties_collapsed_while_regular_docs_stay_expanded() {
        let okf_doc = "---\ntype: Architecture\ntitle: Cold-Open\ndescription: Fast start\ntags: [perf]\n---\n\n# Summary\n\nBody.\n";
        let okf_tab = DocumentTab::from_content_with_options(
            1,
            None,
            okf_doc.to_string(),
            ViewMode::View,
            DialectOptions::default(),
        );
        assert!(okf_tab.is_okf_page(true));
        assert!(!okf_tab.frontmatter_expanded);

        let regular_doc = "---\nauthor: Thomas\nstatus: draft\n---\n\n# Notes\n\nBody.\n";
        let regular_tab = DocumentTab::from_content_with_options(
            2,
            None,
            regular_doc.to_string(),
            ViewMode::View,
            DialectOptions::default(),
        );
        assert!(!regular_tab.is_okf_page(true));
        assert!(regular_tab.frontmatter_expanded);
    }
}
