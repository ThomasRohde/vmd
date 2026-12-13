use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::component::input::{Editor, Escape as InputEscape, InputEvent, InputState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{Icon, IconName, Theme, ThemeMode, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::cli::{extract_section, heading_slug, validate_document};
use crate::diagrams::mermaid::MermaidBackend;
use crate::diagrams::{
    DiagramCache, DiagramCacheKey, render_diagram_blocking, render_diagram_svg_blocking,
};
use crate::dialects::obsidian::{
    BacklinkEntry, UnlinkedMention, VaultIndex, VaultTagRow, collect_backlinks,
    collect_unlinked_mentions, collect_vault_tags,
};
use crate::editor_tools::{
    CompletionSnapshot, VmdCompletionProvider, format_link_selection, format_pasted_image_markdown,
    format_wrapped_selection, toggle_checkbox_on_cursor_line,
};
use crate::ipc::{
    IncomingIpcCommand, IpcRequest, IpcResponse, LiveSidecarStatus, LiveTabInfo,
};
use crate::markdown::{Block, BlockKind, DiagramDialect, Inline, toggle_task_checkbox};
use crate::state::document::DiskStamp;
use crate::state::{
    AppTheme, BookmarkStore, DocumentTab, ExplorerTree, HistoryCache, NavigationHistory,
    ReviewStore, SavedSidebarTab, SavedWindowBounds, SessionState, SessionTab, UpdateMode,
    ViewMode, VmdSettings, is_strict_descendant, normalize_path, paths_equal,
};
use crate::updater::{
    GITHUB_RELEASES_PAGE, ReleaseUpdateInfo, UpdateState, check_for_updates_blocking,
    download_and_verify_update_blocking, spawn_silent_update_and_relaunch,
};
use crate::ui::graph::{
    GraphScope, VaultGraphLayout, build_vault_graph_layout, render_graph_surface,
};
use crate::ui::overlays::{
    render_shortcuts_help_modal, render_theme_picker_popover, render_writing_popover,
    render_zen_hud,
};
use crate::ui::palette::{PaletteActionKind, PaletteMode, build_palette_items, render_palette_modal};
use crate::ui::settings::render_settings_surface;
use crate::ui::sidebar::{
    render_activity_bar, render_explorer_context_menu, render_sidebar,
};
use crate::ui::status_bar::render_status_bar;
use crate::ui::tabs::{
    render_breadcrumb_bar, render_conflict_banner, render_tab_bar, render_tab_context_menu,
};
use crate::ui::viewer::{
    render_create_note_banner, render_find_bar, render_lightbox_modal, render_markdown_viewer,
    render_markdown_viewer_for_pane, render_welcome_surface,
};
use crate::ui::{SettingsCategory, VmdPalette, tip, tip_action};
use crate::workspace::{
    SearchHit, approx_tokens, byte_offset_to_line, collect_workspace_markdown_files,
    extract_file_tasks, search_markdown,
};
use crate::writing::{
    ApplyWritingFixAction, IgnoreWritingWordAction, LearnWritingWordAction, UserDictionary,
    VmdSpellChecker, VmdWritingCodeActionProvider, WritingEngine, WritingIssueKind,
    apply_writing_suggestion_to_text, build_editor_writing_context_menu, check_markdown_writing,
    sync_editor_writing_diagnostics,
};

actions!(
    vmd,
    [
        ToggleEditMode,
        ToggleSplitMode,
        ModeView,
        ModeSplit,
        ModeEdit,
        ToggleZenModeAction,
        ToggleSlideModeAction,
        SlideNextAction,
        SlidePrevAction,
        SlideFirstAction,
        SlideLastAction,
        SlideJumperToggleAction,
        ToggleSidebar,
        OpenFileAction,
        OpenFolderAction,
        SaveFileAction,
        NewFileAction,
        NewVaultNoteAction,
        RenameActiveNoteAction,
        CloseTabAction,
        NextTabAction,
        PrevTabAction,
        NavBackAction,
        NavForwardAction,
        NavBackViewAction,
        NavForwardViewAction,
        ScrollViewUpAction,
        ScrollViewDownAction,
        ScrollViewPageUpAction,
        ScrollViewPageDownAction,
        ScrollViewTopAction,
        ScrollViewBottomAction,
        ToggleBookmarkAction,
        TogglePropertiesAction,
        ZoomInAction,
        ZoomOutAction,
        ZoomResetAction,
        FormatBoldAction,
        FormatItalicAction,
        FormatLinkAction,
        FormatCodeAction,
        ToggleTaskLineAction,
        PasteImageAction,
        OpenDailyNoteAction,
        InsertTemplateAction,
        OpenGraphViewAction,
        ToggleThemeAction,
        OpenThemePickerAction,
        ToggleWritingSquiggliesAction,
        ToggleWritingPopoverAction,
        ToggleFloatingTocAction,
        ToggleSyncSplitScrollAction,
        ExportHtmlAction,
        ExportPdfAction,
        CopyRichHtmlAction,
        ToggleDiffViewAction,
        OpenToSideAction,
        CloseSidePaneAction,
        SwapPanesAction,
        FocusPrimaryPaneAction,
        FocusSecondaryPaneAction,
        ToggleDualSyncScrollAction,
        FormatTableAction,
        InsertTableAction,
        OpenTablePickerAction,
        ToggleHealthDashboardAction,
        OpenWorkspaceReplace,
        SmartPasteHtmlAction,
        ToggleShortcutsHelpAction,
        ToggleShortcutsHelpViewAction,
        OpenSettingsAction,
        OpenCommandPalette,
        OpenQuickOpen,
        GoToHeadingAction,
        OpenFindInView,
        FindNextAction,
        FindPrevAction,
        OpenWorkspaceSearch,
        OpenTasksAndReview,
        ToggleFollowAgent,
        ToggleAlwaysOnTop,
        NextExternalChange,
        PrevExternalChange,
        CopyAgentContext,
        CopyReviewPrompt,
        PaletteUp,
        PaletteDown,
        MinimizeToTray,
        QuitApp,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SplitSyncSource {
    Editor,
    Viewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivePane {
    #[default]
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HealthFilterTab {
    #[default]
    All,
    Stale,
    Broken,
    Orphans,
    Unindexed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Explorer,
    Outline,
    Search,
    TasksAndReview,
}

#[derive(Debug, Clone, Default)]
pub enum LaunchTarget {
    #[default]
    Empty,
    Files(Vec<PathBuf>),
    Folder(PathBuf),
}

#[derive(Debug, Clone)]
pub struct ReviewDraftTarget {
    pub block_idx: usize,
    pub heading: Option<String>,
    pub heading_slug: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
    pub excerpt: String,
}

/// Live in-place visual spreadsheet-style table editor state for View mode.
pub struct InlineTableEditorState {
    pub tab_id: u64,
    pub block_idx: usize,
    pub source_range: Range<usize>,
    pub indent: String,
    pub headers: Vec<String>,
    pub alignments: Vec<crate::markdown::ColumnAlign>,
    pub rows: Vec<Vec<String>>,
    /// Merged cell spans (`colspan > 1` or `rowspan > 1`). Empty for plain GFM tables.
    pub spans: Vec<crate::markdown::CellSpan>,
    /// `(row_idx, col_idx)` where `row_idx == 0` is header and `1..=rows.len()` are body rows.
    pub active_cell: (usize, usize),
    /// Multi-cell selection anchor for Shift+Click or drag selection (enables 1-click Merge).
    pub selection_anchor: Option<(usize, usize)>,
    /// True while dragging left mouse button across cells to expand a merge selection.
    pub dragging_selection: bool,
    pub cell_input: Entity<InputState>,
    _cell_sub: Subscription,
}

impl InlineTableEditorState {
    pub fn span_at(&self, row: usize, col: usize) -> Option<crate::markdown::CellSpan> {
        self.spans
            .iter()
            .copied()
            .find(|s| s.is_merged() && s.row == row && s.col == col)
    }

    pub fn is_covered_non_anchor(&self, row: usize, col: usize) -> bool {
        self.spans
            .iter()
            .any(|s| s.is_merged() && s.contains(row, col) && !(s.row == row && s.col == col))
    }

    pub fn has_merged_cells(&self) -> bool {
        self.spans.iter().any(|s| s.is_merged())
    }

    /// Returns the normalized selected rectangle `(r1, c1, r2, c2)` when 2+ cells are selected
    /// (and the rectangle does not cross header↔body boundary).
    pub fn selected_merge_rect(&self) -> Option<(usize, usize, usize, usize)> {
        let anchor = self.selection_anchor?;
        let rect = crate::editor_tools::normalize_merge_selection(
            anchor,
            self.active_cell,
            &self.spans,
            self.rows.len() + 1,
            self.headers.len(),
        )?;
        let (r1, c1, r2, c2) = rect;
        if r2 > r1 || c2 > c1 {
            Some(rect)
        } else {
            None
        }
    }

    /// Returns the visual selection bounding box `(r1, c1, r2, c2)` even if it crosses header/body
    /// or covers a single merged span, so selection highlighting always feels responsive.
    pub fn visual_selection_bounds(&self) -> Option<(usize, usize, usize, usize)> {
        let anchor = self.selection_anchor?;
        if anchor == self.active_cell {
            return None;
        }
        let r1 = anchor.0.min(self.active_cell.0);
        let r2 = anchor.0.max(self.active_cell.0);
        let c1 = anchor.1.min(self.active_cell.1);
        let c2 = anchor.1.max(self.active_cell.1);
        Some((r1, c1, r2, c2))
    }

    /// True if the active cell or any cell in the current selection belongs to a merged span.
    pub fn can_unmerge_active(&self) -> bool {
        if let Some((r1, c1, r2, c2)) = self.selected_merge_rect() {
            return self.spans.iter().any(|s| {
                s.is_merged()
                    && s.row <= r2
                    && s.end_row().saturating_sub(1) >= r1
                    && s.col <= c2
                    && s.end_col().saturating_sub(1) >= c1
            });
        }
        let (r, c) = self.active_cell;
        self.spans.iter().any(|s| s.is_merged() && s.contains(r, c))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TabContextMenuState {
    pub tab_index: usize,
    pub position: Point<Pixels>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerPromptKind {
    NewNote,
    NewOkfConcept,
    NewFolder,
    Rename,
}

#[derive(Debug, Clone)]
pub struct ExplorerPromptState {
    pub kind: ExplorerPromptKind,
    pub target_dir: PathBuf,
    pub target_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ExplorerContextMenuState {
    pub path: PathBuf,
    pub is_dir: bool,
    pub position: Point<Pixels>,
}

#[derive(Debug, Clone)]
pub enum LightboxContent {
    Diagram {
        dialect: DiagramDialect,
        source: String,
        content_hash: u64,
    },
    Image {
        alt: String,
        path: PathBuf,
    },
}

pub struct VmdApp {
    pub focus_handle: FocusHandle,
    pub tabs: Vec<DocumentTab>,
    pub active_tab_index: Option<usize>,
    pub secondary_tab_index: Option<usize>,
    pub secondary_mode: ViewMode,
    pub secondary_scroll: ScrollHandle,
    pub active_pane: ActivePane,
    pub dual_sync_scroll: bool,
    last_dual_primary_scroll_y: Option<f32>,
    last_dual_secondary_scroll_y: Option<f32>,
    dual_sync_lock: Option<(ActivePane, Instant)>,
    next_tab_id: u64,

    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub sidebar_scroll: ScrollHandle,
    pub section_workspace_open: bool,
    pub section_bookmarks_open: bool,
    pub section_recent_folders_open: bool,
    pub section_recent_files_open: bool,

    pub explorer: ExplorerTree,
    pub history: HistoryCache,
    pub bookmarks: BookmarkStore,
    pub nav_history: NavigationHistory,
    navigating_history: bool,
    pub diagram_cache: DiagramCache,
    pub reviews: ReviewStore,
    reviews_disk_mtime: Option<SystemTime>,
    workspace_dir_count: Option<usize>,

    pub settings: VmdSettings,
    pub settings_open: bool,
    pub settings_category: SettingsCategory,
    pub settings_scroll: ScrollHandle,
    pub settings_search: Option<Entity<InputState>>,
    settings_search_sub: Option<Subscription>,

    // Command Palette & Quick Open (`Ctrl+Shift+P` / `Ctrl+P`)
    pub palette_mode: Option<PaletteMode>,
    pub palette_input: Option<Entity<InputState>>,
    palette_input_sub: Option<Subscription>,
    pub palette_selected: usize,
    pub palette_scroll: ScrollHandle,
    pub palette_workspace_files: Vec<PathBuf>,

    // In-Viewer Find (`Ctrl+F`)
    pub find_open: bool,
    pub find_input: Option<Entity<InputState>>,
    find_input_sub: Option<Subscription>,
    pub find_matches: Vec<usize>,
    pub find_cursor: usize,

    // Workspace Search & Replace Sidebar (`Ctrl+Shift+F` / `Ctrl+Shift+H`)
    pub workspace_search_input: Option<Entity<InputState>>,
    workspace_search_sub: Option<Subscription>,
    pub workspace_search_hits: Vec<SearchHit>,
    pub workspace_search_total: usize,
    pub workspace_replace_open: bool,
    pub workspace_replace_input: Option<Entity<InputState>>,
    workspace_replace_sub: Option<Subscription>,
    pub workspace_replace_case: bool,
    pub workspace_replace_whole_word: bool,
    pub workspace_replace_plan: crate::workspace::WorkspaceReplacePlan,
    pub workspace_replace_excluded: HashSet<(PathBuf, usize)>,

    // Inline Human Review Annotation Composer
    pub review_draft: Option<ReviewDraftTarget>,
    pub review_input: Option<Entity<InputState>>,
    review_input_sub: Option<Subscription>,

    // Full-window Diagram / Image Lightbox
    pub lightbox: Option<LightboxContent>,

    // Tab Bar Right-Click Context Menu
    pub tab_context_menu: Option<TabContextMenuState>,

    // Explorer File CRUD Inline Prompt & Right-Click Context Menu
    pub explorer_prompt: Option<ExplorerPromptState>,
    pub explorer_prompt_input: Option<Entity<InputState>>,
    explorer_prompt_sub: Option<Subscription>,
    pub explorer_context_menu: Option<ExplorerContextMenuState>,

    // Obsidian Vault Index, OKF Bundle Metadata, Backlinks, Unlinked Mentions, Hierarchical Tags & Note Creation
    pub vault_index: Option<VaultIndex>,
    pub okf_bundle: Option<crate::dialects::okf::OkfBundleInfo>,
    pub vault_query_index: Option<crate::query::VaultQueryIndex>,
    pub health_dashboard_open: bool,
    pub health_filter_tab: HealthFilterTab,
    pub health_scroll: ScrollHandle,
    pub active_backlinks: Vec<BacklinkEntry>,
    pub active_unlinked_mentions: Vec<UnlinkedMention>,
    pub vault_tags: Vec<VaultTagRow>,
    pub expanded_tags: HashSet<String>,
    pub completion_snapshot: Arc<RwLock<CompletionSnapshot>>,
    pub pending_create_note: Option<(String, PathBuf)>,

    // Interactive YAML Properties Composer
    pub frontmatter_add_open: bool,
    pub frontmatter_add_input: Option<Entity<InputState>>,
    frontmatter_add_sub: Option<Subscription>,
    pub frontmatter_edit_key: Option<String>,
    pub frontmatter_edit_input: Option<Entity<InputState>>,
    frontmatter_edit_sub: Option<Subscription>,

    // Global Hotkey Settings Editor
    pub global_shortcut_editing: bool,
    pub global_shortcut_input: Option<Entity<InputState>>,
    global_shortcut_sub: Option<Subscription>,
    pub global_shortcut_error: Option<String>,

    // Spell & Grammar Checking State
    pub user_dictionary: Arc<RwLock<UserDictionary>>,
    pub writing_ignored_words: HashSet<String>,
    pub writing_popover_open: bool,
    pub languagetool_url_editing: bool,
    pub languagetool_url_input: Option<Entity<InputState>>,
    languagetool_url_sub: Option<Subscription>,

    // Interactive GPU Vault Graph View (Milestone 5)
    pub graph_open: bool,
    pub vault_graph: Option<VaultGraphLayout>,

    // Git Status & Rendered Rich Markdown Diff Mode
    pub git_info: Option<crate::git::WorkspaceGitInfo>,
    pub diff_view_open: bool,
    pub diff_baseline: crate::git::DiffBaseline,
    pub diff_base_content: Option<String>,
    pub diff_recent_commits: Vec<crate::git::GitCommitSummary>,
    pub diff_changes_only: bool,
    pub diff_loading: bool,
    pub diff_error: Option<String>,
    pub diff_scroll: ScrollHandle,
    /// Per-table sort state keyed by `(tab.id, block_idx) -> (column_index, ascending)`.
    pub table_sorts: HashMap<(u64, usize), (usize, bool)>,
    /// Floating 10×8 hover-grid table size picker modal (`Alt+Shift+T`).
    pub table_picker_open: bool,
    pub table_picker_hover: (usize, usize),
    /// Active visual inline spreadsheet-style table editor in View mode.
    pub inline_table_editor: Option<InlineTableEditorState>,
    pub graph_scope: GraphScope,
    pub graph_hide_orphans: bool,
    pub graph_hide_indexes: bool,
    pub graph_type_filter: Option<String>,
    pub graph_zoom: f32,
    pub graph_pan: (f32, f32),
    pub graph_drag_start: Option<(Point<Pixels>, (f32, f32))>,
    pub graph_hovered_node: Option<usize>,
    pub graph_filter_input: Option<Entity<InputState>>,
    graph_filter_sub: Option<Subscription>,

    // VS Code-style Auto-Updater State
    pub update_state: UpdateState,
    _update_scheduler_task: Option<Task<()>>,
    pub explorer_context_menu_enabled: bool,

    // Sidecar Runtime State
    pub dark_mode: bool,
    pub zen_mode: bool,
    zen_entered_fullscreen: bool,
    zen_prev_sidebar_open: bool,
    pub slide_mode: bool,
    pub slide_index: usize,
    pub slide_jumper_open: bool,
    pub slide_scroll: ScrollHandle,
    slide_entered_fullscreen: bool,
    slide_prev_sidebar_open: bool,
    pub theme_picker_open: bool,
    pub shortcuts_help_open: bool,
    pub auto_save: bool,
    pub follow_agent: bool,
    pub always_on_top: bool,
    autosave_generation: u64,
    autosave_task: Option<Task<()>>,
    _disk_watch_task: Option<Task<()>>,
    _ipc_poll_task: Option<Task<()>>,
    pub status_message: Option<String>,
    last_synced_editor_scroll_y: Option<f32>,
    last_synced_viewer_scroll_y: Option<f32>,
    last_synced_editor_cursor_line: Option<u32>,
    split_sync_lock: Option<(SplitSyncSource, Instant)>,
    smooth_scroll_tab_id: Option<u64>,
    smooth_scroll_target_y: Option<f32>,
    smooth_scroll_last_y: Option<f32>,
    smooth_scroll_task: Option<Task<()>>,
}

const BUILTIN_SHOWCASE: &str = include_str!("../examples/showcase.md");

impl VmdApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gui_opts: crate::cli::GuiLaunchOptions,
        mut settings: VmdSettings,
        session: SessionState,
        ipc_rx: Option<Receiver<IncomingIpcCommand>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let history = HistoryCache::load();
        let bookmarks = BookmarkStore::load();
        let reviews = ReviewStore::load();
        let reviews_disk_mtime = ReviewStore::storage_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());

        let saved_sidebar_tab = match session.sidebar_tab {
            SavedSidebarTab::Explorer => SidebarTab::Explorer,
            SavedSidebarTab::Outline => SidebarTab::Outline,
            SavedSidebarTab::Search => SidebarTab::Search,
            SavedSidebarTab::TasksAndReview => SidebarTab::TasksAndReview,
        };

        if let Some(follow) = gui_opts.follow_agent {
            settings.follow_agent = follow;
        }
        if let Some(pin) = gui_opts.always_on_top {
            settings.always_on_top = pin;
        }

        let mut explorer = ExplorerTree::new_lazy(None);
        explorer.markdown_only = settings.explorer_markdown_only;
        if let Some(dark) = gui_opts.dark_mode
            && dark != settings.app_theme.is_dark()
        {
            settings.app_theme = if dark {
                AppTheme::DarkPlus
            } else {
                AppTheme::LightPlus
            };
            settings.dark_mode = dark;
        }
        let effective_dark = settings.app_theme.is_dark();
        let initial_file_mode = gui_opts.mode.unwrap_or(settings.default_open_mode);
        let should_restore = !gui_opts.no_restore && settings.restore_session;
        let auto_save = settings.auto_save;
        let follow_agent = settings.follow_agent;
        let always_on_top = settings.always_on_top;

        let mut app = Self {
            focus_handle,
            tabs: Vec::new(),
            active_tab_index: None,
            secondary_tab_index: None,
            secondary_mode: ViewMode::View,
            secondary_scroll: ScrollHandle::new(),
            active_pane: ActivePane::Primary,
            dual_sync_scroll: false,
            last_dual_primary_scroll_y: None,
            last_dual_secondary_scroll_y: None,
            dual_sync_lock: None,
            next_tab_id: 1,
            sidebar_open: false,
            sidebar_tab: saved_sidebar_tab,
            sidebar_scroll: ScrollHandle::new(),
            section_workspace_open: true,
            section_bookmarks_open: true,
            section_recent_folders_open: true,
            section_recent_files_open: true,
            explorer,
            history,
            bookmarks,
            nav_history: NavigationHistory::default(),
            navigating_history: false,
            diagram_cache: DiagramCache::default(),
            reviews,
            reviews_disk_mtime,
            workspace_dir_count: None,
            settings,
            settings_open: false,
            settings_category: SettingsCategory::CommonlyUsed,
            settings_scroll: ScrollHandle::new(),
            settings_search: None,
            settings_search_sub: None,
            palette_mode: None,
            palette_input: None,
            palette_input_sub: None,
            palette_selected: 0,
            palette_scroll: ScrollHandle::new(),
            palette_workspace_files: Vec::new(),
            find_open: false,
            find_input: None,
            find_input_sub: None,
            find_matches: Vec::new(),
            find_cursor: 0,
            workspace_search_input: None,
            workspace_search_sub: None,
            workspace_search_hits: Vec::new(),
            workspace_search_total: 0,
            workspace_replace_open: false,
            workspace_replace_input: None,
            workspace_replace_sub: None,
            workspace_replace_case: false,
            workspace_replace_whole_word: false,
            workspace_replace_plan: crate::workspace::WorkspaceReplacePlan::default(),
            workspace_replace_excluded: HashSet::new(),
            review_draft: None,
            review_input: None,
            review_input_sub: None,
            lightbox: None,
            tab_context_menu: None,
            explorer_prompt: None,
            explorer_prompt_input: None,
            explorer_prompt_sub: None,
            explorer_context_menu: None,
            vault_index: None,
            okf_bundle: None,
            vault_query_index: None,
            health_dashboard_open: false,
            health_filter_tab: HealthFilterTab::All,
            health_scroll: ScrollHandle::new(),
            active_backlinks: Vec::new(),
            active_unlinked_mentions: Vec::new(),
            vault_tags: Vec::new(),
            expanded_tags: HashSet::new(),
            completion_snapshot: Arc::new(RwLock::new(CompletionSnapshot::default())),
            pending_create_note: None,
            frontmatter_add_open: false,
            frontmatter_add_input: None,
            frontmatter_add_sub: None,
            frontmatter_edit_key: None,
            frontmatter_edit_input: None,
            frontmatter_edit_sub: None,
            global_shortcut_editing: false,
            global_shortcut_input: None,
            global_shortcut_sub: None,
            global_shortcut_error: None,
            user_dictionary: Arc::new(RwLock::new(UserDictionary::load())),
            writing_ignored_words: HashSet::new(),
            writing_popover_open: false,
            languagetool_url_editing: false,
            languagetool_url_input: None,
            languagetool_url_sub: None,
            graph_open: false,
            vault_graph: None,
            git_info: None,
            diff_view_open: false,
            diff_baseline: crate::git::DiffBaseline::head(),
            diff_base_content: None,
            diff_recent_commits: Vec::new(),
            diff_changes_only: false,
            diff_loading: false,
            diff_error: None,
            diff_scroll: ScrollHandle::new(),
            table_sorts: HashMap::new(),
            table_picker_open: false,
            table_picker_hover: (3, 3),
            inline_table_editor: None,
            graph_scope: GraphScope::Global,
            graph_hide_orphans: false,
            graph_hide_indexes: false,
            graph_type_filter: None,
            graph_zoom: 1.0,
            graph_pan: (0.0, 0.0),
            graph_drag_start: None,
            graph_hovered_node: None,
            graph_filter_input: None,
            graph_filter_sub: None,
            update_state: UpdateState::Idle,
            _update_scheduler_task: None,
            explorer_context_menu_enabled: false,
            dark_mode: effective_dark,
            zen_mode: false,
            zen_entered_fullscreen: false,
            zen_prev_sidebar_open: false,
            slide_mode: false,
            slide_index: 0,
            slide_jumper_open: false,
            slide_scroll: ScrollHandle::new(),
            slide_entered_fullscreen: false,
            slide_prev_sidebar_open: false,
            theme_picker_open: false,
            shortcuts_help_open: false,
            auto_save,
            follow_agent,
            always_on_top,
            autosave_generation: 0,
            autosave_task: None,
            _disk_watch_task: None,
            _ipc_poll_task: None,
            status_message: None,
            last_synced_editor_scroll_y: None,
            last_synced_viewer_scroll_y: None,
            last_synced_editor_cursor_line: None,
            split_sync_lock: None,
            smooth_scroll_tab_id: None,
            smooth_scroll_target_y: None,
            smooth_scroll_last_y: None,
            smooth_scroll_task: None,
        };

        match gui_opts.target {
            LaunchTarget::Files(paths) => {
                app.sidebar_open = gui_opts.sidebar_open.unwrap_or(false);
                let mut first_parent: Option<PathBuf> = None;
                for path in paths {
                    let norm = normalize_path(&path);
                    if first_parent.is_none() {
                        first_parent = if app.settings.dialect_okf {
                            crate::dialects::okf::find_okf_bundle_root(&norm)
                                .or_else(|| norm.parent().map(Path::to_path_buf))
                        } else {
                            norm.parent().map(Path::to_path_buf)
                        };
                    }
                    app.open_file_fast(norm, initial_file_mode, true, cx);
                }
                if let Some(parent) = first_parent {
                    let md_only = app.explorer.markdown_only;
                    app.explorer = ExplorerTree::new_lazy(Some(parent));
                    app.explorer.markdown_only = md_only;
                    if app.sidebar_open {
                        app.explorer.ensure_loaded();
                    }
                }
                if matches!(initial_file_mode, ViewMode::Edit | ViewMode::Split) {
                    app.ensure_active_editor_subscribed(window, cx);
                }
                app.persist_history_async(cx);
                app.persist_session_async(Some(window), cx);
            }
            LaunchTarget::Folder(folder) => {
                let norm = normalize_path(&folder);
                app.sidebar_open = gui_opts.sidebar_open.unwrap_or(true);
                app.explorer.set_root(norm.clone(), app.sidebar_open);
                app.history.record_folder(&norm);

                let is_okf = app.settings.dialect_okf
                    && crate::dialects::okf::is_okf_bundle_dir(&norm);
                let candidates: &[&str] = if is_okf {
                    &["index.md", "README.md", "readme.md", "AGENTS.md"]
                } else {
                    &["README.md", "readme.md", "AGENTS.md", "index.md"]
                };
                for candidate in candidates {
                    let p = norm.join(candidate);
                    if p.is_file() {
                        app.open_file_fast(p, initial_file_mode, false, cx);
                        if matches!(initial_file_mode, ViewMode::Edit | ViewMode::Split) {
                            app.ensure_active_editor_subscribed(window, cx);
                        }
                        break;
                    }
                }
                app.persist_history_async(cx);
                app.persist_session_async(Some(window), cx);
            }
            LaunchTarget::Empty => {
                app.sidebar_open = gui_opts.sidebar_open.unwrap_or(session.sidebar_open);
                if let Some(root) = session.workspace_root
                    && root.is_dir()
                {
                    app.explorer.set_root(root, app.sidebar_open);
                } else if let Some(first_folder) = app.history.recent_folders.first().cloned()
                    && first_folder.is_dir()
                {
                    app.explorer.set_root(first_folder, app.sidebar_open);
                }

                if should_restore {
                    let mut restored_active: Option<usize> = None;
                    let mut restored_secondary: Option<usize> = None;
                    for (orig_idx, saved_tab) in session.open_tabs.iter().enumerate() {
                        if saved_tab.path.is_file() {
                            let before_len = app.tabs.len();
                            let tab_mode = gui_opts.mode.unwrap_or(saved_tab.mode);
                            app.open_file_fast(saved_tab.path.clone(), tab_mode, false, cx);
                            if app.tabs.len() > before_len {
                                let new_idx = app.tabs.len() - 1;
                                if session.active_tab_index == Some(orig_idx) {
                                    restored_active = Some(new_idx);
                                }
                                if session.secondary_tab_index == Some(orig_idx) {
                                    restored_secondary = Some(new_idx);
                                }
                            }
                        }
                    }
                    if let Some(idx) = restored_active {
                        app.active_tab_index = Some(idx);
                    }
                    if let Some(sec_idx) = restored_secondary {
                        app.secondary_tab_index = Some(sec_idx);
                        app.secondary_mode = session.secondary_mode;
                        app.dual_sync_scroll = session.dual_sync_scroll;
                    }
                }

                if app.tabs.is_empty() {
                    app.sidebar_open = gui_opts.sidebar_open.unwrap_or(true);
                    if app.sidebar_open {
                        app.explorer.ensure_loaded();
                    }
                } else {
                    if let Some(active) = app.active_tab()
                        && matches!(active.mode, ViewMode::Edit | ViewMode::Split)
                    {
                        app.ensure_active_editor_subscribed(window, cx);
                    }
                    if let Some(sec_idx) = app.secondary_tab_index {
                        if matches!(app.secondary_mode, ViewMode::Edit | ViewMode::Split) {
                            app.ensure_editor_subscribed_for_tab(sec_idx, window, cx);
                        }
                        app.queue_diagrams_for_tab_index(sec_idx, cx);
                    }
                }
            }
        }

        if app.sidebar_open && app.sidebar_tab == SidebarTab::Search {
            app.ensure_workspace_search_input(window, cx);
        }

        if gui_opts.zen_mode == Some(true) {
            app.enter_zen_mode(window, cx);
        }

        // Background-index Vault, OKF bundle metadata, backlinks, and LSP completions on startup
        // (runs off-thread so frame-1 cold-open remains instantaneous).
        app.refresh_vault_and_backlinks(cx);
        app.schedule_writing_check_for_active_tab(140, cx);

        // Apply optional initial section / line jump after initial layout settles
        if let Some(sec_q) = gui_opts.section {
            app.schedule_deferred_jump(Some(sec_q), gui_opts.line, cx);
        } else if let Some(ln) = gui_opts.line {
            app.schedule_deferred_jump(None, Some(ln), cx);
        }

        let initial_hotkey = app.settings.global_shortcut.clone();
        if always_on_top || !initial_hotkey.trim().is_empty() {
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                bg.timer(Duration::from_millis(120)).await;
                if always_on_top {
                    let _ = crate::tray::set_always_on_top(true);
                }
                if !initial_hotkey.trim().is_empty() {
                    let res = crate::tray::set_global_hotkey(&initial_hotkey);
                    let _ = this.update(cx, |app, cx| match res {
                        Ok(_) => {
                            app.global_shortcut_error = None;
                            cx.notify();
                        }
                        Err(err) => {
                            app.global_shortcut_error = Some(err.clone());
                            app.set_status(format!("Global shortcut error: {err}"), cx);
                        }
                    });
                }
            })
            .detach();
        }

        app.queue_diagrams_for_active_tab(cx);
        if gui_opts.open_settings {
            app.toggle_settings(window, cx);
        }

        app.start_disk_watcher(window, cx);
        app.start_auto_update_scheduler(cx);
        if let Some(rx) = ipc_rx {
            app.start_ipc_poller(rx, window, cx);
        }

        window.focus(&app.focus_handle, cx);
        app
    }

    fn schedule_deferred_jump(
        &self,
        section: Option<String>,
        line: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            bg.timer(Duration::from_millis(80)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(sec) = &section {
                    this.scroll_to_heading_query(sec, cx);
                } else if let Some(ln) = line {
                    this.scroll_to_source_line(ln, cx);
                }
            });
        })
        .detach();
    }

    // ========================================================================
    // VS Code-Style Auto-Update (Background Check, SHA-256 Download, Silent Restart)
    // ========================================================================

    fn start_auto_update_scheduler(&mut self, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        self._update_scheduler_task = Some(cx.spawn(async move |this, cx| {
            // Delay initial check by 4s so cold-open rendering has 100% of resources
            bg.timer(Duration::from_secs(4)).await;
            loop {
                let should_check = this
                    .update(cx, |this, cx| {
                        if this.settings.update_mode != UpdateMode::None
                            && !matches!(
                                this.update_state,
                                UpdateState::Checking { .. }
                                    | UpdateState::Downloading { .. }
                                    | UpdateState::ReadyToInstall { .. }
                                    | UpdateState::Applying { .. }
                            )
                        {
                            this.check_for_updates(false, cx);
                        }
                    })
                    .is_ok();
                if !should_check {
                    break;
                }
                // Re-check every 4 hours while running / minimized in system tray
                bg.timer(Duration::from_secs(4 * 3600)).await;
            }
        }));
    }

    pub fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateState::Checking { .. } | UpdateState::Downloading { .. }
        ) {
            return;
        }
        let include_pre = self.settings.update_include_prereleases;
        let mode = self.settings.update_mode;
        self.update_state = UpdateState::Checking { manual };
        if manual {
            self.status_message = Some("Checking GitHub Releases for updates…".to_string());
        }
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let cur_ver = env!("CARGO_PKG_VERSION");
            let check_res = bg
                .spawn(async move { check_for_updates_blocking(cur_ver, include_pre) })
                .await;

            let _ = this.update(cx, |this, cx| match check_res {
                Ok(None) => {
                    this.update_state = UpdateState::UpToDate {
                        version: cur_ver.to_string(),
                    };
                    if manual {
                        this.status_message =
                            Some(format!("VMD v{cur_ver} is up to date"));
                    }
                    cx.notify();
                }
                Ok(Some(info)) => {
                    if manual || mode == UpdateMode::Default {
                        this.start_downloading_update(info, cx);
                    } else {
                        let ver = info.version.clone();
                        this.update_state = UpdateState::Available { info };
                        this.status_message =
                            Some(format!("Update available: VMD v{ver}"));
                        cx.notify();
                    }
                }
                Err(err) => {
                    if manual {
                        this.update_state = UpdateState::Error {
                            message: err.clone(),
                        };
                        this.status_message = Some(format!("Update check failed: {err}"));
                    } else {
                        this.update_state = UpdateState::Idle;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn start_downloading_update(&mut self, info: ReleaseUpdateInfo, cx: &mut Context<Self>) {
        let ver = info.version.clone();
        self.update_state = UpdateState::Downloading { info: info.clone() };
        self.status_message = Some(format!("Downloading VMD v{ver} update…"));
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let info_for_dl = info.clone();
            let dl_res = bg
                .spawn(async move { download_and_verify_update_blocking(&info_for_dl) })
                .await;

            let _ = this.update(cx, |this, cx| match dl_res {
                Ok(installer_path) => {
                    let ver = info.version.clone();
                    this.update_state = UpdateState::ReadyToInstall {
                        info,
                        installer_path,
                    };
                    this.status_message = Some(format!(
                        "VMD v{ver} downloaded & SHA-256 verified — click Restart to Update"
                    ));
                    cx.notify();
                }
                Err(err) => {
                    this.update_state = UpdateState::Error {
                        message: err.clone(),
                    };
                    this.status_message = Some(format!("Update download failed: {err}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn handle_update_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.update_state.clone() {
            UpdateState::Available { info } => {
                self.start_downloading_update(info, cx);
            }
            UpdateState::ReadyToInstall {
                info,
                installer_path,
            } => {
                self.restart_to_apply_update(&info.version, &installer_path, window, cx);
            }
            UpdateState::Checking { .. } | UpdateState::Downloading { .. } => {}
            _ => {
                self.check_for_updates(true, cx);
            }
        }
    }

    pub fn restart_to_apply_update(
        &mut self,
        version: &str,
        installer_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush_autosave_sync();
        self.save_session_sync(Some(window));
        match spawn_silent_update_and_relaunch(installer_path, true) {
            Ok(()) => {
                self.update_state = UpdateState::Applying {
                    version: version.to_string(),
                };
                crate::tray::shutdown_tray();
                cx.quit();
            }
            Err(err) => {
                self.update_state = UpdateState::Error {
                    message: err.clone(),
                };
                self.set_status(format!("Failed to apply update: {err}"), cx);
            }
        }
    }

    pub fn open_release_notes(&mut self, cx: &mut Context<Self>) {
        let url = match &self.update_state {
            UpdateState::Available { info }
            | UpdateState::Downloading { info }
            | UpdateState::ReadyToInstall { info, .. } => info.html_url.as_str(),
            _ => GITHUB_RELEASES_PAGE,
        };
        open_external_uri(url);
        self.set_status("Opened VMD Release Notes in browser", cx);
    }

    // ========================================================================
    // Live Disk Watcher & Single-Instance Sidecar IPC Poller
    // ========================================================================

    fn start_disk_watcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        self._disk_watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                bg.timer(Duration::from_millis(380)).await;
                let keep_going = this.update_in(cx, |this, window, cx| {
                    this.poll_external_disk_changes(window, cx);
                });
                if keep_going.is_err() {
                    break;
                }
            }
        }));
    }

    fn poll_external_disk_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 1. Sync external review changes (from `vmd review` CLI or `vmd mcp`)
        if let Some(rev_path) = ReviewStore::storage_path()
            && let Ok(meta) = std::fs::metadata(&rev_path)
            && let Ok(mtime) = meta.modified()
            && self.reviews_disk_mtime != Some(mtime)
        {
            self.reviews_disk_mtime = Some(mtime);
            self.reviews = ReviewStore::load();
            cx.notify();
        }

        if !self.settings.live_watch {
            return;
        }

        // 2. Check open tabs for external writes (e.g. from Antigravity / Claude Code / git)
        let active_idx = self.active_tab_index;
        let mut reloaded_active_last_block: Option<usize> = None;
        let mut reloaded_active_changed_count = 0usize;
        let mut any_ui_change = false;

        for idx in 0..self.tabs.len() {
            let Some(path) = self.tabs[idx].path.clone() else {
                continue;
            };
            let Some(new_stamp) = DiskStamp::for_path(&path) else {
                continue;
            };
            if self.tabs[idx].disk_stamp == Some(new_stamp) {
                continue;
            }
            let Ok(disk_content) = std::fs::read_to_string(&path) else {
                continue;
            };

            if disk_content == self.tabs[idx].content {
                self.tabs[idx].disk_stamp = Some(new_stamp);
                continue;
            }

            if self.tabs[idx].is_dirty() {
                self.tabs[idx].disk_stamp = Some(new_stamp);
                if !self.tabs[idx].disk_conflict {
                    self.tabs[idx].disk_conflict = true;
                    any_ui_change = true;
                }
            } else {
                let opts = self.settings.dialect_options();
                self.tabs[idx].apply_external_disk_content_with_options(
                    disk_content,
                    Some(new_stamp),
                    opts,
                );
                self.tabs[idx].sync_editor_value(window, cx);
                any_ui_change = true;

                if Some(idx) == active_idx {
                    reloaded_active_changed_count = self.tabs[idx].changed_block_indices.len();
                    reloaded_active_last_block =
                        self.tabs[idx].changed_block_indices.last().copied();
                }
            }
        }

        // 3. Auto-refresh Explorer if files were added/removed in workspace root while open
        if self.sidebar_open
            && self.sidebar_tab == SidebarTab::Explorer
            && let Some(root) = &self.explorer.root
            && let Ok(rd) = std::fs::read_dir(root)
        {
            let count = rd.count();
            if self.workspace_dir_count.is_some_and(|prev| prev != count) {
                self.explorer.refresh();
                any_ui_change = true;
            }
            self.workspace_dir_count = Some(count);
        }

        if any_ui_change {
            self.queue_diagrams_for_active_tab(cx);
            if self.find_open {
                self.recompute_find_matches(cx);
            }
            if reloaded_active_changed_count > 0 {
                self.status_message = Some(format!(
                    "Live reloaded · {reloaded_active_changed_count} block(s) updated"
                ));
            }
            if self.follow_agent
                && let Some(block_idx) = reloaded_active_last_block
            {
                self.scroll_viewer_to_block(block_idx, cx);
            }
            cx.notify();
        }
    }

    fn start_ipc_poller(
        &mut self,
        rx: Receiver<IncomingIpcCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bg = cx.background_executor().clone();
        self._ipc_poll_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                bg.timer(Duration::from_millis(50)).await;
                let mut batch = Vec::new();
                while let Ok(cmd) = rx.try_recv() {
                    batch.push(cmd);
                }
                if batch.is_empty() {
                    continue;
                }
                let res = this.update_in(cx, |this, window, cx| {
                    for cmd in batch {
                        let response = this.handle_ipc_request(cmd.request, window, cx);
                        let _ = cmd.reply.send(response);
                    }
                });
                if res.is_err() {
                    break;
                }
            }
        }));
    }

    fn handle_ipc_request(
        &mut self,
        request: IpcRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> IpcResponse {
        match request {
            IpcRequest::Ping => IpcResponse::Pong {
                pid: std::process::id(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            IpcRequest::ReloadReviews => {
                self.reviews = ReviewStore::load();
                self.reviews_disk_mtime = ReviewStore::storage_path()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .and_then(|m| m.modified().ok());
                cx.notify();
                IpcResponse::Ok {
                    message: "Reloaded review store".to_string(),
                }
            }
            IpcRequest::GetStatus => {
                let status = self.build_live_sidecar_status();
                IpcResponse::LiveStatus {
                    state: Box::new(status),
                }
            }
            IpcRequest::Present {
                files,
                folder,
                section,
                line,
                mode,
                dark_mode,
                sidebar_open,
                open_settings,
                follow_agent,
                always_on_top,
                zen_mode,
                focus,
            } => {
                crate::tray::restore_or_focus_window(focus);
                if focus {
                    window.activate_window();
                }

                if let Some(dark) = dark_mode
                    && dark != self.dark_mode
                {
                    let target = if dark {
                        AppTheme::DarkPlus
                    } else {
                        AppTheme::LightPlus
                    };
                    self.select_app_theme(target, window, cx);
                }
                if let Some(sb) = sidebar_open {
                    self.sidebar_open = sb;
                    if sb {
                        self.ensure_explorer_loaded();
                    }
                }
                if let Some(follow) = follow_agent
                    && follow != self.follow_agent
                {
                    self.follow_agent = follow;
                    self.settings.follow_agent = follow;
                    self.persist_settings_async(cx);
                }
                if let Some(pin) = always_on_top
                    && pin != self.always_on_top
                {
                    self.always_on_top = pin;
                    self.settings.always_on_top = pin;
                    crate::tray::set_always_on_top(pin);
                    self.persist_settings_async(cx);
                }

                let opened_folder = folder.is_some();
                if let Some(dir) = folder {
                    self.open_folder_path(dir, cx);
                }
                for f in files {
                    if opened_folder {
                        self.open_file_path(f, window, cx);
                    } else {
                        self.open_standalone_file_path(f, window, cx);
                    }
                    if let Some(m) = mode {
                        self.set_view_mode(m, window, cx);
                    }
                }
                if let Some(m) = mode {
                    self.set_view_mode(m, window, cx);
                }

                if open_settings && !self.settings_open {
                    self.toggle_settings(window, cx);
                }

                if let Some(zen) = zen_mode {
                    if zen {
                        self.enter_zen_mode(window, cx);
                    } else {
                        self.exit_zen_mode(window, cx);
                    }
                }

                if section.is_some() || line.is_some() {
                    if let Some(sec) = &section {
                        self.scroll_to_heading_query(sec, cx);
                    } else if let Some(ln) = line {
                        self.scroll_to_source_line(ln, cx);
                    }
                    self.schedule_deferred_jump(section, line, cx);
                }

                cx.notify();
                IpcResponse::Ok {
                    message: "Presented in running VMD sidecar".to_string(),
                }
            }
        }
    }

    pub fn build_live_sidecar_status(&self) -> LiveSidecarStatus {
        let active_idx = self.active_tab_index;
        let (active_section, scroll_pct) = self
            .active_tab()
            .map(|t| (self.current_viewport_heading(t), Self::tab_scroll_pct(t)))
            .unwrap_or((None, 0));

        let open_tabs: Vec<LiveTabInfo> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(idx, t)| {
                let label = t
                    .path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| t.title.clone());
                let tasks = extract_file_tasks(&label, &t.content, &t.parsed);
                let done = tasks.iter().filter(|x| x.checked).count();
                LiveTabInfo {
                    title: t.title.clone(),
                    path: t.path.as_ref().map(|p| p.to_string_lossy().to_string()),
                    mode: t.mode.label().to_string(),
                    active: Some(idx) == active_idx,
                    dirty: t.is_dirty(),
                    disk_conflict: t.disk_conflict,
                    changed_blocks: t.changed_block_indices.len(),
                    lines: t.parsed.stats.lines,
                    words: t.parsed.stats.words,
                    approx_tokens: approx_tokens(&t.content),
                    tasks_done: done,
                    tasks_todo: tasks.len().saturating_sub(done),
                }
            })
            .collect();

        let open_reviews = self.reviews.open_comments(None);

        LiveSidecarStatus {
            running: true,
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            active_file: self
                .active_tab()
                .and_then(|t| t.path.as_ref())
                .map(|p| p.to_string_lossy().to_string()),
            active_title: self.active_tab().map(|t| t.title.clone()),
            active_mode: self.active_tab().map(|t| t.mode.label().to_string()),
            active_section,
            approx_scroll_pct: scroll_pct,
            follow_agent: self.follow_agent,
            always_on_top: self.always_on_top,
            workspace_root: self
                .explorer
                .root
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            open_tabs,
            open_reviews_count: open_reviews.len(),
            open_reviews,
        }
    }

    pub fn current_viewport_heading(&self, tab: &DocumentTab) -> Option<String> {
        if tab.parsed.headings.is_empty() {
            return None;
        }
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        let cur_y = f32::from(tab.viewer_scroll.offset().y).abs();
        let ratio = if max_y > 1.0 {
            (cur_y / max_y).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let approx_block = ((tab.parsed.blocks.len() as f32) * ratio).round() as usize;
        tab.parsed
            .headings
            .iter()
            .rfind(|h| h.block_index <= approx_block)
            .or_else(|| tab.parsed.headings.first())
            .map(|h| h.text.clone())
    }

    fn tab_scroll_pct(tab: &DocumentTab) -> u8 {
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        if max_y <= 1.0 {
            return 0;
        }
        let cur_y = f32::from(tab.viewer_scroll.offset().y).abs();
        ((cur_y / max_y).clamp(0.0, 1.0) * 100.0).round() as u8
    }

    // ========================================================================
    // Tab & File Management
    // ========================================================================

    pub fn active_tab(&self) -> Option<&DocumentTab> {
        self.active_tab_index.and_then(|i| self.tabs.get(i))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut DocumentTab> {
        self.active_tab_index.and_then(|i| self.tabs.get_mut(i))
    }

    fn open_file_fast(
        &mut self,
        path: PathBuf,
        mode: ViewMode,
        record_recent: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.path.as_ref().is_some_and(|p| paths_equal(p, &path)))
        {
            self.active_tab_index = Some(existing_idx);
            if record_recent {
                self.history.record_file(&path);
            }
            self.queue_diagrams_for_active_tab(cx);
            return;
        }

        let content = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                self.status_message = Some(format!("Failed to read {}: {err}", path.display()));
                return;
            }
        };

        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let opts = self.settings.dialect_options();
        let mut tab = DocumentTab::from_content_with_options(
            id,
            Some(path.clone()),
            content,
            mode,
            opts,
        );
        tab.frontmatter_expanded = if tab.is_okf_page(self.settings.dialect_okf) {
            false
        } else {
            self.settings.frontmatter_expanded
        };
        self.tabs.push(tab);
        self.active_tab_index = Some(self.tabs.len() - 1);
        if record_recent {
            self.history.record_file(&path);
        }
        self.schedule_writing_check_for_active_tab(100, cx);
    }

    /// Opens a file reached by navigating within a folder/workspace (Explorer tree, links,
    /// wikilinks, search, backlinks, graph, back/forward). Does not add it to `recent_files`.
    pub fn open_file_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file_path_inner(path, false, window, cx);
    }

    /// Opens a standalone file chosen directly (Open File dialog, CLI/Explorer launch,
    /// Recent Files list). Records it in `recent_files` without adding its parent folder.
    pub fn open_standalone_file_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_file_path_inner(path, true, window, cx);
    }

    fn open_file_path_inner(
        &mut self,
        path: PathBuf,
        record_recent: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let norm = normalize_path(&path);
        let default_mode = self.settings.default_open_mode;
        self.open_file_fast(norm.clone(), default_mode, record_recent, cx);
        if !self.navigating_history {
            self.nav_history.push(norm.clone(), None);
        }
        self.settings_open = false;
        self.graph_open = false;
        self.palette_mode = None;
        self.review_draft = None;
        if matches!(default_mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_active_editor_subscribed(window, cx);
        }
        if self.explorer.root.is_none()
            && let Some(parent) = norm.parent()
        {
            self.explorer.set_root(parent.to_path_buf(), self.sidebar_open);
        } else if self.sidebar_open {
            self.explorer.reveal_path(&norm);
        }
        if self.find_open {
            self.recompute_find_matches(cx);
        }
        if record_recent {
            self.persist_history_async(cx);
        }
        self.persist_session_async(Some(window), cx);
        self.queue_diagrams_for_active_tab(cx);
        self.refresh_vault_and_backlinks(cx);
        self.status_message = None;
        cx.notify();
    }

    /// Opens an explicitly selected top-level folder and caches it in `recent_folders`.
    pub fn open_folder_path(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.open_folder_path_inner(folder, true, cx);
    }

    /// Navigates into a folder from inside an already-open document/workspace without
    /// caching the navigated folder in `recent_folders`.
    fn navigate_to_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.open_folder_path_inner(folder, false, cx);
    }

    fn open_folder_path_inner(
        &mut self,
        folder: PathBuf,
        record_in_history: bool,
        cx: &mut Context<Self>,
    ) {
        let norm = normalize_path(&folder);
        self.settings_open = false;
        self.tab_context_menu = None;
        self.explorer.set_root(norm.clone(), true);
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Explorer;
        if record_in_history {
            self.history.record_folder(&norm);
        }

        // If this is an OKF bundle and no open tab already belongs to it, auto-open root `index.md`
        // so the user lands directly on the clickable bundle entry point.
        if self.settings.dialect_okf && crate::dialects::okf::is_okf_bundle_dir(&norm) {
            let has_bundle_tab = self
                .tabs
                .iter()
                .filter_map(|t| t.path.as_ref())
                .any(|p| p.starts_with(&norm));
            let root_index = norm.join("index.md");
            if !has_bundle_tab && root_index.is_file() {
                self.open_file_fast(root_index, self.settings.default_open_mode, false, cx);
                self.queue_diagrams_for_active_tab(cx);
            }
        }

        if record_in_history {
            self.persist_history_async(cx);
        }
        self.persist_session_async(None, cx);
        self.refresh_vault_and_backlinks(cx);
        self.status_message = None;
        cx.notify();
    }

    pub fn open_builtin_showcase(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let opts = self.settings.dialect_options();
        let mut tab = DocumentTab::from_content_with_options(
            id,
            None,
            BUILTIN_SHOWCASE.to_string(),
            ViewMode::View,
            opts,
        );
        tab.title = "VMD-Showcase.md".to_string();
        self.tabs.push(tab);
        self.active_tab_index = Some(self.tabs.len() - 1);
        self.queue_diagrams_for_active_tab(cx);
        cx.notify();
    }

    pub fn new_untitled_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let starter = "# Untitled\n\nStart writing Markdown here...\n".to_string();
        let opts = self.settings.dialect_options();
        let tab = DocumentTab::from_content_with_options(id, None, starter, ViewMode::Split, opts);
        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.active_tab_index = Some(idx);
        self.settings_open = false;
        self.ensure_active_editor_subscribed(window, cx);
        cx.notify();
    }

    pub fn select_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if idx < self.tabs.len() {
            self.settings_open = false;
            self.graph_open = false;
            self.review_draft = None;
            self.frontmatter_add_open = false;
            self.frontmatter_add_input = None;
            self.frontmatter_add_sub = None;
            self.frontmatter_edit_key = None;
            self.frontmatter_edit_input = None;
            self.frontmatter_edit_sub = None;
            self.active_tab_index = Some(idx);
            self.reset_split_sync_state();
            self.cancel_smooth_scroll();
            if !self.navigating_history
                && let Some(p) = self.tabs.get(idx).and_then(|t| t.path.clone())
            {
                self.nav_history.push(p, None);
            }
            let needs_editor = self
                .tabs
                .get(idx)
                .is_some_and(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split));
            if needs_editor {
                self.ensure_active_editor_subscribed(window, cx);
            }
            if self.find_open {
                self.recompute_find_matches(cx);
            }
            self.queue_diagrams_for_active_tab(cx);
            self.refresh_vault_and_backlinks(cx);
            self.schedule_writing_check_for_active_tab(60, cx);
            self.persist_session_async(Some(window), cx);
            cx.notify();
        }
    }

    pub fn open_tab_context_menu(
        &mut self,
        tab_index: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        if tab_index < self.tabs.len() {
            self.tab_context_menu = Some(TabContextMenuState {
                tab_index,
                position,
            });
            cx.notify();
        }
    }

    pub fn close_tab_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.tab_context_menu.take().is_some() {
            cx.notify();
        }
    }

    // ========================================================================
    // Explorer Vault CRUD (New Note/Folder, Rename + Link Update, Duplicate, Trash)
    // ========================================================================

    pub fn open_explorer_context_menu(
        &mut self,
        path: PathBuf,
        is_dir: bool,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.tab_context_menu = None;
        self.explorer_context_menu = Some(ExplorerContextMenuState {
            path,
            is_dir,
            position,
        });
        cx.notify();
    }

    pub fn close_explorer_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.explorer_context_menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn default_vault_dir(&self) -> Option<PathBuf> {
        self.explorer.root.clone().or_else(|| {
            self.active_tab()
                .and_then(|t| t.path.as_ref())
                .and_then(|p| p.parent())
                .map(Path::to_path_buf)
        })
    }

    pub fn start_explorer_prompt(
        &mut self,
        kind: ExplorerPromptKind,
        target_dir: PathBuf,
        target_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        self.tab_context_menu = None;
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Explorer;
        self.section_workspace_open = true;
        self.ensure_explorer_loaded();

        let placeholder = match kind {
            ExplorerPromptKind::NewNote => "note-name.md (Enter to create)…",
            ExplorerPromptKind::NewOkfConcept => "Title | Type (e.g. Payment Router | System)…",
            ExplorerPromptKind::NewFolder => "folder-name (Enter to create)…",
            ExplorerPromptKind::Rename => "New name (Enter to rename & update links)…",
        };
        let initial_value = if kind == ExplorerPromptKind::Rename {
            target_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };

        let input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(placeholder);
            if !initial_value.is_empty() {
                st.set_value(initial_value, window, cx);
            }
            st
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_explorer_prompt(window, cx);
            }
        });
        input.update(cx, |st, cx| st.focus(window, cx));

        self.explorer_prompt = Some(ExplorerPromptState {
            kind,
            target_dir,
            target_path,
        });
        self.explorer_prompt_input = Some(input);
        self.explorer_prompt_sub = Some(sub);
        cx.notify();
    }

    pub fn cancel_explorer_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.explorer_prompt = None;
        self.explorer_prompt_input = None;
        self.explorer_prompt_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn submit_explorer_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.explorer_prompt.take() else {
            return;
        };
        let value = self
            .explorer_prompt_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.explorer_prompt_input = None;
        self.explorer_prompt_sub = None;
        window.focus(&self.focus_handle, cx);

        if value.is_empty() {
            cx.notify();
            return;
        }

        match prompt.kind {
            ExplorerPromptKind::NewNote => {
                match crate::vault_ops::create_note(&prompt.target_dir, &value) {
                    Ok(created) => {
                        self.explorer.refresh();
                        self.explorer.reveal_path(&created);
                        self.open_file_path(created.clone(), window, cx);
                        self.set_view_mode(ViewMode::Split, window, cx);
                        self.set_status(
                            format!(
                                "Created note {}",
                                created
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ),
                            cx,
                        );
                    }
                    Err(err) => self.set_status(err, cx),
                }
            }
            ExplorerPromptKind::NewOkfConcept => {
                let bundle_root = self
                    .okf_bundle
                    .as_ref()
                    .map(|b| b.root.clone())
                    .or_else(|| self.explorer.root.clone())
                    .unwrap_or_else(|| prompt.target_dir.clone());
                let (title_part, explicit_type) = match value.split_once('|') {
                    Some((t, ty)) => (t.trim(), Some(ty.trim())),
                    None => (value.trim(), None),
                };
                let folder_rel = prompt
                    .target_dir
                    .strip_prefix(&bundle_root)
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let default_area = if folder_rel.is_empty() {
                    if bundle_root.join("concepts").is_dir() {
                        "concepts".to_string()
                    } else {
                        String::new()
                    }
                } else {
                    folder_rel
                };
                let inferred_type = explicit_type.filter(|s| !s.is_empty()).unwrap_or_else(|| {
                    match default_area.to_ascii_lowercase().as_str() {
                        "systems" => "System",
                        "processes" => "Process",
                        "data" => "Data",
                        _ => "Concept",
                    }
                });
                match crate::dialects::okf::create_okf_concept_file(
                    &bundle_root,
                    &default_area,
                    title_part,
                    inferred_type,
                    "",
                    true,
                ) {
                    Ok(created) => {
                        self.explorer.refresh();
                        self.explorer.reveal_path(&created);
                        self.open_file_path(created.clone(), window, cx);
                        self.set_view_mode(ViewMode::Split, window, cx);
                        self.refresh_vault_and_backlinks(cx);
                        self.set_status(
                            format!(
                                "Created OKF {inferred_type} concept {}",
                                created
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ),
                            cx,
                        );
                    }
                    Err(err) => self.set_status(err, cx),
                }
            }
            ExplorerPromptKind::NewFolder => {
                match crate::vault_ops::create_folder(&prompt.target_dir, &value) {
                    Ok(created) => {
                        self.explorer.refresh();
                        self.explorer.reveal_path(&created);
                        self.set_status(
                            format!(
                                "Created folder {}",
                                created
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ),
                            cx,
                        );
                    }
                    Err(err) => self.set_status(err, cx),
                }
            }
            ExplorerPromptKind::Rename => {
                let Some(old_path) = prompt.target_path else {
                    cx.notify();
                    return;
                };
                match crate::vault_ops::resolve_sibling_rename(&old_path, &value).and_then(
                    |new_path| {
                        crate::vault_ops::rename_with_link_update(
                            self.explorer.root.as_deref(),
                            &old_path,
                            &new_path,
                            true,
                        )
                    },
                ) {
                    Ok(report) => {
                        self.sync_tabs_after_rename(&report, window, cx);
                        self.explorer.refresh();
                        self.explorer.reveal_path(&report.new_path);
                        self.refresh_vault_and_backlinks(cx);
                        self.persist_history_async(cx);
                        self.persist_session_async(Some(window), cx);

                        let new_name = report
                            .new_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| report.new_path.to_string_lossy().to_string());
                        if report.links_updated > 0 {
                            self.set_status(
                                format!(
                                    "Renamed to {new_name} · updated {} link(s) across {} file(s)",
                                    report.links_updated,
                                    report.updated_files.len()
                                ),
                                cx,
                            );
                        } else {
                            self.set_status(format!("Renamed to {new_name}"), cx);
                        }
                    }
                    Err(err) => self.set_status(err, cx),
                }
            }
        }
    }

    fn sync_tabs_after_rename(
        &mut self,
        report: &crate::vault_ops::RenameReport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old_p = &report.old_path;
        let new_p = &report.new_path;
        let is_dir_rename = new_p.is_dir();

        for tab in &mut self.tabs {
            let Some(tab_path) = tab.path.clone() else {
                continue;
            };
            if paths_equal(&tab_path, old_p) {
                tab.path = Some(new_p.clone());
                tab.title = new_p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| new_p.to_string_lossy().to_string());
                tab.disk_stamp = DiskStamp::for_path(new_p);
            } else if is_dir_rename
                && let Ok(rel) = tab_path.strip_prefix(old_p)
            {
                let remapped = normalize_path(&new_p.join(rel));
                tab.path = Some(remapped.clone());
                tab.disk_stamp = DiskStamp::for_path(&remapped);
            }
        }

        // Reload any clean open tabs whose links were rewritten on disk.
        for tab in &mut self.tabs {
            let Some(tab_path) = tab.path.clone() else {
                continue;
            };
            if !tab.is_dirty()
                && report
                    .updated_files
                    .iter()
                    .any(|u| paths_equal(u, &tab_path))
                && let Ok(fresh) = std::fs::read_to_string(&tab_path)
            {
                let stamp = DiskStamp::for_path(&tab_path);
                tab.apply_external_disk_content(fresh, stamp);
                tab.sync_editor_value(window, cx);
            }
        }

        self.history.remap_path(old_p, new_p, is_dir_rename);
        self.bookmarks.remap_path(old_p, new_p, is_dir_rename);
        self.nav_history.remap_path(old_p, new_p, is_dir_rename);
        self.persist_bookmarks_async(cx);
        self.queue_diagrams_for_active_tab(cx);
    }

    pub fn duplicate_explorer_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        match crate::vault_ops::duplicate_file(&path) {
            Ok(dup) => {
                self.explorer.refresh();
                self.explorer.reveal_path(&dup);
                if crate::state::explorer::is_markdown_path(&dup) {
                    self.open_file_path(dup.clone(), window, cx);
                }
                self.set_status(
                    format!(
                        "Duplicated as {}",
                        dup.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ),
                    cx,
                );
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn delete_explorer_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        let is_dir = path.is_dir();
        let display_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());

        match crate::vault_ops::move_to_trash(&path) {
            Ok(()) => {
                let norm = normalize_path(&path);
                // Close clean open tabs pointing at the deleted file or inside the deleted folder.
                let keep_mask: Vec<bool> = self
                    .tabs
                    .iter()
                    .map(|t| {
                        let Some(tp) = &t.path else {
                            return true;
                        };
                        let affected = paths_equal(tp, &norm)
                            || (is_dir && tp.starts_with(&norm));
                        !affected || t.is_dirty()
                    })
                    .collect();
                let next_active =
                    recompute_active_index_after_filter(&keep_mask, self.active_tab_index);
                let mut iter = keep_mask.into_iter();
                self.tabs.retain(|_| iter.next().unwrap_or(true));
                self.active_tab_index = next_active;

                if is_dir {
                    self.history.remove_folder(&norm);
                } else {
                    self.history.remove_file(&norm);
                }
                self.bookmarks.remove(&norm);
                self.nav_history.remove_path(&norm, is_dir);
                self.persist_bookmarks_async(cx);
                self.explorer.refresh();
                self.refresh_vault_and_backlinks(cx);
                self.persist_history_async(cx);
                self.persist_session_async(Some(window), cx);
                self.set_status(format!("Moved {display_name} to Recycle Bin"), cx);
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn copy_explorer_path(&mut self, path: &Path, relative: bool, cx: &mut Context<Self>) {
        self.explorer_context_menu = None;
        let text = if relative {
            if let Some(root) = &self.explorer.root
                && let Ok(rel) = path.strip_prefix(root)
            {
                rel.to_string_lossy().replace('\\', "/")
            } else {
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string())
            }
        } else {
            path.to_string_lossy().to_string()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.set_status(
            if relative {
                format!("Copied relative path: {text}")
            } else {
                format!("Copied path: {text}")
            },
            cx,
        );
    }

    pub fn copy_explorer_wikilink(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.explorer_context_menu = None;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let link = format!("[[{stem}]]");
        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        self.set_status(format!("Copied wikilink {link}"), cx);
    }

    pub fn copy_explorer_okf_link(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.explorer_context_menu = None;
        let root = self
            .okf_bundle
            .as_ref()
            .map(|b| b.root.clone())
            .or_else(|| crate::dialects::okf::find_okf_bundle_root(path))
            .or_else(|| self.explorer.root.clone());
        let title = std::fs::read_to_string(path).ok().and_then(|src| {
            let doc = crate::markdown::parse_markdown(&src);
            doc.frontmatter
                .as_ref()
                .and_then(crate::dialects::okf::frontmatter_title)
        });
        let link = root
            .as_deref()
            .and_then(|r| crate::dialects::okf::format_okf_markdown_link(r, path, title.as_deref()))
            .unwrap_or_else(|| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                format!("[{name}](/{name})")
            });
        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        self.set_status(format!("Copied OKF link {link}"), cx);
    }

    pub fn reveal_path_in_file_explorer(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.explorer_context_menu = None;
        #[cfg(windows)]
        {
            let select_arg = format!("/select,{}", path.display());
            let _ = std::process::Command::new("explorer.exe")
                .arg(select_arg)
                .spawn();
            self.set_status(format!("Revealed {} in File Explorer", path.display()), cx);
        }
        #[cfg(not(windows))]
        {
            if let Some(parent) = path.parent() {
                open_external_uri(&parent.to_string_lossy());
            }
            self.set_status(format!("Revealed {}", path.display()), cx);
        }
    }

    pub fn close_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        self.review_draft = None;
        self.secondary_tab_index = remap_secondary_index_after_close(self.secondary_tab_index, idx);
        if self.secondary_tab_index.is_none() {
            self.active_pane = ActivePane::Primary;
        }
        if self.tabs.is_empty() {
            self.active_tab_index = None;
        } else if let Some(active) = self.active_tab_index {
            if active >= self.tabs.len() {
                self.active_tab_index = Some(self.tabs.len() - 1);
            } else if idx < active {
                self.active_tab_index = Some(active - 1);
            }
            let needs_editor = self
                .active_tab()
                .is_some_and(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split));
            if needs_editor {
                self.ensure_active_editor_subscribed(window, cx);
            }
            self.queue_diagrams_for_active_tab(cx);
        }
        if self.find_open {
            self.recompute_find_matches(cx);
        }
        self.refresh_vault_and_backlinks(cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if keep_idx >= self.tabs.len() || self.tabs.len() <= 1 {
            return;
        }
        let kept = self.tabs.swap_remove(keep_idx);
        self.tabs.clear();
        self.tabs.push(kept);
        self.active_tab_index = Some(0);
        self.secondary_tab_index = None;
        self.active_pane = ActivePane::Primary;
        self.review_draft = None;
        self.finalize_tab_bulk_close(window, cx);
    }

    pub fn close_tabs_to_right(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if idx + 1 >= self.tabs.len() {
            return;
        }
        self.tabs.truncate(idx + 1);
        self.active_tab_index =
            recompute_active_index_after_truncate(self.active_tab_index, self.tabs.len());
        if self
            .secondary_tab_index
            .is_some_and(|sec| sec >= self.tabs.len())
        {
            self.secondary_tab_index = None;
            self.active_pane = ActivePane::Primary;
        }
        self.review_draft = None;
        self.finalize_tab_bulk_close(window, cx);
    }

    pub fn close_saved_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let dirty_flags: Vec<bool> = self.tabs.iter().map(|t| t.is_dirty()).collect();
        let next_active = recompute_active_index_after_filter(&dirty_flags, self.active_tab_index);
        let next_secondary =
            remap_secondary_index_after_filter(&dirty_flags, self.secondary_tab_index);
        let before = self.tabs.len();
        let mut keep_iter = dirty_flags.into_iter();
        self.tabs.retain(|_| keep_iter.next().unwrap_or(false));
        if self.tabs.len() == before {
            self.set_status("No saved tabs to close", cx);
            return;
        }
        self.active_tab_index = next_active;
        self.secondary_tab_index = next_secondary;
        if self.secondary_tab_index.is_none() {
            self.active_pane = ActivePane::Primary;
        }
        self.review_draft = None;
        self.finalize_tab_bulk_close(window, cx);
    }

    pub fn close_all_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if self.tabs.is_empty() {
            return;
        }
        self.tabs.clear();
        self.active_tab_index = None;
        self.secondary_tab_index = None;
        self.active_pane = ActivePane::Primary;
        self.review_draft = None;
        self.finalize_tab_bulk_close(window, cx);
    }

    fn finalize_tab_bulk_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_split_sync_state();
        let needs_editor = self
            .active_tab()
            .is_some_and(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split));
        if needs_editor {
            self.ensure_active_editor_subscribed(window, cx);
        }
        if self.find_open {
            self.recompute_find_matches(cx);
        }
        self.queue_diagrams_for_active_tab(cx);
        self.refresh_vault_and_backlinks(cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn copy_tab_path(&mut self, tab_idx: usize, relative: bool, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            self.set_status("Tab is not saved on disk yet", cx);
            return;
        };
        let text = if relative {
            if let Some(root) = &self.explorer.root
                && let Ok(rel) = path.strip_prefix(root)
            {
                rel.to_string_lossy().replace('\\', "/")
            } else {
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string())
            }
        } else {
            path.to_string_lossy().to_string()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.set_status(
            if relative {
                format!("Copied relative path: {text}")
            } else {
                format!("Copied path: {text}")
            },
            cx,
        );
    }

    pub fn reveal_tab_in_file_explorer(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            self.set_status("Tab is not saved on disk yet", cx);
            return;
        };
        #[cfg(windows)]
        {
            let select_arg = format!("/select,{}", path.display());
            let _ = std::process::Command::new("explorer.exe")
                .arg(select_arg)
                .spawn();
            self.set_status(format!("Revealed {} in File Explorer", path.display()), cx);
        }
        #[cfg(not(windows))]
        {
            if let Some(parent) = path.parent() {
                open_external_uri(&parent.to_string_lossy());
            }
            self.set_status(format!("Revealed {}", path.display()), cx);
        }
    }

    pub fn reveal_tab_in_sidebar(
        &mut self,
        tab_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_context_menu = None;
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            self.set_status("Tab is not saved on disk yet", cx);
            return;
        };
        let inside_root = self
            .explorer
            .root
            .as_ref()
            .is_some_and(|root| path.starts_with(root));
        if !inside_root
            && let Some(parent) = path.parent()
        {
            self.explorer.set_root(parent.to_path_buf(), true);
        } else {
            self.explorer.ensure_loaded();
        }
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Explorer;
        self.explorer.reveal_path(&path);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn set_view_mode(&mut self, mode: ViewMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_pane == ActivePane::Secondary && self.secondary_tab_index.is_some() {
            self.set_secondary_mode(mode, window, cx);
            return;
        }
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.mode = mode;
        self.settings_open = false;
        self.reset_split_sync_state();
        self.cancel_smooth_scroll();
        if matches!(mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_active_editor_subscribed(window, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        if matches!(mode, ViewMode::View | ViewMode::Split) {
            self.queue_diagrams_for_active_tab(cx);
        }
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn cycle_view_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.active_tab().map(|t| t.mode) {
            Some(ViewMode::View) => ViewMode::Split,
            Some(ViewMode::Split) => ViewMode::Edit,
            Some(ViewMode::Edit) | None => ViewMode::View,
        };
        self.set_view_mode(next, window, cx);
    }

    // ========================================================================
    // Side-by-Side Document Comparison (Dual-File Split Tabs)
    // ========================================================================

    pub fn set_active_pane(&mut self, pane: ActivePane, cx: &mut Context<Self>) {
        let target = if self.secondary_tab_index.is_none() {
            ActivePane::Primary
        } else {
            pane
        };
        if self.active_pane != target {
            self.active_pane = target;
            cx.notify();
        }
    }

    pub fn focus_pane(&mut self, pane: ActivePane, window: &mut Window, cx: &mut Context<Self>) {
        if self.secondary_tab_index.is_none() {
            self.active_pane = ActivePane::Primary;
            return;
        }
        self.active_pane = pane;
        match pane {
            ActivePane::Primary => {
                if let Some(tab) = self.active_tab() {
                    if matches!(tab.mode, ViewMode::Edit | ViewMode::Split)
                        && let Some(ed) = tab.editor.clone()
                    {
                        ed.update(cx, |st, cx| st.focus(window, cx));
                    } else {
                        window.focus(&self.focus_handle, cx);
                    }
                    let title = tab.title.clone();
                    self.set_status(format!("Focused primary pane — {title}"), cx);
                }
            }
            ActivePane::Secondary => {
                if let Some(sec_idx) = self.secondary_tab_index
                    && let Some(tab) = self.tabs.get(sec_idx)
                {
                    let can_edit_sec = self.secondary_mode != ViewMode::View
                        && (self.active_tab_index != Some(sec_idx)
                            || self
                                .active_tab()
                                .is_none_or(|t| t.mode == ViewMode::View));
                    if can_edit_sec && let Some(ed) = tab.editor.clone() {
                        ed.update(cx, |st, cx| st.focus(window, cx));
                    } else {
                        window.focus(&self.focus_handle, cx);
                    }
                    let title = tab.title.clone();
                    self.set_status(format!("Focused secondary pane — {title}"), cx);
                }
            }
        }
    }

    pub fn open_tab_to_side(
        &mut self,
        tab_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_context_menu = None;
        if tab_idx >= self.tabs.len() {
            return;
        }
        self.settings_open = false;
        self.graph_open = false;
        self.diff_view_open = false;
        self.secondary_tab_index = Some(tab_idx);
        self.secondary_scroll = ScrollHandle::new();
        self.reset_dual_sync_state();
        self.active_pane = ActivePane::Secondary;
        if matches!(self.secondary_mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_editor_subscribed_for_tab(tab_idx, window, cx);
        }
        self.queue_diagrams_for_tab_index(tab_idx, cx);
        let title = self.tabs[tab_idx].title.clone();
        self.persist_session_async(Some(window), cx);
        self.set_status(format!("Opened `{title}` to the side"), cx);
    }

    pub fn open_active_or_next_to_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let target_idx = if let Some(active) = self.active_tab_index {
            if self.tabs.len() > 1 {
                (active + 1) % self.tabs.len()
            } else {
                active
            }
        } else {
            0
        };
        self.open_tab_to_side(target_idx, window, cx);
    }

    pub fn close_side_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        if self.secondary_tab_index.take().is_some() {
            self.active_pane = ActivePane::Primary;
            self.reset_dual_sync_state();
            self.persist_session_async(Some(window), cx);
            self.set_status("Closed side-by-side pane", cx);
        }
    }

    pub fn swap_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(primary_idx), Some(sec_idx)) = (self.active_tab_index, self.secondary_tab_index)
        else {
            return;
        };
        self.active_tab_index = Some(sec_idx);
        self.secondary_tab_index = Some(primary_idx);
        self.reset_split_sync_state();
        self.reset_dual_sync_state();
        if let Some(tab) = self.active_tab()
            && matches!(tab.mode, ViewMode::Edit | ViewMode::Split)
        {
            self.ensure_active_editor_subscribed(window, cx);
        }
        if matches!(self.secondary_mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_editor_subscribed_for_tab(primary_idx, window, cx);
        }
        self.queue_diagrams_for_active_tab(cx);
        self.persist_session_async(Some(window), cx);
        self.set_status("Swapped primary and secondary panes", cx);
    }

    pub fn cycle_secondary_tab(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cur) = self.secondary_tab_index else {
            return;
        };
        if self.tabs.len() <= 1 {
            return;
        }
        let len = self.tabs.len();
        let next = if forward {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        };
        self.secondary_tab_index = Some(next);
        self.secondary_scroll = ScrollHandle::new();
        self.reset_dual_sync_state();
        if matches!(self.secondary_mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_editor_subscribed_for_tab(next, window, cx);
        }
        self.queue_diagrams_for_tab_index(next, cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn set_secondary_mode(
        &mut self,
        mode: ViewMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sec_idx) = self.secondary_tab_index else {
            return;
        };
        // Keep side pane clean: View or Edit (if Split is requested via Ctrl+2, default to Edit).
        let effective = match mode {
            ViewMode::View => ViewMode::View,
            ViewMode::Edit | ViewMode::Split => ViewMode::Edit,
        };
        self.secondary_mode = effective;
        self.active_pane = ActivePane::Secondary;
        self.reset_dual_sync_state();
        if effective == ViewMode::Edit {
            self.ensure_editor_subscribed_for_tab(sec_idx, window, cx);
            if self.active_tab_index != Some(sec_idx)
                && let Some(ed) = self.tabs.get(sec_idx).and_then(|t| t.editor.clone())
            {
                ed.update(cx, |st, cx| st.focus(window, cx));
            }
        } else {
            self.queue_diagrams_for_tab_index(sec_idx, cx);
            window.focus(&self.focus_handle, cx);
        }
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn toggle_dual_sync_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dual_sync_scroll = !self.dual_sync_scroll;
        self.reset_dual_sync_state();
        self.persist_session_async(Some(window), cx);
        self.set_status(
            if self.dual_sync_scroll {
                "Dual-pane synchronized scrolling enabled"
            } else {
                "Dual-pane synchronized scrolling disabled"
            },
            cx,
        );
    }

    pub fn handle_secondary_block_double_click(
        &mut self,
        source_line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sec_idx) = self.secondary_tab_index else {
            return;
        };
        if !self.settings.double_click_to_edit {
            return;
        }
        if self.active_tab_index == Some(sec_idx)
            && self
                .active_tab()
                .is_some_and(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split))
        {
            self.position_active_editor_at_line(source_line.max(1), window, cx);
            return;
        }
        self.set_secondary_mode(ViewMode::Edit, window, cx);
        if let Some(editor) = self.tabs.get(sec_idx).and_then(|t| t.editor.clone()) {
            let line_0based = source_line.saturating_sub(1) as u32;
            let pos = lsp_types::Position::new(line_0based, 0);
            editor.update(cx, |state, cx| {
                state.set_cursor_position(pos, window, cx);
                let line_h = state.line_height().map(f32::from).unwrap_or(21.0).max(8.0);
                let desired_top = line_0based.saturating_sub(4) as f64;
                state.set_scroll_y_f64(-(desired_top * line_h as f64), cx);
                state.focus(window, cx);
            });
        }
        self.set_status(
            format!("Editing secondary pane at line {}", source_line.max(1)),
            cx,
        );
    }

    fn reset_dual_sync_state(&mut self) {
        self.last_dual_primary_scroll_y = None;
        self.last_dual_secondary_scroll_y = None;
        self.dual_sync_lock = None;
    }

    fn ensure_active_editor_subscribed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab_idx) = self.active_tab_index {
            self.ensure_editor_subscribed_for_tab(tab_idx, window, cx);
        }
    }

    fn ensure_editor_subscribed_for_tab(
        &mut self,
        tab_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings_snapshot = self.settings.clone();
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return;
        };
        let tab_id = tab.id;
        let had_sub = tab.editor_subscription.is_some();
        let writing_shared = tab.writing_shared.clone();
        let existing_issues = tab.writing_issues.clone();
        let show_squigglies = self.settings.writing_show_squigglies;
        let spell_enabled = self.settings.writing_spell_check;
        if let Ok(mut g) = writing_shared.write() {
            g.issues = existing_issues.clone();
            g.show_squigglies = show_squigglies;
            g.spell_check = spell_enabled;
        }
        let editor = tab.ensure_editor(&settings_snapshot, window, cx);
        if !had_sub {
            let snap = self.completion_snapshot.clone();
            let spell_checker = Rc::new(VmdSpellChecker {
                shared: writing_shared.clone(),
                user_dict: self.user_dictionary.clone(),
            });
            let code_action_provider = Rc::new(VmdWritingCodeActionProvider {
                shared: writing_shared.clone(),
            });
            editor.update(cx, |state, cx| {
                state.lsp_mut().completion_provider =
                    Some(Rc::new(VmdCompletionProvider { snapshot: snap }));
                state
                    .lsp_mut()
                    .code_action_providers
                    .push(code_action_provider);
                state.set_spell_checker(Some(spell_checker), cx);
                sync_editor_writing_diagnostics(state, &existing_issues, show_squigglies);
            });
            cx.observe(&editor, |_, _, cx| {
                cx.notify();
            })
            .detach();
            let sub = cx.subscribe_in(&editor, window, move |this, editor, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let Some(pos) = this.tabs.iter().position(|t| t.id == tab_id) else {
                        return;
                    };
                    if this.tabs[pos].syncing_editor {
                        return;
                    }
                    let new_text = editor.read(cx).value().to_string();
                    if this.tabs[pos].content != new_text {
                        let opts = this.settings.dialect_options();
                        this.tabs[pos].update_content_and_reparse_with_options(new_text, opts);
                        if this.active_tab_index == Some(pos)
                            && matches!(this.tabs[pos].mode, ViewMode::View | ViewMode::Split)
                        {
                            this.queue_diagrams_for_active_tab(cx);
                        }
                        if this.auto_save && this.tabs[pos].path.is_some() {
                            this.schedule_autosave(cx);
                        }
                        let delay_ms = match this.settings.writing_engine {
                            WritingEngine::Harper => 320,
                            WritingEngine::LanguageTool => 900,
                        };
                        this.schedule_writing_check_for_tab(tab_id, delay_ms, cx);
                        cx.notify();
                    }
                }
            });
            if let Some(tab) = self.tabs.get_mut(tab_idx) {
                tab.editor_subscription = Some(sub);
            }
        }
    }

    pub fn toggle_task_item(
        &mut self,
        item_range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings.clickable_task_lists {
            return;
        }
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if let Some(updated) = toggle_task_checkbox(&tab.content, item_range) {
            tab.update_content_and_reparse(updated);
            tab.sync_editor_value(window, cx);
            if self.auto_save && self.flush_autosave_sync() > 0 {
                self.status_message = Some("Auto-saved".to_string());
            }
            cx.notify();
        }
    }

    // ========================================================================
    // Live Sidecar Controls: Follow Agent, Always-on-Top, Diff Navigation, Conflicts
    // ========================================================================

    pub fn toggle_follow_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.follow_agent;
        self.update_settings(window, cx, |s| s.follow_agent = next);
        self.set_status(
            if next {
                "Follow Agent ON — viewer auto-scrolls to external edits"
            } else {
                "Follow Agent OFF"
            },
            cx,
        );
    }

    pub fn toggle_always_on_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.always_on_top;
        crate::tray::set_always_on_top(next);
        self.update_settings(window, cx, |s| s.always_on_top = next);
        self.set_status(
            if next {
                "Pinned VMD window Always-on-Top"
            } else {
                "Unpinned VMD window"
            },
            cx,
        );
    }

    pub fn enter_zen_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.zen_mode {
            return;
        }
        self.zen_prev_sidebar_open = self.sidebar_open;
        self.sidebar_open = false;
        self.settings_open = false;
        self.graph_open = false;
        self.theme_picker_open = false;
        self.shortcuts_help_open = false;
        self.tab_context_menu = None;
        self.explorer_context_menu = None;
        self.zen_mode = true;

        if !window.is_fullscreen() {
            window.toggle_fullscreen();
            self.zen_entered_fullscreen = true;
        } else {
            self.zen_entered_fullscreen = false;
        }

        // Keep keyboard focus in the editor if editing, otherwise focus workspace so shortcuts work immediately.
        let active_editor = self
            .active_tab()
            .filter(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split))
            .and_then(|t| t.editor.clone());
        if let Some(editor) = active_editor {
            editor.update(cx, |state, cx| state.focus(window, cx));
        } else {
            window.focus(&self.focus_handle, cx);
        }

        self.set_status("Distraction-Free Full Screen (F11 or Esc to exit)", cx);
    }

    pub fn exit_zen_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.zen_mode {
            return;
        }
        self.zen_mode = false;
        self.sidebar_open = self.zen_prev_sidebar_open;
        if self.sidebar_open {
            self.ensure_explorer_loaded();
        }
        if self.zen_entered_fullscreen && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.zen_entered_fullscreen = false;
        self.set_status("Exited Full Screen", cx);
    }

    pub fn toggle_zen_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.zen_mode {
            self.exit_zen_mode(window, cx);
        } else {
            self.enter_zen_mode(window, cx);
        }
    }

    pub fn enter_slide_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slide_mode {
            return;
        }
        if self.active_tab().is_none() {
            self.set_status("Open a Markdown document first to present as slides", cx);
            return;
        }
        let was_zen = self.zen_mode;
        if was_zen {
            self.slide_prev_sidebar_open = self.zen_prev_sidebar_open;
            self.slide_entered_fullscreen = self.zen_entered_fullscreen;
            self.zen_mode = false;
            self.zen_entered_fullscreen = false;
        } else {
            self.slide_prev_sidebar_open = self.sidebar_open;
            if !window.is_fullscreen() {
                window.toggle_fullscreen();
                self.slide_entered_fullscreen = true;
            } else {
                self.slide_entered_fullscreen = false;
            }
        }
        self.sidebar_open = false;
        self.settings_open = false;
        self.graph_open = false;
        self.theme_picker_open = false;
        self.writing_popover_open = false;
        self.shortcuts_help_open = false;
        self.find_open = false;
        self.tab_context_menu = None;
        self.explorer_context_menu = None;
        self.slide_mode = true;
        self.slide_index = 0;
        self.slide_jumper_open = false;
        self.slide_scroll.set_offset(point(px(0.), px(0.)));
        self.queue_diagrams_for_active_tab(cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn exit_slide_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slide_mode {
            return;
        }
        self.slide_mode = false;
        self.slide_jumper_open = false;
        self.sidebar_open = self.slide_prev_sidebar_open;
        if self.sidebar_open {
            self.ensure_explorer_loaded();
        }
        if self.slide_entered_fullscreen && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.slide_entered_fullscreen = false;
        window.focus(&self.focus_handle, cx);
        self.set_status("Exited Slide Deck Presentation", cx);
    }

    pub fn toggle_slide_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slide_mode {
            self.exit_slide_mode(window, cx);
        } else {
            self.enter_slide_mode(window, cx);
        }
    }

    fn active_slide_count(&self) -> usize {
        let Some(tab) = self.active_tab() else {
            return 1;
        };
        let fallback = tab.title.trim_end_matches(".md");
        crate::slides::build_slide_deck(&tab.parsed, fallback)
            .len()
            .max(1)
    }

    pub fn step_slide(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.slide_mode {
            return;
        }
        let total = self.active_slide_count();
        let next = if delta < 0 {
            self.slide_index.saturating_sub(delta.unsigned_abs())
        } else {
            (self.slide_index + delta as usize).min(total.saturating_sub(1))
        };
        if next != self.slide_index {
            self.slide_index = next;
            self.slide_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    pub fn jump_to_slide(&mut self, idx: usize, cx: &mut Context<Self>) {
        let total = self.active_slide_count();
        self.slide_index = idx.min(total.saturating_sub(1));
        self.slide_jumper_open = false;
        self.slide_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub fn toggle_slide_jumper(&mut self, cx: &mut Context<Self>) {
        if !self.slide_mode {
            return;
        }
        self.slide_jumper_open = !self.slide_jumper_open;
        cx.notify();
    }

    // ========================================================================
    // Spell & Grammar Checking (Harper Offline + Optional LanguageTool Server)
    // ========================================================================

    pub fn schedule_writing_check_for_active_tab(&mut self, delay_ms: u64, cx: &mut Context<Self>) {
        if let Some(tab_id) = self.active_tab().map(|t| t.id) {
            self.schedule_writing_check_for_tab(tab_id, delay_ms, cx);
        }
    }

    pub fn schedule_writing_check_for_tab(
        &mut self,
        tab_id: u64,
        delay_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        self.tabs[pos].writing_generation = self.tabs[pos].writing_generation.wrapping_add(1);
        let generation = self.tabs[pos].writing_generation;
        let cfg = self.settings.writing_check_config();

        if !cfg.is_enabled() {
            self.tabs[pos].writing_issues.clear();
            self.tabs[pos].writing_error = None;
            self.sync_tab_writing_to_editor(pos, cx);
            cx.notify();
            return;
        }

        let content = self.tabs[pos].content.clone();
        let user_words: Vec<String> = self
            .user_dictionary
            .read()
            .map(|d| d.words().to_vec())
            .unwrap_or_default();
        let ignored = self.writing_ignored_words.clone();
        let bg = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            if delay_ms > 0 {
                bg.timer(Duration::from_millis(delay_ms)).await;
            }
            let result = bg
                .spawn(async move { check_markdown_writing(&content, &cfg, &user_words, &ignored) })
                .await;

            let _ = this.update(cx, |app, cx| {
                let Some(idx) = app.tabs.iter().position(|t| t.id == tab_id) else {
                    return;
                };
                if app.tabs[idx].writing_generation != generation {
                    return;
                }
                match result {
                    Ok(issues) => {
                        app.tabs[idx].writing_issues = issues;
                        app.tabs[idx].writing_error = None;
                    }
                    Err(err) => {
                        app.tabs[idx].writing_issues.clear();
                        app.tabs[idx].writing_error = Some(err);
                    }
                }
                app.sync_tab_writing_to_editor(idx, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_tab_writing_to_editor(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        let show_squigglies = self.settings.writing_show_squigglies;
        let spell_enabled = self.settings.writing_spell_check;
        let issues = tab.writing_issues.clone();
        let shared = tab.writing_shared.clone();
        if let Ok(mut g) = shared.write() {
            g.issues = issues.clone();
            g.show_squigglies = show_squigglies;
            g.spell_check = spell_enabled;
        }
        if let Some(editor) = tab.editor.clone() {
            let spell_checker = Rc::new(VmdSpellChecker {
                shared: shared.clone(),
                user_dict: self.user_dictionary.clone(),
            });
            editor.update(cx, |state, cx| {
                state.set_spell_checker(Some(spell_checker), cx);
                sync_editor_writing_diagnostics(state, &issues, show_squigglies);
            });
        }
    }

    pub fn sync_all_tabs_writing_display(&mut self, cx: &mut Context<Self>) {
        for idx in 0..self.tabs.len() {
            self.sync_tab_writing_to_editor(idx, cx);
        }
        cx.notify();
    }

    pub fn toggle_writing_squigglies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.settings.writing_show_squigglies;
        self.update_settings(window, cx, |s| s.writing_show_squigglies = next);
        self.set_status(
            if next {
                "Spell & grammar squiggly underlines ON"
            } else {
                "Spell & grammar squiggly underlines OFF"
            },
            cx,
        );
    }

    pub fn toggle_writing_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.writing_popover_open = !self.writing_popover_open;
        if self.writing_popover_open {
            self.theme_picker_open = false;
            self.shortcuts_help_open = false;
            self.tab_context_menu = None;
            self.explorer_context_menu = None;
            self.schedule_writing_check_for_active_tab(0, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub fn close_writing_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing_popover_open {
            self.writing_popover_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub fn apply_writing_fix(
        &mut self,
        byte_range: Range<usize>,
        replacement: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        if let Some(editor) = tab.editor.clone() {
            let text = editor.read(cx).value().to_string();
            if byte_range.start <= byte_range.end && byte_range.end <= text.len() {
                let edit = lsp_types::TextEdit {
                    range: lsp_types::Range {
                        start: crate::writing::byte_offset_to_lsp_position(&text, byte_range.start),
                        end: crate::writing::byte_offset_to_lsp_position(&text, byte_range.end),
                    },
                    new_text: replacement.to_string(),
                };
                editor.update(cx, |state, cx| {
                    state.apply_lsp_edits(&vec![edit], window, cx);
                });
                self.schedule_writing_check_for_active_tab(80, cx);
                self.set_status("Applied writing suggestion", cx);
            }
            return;
        }

        let Some(updated) =
            apply_writing_suggestion_to_text(&tab.content, byte_range, replacement)
        else {
            return;
        };
        let opts = self.settings.dialect_options();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.update_content_and_reparse_with_options(updated, opts);
        }
        self.queue_diagrams_for_active_tab(cx);
        if self.auto_save && self.active_tab().is_some_and(|t| t.path.is_some()) {
            self.schedule_autosave(cx);
        }
        self.schedule_writing_check_for_active_tab(40, cx);
        self.set_status("Applied writing suggestion", cx);
    }

    pub fn learn_writing_word(&mut self, word: &str, cx: &mut Context<Self>) {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return;
        }
        let added = self
            .user_dictionary
            .write()
            .map(|mut d| d.add_word(trimmed))
            .unwrap_or(false);
        if added {
            let dict_snapshot = self.user_dictionary.read().ok().map(|d| d.clone());
            if let Some(dict) = dict_snapshot {
                cx.background_executor()
                    .spawn(async move {
                        dict.save();
                    })
                    .detach();
            }
        }
        let lower = trimmed.to_lowercase();
        for tab in &mut self.tabs {
            tab.writing_issues.retain(|i| {
                !(i.kind == WritingIssueKind::Spelling && i.original.trim().to_lowercase() == lower)
            });
        }
        self.sync_all_tabs_writing_display(cx);
        self.set_status(format!("Added “{trimmed}” to personal dictionary"), cx);
    }

    pub fn ignore_writing_word(&mut self, word: &str, cx: &mut Context<Self>) {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return;
        }
        let lower = trimmed.to_lowercase();
        self.writing_ignored_words.insert(lower.clone());
        for tab in &mut self.tabs {
            tab.writing_issues
                .retain(|i| i.original.trim().to_lowercase() != lower);
        }
        self.sync_all_tabs_writing_display(cx);
        self.set_status(format!("Ignored “{trimmed}” for this session"), cx);
    }

    pub fn jump_to_writing_issue(
        &mut self,
        byte_offset: usize,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.writing_popover_open = false;
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        if let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) {
            let text = editor.read(cx).value().to_string();
            let pos = crate::writing::byte_offset_to_lsp_position(&text, byte_offset);
            editor.update(cx, |state, cx| {
                state.set_cursor_position(pos, window, cx);
                state.focus(window, cx);
            });
        }
        self.scroll_to_source_line(line, cx);
        cx.notify();
    }

    pub fn start_languagetool_url_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let initial = self.settings.writing_languagetool_url.clone();
        let input = cx.new(|cx| {
            let mut st = InputState::new(window, cx)
                .placeholder("http://localhost:8081 or https://api.languagetool.org");
            st.set_value(initial, window, cx);
            st
        });
        let sub = cx.subscribe_in(&input, window, |this, _input, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_languagetool_url(window, cx);
            }
        });
        input.update(cx, |st, cx| st.focus(window, cx));
        self.languagetool_url_input = Some(input);
        self.languagetool_url_sub = Some(sub);
        self.languagetool_url_editing = true;
        cx.notify();
    }

    pub fn commit_languagetool_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .languagetool_url_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.languagetool_url_editing = false;
        self.languagetool_url_input = None;
        self.languagetool_url_sub = None;
        if !raw.is_empty() {
            self.update_settings(window, cx, |s| s.writing_languagetool_url = raw.clone());
            self.set_status(format!("LanguageTool endpoint set to {raw}"), cx);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn cancel_languagetool_url_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.languagetool_url_editing = false;
        self.languagetool_url_input = None;
        self.languagetool_url_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn jump_external_change(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.changed_block_indices.is_empty() {
            self.set_status("No recent external changes in this tab", cx);
            return;
        }
        let len = tab.changed_block_indices.len();
        tab.change_cursor = if forward {
            (tab.change_cursor + 1) % len
        } else if tab.change_cursor == 0 {
            len - 1
        } else {
            tab.change_cursor - 1
        };
        let target_block = tab.changed_block_indices[tab.change_cursor];
        let pos_num = tab.change_cursor + 1;
        self.scroll_viewer_to_block(target_block, cx);
        self.set_status(format!("External change {pos_num} of {len}"), cx);
    }

    pub fn clear_active_diff_markers(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            tab.clear_diff_markers();
            tab.last_accepted_content = None;
            cx.notify();
        }
    }

    pub fn open_diff_view(
        &mut self,
        preferred_baseline: Option<crate::git::DiffBaseline>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab() else {
            self.set_status("Open a Markdown file first to view Rich Diff", cx);
            return;
        };
        let baseline = preferred_baseline.unwrap_or_else(|| {
            if tab.path.is_some() {
                crate::git::DiffBaseline::head()
            } else if tab.last_accepted_content.is_some() {
                crate::git::DiffBaseline::LiveAgent
            } else {
                crate::git::DiffBaseline::head()
            }
        });
        self.settings_open = false;
        self.graph_open = false;
        self.slide_mode = false;
        self.diff_view_open = true;
        self.diff_baseline = baseline.clone();
        self.diff_error = None;
        self.diff_scroll.set_offset(point(px(0.), px(0.)));
        window.focus(&self.focus_handle, cx);
        self.load_diff_baseline_async(baseline, cx);
        cx.notify();
    }

    pub fn close_diff_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.diff_view_open {
            return;
        }
        self.diff_view_open = false;
        self.diff_loading = false;
        self.diff_error = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn toggle_diff_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff_view_open {
            self.close_diff_view(window, cx);
        } else {
            self.open_diff_view(None, window, cx);
        }
    }

    pub fn select_diff_baseline(
        &mut self,
        baseline: crate::git::DiffBaseline,
        cx: &mut Context<Self>,
    ) {
        self.diff_baseline = baseline.clone();
        self.diff_error = None;
        self.load_diff_baseline_async(baseline, cx);
        cx.notify();
    }

    fn load_diff_baseline_async(
        &mut self,
        baseline: crate::git::DiffBaseline,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let file_path = tab.path.clone();
        let live_snapshot = tab.last_accepted_content.clone();

        if matches!(baseline, crate::git::DiffBaseline::LiveAgent) {
            self.diff_loading = false;
            if let Some(base) = live_snapshot {
                self.diff_base_content = Some(base.clone());
                self.diff_error = None;
                self.queue_diagrams_for_markdown_source(&base, cx);
            } else {
                self.diff_base_content = None;
                self.diff_error = Some(
                    "No live external agent edits recorded for this tab yet. Compare against Git HEAD instead."
                        .to_string(),
                );
            }
            cx.notify();
            return;
        }

        let Some(path) = file_path else {
            self.diff_loading = false;
            self.diff_base_content = None;
            self.diff_recent_commits.clear();
            self.diff_error = Some("Untitled buffer has no Git history on disk yet.".to_string());
            cx.notify();
            return;
        };

        let git_ref = match &baseline {
            crate::git::DiffBaseline::GitRef { git_ref, .. } => git_ref.clone(),
            crate::git::DiffBaseline::LiveAgent => return,
        };

        self.diff_loading = true;
        self.diff_error = None;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let (base_res, commits) = bg
                .spawn(async move {
                    let base = crate::git::read_file_at_git_ref(&path, &git_ref);
                    let commits = crate::git::list_recent_commits_for_file(&path, 8);
                    (base, commits)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.diff_loading = false;
                this.diff_recent_commits = commits;
                match base_res {
                    Ok(base_md) => {
                        this.diff_base_content = Some(base_md.clone());
                        this.diff_error = None;
                        this.queue_diagrams_for_markdown_source(&base_md, cx);
                    }
                    Err(err) => {
                        this.diff_base_content = None;
                        this.diff_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn queue_diagrams_for_markdown_source(&mut self, markdown: &str, cx: &mut Context<Self>) {
        let parsed = crate::markdown::parse_markdown_with_options(
            markdown,
            self.settings.dialect_options(),
        );
        let mut jobs: Vec<(DiagramDialect, String, u64)> = Vec::new();
        let mut inline_math_jobs: Vec<String> = Vec::new();
        collect_diagrams(&parsed.blocks, &mut jobs);
        collect_complex_inline_math(&parsed.blocks, &mut inline_math_jobs);

        let dark_mode = self.dark_mode;
        let preset = self.settings.mermaid_preset;
        let scale_tenths = self.settings.mermaid_scale_tenths;
        let scale = self.settings.mermaid_scale();
        let ext_plugins = self.settings.dialect_external_plugins;

        for (dialect, source, content_hash) in jobs {
            let key = DiagramCacheKey::new(&dialect, content_hash, dark_mode, preset, scale_tenths);
            if !self.diagram_cache.begin_render(key) {
                continue;
            }
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let result = bg
                    .spawn(async move {
                        render_diagram_blocking(
                            &dialect,
                            &source,
                            preset,
                            dark_mode,
                            scale,
                            ext_plugins,
                        )
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.diagram_cache.finish_render(key, result);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn accept_diff_hunk(&mut self, hunk: &crate::git::DiffHunk, cx: &mut Context<Self>) {
        // Accepting a hunk promotes the current version of this hunk into our local diff baseline
        // so it transitions cleanly to Unchanged while leaving other hunks pending for review.
        let Some(current_md) = self.active_tab().map(|t| t.content.clone()) else {
            return;
        };
        let Some(base_md) = self.diff_base_content.clone() else {
            return;
        };
        // Invert the hunk onto base_md by applying the opposite transformation:
        // simplest, exact approach: if we revert *all other* hunks? Even simpler: apply forward patch on base_md!
        let new_base = match hunk {
            crate::git::DiffHunk::Unchanged { .. } => base_md,
            crate::git::DiffHunk::Modified {
                old_range,
                new_range,
                ..
            } => {
                let fake = crate::git::DiffHunk::Modified {
                    old_block_idx: 0,
                    old_range: new_range.clone(),
                    new_block_idx: 0,
                    new_range: old_range.clone(),
                };
                crate::git::revert_diff_hunk(&current_md, &base_md, &fake)
            }
            crate::git::DiffHunk::Removed { old_range, .. } => {
                let fake = crate::git::DiffHunk::Added {
                    new_block_idx: 0,
                    new_range: old_range.clone(),
                };
                crate::git::revert_diff_hunk(&current_md, &base_md, &fake)
            }
            crate::git::DiffHunk::Added { new_range, .. } => {
                // Append/insert accepted block into base_md near corresponding position
                let fake = crate::git::DiffHunk::Removed {
                    old_block_idx: 0,
                    old_range: new_range.clone(),
                    insert_at_new_byte: new_range.start.min(base_md.len()),
                };
                crate::git::revert_diff_hunk(&current_md, &base_md, &fake)
            }
        };
        self.diff_base_content = Some(new_base.clone());
        if matches!(self.diff_baseline, crate::git::DiffBaseline::LiveAgent)
            && let Some(tab) = self.active_tab_mut()
        {
            tab.last_accepted_content = Some(new_base);
            if let crate::git::DiffHunk::Added { new_block_idx, .. }
            | crate::git::DiffHunk::Modified { new_block_idx, .. } = hunk
            {
                tab.block_changes.remove(new_block_idx);
                tab.changed_block_indices.retain(|&i| i != *new_block_idx);
            }
        }
        self.set_status("Accepted change hunk", cx);
    }

    pub fn accept_all_diff_hunks(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            let cur = tab.content.clone();
            tab.clear_diff_markers();
            tab.last_accepted_content = None;
            self.diff_base_content = Some(cur);
            self.set_status("Accepted all changes", cx);
        }
    }

    pub fn revert_single_diff_hunk(
        &mut self,
        hunk: &crate::git::DiffHunk,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(base_md) = self.diff_base_content.clone() else {
            return;
        };
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let current_md = self.tabs[tab_idx].content.clone();
        let updated = crate::git::revert_diff_hunk(&base_md, &current_md, hunk);
        self.apply_programmatic_tab_edit(tab_idx, updated, "Reverted block hunk", window, cx);
    }

    pub fn revert_all_diff_hunks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base_md) = self.diff_base_content.clone() else {
            return;
        };
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        self.apply_programmatic_tab_edit(
            tab_idx,
            base_md,
            "Reverted document to baseline",
            window,
            cx,
        );
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.clear_diff_markers();
            tab.last_accepted_content = None;
        }
        cx.notify();
    }

    pub fn accept_live_block_change(&mut self, block_idx: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            tab.block_changes.remove(&block_idx);
            tab.changed_block_indices.retain(|&i| i != block_idx);
            if tab.block_changes.is_empty() {
                tab.last_accepted_content = None;
            }
            self.set_status("Accepted block edit", cx);
        }
    }

    pub fn revert_live_block_change(
        &mut self,
        block_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(base_md) = self.tabs[tab_idx].last_accepted_content.clone() else {
            self.set_status("No pre-agent baseline available for this block", cx);
            return;
        };
        let current_md = self.tabs[tab_idx].content.clone();
        let diff = crate::git::diff_markdown_blocks(
            &base_md,
            &current_md,
            &self.tabs[tab_idx].parsed,
            self.settings.dialect_options(),
        );
        let matching_hunk = diff.hunks.into_iter().find(|h| match h {
            crate::git::DiffHunk::Added { new_block_idx, .. }
            | crate::git::DiffHunk::Modified { new_block_idx, .. } => *new_block_idx == block_idx,
            _ => false,
        });
        let Some(hunk) = matching_hunk else {
            self.accept_live_block_change(block_idx, cx);
            return;
        };
        let updated = crate::git::revert_diff_hunk(&base_md, &current_md, &hunk);
        self.apply_programmatic_tab_edit(
            tab_idx,
            updated,
            "Reverted live agent block",
            window,
            cx,
        );
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.block_changes.remove(&block_idx);
            tab.changed_block_indices.retain(|&i| i != block_idx);
            if tab.block_changes.is_empty() {
                tab.last_accepted_content = None;
            }
        }
        cx.notify();
    }

    fn apply_programmatic_tab_edit(
        &mut self,
        tab_idx: usize,
        new_content: String,
        status_msg: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opts = self.settings.dialect_options();
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return;
        };
        tab.update_content_and_reparse_with_options(new_content.clone(), opts);
        tab.sync_editor_value(window, cx);
        if let Some(path) = tab.path.clone()
            && self.auto_save
            && std::fs::write(&path, &new_content).is_ok()
        {
            tab.mark_saved();
        }
        self.queue_diagrams_for_active_tab(cx);
        self.schedule_writing_check_for_active_tab(250, cx);
        self.refresh_vault_and_backlinks(cx);
        self.set_status(status_msg, cx);
    }

    pub fn accept_disk_conflict(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            return;
        };
        if let Ok(content) = std::fs::read_to_string(&path) {
            let stamp = DiskStamp::for_path(&path);
            self.tabs[tab_idx].apply_external_disk_content(content, stamp);
            self.tabs[tab_idx].sync_editor_value(window, cx);
            self.queue_diagrams_for_active_tab(cx);
            self.set_status("Loaded external disk changes", cx);
        }
    }

    pub fn dismiss_disk_conflict(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            tab.disk_conflict = false;
            cx.notify();
        }
    }

    // ========================================================================
    // Human -> Agent Bridge: Copy References, Context, MCP Config & Review Queue
    // ========================================================================

    pub fn copy_section_agent_ref(&mut self, heading_text: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let file_label = tab
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| tab.title.clone());

        if let Some(sec) = extract_section(&tab.content, heading_text) {
            let payload = format!(
                "@{file_label}#L{}-L{} (§ {} · ~{} tokens)\n\n{}",
                sec.start_line, sec.end_line, sec.heading, sec.approx_tokens, sec.markdown
            );
            cx.write_to_clipboard(ClipboardItem::new_string(payload));
            self.set_status(
                format!(
                    "Copied § {} (L{}–L{}) for AI agent",
                    sec.heading, sec.start_line, sec.end_line
                ),
                cx,
            );
        }
    }

    pub fn copy_active_doc_agent_context(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.active_tab_index {
            self.copy_tab_agent_context(idx, cx);
        }
    }

    pub fn copy_tab_agent_context(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        let file_label = tab
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| tab.title.clone());
        let tokens = approx_tokens(&tab.content);
        let tasks = extract_file_tasks(&file_label, &tab.content, &tab.parsed);
        let open_tasks = tasks.iter().filter(|t| !t.checked).count();

        let mut payload = format!(
            "@{file_label} ({} lines · {} words · ~{} tokens · {} open tasks)\n\n",
            tab.parsed.stats.lines, tab.parsed.stats.words, tokens, open_tasks
        );
        payload.push_str(&tab.content);

        cx.write_to_clipboard(ClipboardItem::new_string(payload));
        self.set_status(
            format!("Copied @{file_label} (~{tokens} tokens) for agent"),
            cx,
        );
    }

    pub fn copy_mcp_config(&mut self, cx: &mut Context<Self>) {
        let snippet = crate::mcp::mcp_config_snippet("antigravity");
        cx.write_to_clipboard(ClipboardItem::new_string(snippet));
        self.set_status("Copied VMD MCP server JSON config to clipboard", cx);
    }

    pub fn validate_active_document(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let label = tab.title.clone();
        let backend = MermaidBackend;
        let (issues, diagrams) = validate_document(
            &label,
            tab.path.as_deref(),
            &tab.content,
            true,
            true,
            &backend,
        );
        if issues.is_empty() {
            self.set_status(
                format!("Validated OK: 0 issues ({diagrams} Mermaid diagram(s) verified)"),
                cx,
            );
        } else {
            let first = &issues[0];
            self.set_status(
                format!(
                    "{} issue(s) — L{} [{}]: {}",
                    issues.len(),
                    first.line,
                    first.code,
                    first.message
                ),
                cx,
            );
        }
    }

    pub fn start_review_comment(
        &mut self,
        target: ReviewDraftTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Add review note for agent (Press Enter to save, Esc to cancel)…")
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_review_comment(window, cx);
            }
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        self.review_draft = Some(target);
        self.review_input = Some(input);
        self.review_input_sub = Some(sub);
        cx.notify();
    }

    pub fn submit_review_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.review_draft.take() else {
            return;
        };
        let text = self
            .review_input
            .as_ref()
            .map(|inp| inp.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.review_input = None;
        self.review_input_sub = None;

        if text.is_empty() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }

        let file_path = self
            .active_tab()
            .and_then(|t| t.path.clone())
            .unwrap_or_else(|| {
                PathBuf::from(
                    self.active_tab()
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| "Untitled.md".to_string()),
                )
            });

        let item = self.reviews.add_comment(
            &file_path,
            draft.heading,
            draft.heading_slug,
            draft.start_line,
            draft.end_line,
            &draft.excerpt,
            &text,
        );
        self.save_reviews_sync();
        window.focus(&self.focus_handle, cx);
        self.set_status(
            format!("Added Review #{} (L{}) — ready for agent", item.id, item.start_line),
            cx,
        );
    }

    pub fn cancel_review_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review_draft = None;
        self.review_input = None;
        self.review_input_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn toggle_resolve_review(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(existing) = self.reviews.comments.iter().find(|c| c.id == id) {
            let next = !existing.resolved;
            self.reviews.resolve_comment(id, next);
            self.save_reviews_sync();
            cx.notify();
        }
    }

    pub fn delete_review_comment(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.reviews.delete_comment(id) {
            self.save_reviews_sync();
            cx.notify();
        }
    }

    pub fn clear_resolved_reviews(&mut self, cx: &mut Context<Self>) {
        let cleared = self.reviews.clear_resolved(None);
        if cleared > 0 {
            self.save_reviews_sync();
            self.set_status(format!("Cleared {cleared} resolved review(s)"), cx);
        }
    }

    pub fn copy_review_prompt_to_clipboard(
        &mut self,
        active_file_only: bool,
        cx: &mut Context<Self>,
    ) {
        let filter = if active_file_only {
            self.active_tab().and_then(|t| t.path.clone())
        } else {
            None
        };
        let prompt = self.reviews.format_agent_prompt(filter.as_deref());
        if prompt.is_empty() {
            self.set_status("No open review comments to copy", cx);
            return;
        }
        let count = self.reviews.open_comments(filter.as_deref()).len();
        cx.write_to_clipboard(ClipboardItem::new_string(prompt));
        self.set_status(
            format!("Copied {count} review comment(s) as structured agent prompt"),
            cx,
        );
    }

    fn save_reviews_sync(&mut self) {
        self.reviews.save();
        self.reviews_disk_mtime = ReviewStore::storage_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
    }

    // ========================================================================
    // Link Navigation, Diagram Export & Lightbox
    // ========================================================================

    pub fn activate_markdown_link(
        &mut self,
        raw_url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = raw_url.trim();
        if url.is_empty() {
            return;
        }

        // 1. In-document heading anchor (`#section-slug`)
        if let Some(anchor) = url.strip_prefix('#') {
            self.scroll_to_heading_query(anchor, cx);
            return;
        }

        // 2. External web/mailto URL
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            open_external_uri(url);
            self.set_status(format!("Opened {url}"), cx);
            return;
        }

        // 3. `file://`, OKF bundle-root-relative (`/dir/file.md`), or relative path (with optional `#anchor` or `#L123`)
        let active_path = self.active_tab().and_then(|t| t.path.clone());
        let workspace_root = self.explorer.root.clone();
        let Some(link_resolved) = crate::dialects::okf::resolve_markdown_link_path(
            url,
            active_path.as_deref(),
            workspace_root.as_deref(),
        ) else {
            return;
        };
        let resolved = link_resolved.path;
        let anchor_part = link_resolved.anchor;

        if !resolved.exists() {
            self.set_status(format!("Target not found: {}", resolved.display()), cx);
            return;
        }

        if resolved.is_dir() {
            self.navigate_to_folder(resolved, cx);
            return;
        }

        if crate::state::explorer::is_markdown_path(&resolved) {
            self.open_file_path(resolved, window, cx);
            if let Some(anchor) = anchor_part {
                if let Some(line_num) = anchor
                    .strip_prefix('L')
                    .and_then(|s| s.split('-').next())
                    .and_then(|n| n.parse::<usize>().ok())
                {
                    self.scroll_to_source_line(line_num, cx);
                    self.schedule_deferred_jump(None, Some(line_num), cx);
                } else {
                    self.scroll_to_heading_query(&anchor, cx);
                    self.schedule_deferred_jump(Some(anchor), None, cx);
                }
            }
        } else {
            open_external_uri(&resolved.to_string_lossy());
            self.set_status(format!("Opened {}", resolved.display()), cx);
        }
    }

    pub fn copy_diagram_svg(
        &mut self,
        dialect: &DiagramDialect,
        source: &str,
        cx: &mut Context<Self>,
    ) {
        let label = dialect.display_name();
        match render_diagram_svg_blocking(
            dialect,
            source,
            self.settings.mermaid_preset,
            self.dark_mode,
            self.settings.dialect_external_plugins,
        ) {
            Ok(svg) => {
                cx.write_to_clipboard(ClipboardItem::new_string(svg));
                self.set_status(format!("Copied rendered {label} SVG to clipboard"), cx);
            }
            Err(e) => {
                self.set_status(format!("SVG render failed: {e}"), cx);
            }
        }
    }

    pub fn save_diagram_as_png(
        &mut self,
        block_idx: usize,
        dialect: DiagramDialect,
        source: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_dir = self
            .active_tab()
            .and_then(|t| t.path.as_ref())
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.explorer.root.clone())
            .or_else(dirs::download_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}-{}.png", dialect.cli_name(), block_idx + 1);
        let dark = self.dark_mode;
        let preset = self.settings.mermaid_preset;
        let scale = self.settings.mermaid_scale().max(2.0);
        let ext_plugins = self.settings.dialect_external_plugins;
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(chosen))) = rx.await {
                let res = if chosen
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
                {
                    render_diagram_svg_blocking(&dialect, &source, preset, dark, ext_plugins)
                        .and_then(|svg| std::fs::write(&chosen, svg).map_err(|e| e.to_string()))
                } else {
                    render_diagram_blocking(&dialect, &source, preset, dark, scale, ext_plugins)
                        .and_then(|png| {
                            std::fs::write(&chosen, png.png_bytes).map_err(|e| e.to_string())
                        })
                };
                let _ = this.update(cx, |this, cx| match res {
                    Ok(()) => {
                        this.set_status(format!("Exported diagram to {}", chosen.display()), cx)
                    }
                    Err(e) => this.set_status(format!("Export failed: {e}"), cx),
                });
            }
        })
        .detach();
    }

    pub fn open_diagram_lightbox(
        &mut self,
        dialect: DiagramDialect,
        source: String,
        content_hash: u64,
        cx: &mut Context<Self>,
    ) {
        self.lightbox = Some(LightboxContent::Diagram {
            dialect,
            source,
            content_hash,
        });
        cx.notify();
    }

    pub fn resolve_wikilink_in_vault(&self, target: &str) -> Option<PathBuf> {
        let current = self.active_tab().and_then(|t| t.path.as_deref());
        if let Some(idx) = &self.vault_index
            && let Some(found) = idx.resolve(target, current)
        {
            return Some(found);
        }
        // Lightweight fallback if vault index hasn't built yet
        let root = self
            .explorer
            .root
            .clone()
            .or_else(|| current.and_then(|p| p.parent()).map(Path::to_path_buf))?;
        VaultIndex::build(&root).resolve(target, current)
    }

    pub fn activate_wikilink(
        &mut self,
        target: &str,
        anchor: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            if let Some(heading) = anchor {
                self.scroll_to_heading_query(heading, cx);
            }
            return;
        }

        if let Some(resolved) = self.resolve_wikilink_in_vault(trimmed) {
            self.pending_create_note = None;
            if crate::state::explorer::is_markdown_path(&resolved) {
                if let Some(heading) = anchor {
                    if !self.navigating_history {
                        self.nav_history
                            .push(resolved.clone(), Some(heading.to_string()));
                    }
                    let prev = self.navigating_history;
                    self.navigating_history = true;
                    self.open_file_path(resolved, window, cx);
                    self.navigating_history = prev;
                    self.scroll_to_heading_query(heading, cx);
                    self.schedule_deferred_jump(Some(heading.to_string()), None, cx);
                } else {
                    self.open_file_path(resolved, window, cx);
                }
            } else {
                open_external_uri(&resolved.to_string_lossy());
                self.set_status(format!("Opened {}", resolved.display()), cx);
            }
            return;
        }

        // Unresolved wikilink -> show non-intrusive confirmation banner before creating file!
        let current = self.active_tab().and_then(|t| t.path.as_deref());
        let root = self
            .explorer
            .root
            .clone()
            .or_else(|| current.and_then(|p| p.parent()).map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let planned = if let Some(idx) = &self.vault_index {
            idx.planned_create_path(trimmed, current)
        } else {
            VaultIndex::build(&root).planned_create_path(trimmed, current)
        };
        self.pending_create_note = Some((trimmed.to_string(), planned));
        cx.notify();
    }

    pub fn confirm_create_pending_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((title, path)) = self.pending_create_note.take() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if !path.exists() {
            let heading = title
                .rsplit('/')
                .next()
                .unwrap_or(&title)
                .trim_end_matches(".md");
            let initial = format!("# {heading}\n\n");
            if let Err(err) = std::fs::write(&path, initial) {
                self.set_status(format!("Failed to create note: {err}"), cx);
                return;
            }
        }
        self.explorer.refresh();
        self.open_file_path(path, window, cx);
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Created & opened note `{title}`"), cx);
    }

    pub fn dismiss_pending_note(&mut self, cx: &mut Context<Self>) {
        self.pending_create_note = None;
        cx.notify();
    }

    pub fn search_for_tag(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        let query = format!("#{tag}");
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Search;
        self.ensure_workspace_search_input(window, cx);
        if let Some(inp) = &self.workspace_search_input {
            inp.update(cx, |st, cx| {
                st.set_value(query.clone(), window, cx);
                st.focus(window, cx);
            });
        }
        self.run_workspace_search(cx);
        self.set_status(format!("Searching workspace for {query}"), cx);
        cx.notify();
    }

    pub fn toggle_callout_fold(&mut self, key: usize, default_collapsed: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            let current = tab
                .folded_callouts
                .get(&key)
                .copied()
                .unwrap_or(default_collapsed);
            tab.folded_callouts.insert(key, !current);
            cx.notify();
        }
    }

    pub fn refresh_vault_and_backlinks(&mut self, cx: &mut Context<Self>) {
        let active_path = self.active_tab().and_then(|t| t.path.clone());
        let okf_enabled = self.settings.dialect_okf;
        let root = self
            .explorer
            .root
            .clone()
            .or_else(|| {
                if okf_enabled {
                    active_path
                        .as_deref()
                        .and_then(crate::dialects::okf::find_okf_bundle_root)
                } else {
                    None
                }
            })
            .or_else(|| active_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf));
        let Some(root) = root else {
            self.active_backlinks.clear();
            self.okf_bundle = None;
            return;
        };

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let (vault_index, okf_bundle, okf_entries, backlinks, unlinked, tags, git_info, query_index) = bg
                .spawn(async move {
                    let index = VaultIndex::build(&root);
                    let okf = if okf_enabled {
                        crate::dialects::okf::detect_okf_bundle(&root)
                    } else {
                        None
                    };
                    let okf_entries = okf
                        .as_ref()
                        .map(|b| crate::dialects::okf::list_okf_completion_entries(&b.root))
                        .unwrap_or_default();
                    let links = active_path
                        .as_deref()
                        .map(|target| collect_backlinks(&root, target))
                        .unwrap_or_default();
                    let mentions = active_path
                        .as_deref()
                        .map(|target| collect_unlinked_mentions(&root, target))
                        .unwrap_or_default();
                    let tags = collect_vault_tags(&root);
                    let git_info = crate::git::query_workspace_git_info(&root);
                    let query_index = crate::query::build_vault_query_index(&root, okf_enabled);
                    (index, okf, okf_entries, links, mentions, tags, git_info, query_index)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut snap = CompletionSnapshot::from_vault(Some(&vault_index), &tags);
                snap.okf_entries = okf_entries;
                if let Ok(mut guard) = this.completion_snapshot.write() {
                    *guard = snap;
                }
                this.vault_index = Some(vault_index);
                this.okf_bundle = okf_bundle;
                this.active_backlinks = backlinks;
                this.active_unlinked_mentions = unlinked;
                this.vault_tags = tags;
                this.git_info = git_info;
                this.vault_query_index = Some(query_index);
                cx.notify();
            });
        })
        .detach();
    }

    // ========================================================================
    // Vault & OKF Health Dashboard + Live Query Helpers
    // ========================================================================

    pub fn toggle_health_dashboard(&mut self, cx: &mut Context<Self>) {
        if self.health_dashboard_open {
            self.close_health_dashboard(cx);
        } else {
            self.health_dashboard_open = true;
            self.settings_open = false;
            self.graph_open = false;
            self.diff_view_open = false;
            self.refresh_vault_and_backlinks(cx);
            cx.notify();
        }
    }

    pub fn close_health_dashboard(&mut self, cx: &mut Context<Self>) {
        if self.health_dashboard_open {
            self.health_dashboard_open = false;
            cx.notify();
        }
    }

    pub fn copy_live_query_markdown(&mut self, markdown: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(markdown));
        self.set_status("Copied live query table as GFM Markdown", cx);
    }

    fn reload_open_tab_if_matching(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let norm = normalize_path(path);
        let opts = self.settings.dialect_options();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|t| t.path.as_deref().is_some_and(|p| normalize_path(p) == norm))
            && let Ok(fresh) = std::fs::read_to_string(&norm)
        {
            tab.update_content_and_reparse_with_options(fresh, opts);
            tab.mark_saved();
            tab.sync_editor_value(window, cx);
        }
    }

    pub fn health_repair_touch_stale(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match crate::query::repair_touch_stale_note(&path, 90) {
            Ok(next_date) => {
                self.reload_open_tab_if_matching(&path, window, cx);
                self.refresh_vault_and_backlinks(cx);
                self.set_status(format!("Extended stale_after to {next_date}"), cx);
            }
            Err(err) => self.set_status(format!("Repair failed: {err}"), cx),
        }
    }

    pub fn health_repair_create_note(
        &mut self,
        source_path: PathBuf,
        target_raw: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((root, is_okf)) = self
            .vault_query_index
            .as_ref()
            .map(|idx| (idx.root.clone(), idx.is_okf_bundle))
        else {
            return;
        };
        match crate::query::repair_create_missing_note(&root, is_okf, &source_path, &target_raw) {
            Ok(created) => {
                self.explorer.refresh();
                self.refresh_vault_and_backlinks(cx);
                self.close_health_dashboard(cx);
                self.open_file_path(created, window, cx);
                self.set_status(format!("Created missing note for `{target_raw}`"), cx);
            }
            Err(err) => self.set_status(format!("Create failed: {err}"), cx),
        }
    }

    pub fn health_repair_add_to_index(
        &mut self,
        note_path: PathBuf,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((root, is_okf)) = self
            .vault_query_index
            .as_ref()
            .map(|idx| (idx.root.clone(), idx.is_okf_bundle))
        else {
            return;
        };
        match crate::query::repair_add_to_index(&root, is_okf, &note_path, &title) {
            Ok(index_path) => {
                self.reload_open_tab_if_matching(&index_path, window, cx);
                self.refresh_vault_and_backlinks(cx);
                self.set_status(format!("Linked `{title}` in index"), cx);
            }
            Err(err) => self.set_status(format!("Index update failed: {err}"), cx),
        }
    }

    pub fn health_repair_index_all_unindexed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((root, is_okf, items)) = self.vault_query_index.as_ref().map(|idx| {
            (
                idx.root.clone(),
                idx.is_okf_bundle,
                idx.health.unindexed_concepts.clone(),
            )
        }) else {
            return;
        };
        let mut added = 0usize;
        let mut last_idx_path = None;
        for item in items {
            if let Ok(p) = crate::query::repair_add_to_index(&root, is_okf, &item.path, &item.title)
            {
                added += 1;
                last_idx_path = Some(p);
            }
        }
        if let Some(p) = last_idx_path {
            self.reload_open_tab_if_matching(&p, window, cx);
        }
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Added {added} concept(s) to index.md"), cx);
    }

    // ========================================================================
    // Daily Notes, Templates, Unlinked Mentions & YAML Properties (Milestone 4)
    // ========================================================================

    pub fn open_daily_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.default_vault_dir() else {
            self.set_status("Open a workspace folder first to use Daily Notes", cx);
            return;
        };
        match crate::vault_ops::open_or_create_daily_note(
            &root,
            &self.settings.daily_notes_folder,
            &self.settings.templates_folder,
        ) {
            Ok((path, created)) => {
                self.explorer.refresh();
                self.explorer.reveal_path(&path);
                self.open_file_path(path.clone(), window, cx);
                if created {
                    self.set_view_mode(ViewMode::Split, window, cx);
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.set_status(
                    if created {
                        format!("Created Daily Note {name}")
                    } else {
                        format!("Opened Daily Note {name}")
                    },
                    cx,
                );
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn insert_template_from_file(
        &mut self,
        template_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(raw) = std::fs::read_to_string(&template_path) else {
            self.set_status(format!("Failed to read template {}", template_path.display()), cx);
            return;
        };
        let title = self
            .active_tab()
            .map(|t| t.title.trim_end_matches(".md").to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        let dt = crate::vault_ops::current_local_datetime();
        let expanded = crate::vault_ops::expand_template_vars(&raw, &title, &dt);

        if self.active_tab().is_none() {
            self.new_untitled_tab(window, cx);
        }
        if let Some(tab) = self.active_tab()
            && matches!(tab.mode, ViewMode::View)
        {
            self.set_view_mode(ViewMode::Split, window, cx);
        }
        if let Some(editor) = self.active_tab().and_then(|t| t.editor.clone()) {
            editor.update(cx, |state, cx| {
                state.replace(expanded, window, cx);
            });
            let tpl_name = template_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            self.set_status(format!("Inserted template `{tpl_name}`"), cx);
        }
    }

    pub fn create_and_open_starter_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.default_vault_dir() else {
            self.set_status("Open a workspace folder first", cx);
            return;
        };
        match crate::vault_ops::create_starter_template(&root, &self.settings.templates_folder) {
            Ok(path) => {
                self.explorer.refresh();
                self.open_file_path(path, window, cx);
                self.set_view_mode(ViewMode::Split, window, cx);
                self.set_status("Created starter Daily.md template", cx);
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn convert_unlinked_mention(
        &mut self,
        mention: UnlinkedMention,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source_path = PathBuf::from(&mention.source_file);
        match crate::dialects::obsidian::link_unlinked_mention(&mention) {
            Ok(link_str) => {
                // Reload the modified source note if it is currently open in a clean tab.
                for tab in &mut self.tabs {
                    if !tab.is_dirty()
                        && tab
                            .path
                            .as_deref()
                            .is_some_and(|p| paths_equal(p, &source_path))
                        && let Ok(fresh) = std::fs::read_to_string(&source_path)
                    {
                        let stamp = DiskStamp::for_path(&source_path);
                        tab.apply_external_disk_content(fresh, stamp);
                        tab.sync_editor_value(window, cx);
                    }
                }
                self.refresh_vault_and_backlinks(cx);
                self.set_status(
                    format!("Linked mention in {} -> {link_str}", mention.source_rel),
                    cx,
                );
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn start_add_frontmatter_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab().is_none() {
            return;
        }
        self.frontmatter_edit_key = None;
        self.frontmatter_edit_input = None;
        self.frontmatter_edit_sub = None;
        if let Some(tab) = self.active_tab_mut() {
            tab.frontmatter_expanded = true;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("key = value (e.g. tags = [rust, notes] or status = draft)")
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_frontmatter_property(window, cx);
            }
        });
        input.update(cx, |st, cx| st.focus(window, cx));
        self.frontmatter_add_open = true;
        self.frontmatter_add_input = Some(input);
        self.frontmatter_add_sub = Some(sub);
        cx.notify();
    }

    pub fn cancel_frontmatter_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.frontmatter_add_open = false;
        self.frontmatter_add_input = None;
        self.frontmatter_add_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn start_edit_frontmatter_property(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        self.frontmatter_add_open = false;
        self.frontmatter_add_input = None;
        self.frontmatter_add_sub = None;

        let content = self.tabs[tab_idx].content.clone();
        match crate::workspace::inspect_frontmatter_property_edit_mode(&content, key) {
            crate::workspace::FrontmatterPropertyEditMode::Inline(initial_value) => {
                self.tabs[tab_idx].frontmatter_expanded = true;
                let input = cx.new(|cx| {
                    let mut st = InputState::new(window, cx).placeholder("Enter value…");
                    if !initial_value.is_empty() {
                        st.set_value(initial_value, window, cx);
                    }
                    st
                });
                let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.submit_edit_frontmatter_property(window, cx);
                    }
                });
                input.update(cx, |st, cx| st.focus(window, cx));
                self.frontmatter_edit_key = Some(key.to_string());
                self.frontmatter_edit_input = Some(input);
                self.frontmatter_edit_sub = Some(sub);
                cx.notify();
            }
            crate::workspace::FrontmatterPropertyEditMode::StructuredYaml { line } => {
                self.frontmatter_edit_key = None;
                self.frontmatter_edit_input = None;
                self.frontmatter_edit_sub = None;
                if matches!(self.tabs[tab_idx].mode, ViewMode::View) {
                    self.set_view_mode(ViewMode::Split, window, cx);
                } else {
                    self.ensure_active_editor_subscribed(window, cx);
                }
                if let Some(editor) = self.active_tab().and_then(|t| t.editor.clone()) {
                    editor.update(cx, |st, cx| st.focus(window, cx));
                }
                self.set_status(
                    format!(
                        "Structured YAML `{key}` (line {line}) — edit directly in the YAML frontmatter pane"
                    ),
                    cx,
                );
            }
        }
    }

    pub fn cancel_edit_frontmatter_property(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.frontmatter_edit_key = None;
        self.frontmatter_edit_input = None;
        self.frontmatter_edit_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn submit_edit_frontmatter_property(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.frontmatter_edit_key.take() else {
            return;
        };
        let val = self
            .frontmatter_edit_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.frontmatter_edit_input = None;
        self.frontmatter_edit_sub = None;
        window.focus(&self.focus_handle, cx);

        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let content = self.tabs[tab_idx].content.clone();
        let (updated, _) =
            crate::workspace::mutate_frontmatter(&content, &[(key.clone(), val)], &[]);
        let opts = self.settings.dialect_options();
        self.tabs[tab_idx].update_content_and_reparse_with_options(updated, opts);
        self.tabs[tab_idx].sync_editor_value(window, cx);
        if self.auto_save && self.tabs[tab_idx].path.is_some() {
            self.schedule_autosave(cx);
        }
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Updated property `{key}`"), cx);
    }

    pub fn submit_frontmatter_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .frontmatter_add_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.frontmatter_add_open = false;
        self.frontmatter_add_input = None;
        self.frontmatter_add_sub = None;
        window.focus(&self.focus_handle, cx);

        if raw.is_empty() {
            cx.notify();
            return;
        }
        let parsed = raw
            .split_once('=')
            .or_else(|| raw.split_once(':'))
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()));
        let Some((key, val)) = parsed.filter(|(k, _)| !k.is_empty()) else {
            self.set_status("Use format `key = value` or `key: value`", cx);
            return;
        };

        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let content = self.tabs[tab_idx].content.clone();
        let (updated, _) =
            crate::workspace::mutate_frontmatter(&content, &[(key.clone(), val)], &[]);
        let opts = self.settings.dialect_options();
        self.tabs[tab_idx].update_content_and_reparse_with_options(updated, opts);
        self.tabs[tab_idx].sync_editor_value(window, cx);
        if self.auto_save && self.tabs[tab_idx].path.is_some() {
            self.schedule_autosave(cx);
        }
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Updated property `{key}`"), cx);
    }

    pub fn delete_frontmatter_property(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .frontmatter_edit_key
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case(key))
        {
            self.frontmatter_edit_key = None;
            self.frontmatter_edit_input = None;
            self.frontmatter_edit_sub = None;
        }
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let content = self.tabs[tab_idx].content.clone();
        let (updated, _) =
            crate::workspace::mutate_frontmatter(&content, &[], &[key.to_string()]);
        let opts = self.settings.dialect_options();
        self.tabs[tab_idx].update_content_and_reparse_with_options(updated, opts);
        self.tabs[tab_idx].sync_editor_value(window, cx);
        if self.auto_save && self.tabs[tab_idx].path.is_some() {
            self.schedule_autosave(cx);
        }
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Removed property `{key}`"), cx);
    }

    // ========================================================================
    // Interactive GPU Vault Graph View (Milestone 5)
    // ========================================================================

    pub fn toggle_graph_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.graph_open = !self.graph_open;
        if self.graph_open {
            self.diff_view_open = false;
            self.settings_open = false;
            if self.graph_filter_input.is_none() {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter notes…"));
                let sub = cx.subscribe_in(&input, window, |_this, _, event, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                });
                self.graph_filter_input = Some(input);
                self.graph_filter_sub = Some(sub);
            }
            self.refresh_vault_graph(cx);
        }
        cx.notify();
    }

    pub fn refresh_vault_graph(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.default_vault_dir() else {
            self.vault_graph = Some(VaultGraphLayout::default());
            cx.notify();
            return;
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let layout = bg
                .spawn(async move { build_vault_graph_layout(&root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                // Default to hiding OKF index.md/log.md hubs when there are rich concept-to-concept links
                if layout.is_okf_bundle && this.vault_graph.is_none() {
                    let concept_edges = layout
                        .edges
                        .iter()
                        .filter(|e| {
                            !e.broken
                                && !layout.nodes[e.from].is_catalog_hub()
                                && !layout.nodes[e.to].is_catalog_hub()
                        })
                        .count();
                    this.graph_hide_indexes = concept_edges >= (layout.nodes.len() / 2).max(1);
                }
                this.vault_graph = Some(layout);
                this.graph_hovered_node = None;
                cx.notify();
            });
        })
        .detach();
    }

    // ========================================================================
    // Back / Forward Navigation, Bookmarks & Tag Tree Expansion
    // ========================================================================

    pub fn navigate_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.nav_history.go_back() else {
            return;
        };
        self.apply_nav_entry(target, window, cx);
    }

    pub fn navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.nav_history.go_forward() else {
            return;
        };
        self.apply_nav_entry(target, window, cx);
    }

    fn apply_nav_entry(
        &mut self,
        entry: crate::state::NavEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !entry.path.is_file() {
            self.set_status(format!("File no longer exists: {}", entry.path.display()), cx);
            return;
        }
        self.navigating_history = true;
        self.open_file_path(entry.path, window, cx);
        self.navigating_history = false;
        if let Some(heading) = entry.heading {
            self.scroll_to_heading_query(&heading, cx);
            self.schedule_deferred_jump(Some(heading), None, cx);
        }
    }

    pub fn toggle_bookmark_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        self.explorer_context_menu = None;
        let added = self.bookmarks.toggle(path);
        self.persist_bookmarks_async(cx);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        self.set_status(
            if added {
                format!("Bookmarked {name}")
            } else {
                format!("Removed bookmark: {name}")
            },
            cx,
        );
    }

    pub fn toggle_active_bookmark(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.active_tab().and_then(|t| t.path.clone()) {
            self.toggle_bookmark_path(&path, cx);
        } else {
            self.set_status("Save this tab before bookmarking", cx);
        }
    }

    pub fn remove_bookmark(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.bookmarks.remove(path) {
            self.persist_bookmarks_async(cx);
            cx.notify();
        }
    }

    pub fn clear_bookmarks(&mut self, cx: &mut Context<Self>) {
        let cleared = self.bookmarks.clear();
        if cleared > 0 {
            self.persist_bookmarks_async(cx);
            self.set_status(format!("Cleared {cleared} bookmark(s)"), cx);
        }
    }

    pub fn toggle_tag_expanded(&mut self, full_tag: &str, cx: &mut Context<Self>) {
        let key = full_tag.to_ascii_lowercase();
        if !self.expanded_tags.remove(&key) {
            self.expanded_tags.insert(key);
        }
        cx.notify();
    }

    fn persist_bookmarks_async(&self, cx: &mut Context<Self>) {
        let snapshot = self.bookmarks.clone();
        cx.background_executor()
            .spawn(async move {
                snapshot.save();
            })
            .detach();
    }

    // ========================================================================
    // Editor Formatting Hotkeys & Clipboard Image Paste (Milestone 3)
    // ========================================================================

    pub fn apply_editor_wrap(
        &mut self,
        prefix: &str,
        suffix: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.active_tab().and_then(|t| t.editor.clone()) else {
            return;
        };
        editor.update(cx, |state, cx| {
            let range = state.selected_range();
            let full = state.value().to_string();
            let start = range.start.min(full.len());
            let end = range.end.min(full.len()).max(start);
            let selected = &full[start..end];
            let replacement = format_wrapped_selection(selected, prefix, suffix, placeholder);
            state.replace(replacement, window, cx);
        });
    }

    pub fn apply_editor_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.active_tab().and_then(|t| t.editor.clone()) else {
            return;
        };
        editor.update(cx, |state, cx| {
            let range = state.selected_range();
            let full = state.value().to_string();
            let start = range.start.min(full.len());
            let end = range.end.min(full.len()).max(start);
            let replacement = format_link_selection(&full[start..end]);
            state.replace(replacement, window, cx);
        });
    }

    pub fn toggle_editor_task_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) else {
            return;
        };
        let (updated, _new_cursor) = {
            let st = editor.read(cx);
            toggle_checkbox_on_cursor_line(st.value().as_ref(), st.cursor())
        };
        let opts = self.settings.dialect_options();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.update_content_and_reparse_with_options(updated, opts);
            tab.sync_editor_value_undoable(window, cx);
        }
        if self.auto_save && self.tabs.get(tab_idx).is_some_and(|t| t.path.is_some()) {
            self.schedule_autosave(cx);
        }
        cx.notify();
    }

    /// Reads a PNG/DIB screenshot from the Windows clipboard, saves it into `<note_dir>/assets/`,
    /// and inserts the Markdown image embed at the active editor caret. Returns `true` if handled.
    pub fn try_paste_clipboard_image(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let png_bytes = match crate::clipboard_img::read_clipboard_image_png() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return false,
            Err(err) => {
                self.set_status(format!("Image paste failed: {err}"), cx);
                return false;
            }
        };

        let Some(base_dir) = self
            .active_tab()
            .and_then(|t| t.path.as_ref())
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.explorer.root.clone())
        else {
            self.set_status("Save this note or open a folder before pasting images", cx);
            return true;
        };

        let saved_path = match crate::clipboard_img::save_pasted_png_in_dir(
            &base_dir,
            &self.settings.editor_assets_folder,
            &png_bytes,
        ) {
            Ok(p) => p,
            Err(err) => {
                self.set_status(err, cx);
                return true;
            }
        };

        let md_snippet = format_pasted_image_markdown(
            &saved_path,
            &base_dir,
            self.settings.editor_paste_obsidian_embed,
        );

        if let Some(tab) = self.active_tab()
            && matches!(tab.mode, ViewMode::View)
        {
            self.set_view_mode(ViewMode::Split, window, cx);
        }

        if let Some(editor) = self.active_tab().and_then(|t| t.editor.clone()) {
            editor.update(cx, |state, cx| {
                state.replace(md_snippet.clone(), window, cx);
            });
        }
        self.explorer.refresh();
        self.refresh_vault_and_backlinks(cx);
        self.set_status(format!("Pasted image -> {md_snippet}"), cx);
        true
    }

    /// Unified paste handler for Markdown editors:
    /// 1. When clipboard has no plain text, attempts PNG/DIB screenshot paste.
    /// 2. When `smart_paste_html` is enabled and clipboard has rich HTML tables or links,
    ///    converts them into clean GFM Markdown automatically.
    pub fn handle_editor_paste(
        &mut self,
        clip: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if clip.text().is_none_or(|t| t.is_empty()) {
            return self.try_paste_clipboard_image(window, cx);
        }
        if self.settings.smart_paste_html {
            return self.try_smart_paste_html(window, cx);
        }
        false
    }

    /// Reads rich `CF_HTML` from the Windows clipboard and inserts clean GFM Markdown if it
    /// contains structured tables or hyperlinks. Returns `true` if handled.
    pub fn try_smart_paste_html(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(raw_html) = crate::clipboard_img::read_clipboard_html() else {
            return false;
        };
        let Some(md) = crate::clipboard_img::html_to_smart_markdown(&raw_html) else {
            return false;
        };
        let Some(tab_idx) = self.focused_tab_index() else {
            return false;
        };
        if let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) {
            editor.update(cx, |state, cx| {
                state.replace(md.clone(), window, cx);
            });
            self.set_status("Smart-pasted rich HTML as GFM Markdown", cx);
            return true;
        }
        false
    }

    /// Handles native OS file/folder drag-and-drop onto the VMD window:
    /// - Folders open as the active workspace root
    /// - Images copy into the configurable `assets/` folder and insert Markdown/Obsidian embeds
    /// - Markdown/text files open directly as tabs
    pub fn handle_external_paths_drop(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let mut opened_docs = 0usize;
        let mut embedded_images = 0usize;
        let mut dropped_snippets: Vec<String> = Vec::new();

        for raw_path in paths {
            if raw_path.is_dir() {
                self.open_folder_path(raw_path.clone(), cx);
                self.set_status(
                    format!(
                        "Opened dropped folder `{}`",
                        raw_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| raw_path.display().to_string())
                    ),
                    cx,
                );
                continue;
            }

            if crate::clipboard_img::is_supported_image_path(raw_path) {
                let base_dir = self
                    .focused_tab_index()
                    .and_then(|i| self.tabs.get(i))
                    .and_then(|t| t.path.as_ref())
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                    .or_else(|| self.explorer.root.clone());
                if let Some(base) = base_dir {
                    match crate::clipboard_img::save_dropped_image(
                        &base,
                        &self.settings.editor_assets_folder,
                        raw_path,
                    ) {
                        Ok(saved) => {
                            let snippet = format_pasted_image_markdown(
                                &saved,
                                &base,
                                self.settings.editor_paste_obsidian_embed,
                            );
                            dropped_snippets.push(snippet);
                            embedded_images += 1;
                        }
                        Err(err) => self.set_status(err, cx),
                    }
                } else {
                    self.set_status("Save note or open a folder before dropping images", cx);
                }
                continue;
            }

            if raw_path.is_file() {
                self.open_file_path(raw_path.clone(), window, cx);
                opened_docs += 1;
            }
        }

        if !dropped_snippets.is_empty() {
            let combined = dropped_snippets.join("\n");
            if let Some(tab_idx) = self.focused_tab_index() {
                if self
                    .tabs
                    .get(tab_idx)
                    .is_some_and(|t| t.mode == ViewMode::View)
                    && self.active_pane == ActivePane::Primary
                {
                    self.set_view_mode(ViewMode::Split, window, cx);
                }
                self.ensure_editor_subscribed_for_tab(tab_idx, window, cx);
                if let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) {
                    editor.update(cx, |st, cx| {
                        st.replace(combined, window, cx);
                    });
                }
            }
            self.explorer.refresh();
            self.refresh_vault_and_backlinks(cx);
            self.set_status(
                format!(
                    "Embedded {} dropped image{} into `{}/`",
                    embedded_images,
                    if embedded_images == 1 { "" } else { "s" },
                    self.settings.editor_assets_folder
                ),
                cx,
            );
        } else if opened_docs > 0 {
            self.set_status(
                format!(
                    "Opened {} dropped file{}",
                    opened_docs,
                    if opened_docs == 1 { "" } else { "s" }
                ),
                cx,
            );
        }
    }

    // ========================================================================
    // Smart GFM Markdown Table Tools (Sort, Copy CSV/TSV/MD, Format, Tab Nav)
    // ========================================================================

    pub fn toggle_table_sort(
        &mut self,
        tab_id: u64,
        block_idx: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) {
        let key = (tab_id, block_idx);
        let next = match self.table_sorts.get(&key).copied() {
            Some((c, true)) if c == col => Some((col, false)),
            Some((c, false)) if c == col => None,
            _ => Some((col, true)),
        };
        if let Some(state) = next {
            self.table_sorts.insert(key, state);
        } else {
            self.table_sorts.remove(&key);
        }
        cx.notify();
    }

    pub fn clear_table_sort(&mut self, tab_id: u64, block_idx: usize, cx: &mut Context<Self>) {
        if self.table_sorts.remove(&(tab_id, block_idx)).is_some() {
            cx.notify();
        }
    }

    pub fn copy_table_export(
        &mut self,
        table: &crate::markdown::Table,
        row_order: &[usize],
        format: crate::editor_tools::TableExportFormat,
        cx: &mut Context<Self>,
    ) {
        let text = match format {
            crate::editor_tools::TableExportFormat::Csv => {
                crate::editor_tools::table_to_csv(table, row_order)
            }
            crate::editor_tools::TableExportFormat::Tsv => {
                crate::editor_tools::table_to_tsv(table, row_order)
            }
            crate::editor_tools::TableExportFormat::Markdown => {
                crate::editor_tools::table_to_markdown(table, row_order)
            }
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_status(format!("Copied table as {}", format.label()), cx);
    }

    fn focused_tab_index(&self) -> Option<usize> {
        if self.active_pane == ActivePane::Secondary && self.secondary_tab_index.is_some() {
            self.secondary_tab_index
        } else {
            self.active_tab_index
        }
    }

    pub fn format_table_in_focused_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.focused_tab_index() else {
            return;
        };
        let (content, cursor_byte) = {
            let Some(tab) = self.tabs.get(tab_idx) else {
                return;
            };
            if let Some(editor) = &tab.editor {
                let st = editor.read(cx);
                (st.value().to_string(), st.cursor())
            } else {
                (tab.content.clone(), 0)
            }
        };

        let Some((formatted, new_cursor, count)) =
            crate::editor_tools::format_gfm_table_at_cursor(&content, cursor_byte)
        else {
            self.set_status("No GFM Markdown table found to format", cx);
            return;
        };

        let opts = self.settings.dialect_options();
        let editor_opt = if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.update_content_and_reparse_with_options(formatted.clone(), opts);
            tab.sync_editor_value_undoable(window, cx);
            tab.editor.clone()
        } else {
            None
        };
        if let Some(editor) = editor_opt {
            let pos = crate::editor_tools::byte_offset_to_lsp_pos(&formatted, new_cursor);
            editor.update(cx, |st, cx| {
                st.set_cursor_position(pos, window, cx);
            });
        }
        if self.auto_save && self.tabs.get(tab_idx).is_some_and(|t| t.path.is_some()) {
            self.schedule_autosave(cx);
        }
        self.set_status(
            format!(
                "Formatted {} Markdown table{}",
                count,
                if count == 1 { "" } else { "s" }
            ),
            cx,
        );
    }

    pub fn insert_table_in_focused_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_sized_table_in_focused_editor(3, 2, window, cx);
    }

    pub fn toggle_table_picker(&mut self, cx: &mut Context<Self>) {
        self.table_picker_open = !self.table_picker_open;
        if self.table_picker_open {
            self.table_picker_hover = (3, 3);
            self.palette_mode = None;
            self.theme_picker_open = false;
            self.shortcuts_help_open = false;
        }
        cx.notify();
    }

    pub fn close_table_picker(&mut self, cx: &mut Context<Self>) {
        if self.table_picker_open {
            self.table_picker_open = false;
            cx.notify();
        }
    }

    pub fn set_table_picker_hover(&mut self, cols: usize, rows: usize, cx: &mut Context<Self>) {
        let clamped = (
            cols.clamp(1, crate::ui::table_editor::GRID_MAX_COLS),
            rows.clamp(1, crate::ui::table_editor::GRID_MAX_ROWS),
        );
        if self.table_picker_hover != clamped {
            self.table_picker_hover = clamped;
            cx.notify();
        }
    }

    /// Inserts an aligned GFM table with `cols` columns and `body_rows` body rows at the cursor.
    pub fn insert_sized_table_in_focused_editor(
        &mut self,
        cols: usize,
        body_rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table_picker_open = false;
        let Some(tab_idx) = self.focused_tab_index() else {
            return;
        };
        let in_secondary =
            self.active_pane == ActivePane::Secondary && self.secondary_tab_index == Some(tab_idx);
        if in_secondary {
            if self.secondary_mode == ViewMode::View {
                self.set_secondary_mode(ViewMode::Edit, window, cx);
            }
        } else if self
            .tabs
            .get(tab_idx)
            .is_some_and(|t| t.mode == ViewMode::View)
        {
            self.set_view_mode(ViewMode::Split, window, cx);
        }
        self.ensure_editor_subscribed_for_tab(tab_idx, window, cx);

        let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) else {
            return;
        };
        let (content, cursor_byte) = {
            let st = editor.read(cx);
            (st.value().to_string(), st.cursor())
        };
        let clamped = cursor_byte.min(content.len());
        let needs_leading_nl = clamped > 0 && !content[..clamped].ends_with('\n');
        let table_md = crate::editor_tools::default_markdown_table(cols, body_rows);
        let snippet = if needs_leading_nl {
            format!("\n\n{table_md}\n")
        } else {
            format!("{table_md}\n")
        };
        let mut updated = String::with_capacity(content.len() + snippet.len());
        updated.push_str(&content[..clamped]);
        updated.push_str(&snippet);
        updated.push_str(&content[clamped..]);

        // Place caret inside first header cell (`| Column 1 |`)
        let new_cursor = clamped + if needs_leading_nl { 4 } else { 2 };
        let pos = crate::editor_tools::byte_offset_to_lsp_pos(&updated, new_cursor);
        let opts = self.settings.dialect_options();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.syncing_editor = true;
        }
        editor.update(cx, |st, cx| {
            // `insert()` records an atomic undo entry (unlike `set_value()`) and preserves scroll.
            st.insert(snippet, window, cx);
            st.set_cursor_position(pos, window, cx);
            st.focus(window, cx);
        });
        let final_text = editor.read(cx).value().to_string();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.syncing_editor = false;
            tab.update_content_and_reparse_with_options(final_text, opts);
        }
        if self.auto_save && self.tabs.get(tab_idx).is_some_and(|t| t.path.is_some()) {
            self.schedule_autosave(cx);
        }
        self.set_status(
            format!("Inserted {}×{} Markdown table", cols, body_rows + 1),
            cx,
        );
    }

    /// Applies a structural `TableEditOp` from the auto-appearing Contextual Table Toolbar.
    pub fn apply_table_edit_op_in_focused_editor(
        &mut self,
        op: crate::editor_tools::TableEditOp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.focused_tab_index() else {
            return;
        };
        let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) else {
            return;
        };
        let (content, cursor_byte) = {
            let st = editor.read(cx);
            (st.value().to_string(), st.cursor())
        };
        let Some((updated, new_cursor)) =
            crate::editor_tools::apply_table_edit_op(&content, cursor_byte, op)
        else {
            return;
        };
        let opts = self.settings.dialect_options();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.update_content_and_reparse_with_options(updated.clone(), opts);
            tab.sync_editor_value_undoable(window, cx);
        }
        let pos = crate::editor_tools::byte_offset_to_lsp_pos(&updated, new_cursor);
        editor.update(cx, |st, cx| {
            st.set_cursor_position(pos, window, cx);
            st.focus(window, cx);
        });
        if self.auto_save && self.tabs.get(tab_idx).is_some_and(|t| t.path.is_some()) {
            self.schedule_autosave(cx);
        }
        cx.notify();
    }

    // ========================================================================
    // Visual Inline Spreadsheet-Style Table Editor (View Mode)
    // ========================================================================

    pub fn open_inline_table_editor(
        &mut self,
        tab_id: u64,
        block_idx: usize,
        source_range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        let start = source_range.start.min(tab.content.len());
        let end = source_range.end.min(tab.content.len());
        if start >= end || !tab.content.is_char_boundary(start) || !tab.content.is_char_boundary(end)
        {
            return;
        }
        // Expand `start` back to start-of-line to preserve any leading indentation cleanly
        let line_start = tab.content[..start].rfind('\n').map_or(0, |i| i + 1);
        let raw_slice = &tab.content[line_start..end];
        let trimmed_slice = raw_slice.trim_end_matches(['\r', '\n']);
        let exact_end = line_start + trimmed_slice.len();
        let first_line = trimmed_slice.lines().next().unwrap_or("");
        let indent_len = first_line.len() - first_line.trim_start().len();
        let indent = first_line[..indent_len].to_string();

        let Some((headers, alignments, rows, spans)) =
            crate::editor_tools::parse_table_grid_any(trimmed_slice)
        else {
            self.set_status("Could not parse table for inline editing", cx);
            return;
        };

        let initial_val = headers.first().cloned().unwrap_or_default();
        let cell_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_val));
        let cell_sub = cx.subscribe_in(&cell_input, window, |this, inp, ev, _window, cx| {
            if matches!(ev, InputEvent::Change) {
                let val = inp.read(cx).value().to_string();
                if let Some(st) = this.inline_table_editor.as_mut() {
                    let (r, c) = st.active_cell;
                    if r == 0 {
                        if let Some(slot) = st.headers.get_mut(c) {
                            *slot = val;
                        }
                    } else if let Some(row) = st.rows.get_mut(r - 1)
                        && let Some(slot) = row.get_mut(c)
                    {
                        *slot = val;
                    }
                }
            }
        });
        cell_input.update(cx, |st, cx| st.focus(window, cx));

        self.inline_table_editor = Some(InlineTableEditorState {
            tab_id,
            block_idx,
            source_range: line_start..exact_end,
            indent,
            headers,
            alignments,
            rows,
            spans,
            active_cell: (0, 0),
            selection_anchor: None,
            dragging_selection: false,
            cell_input,
            _cell_sub: cell_sub,
        });
        cx.notify();
    }

    fn inline_table_sync_input_to_active_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.inline_table_editor.as_ref() else {
            return;
        };
        let (r, c) = st.active_cell;
        let val = if r == 0 {
            st.headers.get(c).cloned().unwrap_or_default()
        } else {
            st.rows
                .get(r - 1)
                .and_then(|row| row.get(c))
                .cloned()
                .unwrap_or_default()
        };
        let inp = st.cell_input.clone();
        inp.update(cx, |s, cx| {
            s.set_value(val, window, cx);
            s.focus(window, cx);
        });
    }

    pub fn inline_table_cell_mouse_down(
        &mut self,
        row: usize,
        col: usize,
        shift_held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut focus_input = true;
        if let Some(st) = self.inline_table_editor.as_mut() {
            let max_r = st.rows.len();
            let max_c = st.headers.len().saturating_sub(1);
            let target = (row.min(max_r), col.min(max_c));
            if shift_held {
                if st.selection_anchor.is_none() {
                    st.selection_anchor = Some(st.active_cell);
                }
                st.active_cell = target;
                st.dragging_selection = false;
                focus_input = st.selection_anchor == Some(st.active_cell);
            } else {
                st.active_cell = target;
                st.selection_anchor = Some(target);
                st.dragging_selection = true;
                focus_input = true;
            }
        }
        if focus_input {
            self.inline_table_sync_input_to_active_cell(window, cx);
        }
        cx.notify();
    }

    pub fn inline_table_cell_hover_drag(
        &mut self,
        row: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(st) = self.inline_table_editor.as_mut()
            && st.dragging_selection
        {
            let max_r = st.rows.len();
            let max_c = st.headers.len().saturating_sub(1);
            let target = (row.min(max_r), col.min(max_c));
            if st.active_cell != target {
                st.active_cell = target;
                cx.notify();
            }
        }
    }

    pub fn inline_table_end_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(st) = self.inline_table_editor.as_mut()
            && st.dragging_selection
        {
            st.dragging_selection = false;
            if st.selection_anchor == Some(st.active_cell) {
                st.selection_anchor = None;
            }
            cx.notify();
        }
    }

    pub fn inline_table_merge_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut status: Option<String> = None;
        if let Some(st) = self.inline_table_editor.as_mut() {
            if let Some((r1, c1, r2, c2)) = st.selected_merge_rect() {
                if crate::editor_tools::merge_table_cells(
                    &mut st.headers,
                    &mut st.rows,
                    &mut st.spans,
                    r1,
                    c1,
                    r2,
                    c2,
                ) {
                    st.active_cell = (r1, c1);
                    st.selection_anchor = None;
                    st.dragging_selection = false;
                    status = Some(format!("Merged {}×{} cells", c2 - c1 + 1, r2 - r1 + 1));
                }
            } else if st
                .visual_selection_bounds()
                .is_some_and(|(r1, _, r2, _)| r1 == 0 && r2 > 0)
            {
                status = Some("Cannot merge header cells with body rows".to_string());
            } else {
                status = Some("Shift+Click or drag across 2+ cells to merge".to_string());
            }
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        if let Some(msg) = status {
            self.set_status(msg, cx);
        }
        cx.notify();
    }

    pub fn inline_table_unmerge_active(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut split_count = 0usize;
        if let Some(st) = self.inline_table_editor.as_mut() {
            if let Some((r1, c1, r2, c2)) = st.selected_merge_rect() {
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        if crate::editor_tools::unmerge_table_cell(&mut st.spans, r, c) {
                            split_count += 1;
                        }
                    }
                }
            } else {
                let (r, c) = st.active_cell;
                if crate::editor_tools::unmerge_table_cell(&mut st.spans, r, c) {
                    split_count = 1;
                }
            }
            st.selection_anchor = None;
            st.dragging_selection = false;
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        if split_count > 0 {
            self.set_status(
                if split_count == 1 {
                    "Un-merged cell".to_string()
                } else {
                    format!("Un-merged {split_count} cells")
                },
                cx,
            );
        }
        cx.notify();
    }

    pub fn inline_table_step_cell(
        &mut self,
        forward: bool,
        vertical: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(st) = self.inline_table_editor.as_mut() {
            st.selection_anchor = None;
            st.dragging_selection = false;
            let cols = st.headers.len().max(1);
            let total_rows = st.rows.len() + 1;
            let (mut r, mut c) = st.active_cell;
            let cur_span = st.span_at(r, c);
            if vertical {
                if forward {
                    let next_r = r + cur_span.map_or(1, |s| s.rowspan);
                    if next_r < total_rows {
                        r = next_r;
                    } else {
                        st.rows.push(vec![String::new(); cols]);
                        r = st.rows.len();
                    }
                } else {
                    r = r.saturating_sub(1);
                }
                // Snap to anchor if landing inside a merged cell
                if let Some(sp) = st.spans.iter().copied().find(|s| s.is_merged() && s.contains(r, c))
                {
                    r = sp.row;
                    c = sp.col;
                }
                st.active_cell = (r, c);
            } else if forward {
                let mut next_c = c + cur_span.map_or(1, |s| s.colspan);
                let mut next_r = r;
                loop {
                    if next_c >= cols {
                        next_c = 0;
                        next_r += 1;
                    }
                    if next_r >= total_rows {
                        st.rows.push(vec![String::new(); cols]);
                        st.active_cell = (st.rows.len(), 0);
                        break;
                    }
                    if !st.is_covered_non_anchor(next_r, next_c) {
                        st.active_cell = (next_r, next_c);
                        break;
                    }
                    next_c += 1;
                }
            } else {
                let mut prev_r = r;
                let mut prev_c = c;
                loop {
                    if prev_c > 0 {
                        prev_c -= 1;
                    } else if prev_r > 0 {
                        prev_r -= 1;
                        prev_c = cols - 1;
                    } else {
                        st.active_cell = (0, 0);
                        break;
                    }
                    if !st.is_covered_non_anchor(prev_r, prev_c) {
                        st.active_cell = (prev_r, prev_c);
                        break;
                    }
                }
            }
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        cx.notify();
    }

    pub fn inline_table_append_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(st) = self.inline_table_editor.as_mut() {
            let cols = st.headers.len().max(1);
            st.rows.push(vec![String::new(); cols]);
            st.active_cell = (st.rows.len(), 0);
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        cx.notify();
    }

    pub fn inline_table_append_col(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(st) = self.inline_table_editor.as_mut() {
            let next_c = st.headers.len();
            st.headers.push(format!("Column {}", next_c + 1));
            st.alignments.push(crate::markdown::ColumnAlign::None);
            for r in &mut st.rows {
                r.push(String::new());
            }
            st.active_cell = (0, next_c);
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        cx.notify();
    }

    pub fn inline_table_apply_op(
        &mut self,
        op: crate::editor_tools::TableEditOp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut warn_msg: Option<&'static str> = None;
        if let Some(st) = self.inline_table_editor.as_mut() {
            st.selection_anchor = None;
            st.dragging_selection = false;
            let (mut r, mut c) = st.active_cell;
            let cols = st.headers.len().max(1);
            match op {
                crate::editor_tools::TableEditOp::InsertRowAbove => {
                    let at = r.saturating_sub(1);
                    st.rows.insert(at, vec![String::new(); cols]);
                    crate::editor_tools::adjust_spans_for_row_insert(&mut st.spans, at + 1);
                    r = at + 1;
                }
                crate::editor_tools::TableEditOp::InsertRowBelow => {
                    let at = if r == 0 { 0 } else { r.min(st.rows.len()) };
                    st.rows.insert(at, vec![String::new(); cols]);
                    crate::editor_tools::adjust_spans_for_row_insert(&mut st.spans, at + 1);
                    r = at + 1;
                }
                crate::editor_tools::TableEditOp::MoveRowUp => {
                    if r >= 2 && r <= st.rows.len() {
                        let blocked = st.spans.iter().any(|s| {
                            s.rowspan > 1 && (s.contains(r, 0) || s.contains(r - 1, 0) || (s.row <= r && s.end_row() > r - 1))
                        });
                        if blocked {
                            warn_msg = Some("Un-merge vertical cells before reordering these rows");
                        } else {
                            st.rows.swap(r - 1, r - 2);
                            for sp in &mut st.spans {
                                if sp.row == r {
                                    sp.row = r - 1;
                                } else if sp.row == r - 1 {
                                    sp.row = r;
                                }
                            }
                            r -= 1;
                        }
                    }
                }
                crate::editor_tools::TableEditOp::MoveRowDown => {
                    if r >= 1 && r < st.rows.len() {
                        let blocked = st.spans.iter().any(|s| {
                            s.rowspan > 1 && (s.row <= r + 1 && s.end_row() > r)
                        });
                        if blocked {
                            warn_msg = Some("Un-merge vertical cells before reordering these rows");
                        } else {
                            st.rows.swap(r - 1, r);
                            for sp in &mut st.spans {
                                if sp.row == r {
                                    sp.row = r + 1;
                                } else if sp.row == r + 1 {
                                    sp.row = r;
                                }
                            }
                            r += 1;
                        }
                    }
                }
                crate::editor_tools::TableEditOp::DeleteRow => {
                    if r >= 1 && st.rows.len() > 1 {
                        let idx = (r - 1).min(st.rows.len() - 1);
                        st.rows.remove(idx);
                        crate::editor_tools::adjust_spans_for_row_delete(&mut st.spans, idx + 1);
                        r = r.min(st.rows.len());
                    } else if r >= 1 && st.rows.len() == 1 {
                        st.rows[0].fill(String::new());
                    }
                }
                crate::editor_tools::TableEditOp::InsertColLeft => {
                    let at = c.min(st.headers.len());
                    st.headers.insert(at, format!("Column {}", st.headers.len() + 1));
                    st.alignments.insert(at, crate::markdown::ColumnAlign::None);
                    for row in &mut st.rows {
                        row.insert(at, String::new());
                    }
                    crate::editor_tools::adjust_spans_for_col_insert(&mut st.spans, at);
                    c = at;
                }
                crate::editor_tools::TableEditOp::InsertColRight => {
                    let at = (c + 1).min(st.headers.len());
                    st.headers.insert(at, format!("Column {}", st.headers.len() + 1));
                    st.alignments.insert(at, crate::markdown::ColumnAlign::None);
                    for row in &mut st.rows {
                        row.insert(at, String::new());
                    }
                    crate::editor_tools::adjust_spans_for_col_insert(&mut st.spans, at);
                    c = at;
                }
                crate::editor_tools::TableEditOp::MoveColLeft => {
                    if c > 0 && c < st.headers.len() {
                        let blocked = st.spans.iter().any(|s| {
                            s.colspan > 1 && (s.col <= c && s.end_col() > c - 1)
                        });
                        if blocked {
                            warn_msg = Some("Un-merge horizontal cells before reordering these columns");
                        } else {
                            st.headers.swap(c, c - 1);
                            st.alignments.swap(c, c - 1);
                            for row in &mut st.rows {
                                row.swap(c, c - 1);
                            }
                            for sp in &mut st.spans {
                                if sp.col == c {
                                    sp.col = c - 1;
                                } else if sp.col == c - 1 {
                                    sp.col = c;
                                }
                            }
                            c -= 1;
                        }
                    }
                }
                crate::editor_tools::TableEditOp::MoveColRight => {
                    if c + 1 < st.headers.len() {
                        let blocked = st.spans.iter().any(|s| {
                            s.colspan > 1 && (s.col <= c + 1 && s.end_col() > c)
                        });
                        if blocked {
                            warn_msg = Some("Un-merge horizontal cells before reordering these columns");
                        } else {
                            st.headers.swap(c, c + 1);
                            st.alignments.swap(c, c + 1);
                            for row in &mut st.rows {
                                row.swap(c, c + 1);
                            }
                            for sp in &mut st.spans {
                                if sp.col == c {
                                    sp.col = c + 1;
                                } else if sp.col == c + 1 {
                                    sp.col = c;
                                }
                            }
                            c += 1;
                        }
                    }
                }
                crate::editor_tools::TableEditOp::DeleteCol => {
                    if st.headers.len() > 1 {
                        let at = c.min(st.headers.len() - 1);
                        st.headers.remove(at);
                        st.alignments.remove(at);
                        for row in &mut st.rows {
                            if at < row.len() {
                                row.remove(at);
                            }
                        }
                        crate::editor_tools::adjust_spans_for_col_delete(&mut st.spans, at);
                        c = at.min(st.headers.len() - 1);
                    }
                }
                crate::editor_tools::TableEditOp::DuplicateRow => {
                    if r == 0 {
                        st.rows.insert(0, st.headers.clone());
                        crate::editor_tools::adjust_spans_for_row_insert(&mut st.spans, 1);
                        r = 1;
                    } else {
                        let idx = (r - 1).min(st.rows.len().saturating_sub(1));
                        if let Some(cloned) = st.rows.get(idx).cloned() {
                            st.rows.insert(idx + 1, cloned);
                            crate::editor_tools::adjust_spans_for_row_insert(&mut st.spans, idx + 2);
                            r = idx + 2;
                        }
                    }
                }
                crate::editor_tools::TableEditOp::SetColAlign(align) => {
                    if let Some(slot) = st.alignments.get_mut(c) {
                        *slot = align;
                    }
                }
                crate::editor_tools::TableEditOp::SortByCol { ascending } => {
                    if st.spans.iter().any(|s| s.row >= 1 && s.is_merged()) {
                        warn_msg = Some("Un-merge body cells before sorting rows");
                    } else {
                        let col_i = c;
                        st.rows.sort_by(|a, b| {
                            let ta = a.get(col_i).map(String::as_str).unwrap_or("");
                            let tb = b.get(col_i).map(String::as_str).unwrap_or("");
                            let parse_num = |s: &str| -> Option<f64> {
                                let cleaned: String = s
                                    .trim()
                                    .chars()
                                    .filter(|ch| !matches!(ch, '$' | '€' | '£' | ',' | '%' | ' '))
                                    .collect();
                                if cleaned.is_empty() {
                                    None
                                } else {
                                    cleaned.parse::<f64>().ok()
                                }
                            };
                            let ord = match (parse_num(ta), parse_num(tb)) {
                                (Some(na), Some(nb)) => {
                                    na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
                                }
                                _ => ta
                                    .trim()
                                    .to_ascii_lowercase()
                                    .cmp(&tb.trim().to_ascii_lowercase()),
                            };
                            if ascending { ord } else { ord.reverse() }
                        });
                    }
                }
            }
            if let Some(sp) = st.spans.iter().copied().find(|s| s.is_merged() && s.contains(r, c)) {
                r = sp.row;
                c = sp.col;
            }
            st.active_cell = (r, c);
        }
        self.inline_table_sync_input_to_active_cell(window, cx);
        if let Some(msg) = warn_msg {
            self.set_status(msg, cx);
        }
        cx.notify();
    }

    pub fn commit_inline_table_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.inline_table_editor.take() else {
            return;
        };
        let Some(tab_idx) = self.tabs.iter().position(|t| t.id == st.tab_id) else {
            return;
        };
        let content = self.tabs[tab_idx].content.clone();
        let nl = if content.contains("\r\n") { "\r\n" } else { "\n" };
        let start = st.source_range.start.min(content.len());
        let end = st.source_range.end.min(content.len());
        if start <= end && content.is_char_boundary(start) && content.is_char_boundary(end) {
            let has_merged = st.has_merged_cells();
            let serialized = crate::editor_tools::serialize_table_with_spans(
                &st.headers,
                &st.alignments,
                &st.rows,
                &st.spans,
                &st.indent,
                nl,
            );
            let mut updated = String::with_capacity(content.len() + serialized.len());
            updated.push_str(&content[..start]);
            updated.push_str(&serialized);
            updated.push_str(&content[end..]);
            let opts = self.settings.dialect_options();
            self.tabs[tab_idx].update_content_and_reparse_with_options(updated, opts);
            self.tabs[tab_idx].sync_editor_value_undoable(window, cx);
            if self.auto_save && self.tabs[tab_idx].path.is_some() {
                self.schedule_autosave(cx);
            }
            self.set_status(
                if has_merged {
                    "Updated table (saved as portable HTML <table> with merged cells)"
                } else {
                    "Updated Markdown table"
                },
                cx,
            );
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn cancel_inline_table_editor(&mut self, cx: &mut Context<Self>) {
        if self.inline_table_editor.take().is_some() {
            cx.notify();
        }
    }

    pub fn navigate_focused_table_cell(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab_idx) = self.focused_tab_index() else {
            return false;
        };
        let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) else {
            return false;
        };
        let (content, cursor_byte) = {
            let st = editor.read(cx);
            (st.value().to_string(), st.cursor())
        };
        // Do not hijack Tab when an autocomplete trigger (`[[`, `#`, `/`, `](/`) is active
        if crate::editor_tools::detect_completion_trigger(&content, cursor_byte).is_some() {
            return false;
        }
        if !crate::editor_tools::is_cursor_in_markdown_table(&content, cursor_byte) {
            return false;
        }
        let Some((updated, new_cursor)) =
            crate::editor_tools::navigate_table_cell(&content, cursor_byte, forward)
        else {
            return false;
        };

        if updated != content {
            let opts = self.settings.dialect_options();
            if let Some(tab) = self.tabs.get_mut(tab_idx) {
                tab.update_content_and_reparse_with_options(updated.clone(), opts);
                tab.sync_editor_value_undoable(window, cx);
            }
            if self.auto_save && self.tabs.get(tab_idx).is_some_and(|t| t.path.is_some()) {
                self.schedule_autosave(cx);
            }
        }
        let pos = crate::editor_tools::byte_offset_to_lsp_pos(&updated, new_cursor);
        editor.update(cx, |st, cx| {
            st.set_cursor_position(pos, window, cx);
        });
        cx.notify();
        true
    }

    pub fn reparse_all_tabs_with_current_dialects(&mut self, cx: &mut Context<Self>) {
        let opts = self.settings.dialect_options();
        for tab in &mut self.tabs {
            tab.reparse_with_options(opts);
        }
        self.queue_diagrams_for_active_tab(cx);
        self.persist_settings_async(cx);
        cx.notify();
    }

    pub fn open_image_lightbox(&mut self, alt: String, path: PathBuf, cx: &mut Context<Self>) {
        self.lightbox = Some(LightboxContent::Image { alt, path });
        cx.notify();
    }

    pub fn close_lightbox(&mut self, cx: &mut Context<Self>) {
        self.lightbox = None;
        cx.notify();
    }

    // ========================================================================
    // Command Palette (`Ctrl+Shift+P`), Quick Open (`Ctrl+P`), Find (`Ctrl+F`)
    // ========================================================================

    pub fn open_palette(
        &mut self,
        mode: PaletteMode,
        initial_prefix: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root_for_files = self.explorer.root.clone().or_else(|| {
            self.active_tab()
                .and_then(|t| t.path.as_ref())
                .and_then(|p| p.parent())
                .map(Path::to_path_buf)
        });
        self.palette_workspace_files = root_for_files
            .as_deref()
            .map(collect_workspace_markdown_files)
            .unwrap_or_default();

        let placeholder = match mode {
            PaletteMode::Commands => "Type a command to run…",
            PaletteMode::QuickOpen => {
                "Search Markdown files by name (type @ for headings, > for commands)…"
            }
            PaletteMode::Templates => {
                "Select a Markdown template to insert ({{date}}, {{time}}, {{title}}, {{weekday}})…"
            }
        };

        let init_val = initial_prefix.to_string();
        let input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(placeholder);
            if !init_val.is_empty() {
                st.set_value(init_val, window, cx);
            }
            st
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                this.palette_selected = 0;
                this.palette_scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                this.execute_selected_palette_item(window, cx);
            }
            _ => {}
        });

        input.update(cx, |st, cx| st.focus(window, cx));
        self.palette_mode = Some(mode);
        self.palette_selected = 0;
        self.palette_input = Some(input);
        self.palette_input_sub = Some(sub);
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_mode = None;
        self.palette_input = None;
        self.palette_input_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn move_palette_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let items = build_palette_items(self, cx);
        if items.is_empty() {
            self.palette_selected = 0;
            return;
        }
        let len = items.len() as isize;
        let next = (self.palette_selected as isize + delta).rem_euclid(len) as usize;
        self.palette_selected = next;
        // Keep selected row visible in scrollable palette list (~38px per row)
        let row_y = next as f32 * 38.0;
        if row_y > 260.0 {
            self.palette_scroll
                .set_offset(point(px(0.), px(-(row_y - 220.0))));
        } else {
            self.palette_scroll.set_offset(point(px(0.), px(0.)));
        }
        cx.notify();
    }

    pub fn execute_selected_palette_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = build_palette_items(self, cx);
        if let Some(chosen) = items.get(self.palette_selected).cloned() {
            self.execute_palette_action(chosen.action, window, cx);
        } else {
            self.close_palette(window, cx);
        }
    }

    pub fn execute_palette_action(
        &mut self,
        action: PaletteActionKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_palette(window, cx);
        match action {
            PaletteActionKind::OpenFile(path) => {
                if self.history.contains_file(&path) {
                    self.open_standalone_file_path(path, window, cx);
                } else {
                    self.open_file_path(path, window, cx);
                }
            }
            PaletteActionKind::JumpToBlock(block_idx) => {
                self.settings_open = false;
                self.scroll_viewer_to_block(block_idx, cx);
            }
            PaletteActionKind::SetMode(m) => self.set_view_mode(m, window, cx),
            PaletteActionKind::ToggleZenMode => self.toggle_zen_mode(window, cx),
            PaletteActionKind::ToggleSlideMode => self.toggle_slide_mode(window, cx),
            PaletteActionKind::ToggleFloatingToc => self.toggle_floating_toc(window, cx),
            PaletteActionKind::ToggleSyncSplitScroll => self.toggle_sync_split_scroll(window, cx),
            PaletteActionKind::ExportHtml => self.export_active_tab_html(window, cx),
            PaletteActionKind::ExportPdf => self.export_active_tab_pdf(window, cx),
            PaletteActionKind::CopyRichHtml => self.copy_active_tab_rich_html(cx),
            PaletteActionKind::PrintDocument => self.print_active_tab(cx),
            PaletteActionKind::ToggleDiffView => self.toggle_diff_view(window, cx),
            PaletteActionKind::OpenToSide => self.open_active_or_next_to_side(window, cx),
            PaletteActionKind::CloseSidePane => self.close_side_pane(window, cx),
            PaletteActionKind::SwapPanes => self.swap_panes(window, cx),
            PaletteActionKind::ToggleDualSyncScroll => self.toggle_dual_sync_scroll(window, cx),
            PaletteActionKind::FormatTable => self.format_table_in_focused_editor(window, cx),
            PaletteActionKind::InsertTable => self.toggle_table_picker(cx),
            PaletteActionKind::ToggleHealthDashboard => self.toggle_health_dashboard(cx),
            PaletteActionKind::OpenWorkspaceReplace => self.open_workspace_replace(window, cx),
            PaletteActionKind::SmartPasteHtml => {
                if !self.try_smart_paste_html(window, cx) {
                    self.set_status("No rich HTML table or links found on clipboard", cx);
                }
            }
            PaletteActionKind::ToggleWritingSquigglies => self.toggle_writing_squigglies(window, cx),
            PaletteActionKind::ToggleWritingPopover => self.toggle_writing_popover(window, cx),
            PaletteActionKind::ToggleSpellCheck => {
                let next = !self.settings.writing_spell_check;
                self.update_settings(window, cx, |s| s.writing_spell_check = next);
            }
            PaletteActionKind::ToggleGrammarCheck => {
                let next = !self.settings.writing_grammar_check;
                self.update_settings(window, cx, |s| s.writing_grammar_check = next);
            }
            PaletteActionKind::CheckWritingNow => {
                self.schedule_writing_check_for_active_tab(0, cx);
                self.set_status("Checking spelling & grammar…", cx);
            }
            PaletteActionKind::ToggleFollowAgent => self.toggle_follow_agent(window, cx),
            PaletteActionKind::ToggleAlwaysOnTop => self.toggle_always_on_top(window, cx),
            PaletteActionKind::ToggleTheme => self.toggle_theme(window, cx),
            PaletteActionKind::OpenThemePicker => self.toggle_theme_picker(window, cx),
            PaletteActionKind::ToggleShortcutsHelp => self.toggle_shortcuts_help(window, cx),
            PaletteActionKind::ToggleProperties => self.toggle_properties_expanded(cx),
            PaletteActionKind::ToggleAutoSave => self.toggle_auto_save(window, cx),
            PaletteActionKind::ToggleSidebar(tab) => self.toggle_sidebar_tab(tab, window, cx),
            PaletteActionKind::CopyAgentContext => self.copy_active_doc_agent_context(cx),
            PaletteActionKind::CopyReviewPrompt => self.copy_review_prompt_to_clipboard(false, cx),
            PaletteActionKind::CopyMcpConfig => self.copy_mcp_config(cx),
            PaletteActionKind::ValidateDoc => self.validate_active_document(cx),
            PaletteActionKind::ClearDiffMarkers => self.clear_active_diff_markers(cx),
            PaletteActionKind::NextChange => self.jump_external_change(true, cx),
            PaletteActionKind::OpenFind => self.open_find_bar(window, cx),
            PaletteActionKind::OpenSettings => {
                if !self.settings_open {
                    self.toggle_settings(window, cx);
                }
            }
            PaletteActionKind::OpenSettingsJson => self.open_settings_json(window, cx),
            PaletteActionKind::PromptOpenFile => self.prompt_open_file(window, cx),
            PaletteActionKind::PromptOpenFolder => self.prompt_open_folder(window, cx),
            PaletteActionKind::NewTab => self.new_untitled_tab(window, cx),
            PaletteActionKind::ReloadTab => self.reload_active_tab(window, cx),
            PaletteActionKind::ClearRecentFiles => self.clear_recent_files(cx),
            PaletteActionKind::ClearRecentFolders => self.clear_recent_folders(cx),
            PaletteActionKind::NavBack => self.navigate_back(window, cx),
            PaletteActionKind::NavForward => self.navigate_forward(window, cx),
            PaletteActionKind::ToggleBookmark => self.toggle_active_bookmark(cx),
            PaletteActionKind::PasteClipboardImage => {
                if !self.try_paste_clipboard_image(window, cx) {
                    self.set_status("No image found on clipboard", cx);
                }
            }
            PaletteActionKind::OpenDailyNote => self.open_daily_note(window, cx),
            PaletteActionKind::OpenTemplatePicker => {
                self.open_palette(PaletteMode::Templates, "", window, cx);
            }
            PaletteActionKind::InsertTemplateFile(path) => {
                self.insert_template_from_file(path, window, cx);
            }
            PaletteActionKind::CreateStarterTemplate => {
                self.create_and_open_starter_template(window, cx);
            }
            PaletteActionKind::AddFrontmatterProperty => {
                self.start_add_frontmatter_property(window, cx);
            }
            PaletteActionKind::ToggleGraphView => {
                self.toggle_graph_view(window, cx);
            }
            PaletteActionKind::OpenShowcase => self.open_builtin_showcase(window, cx),
            PaletteActionKind::CheckForUpdates => self.handle_update_action(window, cx),
            PaletteActionKind::OpenReleaseNotes => self.open_release_notes(cx),
            PaletteActionKind::MinimizeToTray => self.minimize_to_tray(window, cx),
        }
    }

    pub fn open_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.global_shortcut_editing {
            self.cancel_custom_global_shortcut(window, cx);
            return;
        }
        if self.languagetool_url_editing {
            self.cancel_languagetool_url_edit(window, cx);
            return;
        }
        if self.settings_open {
            if let Some(s) = &self.settings_search {
                s.update(cx, |st, cx| st.focus(window, cx));
            }
            return;
        }
        self.find_open = true;
        if self.find_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder("Find in document (Enter / Shift+Enter)…")
            });
            let sub = cx.subscribe_in(&input, window, |this, _, event, _window, cx| match event {
                InputEvent::Change => {
                    this.recompute_find_matches(cx);
                    if let Some(&first_block) = this.find_matches.first() {
                        this.scroll_viewer_to_block(first_block, cx);
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.jump_find_match(!shift, cx);
                }
                _ => {}
            });
            self.find_input = Some(input);
            self.find_input_sub = Some(sub);
        }
        if let Some(inp) = &self.find_input {
            inp.update(cx, |st, cx| st.focus(window, cx));
        }
        self.recompute_find_matches(cx);
        cx.notify();
    }

    pub fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.find_matches.clear();
        self.find_cursor = 0;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn active_find_query(&self, cx: &App) -> String {
        if !self.find_open {
            return String::new();
        }
        self.find_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }

    pub fn recompute_find_matches(&mut self, cx: &mut Context<Self>) {
        let query = self.active_find_query(cx).to_ascii_lowercase();
        if query.is_empty() {
            self.find_matches.clear();
            self.find_cursor = 0;
            return;
        }
        let mut matches = Vec::new();
        if let Some(tab) = self.active_tab() {
            for (idx, block) in tab.parsed.blocks.iter().enumerate() {
                let start = block.source_range.start.min(tab.content.len());
                let end = block.source_range.end.min(tab.content.len()).max(start);
                if tab.content[start..end].to_ascii_lowercase().contains(&query) {
                    matches.push(idx);
                }
            }
        }
        self.find_matches = matches;
        if self.find_cursor >= self.find_matches.len() {
            self.find_cursor = 0;
        }
    }

    pub fn jump_find_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.find_matches.is_empty() {
            return;
        }
        let len = self.find_matches.len();
        self.find_cursor = if forward {
            (self.find_cursor + 1) % len
        } else if self.find_cursor == 0 {
            len - 1
        } else {
            self.find_cursor - 1
        };
        let block_idx = self.find_matches[self.find_cursor];
        self.scroll_viewer_to_block(block_idx, cx);
        cx.notify();
    }

    pub fn ensure_workspace_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_search_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder("Search across Markdown files…")
            });
            let sub = cx.subscribe_in(&input, window, |this, _, event, _window, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.run_workspace_search(cx);
                }
            });
            self.workspace_search_input = Some(input);
            self.workspace_search_sub = Some(sub);
        }
    }

    pub fn run_workspace_search(&mut self, cx: &mut Context<Self>) {
        let q = self
            .workspace_search_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        if q.is_empty() {
            self.workspace_search_hits.clear();
            self.workspace_search_total = 0;
            cx.notify();
            return;
        }
        let target = self
            .explorer
            .root
            .clone()
            .or_else(|| self.active_tab().and_then(|t| t.path.clone()));
        if let Some(root) = target {
            let report = search_markdown(&root, &q, 80);
            self.workspace_search_total = report.total_matches;
            self.workspace_search_hits = report.hits;
        } else {
            self.workspace_search_hits.clear();
            self.workspace_search_total = 0;
        }
        if self.workspace_replace_open {
            self.run_workspace_replace_preview(cx);
        } else {
            cx.notify();
        }
    }

    // ========================================================================
    // Multi-File Workspace Find & Replace (`Ctrl+Shift+H`)
    // ========================================================================

    pub fn open_workspace_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Search;
        self.workspace_replace_open = true;
        self.ensure_workspace_search_input(window, cx);
        self.ensure_workspace_replace_input(window, cx);
        self.run_workspace_replace_preview(cx);
        if let Some(inp) = &self.workspace_search_input {
            let empty_search = inp.read(cx).value().trim().is_empty();
            if empty_search {
                inp.update(cx, |st, cx| st.focus(window, cx));
            } else if let Some(rinp) = &self.workspace_replace_input {
                rinp.update(cx, |st, cx| st.focus(window, cx));
            }
        }
        cx.notify();
    }

    pub fn toggle_workspace_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace_replace_open = !self.workspace_replace_open;
        if self.workspace_replace_open {
            self.ensure_workspace_replace_input(window, cx);
            self.run_workspace_replace_preview(cx);
        }
        cx.notify();
    }

    pub fn ensure_workspace_replace_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_replace_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Replace with…"));
            let sub = cx.subscribe_in(&input, window, |this, _, event, _window, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.run_workspace_replace_preview(cx);
                }
            });
            self.workspace_replace_input = Some(input);
            self.workspace_replace_sub = Some(sub);
        }
    }

    pub fn toggle_workspace_replace_case(&mut self, cx: &mut Context<Self>) {
        self.workspace_replace_case = !self.workspace_replace_case;
        self.run_workspace_replace_preview(cx);
    }

    pub fn toggle_workspace_replace_whole_word(&mut self, cx: &mut Context<Self>) {
        self.workspace_replace_whole_word = !self.workspace_replace_whole_word;
        self.run_workspace_replace_preview(cx);
    }

    pub fn exclude_workspace_replace_match(
        &mut self,
        abs_path: PathBuf,
        byte_start: usize,
        cx: &mut Context<Self>,
    ) {
        self.workspace_replace_excluded
            .insert((abs_path, byte_start));
        cx.notify();
    }

    pub fn run_workspace_replace_preview(&mut self, cx: &mut Context<Self>) {
        let query = self
            .workspace_search_input
            .as_ref()
            .map(|i| i.read(cx).value().to_string())
            .unwrap_or_default();
        let replacement = self
            .workspace_replace_input
            .as_ref()
            .map(|i| i.read(cx).value().to_string())
            .unwrap_or_default();
        self.workspace_replace_excluded.clear();

        let target = self
            .explorer
            .root
            .clone()
            .or_else(|| self.active_tab().and_then(|t| t.path.clone()));
        if let Some(root) = target
            && !query.is_empty()
        {
            self.workspace_replace_plan = crate::workspace::plan_workspace_replace(
                &root,
                &query,
                &replacement,
                self.workspace_replace_case,
                self.workspace_replace_whole_word,
                250,
            );
        } else {
            self.workspace_replace_plan = crate::workspace::WorkspaceReplacePlan::default();
        }
        cx.notify();
    }

    pub fn apply_single_workspace_replace(
        &mut self,
        abs_path: PathBuf,
        byte_start: usize,
        byte_end: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let replacement = self.workspace_replace_plan.replacement.clone();
        match crate::workspace::apply_workspace_replace_matches(
            &abs_path,
            &[(byte_start, byte_end)],
            &replacement,
        ) {
            Ok(n) if n > 0 => {
                self.reload_open_tab_if_matching(&abs_path, window, cx);
                self.run_workspace_search(cx);
                self.refresh_git_info_async(cx);
                self.set_status("Replaced 1 occurrence", cx);
            }
            Ok(_) => {}
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn apply_file_workspace_replace(
        &mut self,
        abs_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let replacement = self.workspace_replace_plan.replacement.clone();
        let ranges: Vec<(usize, usize)> = self
            .workspace_replace_plan
            .files
            .iter()
            .filter(|g| g.abs_path == abs_path)
            .flat_map(|g| g.matches.iter())
            .filter(|m| {
                !self
                    .workspace_replace_excluded
                    .contains(&(m.abs_path.clone(), m.byte_start))
            })
            .map(|m| (m.byte_start, m.byte_end))
            .collect();
        match crate::workspace::apply_workspace_replace_matches(&abs_path, &ranges, &replacement) {
            Ok(n) => {
                self.reload_open_tab_if_matching(&abs_path, window, cx);
                self.run_workspace_search(cx);
                self.refresh_git_info_async(cx);
                self.set_status(format!("Replaced {n} occurrence(s) in file"), cx);
            }
            Err(err) => self.set_status(err, cx),
        }
    }

    pub fn apply_all_workspace_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let replacement = self.workspace_replace_plan.replacement.clone();
        let groups = self.workspace_replace_plan.files.clone();
        let mut total_replaced = 0usize;
        let mut files_touched = 0usize;

        for group in groups {
            let ranges: Vec<(usize, usize)> = group
                .matches
                .iter()
                .filter(|m| {
                    !self
                        .workspace_replace_excluded
                        .contains(&(m.abs_path.clone(), m.byte_start))
                })
                .map(|m| (m.byte_start, m.byte_end))
                .collect();
            if ranges.is_empty() {
                continue;
            }
            if let Ok(n) = crate::workspace::apply_workspace_replace_matches(
                &group.abs_path,
                &ranges,
                &replacement,
            ) && n > 0
            {
                total_replaced += n;
                files_touched += 1;
                self.reload_open_tab_if_matching(&group.abs_path, window, cx);
            }
        }

        self.run_workspace_search(cx);
        self.refresh_vault_and_backlinks(cx);
        self.set_status(
            format!("Replaced {total_replaced} occurrence(s) across {files_touched} file(s)"),
            cx,
        );
    }

    // ========================================================================
    // Auto-Save, Settings, Scroll Navigation & Persistence
    // ========================================================================

    pub fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        self.autosave_generation = self.autosave_generation.wrapping_add(1);
        let generation = self.autosave_generation;
        let delay_ms = self.settings.auto_save_delay_ms as u64;
        let bg = cx.background_executor().clone();
        self.autosave_task = Some(cx.spawn(async move |this, cx| {
            bg.timer(Duration::from_millis(delay_ms)).await;
            let _ = this.update(cx, |this, cx| {
                if this.auto_save && this.autosave_generation == generation {
                    let saved = this.flush_autosave_sync();
                    if saved > 0 {
                        this.refresh_git_info_async(cx);
                        this.status_message = Some("Auto-saved".to_string());
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub fn flush_autosave_sync(&mut self) -> usize {
        if !self.auto_save {
            return 0;
        }
        let mut saved_count = 0usize;
        for tab in &mut self.tabs {
            if tab.is_dirty()
                && let Some(path) = &tab.path
                && std::fs::write(path, &tab.content).is_ok()
            {
                tab.mark_saved();
                saved_count += 1;
            }
        }
        saved_count
    }

    pub fn toggle_auto_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auto_save = !self.auto_save;
        self.settings.auto_save = self.auto_save;
        if self.auto_save {
            let saved = self.flush_autosave_sync();
            self.status_message = Some(if saved > 0 {
                "Auto-save enabled (saved)".to_string()
            } else {
                "Auto-save enabled".to_string()
            });
        } else {
            self.autosave_task = None;
            self.status_message = Some("Auto-save disabled".to_string());
        }
        self.persist_settings_async(cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = !self.settings_open;
        if self.global_shortcut_editing {
            self.cancel_custom_global_shortcut(window, cx);
            return;
        }
        if self.languagetool_url_editing {
            self.cancel_languagetool_url_edit(window, cx);
            return;
        }
        if self.settings_open {
            self.explorer_context_menu_enabled =
                crate::shell_menu::is_explorer_context_menu_registered();
        }
        if self.settings_open && self.settings_search.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Search settings (e.g. followAgent, autoSave, mermaid, pin)…")
            });
            let sub = cx.subscribe_in(&input, window, |this, _input, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.settings_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            });
            self.settings_search = Some(input);
            self.settings_search_sub = Some(sub);
        }
        cx.notify();
    }

    pub fn update_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut VmdSettings),
    ) {
        let prev = self.settings.clone();
        mutate(&mut self.settings);
        self.settings.clamp();

        self.auto_save = self.settings.auto_save;
        self.follow_agent = self.settings.follow_agent;
        self.explorer.markdown_only = self.settings.explorer_markdown_only;

        if self.settings.always_on_top != prev.always_on_top {
            self.always_on_top = self.settings.always_on_top;
            crate::tray::set_always_on_top(self.always_on_top);
        }

        if self.settings.global_shortcut != prev.global_shortcut {
            self.apply_global_shortcut(cx);
        }

        if self.settings.dark_mode != prev.dark_mode {
            self.dark_mode = self.settings.dark_mode;
            let mode = if self.dark_mode {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(mode, Some(window), cx);
        }

        if self.settings.editor_word_wrap != prev.editor_word_wrap
            || self.settings.editor_line_numbers != prev.editor_line_numbers
            || self.settings.editor_show_whitespaces != prev.editor_show_whitespaces
        {
            for tab in &self.tabs {
                tab.apply_editor_settings(&self.settings, window, cx);
            }
        }

        if self.settings.dialect_options() != prev.dialect_options() {
            self.reparse_all_tabs_with_current_dialects(cx);
        } else if self.settings.dark_mode != prev.dark_mode
            || self.settings.mermaid_preset != prev.mermaid_preset
            || self.settings.mermaid_scale_tenths != prev.mermaid_scale_tenths
        {
            self.queue_diagrams_for_active_tab(cx);
        }

        if self.settings.writing_check_config() != prev.writing_check_config() {
            self.schedule_writing_check_for_active_tab(40, cx);
        } else if self.settings.writing_show_squigglies != prev.writing_show_squigglies {
            self.sync_all_tabs_writing_display(cx);
        }

        self.persist_settings_async(cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn apply_global_shortcut(&mut self, cx: &mut Context<Self>) {
        match crate::tray::set_global_hotkey(&self.settings.global_shortcut) {
            Ok(Some(canonical)) => {
                self.settings.global_shortcut = canonical.clone();
                self.global_shortcut_error = None;
                self.set_status(
                    format!("Global shortcut active: {canonical} (opens/restores VMD)"),
                    cx,
                );
            }
            Ok(None) => {
                self.settings.global_shortcut.clear();
                self.global_shortcut_error = None;
                self.set_status("Global shortcut disabled", cx);
            }
            Err(err) => {
                self.global_shortcut_error = Some(err.clone());
                self.set_status(format!("Global shortcut failed: {err}"), cx);
            }
        }
    }

    pub fn start_custom_global_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let initial = self.settings.global_shortcut.clone();
        let input = cx.new(|cx| {
            let mut st = InputState::new(window, cx)
                .placeholder("e.g. Ctrl+Alt+V, Win+Shift+M, Ctrl+Alt+F9");
            if !initial.is_empty() {
                st.set_value(initial, window, cx);
            }
            st
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_custom_global_shortcut(window, cx);
            }
        });
        input.update(cx, |st, cx| st.focus(window, cx));
        self.global_shortcut_editing = true;
        self.global_shortcut_input = Some(input);
        self.global_shortcut_sub = Some(sub);
        cx.notify();
    }

    pub fn cancel_custom_global_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.global_shortcut_editing = false;
        self.global_shortcut_input = None;
        self.global_shortcut_sub = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn submit_custom_global_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .global_shortcut_input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_string())
            .unwrap_or_default();
        self.global_shortcut_editing = false;
        self.global_shortcut_input = None;
        self.global_shortcut_sub = None;
        window.focus(&self.focus_handle, cx);

        match crate::tray::parse_global_hotkey(&raw) {
            Ok(opt) => {
                let target = opt.map(|s| s.canonical).unwrap_or_default();
                self.update_settings(window, cx, |s| {
                    s.global_shortcut = target;
                });
            }
            Err(err) => {
                self.global_shortcut_error = Some(err.clone());
                self.set_status(err, cx);
            }
        }
    }

    pub fn reset_all_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(window, cx, |s| *s = VmdSettings::default());
        self.set_status("Settings reset to defaults", cx);
    }

    pub fn toggle_explorer_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.explorer_context_menu_enabled {
            match crate::shell_menu::unregister_explorer_context_menu() {
                Ok(()) => {
                    self.explorer_context_menu_enabled = false;
                    self.set_status(
                        "Removed \"Open in VMD\" from Windows Explorer context menu",
                        cx,
                    );
                }
                Err(err) => {
                    self.set_status(format!("Failed to remove context menu: {err}"), cx);
                }
            }
        } else {
            match crate::shell_menu::register_explorer_context_menu(None) {
                Ok(exe) => {
                    self.explorer_context_menu_enabled = true;
                    self.set_status(
                        format!(
                            "Registered \"Open in VMD\" in Windows Explorer ({})",
                            exe.display()
                        ),
                        cx,
                    );
                }
                Err(err) => {
                    self.set_status(format!("Failed to register context menu: {err}"), cx);
                }
            }
        }
    }

    pub fn open_settings_json(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.save();
        if let Some(path) = VmdSettings::storage_path() {
            self.settings_open = false;
            let norm = normalize_path(&path);
            self.open_file_fast(norm, ViewMode::Edit, false, cx);
            self.ensure_active_editor_subscribed(window, cx);
            cx.notify();
        }
    }

    fn persist_settings_async(&self, cx: &mut Context<Self>) {
        let snapshot = self.settings.clone();
        cx.background_executor()
            .spawn(async move {
                snapshot.save();
            })
            .detach();
    }

    pub fn minimize_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slide_mode {
            self.exit_slide_mode(window, cx);
        }
        if self.zen_mode {
            self.exit_zen_mode(window, cx);
        }
        self.flush_autosave_sync();
        self.persist_session_async(Some(window), cx);
        if !crate::tray::minimize_to_tray() {
            window.minimize_window();
        }
    }

    /// Lightweight off-thread refresh of Git branch & working-tree status badges
    /// (called after manual saves and auto-saves without re-indexing the full vault).
    pub fn refresh_git_info_async(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.explorer.root.clone().or_else(|| {
            self.active_tab()
                .and_then(|t| t.path.as_ref())
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        }) else {
            return;
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let git_info = bg
                .spawn(async move { crate::git::query_workspace_git_info(&root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.git_info = git_info;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target_idx = if self.active_pane == ActivePane::Secondary {
            self.secondary_tab_index.or(self.active_tab_index)
        } else {
            self.active_tab_index
        };
        if let Some(tab_idx) = target_idx {
            self.save_tab_at(tab_idx, window, cx);
        }
    }

    pub fn save_tab_at(&mut self, tab_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };

        if let Some(path) = tab.path.clone() {
            let content = tab.content.clone();
            match std::fs::write(&path, &content) {
                Ok(()) => {
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.mark_saved();
                    }
                    self.refresh_git_info_async(cx);
                    self.set_status("Saved", cx);
                }
                Err(err) => {
                    self.set_status(format!("Save failed: {err}"), cx);
                }
            }
            return;
        }

        let default_dir = self
            .explorer
            .root
            .clone()
            .or_else(dirs::document_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = tab.title.clone();
        let tab_id = tab.id;
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(chosen_path))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(pos) = this.tabs.iter().position(|t| t.id == tab_id) {
                        let content = this.tabs[pos].content.clone();
                        match std::fs::write(&chosen_path, &content) {
                            Ok(()) => {
                                let norm = normalize_path(&chosen_path);
                                let title = norm
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| norm.to_string_lossy().to_string());
                                this.tabs[pos].path = Some(norm.clone());
                                this.tabs[pos].title = title;
                                this.tabs[pos].mark_saved();
                                let inside_workspace = this
                                    .explorer
                                    .root
                                    .as_deref()
                                    .is_some_and(|root| is_strict_descendant(&norm, root));
                                if !inside_workspace {
                                    this.history.record_file(&norm);
                                    this.persist_history_async(cx);
                                }
                                this.persist_session_async(None, cx);
                                this.explorer.refresh();
                                this.refresh_git_info_async(cx);
                                this.set_status("Saved", cx);
                            }
                            Err(err) => {
                                this.set_status(format!("Save failed: {err}"), cx);
                            }
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub fn reload_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab_idx) = self.active_tab_index {
            self.reload_tab_at(tab_idx, window, cx);
        }
    }

    pub fn reload_tab_at(&mut self, tab_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                let stamp = DiskStamp::for_path(&path);
                if let Some(tab) = self.tabs.get_mut(tab_idx) {
                    tab.apply_external_disk_content(content, stamp);
                    tab.sync_editor_value(window, cx);
                }
                if self.active_tab_index == Some(tab_idx) {
                    self.queue_diagrams_for_active_tab(cx);
                }
                self.set_status("Reloaded from disk", cx);
            }
            Err(err) => {
                self.set_status(format!("Reload failed: {err}"), cx);
            }
        }
    }

    pub fn prompt_open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open Markdown File".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    for path in paths {
                        this.open_standalone_file_path(path, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn prompt_open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| {
                    this.open_folder_path(folder, cx);
                });
            }
        })
        .detach();
    }

    pub fn toggle_sidebar_tab(
        &mut self,
        tab: SidebarTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sidebar_open && self.sidebar_tab == tab {
            self.sidebar_open = false;
        } else {
            self.sidebar_open = true;
            self.sidebar_tab = tab;
            if tab == SidebarTab::Explorer {
                self.ensure_explorer_loaded();
            } else if tab == SidebarTab::Outline {
                self.refresh_vault_and_backlinks(cx);
            } else if tab == SidebarTab::Search {
                self.ensure_workspace_search_input(window, cx);
                if let Some(inp) = &self.workspace_search_input {
                    inp.update(cx, |st, cx| st.focus(window, cx));
                }
            }
        }
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn close_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = false;
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    fn ensure_explorer_loaded(&mut self) {
        if self.explorer.root.is_none()
            && let Some(active_parent) = self
                .active_tab()
                .and_then(|t| t.path.as_ref())
                .and_then(|p| p.parent())
                .map(Path::to_path_buf)
        {
            self.explorer.set_root(active_parent, true);
        } else {
            self.explorer.ensure_loaded();
        }
        if let Some(active_path) = self.active_tab().and_then(|t| t.path.clone()) {
            self.explorer.reveal_path(&active_path);
        }
    }

    pub fn toggle_explorer_dir(&mut self, dir: &Path, cx: &mut Context<Self>) {
        self.explorer.toggle_dir(dir);
        cx.notify();
    }

    pub fn toggle_explorer_md_filter(&mut self, cx: &mut Context<Self>) {
        self.explorer.markdown_only = !self.explorer.markdown_only;
        self.settings.explorer_markdown_only = self.explorer.markdown_only;
        self.persist_settings_async(cx);
        self.persist_session_async(None, cx);
        cx.notify();
    }

    pub fn refresh_explorer(&mut self, cx: &mut Context<Self>) {
        self.explorer.refresh();
        self.set_status("Refreshed explorer", cx);
    }

    pub fn remove_recent_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.history.remove_file(path) {
            self.persist_history_async(cx);
            cx.notify();
        }
    }

    pub fn remove_recent_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.history.remove_folder(path) {
            self.persist_history_async(cx);
            cx.notify();
        }
    }

    pub fn clear_recent_files(&mut self, cx: &mut Context<Self>) {
        let cleared = self.history.clear_files();
        if cleared > 0 {
            self.persist_history_async(cx);
            self.set_status(format!("Cleared {cleared} recent file(s)"), cx);
        }
    }

    pub fn clear_recent_folders(&mut self, cx: &mut Context<Self>) {
        let cleared = self.history.clear_folders();
        if cleared > 0 {
            self.persist_history_async(cx);
            self.set_status(format!("Cleared {cleared} recent folder(s)"), cx);
        }
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.settings.app_theme.toggle_polarity();
        self.select_app_theme(next, window, cx);
    }

    pub fn select_app_theme(&mut self, theme: AppTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(window, cx, |s| {
            s.app_theme = theme;
            s.dark_mode = theme.is_dark();
        });
        self.set_status(format!("Theme: {}", theme.label()), cx);
    }

    pub fn toggle_theme_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_picker_open = !self.theme_picker_open;
        if self.theme_picker_open {
            self.shortcuts_help_open = false;
            self.tab_context_menu = None;
            self.explorer_context_menu = None;
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub fn close_theme_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.theme_picker_open {
            self.theme_picker_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub fn toggle_shortcuts_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcuts_help_open = !self.shortcuts_help_open;
        if self.shortcuts_help_open {
            self.theme_picker_open = false;
            self.palette_mode = None;
            self.tab_context_menu = None;
            self.explorer_context_menu = None;
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub fn close_shortcuts_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts_help_open {
            self.shortcuts_help_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub fn toggle_properties_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            tab.frontmatter_expanded = !tab.frontmatter_expanded;
            let state = if tab.frontmatter_expanded {
                "expanded"
            } else {
                "collapsed"
            };
            self.set_status(format!("Properties {state}"), cx);
        }
    }

    pub fn zoom_reader_font(&mut self, delta: i16, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(window, cx, |s| {
            let next = (s.viewer_font_size as i16 + delta).clamp(12, 26) as u16;
            s.viewer_font_size = next;
        });
        let sz = self.settings.viewer_font_size;
        self.set_status(format!("Reader font size: {sz}px"), cx);
    }

    pub fn reset_reader_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let def = VmdSettings::default().viewer_font_size;
        self.update_settings(window, cx, |s| {
            s.viewer_font_size = def;
        });
        self.set_status(format!("Reader font size reset to {def}px"), cx);
    }

    fn is_view_reader_active(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
            && !self.settings_open
            && !self.graph_open
            && self.palette_mode.is_none()
            && self.lightbox.is_none()
            && self.review_draft.is_none()
            && !self.find_open
            && !self.frontmatter_add_open
            && self.frontmatter_edit_key.is_none()
            && !self.global_shortcut_editing
            && !self.languagetool_url_editing
            && self.explorer_prompt.is_none()
            && !self.theme_picker_open
            && !self.writing_popover_open
            && !self.shortcuts_help_open
            && self
                .active_tab()
                .is_some_and(|t| matches!(t.mode, ViewMode::View))
    }

    fn is_view_scroll_active(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
            && !self.settings_open
            && !self.graph_open
            && self.palette_mode.is_none()
            && self.lightbox.is_none()
            && self.review_draft.is_none()
            && !self.frontmatter_add_open
            && self.frontmatter_edit_key.is_none()
            && !self.global_shortcut_editing
            && !self.languagetool_url_editing
            && self.explorer_prompt.is_none()
            && !self.theme_picker_open
            && !self.writing_popover_open
            && !self.shortcuts_help_open
            && self
                .active_tab()
                .is_some_and(|t| matches!(t.mode, ViewMode::View | ViewMode::Split))
    }

    pub fn focus_viewer_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn cancel_smooth_scroll(&mut self) {
        self.smooth_scroll_task = None;
        self.smooth_scroll_target_y = None;
        self.smooth_scroll_last_y = None;
        self.smooth_scroll_tab_id = None;
    }

    fn smooth_scroll_viewer_by(&mut self, delta_y: f32, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let cur_y = f32::from(tab.viewer_scroll.offset().y).abs();
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        if max_y <= 0.5 {
            self.cancel_smooth_scroll();
            return;
        }
        let base_y = if self.smooth_scroll_tab_id == Some(tab_id)
            && self
                .smooth_scroll_last_y
                .is_none_or(|last| (cur_y - last).abs() <= 3.0)
        {
            self.smooth_scroll_target_y.unwrap_or(cur_y)
        } else {
            cur_y
        };
        let target_y = (base_y + delta_y).clamp(0.0, max_y);
        self.start_smooth_scroll_to(tab_id, cur_y, target_y, cx);
    }

    fn smooth_scroll_viewer_to_edge(&mut self, to_bottom: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let cur_y = f32::from(tab.viewer_scroll.offset().y).abs();
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        if max_y <= 0.5 {
            self.cancel_smooth_scroll();
            return;
        }
        let target_y = if to_bottom { max_y } else { 0.0 };
        self.start_smooth_scroll_to(tab_id, cur_y, target_y, cx);
    }

    fn viewer_page_height(&self, window: &Window) -> f32 {
        let scroll_bounds_h = self
            .active_tab()
            .map(|t| f32::from(t.viewer_scroll.bounds().size.height))
            .unwrap_or(0.0);
        if scroll_bounds_h > 80.0 {
            return scroll_bounds_h;
        }
        let win_h = f32::from(window.viewport_size().height);
        let chrome_h = if self.zen_mode { 0.0 } else { 110.0 };
        (win_h - chrome_h).max(200.0)
    }

    fn start_smooth_scroll_to(
        &mut self,
        tab_id: u64,
        cur_y: f32,
        target_y: f32,
        cx: &mut Context<Self>,
    ) {
        if (target_y - cur_y).abs() <= 0.5 {
            self.cancel_smooth_scroll();
            return;
        }
        self.smooth_scroll_tab_id = Some(tab_id);
        self.smooth_scroll_target_y = Some(target_y);
        self.smooth_scroll_last_y = Some(cur_y);

        if self.smooth_scroll_task.is_some() {
            return;
        }

        let bg = cx.background_executor().clone();
        self.smooth_scroll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                bg.timer(Duration::from_millis(8)).await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        let Some(active_tab) = app.active_tab() else {
                            app.cancel_smooth_scroll();
                            return false;
                        };
                        if app.smooth_scroll_tab_id != Some(active_tab.id) {
                            app.cancel_smooth_scroll();
                            return false;
                        }
                        let Some(target) = app.smooth_scroll_target_y else {
                            app.cancel_smooth_scroll();
                            return false;
                        };
                        let cur = f32::from(active_tab.viewer_scroll.offset().y).abs();
                        if let Some(last) = app.smooth_scroll_last_y
                            && (cur - last).abs() > 3.5
                        {
                            // User manually scrolled via mouse wheel or scrollbar — yield immediately.
                            app.cancel_smooth_scroll();
                            return false;
                        }
                        let max_y = f32::from(active_tab.viewer_scroll.max_offset().y).abs();
                        let clamped_target = target.clamp(0.0, max_y);
                        let (next_y, done) = compute_smooth_scroll_step(cur, clamped_target);
                        active_tab
                            .viewer_scroll
                            .set_offset(point(px(0.), px(-next_y)));
                        app.smooth_scroll_last_y = Some(next_y);
                        cx.notify();
                        if done {
                            app.cancel_smooth_scroll();
                            false
                        } else {
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    pub fn scroll_viewer_to_block(&mut self, block_index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let total = tab.parsed.blocks.len().max(1);
        let ratio = if total <= 1 {
            0.0
        } else {
            (block_index as f32 / (total.saturating_sub(1)) as f32).clamp(0.0, 1.0)
        };
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        let target_y = -(max_y * ratio);
        tab.viewer_scroll.set_offset(point(px(0.), px(target_y)));
        cx.notify();
    }

    /// Smoothly glides the viewer to `block_index` using the 120 Hz target-chasing animator.
    pub fn smooth_scroll_viewer_to_block(&mut self, block_index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let total = tab.parsed.blocks.len().max(1);
        let ratio = if total <= 1 {
            0.0
        } else {
            (block_index as f32 / (total.saturating_sub(1)) as f32).clamp(0.0, 1.0)
        };
        let cur_y = f32::from(tab.viewer_scroll.offset().y).abs();
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        if max_y <= 0.5 {
            self.cancel_smooth_scroll();
            return;
        }
        let target_y = (max_y * ratio).clamp(0.0, max_y);
        self.start_smooth_scroll_to(tab_id, cur_y, target_y, cx);
    }

    pub fn toggle_floating_toc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.settings.viewer_floating_toc;
        self.update_settings(window, cx, |s| s.viewer_floating_toc = next);
        self.set_status(
            if next {
                "Floating Table of Contents enabled"
            } else {
                "Floating Table of Contents hidden"
            },
            cx,
        );
    }

    pub fn toggle_sync_split_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.settings.sync_split_scroll;
        self.reset_split_sync_state();
        self.update_settings(window, cx, |s| s.sync_split_scroll = next);
        self.set_status(
            if next {
                "Split sync scroll enabled"
            } else {
                "Split sync scroll paused"
            },
            cx,
        );
    }

    pub fn export_active_tab_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            self.set_status("No active document to export", cx);
            return;
        };
        let markdown = tab.content.clone();
        let source_path = tab.path.clone();
        let stem = source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| tab.title.trim_end_matches(".md").to_string());
        let title = stem.clone();
        let default_dir = source_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.explorer.root.clone())
            .or_else(dirs::document_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{stem}.html");
        let opts = crate::export::ExportOptions::from_settings(&self.settings, title, source_path);
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));
        let bg = cx.background_executor().clone();

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(chosen))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.set_status("Exporting standalone HTML…", cx);
                });
                let out_path = chosen.clone();
                let res = bg
                    .spawn(async move {
                        crate::export::export_markdown_to_html_file(&markdown, &out_path, &opts)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(report) => {
                        let name = chosen
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| chosen.display().to_string());
                        this.set_status(
                            format!(
                                "Exported HTML → {name} ({} diagram(s), {} embedded image(s))",
                                report.diagrams_rendered, report.images_embedded
                            ),
                            cx,
                        );
                    }
                    Err(err) => {
                        this.set_status(format!("HTML export failed: {err}"), cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn export_active_tab_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            self.set_status("No active document to export", cx);
            return;
        };
        let markdown = tab.content.clone();
        let source_path = tab.path.clone();
        let stem = source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| tab.title.trim_end_matches(".md").to_string());
        let title = stem.clone();
        let default_dir = source_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.explorer.root.clone())
            .or_else(dirs::document_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{stem}.pdf");
        let opts = crate::export::ExportOptions::for_pdf(&self.settings, title, source_path);
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));
        let bg = cx.background_executor().clone();

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(chosen))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.set_status("Rendering print-ready PDF…", cx);
                });
                let out_path = chosen.clone();
                let res = bg
                    .spawn(async move {
                        crate::export::export_markdown_to_pdf(&markdown, &out_path, &opts)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(report) => {
                        let name = chosen
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| chosen.display().to_string());
                        let kb = (report.bytes as f64 / 1024.0).round() as usize;
                        this.set_status(
                            format!("Exported PDF → {name} ({kb} KB via {})", report.engine),
                            cx,
                        );
                    }
                    Err(err) => {
                        this.set_status(format!("PDF export failed: {err}"), cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn copy_active_tab_rich_html(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            self.set_status("No active document to copy", cx);
            return;
        };
        let markdown = tab.content.clone();
        let title = tab.title.clone();
        let source_path = tab.path.clone();
        let opts = crate::export::ExportOptions::for_rich_clipboard(
            &self.settings,
            title,
            source_path,
        );
        self.set_status("Rendering rich HTML for clipboard…", cx);

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    let report = crate::export::export_markdown_to_html(&markdown, &opts);
                    crate::export::copy_rich_html_to_clipboard(&report.html, &markdown)?;
                    Ok::<usize, String>(report.diagrams_rendered)
                })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(diagrams) => {
                    let extra = if diagrams > 0 {
                        format!(" (+ {diagrams} SVG diagram(s))")
                    } else {
                        String::new()
                    };
                    this.set_status(
                        format!(
                            "Copied rich HTML{extra} — paste into Word, Outlook, Confluence, or Notion"
                        ),
                        cx,
                    );
                }
                Err(err) => {
                    this.set_status(format!("Rich HTML copy failed: {err}"), cx);
                }
            });
        })
        .detach();
    }

    pub fn print_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            self.set_status("No active document to print", cx);
            return;
        };
        let markdown = tab.content.clone();
        let source_path = tab.path.clone();
        let title = tab.title.trim_end_matches(".md").to_string();
        let opts = crate::export::ExportOptions::for_pdf(&self.settings, title, source_path);
        self.set_status("Preparing print preview…", cx);

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    let mut report = crate::export::export_markdown_to_html(&markdown, &opts);
                    report.html = report.html.replacen(
                        "</body>",
                        "<script>window.addEventListener('load',function(){setTimeout(function(){window.print();},150);});</script>\n</body>",
                        1,
                    );
                    let stamp = SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    let tmp = std::env::temp_dir().join(format!("vmd-print-{stamp}.html"));
                    std::fs::write(&tmp, report.html.as_bytes())
                        .map_err(|e| format!("Failed to write print preview HTML: {e}"))?;
                    Ok::<PathBuf, String>(tmp)
                })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(tmp) => {
                    open_external_uri(&tmp.to_string_lossy());
                    this.set_status("Opened print dialog in default browser", cx);
                }
                Err(err) => {
                    this.set_status(format!("Print preview failed: {err}"), cx);
                }
            });
        })
        .detach();
    }

    /// Handles double-clicking a rendered Markdown block in View or Split mode.
    /// - In View mode (when `editor.doubleClickToEdit` is enabled): switches to Edit at `source_line`.
    /// - In Split mode: jumps and focuses the Editor cursor at `source_line`.
    pub fn handle_viewer_block_double_click(
        &mut self,
        source_line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_open
            || self.graph_open
            || self.palette_mode.is_some()
            || self.lightbox.is_some()
            || self.review_draft.is_some()
            || self.shortcuts_help_open
        {
            return;
        }
        let Some(mode) = self.active_tab().map(|t| t.mode) else {
            return;
        };
        let line_1based = source_line.max(1);
        match mode {
            ViewMode::View => {
                if !self.settings.double_click_to_edit {
                    return;
                }
                self.set_view_mode(ViewMode::Edit, window, cx);
                self.position_active_editor_at_line(line_1based, window, cx);
                self.set_status(format!("Editing at line {line_1based}"), cx);
            }
            ViewMode::Split => {
                self.position_active_editor_at_line(line_1based, window, cx);
                self.split_sync_lock = Some((SplitSyncSource::Editor, Instant::now()));
                self.set_status(format!("Editor jumped to line {line_1based}"), cx);
            }
            ViewMode::Edit => {}
        }
    }

    fn position_active_editor_at_line(
        &mut self,
        line_1based: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(editor) = self.tabs.get(tab_idx).and_then(|t| t.editor.clone()) else {
            return;
        };
        let line_0based = line_1based.saturating_sub(1) as u32;
        let pos = lsp_types::Position::new(line_0based, 0);
        editor.update(cx, |state, cx| {
            state.set_cursor_position(pos, window, cx);
            // Position viewport cleanly a few lines above the target line when layout is known
            let line_h = state.line_height().map(f32::from).unwrap_or(21.0).max(8.0);
            let desired_top_line = line_0based.saturating_sub(4) as f64;
            let target_y = -(desired_top_line * line_h as f64);
            state.set_scroll_y_f64(target_y, cx);
            state.focus(window, cx);
        });
        let cur_editor_y = editor.read(cx).scroll_y_f64() as f32;
        self.last_synced_editor_scroll_y = Some(cur_editor_y);
        self.last_synced_editor_cursor_line = Some(line_0based);
        cx.notify();
    }

    pub fn scroll_to_heading_query(&mut self, query: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let q_lower = query.trim().to_ascii_lowercase();
        let q_slug = heading_slug(query);
        let found = tab
            .parsed
            .headings
            .iter()
            .find(|h| h.text.to_ascii_lowercase() == q_lower || heading_slug(&h.text) == q_slug)
            .or_else(|| {
                tab.parsed
                    .headings
                    .iter()
                    .find(|h| h.text.to_ascii_lowercase().contains(&q_lower))
            })
            .map(|h| h.block_index);
        if let Some(block_idx) = found {
            self.scroll_viewer_to_block(block_idx, cx);
        }
    }

    pub fn scroll_to_source_line(&mut self, target_line: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let mut best_block = 0usize;
        for (idx, block) in tab.parsed.blocks.iter().enumerate() {
            let line = byte_offset_to_line(&tab.content, block.source_range.start);
            if line <= target_line {
                best_block = idx;
            } else {
                break;
            }
        }
        self.scroll_viewer_to_block(best_block, cx);
    }

    pub fn set_status(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = Some(msg.into());
        cx.notify();
    }

    fn persist_history_async(&self, cx: &mut Context<Self>) {
        let snapshot = self.history.clone();
        cx.background_executor()
            .spawn(async move {
                snapshot.save();
            })
            .detach();
    }

    pub fn build_session_snapshot(&self, window: Option<&Window>) -> SessionState {
        let mut open_tabs = Vec::new();
        let mut active_tab_index = None;
        let mut secondary_tab_index = None;
        for (idx, tab) in self.tabs.iter().enumerate() {
            if let Some(path) = &tab.path {
                if self.active_tab_index == Some(idx) {
                    active_tab_index = Some(open_tabs.len());
                }
                if self.secondary_tab_index == Some(idx) {
                    secondary_tab_index = Some(open_tabs.len());
                }
                open_tabs.push(SessionTab {
                    path: path.clone(),
                    mode: tab.mode,
                });
            }
        }

        let window_bounds = window.map(|w| {
            let wb = w.window_bounds();
            let bounds = wb.get_bounds();
            SavedWindowBounds {
                x: f32::from(bounds.origin.x),
                y: f32::from(bounds.origin.y),
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
                maximized: w.is_maximized(),
            }
        });

        SessionState {
            open_tabs,
            active_tab_index,
            secondary_tab_index,
            secondary_mode: self.secondary_mode,
            dual_sync_scroll: self.dual_sync_scroll,
            workspace_root: self.explorer.root.clone(),
            sidebar_open: if self.slide_mode {
                self.slide_prev_sidebar_open
            } else if self.zen_mode {
                self.zen_prev_sidebar_open
            } else {
                self.sidebar_open
            },
            sidebar_tab: match self.sidebar_tab {
                SidebarTab::Explorer => SavedSidebarTab::Explorer,
                SidebarTab::Outline => SavedSidebarTab::Outline,
                SidebarTab::Search => SavedSidebarTab::Search,
                SidebarTab::TasksAndReview => SavedSidebarTab::TasksAndReview,
            },
            markdown_only: self.explorer.markdown_only,
            dark_mode: self.dark_mode,
            auto_save: self.auto_save,
            window_bounds,
        }
    }

    pub fn save_session_sync(&self, window: Option<&Window>) {
        self.build_session_snapshot(window).save();
    }

    pub fn persist_session_async(&self, window: Option<&Window>, cx: &mut Context<Self>) {
        let snapshot = self.build_session_snapshot(window);
        cx.background_executor()
            .spawn(async move {
                snapshot.save();
            })
            .detach();
    }

    pub fn queue_diagrams_for_active_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.active_tab_index {
            self.queue_diagrams_for_tab_index(idx, cx);
        }
        if let Some(sec_idx) = self.secondary_tab_index
            && Some(sec_idx) != self.active_tab_index
        {
            self.queue_diagrams_for_tab_index(sec_idx, cx);
        }
    }

    pub fn queue_diagrams_for_tab_index(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        let mut jobs: Vec<(DiagramDialect, String, u64)> = Vec::new();
        let mut inline_math_jobs: Vec<String> = Vec::new();
        collect_diagrams(&tab.parsed.blocks, &mut jobs);
        collect_complex_inline_math(&tab.parsed.blocks, &mut inline_math_jobs);
        for footnote in &tab.parsed.footnotes {
            collect_diagrams(&footnote.blocks, &mut jobs);
            collect_complex_inline_math(&footnote.blocks, &mut inline_math_jobs);
        }

        let dark_mode = self.dark_mode;
        let preset = self.settings.mermaid_preset;
        let scale_tenths = self.settings.mermaid_scale_tenths;
        let scale = self.settings.mermaid_scale();
        let ext_plugins = self.settings.dialect_external_plugins;
        let viewer_font_size = self.settings.viewer_font_size;

        for (dialect, source, content_hash) in jobs {
            let key = DiagramCacheKey::new(
                &dialect,
                content_hash,
                dark_mode,
                preset,
                scale_tenths,
            );
            if !self.diagram_cache.begin_render(key) {
                continue;
            }

            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let result = bg
                    .spawn(async move {
                        render_diagram_blocking(
                            &dialect,
                            &source,
                            preset,
                            dark_mode,
                            scale,
                            ext_plugins,
                        )
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.diagram_cache.finish_render(key, result);
                    cx.notify();
                });
            })
            .detach();
        }

        // Render complex inline LaTeX math (`$\frac{a}{b}$`, `$\sum$`, etc.) to crisp STIX Two Math PNG chips
        for tex in inline_math_jobs {
            let key = DiagramCacheKey::for_inline_math(&tex, dark_mode, viewer_font_size, scale_tenths);
            if !self.diagram_cache.begin_render(key) {
                continue;
            }
            let bg = cx.background_executor().clone();
            let font_pt = viewer_font_size as i64;
            cx.spawn(async move |this, cx| {
                let result = bg
                    .spawn(async move {
                        crate::dialects::latex::render_inline_png(&tex, dark_mode, font_pt, scale)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.diagram_cache.finish_render(key, result);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn reset_split_sync_state(&mut self) {
        self.last_synced_editor_scroll_y = None;
        self.last_synced_viewer_scroll_y = None;
        self.last_synced_editor_cursor_line = None;
        self.split_sync_lock = None;
    }

    fn sync_split_scroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.settings.sync_split_scroll {
            return;
        }
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let (mode, editor, viewer_scroll, total_lines) = {
            let Some(tab) = self.tabs.get(tab_idx) else {
                return;
            };
            let Some(editor) = tab.editor.clone() else {
                return;
            };
            (
                tab.mode,
                editor,
                tab.viewer_scroll.clone(),
                tab.parsed.stats.lines.max(1),
            )
        };
        if mode != ViewMode::Split {
            return;
        }

        let (editor_y, editor_line_h, editor_content_h, visible_rows, cursor_line) = {
            let ed = editor.read(cx);
            (
                ed.scroll_y_f64() as f32,
                ed.line_height().map(f32::from).unwrap_or(21.0).max(8.0),
                ed.content_height_f64() as f32,
                ed.visible_row_range(),
                ed.cursor_position().line,
            )
        };
        let viewer_y = f32::from(viewer_scroll.offset().y);
        let viewer_max = f32::from(viewer_scroll.max_offset().y).abs();
        let viewport_h = f32::from(viewer_scroll.bounds().size.height)
            .max(f32::from(window.viewport_size().height) - if self.zen_mode { 0.0 } else { 110.0 })
            .max(120.0);
        let editor_max_scroll = if editor_content_h > viewport_h {
            (editor_content_h - viewport_h).max(1.0)
        } else {
            ((total_lines as f32 * editor_line_h) - viewport_h).max(1.0)
        };

        // Initialize baseline on first Split frame without causing an unexpected jump.
        let (Some(prev_editor_y), Some(prev_viewer_y)) = (
            self.last_synced_editor_scroll_y,
            self.last_synced_viewer_scroll_y,
        ) else {
            self.last_synced_editor_scroll_y = Some(editor_y);
            self.last_synced_viewer_scroll_y = Some(viewer_y);
            self.last_synced_editor_cursor_line = Some(cursor_line);
            return;
        };

        let now = Instant::now();
        let lock_active = self.split_sync_lock.and_then(|(src, ts)| {
            if now.duration_since(ts) < Duration::from_millis(180) {
                Some(src)
            } else {
                None
            }
        });

        let editor_moved = (editor_y - prev_editor_y).abs() >= 1.5;
        let viewer_moved = (viewer_y - prev_viewer_y).abs() >= 1.5;
        let cursor_jumped = self
            .last_synced_editor_cursor_line
            .is_some_and(|prev| prev.abs_diff(cursor_line) >= 3);

        if (editor_moved || cursor_jumped) && lock_active != Some(SplitSyncSource::Viewer) {
            self.last_synced_editor_scroll_y = Some(editor_y);
            self.last_synced_editor_cursor_line = Some(cursor_line);

            if viewer_max > 1.0 {
                let target_line_1based = if editor_moved {
                    // Blend laid-out top line with bottom-clamp ratio so bottom of editor reaches 100% of preview.
                    let raw_top_line = if let Some(ref range) = visible_rows {
                        range.start as f32 + 1.0
                    } else {
                        (editor_y.abs() / editor_line_h) + 1.0
                    };
                    let scroll_frac = (editor_y.abs() / editor_max_scroll).clamp(0.0, 1.0);
                    if scroll_frac > 0.85 {
                        let t = ((scroll_frac - 0.85) / 0.15).clamp(0.0, 1.0);
                        raw_top_line + (total_lines as f32 - raw_top_line) * t
                    } else {
                        raw_top_line
                    }
                } else {
                    (cursor_line + 1) as f32
                };

                let ratio = {
                    let Some(tab) = self.tabs.get(tab_idx) else {
                        return;
                    };
                    line_to_viewer_ratio(target_line_1based, &tab.content, &tab.parsed.blocks)
                };
                let target_viewer_y = -(viewer_max * ratio);
                if (target_viewer_y - viewer_y).abs() >= 1.5 {
                    self.cancel_smooth_scroll();
                    viewer_scroll.set_offset(point(px(0.), px(target_viewer_y)));
                    self.last_synced_viewer_scroll_y = Some(target_viewer_y);
                    self.split_sync_lock = Some((SplitSyncSource::Editor, now));
                }
            }
        } else if viewer_moved && !editor_moved && lock_active != Some(SplitSyncSource::Editor) {
            self.last_synced_viewer_scroll_y = Some(viewer_y);

            if viewer_max > 1.0 {
                let viewer_ratio = (viewer_y.abs() / viewer_max).clamp(0.0, 1.0);
                let target_line_1based = {
                    let Some(tab) = self.tabs.get(tab_idx) else {
                        return;
                    };
                    viewer_ratio_to_source_line(
                        viewer_ratio,
                        &tab.content,
                        &tab.parsed.blocks,
                        total_lines,
                    )
                };
                let target_editor_y = if viewer_ratio >= 0.995 {
                    -editor_max_scroll
                } else {
                    -(((target_line_1based - 1.0).max(0.0)) * editor_line_h)
                        .clamp(0.0, editor_max_scroll)
                };
                if (target_editor_y - editor_y).abs() >= 1.5 {
                    editor.update(cx, |state, cx| {
                        state.set_scroll_y_f64(target_editor_y as f64, cx);
                    });
                    self.last_synced_editor_scroll_y = Some(target_editor_y);
                    self.split_sync_lock = Some((SplitSyncSource::Viewer, now));
                }
            }
        } else {
            self.last_synced_editor_scroll_y = Some(editor_y);
            self.last_synced_viewer_scroll_y = Some(viewer_y);
            self.last_synced_editor_cursor_line = Some(cursor_line);
        }
    }

    /// Synchronizes vertical scroll ratios between Primary and Secondary panes when
    /// dual-pane side-by-side comparison and `dual_sync_scroll` are active.
    fn sync_dual_pane_scroll(&mut self) {
        if !self.dual_sync_scroll
            || self.settings_open
            || self.graph_open
            || self.slide_mode
            || self.diff_view_open
        {
            return;
        }
        let (Some(primary_idx), Some(_sec_idx)) = (self.active_tab_index, self.secondary_tab_index)
        else {
            return;
        };
        let Some(primary_tab) = self.tabs.get(primary_idx) else {
            return;
        };
        if primary_tab.mode == ViewMode::Edit || self.secondary_mode == ViewMode::Edit {
            return;
        }

        let primary_scroll = primary_tab.viewer_scroll.clone();
        let secondary_scroll = self.secondary_scroll.clone();

        let primary_y = f32::from(primary_scroll.offset().y);
        let primary_max = f32::from(primary_scroll.max_offset().y).abs();
        let secondary_y = f32::from(secondary_scroll.offset().y);
        let secondary_max = f32::from(secondary_scroll.max_offset().y).abs();

        let now = Instant::now();
        let lock_active = self.dual_sync_lock.and_then(|(src, at)| {
            if now.duration_since(at) < Duration::from_millis(180) {
                Some(src)
            } else {
                None
            }
        });
        if lock_active.is_none() {
            self.dual_sync_lock = None;
        }

        let primary_moved = self
            .last_dual_primary_scroll_y
            .is_some_and(|prev| (primary_y - prev).abs() >= 1.0);
        let secondary_moved = self
            .last_dual_secondary_scroll_y
            .is_some_and(|prev| (secondary_y - prev).abs() >= 1.0);

        if primary_moved && !secondary_moved && lock_active != Some(ActivePane::Secondary) {
            self.last_dual_primary_scroll_y = Some(primary_y);
            if let Some(target_sec_y) =
                compute_dual_sync_target_y(primary_y, primary_max, secondary_max)
                && (target_sec_y - secondary_y).abs() >= 1.5
            {
                secondary_scroll.set_offset(point(px(0.), px(target_sec_y)));
                self.last_dual_secondary_scroll_y = Some(target_sec_y);
                self.dual_sync_lock = Some((ActivePane::Primary, now));
            }
        } else if secondary_moved && !primary_moved && lock_active != Some(ActivePane::Primary) {
            self.last_dual_secondary_scroll_y = Some(secondary_y);
            if let Some(target_pri_y) =
                compute_dual_sync_target_y(secondary_y, secondary_max, primary_max)
                && (target_pri_y - primary_y).abs() >= 1.5
            {
                self.cancel_smooth_scroll();
                primary_scroll.set_offset(point(px(0.), px(target_pri_y)));
                self.last_dual_primary_scroll_y = Some(target_pri_y);
                self.dual_sync_lock = Some((ActivePane::Secondary, now));
            }
        } else {
            self.last_dual_primary_scroll_y = Some(primary_y);
            self.last_dual_secondary_scroll_y = Some(secondary_y);
        }
    }

    // ========================================================================
    // Keyboard Action Handlers
    // ========================================================================

    fn on_toggle_edit(&mut self, _: &ToggleEditMode, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mode) = self.active_tab().map(|t| t.mode.toggle_edit()) {
            self.set_view_mode(mode, window, cx);
        }
    }

    fn on_toggle_split(
        &mut self,
        _: &ToggleSplitMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = match self.active_tab().map(|t| t.mode) {
            Some(ViewMode::Split) => ViewMode::View,
            Some(_) => ViewMode::Split,
            None => return,
        };
        self.set_view_mode(next, window, cx);
    }

    fn on_mode_view(&mut self, _: &ModeView, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(ViewMode::View, window, cx);
    }

    fn on_mode_split(&mut self, _: &ModeSplit, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(ViewMode::Split, window, cx);
    }

    fn on_mode_edit(&mut self, _: &ModeEdit, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(ViewMode::Edit, window, cx);
    }

    fn on_toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.sidebar_tab;
        self.toggle_sidebar_tab(tab, window, cx);
    }

    fn on_open_file(&mut self, _: &OpenFileAction, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_open_file(window, cx);
    }

    fn on_open_folder(
        &mut self,
        _: &OpenFolderAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt_open_folder(window, cx);
    }

    fn on_save_file(&mut self, _: &SaveFileAction, window: &mut Window, cx: &mut Context<Self>) {
        self.save_active_tab(window, cx);
    }

    fn on_new_file(&mut self, _: &NewFileAction, window: &mut Window, cx: &mut Context<Self>) {
        self.new_untitled_tab(window, cx);
    }

    fn on_new_vault_note(
        &mut self,
        _: &NewVaultNoteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(dir) = self.default_vault_dir() {
            self.start_explorer_prompt(ExplorerPromptKind::NewNote, dir, None, window, cx);
        } else {
            self.new_untitled_tab(window, cx);
        }
    }

    fn on_rename_active_note(
        &mut self,
        _: &RenameActiveNoteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette_mode.is_some() || self.settings_open || self.review_draft.is_some() {
            return;
        }
        if let Some(path) = self.active_tab().and_then(|t| t.path.clone())
            && let Some(parent) = path.parent().map(Path::to_path_buf)
        {
            self.start_explorer_prompt(
                ExplorerPromptKind::Rename,
                parent,
                Some(path),
                window,
                cx,
            );
        }
    }

    fn on_close_tab(&mut self, _: &CloseTabAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.active_tab_index {
            self.close_tab(idx, window, cx);
        }
    }

    fn on_next_tab(&mut self, _: &NextTabAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() > 1
            && let Some(idx) = self.active_tab_index
        {
            let next = (idx + 1) % self.tabs.len();
            self.select_tab(next, window, cx);
        }
    }

    fn on_prev_tab(&mut self, _: &PrevTabAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() > 1
            && let Some(idx) = self.active_tab_index
        {
            let prev = if idx == 0 {
                self.tabs.len() - 1
            } else {
                idx - 1
            };
            self.select_tab(prev, window, cx);
        }
    }

    fn on_nav_back(&mut self, _: &NavBackAction, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_back(window, cx);
    }

    fn on_nav_forward(
        &mut self,
        _: &NavForwardAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_forward(window, cx);
    }

    fn on_nav_back_view(
        &mut self,
        _: &NavBackViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_reader_active(window) {
            self.navigate_back(window, cx);
        }
    }

    fn on_nav_forward_view(
        &mut self,
        _: &NavForwardViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_reader_active(window) {
            self.navigate_forward(window, cx);
        }
    }

    fn on_scroll_view_up(
        &mut self,
        _: &ScrollViewUpAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            self.smooth_scroll_viewer_by(-ARROW_SCROLL_STEP_PX, cx);
        }
    }

    fn on_scroll_view_down(
        &mut self,
        _: &ScrollViewDownAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            self.smooth_scroll_viewer_by(ARROW_SCROLL_STEP_PX, cx);
        }
    }

    fn on_scroll_view_page_up(
        &mut self,
        _: &ScrollViewPageUpAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            let delta = compute_page_scroll_delta(self.viewer_page_height(window));
            self.smooth_scroll_viewer_by(-delta, cx);
        }
    }

    fn on_scroll_view_page_down(
        &mut self,
        _: &ScrollViewPageDownAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            let delta = compute_page_scroll_delta(self.viewer_page_height(window));
            self.smooth_scroll_viewer_by(delta, cx);
        }
    }

    fn on_scroll_view_top(
        &mut self,
        _: &ScrollViewTopAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            self.smooth_scroll_viewer_to_edge(false, cx);
        }
    }

    fn on_scroll_view_bottom(
        &mut self,
        _: &ScrollViewBottomAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_view_scroll_active(window) {
            self.smooth_scroll_viewer_to_edge(true, cx);
        }
    }

    fn on_toggle_properties(
        &mut self,
        _: &TogglePropertiesAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_properties_expanded(cx);
    }

    fn on_zoom_in(&mut self, _: &ZoomInAction, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_reader_font(1, window, cx);
    }

    fn on_zoom_out(&mut self, _: &ZoomOutAction, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_reader_font(-1, window, cx);
    }

    fn on_zoom_reset(&mut self, _: &ZoomResetAction, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_reader_font(window, cx);
    }

    fn on_open_theme_picker(
        &mut self,
        _: &OpenThemePickerAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_theme_picker(window, cx);
    }

    fn on_toggle_shortcuts_help(
        &mut self,
        _: &ToggleShortcutsHelpAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_shortcuts_help(window, cx);
    }

    fn on_toggle_shortcuts_help_view(
        &mut self,
        _: &ToggleShortcutsHelpViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shortcuts_help_open || self.is_view_reader_active(window) {
            self.toggle_shortcuts_help(window, cx);
        }
    }

    fn on_toggle_bookmark(
        &mut self,
        _: &ToggleBookmarkAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_active_bookmark(cx);
    }

    fn on_format_bold(
        &mut self,
        _: &FormatBoldAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_editor_wrap("**", "**", "bold", window, cx);
    }

    fn on_format_italic(
        &mut self,
        _: &FormatItalicAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_editor_wrap("*", "*", "italic", window, cx);
    }

    fn on_format_link(
        &mut self,
        _: &FormatLinkAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_editor_link(window, cx);
    }

    fn on_format_code(
        &mut self,
        _: &FormatCodeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_editor_wrap("`", "`", "code", window, cx);
    }

    fn on_toggle_task_line(
        &mut self,
        _: &ToggleTaskLineAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_editor_task_line(window, cx);
    }

    fn on_paste_image(
        &mut self,
        _: &PasteImageAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.try_paste_clipboard_image(window, cx) {
            self.set_status("No image found on clipboard", cx);
        }
    }

    fn on_open_daily_note(
        &mut self,
        _: &OpenDailyNoteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_daily_note(window, cx);
    }

    fn on_insert_template(
        &mut self,
        _: &InsertTemplateAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_palette(PaletteMode::Templates, "", window, cx);
    }

    fn on_open_graph_view(
        &mut self,
        _: &OpenGraphViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_graph_view(window, cx);
    }

    fn on_toggle_theme(
        &mut self,
        _: &ToggleThemeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_theme(window, cx);
    }

    fn on_open_settings(
        &mut self,
        _: &OpenSettingsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_settings(window, cx);
    }

    fn on_open_command_palette(
        &mut self,
        _: &OpenCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette_mode == Some(PaletteMode::Commands) {
            self.close_palette(window, cx);
        } else {
            self.open_palette(PaletteMode::Commands, "", window, cx);
        }
    }

    fn on_open_quick_open(
        &mut self,
        _: &OpenQuickOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette_mode == Some(PaletteMode::QuickOpen) {
            self.close_palette(window, cx);
        } else {
            self.open_palette(PaletteMode::QuickOpen, "", window, cx);
        }
    }

    fn on_goto_heading(
        &mut self,
        _: &GoToHeadingAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_palette(PaletteMode::QuickOpen, "@", window, cx);
    }

    fn on_open_find(&mut self, _: &OpenFindInView, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find_bar(window, cx);
    }

    fn on_find_next(&mut self, _: &FindNextAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.jump_find_match(true, cx);
    }

    fn on_find_prev(&mut self, _: &FindPrevAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.jump_find_match(false, cx);
    }

    fn on_open_workspace_search(
        &mut self,
        _: &OpenWorkspaceSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_open = false; // ensure toggle opens Search directly
        self.toggle_sidebar_tab(SidebarTab::Search, window, cx);
    }

    fn on_open_tasks_and_review(
        &mut self,
        _: &OpenTasksAndReview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sidebar_tab(SidebarTab::TasksAndReview, window, cx);
    }

    fn on_toggle_follow_agent(
        &mut self,
        _: &ToggleFollowAgent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_follow_agent(window, cx);
    }

    fn on_toggle_always_on_top(
        &mut self,
        _: &ToggleAlwaysOnTop,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_always_on_top(window, cx);
    }

    fn on_toggle_zen_mode(
        &mut self,
        _: &ToggleZenModeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_zen_mode(window, cx);
    }

    fn on_toggle_slide_mode(
        &mut self,
        _: &ToggleSlideModeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_slide_mode(window, cx);
    }

    fn on_slide_next(&mut self, _: &SlideNextAction, _: &mut Window, cx: &mut Context<Self>) {
        if self.slide_jumper_open {
            self.slide_jumper_open = false;
        }
        self.step_slide(1, cx);
    }

    fn on_slide_prev(&mut self, _: &SlidePrevAction, _: &mut Window, cx: &mut Context<Self>) {
        if self.slide_jumper_open {
            self.slide_jumper_open = false;
        }
        self.step_slide(-1, cx);
    }

    fn on_slide_first(&mut self, _: &SlideFirstAction, _: &mut Window, cx: &mut Context<Self>) {
        self.jump_to_slide(0, cx);
    }

    fn on_slide_last(&mut self, _: &SlideLastAction, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.active_slide_count().saturating_sub(1);
        self.jump_to_slide(last, cx);
    }

    fn on_slide_jumper_toggle(
        &mut self,
        _: &SlideJumperToggleAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_slide_jumper(cx);
    }

    fn on_toggle_writing_squigglies(
        &mut self,
        _: &ToggleWritingSquiggliesAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_writing_squigglies(window, cx);
    }

    fn on_toggle_writing_popover(
        &mut self,
        _: &ToggleWritingPopoverAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_writing_popover(window, cx);
    }

    fn on_toggle_floating_toc(
        &mut self,
        _: &ToggleFloatingTocAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_floating_toc(window, cx);
    }

    fn on_toggle_sync_split_scroll(
        &mut self,
        _: &ToggleSyncSplitScrollAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sync_split_scroll(window, cx);
    }

    fn on_export_html(&mut self, _: &ExportHtmlAction, window: &mut Window, cx: &mut Context<Self>) {
        self.export_active_tab_html(window, cx);
    }

    fn on_export_pdf(&mut self, _: &ExportPdfAction, window: &mut Window, cx: &mut Context<Self>) {
        self.export_active_tab_pdf(window, cx);
    }

    fn on_copy_rich_html(
        &mut self,
        _: &CopyRichHtmlAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.copy_active_tab_rich_html(cx);
    }

    fn on_toggle_diff_view(
        &mut self,
        _: &ToggleDiffViewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_diff_view(window, cx);
    }

    fn on_open_to_side(
        &mut self,
        _: &OpenToSideAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.secondary_tab_index.is_some() {
            self.focus_pane(ActivePane::Secondary, window, cx);
        } else {
            self.open_active_or_next_to_side(window, cx);
        }
    }

    fn on_close_side_pane(
        &mut self,
        _: &CloseSidePaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_side_pane(window, cx);
    }

    fn on_swap_panes(&mut self, _: &SwapPanesAction, window: &mut Window, cx: &mut Context<Self>) {
        self.swap_panes(window, cx);
    }

    fn on_focus_primary_pane(
        &mut self,
        _: &FocusPrimaryPaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_pane(ActivePane::Primary, window, cx);
    }

    fn on_focus_secondary_pane(
        &mut self,
        _: &FocusSecondaryPaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_pane(ActivePane::Secondary, window, cx);
    }

    fn on_toggle_dual_sync_scroll(
        &mut self,
        _: &ToggleDualSyncScrollAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_dual_sync_scroll(window, cx);
    }

    fn on_format_table(
        &mut self,
        _: &FormatTableAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.format_table_in_focused_editor(window, cx);
    }

    fn on_insert_table(
        &mut self,
        _: &InsertTableAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_table_in_focused_editor(window, cx);
    }

    fn on_open_table_picker(
        &mut self,
        _: &OpenTablePickerAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_table_picker(cx);
    }

    fn on_toggle_health_dashboard(
        &mut self,
        _: &ToggleHealthDashboardAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_health_dashboard(cx);
    }

    fn on_open_workspace_replace(
        &mut self,
        _: &OpenWorkspaceReplace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_replace(window, cx);
    }

    fn on_smart_paste_html(
        &mut self,
        _: &SmartPasteHtmlAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.try_smart_paste_html(window, cx) {
            self.set_status("No rich HTML table or links found on clipboard", cx);
        }
    }

    fn on_apply_writing_fix(
        &mut self,
        action: &ApplyWritingFixAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_writing_fix(action.start..action.end, &action.replacement, window, cx);
    }

    fn on_learn_writing_word(
        &mut self,
        action: &LearnWritingWordAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.learn_writing_word(&action.word, cx);
    }

    fn on_ignore_writing_word(
        &mut self,
        action: &IgnoreWritingWordAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ignore_writing_word(&action.word, cx);
    }

    fn on_next_change(
        &mut self,
        _: &NextExternalChange,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jump_external_change(true, cx);
    }

    fn on_prev_change(
        &mut self,
        _: &PrevExternalChange,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jump_external_change(false, cx);
    }

    fn on_copy_agent_context(
        &mut self,
        _: &CopyAgentContext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.copy_active_doc_agent_context(cx);
    }

    fn on_copy_review_prompt(
        &mut self,
        _: &CopyReviewPrompt,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.copy_review_prompt_to_clipboard(false, cx);
    }

    fn on_palette_up(&mut self, _: &PaletteUp, _window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_mode.is_some() {
            self.move_palette_selection(-1, cx);
        }
    }

    fn on_palette_down(&mut self, _: &PaletteDown, _window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_mode.is_some() {
            self.move_palette_selection(1, cx);
        }
    }

    fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts_help_open {
            self.close_shortcuts_help(window, cx);
            return;
        }
        if self.theme_picker_open {
            self.close_theme_picker(window, cx);
            return;
        }
        if self.writing_popover_open {
            self.close_writing_popover(window, cx);
            return;
        }
        if self.explorer_context_menu.take().is_some() {
            cx.notify();
            return;
        }
        if self.tab_context_menu.take().is_some() {
            cx.notify();
            return;
        }
        if self.explorer_prompt.is_some() {
            self.cancel_explorer_prompt(window, cx);
            return;
        }
        if self.frontmatter_edit_key.is_some() {
            self.cancel_edit_frontmatter_property(window, cx);
            return;
        }
        if self.frontmatter_add_open {
            self.cancel_frontmatter_property(window, cx);
            return;
        }
        if self.table_picker_open {
            self.close_table_picker(cx);
            return;
        }
        if self.inline_table_editor.is_some() {
            self.commit_inline_table_editor(window, cx);
            return;
        }
        if self.lightbox.is_some() {
            self.lightbox = None;
            cx.notify();
            return;
        }
        if self.palette_mode.is_some() {
            self.close_palette(window, cx);
            return;
        }
        if self.review_draft.is_some() {
            self.cancel_review_comment(window, cx);
            return;
        }
        if self.find_open {
            self.close_find_bar(window, cx);
            return;
        }
        if self.global_shortcut_editing {
            self.cancel_custom_global_shortcut(window, cx);
            return;
        }
        if self.languagetool_url_editing {
            self.cancel_languagetool_url_edit(window, cx);
            return;
        }
        if self.settings_open {
            self.settings_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        if self.diff_view_open {
            self.close_diff_view(window, cx);
            return;
        }
        if self.health_dashboard_open {
            self.close_health_dashboard(cx);
            window.focus(&self.focus_handle, cx);
            return;
        }
        if self.graph_open {
            self.graph_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        if self.slide_jumper_open {
            self.slide_jumper_open = false;
            cx.notify();
            return;
        }
        if self.slide_mode {
            self.exit_slide_mode(window, cx);
            return;
        }
        if self.zen_mode {
            self.exit_zen_mode(window, cx);
            return;
        }
        if self.settings.esc_minimizes_to_tray {
            self.minimize_to_tray(window, cx);
        }
    }

    fn on_minimize_to_tray(
        &mut self,
        _: &MinimizeToTray,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_escape(window, cx);
    }

    fn on_input_escape(&mut self, _: &InputEscape, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_escape(window, cx);
    }

    fn on_quit(&mut self, _: &QuitApp, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_autosave_sync();
        self.save_session_sync(Some(window));
        crate::tray::shutdown_tray();
        cx.quit();
    }
}

fn open_external_uri(target: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", target])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

fn collect_diagrams(blocks: &[Block], out: &mut Vec<(DiagramDialect, String, u64)>) {
    for block in blocks {
        match &block.kind {
            BlockKind::Diagram {
                dialect,
                source,
                content_hash,
            } => {
                out.push((dialect.clone(), source.clone(), *content_hash));
            }
            BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
                collect_diagrams(children, out);
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_diagrams(&item.blocks, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_complex_inline_math(blocks: &[Block], out: &mut Vec<String>) {
    fn walk_inlines(inlines: &[Inline], out: &mut Vec<String>) {
        for inline in inlines {
            match inline {
                Inline::Math(tex) if crate::dialects::latex::is_complex_inline_math(tex) => {
                    out.push(tex.clone());
                }
                Inline::Strong(c)
                | Inline::Emphasis(c)
                | Inline::Strikethrough(c)
                | Inline::Link { children: c, .. } => walk_inlines(c, out),
                _ => {}
            }
        }
    }
    for block in blocks {
        match &block.kind {
            BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                walk_inlines(inlines, out);
            }
            BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
                collect_complex_inline_math(children, out);
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_complex_inline_math(&item.blocks, out);
                }
            }
            BlockKind::Table(table) => {
                for cell in &table.headers {
                    walk_inlines(cell, out);
                }
                for row in &table.rows {
                    for cell in row {
                        walk_inlines(cell, out);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Render for VmdApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_split_scroll(window, cx);
        self.sync_dual_pane_scroll();
        let palette = VmdPalette::for_theme(self.settings.app_theme);

        let viewport = window.viewport_size();
        let hide_chrome = self.zen_mode || self.slide_mode;
        let show_conflict = !self.slide_mode
            && !self.settings_open
            && !self.graph_open
            && self.active_tab().is_some_and(|t| t.disk_conflict);
        let show_create_note = !self.slide_mode
            && !self.settings_open
            && !self.graph_open
            && self.pending_create_note.is_some();
        let show_breadcrumbs = !hide_chrome
            && !self.settings_open
            && !self.graph_open
            && self.settings.show_breadcrumbs
            && self.active_tab().is_some();
        let show_find = !self.slide_mode
            && !self.settings_open
            && !self.graph_open
            && self.find_open
            && self
                .active_tab()
                .is_some_and(|t| matches!(t.mode, ViewMode::View | ViewMode::Split));

        let main_surface: AnyElement = if self.settings_open {
            render_settings_surface(self, &palette, cx).into_any_element()
        } else if self.health_dashboard_open {
            crate::ui::health::render_health_dashboard_surface(self, &palette, cx)
                .into_any_element()
        } else if self.graph_open {
            render_graph_surface(self, &palette, viewport, cx).into_any_element()
        } else if let Some(tab) = self.active_tab() {
            if self.slide_mode {
                crate::ui::slides::render_slide_deck_surface(
                    self, tab, &palette, viewport, window, cx,
                )
                .into_any_element()
            } else if self.diff_view_open {
                crate::ui::diff::render_diff_surface(self, tab, &palette, viewport, window, cx)
                    .into_any_element()
            } else {
                let primary_body: AnyElement = match tab.mode {
                ViewMode::View => {
                    render_markdown_viewer(self, tab, &palette, window, cx).into_any_element()
                }
                ViewMode::Edit => {
                    if let Some(editor) = &tab.editor {
                        let app_weak = cx.entity().downgrade();
                        let editor_for_menu = editor.clone();
                        let writing_shared = tab.writing_shared.clone();
                        let editor_widget = Editor::new(editor)
                            .bordered(false)
                            .appearance(false)
                            .h_full()
                            .w_full()
                            .context_menu(move |menu, _, cx| {
                                build_editor_writing_context_menu(
                                    menu,
                                    editor_for_menu.read(cx),
                                    &writing_shared,
                                )
                            })
                            .on_paste(move |clip, window, cx| {
                                app_weak
                                    .update(cx, |this, cx| {
                                        this.handle_editor_paste(clip, window, cx)
                                    })
                                    .unwrap_or(false)
                            });
                        let table_ctx = {
                            let st = editor.read(cx);
                            crate::editor_tools::inspect_table_at_cursor(
                                st.value().as_ref(),
                                st.cursor(),
                            )
                        };
                        let editor_stack = div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .when_some(table_ctx, |el, ctx| {
                                el.child(
                                    crate::ui::table_editor::render_contextual_table_toolbar(
                                        &ctx, 1, &palette, cx,
                                    ),
                                )
                            })
                            .child(div().flex_1().min_h_0().w_full().child(editor_widget));
                        if self.zen_mode && self.settings.zen_center_editor {
                            let col_w = (self.settings.reader_max_width.max(760) + 120) as f32;
                            div()
                                .key_context("VmdEditor")
                                .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                    if ev.keystroke.key == "tab"
                                        && !ev.keystroke.modifiers.control
                                        && !ev.keystroke.modifiers.alt
                                        && !ev.keystroke.modifiers.platform
                                        && this.navigate_focused_table_cell(
                                            !ev.keystroke.modifiers.shift,
                                            window,
                                            cx,
                                        )
                                    {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                }))
                                .size_full()
                                .bg(palette.editor_bg)
                                .flex()
                                .justify_center()
                                .px(px(36.))
                                .pt(px(44.))
                                .pb(px(32.))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_active_pane(ActivePane::Primary, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(col_w))
                                        .h_full()
                                        .child(editor_stack),
                                )
                                .into_any_element()
                        } else if self.zen_mode {
                            div()
                                .key_context("VmdEditor")
                                .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                    if ev.keystroke.key == "tab"
                                        && !ev.keystroke.modifiers.control
                                        && !ev.keystroke.modifiers.alt
                                        && !ev.keystroke.modifiers.platform
                                        && this.navigate_focused_table_cell(
                                            !ev.keystroke.modifiers.shift,
                                            window,
                                            cx,
                                        )
                                    {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                }))
                                .size_full()
                                .bg(palette.editor_bg)
                                .pt(px(32.))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_active_pane(ActivePane::Primary, cx);
                                    }),
                                )
                                .child(editor_stack)
                                .into_any_element()
                        } else {
                            div()
                                .key_context("VmdEditor")
                                .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                    if ev.keystroke.key == "tab"
                                        && !ev.keystroke.modifiers.control
                                        && !ev.keystroke.modifiers.alt
                                        && !ev.keystroke.modifiers.platform
                                        && this.navigate_focused_table_cell(
                                            !ev.keystroke.modifiers.shift,
                                            window,
                                            cx,
                                        )
                                    {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                }))
                                .size_full()
                                .bg(palette.editor_bg)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_active_pane(ActivePane::Primary, cx);
                                    }),
                                )
                                .child(editor_stack)
                                .into_any_element()
                        }
                    } else {
                        div().size_full().bg(palette.editor_bg).into_any_element()
                    }
                }
                ViewMode::Split => {
                    let editor_el: AnyElement = if let Some(editor) = &tab.editor {
                        let app_weak = cx.entity().downgrade();
                        let editor_for_menu = editor.clone();
                        let writing_shared = tab.writing_shared.clone();
                        let table_ctx = {
                            let st = editor.read(cx);
                            crate::editor_tools::inspect_table_at_cursor(
                                st.value().as_ref(),
                                st.cursor(),
                            )
                        };
                        div()
                            .key_context("VmdEditor")
                            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                if ev.keystroke.key == "tab"
                                    && !ev.keystroke.modifiers.control
                                    && !ev.keystroke.modifiers.alt
                                    && !ev.keystroke.modifiers.platform
                                    && this.navigate_focused_table_cell(
                                        !ev.keystroke.modifiers.shift,
                                        window,
                                        cx,
                                    )
                                {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            }))
                            .size_full()
                            .flex()
                            .flex_col()
                            .bg(palette.editor_bg)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.set_active_pane(ActivePane::Primary, cx);
                                }),
                            )
                            .when_some(table_ctx, |el, ctx| {
                                el.child(
                                    crate::ui::table_editor::render_contextual_table_toolbar(
                                        &ctx, 2, &palette, cx,
                                    ),
                                )
                            })
                            .child(
                                div().flex_1().min_h_0().w_full().child(
                                    Editor::new(editor)
                                        .bordered(false)
                                        .appearance(false)
                                        .h_full()
                                        .w_full()
                                        .context_menu(move |menu, _, cx| {
                                            build_editor_writing_context_menu(
                                                menu,
                                                editor_for_menu.read(cx),
                                                &writing_shared,
                                            )
                                        })
                                        .on_paste(move |clip, window, cx| {
                                            app_weak
                                                .update(cx, |this, cx| {
                                                    this.handle_editor_paste(clip, window, cx)
                                                })
                                                .unwrap_or(false)
                                        }),
                                ),
                            )
                            .into_any_element()
                    } else {
                        div().size_full().bg(palette.editor_bg).into_any_element()
                    };
                    let viewer_el =
                        render_markdown_viewer(self, tab, &palette, window, cx).into_any_element();

                    let split = h_resizable("vmd-split-pane")
                        .child(
                            resizable_panel()
                                .size_range(px(260.)..px(2400.))
                                .child(editor_el),
                        )
                        .child(
                            resizable_panel()
                                .size_range(px(260.)..px(2400.))
                                .child(viewer_el),
                        );
                    if self.zen_mode {
                        div()
                            .size_full()
                            .bg(palette.editor_bg)
                            .pt(px(24.))
                            .child(split)
                            .into_any_element()
                    } else {
                        split.into_any_element()
                    }
                }
                };

                if let Some(sec_idx) = self.secondary_tab_index
                    && let Some(sec_tab) = self.tabs.get(sec_idx)
                {
                    let primary_focused = self.active_pane == ActivePane::Primary;
                    let sec_focused = self.active_pane == ActivePane::Secondary;
                    let primary_title = tab.title.clone();
                    let primary_dirty = tab.is_dirty();
                    let sec_title = sec_tab.title.clone();
                    let sec_dirty = sec_tab.is_dirty();
                    let sec_mode = self.secondary_mode;
                    let same_tab = self.active_tab_index == Some(sec_idx);
                    let primary_using_editor = matches!(tab.mode, ViewMode::Edit | ViewMode::Split);
                    let can_render_sec_editor =
                        sec_mode != ViewMode::View && !(same_tab && primary_using_editor);
                    let multi_tabs = self.tabs.len() > 1;
                    let sync_on = self.dual_sync_scroll;

                    let secondary_body: AnyElement = if can_render_sec_editor
                        && let Some(editor) = &sec_tab.editor
                    {
                        let app_weak = cx.entity().downgrade();
                        let editor_for_menu = editor.clone();
                        let writing_shared = sec_tab.writing_shared.clone();
                        let sec_table_ctx = {
                            let st = editor.read(cx);
                            crate::editor_tools::inspect_table_at_cursor(
                                st.value().as_ref(),
                                st.cursor(),
                            )
                        };
                        div()
                            .key_context("VmdEditor")
                            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                if ev.keystroke.key == "tab"
                                    && !ev.keystroke.modifiers.control
                                    && !ev.keystroke.modifiers.alt
                                    && !ev.keystroke.modifiers.platform
                                    && this.navigate_focused_table_cell(
                                        !ev.keystroke.modifiers.shift,
                                        window,
                                        cx,
                                    )
                                {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            }))
                            .size_full()
                            .flex()
                            .flex_col()
                            .bg(palette.editor_bg)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.set_active_pane(ActivePane::Secondary, cx);
                                }),
                            )
                            .when_some(sec_table_ctx, |el, ctx| {
                                el.child(
                                    crate::ui::table_editor::render_contextual_table_toolbar(
                                        &ctx, 3, &palette, cx,
                                    ),
                                )
                            })
                            .child(
                                div().flex_1().min_h_0().w_full().child(
                                    Editor::new(editor)
                                        .bordered(false)
                                        .appearance(false)
                                        .h_full()
                                        .w_full()
                                        .context_menu(move |menu, _, cx| {
                                            build_editor_writing_context_menu(
                                                menu,
                                                editor_for_menu.read(cx),
                                                &writing_shared,
                                            )
                                        })
                                        .on_paste(move |clip, window, cx| {
                                            app_weak
                                                .update(cx, |this, cx| {
                                                    this.handle_editor_paste(clip, window, cx)
                                                })
                                                .unwrap_or(false)
                                        }),
                                ),
                            )
                            .into_any_element()
                    } else {
                        render_markdown_viewer_for_pane(
                            self,
                            sec_tab,
                            &self.secondary_scroll,
                            true,
                            &palette,
                            window,
                            cx,
                        )
                        .into_any_element()
                    };

                    let primary_pane = div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .bg(palette.editor_bg)
                        .child(
                            div()
                                .id("dual-pane-primary-header")
                                .h(px(28.))
                                .w_full()
                                .px(px(10.))
                                .bg(palette.sidebar_bg)
                                .border_t_2()
                                .border_b_1()
                                .border_color(if primary_focused {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.focus_pane(ActivePane::Primary, window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .min_w_0()
                                        .child(
                                            Icon::new(IconName::FileText)
                                                .size(px(12.))
                                                .text_color(if primary_focused {
                                                    palette.accent
                                                } else {
                                                    palette.fg_muted
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(if primary_focused {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if primary_focused {
                                                    palette.fg_heading
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .truncate()
                                                .child(primary_title),
                                        )
                                        .when(primary_dirty, |el| {
                                            el.child(
                                                div()
                                                    .size(px(6.))
                                                    .rounded_full()
                                                    .bg(palette.dirty_dot),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(if primary_focused {
                                            palette.accent
                                        } else {
                                            palette.fg_muted
                                        })
                                        .child("Primary"),
                                ),
                        )
                        .child(div().flex_1().min_h_0().w_full().child(primary_body));

                    let secondary_pane = div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .bg(palette.editor_bg)
                        .border_l_1()
                        .border_color(palette.border)
                        .child(
                            div()
                                .id("dual-pane-secondary-header")
                                .h(px(28.))
                                .w_full()
                                .px(px(8.))
                                .bg(palette.sidebar_bg)
                                .border_t_2()
                                .border_b_1()
                                .border_color(if sec_focused {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_active_pane(ActivePane::Secondary, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .min_w_0()
                                        .when(multi_tabs, |el| {
                                            el.child(
                                                div()
                                                    .id("sec-pane-prev-tab")
                                                    .size(px(20.))
                                                    .rounded(px(3.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Previous tab in side pane"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.fg)
                                                    })
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.cycle_secondary_tab(false, window, cx);
                                                    }))
                                                    .child(
                                                        Icon::new(IconName::ChevronLeft)
                                                            .size(px(12.)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("sec-pane-next-tab")
                                                    .size(px(20.))
                                                    .rounded(px(3.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Next tab in side pane"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.fg)
                                                    })
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.cycle_secondary_tab(true, window, cx);
                                                    }))
                                                    .child(
                                                        Icon::new(IconName::ChevronRight)
                                                            .size(px(12.)),
                                                    ),
                                            )
                                        })
                                        .child(
                                            Icon::new(IconName::FileText)
                                                .size(px(12.))
                                                .text_color(if sec_focused {
                                                    palette.accent
                                                } else {
                                                    palette.fg_muted
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(if sec_focused {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if sec_focused {
                                                    palette.fg_heading
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .truncate()
                                                .child(sec_title),
                                        )
                                        .when(sec_dirty, |el| {
                                            el.child(
                                                div()
                                                    .size(px(6.))
                                                    .rounded_full()
                                                    .bg(palette.dirty_dot),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .flex_shrink_0()
                                        // Independent View / Edit mode toggle
                                        .child(
                                            div()
                                                .id("sec-pane-mode-view")
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded(px(3.))
                                                .text_size(px(10.))
                                                .cursor_pointer()
                                                .bg(if sec_mode == ViewMode::View {
                                                    palette.accent
                                                } else {
                                                    transparent_black()
                                                })
                                                .text_color(if sec_mode == ViewMode::View {
                                                    rgb(0xffffff).into()
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .hover(|s| {
                                                    if sec_mode == ViewMode::View {
                                                        s
                                                    } else {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.fg)
                                                    }
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.set_secondary_mode(
                                                        ViewMode::View,
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child("View"),
                                        )
                                        .child(
                                            div()
                                                .id("sec-pane-mode-edit")
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded(px(3.))
                                                .text_size(px(10.))
                                                .cursor_pointer()
                                                .bg(if sec_mode != ViewMode::View {
                                                    palette.accent
                                                } else {
                                                    transparent_black()
                                                })
                                                .text_color(if sec_mode != ViewMode::View {
                                                    rgb(0xffffff).into()
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .tooltip(tip(if same_tab && primary_using_editor {
                                                    "Viewing same tab — edit in Primary pane"
                                                } else {
                                                    "Edit secondary document independently"
                                                }))
                                                .hover(|s| {
                                                    if sec_mode != ViewMode::View {
                                                        s
                                                    } else {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.fg)
                                                    }
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.set_secondary_mode(
                                                        ViewMode::Edit,
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child("Edit"),
                                        )
                                        // Synchronized comparison scroll toggle
                                        .child(
                                            div()
                                                .id("sec-pane-sync-scroll")
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded(px(3.))
                                                .text_size(px(10.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .cursor_pointer()
                                                .bg(if sync_on {
                                                    palette.accent_soft
                                                } else {
                                                    transparent_black()
                                                })
                                                .text_color(if sync_on {
                                                    palette.accent
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .tooltip(tip_action(
                                                    if sync_on {
                                                        "Synchronized dual-pane scrolling ON — click to unlock"
                                                    } else {
                                                        "Sync scroll between left and right documents"
                                                    },
                                                    ToggleDualSyncScrollAction,
                                                ))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg).text_color(palette.fg)
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.toggle_dual_sync_scroll(window, cx);
                                                }))
                                                .child(if sync_on { "Sync ●" } else { "Sync" }),
                                        )
                                        // Swap primary <-> secondary panes
                                        .child(
                                            div()
                                                .id("sec-pane-swap")
                                                .px(px(5.))
                                                .py(px(1.))
                                                .rounded(px(3.))
                                                .text_size(px(11.))
                                                .text_color(palette.fg_muted)
                                                .cursor_pointer()
                                                .tooltip(tip_action(
                                                    "Swap Primary and Secondary Panes",
                                                    SwapPanesAction,
                                                ))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg).text_color(palette.fg)
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.swap_panes(window, cx);
                                                }))
                                                .child("⇄"),
                                        )
                                        // Close secondary pane
                                        .child(
                                            div()
                                                .id("sec-pane-close")
                                                .p(px(2.))
                                                .rounded(px(3.))
                                                .text_color(palette.fg_muted)
                                                .cursor_pointer()
                                                .tooltip(tip_action(
                                                    "Close Side Pane",
                                                    CloseSidePaneAction,
                                                ))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg).text_color(palette.fg)
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.close_side_pane(window, cx);
                                                }))
                                                .child(Icon::new(IconName::Close).size(px(11.))),
                                        ),
                                ),
                        )
                        .child(div().flex_1().min_h_0().w_full().child(secondary_body));

                    h_resizable("vmd-dual-pane")
                        .child(
                            resizable_panel()
                                .size_range(px(280.)..px(2800.))
                                .child(primary_pane),
                        )
                        .child(
                            resizable_panel()
                                .size_range(px(280.)..px(2800.))
                                .child(secondary_pane),
                        )
                        .into_any_element()
                } else {
                    primary_body
                }
            }
        } else {
            render_welcome_surface(self, &palette, cx).into_any_element()
        };

        let right_workspace = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(palette.editor_bg)
            .when(!hide_chrome, |el| {
                el.child(render_tab_bar(self, &palette, cx))
            })
            .when(show_breadcrumbs, |el| {
                el.child(render_breadcrumb_bar(self, &palette, cx))
            })
            .when(show_conflict, |el| {
                el.child(render_conflict_banner(self, &palette, cx))
            })
            .when(show_create_note, |el| {
                el.child(render_create_note_banner(self, &palette, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(main_surface)
                    .when(show_find, |el| el.child(render_find_bar(self, &palette, cx))),
            );

        let body: AnyElement = if self.sidebar_open {
            let sidebar = render_sidebar(self, &palette, cx).into_any_element();
            h_resizable("vmd-workspace-layout")
                .child(
                    resizable_panel()
                        .size(px(268.))
                        .size_range(px(190.)..px(540.))
                        .child(sidebar),
                )
                .child(resizable_panel().child(right_workspace))
                .into_any_element()
        } else {
            right_workspace.into_any_element()
        };

        let command_center_label = match (self.active_tab(), self.explorer.root_name()) {
            (Some(tab), Some(folder)) => format!("{folder}  ›  {}", tab.title),
            (Some(tab), None) => tab.title.clone(),
            (None, Some(folder)) => folder,
            (None, None) => "Search files, @headings, or >commands…".to_string(),
        };

        let title_bar = TitleBar::new()
            .bg(palette.title_bar_bg)
            .border_b_1()
            .border_color(palette.border_subtle)
            .text_color(palette.fg)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pr(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Icon::new(IconName::BookOpen)
                                    .size(px(14.))
                                    .text_color(palette.accent),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.fg_heading)
                                    .child("VMD"),
                            ),
                    )
                    // VS Code-style clickable Command Center pill
                    // Wrapper stops MouseDown propagation so Windows HTCAPTION drag does not swallow clicks.
                    .child(
                        div()
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            })
                            .child(
                                div()
                                    .id("titlebar-command-center")
                                    .h(px(22.))
                                    .w(px(340.))
                                    .px(px(10.))
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(palette.border)
                                    .bg(palette.code_bg)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .tooltip(tip_action(
                                        "Quick Open files, @headings, or >Command Palette",
                                        OpenQuickOpen,
                                    ))
                                    .hover(|s| s.border_color(palette.accent))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_palette(PaletteMode::QuickOpen, "", window, cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .min_w_0()
                                            .child(
                                                Icon::new(IconName::Search)
                                                    .size(px(12.))
                                                    .text_color(palette.fg_muted),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(palette.fg_muted)
                                                    .truncate()
                                                    .child(command_center_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(palette.fg_muted)
                                            .flex_shrink_0()
                                            .child("Ctrl+P"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            })
                            // Follow Agent toggle pill
                            .child(
                                div()
                                    .id("titlebar-follow-agent")
                                    .h(px(22.))
                                    .px(px(7.))
                                    .rounded(px(4.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(11.))
                                    .cursor_pointer()
                                    .bg(if self.follow_agent {
                                        palette.accent_soft
                                    } else {
                                        transparent_black()
                                    })
                                    .text_color(if self.follow_agent {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                    .tooltip(tip_action(
                                        if self.follow_agent {
                                            "Follow Agent is ON (auto-scrolls to live external edits) — click to disable"
                                        } else {
                                            "Follow Agent: auto-scroll viewer as AI agents edit Markdown on disk"
                                        },
                                        ToggleFollowAgent,
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_follow_agent(window, cx);
                                    }))
                                    .child(
                                        div()
                                            .size(px(6.))
                                            .rounded_full()
                                            .bg(if self.follow_agent {
                                                palette.success
                                            } else {
                                                palette.fg_muted
                                            }),
                                    )
                                    .child("Follow"),
                            )
                            // Pin Always-on-Top toggle
                            .child(
                                div()
                                    .id("titlebar-pin-top")
                                    .h(px(22.))
                                    .px(px(6.))
                                    .rounded(px(4.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(11.))
                                    .cursor_pointer()
                                    .bg(if self.always_on_top {
                                        palette.accent_soft
                                    } else {
                                        transparent_black()
                                    })
                                    .text_color(if self.always_on_top {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                    .tooltip(tip_action(
                                        if self.always_on_top {
                                            "Window pinned Always-on-Top — click to unpin"
                                        } else {
                                            "Pin VMD window Always-on-Top as floating sidecar"
                                        },
                                        ToggleAlwaysOnTop,
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_always_on_top(window, cx);
                                    }))
                                    .child(Icon::new(IconName::ExternalLink).size(px(12.)))
                                    .when(self.always_on_top, |el| el.child("Pinned")),
                            )
                            .child(
                                div()
                                    .id("titlebar-toggle-sidebar")
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .text_color(if self.sidebar_open {
                                        palette.fg
                                    } else {
                                        palette.fg_muted
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .tooltip(tip_action(
                                        if self.sidebar_open {
                                            "Hide Primary Sidebar"
                                        } else {
                                            "Show Primary Sidebar"
                                        },
                                        ToggleSidebar,
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let tab = this.sidebar_tab;
                                        this.toggle_sidebar_tab(tab, window, cx);
                                    }))
                                    .child(
                                        Icon::new(if self.sidebar_open {
                                            IconName::PanelLeftOpen
                                        } else {
                                            IconName::PanelLeft
                                        })
                                        .size(px(14.)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("titlebar-toggle-slides")
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip_action(
                                        "Present as Slide Deck (Shift+F5)",
                                        ToggleSlideModeAction,
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_slide_mode(window, cx);
                                    }))
                                    .child(Icon::new(IconName::LayoutDashboard).size(px(13.))),
                            )
                            .child(
                                div()
                                    .id("titlebar-toggle-zen")
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip_action(
                                        "Distraction-Free Full Screen (View & Edit)",
                                        ToggleZenModeAction,
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_zen_mode(window, cx);
                                    }))
                                    .child(Icon::new(IconName::Maximize).size(px(13.))),
                            )
                            .child(
                                div()
                                    .id("titlebar-minimize-tray")
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip_action("Minimize to System Tray", MinimizeToTray))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.minimize_to_tray(window, cx);
                                    }))
                                    .child(Icon::new(IconName::PanelBottom).size(px(14.))),
                            ),
                    ),
            );

        let show_palette = self.palette_mode.is_some();
        let show_lightbox = self.lightbox.is_some();
        let show_tab_menu = self.tab_context_menu.is_some();
        let show_explorer_menu = self.explorer_context_menu.is_some();

        div()
            .id("vmd-root")
            .relative()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_external_paths_drop(paths.paths(), window, cx);
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(palette.accent)
            })
            .key_context(if self.slide_mode {
                "VmdSlideDeck"
            } else {
                "VmdWorkspace"
            })
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_toggle_edit))
            .on_action(cx.listener(Self::on_toggle_split))
            .on_action(cx.listener(Self::on_mode_view))
            .on_action(cx.listener(Self::on_mode_split))
            .on_action(cx.listener(Self::on_mode_edit))
            .on_action(cx.listener(Self::on_toggle_zen_mode))
            .on_action(cx.listener(Self::on_toggle_slide_mode))
            .on_action(cx.listener(Self::on_slide_next))
            .on_action(cx.listener(Self::on_slide_prev))
            .on_action(cx.listener(Self::on_slide_first))
            .on_action(cx.listener(Self::on_slide_last))
            .on_action(cx.listener(Self::on_slide_jumper_toggle))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_open_file))
            .on_action(cx.listener(Self::on_open_folder))
            .on_action(cx.listener(Self::on_save_file))
            .on_action(cx.listener(Self::on_new_file))
            .on_action(cx.listener(Self::on_new_vault_note))
            .on_action(cx.listener(Self::on_rename_active_note))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_next_tab))
            .on_action(cx.listener(Self::on_prev_tab))
            .on_action(cx.listener(Self::on_nav_back))
            .on_action(cx.listener(Self::on_nav_forward))
            .on_action(cx.listener(Self::on_nav_back_view))
            .on_action(cx.listener(Self::on_nav_forward_view))
            .on_action(cx.listener(Self::on_scroll_view_up))
            .on_action(cx.listener(Self::on_scroll_view_down))
            .on_action(cx.listener(Self::on_scroll_view_page_up))
            .on_action(cx.listener(Self::on_scroll_view_page_down))
            .on_action(cx.listener(Self::on_scroll_view_top))
            .on_action(cx.listener(Self::on_scroll_view_bottom))
            .on_action(cx.listener(Self::on_toggle_bookmark))
            .on_action(cx.listener(Self::on_toggle_properties))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_zoom_reset))
            .on_action(cx.listener(Self::on_format_bold))
            .on_action(cx.listener(Self::on_format_italic))
            .on_action(cx.listener(Self::on_format_link))
            .on_action(cx.listener(Self::on_format_code))
            .on_action(cx.listener(Self::on_toggle_task_line))
            .on_action(cx.listener(Self::on_paste_image))
            .on_action(cx.listener(Self::on_open_daily_note))
            .on_action(cx.listener(Self::on_insert_template))
            .on_action(cx.listener(Self::on_open_graph_view))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_open_theme_picker))
            .on_action(cx.listener(Self::on_toggle_writing_squigglies))
            .on_action(cx.listener(Self::on_toggle_writing_popover))
            .on_action(cx.listener(Self::on_toggle_floating_toc))
            .on_action(cx.listener(Self::on_toggle_sync_split_scroll))
            .on_action(cx.listener(Self::on_export_html))
            .on_action(cx.listener(Self::on_export_pdf))
            .on_action(cx.listener(Self::on_copy_rich_html))
            .on_action(cx.listener(Self::on_toggle_diff_view))
            .on_action(cx.listener(Self::on_open_to_side))
            .on_action(cx.listener(Self::on_close_side_pane))
            .on_action(cx.listener(Self::on_swap_panes))
            .on_action(cx.listener(Self::on_focus_primary_pane))
            .on_action(cx.listener(Self::on_focus_secondary_pane))
            .on_action(cx.listener(Self::on_toggle_dual_sync_scroll))
            .on_action(cx.listener(Self::on_format_table))
            .on_action(cx.listener(Self::on_insert_table))
            .on_action(cx.listener(Self::on_open_table_picker))
            .on_action(cx.listener(Self::on_toggle_health_dashboard))
            .on_action(cx.listener(Self::on_open_workspace_replace))
            .on_action(cx.listener(Self::on_smart_paste_html))
            .on_action(cx.listener(Self::on_apply_writing_fix))
            .on_action(cx.listener(Self::on_learn_writing_word))
            .on_action(cx.listener(Self::on_ignore_writing_word))
            .on_action(cx.listener(Self::on_toggle_shortcuts_help))
            .on_action(cx.listener(Self::on_toggle_shortcuts_help_view))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_open_command_palette))
            .on_action(cx.listener(Self::on_open_quick_open))
            .on_action(cx.listener(Self::on_goto_heading))
            .on_action(cx.listener(Self::on_open_find))
            .on_action(cx.listener(Self::on_find_next))
            .on_action(cx.listener(Self::on_find_prev))
            .on_action(cx.listener(Self::on_open_workspace_search))
            .on_action(cx.listener(Self::on_open_tasks_and_review))
            .on_action(cx.listener(Self::on_toggle_follow_agent))
            .on_action(cx.listener(Self::on_toggle_always_on_top))
            .on_action(cx.listener(Self::on_next_change))
            .on_action(cx.listener(Self::on_prev_change))
            .on_action(cx.listener(Self::on_copy_agent_context))
            .on_action(cx.listener(Self::on_copy_review_prompt))
            .on_action(cx.listener(Self::on_palette_up))
            .on_action(cx.listener(Self::on_palette_down))
            .on_action(cx.listener(Self::on_minimize_to_tray))
            .on_action(cx.listener(Self::on_input_escape))
            .on_action(cx.listener(Self::on_quit))
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.editor_bg)
            .text_color(palette.fg)
            .when(!hide_chrome, |el| el.child(title_bar))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .when(!hide_chrome, |el| {
                        el.child(render_activity_bar(self, &palette, cx))
                    })
                    .child(div().flex_1().h_full().overflow_hidden().child(body)),
            )
            .children(
                (!hide_chrome && self.settings.show_status_bar)
                    .then(|| render_status_bar(self, &palette, cx)),
            )
            .when(self.zen_mode && !self.slide_mode, |el| {
                el.child(render_zen_hud(self, &palette, cx))
            })
            .when(self.theme_picker_open, |el| {
                el.child(render_theme_picker_popover(self, &palette, cx))
            })
            .when(self.writing_popover_open, |el| {
                el.child(render_writing_popover(self, &palette, cx))
            })
            .when(self.shortcuts_help_open, |el| {
                el.child(render_shortcuts_help_modal(self, &palette, cx))
            })
            .when(self.table_picker_open, |el| {
                el.child(crate::ui::table_editor::render_table_grid_picker_modal(
                    self, &palette, cx,
                ))
            })
            .when(show_palette, |el| {
                el.child(render_palette_modal(self, &palette, cx))
            })
            .when(show_lightbox, |el| {
                el.child(render_lightbox_modal(self, &palette, cx))
            })
            .when(show_tab_menu, |el| {
                el.child(render_tab_context_menu(self, &palette, viewport, cx))
            })
            .when(show_explorer_menu, |el| {
                el.child(render_explorer_context_menu(self, &palette, viewport, cx))
            })
    }
}

pub fn bind_app_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-e", ToggleEditMode, None),
        KeyBinding::new("cmd-e", ToggleEditMode, None),
        KeyBinding::new("ctrl-\\", ToggleSplitMode, None),
        KeyBinding::new("cmd-\\", ToggleSplitMode, None),
        KeyBinding::new("ctrl-1", ModeView, None),
        KeyBinding::new("ctrl-2", ModeSplit, None),
        KeyBinding::new("ctrl-3", ModeEdit, None),
        KeyBinding::new("f11", ToggleZenModeAction, None),
        KeyBinding::new("ctrl-alt-z", ToggleZenModeAction, None),
        KeyBinding::new("cmd-alt-z", ToggleZenModeAction, None),
        KeyBinding::new("shift-f5", ToggleSlideModeAction, None),
        KeyBinding::new("ctrl-alt-f5", ToggleSlideModeAction, None),
        KeyBinding::new("right", SlideNextAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("down", SlideNextAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("pagedown", SlideNextAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("space", SlideNextAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("enter", SlideNextAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("left", SlidePrevAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("up", SlidePrevAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("pageup", SlidePrevAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("shift-space", SlidePrevAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("backspace", SlidePrevAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("home", SlideFirstAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("end", SlideLastAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("g", SlideJumperToggleAction, Some("VmdSlideDeck && !Input")),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-o", OpenFileAction, None),
        KeyBinding::new("cmd-o", OpenFileAction, None),
        KeyBinding::new("ctrl-shift-o", OpenFolderAction, None),
        KeyBinding::new("cmd-shift-o", OpenFolderAction, None),
        KeyBinding::new("ctrl-s", SaveFileAction, None),
        KeyBinding::new("cmd-s", SaveFileAction, None),
        KeyBinding::new("ctrl-n", NewFileAction, None),
        KeyBinding::new("cmd-n", NewFileAction, None),
        KeyBinding::new("ctrl-shift-n", NewVaultNoteAction, None),
        KeyBinding::new("cmd-shift-n", NewVaultNoteAction, None),
        KeyBinding::new("f2", RenameActiveNoteAction, None),
        KeyBinding::new("ctrl-w", CloseTabAction, None),
        KeyBinding::new("cmd-w", CloseTabAction, None),
        KeyBinding::new("ctrl-tab", NextTabAction, None),
        KeyBinding::new("ctrl-pagedown", NextTabAction, None),
        KeyBinding::new("ctrl-shift-tab", PrevTabAction, None),
        KeyBinding::new("ctrl-pageup", PrevTabAction, None),
        KeyBinding::new("alt-left", NavBackAction, None),
        KeyBinding::new("alt-right", NavForwardAction, None),
        KeyBinding::new("alt-[", NavBackAction, None),
        KeyBinding::new("alt-]", NavForwardAction, None),
        KeyBinding::new("left", NavBackViewAction, Some("VmdWorkspace")),
        KeyBinding::new("right", NavForwardViewAction, Some("VmdWorkspace")),
        KeyBinding::new("up", ScrollViewUpAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("down", ScrollViewDownAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("pageup", ScrollViewPageUpAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("pagedown", ScrollViewPageDownAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("shift-space", ScrollViewPageUpAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("space", ScrollViewPageDownAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("home", ScrollViewTopAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("end", ScrollViewBottomAction, Some("VmdWorkspace && !Input")),
        KeyBinding::new("alt-p", TogglePropertiesAction, None),
        KeyBinding::new("ctrl-=", ZoomInAction, None),
        KeyBinding::new("ctrl-+", ZoomInAction, None),
        KeyBinding::new("ctrl--", ZoomOutAction, None),
        KeyBinding::new("ctrl-0", ZoomResetAction, None),
        KeyBinding::new("ctrl-d", ToggleBookmarkAction, None),
        KeyBinding::new("cmd-d", ToggleBookmarkAction, None),
        // Markdown formatting hotkeys (active when Markdown editor has focus)
        KeyBinding::new("ctrl-b", FormatBoldAction, Some("VmdEditor")),
        KeyBinding::new("cmd-b", FormatBoldAction, Some("VmdEditor")),
        KeyBinding::new("ctrl-i", FormatItalicAction, Some("VmdEditor")),
        KeyBinding::new("cmd-i", FormatItalicAction, Some("VmdEditor")),
        KeyBinding::new("ctrl-k", FormatLinkAction, Some("VmdEditor")),
        KeyBinding::new("cmd-k", FormatLinkAction, Some("VmdEditor")),
        KeyBinding::new("ctrl-shift-k", FormatCodeAction, Some("VmdEditor")),
        KeyBinding::new("cmd-shift-k", FormatCodeAction, Some("VmdEditor")),
        KeyBinding::new("ctrl-shift-x", ToggleTaskLineAction, Some("VmdEditor")),
        KeyBinding::new("cmd-shift-x", ToggleTaskLineAction, Some("VmdEditor")),
        KeyBinding::new("ctrl-shift-v", PasteImageAction, None),
        KeyBinding::new("cmd-shift-v", PasteImageAction, None),
        KeyBinding::new("ctrl-shift-d", OpenDailyNoteAction, None),
        KeyBinding::new("cmd-shift-d", OpenDailyNoteAction, None),
        KeyBinding::new("ctrl-shift-i", InsertTemplateAction, None),
        KeyBinding::new("cmd-shift-i", InsertTemplateAction, None),
        KeyBinding::new("ctrl-shift-g", OpenGraphViewAction, None),
        KeyBinding::new("cmd-shift-g", OpenGraphViewAction, None),
        KeyBinding::new("ctrl-shift-t", ToggleThemeAction, None),
        KeyBinding::new("ctrl-alt-t", OpenThemePickerAction, None),
        KeyBinding::new("cmd-alt-t", OpenThemePickerAction, None),
        KeyBinding::new("ctrl-alt-s", ToggleWritingSquiggliesAction, None),
        KeyBinding::new("cmd-alt-s", ToggleWritingSquiggliesAction, None),
        KeyBinding::new("ctrl-alt-g", ToggleWritingPopoverAction, None),
        KeyBinding::new("cmd-alt-g", ToggleWritingPopoverAction, None),
        KeyBinding::new("ctrl-alt-o", ToggleFloatingTocAction, None),
        KeyBinding::new("cmd-alt-o", ToggleFloatingTocAction, None),
        KeyBinding::new("ctrl-shift-e", ExportHtmlAction, None),
        KeyBinding::new("cmd-shift-e", ExportHtmlAction, None),
        KeyBinding::new("ctrl-alt-p", ExportPdfAction, None),
        KeyBinding::new("cmd-alt-p", ExportPdfAction, None),
        KeyBinding::new("ctrl-alt-c", CopyRichHtmlAction, None),
        KeyBinding::new("cmd-alt-c", CopyRichHtmlAction, None),
        KeyBinding::new("ctrl-alt-d", ToggleDiffViewAction, None),
        KeyBinding::new("cmd-alt-d", ToggleDiffViewAction, None),
        KeyBinding::new("ctrl-\\", OpenToSideAction, None),
        KeyBinding::new("cmd-\\", OpenToSideAction, None),
        KeyBinding::new("ctrl-alt-\\", CloseSidePaneAction, None),
        KeyBinding::new("cmd-alt-\\", CloseSidePaneAction, None),
        KeyBinding::new("ctrl-k left", FocusPrimaryPaneAction, None),
        KeyBinding::new("cmd-k left", FocusPrimaryPaneAction, None),
        KeyBinding::new("ctrl-k right", FocusSecondaryPaneAction, None),
        KeyBinding::new("cmd-k right", FocusSecondaryPaneAction, None),
        KeyBinding::new("ctrl-alt-left", FocusPrimaryPaneAction, None),
        KeyBinding::new("ctrl-alt-right", FocusSecondaryPaneAction, None),
        KeyBinding::new("ctrl-alt-y", ToggleDualSyncScrollAction, None),
        KeyBinding::new("cmd-alt-y", ToggleDualSyncScrollAction, None),
        KeyBinding::new("alt-shift-f", FormatTableAction, None),
        KeyBinding::new("alt-shift-t", OpenTablePickerAction, None),
        KeyBinding::new("ctrl-alt-h", ToggleHealthDashboardAction, None),
        KeyBinding::new("cmd-alt-h", ToggleHealthDashboardAction, None),
        KeyBinding::new("ctrl-shift-h", OpenWorkspaceReplace, None),
        KeyBinding::new("cmd-shift-h", OpenWorkspaceReplace, None),
        KeyBinding::new("ctrl-shift-alt-v", SmartPasteHtmlAction, None),
        KeyBinding::new("cmd-shift-alt-v", SmartPasteHtmlAction, None),
        KeyBinding::new("ctrl-/", ToggleShortcutsHelpAction, None),
        KeyBinding::new("cmd-/", ToggleShortcutsHelpAction, None),
        KeyBinding::new("shift-f1", ToggleShortcutsHelpAction, None),
        KeyBinding::new("?", ToggleShortcutsHelpViewAction, Some("VmdWorkspace")),
        KeyBinding::new("shift-/", ToggleShortcutsHelpViewAction, Some("VmdWorkspace")),
        KeyBinding::new("ctrl-,", OpenSettingsAction, None),
        KeyBinding::new("cmd-,", OpenSettingsAction, None),
        KeyBinding::new("ctrl-shift-p", OpenCommandPalette, None),
        KeyBinding::new("cmd-shift-p", OpenCommandPalette, None),
        KeyBinding::new("f1", OpenCommandPalette, None),
        KeyBinding::new("ctrl-p", OpenQuickOpen, None),
        KeyBinding::new("cmd-p", OpenQuickOpen, None),
        KeyBinding::new("ctrl-g", GoToHeadingAction, None),
        KeyBinding::new("ctrl-f", OpenFindInView, Some("VmdWorkspace")),
        KeyBinding::new("cmd-f", OpenFindInView, Some("VmdWorkspace")),
        KeyBinding::new("f3", FindNextAction, None),
        KeyBinding::new("shift-f3", FindPrevAction, None),
        KeyBinding::new("ctrl-shift-f", OpenWorkspaceSearch, None),
        KeyBinding::new("cmd-shift-f", OpenWorkspaceSearch, None),
        KeyBinding::new("ctrl-shift-l", ToggleFollowAgent, None),
        KeyBinding::new("cmd-shift-l", ToggleFollowAgent, None),
        KeyBinding::new("ctrl-shift-a", ToggleAlwaysOnTop, None),
        KeyBinding::new("cmd-shift-a", ToggleAlwaysOnTop, None),
        KeyBinding::new("alt-down", NextExternalChange, None),
        KeyBinding::new("alt-up", PrevExternalChange, None),
        KeyBinding::new("ctrl-shift-c", CopyAgentContext, None),
        KeyBinding::new("ctrl-shift-r", CopyReviewPrompt, None),
        KeyBinding::new("up", PaletteUp, Some("VmdPalette > Input")),
        KeyBinding::new("down", PaletteDown, Some("VmdPalette > Input")),
        KeyBinding::new("up", PaletteUp, Some("VmdPalette")),
        KeyBinding::new("down", PaletteDown, Some("VmdPalette")),
        KeyBinding::new("escape", MinimizeToTray, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
        KeyBinding::new("cmd-q", QuitApp, None),
    ]);
}

const ARROW_SCROLL_STEP_PX: f32 = 96.0;
const PAGE_SCROLL_VIEWPORT_FRACTION: f32 = 0.85;
const SMOOTH_SCROLL_EASE_FACTOR: f32 = 0.24;
const SMOOTH_SCROLL_SNAP_EPSILON: f32 = 0.75;

fn compute_page_scroll_delta(viewport_height: f32) -> f32 {
    (viewport_height * PAGE_SCROLL_VIEWPORT_FRACTION).max(180.0)
}

fn remap_secondary_index_after_close(
    secondary: Option<usize>,
    closed_idx: usize,
) -> Option<usize> {
    let sec = secondary?;
    if sec == closed_idx {
        None
    } else if closed_idx < sec {
        Some(sec - 1)
    } else {
        Some(sec)
    }
}

fn remap_secondary_index_after_filter(
    keep_flags: &[bool],
    secondary: Option<usize>,
) -> Option<usize> {
    let sec = secondary?;
    if !*keep_flags.get(sec)? {
        return None;
    }
    let new_idx = keep_flags[..sec].iter().filter(|&&k| k).count();
    Some(new_idx)
}

fn compute_dual_sync_target_y(source_y: f32, source_max: f32, target_max: f32) -> Option<f32> {
    if source_max <= 1.0 || target_max <= 1.0 {
        return None;
    }
    let ratio = (source_y.abs() / source_max).clamp(0.0, 1.0);
    Some(-(target_max * ratio))
}

fn compute_smooth_scroll_step(current_y: f32, target_y: f32) -> (f32, bool) {
    let diff = target_y - current_y;
    if diff.abs() <= SMOOTH_SCROLL_SNAP_EPSILON {
        return (target_y, true);
    }
    let raw_step = diff * SMOOTH_SCROLL_EASE_FACTOR;
    let step = if raw_step.abs() < 1.0 {
        diff.signum() * diff.abs().min(1.0)
    } else {
        raw_step
    };
    let next = current_y + step;
    if (target_y - next).abs() <= SMOOTH_SCROLL_SNAP_EPSILON
        || (diff > 0.0 && next >= target_y)
        || (diff < 0.0 && next <= target_y)
    {
        (target_y, true)
    } else {
        (next, false)
    }
}

fn recompute_active_index_after_truncate(active: Option<usize>, new_len: usize) -> Option<usize> {
    if new_len == 0 {
        None
    } else {
        active.map(|a| a.min(new_len - 1)).or(Some(new_len - 1))
    }
}

fn recompute_active_index_after_filter(keep_mask: &[bool], active: Option<usize>) -> Option<usize> {
    let remaining = keep_mask.iter().filter(|&&k| k).count();
    if remaining == 0 {
        return None;
    }
    if let Some(a) = active
        && a < keep_mask.len()
    {
        if keep_mask[a] {
            let new_idx = keep_mask[..a].iter().filter(|&&k| k).count();
            return Some(new_idx);
        }
        // If the active tab itself was closed, keep the nearest surviving tab to its left/right
        let left_kept = keep_mask[..a].iter().filter(|&&k| k).count();
        return Some(left_kept.min(remaining - 1));
    }
    Some(0)
}

/// Maps a 1-based (possibly fractional) source line in the editor to a `[0.0, 1.0]`
/// scroll fraction in the rendered Markdown viewer using parsed block `source_range` anchors.
pub(crate) fn line_to_viewer_ratio(
    target_line: f32,
    content: &str,
    blocks: &[crate::markdown::Block],
) -> f32 {
    if blocks.len() <= 1 {
        return 0.0;
    }
    let starts: Vec<f32> = blocks
        .iter()
        .map(|b| byte_offset_to_line(content, b.source_range.start) as f32)
        .collect();
    if target_line <= starts[0] {
        return 0.0;
    }
    let last_idx = starts.len() - 1;
    if target_line >= starts[last_idx] {
        return 1.0;
    }
    let mut idx = 0usize;
    for (i, &line) in starts.iter().enumerate() {
        if line <= target_line {
            idx = i;
        } else {
            break;
        }
    }
    let idx = idx.min(last_idx - 1);
    let denom = (starts[idx + 1] - starts[idx]).max(1.0);
    let frac = ((target_line - starts[idx]) / denom).clamp(0.0, 1.0);
    ((idx as f32 + frac) / last_idx as f32).clamp(0.0, 1.0)
}

/// Inverse of [`line_to_viewer_ratio`]: maps a `[0.0, 1.0]` viewer scroll fraction back
/// to a fractional 1-based editor source line.
pub(crate) fn viewer_ratio_to_source_line(
    ratio: f32,
    content: &str,
    blocks: &[crate::markdown::Block],
    total_lines: usize,
) -> f32 {
    let r = ratio.clamp(0.0, 1.0);
    if blocks.is_empty() {
        return 1.0 + r * total_lines.saturating_sub(1) as f32;
    }
    if blocks.len() == 1 {
        return byte_offset_to_line(content, blocks[0].source_range.start) as f32;
    }
    let last_idx = blocks.len() - 1;
    let pos = r * last_idx as f32;
    let idx = (pos.floor() as usize).min(last_idx - 1);
    let frac = (pos - idx as f32).clamp(0.0, 1.0);
    let l0 = byte_offset_to_line(content, blocks[idx].source_range.start) as f32;
    let l1 = byte_offset_to_line(content, blocks[idx + 1].source_range.start) as f32;
    l0 + (l1 - l0) * frac
}

/// Computes which heading in `headings` is currently active for a viewer `scroll_ratio` (`0..=1`).
pub(crate) fn compute_active_heading_index(
    headings: &[crate::markdown::HeadingOutline],
    block_count: usize,
    scroll_ratio: f32,
) -> Option<usize> {
    if headings.is_empty() {
        return None;
    }
    if block_count <= 1 {
        return Some(0);
    }
    let approx_block =
        scroll_ratio.clamp(0.0, 1.0) * (block_count.saturating_sub(1) as f32) + 0.35;
    let mut active = 0usize;
    for (idx, h) in headings.iter().enumerate() {
        if (h.block_index as f32) <= approx_block {
            active = idx;
        } else {
            break;
        }
    }
    Some(active)
}

#[cfg(test)]
mod tab_bulk_close_tests {
    use super::{
        compute_active_heading_index, compute_dual_sync_target_y, compute_page_scroll_delta,
        compute_smooth_scroll_step, line_to_viewer_ratio, recompute_active_index_after_filter,
        recompute_active_index_after_truncate, remap_secondary_index_after_close,
        remap_secondary_index_after_filter, viewer_ratio_to_source_line,
    };
    use crate::markdown::parse_markdown;

    #[test]
    fn split_sync_line_and_viewer_ratio_roundtrip_with_frontmatter_and_code() {
        let md = "\
---
title: Sync Test
tags:
  - alpha
  - beta
---

# Intro

First paragraph line.

## Architecture

```rust
fn main() {
    println!(\"hello\");
    println!(\"world\");
}
```

## Summary

Closing paragraph.
";
        let doc = parse_markdown(md);
        assert!(doc.blocks.len() >= 5);
        assert_eq!(doc.headings.len(), 3);

        // Lines inside frontmatter clamp to 0.0
        assert_eq!(line_to_viewer_ratio(1.0, md, &doc.blocks), 0.0);
        assert_eq!(line_to_viewer_ratio(5.0, md, &doc.blocks), 0.0);

        // Monotonically increasing across headings and round-tripping cleanly
        let intro_r = line_to_viewer_ratio(8.0, md, &doc.blocks);
        let arch_r = line_to_viewer_ratio(12.0, md, &doc.blocks);
        let summary_r = line_to_viewer_ratio(21.0, md, &doc.blocks);
        assert!(intro_r < arch_r && arch_r < summary_r);
        assert!((line_to_viewer_ratio(23.0, md, &doc.blocks) - 1.0).abs() < 0.01);

        let arch_line = viewer_ratio_to_source_line(arch_r, md, &doc.blocks, doc.stats.lines);
        assert!(
            (arch_line - 12.0).abs() < 0.1,
            "expected ~12.0, got {arch_line}"
        );

        // Active heading advances cleanly as scroll ratio progresses
        assert_eq!(
            compute_active_heading_index(&doc.headings, doc.blocks.len(), 0.0),
            Some(0)
        );
        assert_eq!(
            compute_active_heading_index(&doc.headings, doc.blocks.len(), arch_r),
            Some(1)
        );
        assert_eq!(
            compute_active_heading_index(&doc.headings, doc.blocks.len(), 1.0),
            Some(2)
        );
    }

    #[test]
    fn smooth_scroll_math_converges_cleanly_in_both_directions() {
        assert!((compute_page_scroll_delta(1000.0) - 850.0).abs() < 0.01);
        assert!((compute_page_scroll_delta(100.0) - 180.0).abs() < 0.01);

        // Scroll down smoothly to 850 px without overshooting
        let mut y = 0.0f32;
        let mut steps = 0usize;
        loop {
            let (next, done) = compute_smooth_scroll_step(y, 850.0);
            assert!(next > y && next <= 850.0, "step {steps}: y={y} -> next={next}");
            y = next;
            steps += 1;
            if done {
                break;
            }
            assert!(steps < 120, "smooth scroll took too many frames");
        }
        assert_eq!(y, 850.0);

        // Scroll back up smoothly to 0 px without undershooting
        let mut up_steps = 0usize;
        loop {
            let (next, done) = compute_smooth_scroll_step(y, 0.0);
            assert!(next < y && next >= 0.0, "step {up_steps}: y={y} -> next={next}");
            y = next;
            up_steps += 1;
            if done {
                break;
            }
            assert!(up_steps < 120, "smooth scroll up took too many frames");
        }
        assert_eq!(y, 0.0);
    }

    #[test]
    fn truncate_clamps_active_index() {
        assert_eq!(recompute_active_index_after_truncate(Some(4), 2), Some(1));
        assert_eq!(recompute_active_index_after_truncate(Some(1), 3), Some(1));
        assert_eq!(recompute_active_index_after_truncate(Some(0), 0), None);
    }

    #[test]
    fn filter_keeps_active_tab_or_falls_back_cleanly() {
        // Tabs [clean, dirty, clean, dirty], active=3 -> kept [dirty, dirty], new active=1
        assert_eq!(
            recompute_active_index_after_filter(&[false, true, false, true], Some(3)),
            Some(1)
        );
        // Tabs [clean, dirty, clean], active=0 (closed) -> kept [dirty], new active=0
        assert_eq!(
            recompute_active_index_after_filter(&[false, true, false], Some(0)),
            Some(0)
        );
        // All closed -> None
        assert_eq!(
            recompute_active_index_after_filter(&[false, false], Some(1)),
            None
        );
    }

    #[test]
    fn dual_pane_secondary_index_remaps_and_sync_scroll_scales_proportionally() {
        // Closing a tab before secondary decrements it; closing secondary clears it
        assert_eq!(remap_secondary_index_after_close(Some(2), 0), Some(1));
        assert_eq!(remap_secondary_index_after_close(Some(2), 2), None);
        assert_eq!(remap_secondary_index_after_close(Some(1), 3), Some(1));
        assert_eq!(remap_secondary_index_after_close(None, 0), None);

        // Filtering saved tabs keeps secondary if dirty, drops if closed
        assert_eq!(
            remap_secondary_index_after_filter(&[false, true, false, true], Some(3)),
            Some(1)
        );
        assert_eq!(
            remap_secondary_index_after_filter(&[false, true, false, true], Some(2)),
            None
        );

        // Dual-pane scroll ratio maps proportionally across different document lengths
        assert_eq!(compute_dual_sync_target_y(-500.0, 1000.0, 2000.0), Some(-1000.0));
        assert_eq!(compute_dual_sync_target_y(-1200.0, 1000.0, 400.0), Some(-400.0));
        assert_eq!(compute_dual_sync_target_y(0.0, 0.0, 400.0), None);
    }
}
