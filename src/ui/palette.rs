use std::path::PathBuf;

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{SidebarTab, VmdApp};
use crate::state::ViewMode;
use crate::ui::VmdPalette;
use crate::workspace::{byte_offset_to_line, relative_display};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    QuickOpen,
    Commands,
    Templates,
}

#[derive(Debug, Clone)]
pub enum PaletteActionKind {
    OpenFile(PathBuf),
    JumpToBlock(usize),
    SetMode(ViewMode),
    ToggleZenMode,
    ToggleSlideMode,
    ToggleFloatingToc,
    ToggleSyncSplitScroll,
    ExportHtml,
    ExportPdf,
    CopyRichHtml,
    PrintDocument,
    ToggleDiffView,
    OpenToSide,
    CloseSidePane,
    SwapPanes,
    ToggleDualSyncScroll,
    FormatTable,
    InsertTable,
    ToggleHealthDashboard,
    OpenWorkspaceReplace,
    SmartPasteHtml,
    ToggleWritingSquigglies,
    ToggleWritingPopover,
    ToggleSpellCheck,
    ToggleGrammarCheck,
    CheckWritingNow,
    ToggleFollowAgent,
    ToggleAlwaysOnTop,
    ToggleTheme,
    OpenThemePicker,
    ToggleShortcutsHelp,
    ToggleProperties,
    ToggleAutoSave,
    ToggleSidebar(SidebarTab),
    CopyAgentContext,
    CopyReviewPrompt,
    CopyMcpConfig,
    ValidateDoc,
    ClearDiffMarkers,
    NextChange,
    OpenFind,
    OpenSettings,
    OpenSettingsJson,
    PromptOpenFile,
    PromptOpenFolder,
    NewTab,
    ReloadTab,
    ClearRecentFiles,
    ClearRecentFolders,
    NavBack,
    NavForward,
    ToggleBookmark,
    PasteClipboardImage,
    OpenDailyNote,
    OpenTemplatePicker,
    InsertTemplateFile(PathBuf),
    CreateStarterTemplate,
    AddFrontmatterProperty,
    ToggleGraphView,
    OpenShowcase,
    CheckForUpdates,
    OpenReleaseNotes,
    MinimizeToTray,
}

#[derive(Clone)]
pub struct PaletteItem {
    pub icon: IconName,
    pub title: String,
    pub detail: Option<String>,
    pub shortcut: Option<&'static str>,
    pub action: PaletteActionKind,
}

pub fn build_palette_items(app: &VmdApp, cx: &App) -> Vec<PaletteItem> {
    let raw_query = app
        .palette_input
        .as_ref()
        .map(|i| i.read(cx).value().to_string())
        .unwrap_or_default();
    let trimmed = raw_query.trim();

    let base_mode = app.palette_mode.unwrap_or(PaletteMode::QuickOpen);
    if base_mode == PaletteMode::Templates {
        return build_template_items(app, trimmed);
    }
    if let Some(heading_q) = trimmed.strip_prefix('@') {
        return build_heading_items(app, heading_q.trim());
    }
    if base_mode == PaletteMode::Commands || trimmed.starts_with('>') {
        let cmd_q = trimmed.strip_prefix('>').unwrap_or(trimmed).trim();
        return build_command_items(app, cmd_q);
    }

    build_file_items(app, trimmed)
}

fn build_template_items(app: &VmdApp, query: &str) -> Vec<PaletteItem> {
    let Some(root) = app.default_vault_dir() else {
        return Vec::new();
    };
    let templates = crate::vault_ops::list_vault_templates(&root, &app.settings.templates_folder);
    let mut items: Vec<PaletteItem> = Vec::new();
    for path in templates {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        if fuzzy_matches(&name, query).is_none() {
            continue;
        }
        items.push(PaletteItem {
            icon: IconName::FileText,
            title: name,
            detail: Some(format!(
                "Insert from {}/ (expands {{{{date}}}}, {{{{time}}}}, {{{{title}}}}, {{{{weekday}}}})",
                app.settings.templates_folder
            )),
            shortcut: None,
            action: PaletteActionKind::InsertTemplateFile(path),
        });
    }
    if items.is_empty() {
        items.push(PaletteItem {
            icon: IconName::Plus,
            title: format!(
                "Create starter {}/Daily.md template",
                app.settings.templates_folder
            ),
            detail: Some("Creates a Daily Note template with {{date}} and {{weekday}} variables".to_string()),
            shortcut: None,
            action: PaletteActionKind::CreateStarterTemplate,
        });
    }
    items
}

fn fuzzy_matches(haystack: &str, query: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let h_low = haystack.to_ascii_lowercase();
    let q_low = query.to_ascii_lowercase();

    if h_low == q_low {
        return Some(1000);
    }
    if h_low.starts_with(&q_low) {
        return Some(750);
    }
    if let Some(pos) = h_low.find(&q_low) {
        return Some(500 - (pos as i32).min(200));
    }

    // Subsequence match across words
    let terms: Vec<&str> = q_low.split_whitespace().collect();
    if terms.len() > 1 && terms.iter().all(|t| h_low.contains(t)) {
        return Some(350);
    }

    let mut h_chars = h_low.chars();
    let mut matched = 0i32;
    for qc in q_low.chars().filter(|c| !c.is_whitespace()) {
        if h_chars.any(|hc| hc == qc) {
            matched += 10;
        } else {
            return None;
        }
    }
    Some(matched)
}

fn build_heading_items(app: &VmdApp, query: &str) -> Vec<PaletteItem> {
    let Some(tab) = app.active_tab() else {
        return Vec::new();
    };
    let mut scored: Vec<(i32, PaletteItem)> = tab
        .parsed
        .headings
        .iter()
        .filter_map(|h| {
            let score = fuzzy_matches(&h.text, query)?;
            let line = byte_offset_to_line(&tab.content, h.source_range.start);
            Some((
                score,
                PaletteItem {
                    icon: IconName::BookOpen,
                    title: format!("{}  {}", "#".repeat(h.level as usize), h.text),
                    detail: Some(format!("Line {line}")),
                    shortcut: None,
                    action: PaletteActionKind::JumpToBlock(h.block_index),
                },
            ))
        })
        .collect();
    if !query.is_empty() {
        scored.sort_by(|a, b| b.0.cmp(&a.0));
    }
    scored.into_iter().map(|(_, item)| item).collect()
}

fn build_file_items(app: &VmdApp, query: &str) -> Vec<PaletteItem> {
    let root = app.explorer.root.as_deref();
    let mut seen = Vec::<PathBuf>::new();
    let mut scored = Vec::<(i32, PaletteItem)>::new();

    // 1. Open tabs first, then recent files, then workspace files
    let candidates = app
        .tabs
        .iter()
        .filter_map(|t| t.path.clone().map(|p| (p, true)))
        .chain(app.history.recent_files.iter().cloned().map(|p| (p, false)))
        .chain(
            app.palette_workspace_files
                .iter()
                .cloned()
                .map(|p| (p, false)),
        );

    for (path, is_open) in candidates {
        if seen.iter().any(|s| crate::state::paths_equal(s, &path)) {
            continue;
        }
        seen.push(path.clone());

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let rel = relative_display(&path, root);
        let combined = format!("{file_name} {rel}");

        let Some(mut score) = fuzzy_matches(&combined, query) else {
            continue;
        };
        if let Some(name_bonus) = fuzzy_matches(&file_name, query) {
            score += name_bonus;
        }
        if is_open {
            score += 120;
        }

        scored.push((
            score,
            PaletteItem {
                icon: IconName::FileText,
                title: file_name,
                detail: Some(if is_open {
                    format!("open · {rel}")
                } else {
                    rel
                }),
                shortcut: None,
                action: PaletteActionKind::OpenFile(path),
            },
        ));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(40).map(|(_, it)| it).collect()
}

fn build_command_items(app: &VmdApp, query: &str) -> Vec<PaletteItem> {
    let all_commands = vec![
        PaletteItem {
            icon: IconName::Copy,
            title: "Agent: Copy Active Document as @Context".to_string(),
            detail: Some("Copy path, token budget & Markdown for Claude / Antigravity / Cursor".to_string()),
            shortcut: Some("Ctrl+Shift+C"),
            action: PaletteActionKind::CopyAgentContext,
        },
        PaletteItem {
            icon: IconName::Copy,
            title: "Agent: Copy Human Review Comments as Prompt".to_string(),
            detail: Some(format!(
                "{} open review comment(s) queued",
                app.reviews.open_comments(None).len()
            )),
            shortcut: Some("Ctrl+Shift+R"),
            action: PaletteActionKind::CopyReviewPrompt,
        },
        PaletteItem {
            icon: IconName::Network,
            title: "MCP: Copy VMD MCP Server JSON Config".to_string(),
            detail: Some("Ready-to-paste stdio MCP config (`vmd mcp`)".to_string()),
            shortcut: None,
            action: PaletteActionKind::CopyMcpConfig,
        },
        PaletteItem {
            icon: IconName::Eye,
            title: if app.follow_agent {
                "Sidecar: Disable Follow Agent Auto-Scroll".to_string()
            } else {
                "Sidecar: Enable Follow Agent Auto-Scroll".to_string()
            },
            detail: Some("Auto-scroll viewer to blocks written externally by AI agents".to_string()),
            shortcut: Some("Ctrl+Shift+L"),
            action: PaletteActionKind::ToggleFollowAgent,
        },
        PaletteItem {
            icon: IconName::ExternalLink,
            title: if app.always_on_top {
                "Sidecar: Unpin Window (Disable Always-on-Top)".to_string()
            } else {
                "Sidecar: Pin Window Always-on-Top".to_string()
            },
            detail: Some("Float VMD above IDE or terminal while collaborating".to_string()),
            shortcut: Some("Ctrl+Shift+A"),
            action: PaletteActionKind::ToggleAlwaysOnTop,
        },
        PaletteItem {
            icon: IconName::ChevronDown,
            title: "Sidecar: Jump to Next External Agent Change".to_string(),
            detail: Some("Cycle through blocks modified on disk".to_string()),
            shortcut: Some("Alt+Down"),
            action: PaletteActionKind::NextChange,
        },
        PaletteItem {
            icon: IconName::Close,
            title: "Sidecar: Clear External Diff Gutter Markers".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ClearDiffMarkers,
        },
        PaletteItem {
            icon: IconName::Check,
            title: if app.settings.writing_show_squigglies {
                "Writing: Hide Spell & Grammar Squiggly Underlines".to_string()
            } else {
                "Writing: Show Spell & Grammar Squiggly Underlines".to_string()
            },
            detail: Some(
                "Toggle red/amber/blue wavy underlines in Editor and View mode".to_string(),
            ),
            shortcut: Some("Ctrl+Alt+S"),
            action: PaletteActionKind::ToggleWritingSquigglies,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "Writing: Open Spelling & Grammar Suggestions".to_string(),
            detail: Some(
                "Inspect issues, apply 1-click fixes, or add words to your personal dictionary"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+G"),
            action: PaletteActionKind::ToggleWritingPopover,
        },
        PaletteItem {
            icon: IconName::Check,
            title: if app.settings.writing_spell_check {
                "Writing: Disable Spell Checking".to_string()
            } else {
                "Writing: Enable Spell Checking".to_string()
            },
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ToggleSpellCheck,
        },
        PaletteItem {
            icon: IconName::Check,
            title: if app.settings.writing_grammar_check {
                "Writing: Disable Grammar & Style Checking".to_string()
            } else {
                "Writing: Enable Grammar & Style Checking".to_string()
            },
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ToggleGrammarCheck,
        },
        PaletteItem {
            icon: IconName::RefreshCw,
            title: "Writing: Re-check Document Spelling & Grammar Now".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::CheckWritingNow,
        },
        PaletteItem {
            icon: IconName::CircleCheck,
            title: "Markdown: Validate Links, Anchors & Mermaid Diagrams".to_string(),
            detail: Some("Pure-Rust Mermaid syntax & relative link verification".to_string()),
            shortcut: None,
            action: PaletteActionKind::ValidateDoc,
        },
        PaletteItem {
            icon: IconName::Search,
            title: "View: Find in Current Document".to_string(),
            detail: None,
            shortcut: Some("Ctrl+F"),
            action: PaletteActionKind::OpenFind,
        },
        PaletteItem {
            icon: IconName::Search,
            title: "Search: Find Across Workspace Markdown Files".to_string(),
            detail: Some("Heading-scoped search with H1 › H2 › H3 breadcrumbs".to_string()),
            shortcut: Some("Ctrl+Shift+F"),
            action: PaletteActionKind::ToggleSidebar(SidebarTab::Search),
        },
        PaletteItem {
            icon: IconName::CircleCheck,
            title: "View: Toggle Tasks & Human Review Panel".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ToggleSidebar(SidebarTab::TasksAndReview),
        },
        PaletteItem {
            icon: IconName::BookOpen,
            title: "View: Toggle Document Outline (Table of Contents)".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ToggleSidebar(SidebarTab::Outline),
        },
        PaletteItem {
            icon: IconName::Folder,
            title: "View: Toggle File Explorer Sidebar".to_string(),
            detail: None,
            shortcut: Some("Ctrl+B"),
            action: PaletteActionKind::ToggleSidebar(SidebarTab::Explorer),
        },
        PaletteItem {
            icon: if app.zen_mode {
                IconName::Minimize
            } else {
                IconName::Maximize
            },
            title: if app.zen_mode {
                "View: Exit Distraction-Free Full Screen (Zen Mode)".to_string()
            } else {
                "View: Enter Distraction-Free Full Screen (Zen Mode)".to_string()
            },
            detail: Some(
                "Hide all window chrome to read or edit in centered borderless full screen (Esc or F11 to exit)"
                    .to_string(),
            ),
            shortcut: Some("F11"),
            action: PaletteActionKind::ToggleZenMode,
        },
        PaletteItem {
            icon: IconName::LayoutDashboard,
            title: if app.slide_mode {
                "View: Exit Slide Deck Presentation".to_string()
            } else {
                "View: Present as Slide Deck".to_string()
            },
            detail: Some(
                "Full-screen GPU slide presentation split on --- breaks (or headings) with ←/→, Space, and G jumper"
                    .to_string(),
            ),
            shortcut: Some("Shift+F5"),
            action: PaletteActionKind::ToggleSlideMode,
        },
        PaletteItem {
            icon: IconName::BookOpen,
            title: if app.settings.viewer_floating_toc {
                "View: Hide Floating Table of Contents Rail".to_string()
            } else {
                "View: Show Floating Table of Contents Rail".to_string()
            },
            detail: Some(
                "Right-margin outline & reading progress in wide View and Full-Screen modes"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+O"),
            action: PaletteActionKind::ToggleFloatingToc,
        },
        PaletteItem {
            icon: IconName::RefreshCw,
            title: if app.settings.sync_split_scroll {
                "View: Pause Bidirectional Split Sync Scroll".to_string()
            } else {
                "View: Enable Bidirectional Split Sync Scroll".to_string()
            },
            detail: Some(
                "Keep Editor and Preview aligned by source block in Split mode".to_string(),
            ),
            shortcut: None,
            action: PaletteActionKind::ToggleSyncSplitScroll,
        },
        PaletteItem {
            icon: IconName::Eye,
            title: "Mode: Switch to Reading View Mode".to_string(),
            detail: None,
            shortcut: Some("Ctrl+1"),
            action: PaletteActionKind::SetMode(ViewMode::View),
        },
        PaletteItem {
            icon: IconName::LayoutDashboard,
            title: "Mode: Switch to Split Editor & Live Preview".to_string(),
            detail: None,
            shortcut: Some("Ctrl+2"),
            action: PaletteActionKind::SetMode(ViewMode::Split),
        },
        PaletteItem {
            icon: IconName::SquareTerminal,
            title: "Mode: Switch to Raw Markdown Editor".to_string(),
            detail: None,
            shortcut: Some("Ctrl+3"),
            action: PaletteActionKind::SetMode(ViewMode::Edit),
        },
        PaletteItem {
            icon: IconName::Palette,
            title: "Preferences: Open App Theme & Color Picker…".to_string(),
            detail: Some(format!("Current: {}", app.settings.app_theme.label())),
            shortcut: Some("Ctrl+Alt+T"),
            action: PaletteActionKind::OpenThemePicker,
        },
        PaletteItem {
            icon: if app.dark_mode {
                IconName::Sun
            } else {
                IconName::Moon
            },
            title: "Preferences: Quick Toggle Dark / Light Theme".to_string(),
            detail: None,
            shortcut: Some("Ctrl+Shift+T"),
            action: PaletteActionKind::ToggleTheme,
        },
        PaletteItem {
            icon: IconName::SquareTerminal,
            title: "Help: Show Keyboard Shortcuts".to_string(),
            detail: Some("Back/Forward arrows, navigation, reading & editing".to_string()),
            shortcut: Some("Ctrl+/"),
            action: PaletteActionKind::ToggleShortcutsHelp,
        },
        PaletteItem {
            icon: IconName::ChevronDown,
            title: "Properties: Expand / Collapse YAML Properties".to_string(),
            detail: None,
            shortcut: Some("Alt+P"),
            action: PaletteActionKind::ToggleProperties,
        },
        PaletteItem {
            icon: IconName::Check,
            title: if app.auto_save {
                "Files: Disable Auto-Save".to_string()
            } else {
                "Files: Enable Auto-Save".to_string()
            },
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ToggleAutoSave,
        },
        PaletteItem {
            icon: IconName::Settings,
            title: "Preferences: Open Settings UI".to_string(),
            detail: None,
            shortcut: Some("Ctrl+,"),
            action: PaletteActionKind::OpenSettings,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "Preferences: Open settings.json".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::OpenSettingsJson,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "File: Open Markdown File…".to_string(),
            detail: None,
            shortcut: Some("Ctrl+O"),
            action: PaletteActionKind::PromptOpenFile,
        },
        PaletteItem {
            icon: IconName::FolderOpen,
            title: "File: Open Folder…".to_string(),
            detail: None,
            shortcut: Some("Ctrl+Shift+O"),
            action: PaletteActionKind::PromptOpenFolder,
        },
        PaletteItem {
            icon: IconName::Plus,
            title: "File: New Untitled Markdown Tab".to_string(),
            detail: None,
            shortcut: Some("Ctrl+N"),
            action: PaletteActionKind::NewTab,
        },
        PaletteItem {
            icon: IconName::RefreshCw,
            title: "File: Reload Active File from Disk".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::ReloadTab,
        },
        PaletteItem {
            icon: IconName::ExternalLink,
            title: "Export: Standalone Single-File HTML…".to_string(),
            detail: Some(
                "Self-contained HTML with theme CSS, highlighted code, OKF cards, embedded images & SVG diagrams"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Shift+E"),
            action: PaletteActionKind::ExportHtml,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "Export: Print-Ready PDF…".to_string(),
            detail: Some(
                "Render print-styled document with vector Mermaid/Graphviz/LaTeX SVGs to PDF"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+P"),
            action: PaletteActionKind::ExportPdf,
        },
        PaletteItem {
            icon: IconName::Copy,
            title: "Export: Copy Document as Rich HTML (CF_HTML)".to_string(),
            detail: Some(
                "Paste formatted headings, tables, callouts & code into Word, Outlook, Confluence, or Notion"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+C"),
            action: PaletteActionKind::CopyRichHtml,
        },
        PaletteItem {
            icon: IconName::ExternalLink,
            title: "File: Print / Save as PDF in Browser…".to_string(),
            detail: Some("Open print-styled single-file HTML in default browser print dialog".to_string()),
            shortcut: None,
            action: PaletteActionKind::PrintDocument,
        },
        PaletteItem {
            icon: IconName::Network,
            title: if app.diff_view_open {
                "Git: Close Rich Markdown Diff".to_string()
            } else {
                "Git: Compare Active File with HEAD (Rich Diff)".to_string()
            },
            detail: Some(
                "Rendered Markdown diff with before/after diagrams and per-block Accept / Revert"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+D"),
            action: PaletteActionKind::ToggleDiffView,
        },
        PaletteItem {
            icon: IconName::LayoutDashboard,
            title: if app.secondary_tab_index.is_some() {
                "View: Close Side-by-Side Comparison Pane".to_string()
            } else {
                "View: Open Document to the Side (Dual-Pane Comparison)".to_string()
            },
            detail: Some(
                "Compare or edit two different tabs side-by-side (or Alt+Click any tab)"
                    .to_string(),
            ),
            shortcut: Some(if app.secondary_tab_index.is_some() {
                "Ctrl+Alt+\\"
            } else {
                "Ctrl+\\"
            }),
            action: if app.secondary_tab_index.is_some() {
                PaletteActionKind::CloseSidePane
            } else {
                PaletteActionKind::OpenToSide
            },
        },
        PaletteItem {
            icon: IconName::RefreshCw,
            title: "View: Swap Primary & Secondary Panes".to_string(),
            detail: Some("Swap left and right documents in side-by-side comparison mode".to_string()),
            shortcut: None,
            action: PaletteActionKind::SwapPanes,
        },
        PaletteItem {
            icon: IconName::Eye,
            title: if app.dual_sync_scroll {
                "View: Disable Dual-Pane Synchronized Scrolling".to_string()
            } else {
                "View: Enable Dual-Pane Synchronized Scrolling".to_string()
            },
            detail: Some("Proportionally synchronize scrolling across side-by-side panes".to_string()),
            shortcut: Some("Ctrl+Alt+Y"),
            action: PaletteActionKind::ToggleDualSyncScroll,
        },
        PaletteItem {
            icon: IconName::LayoutDashboard,
            title: "Edit: Format / Align Markdown Table".to_string(),
            detail: Some(
                "Auto-align GFM table columns at cursor (or all tables in active document)"
                    .to_string(),
            ),
            shortcut: Some("Alt+Shift+F"),
            action: PaletteActionKind::FormatTable,
        },
        PaletteItem {
            icon: IconName::Plus,
            title: "Edit: Insert Markdown Table… (Interactive Grid Picker)".to_string(),
            detail: Some(
                "Pick custom table dimensions from a 10×8 hover grid (or type /table in editor)"
                    .to_string(),
            ),
            shortcut: Some("Alt+Shift+T"),
            action: PaletteActionKind::InsertTable,
        },
        PaletteItem {
            icon: IconName::CircleCheck,
            title: if app.health_dashboard_open {
                "Vault: Close Vault & OKF Health Dashboard".to_string()
            } else {
                "Vault: Open Vault & OKF Health Dashboard".to_string()
            },
            detail: Some(
                "Inspect stale notes, broken links, orphan pages & unindexed OKF concepts with 1-click repairs"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Alt+H"),
            action: PaletteActionKind::ToggleHealthDashboard,
        },
        PaletteItem {
            icon: IconName::Search,
            title: "Search: Workspace Find & Replace".to_string(),
            detail: Some(
                "Multi-file .gitignore-aware find & replace with per-file and per-match preview"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Shift+H"),
            action: PaletteActionKind::OpenWorkspaceReplace,
        },
        PaletteItem {
            icon: IconName::Copy,
            title: "Edit: Smart Paste HTML Table / Links as Markdown".to_string(),
            detail: Some(
                "Convert rich clipboard HTML tables and hyperlinks into clean GFM Markdown"
                    .to_string(),
            ),
            shortcut: Some("Ctrl+Shift+Alt+V"),
            action: PaletteActionKind::SmartPasteHtml,
        },
        PaletteItem {
            icon: IconName::ChevronLeft,
            title: "Navigation: Go Back".to_string(),
            detail: Some("Return to previous note or heading in navigation history".to_string()),
            shortcut: Some("Alt+Left"),
            action: PaletteActionKind::NavBack,
        },
        PaletteItem {
            icon: IconName::ChevronRight,
            title: "Navigation: Go Forward".to_string(),
            detail: Some("Step forward in navigation history".to_string()),
            shortcut: Some("Alt+Right"),
            action: PaletteActionKind::NavForward,
        },
        PaletteItem {
            icon: IconName::Star,
            title: "Bookmarks: Toggle Bookmark on Active Note".to_string(),
            detail: Some("Pin or unpin the active note in the Explorer Bookmarks section".to_string()),
            shortcut: Some("Ctrl+D"),
            action: PaletteActionKind::ToggleBookmark,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "Editor: Paste Image from Clipboard".to_string(),
            detail: Some("Save clipboard screenshot to assets/ and insert Markdown image link".to_string()),
            shortcut: Some("Ctrl+Shift+V"),
            action: PaletteActionKind::PasteClipboardImage,
        },
        PaletteItem {
            icon: IconName::BookOpen,
            title: "Daily Notes: Open Today's Daily Note".to_string(),
            detail: Some(format!(
                "Open or create {}/YYYY-MM-DD.md (uses {}/Daily.md if present)",
                app.settings.daily_notes_folder, app.settings.templates_folder
            )),
            shortcut: Some("Ctrl+Shift+D"),
            action: PaletteActionKind::OpenDailyNote,
        },
        PaletteItem {
            icon: IconName::FileText,
            title: "Templates: Insert Template…".to_string(),
            detail: Some(format!(
                "Insert a Markdown template from {}/ with {{{{date}}}}/{{{{title}}}} expansion",
                app.settings.templates_folder
            )),
            shortcut: Some("Ctrl+Shift+I"),
            action: PaletteActionKind::OpenTemplatePicker,
        },
        PaletteItem {
            icon: IconName::Plus,
            title: "Properties: Add YAML Frontmatter Property…".to_string(),
            detail: Some("Insert or update a key: value property at the top of the active note".to_string()),
            shortcut: None,
            action: PaletteActionKind::AddFrontmatterProperty,
        },
        PaletteItem {
            icon: IconName::Network,
            title: "Graph: Open Interactive Vault Graph View".to_string(),
            detail: Some("GPU-rendered force-directed knowledge graph with pan, zoom & local hop filters".to_string()),
            shortcut: Some("Ctrl+Shift+G"),
            action: PaletteActionKind::ToggleGraphView,
        },
        PaletteItem {
            icon: IconName::Close,
            title: "History: Clear All Recent Files".to_string(),
            detail: Some(format!("{} cached file(s)", app.history.recent_files.len())),
            shortcut: None,
            action: PaletteActionKind::ClearRecentFiles,
        },
        PaletteItem {
            icon: IconName::Close,
            title: "History: Clear All Recent Folders".to_string(),
            detail: Some(format!(
                "{} cached folder(s)",
                app.history.recent_folders.len()
            )),
            shortcut: None,
            action: PaletteActionKind::ClearRecentFolders,
        },
        PaletteItem {
            icon: IconName::BookOpen,
            title: "Help: Open Built-in GFM + Mermaid Showcase".to_string(),
            detail: None,
            shortcut: None,
            action: PaletteActionKind::OpenShowcase,
        },
        PaletteItem {
            icon: IconName::RefreshCw,
            title: match &app.update_state {
                crate::updater::UpdateState::ReadyToInstall { info, .. } => {
                    format!("Update: Restart to Install VMD v{}", info.version)
                }
                crate::updater::UpdateState::Available { info } => {
                    format!("Update: Download VMD v{}", info.version)
                }
                _ => "VMD: Check for Updates…".to_string(),
            },
            detail: Some(format!(
                "Current version v{} · GitHub Releases (SHA-256 verified)",
                env!("CARGO_PKG_VERSION")
            )),
            shortcut: None,
            action: PaletteActionKind::CheckForUpdates,
        },
        PaletteItem {
            icon: IconName::ExternalLink,
            title: "Help: View Release Notes on GitHub".to_string(),
            detail: Some("https://github.com/ThomasRohde/vmd/releases".to_string()),
            shortcut: None,
            action: PaletteActionKind::OpenReleaseNotes,
        },
        PaletteItem {
            icon: IconName::PanelBottom,
            title: "Window: Minimize VMD to System Tray".to_string(),
            detail: None,
            shortcut: Some("Esc"),
            action: PaletteActionKind::MinimizeToTray,
        },
    ];

    if query.is_empty() {
        return all_commands;
    }

    let mut scored: Vec<(i32, PaletteItem)> = all_commands
        .into_iter()
        .filter_map(|item| {
            let hay = match &item.detail {
                Some(d) => format!("{} {d}", item.title),
                None => item.title.clone(),
            };
            let score = fuzzy_matches(&hay, query)?;
            Some((score, item))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, it)| it).collect()
}

pub fn render_palette_modal(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let items = build_palette_items(app, cx);
    let selected_idx = app
        .palette_selected
        .min(items.len().saturating_sub(1));
    let mode = app.palette_mode.unwrap_or(PaletteMode::QuickOpen);

    div()
        .id("palette-backdrop")
        .key_context("VmdPalette")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000066))
        .flex()
        .justify_center()
        .items_start()
        .pt(px(44.))
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_palette(window, cx);
        }))
        .child(
            div()
                .id("palette-dialog")
                .w(px(620.))
                .max_h(px(440.))
                .rounded(px(8.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.sidebar_bg)
                .shadow_lg()
                .flex()
                .flex_col()
                .overflow_hidden()
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .border_b_1()
                        .border_color(palette.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(if let Some(input) = &app.palette_input {
                            Input::new(input)
                                .prefix(
                                    Icon::new(if mode == PaletteMode::Commands {
                                        IconName::SquareTerminal
                                    } else {
                                        IconName::Search
                                    })
                                    .size(px(14.))
                                    .text_color(palette.accent),
                                )
                                .cleanable(true)
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .child("Tips:  @ jump to heading   ·   > run command   ·   ↑/↓ select   ·   Enter confirm")
                                .child(format!("{} result(s)", items.len())),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .max_h(px(340.))
                        .overflow_hidden()
                        .child(
                            div()
                                .id("palette-list-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.palette_scroll)
                                .py(px(4.))
                                .when(items.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .px(px(16.))
                                            .py(px(18.))
                                            .text_xs()
                                            .text_color(palette.fg_muted)
                                            .child("No matching files, headings, or commands."),
                                    )
                                })
                                .children(items.into_iter().enumerate().map(|(idx, item)| {
                                    let is_sel = idx == selected_idx;
                                    let action = item.action.clone();
                                    div()
                                        .id(("palette-row", idx))
                                        .px(px(12.))
                                        .py(px(7.))
                                        .mx(px(4.))
                                        .rounded(px(5.))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.))
                                        .cursor_pointer()
                                        .bg(if is_sel {
                                            palette.selection_bg
                                        } else {
                                            transparent_black()
                                        })
                                        .hover(|s| {
                                            if is_sel {
                                                s
                                            } else {
                                                s.bg(palette.hover_bg)
                                            }
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.execute_palette_action(
                                                action.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(9.))
                                                .min_w_0()
                                                .flex_1()
                                                .child(
                                                    Icon::new(item.icon)
                                                        .size(px(14.))
                                                        .text_color(if is_sel {
                                                            palette.accent
                                                        } else {
                                                            palette.fg_muted
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .flex_1()
                                                        .flex()
                                                        .flex_col()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(if is_sel {
                                                                    FontWeight::SEMIBOLD
                                                                } else {
                                                                    FontWeight::NORMAL
                                                                })
                                                                .text_color(palette.fg_heading)
                                                                .truncate()
                                                                .child(item.title),
                                                        )
                                                        .when_some(item.detail, |el, det| {
                                                            el.child(
                                                                div()
                                                                    .text_size(px(10.))
                                                                    .text_color(palette.fg_muted)
                                                                    .truncate()
                                                                    .child(det),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .when_some(item.shortcut, |el, sc| {
                                            el.child(
                                                div()
                                                    .px(px(6.))
                                                    .py(px(1.))
                                                    .rounded(px(3.))
                                                    .border_1()
                                                    .border_color(palette.border)
                                                    .bg(palette.code_bg)
                                                    .text_size(px(10.))
                                                    .text_color(palette.fg_muted)
                                                    .flex_shrink_0()
                                                    .child(sc),
                                            )
                                        })
                                })),
                        )
                        .child(Scrollbar::vertical(&app.palette_scroll)),
                ),
        )
}
