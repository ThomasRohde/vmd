use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::component::input::{Editor, Escape as InputEscape, InputEvent, InputState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{Icon, IconName, Theme, ThemeMode, TitleBar};
use gpui_kit::*;

use crate::diagrams::{DiagramCache, DiagramCacheKey, render_diagram_blocking};
use crate::markdown::{Block, BlockKind, DiagramDialect, toggle_task_checkbox};
use crate::state::{
    DocumentTab, ExplorerTree, HistoryCache, SavedSidebarTab, SavedWindowBounds, SessionState,
    SessionTab, ViewMode, VmdSettings, normalize_path, paths_equal,
};
use crate::ui::settings::render_settings_surface;
use crate::ui::sidebar::{render_activity_bar, render_sidebar};
use crate::ui::status_bar::render_status_bar;
use crate::ui::tabs::render_tab_bar;
use crate::ui::viewer::{render_markdown_viewer, render_welcome_surface};
use crate::ui::{SettingsCategory, VmdPalette, tip_action};

actions!(
    vmd,
    [
        ToggleEditMode,
        ToggleSplitMode,
        ModeView,
        ModeSplit,
        ModeEdit,
        ToggleSidebar,
        OpenFileAction,
        OpenFolderAction,
        SaveFileAction,
        NewFileAction,
        CloseTabAction,
        NextTabAction,
        ToggleThemeAction,
        OpenSettingsAction,
        MinimizeToTray,
        QuitApp,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Explorer,
    Outline,
}

#[derive(Debug, Clone, Default)]
pub enum LaunchTarget {
    #[default]
    Empty,
    Files(Vec<PathBuf>),
    Folder(PathBuf),
}

pub struct VmdApp {
    pub focus_handle: FocusHandle,
    pub tabs: Vec<DocumentTab>,
    pub active_tab_index: Option<usize>,
    next_tab_id: u64,

    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub sidebar_scroll: ScrollHandle,
    pub section_workspace_open: bool,
    pub section_recent_folders_open: bool,
    pub section_recent_files_open: bool,

    pub explorer: ExplorerTree,
    pub history: HistoryCache,
    pub diagram_cache: DiagramCache,

    pub settings: VmdSettings,
    pub settings_open: bool,
    pub settings_category: SettingsCategory,
    pub settings_scroll: ScrollHandle,
    pub settings_search: Option<Entity<InputState>>,
    settings_search_sub: Option<Subscription>,

    pub dark_mode: bool,
    pub auto_save: bool,
    autosave_generation: u64,
    autosave_task: Option<Task<()>>,
    pub cold_open_ms: Option<f64>,
    pub status_message: Option<String>,
    last_synced_editor_scroll_y: Option<f32>,
}

const BUILTIN_SHOWCASE: &str = include_str!("../examples/showcase.md");

impl VmdApp {
    pub fn new(
        gui_opts: crate::cli::GuiLaunchOptions,
        settings: VmdSettings,
        session: SessionState,
        startup_instant: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let history = HistoryCache::load();
        let saved_sidebar_tab = match session.sidebar_tab {
            SavedSidebarTab::Explorer => SidebarTab::Explorer,
            SavedSidebarTab::Outline => SidebarTab::Outline,
        };

        let mut explorer = ExplorerTree::new_lazy(None);
        explorer.markdown_only = settings.explorer_markdown_only;
        let effective_dark = gui_opts.dark_mode.unwrap_or(settings.dark_mode);
        let initial_file_mode = gui_opts.mode.unwrap_or(settings.default_open_mode);
        let should_restore = !gui_opts.no_restore && settings.restore_session;
        let auto_save = settings.auto_save;

        let mut app = Self {
            focus_handle,
            tabs: Vec::new(),
            active_tab_index: None,
            next_tab_id: 1,
            sidebar_open: false,
            sidebar_tab: saved_sidebar_tab,
            sidebar_scroll: ScrollHandle::new(),
            section_workspace_open: true,
            section_recent_folders_open: true,
            section_recent_files_open: true,
            explorer,
            history,
            diagram_cache: DiagramCache::default(),
            settings,
            settings_open: false,
            settings_category: SettingsCategory::CommonlyUsed,
            settings_scroll: ScrollHandle::new(),
            settings_search: None,
            settings_search_sub: None,
            dark_mode: effective_dark,
            auto_save,
            autosave_generation: 0,
            autosave_task: None,
            cold_open_ms: None,
            status_message: None,
            last_synced_editor_scroll_y: None,
        };

        match gui_opts.target {
            LaunchTarget::Files(paths) => {
                // Cold-open fast path: Explorer stays collapsed (zero directory scan),
                // parent folder is lazily bound for when the user opens Explorer later.
                app.sidebar_open = gui_opts.sidebar_open.unwrap_or(false);
                let mut first_parent: Option<PathBuf> = None;
                for path in paths {
                    let norm = normalize_path(&path);
                    if first_parent.is_none() {
                        first_parent = norm.parent().map(Path::to_path_buf);
                    }
                    app.open_file_fast(norm, initial_file_mode, cx);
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
                app.cold_open_ms = Some(startup_instant.elapsed().as_secs_f64() * 1000.0);
                app.persist_history_async(cx);
                app.persist_session_async(Some(window), cx);
            }
            LaunchTarget::Folder(folder) => {
                let norm = normalize_path(&folder);
                app.sidebar_open = gui_opts.sidebar_open.unwrap_or(true);
                app.explorer.set_root(norm.clone(), app.sidebar_open);
                app.history.record_folder(&norm);

                // If the folder has a README.md, open it immediately in View (or requested) mode.
                for candidate in ["README.md", "readme.md", "index.md"] {
                    let p = norm.join(candidate);
                    if p.is_file() {
                        app.open_file_fast(p, initial_file_mode, cx);
                        if matches!(initial_file_mode, ViewMode::Edit | ViewMode::Split) {
                            app.ensure_active_editor_subscribed(window, cx);
                        }
                        break;
                    }
                }
                app.cold_open_ms = Some(startup_instant.elapsed().as_secs_f64() * 1000.0);
                app.persist_history_async(cx);
                app.persist_session_async(Some(window), cx);
            }
            LaunchTarget::Empty => {
                // Resume right where the user left off (unless --no-restore was passed)!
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
                    for (orig_idx, saved_tab) in session.open_tabs.iter().enumerate() {
                        if saved_tab.path.is_file() {
                            let before_len = app.tabs.len();
                            let tab_mode = gui_opts.mode.unwrap_or(saved_tab.mode);
                            app.open_file_fast(saved_tab.path.clone(), tab_mode, cx);
                            if app.tabs.len() > before_len
                                && session.active_tab_index == Some(orig_idx)
                            {
                                restored_active = Some(app.tabs.len() - 1);
                            }
                        }
                    }
                    if let Some(idx) = restored_active {
                        app.active_tab_index = Some(idx);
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
                    app.cold_open_ms = Some(startup_instant.elapsed().as_secs_f64() * 1000.0);
                }
            }
        }

        // Queue any Mermaid diagrams in the active tab on background threads (never blocks frame 1)
        app.queue_diagrams_for_active_tab(cx);
        if gui_opts.open_settings {
            app.toggle_settings(window, cx);
        }
        window.focus(&app.focus_handle, cx);
        app
    }

    pub fn active_tab(&self) -> Option<&DocumentTab> {
        self.active_tab_index.and_then(|i| self.tabs.get(i))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut DocumentTab> {
        self.active_tab_index.and_then(|i| self.tabs.get_mut(i))
    }

    /// Opens a file directly into `mode` without allocating EditorState or scanning directories.
    fn open_file_fast(&mut self, path: PathBuf, mode: ViewMode, cx: &mut Context<Self>) {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.path.as_ref().is_some_and(|p| paths_equal(p, &path)))
        {
            self.active_tab_index = Some(existing_idx);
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
        let mut tab = DocumentTab::from_content(id, Some(path.clone()), content, mode);
        tab.frontmatter_expanded = self.settings.frontmatter_expanded;
        self.tabs.push(tab);
        self.active_tab_index = Some(self.tabs.len() - 1);
        self.history.record_file(&path);
    }

    pub fn open_file_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let norm = normalize_path(&path);
        let default_mode = self.settings.default_open_mode;
        self.open_file_fast(norm.clone(), default_mode, cx);
        self.settings_open = false;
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
        self.persist_history_async(cx);
        self.persist_session_async(Some(window), cx);
        self.queue_diagrams_for_active_tab(cx);
        self.status_message = None;
        cx.notify();
    }

    pub fn open_folder_path(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let norm = normalize_path(&folder);
        self.explorer.set_root(norm.clone(), true);
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Explorer;
        self.history.record_folder(&norm);
        self.persist_history_async(cx);
        self.persist_session_async(None, cx);
        self.status_message = None;
        cx.notify();
    }

    pub fn open_builtin_showcase(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let mut tab = DocumentTab::from_content(
            id,
            None,
            BUILTIN_SHOWCASE.to_string(),
            ViewMode::View,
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
        let tab = DocumentTab::from_content(id, None, starter, ViewMode::Split);
        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.active_tab_index = Some(idx);
        self.ensure_active_editor_subscribed(window, cx);
        cx.notify();
    }

    pub fn select_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if idx < self.tabs.len() {
            self.settings_open = false;
            self.active_tab_index = Some(idx);
            self.last_synced_editor_scroll_y = None;
            let needs_editor = self
                .tabs
                .get(idx)
                .is_some_and(|t| matches!(t.mode, ViewMode::Edit | ViewMode::Split));
            if needs_editor {
                self.ensure_active_editor_subscribed(window, cx);
            }
            self.queue_diagrams_for_active_tab(cx);
            self.persist_session_async(Some(window), cx);
            cx.notify();
        }
    }

    pub fn close_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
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
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn set_view_mode(&mut self, mode: ViewMode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.mode = mode;
        self.last_synced_editor_scroll_y = None;
        if matches!(mode, ViewMode::Edit | ViewMode::Split) {
            self.ensure_active_editor_subscribed(window, cx);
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

    fn ensure_active_editor_subscribed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let settings_snapshot = self.settings.clone();
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return;
        };
        let tab_id = tab.id;
        let had_sub = tab.editor_subscription.is_some();
        let editor = tab.ensure_editor(&settings_snapshot, window, cx);

        if !had_sub {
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
                        this.tabs[pos].update_content_and_reparse(new_text);
                        if this.active_tab_index == Some(pos)
                            && matches!(this.tabs[pos].mode, ViewMode::View | ViewMode::Split)
                        {
                            this.queue_diagrams_for_active_tab(cx);
                        }
                        if this.auto_save && this.tabs[pos].path.is_some() {
                            this.schedule_autosave(cx);
                        }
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

    /// Schedules a debounced autosave after the configured delay for all dirty disk-backed tabs.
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
                        this.status_message = Some("Auto-saved".to_string());
                        cx.notify();
                    }
                }
            });
        }));
    }

    /// Synchronously writes every dirty disk-backed tab to disk. Returns count of saved files.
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
        if self.settings_open && self.settings_search.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Search settings (e.g. autoSave, mermaid, font, tray)…")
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

        // Sync derived runtime state live
        self.auto_save = self.settings.auto_save;
        self.explorer.markdown_only = self.settings.explorer_markdown_only;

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

        if self.settings.dark_mode != prev.dark_mode
            || self.settings.mermaid_preset != prev.mermaid_preset
            || self.settings.mermaid_scale_tenths != prev.mermaid_scale_tenths
        {
            self.queue_diagrams_for_active_tab(cx);
        }

        self.persist_settings_async(cx);
        self.persist_session_async(Some(window), cx);
        cx.notify();
    }

    pub fn reset_all_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(window, cx, |s| *s = VmdSettings::default());
        self.set_status("Settings reset to defaults", cx);
    }

    pub fn open_settings_json(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.save();
        if let Some(path) = VmdSettings::storage_path() {
            self.settings_open = false;
            let norm = normalize_path(&path);
            self.open_file_fast(norm, ViewMode::Edit, cx);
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
        self.flush_autosave_sync();
        self.persist_session_async(Some(window), cx);
        if !crate::tray::minimize_to_tray() {
            window.minimize_window();
        }
    }

    pub fn save_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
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
                    self.set_status("Saved", cx);
                }
                Err(err) => {
                    self.set_status(format!("Save failed: {err}"), cx);
                }
            }
            return;
        }

        // Untitled document -> Save As prompt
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
                                this.history.record_file(&norm);
                                this.persist_history_async(cx);
                                this.persist_session_async(None, cx);
                                this.explorer.refresh();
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
        let Some(tab_idx) = self.active_tab_index else {
            return;
        };
        let Some(path) = self.tabs.get(tab_idx).and_then(|t| t.path.clone()) else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                if let Some(tab) = self.tabs.get_mut(tab_idx) {
                    tab.update_content_and_reparse(content);
                    tab.mark_saved();
                    tab.sync_editor_value(window, cx);
                }
                self.queue_diagrams_for_active_tab(cx);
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
                        this.open_file_path(path, window, cx);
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

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.dark_mode;
        self.update_settings(window, cx, |s| s.dark_mode = next);
    }

    pub fn scroll_viewer_to_block(&mut self, block_index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let total = tab.parsed.blocks.len().max(1);
        let ratio = (block_index as f32 / total as f32).clamp(0.0, 1.0);
        let max_y = f32::from(tab.viewer_scroll.max_offset().y).abs();
        let target_y = -(max_y * ratio);
        tab.viewer_scroll.set_offset(point(px(0.), px(target_y)));
        cx.notify();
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
        for (idx, tab) in self.tabs.iter().enumerate() {
            if let Some(path) = &tab.path {
                if self.active_tab_index == Some(idx) {
                    active_tab_index = Some(open_tabs.len());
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
            workspace_root: self.explorer.root.clone(),
            sidebar_open: self.sidebar_open,
            sidebar_tab: match self.sidebar_tab {
                SidebarTab::Explorer => SavedSidebarTab::Explorer,
                SidebarTab::Outline => SavedSidebarTab::Outline,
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

    /// Scans the active tab's AST for diagram blocks and renders uncached ones
    /// asynchronously on GPUI's background thread pool (zero UI thread stalling).
    pub fn queue_diagrams_for_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let mut jobs: Vec<(DiagramDialect, String, u64)> = Vec::new();
        collect_diagrams(&tab.parsed.blocks, &mut jobs);
        for footnote in &tab.parsed.footnotes {
            collect_diagrams(&footnote.blocks, &mut jobs);
        }

        let dark_mode = self.dark_mode;
        let preset = self.settings.mermaid_preset;
        let scale_tenths = self.settings.mermaid_scale_tenths;
        let scale = self.settings.mermaid_scale();
        for (dialect, source, content_hash) in jobs {
            let key = DiagramCacheKey {
                content_hash,
                dark_mode,
                preset,
                scale_tenths,
            };
            if !self.diagram_cache.begin_render(key) {
                continue;
            }

            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let result = bg
                    .spawn(async move {
                        render_diagram_blocking(&dialect, &source, preset, dark_mode, scale)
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

    /// Synchronizes viewer scroll proportionally with editor scroll while in Split mode.
    fn sync_split_scroll(&mut self, cx: &App) {
        if !self.settings.sync_split_scroll {
            return;
        }
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.mode != ViewMode::Split {
            return;
        }
        let Some(editor) = &tab.editor else {
            return;
        };
        let editor_y = f32::from(editor.read(cx).scroll_offset().y);
        if self
            .last_synced_editor_scroll_y
            .is_some_and(|prev| (prev - editor_y).abs() < 1.0)
        {
            return;
        }
        let line_count = tab.parsed.stats.lines.max(1) as f32;
        let viewer_scroll = tab.viewer_scroll.clone();
        self.last_synced_editor_scroll_y = Some(editor_y);

        // Approximate total editor scrollable height based on standard 21px line height
        let approx_editor_max = (line_count * 21.0).max(1.0);
        let ratio = (editor_y.abs() / approx_editor_max).clamp(0.0, 1.0);
        let viewer_max = f32::from(viewer_scroll.max_offset().y).abs();
        if viewer_max > 1.0 {
            viewer_scroll.set_offset(point(px(0.), px(-(viewer_max * ratio))));
        }
    }

    // --- Keyboard Action Handlers ---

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

    fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.settings_open = false;
            cx.notify();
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
        crate::tray::cleanup_tray();
        cx.quit();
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

impl Render for VmdApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_split_scroll(cx);
        let palette = VmdPalette::for_mode(self.dark_mode);

        let main_surface: AnyElement = if self.settings_open {
            render_settings_surface(self, &palette, cx).into_any_element()
        } else if let Some(tab) = self.active_tab() {
            match tab.mode {
                ViewMode::View => render_markdown_viewer(self, tab, &palette, window, cx)
                    .into_any_element(),
                ViewMode::Edit => {
                    if let Some(editor) = &tab.editor {
                        div()
                            .size_full()
                            .bg(palette.editor_bg)
                            .child(
                                Editor::new(editor)
                                    .bordered(false)
                                    .appearance(false)
                                    .h_full()
                                    .w_full(),
                            )
                            .into_any_element()
                    } else {
                        div().size_full().bg(palette.editor_bg).into_any_element()
                    }
                }
                ViewMode::Split => {
                    let editor_el: AnyElement = if let Some(editor) = &tab.editor {
                        div()
                            .size_full()
                            .bg(palette.editor_bg)
                            .child(
                                Editor::new(editor)
                                    .bordered(false)
                                    .appearance(false)
                                    .h_full()
                                    .w_full(),
                            )
                            .into_any_element()
                    } else {
                        div().size_full().bg(palette.editor_bg).into_any_element()
                    };
                    let viewer_el =
                        render_markdown_viewer(self, tab, &palette, window, cx).into_any_element();

                    h_resizable("vmd-split-pane")
                        .child(
                            resizable_panel()
                                .size_range(px(260.)..px(2400.))
                                .child(editor_el),
                        )
                        .child(
                            resizable_panel()
                                .size_range(px(260.)..px(2400.))
                                .child(viewer_el),
                        )
                        .into_any_element()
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
            .child(render_tab_bar(self, &palette, cx))
            .child(div().flex_1().w_full().overflow_hidden().child(main_surface));

        let body: AnyElement = if self.sidebar_open {
            let sidebar = render_sidebar(self, &palette, cx).into_any_element();
            h_resizable("vmd-workspace-layout")
                .child(
                    resizable_panel()
                        .size(px(260.))
                        .size_range(px(180.)..px(520.))
                        .child(sidebar),
                )
                .child(resizable_panel().child(right_workspace))
                .into_any_element()
        } else {
            right_workspace.into_any_element()
        };

        let title_text = match (self.active_tab(), self.explorer.root_name()) {
            (Some(tab), Some(folder)) => format!("{} — {} — VMD", tab.title, folder),
            (Some(tab), None) => format!("{} — VMD", tab.title),
            (None, Some(folder)) => format!("{} — VMD", folder),
            (None, None) => "VMD — Fast Markdown Viewer & Editor".to_string(),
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .truncate()
                            .child(title_text),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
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
                                    .id("titlebar-minimize-tray")
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip_action(
                                        "Minimize to System Tray",
                                        MinimizeToTray,
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.minimize_to_tray(window, cx);
                                    }))
                                    .child(Icon::new(IconName::PanelBottom).size(px(14.))),
                            ),
                    ),
            );

        div()
            .id("vmd-root")
            .key_context("VmdWorkspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_toggle_edit))
            .on_action(cx.listener(Self::on_toggle_split))
            .on_action(cx.listener(Self::on_mode_view))
            .on_action(cx.listener(Self::on_mode_split))
            .on_action(cx.listener(Self::on_mode_edit))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_open_file))
            .on_action(cx.listener(Self::on_open_folder))
            .on_action(cx.listener(Self::on_save_file))
            .on_action(cx.listener(Self::on_new_file))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_next_tab))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_minimize_to_tray))
            .on_action(cx.listener(Self::on_input_escape))
            .on_action(cx.listener(Self::on_quit))
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.editor_bg)
            .text_color(palette.fg)
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(render_activity_bar(self, &palette, cx))
                    .child(div().flex_1().h_full().overflow_hidden().child(body)),
            )
            .children(
                self.settings
                    .show_status_bar
                    .then(|| render_status_bar(self, &palette, cx)),
            )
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
        KeyBinding::new("ctrl-w", CloseTabAction, None),
        KeyBinding::new("cmd-w", CloseTabAction, None),
        KeyBinding::new("ctrl-tab", NextTabAction, None),
        KeyBinding::new("ctrl-shift-t", ToggleThemeAction, None),
        KeyBinding::new("ctrl-,", OpenSettingsAction, None),
        KeyBinding::new("cmd-,", OpenSettingsAction, None),
        KeyBinding::new("escape", MinimizeToTray, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
        KeyBinding::new("cmd-q", QuitApp, None),
    ]);
}
