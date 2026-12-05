use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use gpui_kit::component::input::EditorState;
use gpui_kit::{App, AppContext as _, Entity, ScrollHandle, Subscription, Window};
use serde::{Deserialize, Serialize};

use crate::markdown::{MarkdownDocument, parse_markdown};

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

/// One open Markdown tab.
/// `editor` is lazily initialized (`None` on cold open in View mode) so opening a Markdown
/// file to read allocates zero Tree-sitter/Rope editor state until the user switches to Edit/Split.
pub struct DocumentTab {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub title: String,
    pub content: String,
    pub saved_hash: u64,
    pub parsed: MarkdownDocument,
    pub mode: ViewMode,
    pub editor: Option<Entity<EditorState>>,
    pub editor_subscription: Option<Subscription>,
    pub viewer_scroll: ScrollHandle,
    /// Diagram blocks whose raw source is currently expanded in View mode.
    pub show_diagram_source: HashSet<u64>,
    pub frontmatter_expanded: bool,
    /// Suppresses recursive re-parse when programmatically updating `EditorState`.
    pub syncing_editor: bool,
}

impl DocumentTab {
    pub fn from_content(id: u64, path: Option<PathBuf>, content: String, mode: ViewMode) -> Self {
        let title = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("Untitled-{id}.md"));
        let saved_hash = hash_str(&content);
        let parsed = parse_markdown(&content);
        Self {
            id,
            path,
            title,
            content,
            saved_hash,
            parsed,
            mode,
            editor: None,
            editor_subscription: None,
            viewer_scroll: ScrollHandle::new(),
            show_diagram_source: HashSet::new(),
            frontmatter_expanded: true,
            syncing_editor: false,
        }
    }

    pub fn is_dirty(&self) -> bool {
        hash_str(&self.content) != self.saved_hash
    }

    pub fn mark_saved(&mut self) {
        self.saved_hash = hash_str(&self.content);
    }

    pub fn update_content_and_reparse(&mut self, new_content: String) {
        self.content = new_content;
        self.parsed = parse_markdown(&self.content);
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

    /// Keeps an already-initialized `EditorState` in sync after programmatic edits (like task toggling or reload).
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

    pub fn toggle_diagram_source(&mut self, hash: u64) {
        if !self.show_diagram_source.remove(&hash) {
            self.show_diagram_source.insert(hash);
        }
    }
}

pub fn hash_str(s: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}
