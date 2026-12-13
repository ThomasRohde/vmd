use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VmdApp;
use crate::state::{AppTheme, MermaidPreset, UpdateMode, ViewMode, VmdSettings};
use crate::ui::{VmdPalette, tip};
use crate::updater::UpdateState;
use crate::writing::{
    DEFAULT_LANGUAGETOOL_URL, LANGUAGETOOL_LANGUAGES, WritingDialect, WritingEngine,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    CommonlyUsed,
    SidecarAndAgent,
    Appearance,
    FilesAndAutoSave,
    Editor,
    MarkdownAndDiagrams,
    DialectsAndPlugins,
    WindowAndSystem,
}

impl SettingsCategory {
    pub const ALL: &'static [Self] = &[
        Self::CommonlyUsed,
        Self::SidecarAndAgent,
        Self::Appearance,
        Self::FilesAndAutoSave,
        Self::Editor,
        Self::MarkdownAndDiagrams,
        Self::DialectsAndPlugins,
        Self::WindowAndSystem,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::CommonlyUsed => "Commonly Used",
            Self::SidecarAndAgent => "Sidecar & Agent",
            Self::Appearance => "Appearance",
            Self::FilesAndAutoSave => "Files & Auto-Save",
            Self::Editor => "Editor",
            Self::MarkdownAndDiagrams => "Markdown & Diagrams",
            Self::DialectsAndPlugins => "Dialects & Plugins",
            Self::WindowAndSystem => "Window & Updates",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::CommonlyUsed => IconName::Star,
            Self::SidecarAndAgent => IconName::Eye,
            Self::Appearance => IconName::Palette,
            Self::FilesAndAutoSave => IconName::FileText,
            Self::Editor => IconName::SquareTerminal,
            Self::MarkdownAndDiagrams => IconName::Network,
            Self::DialectsAndPlugins => IconName::BookOpen,
            Self::WindowAndSystem => IconName::Settings2,
        }
    }
}

struct SettingMeta {
    id: &'static str,
    category: SettingsCategory,
    common: bool,
    prefix: &'static str,
    title: &'static str,
    description: &'static str,
}

const ALL_SETTINGS: &[SettingMeta] = &[
    // Sidecar & Agent
    SettingMeta {
        id: "sidecar.liveWatch",
        category: SettingsCategory::SidecarAndAgent,
        common: true,
        prefix: "Sidecar",
        title: "Live Disk Watch & Hot Reload",
        description: "Automatically detect external disk edits from AI coding agents or Git, hot-reloading clean tabs while protecting dirty tabs with a conflict banner.",
    },
    SettingMeta {
        id: "sidecar.followAgent",
        category: SettingsCategory::SidecarAndAgent,
        common: true,
        prefix: "Sidecar",
        title: "Follow Agent Auto-Scroll",
        description: "Automatically scroll the viewer to the latest block modified or appended on disk by an external agent.",
    },
    SettingMeta {
        id: "sidecar.showDiffGutter",
        category: SettingsCategory::SidecarAndAgent,
        common: false,
        prefix: "Sidecar",
        title: "Live External Diff Gutter",
        description: "Highlight blocks recently added or modified externally with colored left diff gutter bars.",
    },
    SettingMeta {
        id: "sidecar.singleInstance",
        category: SettingsCategory::SidecarAndAgent,
        common: false,
        prefix: "Sidecar",
        title: "Single-Instance Fast Wakeup (<2ms IPC)",
        description: "Forward new file opens and `vmd present` commands to the warm running or tray-resident VMD window instead of spawning duplicate windows.",
    },
    SettingMeta {
        id: "window.alwaysOnTop",
        category: SettingsCategory::SidecarAndAgent,
        common: false,
        prefix: "Sidecar",
        title: "Pin Window Always-on-Top",
        description: "Keep VMD floating above your IDE or terminal window as a persistent engineering sidecar.",
    },
    // Appearance
    SettingMeta {
        id: "workbench.colorTheme",
        category: SettingsCategory::Appearance,
        common: true,
        prefix: "Appearance",
        title: "Color Theme",
        description: "Controls the VS Code-inspired color palette for chrome, editor, and rendered Markdown.",
    },
    SettingMeta {
        id: "viewer.fontSize",
        category: SettingsCategory::Appearance,
        common: true,
        prefix: "Appearance",
        title: "Reader Font Size",
        description: "Base body text size in pixels for the Markdown viewing surface.",
    },
    SettingMeta {
        id: "viewer.codeFontSize",
        category: SettingsCategory::Appearance,
        common: false,
        prefix: "Appearance",
        title: "Code Block Font Size",
        description: "Monospace font size in pixels for fenced code blocks in View mode.",
    },
    SettingMeta {
        id: "viewer.maxWidth",
        category: SettingsCategory::Appearance,
        common: false,
        prefix: "Appearance",
        title: "Reader Column Max Width",
        description: "Maximum reading column width in pixels for comfortable line length.",
    },
    SettingMeta {
        id: "viewer.lineHeight",
        category: SettingsCategory::Appearance,
        common: false,
        prefix: "Appearance",
        title: "Reader Line Height",
        description: "Line height multiplier for paragraphs in the Markdown viewer.",
    },
    SettingMeta {
        id: "workbench.breadcrumbs.enabled",
        category: SettingsCategory::Appearance,
        common: false,
        prefix: "Appearance",
        title: "Show Document Breadcrumbs & Agent Bar",
        description: "Show section breadcrumb trail, token count, task progress, and 1-click @Copy pills below the tab bar.",
    },
    SettingMeta {
        id: "workbench.statusBar.visible",
        category: SettingsCategory::Appearance,
        common: false,
        prefix: "Appearance",
        title: "Show Status Bar",
        description: "Controls visibility of the bottom VS Code-style status bar.",
    },
    SettingMeta {
        id: "viewer.floatingToc",
        category: SettingsCategory::Appearance,
        common: true,
        prefix: "Appearance",
        title: "Floating Table of Contents Rail",
        description: "Show a subtle floating outline rail and reading progress indicator in the right margin during wide View and Full-Screen (Zen) modes (Ctrl+Alt+O).",
    },
    SettingMeta {
        id: "zen.centerEditor",
        category: SettingsCategory::Appearance,
        common: true,
        prefix: "Zen Mode",
        title: "Center Editor in Distraction-Free Full Screen",
        description: "Centers the Markdown editor into a comfortable reading/writing column during Full-Screen (Zen) Mode (F11 / Ctrl+Alt+Z).",
    },
    // Files & Auto-Save
    SettingMeta {
        id: "files.autoSave",
        category: SettingsCategory::FilesAndAutoSave,
        common: true,
        prefix: "Files",
        title: "Auto Save",
        description: "Automatically save edited disk files after a short pause and when closing or minimizing to tray.",
    },
    SettingMeta {
        id: "files.autoSaveDelay",
        category: SettingsCategory::FilesAndAutoSave,
        common: false,
        prefix: "Files",
        title: "Auto Save Delay",
        description: "Delay in milliseconds after the last edit before Auto Save writes to disk.",
    },
    SettingMeta {
        id: "window.restoreSession",
        category: SettingsCategory::FilesAndAutoSave,
        common: true,
        prefix: "Files",
        title: "Restore Previous Session",
        description: "Resume open tabs, view modes, Explorer folder, and window geometry when launching VMD.",
    },
    SettingMeta {
        id: "files.defaultOpenMode",
        category: SettingsCategory::FilesAndAutoSave,
        common: true,
        prefix: "Files",
        title: "Default Open Mode",
        description: "Initial surface mode when cold-opening a Markdown file (View is fastest for cold open).",
    },
    // Editor
    SettingMeta {
        id: "editor.wordWrap",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Editor",
        title: "Word Wrap",
        description: "Wrap long Markdown lines in the raw code editor instead of scrolling horizontally.",
    },
    SettingMeta {
        id: "editor.lineNumbers",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Editor",
        title: "Line Numbers",
        description: "Display line numbers in the code editor gutter.",
    },
    SettingMeta {
        id: "editor.renderWhitespace",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Editor",
        title: "Show Whitespace Characters",
        description: "Render subtle whitespace indicators in the raw Markdown editor.",
    },
    SettingMeta {
        id: "editor.syncSplitScroll",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Editor",
        title: "Bidirectional Split Sync Scroll",
        description: "Keep the Markdown editor and live preview synchronized bidirectionally by source block in Split mode.",
    },
    SettingMeta {
        id: "editor.doubleClickToEdit",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Editor",
        title: "Double-Click Block to Edit at Source Line",
        description: "Double-click any rendered paragraph, heading, list, code block, or table in View mode to switch to Edit at that exact line (or jump the editor cursor in Split mode).",
    },
    SettingMeta {
        id: "editor.pasteImageObsidianEmbed",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Editor",
        title: "Paste Clipboard Images as Obsidian ![[Embed]]",
        description: "When pasting screenshots into the editor (Ctrl+V / Ctrl+Shift+V), insert `![[pasted-....png]]` instead of portable Markdown `![](assets/pasted-....png)`.",
    },
    SettingMeta {
        id: "editor.assetsFolder",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Editor",
        title: "Image Assets Folder",
        description: "Subfolder relative to the active note where pasted screenshots and drag-and-dropped images are automatically saved.",
    },
    SettingMeta {
        id: "editor.smartPasteHtml",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Editor",
        title: "Smart Paste Rich HTML (Tables & Links -> GFM)",
        description: "Automatically convert rich clipboard HTML tables and hyperlinks copied from browsers, Excel, Confluence, or Notion into clean GFM Markdown on Ctrl+V.",
    },
    // Spell & Grammar Checking
    SettingMeta {
        id: "writing.spellCheck",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Writing",
        title: "Spell Checking",
        description: "Check Markdown prose for spelling mistakes (skips YAML frontmatter, fenced code blocks, and inline code). Right-click or press Ctrl+. for suggestions.",
    },
    SettingMeta {
        id: "writing.grammarCheck",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Writing",
        title: "Grammar & Style Checking",
        description: "Check Markdown prose for grammar, agreement, punctuation, repetition, and clarity issues with 1-click quick fixes.",
    },
    SettingMeta {
        id: "writing.showSquigglies",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Writing",
        title: "Show Squiggly Underlines",
        description: "Display red (spelling), amber (grammar), and blue (style) wavy underlines in Editor and View mode. Disable to check quietly via the Status Bar popover (Ctrl+Alt+S).",
    },
    SettingMeta {
        id: "writing.engine",
        category: SettingsCategory::Editor,
        common: true,
        prefix: "Writing",
        title: "Spell & Grammar Engine",
        description: "Harper runs 100% offline in pure Rust (<5 ms, zero external runtimes, English + Markdown/wikilink aware). LanguageTool connects to a local or public LanguageTool HTTP server for 30+ languages.",
    },
    SettingMeta {
        id: "writing.dialect",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Writing",
        title: "Harper English Dialect",
        description: "Regional English spelling & idiom rules used by the built-in offline Harper engine.",
    },
    SettingMeta {
        id: "writing.languageToolLanguage",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Writing",
        title: "LanguageTool Language",
        description: "Language code sent to the LanguageTool `/v2/check` API when LanguageTool Server is selected.",
    },
    SettingMeta {
        id: "writing.languageToolUrl",
        category: SettingsCategory::Editor,
        common: false,
        prefix: "Writing",
        title: "LanguageTool Server URL",
        description: "Base URL for LanguageTool `/v2/check` (use `http://localhost:8081` for a private local server or `https://api.languagetool.org` for the public API).",
    },
    // Markdown & Diagrams
    SettingMeta {
        id: "mermaid.themePreset",
        category: SettingsCategory::MarkdownAndDiagrams,
        common: true,
        prefix: "Diagrams",
        title: "Mermaid Theme Preset",
        description: "Pure-Rust Merman diagram palette applied to all Mermaid charts (automatically pairs Dark/Light).",
    },
    SettingMeta {
        id: "mermaid.renderScale",
        category: SettingsCategory::MarkdownAndDiagrams,
        common: false,
        prefix: "Diagrams",
        title: "Mermaid Raster Scale (HiDPI)",
        description: "Pixel density scale factor used when rasterizing Mermaid diagrams (2.0x recommended for crisp HiDPI).",
    },
    SettingMeta {
        id: "markdown.frontmatterExpanded",
        category: SettingsCategory::MarkdownAndDiagrams,
        common: false,
        prefix: "Markdown",
        title: "Expand YAML Frontmatter by Default",
        description: "Show parsed YAML frontmatter properties expanded when opening a new document.",
    },
    SettingMeta {
        id: "markdown.clickableTaskLists",
        category: SettingsCategory::MarkdownAndDiagrams,
        common: false,
        prefix: "Markdown",
        title: "Clickable GFM Task Checkboxes",
        description: "Allow toggling [ ] / [x] checklist items directly inside View mode.",
    },
    // Dialects & Plugins
    SettingMeta {
        id: "dialects.latexMath",
        category: SettingsCategory::DialectsAndPlugins,
        common: true,
        prefix: "Dialects",
        title: "LaTeX Math (Pure Rust STIX Two Math)",
        description: "Render inline `$...$`, display `$$...$$`, and fenced ```math/latex/tex equations natively in pure Rust with zero external runtimes.",
    },
    SettingMeta {
        id: "dialects.graphvizDot",
        category: SettingsCategory::DialectsAndPlugins,
        common: true,
        prefix: "Dialects",
        title: "Graphviz DOT Diagrams (Pure Rust)",
        description: "Render ```dot, ```graphviz, ```neato, ```circo, ```fdp, and ```twopi fences natively in pure Rust with automatic Dark+/Light+ theming.",
    },
    SettingMeta {
        id: "dialects.obsidianWikilinks",
        category: SettingsCategory::DialectsAndPlugins,
        common: true,
        prefix: "Dialects",
        title: "Obsidian [[Wikilinks]], ![[Embeds]] & #tags",
        description: "Parse Obsidian wikilinks, note/image transclusions, and clickable #tag pills with workspace Vault resolution and Backlinks discovery.",
    },
    SettingMeta {
        id: "dialects.obsidianCallouts",
        category: SettingsCategory::DialectsAndPlugins,
        common: false,
        prefix: "Dialects",
        title: "Extended & Foldable Obsidian Callouts",
        description: "Enable extended callout types ([!abstract], [!info], [!todo], [!success], [!question], [!failure], [!danger], [!bug], [!example], [!quote]) plus custom titles and `-`/`+` folding.",
    },
    SettingMeta {
        id: "dialects.okf",
        category: SettingsCategory::DialectsAndPlugins,
        common: true,
        prefix: "Dialects",
        title: "Open Knowledge Format (OKF v0.1 + v0.2)",
        description: "Auto-detect OKF bundles (index.md + concept type frontmatter), auto-open root index.md, render OKF Concept/Provenance/Freshness cards, color-code typed Graph nodes, and complete /dir/concept.md links.",
    },
    SettingMeta {
        id: "dialects.externalPlugins",
        category: SettingsCategory::DialectsAndPlugins,
        common: false,
        prefix: "Plugins",
        title: "External CLI Dialect Plugins (Opt-in)",
        description: "Allow declarative JSON plugin manifests in `<config_dir>/vmd/plugins/*.json` to invoke local CLI renderers (e.g. D2, PlantUML, Typst) via stdin/stdout.",
    },
    // Window & Updates
    SettingMeta {
        id: "update.mode",
        category: SettingsCategory::WindowAndSystem,
        common: true,
        prefix: "Update",
        title: "Auto-Update Mode",
        description: "Configure how VMD checks GitHub Releases (`ThomasRohde/vmd`), verifies SHA-256 checksums, and downloads updates in the background.",
    },
    SettingMeta {
        id: "update.includePrereleases",
        category: SettingsCategory::WindowAndSystem,
        common: false,
        prefix: "Update",
        title: "Include Pre-Release Builds",
        description: "Opt into `-rc` and `-beta` pre-release updates from GitHub Releases.",
    },
    SettingMeta {
        id: "window.escMinimizesToTray",
        category: SettingsCategory::WindowAndSystem,
        common: true,
        prefix: "Window",
        title: "Escape Minimizes to System Tray",
        description: "Pressing Esc hides VMD into the Windows System Tray (click the tray icon to restore instantly).",
    },
    SettingMeta {
        id: "window.globalShortcut",
        category: SettingsCategory::WindowAndSystem,
        common: true,
        prefix: "Window",
        title: "Global Keyboard Shortcut to Open / Restore",
        description: "System-wide Windows hotkey that brings VMD to the foreground from the System Tray, taskbar, or background (preserving maximized state). Pick a preset or enter any custom chord like Ctrl+Alt+V or Win+Shift+M.",
    },
    SettingMeta {
        id: "system.explorerContextMenu",
        category: SettingsCategory::WindowAndSystem,
        common: true,
        prefix: "Windows Explorer",
        title: "Global \"Open in VMD\" Folder & File Context Menu",
        description: "Adds \"Open in VMD\" to Windows Explorer right-click menus for folders, folder backgrounds, drives, and files — including the native Windows 11 modern context menu (per-user, zero UAC).",
    },
    SettingMeta {
        id: "explorer.markdownOnly",
        category: SettingsCategory::WindowAndSystem,
        common: false,
        prefix: "Explorer",
        title: "Filter Explorer to Markdown Files",
        description: "Show only Markdown files (.md, .markdown, .mdx) and folders in the Explorer tree by default.",
    },
];

pub fn render_settings_surface(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let query = app
        .settings_search
        .as_ref()
        .map(|s| s.read(cx).value().to_string())
        .unwrap_or_default();
    let q_lower = query.trim().to_ascii_lowercase();
    let defaults = VmdSettings::default();
    let current = app.settings.clone();
    let visible: Vec<&SettingMeta> = ALL_SETTINGS
        .iter()
        .filter(|meta| {
            if !q_lower.is_empty() {
                meta.id.to_ascii_lowercase().contains(&q_lower)
                    || meta.title.to_ascii_lowercase().contains(&q_lower)
                    || meta.description.to_ascii_lowercase().contains(&q_lower)
                    || meta.prefix.to_ascii_lowercase().contains(&q_lower)
            } else if app.settings_category == SettingsCategory::CommonlyUsed {
                meta.common
            } else {
                meta.category == app.settings_category
            }
        })
        .collect();

    let modified_count = count_modified(&current, &defaults);
    let visible_count = visible.len();
    let setting_rows: Vec<AnyElement> = visible
        .into_iter()
        .enumerate()
        .map(|(row_idx, meta)| {
            render_setting_row(
                row_idx,
                meta,
                app,
                &current,
                &defaults,
                palette,
                cx,
            )
            .into_any_element()
        })
        .collect();
    let settings_path_hint = VmdSettings::storage_path()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "settings.json".to_string());

    let update_banner = render_update_status_card(app, palette, cx).into_any_element();

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .px(px(28.))
                .py(px(16.))
                .border_b_1()
                .border_color(palette.border)
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    Icon::new(IconName::Settings)
                                        .size(px(18.))
                                        .text_color(palette.accent),
                                )
                                .child(
                                    div()
                                        .text_size(px(18.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_heading)
                                        .child("Settings"),
                                )
                                .when(modified_count > 0, |el| {
                                    el.child(
                                        div()
                                            .px(px(7.))
                                            .py(px(2.))
                                            .rounded(px(10.))
                                            .bg(palette.accent_soft)
                                            .text_xs()
                                            .text_color(palette.accent)
                                            .child(format!("{modified_count} modified")),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .id("settings-copy-mcp")
                                        .h(px(26.))
                                        .px(px(10.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(palette.border)
                                        .bg(palette.code_header_bg)
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .text_xs()
                                        .text_color(palette.fg)
                                        .cursor_pointer()
                                        .tooltip(tip("Copy stdio MCP Server config (`vmd mcp`) for Claude / Antigravity / Cursor"))
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.copy_mcp_config(cx);
                                        }))
                                        .child(Icon::new(IconName::Network).size(px(12.)))
                                        .child("Copy MCP Config"),
                                )
                                .child(
                                    div()
                                        .id("settings-open-json")
                                        .h(px(26.))
                                        .px(px(10.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(palette.border)
                                        .bg(palette.code_header_bg)
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .text_xs()
                                        .text_color(palette.fg)
                                        .cursor_pointer()
                                        .tooltip(tip(format!("Open raw JSON: {settings_path_hint}")))
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_settings_json(window, cx);
                                        }))
                                        .child(Icon::new(IconName::FileText).size(px(12.)))
                                        .child("Open settings.json"),
                                )
                                .child(
                                    div()
                                        .id("settings-reset-all")
                                        .h(px(26.))
                                        .px(px(10.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(palette.border)
                                        .bg(palette.code_header_bg)
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .text_xs()
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip("Restore all settings to factory defaults"))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_all_settings(window, cx);
                                        }))
                                        .child(Icon::new(IconName::RotateCw).size(px(12.)))
                                        .child("Reset All"),
                                )
                                .child(
                                    div()
                                        .id("settings-close")
                                        .h(px(26.))
                                        .px(px(10.))
                                        .rounded(px(4.))
                                        .bg(palette.accent)
                                        .text_color(rgb(0xffffff))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .tooltip(tip("Close Settings (Ctrl+,)"))
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.settings_open = false;
                                            cx.notify();
                                        }))
                                        .child("Done"),
                                ),
                        ),
                )
                .when_some(app.settings_search.as_ref(), |el, search_state| {
                    el.child(
                        div()
                            .w_full()
                            .max_w(px(760.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div().flex_1().child(
                                    Input::new(search_state)
                                        .prefix(Icon::new(IconName::Search).size(px(14.))),
                                ),
                            )
                            .when(!q_lower.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.fg_muted)
                                        .child(format!("{visible_count} matching")),
                                )
                            }),
                    )
                }),
        )
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .overflow_hidden()
                .child(
                    div()
                        .w(px(210.))
                        .h_full()
                        .flex_shrink_0()
                        .border_r_1()
                        .border_color(palette.border_subtle)
                        .py(px(12.))
                        .px(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(SettingsCategory::ALL.iter().copied().map(|cat| {
                            let active = q_lower.is_empty() && app.settings_category == cat;
                            div()
                                .id(("settings-cat", cat as usize))
                                .h(px(30.))
                                .px(px(10.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_xs()
                                .cursor_pointer()
                                .bg(if active {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_color(if active {
                                    palette.fg_heading
                                } else {
                                    palette.fg_muted
                                })
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .hover(|s| {
                                    if active {
                                        s
                                    } else {
                                        s.bg(palette.hover_bg).text_color(palette.fg)
                                    }
                                })
                                .tooltip(tip(format!("Show {} settings", cat.label())))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings_category = cat;
                                    this.settings_scroll.set_offset(point(px(0.), px(0.)));
                                    cx.notify();
                                }))
                                .child(
                                    Icon::new(cat.icon())
                                        .size(px(13.))
                                        .text_color(if active {
                                            palette.accent
                                        } else {
                                            palette.fg_muted
                                        }),
                                )
                                .child(cat.label())
                        })),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h_full()
                        .overflow_hidden()
                        .child(
                            div()
                                .id("settings-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.settings_scroll)
                                .px(px(32.))
                                .py(px(20.))
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(760.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(10.))
                                        .pb(px(64.))
                                        .child(update_banner)
                                        .when(setting_rows.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .py(px(32.))
                                                    .text_sm()
                                                    .text_color(palette.fg_muted)
                                                    .child(format!(
                                                        "No settings match \"{}\".",
                                                        query.trim()
                                                    )),
                                            )
                                        })
                                        .children(setting_rows),
                                ),
                        )
                        .child(Scrollbar::vertical(&app.settings_scroll)),
                ),
        )
}

fn render_update_status_card(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let cur_ver = env!("CARGO_PKG_VERSION");
    let (status_line, cta_label, cta_primary) = match &app.update_state {
        UpdateState::Idle => (
            format!("VMD v{cur_ver} · Automatic SHA-256 verified updates from GitHub Releases"),
            "Check for Updates".to_string(),
            false,
        ),
        UpdateState::Checking { .. } => (
            "Checking GitHub Releases (ThomasRohde/vmd) for updates…".to_string(),
            "Checking…".to_string(),
            false,
        ),
        UpdateState::UpToDate { version } => (
            format!("VMD v{version} is up to date."),
            "Check Again".to_string(),
            false,
        ),
        UpdateState::Available { info } => (
            format!("New release VMD v{} is available! {}", info.version, info.notes_excerpt),
            format!("Download v{}", info.version),
            true,
        ),
        UpdateState::Downloading { info } => (
            format!("Downloading {} and verifying SHA-256 checksum…", info.installer_name),
            "Downloading…".to_string(),
            false,
        ),
        UpdateState::ReadyToInstall { info, .. } => (
            format!(
                "VMD v{} is downloaded and SHA-256 verified. Restart to upgrade silently and resume your session.",
                info.version
            ),
            format!("Restart to Update (v{})", info.version),
            true,
        ),
        UpdateState::Applying { version } => (
            format!("Applying VMD v{version} update…"),
            "Updating…".to_string(),
            false,
        ),
        UpdateState::Error { message } => (
            format!("Update check note: {message}"),
            "Retry Check".to_string(),
            false,
        ),
    };

    div()
        .w_full()
        .px(px(16.))
        .py(px(12.))
        .rounded(px(6.))
        .border_1()
        .border_color(if cta_primary {
            palette.accent
        } else {
            palette.border
        })
        .bg(palette.code_bg)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_heading)
                                .child(format!("VMD v{cur_ver}")),
                        )
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.accent_soft)
                                .text_size(px(10.))
                                .text_color(palette.accent)
                                .child(format!("Updates: {}", app.settings.update_mode.label())),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child(status_line),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_shrink_0()
                .child(
                    div()
                        .id("settings-release-notes")
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.code_header_bg)
                        .flex()
                        .items_center()
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_release_notes(cx);
                        }))
                        .child("Release Notes"),
                )
                .child(
                    div()
                        .id("settings-update-cta")
                        .h(px(28.))
                        .px(px(12.))
                        .rounded(px(4.))
                        .bg(if cta_primary {
                            palette.accent
                        } else {
                            palette.code_header_bg
                        })
                        .border_1()
                        .border_color(if cta_primary {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .text_color(if cta_primary {
                            rgb(0xffffff).into()
                        } else {
                            palette.fg
                        })
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.handle_update_action(window, cx);
                        }))
                        .child(Icon::new(IconName::RefreshCw).size(px(12.)))
                        .child(cta_label),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_setting_row(
    row_idx: usize,
    meta: &SettingMeta,
    app: &VmdApp,
    s: &VmdSettings,
    d: &VmdSettings,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let explorer_context_menu_enabled = app.explorer_context_menu_enabled;
    let (modified, control, reset_fn): (bool, AnyElement, fn(&mut VmdSettings)) = match meta.id {
        "sidecar.liveWatch" => (
            s.live_watch != d.live_watch,
            bool_toggle(
                meta.id,
                s.live_watch,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.live_watch = !s.live_watch);
                }),
            )
            .into_any_element(),
            |s| s.live_watch = VmdSettings::default().live_watch,
        ),
        "sidecar.followAgent" => (
            s.follow_agent != d.follow_agent,
            bool_toggle(
                meta.id,
                s.follow_agent,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.toggle_follow_agent(window, cx);
                }),
            )
            .into_any_element(),
            |s| s.follow_agent = VmdSettings::default().follow_agent,
        ),
        "sidecar.showDiffGutter" => (
            s.show_diff_gutter != d.show_diff_gutter,
            bool_toggle(
                meta.id,
                s.show_diff_gutter,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.show_diff_gutter = !s.show_diff_gutter);
                }),
            )
            .into_any_element(),
            |s| s.show_diff_gutter = VmdSettings::default().show_diff_gutter,
        ),
        "sidecar.singleInstance" => (
            s.single_instance != d.single_instance,
            bool_toggle(
                meta.id,
                s.single_instance,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.single_instance = !s.single_instance);
                }),
            )
            .into_any_element(),
            |s| s.single_instance = VmdSettings::default().single_instance,
        ),
        "window.alwaysOnTop" => (
            s.always_on_top != d.always_on_top,
            bool_toggle(
                meta.id,
                s.always_on_top,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.toggle_always_on_top(window, cx);
                }),
            )
            .into_any_element(),
            |s| s.always_on_top = VmdSettings::default().always_on_top,
        ),
        "workbench.colorTheme" => {
            let active = s.app_theme;
            let control = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .children(AppTheme::ALL.iter().enumerate().map(|(i, &theme)| {
                    let is_active = theme == active;
                    let [bg_hex, accent_hex, _] = theme.swatches();
                    div()
                        .id(("settings-app-theme", i))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if is_active {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .bg(if is_active {
                            palette.accent
                        } else {
                            palette.code_bg
                        })
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            rgb(0xffffff).into()
                        } else {
                            palette.fg
                        })
                        .cursor_pointer()
                        .hover(|el| {
                            if is_active {
                                el.opacity(0.92)
                            } else {
                                el.bg(palette.hover_bg)
                            }
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_app_theme(theme, window, cx);
                        }))
                        .child(
                            div()
                                .w(px(10.))
                                .h(px(10.))
                                .rounded(px(5.))
                                .bg(rgb(accent_hex))
                                .border_1()
                                .border_color(rgb(bg_hex)),
                        )
                        .child(theme.label())
                }))
                .into_any_element();
            (
                s.app_theme != d.app_theme,
                control,
                |s| {
                    let def = VmdSettings::default();
                    s.app_theme = def.app_theme;
                    s.dark_mode = def.dark_mode;
                },
            )
        }
        "viewer.fontSize" => (
            s.viewer_font_size != d.viewer_font_size,
            numeric_stepper(
                meta.id,
                format!("{} px", s.viewer_font_size),
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.viewer_font_size = s.viewer_font_size.saturating_sub(1);
                    });
                }),
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.viewer_font_size = s.viewer_font_size.saturating_add(1);
                    });
                }),
            )
            .into_any_element(),
            |s| s.viewer_font_size = VmdSettings::default().viewer_font_size,
        ),
        "viewer.codeFontSize" => (
            s.code_font_size != d.code_font_size,
            numeric_stepper(
                meta.id,
                format!("{} px", s.code_font_size),
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.code_font_size = s.code_font_size.saturating_sub(1);
                    });
                }),
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.code_font_size = s.code_font_size.saturating_add(1);
                    });
                }),
            )
            .into_any_element(),
            |s| s.code_font_size = VmdSettings::default().code_font_size,
        ),
        "viewer.maxWidth" => (
            s.reader_max_width != d.reader_max_width,
            numeric_stepper(
                meta.id,
                format!("{} px", s.reader_max_width),
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.reader_max_width = s.reader_max_width.saturating_sub(40);
                    });
                }),
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.reader_max_width = s.reader_max_width.saturating_add(40);
                    });
                }),
            )
            .into_any_element(),
            |s| s.reader_max_width = VmdSettings::default().reader_max_width,
        ),
        "viewer.lineHeight" => (
            s.line_height_pct != d.line_height_pct,
            numeric_stepper(
                meta.id,
                format!("{:.2}", s.line_height_ratio()),
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.line_height_pct = s.line_height_pct.saturating_sub(5);
                    });
                }),
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.line_height_pct = s.line_height_pct.saturating_add(5);
                    });
                }),
            )
            .into_any_element(),
            |s| s.line_height_pct = VmdSettings::default().line_height_pct,
        ),
        "workbench.breadcrumbs.enabled" => (
            s.show_breadcrumbs != d.show_breadcrumbs,
            bool_toggle(
                meta.id,
                s.show_breadcrumbs,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.show_breadcrumbs = !s.show_breadcrumbs);
                }),
            )
            .into_any_element(),
            |s| s.show_breadcrumbs = VmdSettings::default().show_breadcrumbs,
        ),
        "workbench.statusBar.visible" => (
            s.show_status_bar != d.show_status_bar,
            bool_toggle(
                meta.id,
                s.show_status_bar,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.show_status_bar = !s.show_status_bar);
                }),
            )
            .into_any_element(),
            |s| s.show_status_bar = VmdSettings::default().show_status_bar,
        ),
        "viewer.floatingToc" => (
            s.viewer_floating_toc != d.viewer_floating_toc,
            bool_toggle(
                meta.id,
                s.viewer_floating_toc,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.viewer_floating_toc = !s.viewer_floating_toc;
                    });
                }),
            )
            .into_any_element(),
            |s| s.viewer_floating_toc = VmdSettings::default().viewer_floating_toc,
        ),
        "zen.centerEditor" => (
            s.zen_center_editor != d.zen_center_editor,
            bool_toggle(
                meta.id,
                s.zen_center_editor,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.zen_center_editor = !s.zen_center_editor;
                    });
                }),
            )
            .into_any_element(),
            |s| s.zen_center_editor = VmdSettings::default().zen_center_editor,
        ),
        "files.autoSave" => (
            s.auto_save != d.auto_save,
            bool_toggle(
                meta.id,
                s.auto_save,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.toggle_auto_save(window, cx);
                }),
            )
            .into_any_element(),
            |s| s.auto_save = VmdSettings::default().auto_save,
        ),
        "files.autoSaveDelay" => (
            s.auto_save_delay_ms != d.auto_save_delay_ms,
            numeric_stepper(
                meta.id,
                format!("{} ms", s.auto_save_delay_ms),
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.auto_save_delay_ms = s.auto_save_delay_ms.saturating_sub(200);
                    });
                }),
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.auto_save_delay_ms = s.auto_save_delay_ms.saturating_add(200);
                    });
                }),
            )
            .into_any_element(),
            |s| s.auto_save_delay_ms = VmdSettings::default().auto_save_delay_ms,
        ),
        "window.restoreSession" => (
            s.restore_session != d.restore_session,
            bool_toggle(
                meta.id,
                s.restore_session,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| s.restore_session = !s.restore_session);
                }),
            )
            .into_any_element(),
            |s| s.restore_session = VmdSettings::default().restore_session,
        ),
        "files.defaultOpenMode" => (
            s.default_open_mode != d.default_open_mode,
            segmented_pills(
                meta.id,
                &[
                    (ViewMode::View, "View"),
                    (ViewMode::Split, "Split"),
                    (ViewMode::Edit, "Edit"),
                ],
                s.default_open_mode,
                palette,
                cx,
                |this, val, window, cx| {
                    this.update_settings(window, cx, |s| s.default_open_mode = val);
                },
            )
            .into_any_element(),
            |s| s.default_open_mode = VmdSettings::default().default_open_mode,
        ),
        "editor.wordWrap" => (
            s.editor_word_wrap != d.editor_word_wrap,
            bool_toggle(
                meta.id,
                s.editor_word_wrap,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.editor_word_wrap = !s.editor_word_wrap;
                    });
                }),
            )
            .into_any_element(),
            |s| s.editor_word_wrap = VmdSettings::default().editor_word_wrap,
        ),
        "editor.lineNumbers" => (
            s.editor_line_numbers != d.editor_line_numbers,
            bool_toggle(
                meta.id,
                s.editor_line_numbers,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.editor_line_numbers = !s.editor_line_numbers;
                    });
                }),
            )
            .into_any_element(),
            |s| s.editor_line_numbers = VmdSettings::default().editor_line_numbers,
        ),
        "editor.renderWhitespace" => (
            s.editor_show_whitespaces != d.editor_show_whitespaces,
            bool_toggle(
                meta.id,
                s.editor_show_whitespaces,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.editor_show_whitespaces = !s.editor_show_whitespaces;
                    });
                }),
            )
            .into_any_element(),
            |s| s.editor_show_whitespaces = VmdSettings::default().editor_show_whitespaces,
        ),
        "editor.syncSplitScroll" => (
            s.sync_split_scroll != d.sync_split_scroll,
            bool_toggle(
                meta.id,
                s.sync_split_scroll,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.sync_split_scroll = !s.sync_split_scroll;
                    });
                }),
            )
            .into_any_element(),
            |s| s.sync_split_scroll = VmdSettings::default().sync_split_scroll,
        ),
        "editor.doubleClickToEdit" => (
            s.double_click_to_edit != d.double_click_to_edit,
            bool_toggle(
                meta.id,
                s.double_click_to_edit,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.double_click_to_edit = !s.double_click_to_edit;
                    });
                }),
            )
            .into_any_element(),
            |s| s.double_click_to_edit = VmdSettings::default().double_click_to_edit,
        ),
        "editor.pasteImageObsidianEmbed" => (
            s.editor_paste_obsidian_embed != d.editor_paste_obsidian_embed,
            bool_toggle(
                meta.id,
                s.editor_paste_obsidian_embed,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.editor_paste_obsidian_embed = !s.editor_paste_obsidian_embed;
                    });
                }),
            )
            .into_any_element(),
            |s| {
                s.editor_paste_obsidian_embed =
                    VmdSettings::default().editor_paste_obsidian_embed
            },
        ),
        "editor.assetsFolder" => (
            s.editor_assets_folder != d.editor_assets_folder,
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .children(["assets", "images", "attachments"].into_iter().enumerate().map(|(fi, folder)| {
                    let active = s.editor_assets_folder.eq_ignore_ascii_case(folder);
                    div()
                        .id(("settings-assets-folder", fi))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if active {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .bg(if active {
                            palette.accent_soft
                        } else {
                            palette.code_bg
                        })
                        .text_xs()
                        .text_color(if active {
                            palette.accent
                        } else {
                            palette.fg_muted
                        })
                        .cursor_pointer()
                        .hover(|st| st.bg(palette.hover_bg))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.update_settings(window, cx, |st| {
                                st.editor_assets_folder = folder.to_string();
                            });
                        }))
                        .child(folder)
                }))
                .into_any_element(),
            |s| s.editor_assets_folder = VmdSettings::default().editor_assets_folder,
        ),
        "editor.smartPasteHtml" => (
            s.smart_paste_html != d.smart_paste_html,
            bool_toggle(
                meta.id,
                s.smart_paste_html,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.smart_paste_html = !s.smart_paste_html;
                    });
                }),
            )
            .into_any_element(),
            |s| s.smart_paste_html = VmdSettings::default().smart_paste_html,
        ),
        "writing.spellCheck" => (
            s.writing_spell_check != d.writing_spell_check,
            bool_toggle(
                meta.id,
                s.writing_spell_check,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.writing_spell_check = !s.writing_spell_check;
                    });
                }),
            )
            .into_any_element(),
            |s| s.writing_spell_check = VmdSettings::default().writing_spell_check,
        ),
        "writing.grammarCheck" => (
            s.writing_grammar_check != d.writing_grammar_check,
            bool_toggle(
                meta.id,
                s.writing_grammar_check,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.writing_grammar_check = !s.writing_grammar_check;
                    });
                }),
            )
            .into_any_element(),
            |s| s.writing_grammar_check = VmdSettings::default().writing_grammar_check,
        ),
        "writing.showSquigglies" => (
            s.writing_show_squigglies != d.writing_show_squigglies,
            bool_toggle(
                meta.id,
                s.writing_show_squigglies,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.writing_show_squigglies = !s.writing_show_squigglies;
                    });
                }),
            )
            .into_any_element(),
            |s| s.writing_show_squigglies = VmdSettings::default().writing_show_squigglies,
        ),
        "writing.engine" => (
            s.writing_engine != d.writing_engine,
            segmented_pills(
                meta.id,
                &[
                    (WritingEngine::Harper, WritingEngine::Harper.label()),
                    (
                        WritingEngine::LanguageTool,
                        WritingEngine::LanguageTool.label(),
                    ),
                ],
                s.writing_engine,
                palette,
                cx,
                |this, val, window, cx| {
                    this.update_settings(window, cx, |s| s.writing_engine = val);
                },
            )
            .into_any_element(),
            |s| s.writing_engine = VmdSettings::default().writing_engine,
        ),
        "writing.dialect" => (
            s.writing_dialect != d.writing_dialect,
            segmented_pills(
                meta.id,
                &[
                    (WritingDialect::American, "US"),
                    (WritingDialect::British, "UK"),
                    (WritingDialect::Canadian, "CA"),
                    (WritingDialect::Australian, "AU"),
                    (WritingDialect::Indian, "IN"),
                ],
                s.writing_dialect,
                palette,
                cx,
                |this, val, window, cx| {
                    this.update_settings(window, cx, |s| s.writing_dialect = val);
                },
            )
            .into_any_element(),
            |s| s.writing_dialect = VmdSettings::default().writing_dialect,
        ),
        "writing.languageToolLanguage" => {
            let current_lang = s.writing_languagetool_language.clone();
            (
                current_lang != d.writing_languagetool_language,
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .children(LANGUAGETOOL_LANGUAGES.iter().enumerate().map(|(i, &(code, label))| {
                        let active = current_lang.eq_ignore_ascii_case(code);
                        let code_str = code.to_string();
                        div()
                            .id(("lt-lang-pill", i))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if active { palette.accent } else { palette.border })
                            .bg(if active {
                                palette.accent_soft
                            } else {
                                palette.code_bg
                            })
                            .text_xs()
                            .text_color(if active {
                                palette.accent
                            } else {
                                palette.fg
                            })
                            .cursor_pointer()
                            .hover(|st| st.border_color(palette.accent))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let c = code_str.clone();
                                this.update_settings(window, cx, move |s| {
                                    s.writing_languagetool_language = c;
                                });
                            }))
                            .child(label)
                    }))
                    .into_any_element(),
                |s| {
                    s.writing_languagetool_language =
                        VmdSettings::default().writing_languagetool_language
                },
            )
        }
        "writing.languageToolUrl" => {
            let cur_url = s.writing_languagetool_url.clone();
            let presets = [
                (DEFAULT_LANGUAGETOOL_URL, "Local (localhost:8081)"),
                ("https://api.languagetool.org", "Public API"),
            ];
            let control: AnyElement = if app.languagetool_url_editing
                && let Some(input) = &app.languagetool_url_input
            {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().w(px(300.)).child(Input::new(input)))
                    .child(
                        div()
                            .id("lt-url-save")
                            .px(px(9.))
                            .py(px(5.))
                            .rounded(px(4.))
                            .bg(palette.accent)
                            .text_color(rgb(0xffffff))
                            .text_xs()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.commit_languagetool_url(window, cx);
                            }))
                            .child("Save"),
                    )
                    .child(
                        div()
                            .id("lt-url-cancel")
                            .px(px(8.))
                            .py(px(5.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(palette.border)
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_languagetool_url_edit(window, cx);
                            }))
                            .child("Cancel"),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .children(presets.iter().enumerate().map(|(i, &(url, label))| {
                        let active = cur_url.trim_end_matches('/').eq_ignore_ascii_case(url);
                        let u = url.to_string();
                        div()
                            .id(("lt-url-preset", i))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if active { palette.accent } else { palette.border })
                            .bg(if active {
                                palette.accent_soft
                            } else {
                                palette.code_bg
                            })
                            .text_xs()
                            .text_color(if active {
                                palette.accent
                            } else {
                                palette.fg
                            })
                            .cursor_pointer()
                            .hover(|st| st.border_color(palette.accent))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let target = u.clone();
                                this.update_settings(window, cx, move |s| {
                                    s.writing_languagetool_url = target;
                                });
                            }))
                            .child(label)
                    }))
                    .child(
                        div()
                            .id("lt-url-custom-btn")
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.code_bg)
                            .text_xs()
                            .text_color(palette.fg)
                            .cursor_pointer()
                            .hover(|st| st.border_color(palette.accent))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_languagetool_url_edit(window, cx);
                            }))
                            .child("Custom URL…"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(palette.fg_muted)
                            .child(cur_url.clone()),
                    )
                    .into_any_element()
            };
            (
                cur_url != d.writing_languagetool_url,
                control,
                |s| {
                    s.writing_languagetool_url = VmdSettings::default().writing_languagetool_url
                },
            )
        }
        "mermaid.themePreset" => {
            let opts: Vec<(MermaidPreset, &'static str)> = MermaidPreset::ALL
                .iter()
                .map(|p| (*p, p.label()))
                .collect();
            (
                s.mermaid_preset != d.mermaid_preset,
                segmented_pills(
                    meta.id,
                    &opts,
                    s.mermaid_preset,
                    palette,
                    cx,
                    |this, val, window, cx| {
                        this.update_settings(window, cx, |s| s.mermaid_preset = val);
                    },
                )
                .into_any_element(),
                |s| s.mermaid_preset = VmdSettings::default().mermaid_preset,
            )
        }
        "mermaid.renderScale" => (
            s.mermaid_scale_tenths != d.mermaid_scale_tenths,
            segmented_pills(
                meta.id,
                &[(10u16, "1.0x"), (15, "1.5x"), (20, "2.0x"), (30, "3.0x")],
                s.mermaid_scale_tenths,
                palette,
                cx,
                |this, val, window, cx| {
                    this.update_settings(window, cx, |s| s.mermaid_scale_tenths = val);
                },
            )
            .into_any_element(),
            |s| s.mermaid_scale_tenths = VmdSettings::default().mermaid_scale_tenths,
        ),
        "markdown.frontmatterExpanded" => (
            s.frontmatter_expanded != d.frontmatter_expanded,
            bool_toggle(
                meta.id,
                s.frontmatter_expanded,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.frontmatter_expanded = !s.frontmatter_expanded;
                    });
                }),
            )
            .into_any_element(),
            |s| s.frontmatter_expanded = VmdSettings::default().frontmatter_expanded,
        ),
        "markdown.clickableTaskLists" => (
            s.clickable_task_lists != d.clickable_task_lists,
            bool_toggle(
                meta.id,
                s.clickable_task_lists,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.clickable_task_lists = !s.clickable_task_lists;
                    });
                }),
            )
            .into_any_element(),
            |s| s.clickable_task_lists = VmdSettings::default().clickable_task_lists,
        ),
        "dialects.latexMath" => (
            s.dialect_latex_math != d.dialect_latex_math,
            bool_toggle(
                meta.id,
                s.dialect_latex_math,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_latex_math = !s.dialect_latex_math;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_latex_math = VmdSettings::default().dialect_latex_math,
        ),
        "dialects.graphvizDot" => (
            s.dialect_graphviz_dot != d.dialect_graphviz_dot,
            bool_toggle(
                meta.id,
                s.dialect_graphviz_dot,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_graphviz_dot = !s.dialect_graphviz_dot;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_graphviz_dot = VmdSettings::default().dialect_graphviz_dot,
        ),
        "dialects.obsidianWikilinks" => (
            s.dialect_obsidian_wikilinks != d.dialect_obsidian_wikilinks,
            bool_toggle(
                meta.id,
                s.dialect_obsidian_wikilinks,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_obsidian_wikilinks = !s.dialect_obsidian_wikilinks;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_obsidian_wikilinks = VmdSettings::default().dialect_obsidian_wikilinks,
        ),
        "dialects.obsidianCallouts" => (
            s.dialect_obsidian_callouts != d.dialect_obsidian_callouts,
            bool_toggle(
                meta.id,
                s.dialect_obsidian_callouts,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_obsidian_callouts = !s.dialect_obsidian_callouts;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_obsidian_callouts = VmdSettings::default().dialect_obsidian_callouts,
        ),
        "dialects.okf" => (
            s.dialect_okf != d.dialect_okf,
            bool_toggle(
                meta.id,
                s.dialect_okf,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_okf = !s.dialect_okf;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_okf = VmdSettings::default().dialect_okf,
        ),
        "dialects.externalPlugins" => (
            s.dialect_external_plugins != d.dialect_external_plugins,
            bool_toggle(
                meta.id,
                s.dialect_external_plugins,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.dialect_external_plugins = !s.dialect_external_plugins;
                    });
                }),
            )
            .into_any_element(),
            |s| s.dialect_external_plugins = VmdSettings::default().dialect_external_plugins,
        ),
        "update.mode" => {
            let opts: Vec<(UpdateMode, &'static str)> =
                UpdateMode::ALL.iter().map(|m| (*m, m.label())).collect();
            (
                s.update_mode != d.update_mode,
                segmented_pills(
                    meta.id,
                    &opts,
                    s.update_mode,
                    palette,
                    cx,
                    |this, val, window, cx| {
                        this.update_settings(window, cx, |s| s.update_mode = val);
                    },
                )
                .into_any_element(),
                |s| s.update_mode = VmdSettings::default().update_mode,
            )
        }
        "update.includePrereleases" => (
            s.update_include_prereleases != d.update_include_prereleases,
            bool_toggle(
                meta.id,
                s.update_include_prereleases,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.update_include_prereleases = !s.update_include_prereleases;
                    });
                }),
            )
            .into_any_element(),
            |s| s.update_include_prereleases = VmdSettings::default().update_include_prereleases,
        ),
        "window.escMinimizesToTray" => (
            s.esc_minimizes_to_tray != d.esc_minimizes_to_tray,
            bool_toggle(
                meta.id,
                s.esc_minimizes_to_tray,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.esc_minimizes_to_tray = !s.esc_minimizes_to_tray;
                    });
                }),
            )
            .into_any_element(),
            |s| s.esc_minimizes_to_tray = VmdSettings::default().esc_minimizes_to_tray,
        ),
        "window.globalShortcut" => {
            let current_val = s.global_shortcut.clone();
            let is_preset = crate::tray::GLOBAL_HOTKEY_PRESETS
                .iter()
                .any(|(val, _)| val.eq_ignore_ascii_case(&current_val));
            let err_msg = app.global_shortcut_error.clone();
            let control = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(crate::tray::GLOBAL_HOTKEY_PRESETS.iter().enumerate().map(
                            |(idx, (val, label))| {
                                let active = current_val.eq_ignore_ascii_case(val);
                                let next_val = (*val).to_string();
                                div()
                                    .id(("global-hotkey-preset", idx))
                                    .px(px(10.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(if active {
                                        palette.accent
                                    } else {
                                        palette.border
                                    })
                                    .bg(if active {
                                        palette.accent
                                    } else {
                                        palette.code_bg
                                    })
                                    .text_xs()
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        rgb(0xffffff).into()
                                    } else {
                                        palette.fg
                                    })
                                    .cursor_pointer()
                                    .hover(|el| {
                                        if active {
                                            el.opacity(0.92)
                                        } else {
                                            el.bg(palette.hover_bg)
                                        }
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.global_shortcut_editing = false;
                                        this.global_shortcut_input = None;
                                        this.update_settings(window, cx, |s| {
                                            s.global_shortcut = next_val.clone();
                                        });
                                    }))
                                    .child(*label)
                            },
                        ))
                        .child(
                            div()
                                .id("global-hotkey-custom-btn")
                                .px(px(10.))
                                .py(px(4.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if !is_preset && !current_val.is_empty() {
                                    palette.accent
                                } else {
                                    palette.border
                                })
                                .bg(if !is_preset && !current_val.is_empty() {
                                    palette.accent
                                } else {
                                    palette.code_bg
                                })
                                .text_xs()
                                .font_weight(if !is_preset && !current_val.is_empty() {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if !is_preset && !current_val.is_empty() {
                                    rgb(0xffffff).into()
                                } else {
                                    palette.fg_muted
                                })
                                .cursor_pointer()
                                .hover(|el| {
                                    if !is_preset && !current_val.is_empty() {
                                        el.opacity(0.92)
                                    } else {
                                        el.bg(palette.hover_bg).text_color(palette.fg)
                                    }
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_custom_global_shortcut(window, cx);
                                }))
                                .child(if !is_preset && !current_val.is_empty() {
                                    format!("Custom: {current_val}")
                                } else {
                                    "Custom…".to_string()
                                }),
                        ),
                )
                .when(app.global_shortcut_editing, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .max_w(px(420.))
                            .when_some(app.global_shortcut_input.as_ref(), |row, inp| {
                                row.child(div().flex_1().min_w_0().child(Input::new(inp)))
                            })
                            .child(
                                div()
                                    .id("global-hotkey-apply")
                                    .px(px(10.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .bg(palette.accent)
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.9))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_custom_global_shortcut(window, cx);
                                    }))
                                    .child("Apply"),
                            )
                            .child(
                                div()
                                    .id("global-hotkey-cancel")
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .text_xs()
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_custom_global_shortcut(window, cx);
                                    }))
                                    .child("Cancel"),
                            ),
                    )
                })
                .when_some(err_msg, |el, msg| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(palette.danger)
                            .child(msg),
                    )
                })
                .into_any_element();
            (
                s.global_shortcut != d.global_shortcut,
                control,
                |s| s.global_shortcut = VmdSettings::default().global_shortcut,
            )
        }
        "system.explorerContextMenu" => (
            false,
            bool_toggle(
                meta.id,
                explorer_context_menu_enabled,
                palette,
                cx.listener(|this, _, _window, cx| {
                    this.toggle_explorer_context_menu(cx);
                }),
            )
            .into_any_element(),
            |_| {},
        ),
        _ => (
            s.explorer_markdown_only != d.explorer_markdown_only,
            bool_toggle(
                meta.id,
                s.explorer_markdown_only,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.update_settings(window, cx, |s| {
                        s.explorer_markdown_only = !s.explorer_markdown_only;
                    });
                }),
            )
            .into_any_element(),
            |s| s.explorer_markdown_only = VmdSettings::default().explorer_markdown_only,
        ),
    };

    div()
        .w_full()
        .pl(px(14.))
        .pr(px(14.))
        .py(px(12.))
        .rounded(px(5.))
        .border_l_2()
        .border_color(if modified {
            palette.accent
        } else {
            transparent_black()
        })
        .hover(|el| el.bg(palette.hover_bg))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .flex_wrap()
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .child(format!("{}:", meta.prefix)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_heading)
                                .child(meta.title),
                        )
                        .child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.inline_code_bg)
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .child(meta.id),
                        ),
                )
                .when(modified, |el| {
                    el.child(
                        div()
                            .id(("reset-setting", row_idx))
                            .p(px(4.))
                            .rounded(px(4.))
                            .text_color(palette.fg_muted)
                            .cursor_pointer()
                            .tooltip(tip("Reset setting to default"))
                            .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.update_settings(window, cx, reset_fn);
                            }))
                            .child(Icon::new(IconName::RotateCw).size(px(12.))),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette.fg_muted)
                .child(meta.description),
        )
        .child(div().pt(px(2.)).flex().items_center().child(control))
}

fn bool_toggle(
    id: &'static str,
    enabled: bool,
    palette: &VmdPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("toggle-{id}")))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .size(px(18.))
                .rounded(px(4.))
                .border_1()
                .border_color(if enabled {
                    palette.accent
                } else {
                    palette.border
                })
                .bg(if enabled {
                    palette.accent
                } else {
                    palette.code_bg
                })
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(px(12.))
                            .text_color(rgb(0xffffff)),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(if enabled {
                    palette.fg
                } else {
                    palette.fg_muted
                })
                .child(if enabled { "Enabled" } else { "Disabled" }),
        )
}

fn segmented_pills<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    current: T,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
    on_select: fn(&mut VmdApp, T, &mut Window, &mut Context<VmdApp>),
) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(4.))
        .p(px(3.))
        .rounded(px(5.))
        .bg(palette.code_bg)
        .border_1()
        .border_color(palette.border_subtle)
        .children(options.iter().enumerate().map(|(i, &(val, label))| {
            let active = val == current;
            div()
                .id((id, i))
                .h(px(24.))
                .px(px(10.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .text_xs()
                .cursor_pointer()
                .bg(if active {
                    palette.accent
                } else {
                    transparent_black()
                })
                .text_color(if active {
                    rgb(0xffffff).into()
                } else {
                    palette.fg_muted
                })
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .hover(|s| {
                    if active {
                        s
                    } else {
                        s.bg(palette.hover_bg).text_color(palette.fg)
                    }
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_select(this, val, window, cx);
                }))
                .child(label)
        }))
}

fn numeric_stepper(
    id: &'static str,
    value_label: String,
    palette: &VmdPalette,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .rounded(px(5.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.code_bg)
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("dec-{id}")))
                .w(px(28.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(palette.fg)
                .hover(|s| s.bg(palette.hover_bg))
                .on_click(on_dec)
                .child(Icon::new(IconName::Minus).size(px(12.))),
        )
        .child(
            div()
                .min_w(px(74.))
                .h(px(26.))
                .px(px(10.))
                .border_x_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg_heading)
                .child(value_label),
        )
        .child(
            div()
                .id(SharedString::from(format!("inc-{id}")))
                .w(px(28.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(palette.fg)
                .hover(|s| s.bg(palette.hover_bg))
                .on_click(on_inc)
                .child(Icon::new(IconName::Plus).size(px(12.))),
        )
}

fn count_modified(s: &VmdSettings, d: &VmdSettings) -> usize {
    [
        s.live_watch != d.live_watch,
        s.follow_agent != d.follow_agent,
        s.show_diff_gutter != d.show_diff_gutter,
        s.single_instance != d.single_instance,
        s.always_on_top != d.always_on_top,
        s.app_theme != d.app_theme,
        s.viewer_font_size != d.viewer_font_size,
        s.code_font_size != d.code_font_size,
        s.reader_max_width != d.reader_max_width,
        s.line_height_pct != d.line_height_pct,
        s.show_breadcrumbs != d.show_breadcrumbs,
        s.show_status_bar != d.show_status_bar,
        s.viewer_floating_toc != d.viewer_floating_toc,
        s.zen_center_editor != d.zen_center_editor,
        s.auto_save != d.auto_save,
        s.auto_save_delay_ms != d.auto_save_delay_ms,
        s.restore_session != d.restore_session,
        s.default_open_mode != d.default_open_mode,
        s.editor_word_wrap != d.editor_word_wrap,
        s.editor_line_numbers != d.editor_line_numbers,
        s.editor_show_whitespaces != d.editor_show_whitespaces,
        s.sync_split_scroll != d.sync_split_scroll,
        s.double_click_to_edit != d.double_click_to_edit,
        s.editor_paste_obsidian_embed != d.editor_paste_obsidian_embed,
        s.editor_assets_folder != d.editor_assets_folder,
        s.smart_paste_html != d.smart_paste_html,
        s.mermaid_preset != d.mermaid_preset,
        s.mermaid_scale_tenths != d.mermaid_scale_tenths,
        s.frontmatter_expanded != d.frontmatter_expanded,
        s.clickable_task_lists != d.clickable_task_lists,
        s.dialect_latex_math != d.dialect_latex_math,
        s.dialect_graphviz_dot != d.dialect_graphviz_dot,
        s.dialect_obsidian_wikilinks != d.dialect_obsidian_wikilinks,
        s.dialect_obsidian_callouts != d.dialect_obsidian_callouts,
        s.dialect_okf != d.dialect_okf,
        s.dialect_external_plugins != d.dialect_external_plugins,
        s.update_mode != d.update_mode,
        s.update_include_prereleases != d.update_include_prereleases,
        s.esc_minimizes_to_tray != d.esc_minimizes_to_tray,
        s.global_shortcut != d.global_shortcut,
        s.explorer_markdown_only != d.explorer_markdown_only,
    ]
    .into_iter()
    .filter(|&changed| changed)
    .count()
}
