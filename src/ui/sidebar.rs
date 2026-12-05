use std::path::PathBuf;

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    OpenFileAction, OpenFolderAction, OpenSettingsAction, SidebarTab, ToggleSidebar,
    ToggleThemeAction, VmdApp,
};
use crate::state::paths_equal;
use crate::ui::{VmdPalette, tip, tip_action};

/// Narrow VS Code-style Activity Bar on the far left.
pub fn render_activity_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let explorer_active = app.sidebar_open && app.sidebar_tab == SidebarTab::Explorer;
    let outline_active = app.sidebar_open && app.sidebar_tab == SidebarTab::Outline;

    div()
        .w(px(44.))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .justify_between()
        .items_center()
        .py(px(6.))
        .bg(palette.activity_bar_bg)
        .border_r_1()
        .border_color(palette.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .w_full()
                .child(activity_button(
                    "activity-explorer",
                    IconName::Folder,
                    explorer_active,
                    palette,
                    tip_action("Explorer", ToggleSidebar),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar_tab(SidebarTab::Explorer, window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-outline",
                    IconName::BookOpen,
                    outline_active,
                    palette,
                    tip("Document Outline (Table of Contents)"),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar_tab(SidebarTab::Outline, window, cx);
                    }),
                ))
                .child(div().h(px(8.)))
                .child(activity_button(
                    "activity-open-file",
                    IconName::FileText,
                    false,
                    palette,
                    tip_action("Open Markdown File…", OpenFileAction),
                    cx.listener(|this, _, window, cx| {
                        this.prompt_open_file(window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-open-folder",
                    IconName::FolderOpen,
                    false,
                    palette,
                    tip_action("Open Folder…", OpenFolderAction),
                    cx.listener(|this, _, window, cx| {
                        this.prompt_open_folder(window, cx);
                    }),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .w_full()
                .child(activity_button(
                    "activity-theme",
                    if palette.dark {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    },
                    false,
                    palette,
                    tip_action(
                        if palette.dark {
                            "Switch to Light+ Theme"
                        } else {
                            "Switch to Dark+ Theme"
                        },
                        ToggleThemeAction,
                    ),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_theme(window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-settings",
                    IconName::Settings,
                    app.settings_open,
                    palette,
                    tip_action("Settings", OpenSettingsAction),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_settings(window, cx);
                    }),
                )),
        )
}

fn activity_button(
    id: &'static str,
    icon: IconName,
    active: bool,
    palette: &VmdPalette,
    tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(40.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(if active {
            palette.activity_bar_active
        } else {
            palette.activity_bar_fg
        })
        .hover(|s| s.text_color(palette.activity_bar_active))
        .tooltip(tooltip)
        .on_click(on_click)
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(6.))
                    .bottom(px(6.))
                    .w(px(2.))
                    .bg(palette.activity_bar_active),
            )
        })
        .child(Icon::new(icon).size(px(20.)))
}

/// VS Code-style left sidebar panel (Explorer or Document Outline).
pub fn render_sidebar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let header_title = match app.sidebar_tab {
        SidebarTab::Explorer => "EXPLORER",
        SidebarTab::Outline => "OUTLINE",
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(palette.sidebar_bg)
        .text_color(palette.fg)
        .overflow_hidden()
        .child(
            // Sidebar top header
            div()
                .h(px(36.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(palette.border_subtle)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_muted)
                        .child(header_title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .when(app.sidebar_tab == SidebarTab::Explorer, |el| {
                            let md_only = app.explorer.markdown_only;
                            el.child(
                                div()
                                    .id("explorer-filter-md")
                                    .px(px(5.))
                                    .py(px(2.))
                                    .rounded(px(3.))
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(if md_only {
                                        palette.accent_soft
                                    } else {
                                        transparent_black()
                                    })
                                    .text_color(if md_only {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                    .tooltip(tip(if md_only {
                                        "Showing Markdown files only — click to show all files"
                                    } else {
                                        "Showing all files — click to filter Markdown files only"
                                    }))
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_explorer_md_filter(cx);
                                    }))
                                    .child(if md_only { ".md" } else { "all" }),
                            )
                            .child(
                                div()
                                    .id("explorer-refresh")
                                    .p(px(4.))
                                    .rounded(px(3.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip("Refresh Explorer tree"))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_explorer(cx);
                                    }))
                                    .child(Icon::new(IconName::RefreshCw).size(px(12.))),
                            )
                        })
                        .child(
                            div()
                                .id("sidebar-close")
                                .p(px(4.))
                                .rounded(px(3.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip_action("Hide Sidebar", ToggleSidebar))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_sidebar(window, cx);
                                }))
                                .child(Icon::new(IconName::PanelLeftClose).size(px(13.))),
                        ),
                ),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id("sidebar-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.sidebar_scroll)
                        .child(match app.sidebar_tab {
                            SidebarTab::Explorer => {
                                render_explorer_body(app, palette, cx).into_any_element()
                            }
                            SidebarTab::Outline => {
                                render_outline_body(app, palette, cx).into_any_element()
                            }
                        }),
                )
                .child(Scrollbar::vertical(&app.sidebar_scroll)),
        )
}

fn render_explorer_body(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_file_path = app.active_tab().and_then(|t| t.path.clone());
    let root_name = app.explorer.root_name();
    let tree_rows = app.explorer.visible_rows();
    let recent_folders = app.history.recent_folders.clone();
    let recent_files = app.history.recent_files.clone();
    let current_root = app.explorer.root.clone();

    div()
        .flex()
        .flex_col()
        .w_full()
        .pb(px(16.))
        // Section 1: Active Workspace Folder
        .child(section_header(
            "explorer-sec-workspace",
            root_name
                .as_deref()
                .map(|n| n.to_ascii_uppercase())
                .unwrap_or_else(|| "OPEN FOLDER".to_string()),
            app.section_workspace_open,
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_workspace_open = !this.section_workspace_open;
                cx.notify();
            }),
        ))
        .when(app.section_workspace_open, |el| {
            if app.explorer.root.is_none() {
                el.child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .child("No folder opened yet."),
                        )
                        .child(
                            div()
                                .id("explorer-open-folder-cta")
                                .px(px(10.))
                                .py(px(5.))
                                .rounded(px(4.))
                                .bg(palette.accent)
                                .text_color(rgb(0xffffff))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.prompt_open_folder(window, cx);
                                }))
                                .child("Open Folder…"),
                        ),
                )
            } else if tree_rows.is_empty() {
                el.child(
                    div()
                        .px(px(14.))
                        .py(px(8.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child(if app.explorer.markdown_only {
                            "No Markdown files in this folder."
                        } else {
                            "Empty folder."
                        }),
                )
            } else {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .children(tree_rows.into_iter().enumerate().map(|(i, row)| {
                            let is_active = active_file_path
                                .as_ref()
                                .is_some_and(|p| paths_equal(p, &row.path));
                            let row_path = row.path.clone();
                            let indent = px(10. + (row.depth as f32 * 14.));

                            div()
                                .id(("tree-row", i))
                                .h(px(24.))
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .pl(indent)
                                .pr(px(8.))
                                .text_xs()
                                .cursor_pointer()
                                .bg(if is_active {
                                    palette.selection_bg
                                } else {
                                    transparent_black()
                                })
                                .text_color(if is_active {
                                    if palette.dark {
                                        rgb(0xffffff).into()
                                    } else {
                                        palette.fg_heading
                                    }
                                } else if row.is_dir || row.is_markdown {
                                    palette.fg
                                } else {
                                    palette.fg_muted
                                })
                                .hover(|s| {
                                    if is_active {
                                        s
                                    } else {
                                        s.bg(palette.hover_bg)
                                    }
                                })
                                .tooltip(tip(row_path.to_string_lossy().to_string()))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if row.is_dir {
                                        this.toggle_explorer_dir(&row_path, cx);
                                    } else {
                                        this.open_file_path(row_path.clone(), window, cx);
                                    }
                                }))
                                .child(if row.is_dir {
                                    Icon::new(if row.expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(px(12.))
                                    .text_color(palette.fg_muted)
                                } else {
                                    Icon::new(if row.is_markdown {
                                        IconName::FileText
                                    } else {
                                        IconName::File
                                    })
                                    .size(px(13.))
                                    .text_color(if is_active {
                                        if palette.dark {
                                            rgb(0xffffff).into()
                                        } else {
                                            palette.accent
                                        }
                                    } else if row.is_markdown {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                })
                                .when(row.is_dir, |el| {
                                    el.child(
                                        Icon::new(if row.expanded {
                                            IconName::FolderOpen
                                        } else {
                                            IconName::Folder
                                        })
                                        .size(px(13.))
                                        .text_color(palette.dirty_dot),
                                    )
                                })
                                .child(div().flex_1().truncate().child(row.name))
                        })),
                )
            }
        })
        // Section 2: Cached Recent Parent Folders (with remove button)
        .child(section_header(
            "explorer-sec-recent-folders",
            format!("RECENT FOLDERS ({})", recent_folders.len()),
            app.section_recent_folders_open,
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_recent_folders_open = !this.section_recent_folders_open;
                cx.notify();
            }),
        ))
        .when(app.section_recent_folders_open, |el| {
            if recent_folders.is_empty() {
                el.child(
                    div()
                        .px(px(14.))
                        .py(px(6.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child("Opened parent folders appear here."),
                )
            } else {
                el.child(div().flex().flex_col().w_full().children(
                    recent_folders.into_iter().enumerate().map(|(i, folder)| {
                        let is_current = current_root
                            .as_ref()
                            .is_some_and(|r| paths_equal(r, &folder));
                        let name = folder
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| folder.to_string_lossy().to_string());
                        let subtitle = folder.to_string_lossy().to_string();
                        let open_path = folder.clone();
                        let remove_path = folder;

                        recent_item_row(
                            ("recent-folder", i),
                            ("rm-folder", i),
                            IconName::FolderClosed,
                            palette.dirty_dot,
                            name,
                            subtitle,
                            is_current,
                            palette,
                            cx.listener(move |this, _, _, cx| {
                                this.open_folder_path(open_path.clone(), cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_recent_folder(&remove_path, cx);
                            }),
                        )
                    }),
                ))
            }
        })
        // Section 3: Cached Recent Files (with remove button)
        .child(section_header(
            "explorer-sec-recent-files",
            format!("RECENT FILES ({})", recent_files.len()),
            app.section_recent_files_open,
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_recent_files_open = !this.section_recent_files_open;
                cx.notify();
            }),
        ))
        .when(app.section_recent_files_open, |el| {
            if recent_files.is_empty() {
                el.child(
                    div()
                        .px(px(14.))
                        .py(px(6.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child("Previously opened Markdown files appear here."),
                )
            } else {
                el.child(div().flex().flex_col().w_full().children(
                    recent_files.into_iter().enumerate().map(|(i, file)| {
                        let is_active = active_file_path
                            .as_ref()
                            .is_some_and(|p| paths_equal(p, &file));
                        let name = file
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| file.to_string_lossy().to_string());
                        let subtitle = file
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let open_path = file.clone();
                        let remove_path = file;

                        recent_item_row(
                            ("recent-file", i),
                            ("rm-file", i),
                            IconName::FileText,
                            palette.accent,
                            name,
                            subtitle,
                            is_active,
                            palette,
                            cx.listener(move |this, _, window, cx| {
                                this.open_file_path(open_path.clone(), window, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_recent_file(&remove_path, cx);
                            }),
                        )
                    }),
                ))
            }
        })
}

#[allow(clippy::too_many_arguments)]
fn recent_item_row(
    row_id: (&'static str, usize),
    remove_id: (&'static str, usize),
    icon: IconName,
    icon_color: Hsla,
    title: String,
    subtitle: String,
    highlighted: bool,
    palette: &VmdPalette,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let full_tip = if subtitle.is_empty() {
        title.clone()
    } else if subtitle.ends_with(&title) {
        subtitle.clone()
    } else {
        format!("{subtitle}\\{title}")
    };

    div()
        .id(row_id)
        .group("recent-row")
        .w_full()
        .px(px(10.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .tooltip(tip(full_tip))
        .bg(if highlighted {
            palette.accent_soft
        } else {
            transparent_black()
        })
        .hover(|s| s.bg(palette.hover_bg))
        .on_click(on_open)
        .child(Icon::new(icon).size(px(13.)).text_color(icon_color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.fg)
                        .truncate()
                        .child(title),
                )
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(10.))
                            .text_color(palette.fg_muted)
                            .truncate()
                            .child(subtitle),
                    )
                }),
        )
        .child(
            div()
                .id(remove_id)
                .flex_shrink_0()
                .p(px(3.))
                .rounded(px(3.))
                .text_color(palette.fg_muted)
                .tooltip(tip("Remove from cached history"))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.danger))
                .on_click(on_remove)
                .child(Icon::new(IconName::Close).size(px(11.))),
        )
}

fn section_header(
    id: &'static str,
    label: String,
    open: bool,
    palette: &VmdPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(26.))
        .w_full()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .border_t_1()
        .border_color(palette.border_subtle)
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(palette.fg_muted)
        .cursor_pointer()
        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
        .on_click(on_click)
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(12.)),
        )
        .child(div().flex_1().truncate().child(label))
}

fn render_outline_body(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let headings = app
        .active_tab()
        .map(|t| t.parsed.headings.clone())
        .unwrap_or_default();

    if headings.is_empty() {
        return div()
            .px(px(14.))
            .py(px(12.))
            .text_xs()
            .text_color(palette.fg_muted)
            .child("No headings in active document.")
            .into_any_element();
    }

    div()
        .flex()
        .flex_col()
        .w_full()
        .py(px(6.))
        .children(headings.into_iter().enumerate().map(|(i, h)| {
            let indent = px(12. + ((h.level.saturating_sub(1)) as f32 * 12.));
            let block_idx = h.block_index;
            let level_badge = format!("H{}", h.level);

            div()
                .id(("outline-h", i))
                .h(px(26.))
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .pl(indent)
                .pr(px(10.))
                .text_xs()
                .cursor_pointer()
                .text_color(if h.level <= 2 {
                    palette.fg
                } else {
                    palette.fg_muted
                })
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg_heading))
                .tooltip(tip(format!("Jump to {}", h.text)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.scroll_viewer_to_block(block_idx, cx);
                }))
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(level_badge),
                )
                .child(div().flex_1().truncate().child(h.text))
        }))
        .into_any_element()
}

/// Helper used by Welcome screen for displaying compact path text.
pub fn short_path_label(path: &PathBuf) -> (String, String) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let parent = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    (name, parent)
}
