use std::path::PathBuf;

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    CopyReviewPrompt, ExplorerPromptKind, NewVaultNoteAction, OpenFileAction, OpenFolderAction,
    OpenGraphViewAction, OpenSettingsAction, OpenWorkspaceSearch, SidebarTab, ToggleSidebar,
    ToggleThemeAction, VmdApp,
};
use crate::state::paths_equal;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::workspace::extract_file_tasks;

/// Narrow VS Code-style Activity Bar on the far left.
pub fn render_activity_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let explorer_active = app.sidebar_open && app.sidebar_tab == SidebarTab::Explorer;
    let outline_active = app.sidebar_open && app.sidebar_tab == SidebarTab::Outline;
    let search_active = app.sidebar_open && app.sidebar_tab == SidebarTab::Search;
    let tasks_active = app.sidebar_open && app.sidebar_tab == SidebarTab::TasksAndReview;

    let open_reviews = app.reviews.open_comments(None).len();
    let has_update_badge = app.update_state.has_notification_badge();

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
                    None,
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
                    None,
                    palette,
                    tip("Document Outline (Table of Contents)"),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar_tab(SidebarTab::Outline, window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-search",
                    IconName::Search,
                    search_active,
                    None,
                    palette,
                    tip_action("Search Across Workspace Markdown", OpenWorkspaceSearch),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar_tab(SidebarTab::Search, window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-tasks-review",
                    IconName::CircleCheck,
                    tasks_active,
                    (open_reviews > 0).then_some(palette.review_accent),
                    palette,
                    tip(if open_reviews > 0 {
                        format!("Tasks & Human Review ({open_reviews} open review comment(s))")
                    } else {
                        "Tasks & Human Review Queue".to_string()
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar_tab(SidebarTab::TasksAndReview, window, cx);
                    }),
                ))
                .child(activity_button(
                    "activity-vault-graph",
                    IconName::Network,
                    app.graph_open,
                    None,
                    palette,
                    tip_action("Interactive Vault Graph View", OpenGraphViewAction),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_graph_view(window, cx);
                    }),
                ))
                .child(div().h(px(8.)))
                .child(activity_button(
                    "activity-open-file",
                    IconName::FileText,
                    false,
                    None,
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
                    None,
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
                    None,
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
                    has_update_badge.then_some(palette.accent),
                    palette,
                    tip_action(
                        if has_update_badge {
                            "Settings (VMD Update Ready!)"
                        } else {
                            "Settings & Updates"
                        },
                        OpenSettingsAction,
                    ),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_settings(window, cx);
                    }),
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn activity_button(
    id: &'static str,
    icon: IconName,
    active: bool,
    badge_color: Option<Hsla>,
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
                    .bg(if palette.dark {
                        palette.activity_bar_active
                    } else {
                        palette.accent
                    }),
            )
        })
        .child(Icon::new(icon).size(px(20.)))
        .when_some(badge_color, |el, color| {
            el.child(
                div()
                    .absolute()
                    .right(px(8.))
                    .bottom(px(7.))
                    .size(px(9.))
                    .rounded_full()
                    .border_1()
                    .border_color(palette.activity_bar_bg)
                    .bg(color),
            )
        })
}

/// VS Code-style left sidebar panel (Explorer, Outline, Workspace Search, or Tasks & Review).
pub fn render_sidebar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let header_title = match app.sidebar_tab {
        SidebarTab::Explorer => "EXPLORER",
        SidebarTab::Outline => "OUTLINE",
        SidebarTab::Search => "WORKSPACE SEARCH",
        SidebarTab::TasksAndReview => "TASKS & REVIEW",
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(palette.sidebar_bg)
        .text_color(palette.fg)
        .overflow_hidden()
        .child(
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
                            let vault_dir = app.default_vault_dir();
                            let vault_dir_for_note = vault_dir.clone();
                            let vault_dir_for_folder = vault_dir;
                            el.when_some(vault_dir_for_note, |el, dir| {
                                el.child(
                                    div()
                                        .id("explorer-new-note")
                                        .p(px(4.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip_action("New Note in Folder", NewVaultNoteAction))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_explorer_prompt(
                                                ExplorerPromptKind::NewNote,
                                                dir.clone(),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(Icon::new(IconName::Plus).size(px(12.))),
                                )
                            })
                            .when_some(vault_dir_for_folder, |el, dir| {
                                el.child(
                                    div()
                                        .id("explorer-new-folder")
                                        .p(px(4.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip("New Folder"))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_explorer_prompt(
                                                ExplorerPromptKind::NewFolder,
                                                dir.clone(),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(Icon::new(IconName::Folder).size(px(12.))),
                                )
                            })
                            .child(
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
                            SidebarTab::Search => {
                                render_search_body(app, palette, cx).into_any_element()
                            }
                            SidebarTab::TasksAndReview => {
                                render_tasks_and_review_body(app, palette, cx).into_any_element()
                            }
                        }),
                )
                .child(Scrollbar::vertical(&app.sidebar_scroll)),
        )
}

fn render_search_body(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let hits = app.workspace_search_hits.clone();
    let total = app.workspace_search_total;
    let replace_open = app.workspace_replace_open;
    let case_sensitive = app.workspace_replace_case;
    let whole_word = app.workspace_replace_whole_word;
    let plan = app.workspace_replace_plan.clone();
    let excluded = app.workspace_replace_excluded.clone();
    let active_replace_count: usize = plan
        .files
        .iter()
        .flat_map(|g| g.matches.iter())
        .filter(|m| !excluded.contains(&(m.abs_path.clone(), m.byte_start)))
        .count();

    div()
        .flex()
        .flex_col()
        .w_full()
        .p(px(10.))
        .gap(px(8.))
        .child(if let Some(inp) = &app.workspace_search_input {
            Input::new(inp)
                .prefix(Icon::new(IconName::Search).size(px(13.)))
                .cleanable(true)
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(palette.fg_muted)
                .child("Press Ctrl+Shift+F to search or Ctrl+Shift+H to replace.")
                .into_any_element()
        })
        // Replace toggle + Match Case (Aa) + Whole Word (ab) toolbar
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .child(
                    div()
                        .id("ws-toggle-replace")
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if replace_open {
                            palette.accent
                        } else {
                            palette.border_subtle
                        })
                        .bg(if replace_open {
                            palette.accent_soft
                        } else {
                            palette.code_bg
                        })
                        .text_size(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if replace_open {
                            palette.accent
                        } else {
                            palette.fg_muted
                        })
                        .cursor_pointer()
                        .tooltip(tip("Toggle multi-file Find & Replace (Ctrl+Shift+H)"))
                        .hover(|s| s.border_color(palette.accent).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_workspace_replace(window, cx);
                        }))
                        .child(if replace_open {
                            "▾ Replace"
                        } else {
                            "▸ Replace"
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id("ws-replace-case")
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .border_1()
                                .border_color(if case_sensitive {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                })
                                .bg(if case_sensitive {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if case_sensitive {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .cursor_pointer()
                                .tooltip(tip("Match Case"))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_workspace_replace_case(cx);
                                }))
                                .child("Aa"),
                        )
                        .child(
                            div()
                                .id("ws-replace-word")
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .border_1()
                                .border_color(if whole_word {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                })
                                .bg(if whole_word {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if whole_word {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .cursor_pointer()
                                .tooltip(tip("Match Whole Word"))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_workspace_replace_whole_word(cx);
                                }))
                                .child("ab"),
                        ),
                ),
        )
        // Replacement input + Replace All button
        .when(replace_open, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .when_some(app.workspace_replace_input.as_ref(), |col, rinp| {
                        col.child(Input::new(rinp).cleanable(true))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(palette.fg_muted)
                                    .child(if plan.total_matches == 0 {
                                        "No matches to replace".to_string()
                                    } else {
                                        format!(
                                            "{active_replace_count} of {} match(es) in {} file(s)",
                                            plan.total_matches,
                                            plan.files.len()
                                        )
                                    }),
                            )
                            .when(active_replace_count > 0, |row| {
                                row.child(
                                    div()
                                        .id("ws-replace-all-btn")
                                        .px(px(8.))
                                        .py(px(3.))
                                        .rounded(px(4.))
                                        .bg(palette.accent)
                                        .text_color(rgb(0xffffff))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .tooltip(tip(
                                            "Apply all non-excluded replacements across workspace files",
                                        ))
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.apply_all_workspace_replace(window, cx);
                                        }))
                                        .child(format!("Replace All ({active_replace_count})")),
                                )
                            }),
                    ),
            )
        })
        // Grouped per-file / per-match Replace Preview
        .when(replace_open, |el| {
            el.children(plan.files.into_iter().enumerate().map(|(fi, group)| {
                let file_path_for_all = group.abs_path.clone();
                let visible_matches: Vec<_> = group
                    .matches
                    .into_iter()
                    .filter(|m| !excluded.contains(&(m.abs_path.clone(), m.byte_start)))
                    .collect();
                let visible_count = visible_matches.len();
                div()
                    .id(("ws-rep-file", fi))
                    .when(visible_count == 0, |d| d.hidden())
                    .w_full()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(palette.border_subtle)
                    .bg(palette.code_bg)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(5.))
                            .bg(palette.sidebar_bg)
                            .border_b_1()
                            .border_color(palette.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.link)
                                    .truncate()
                                    .child(format!("{} ({visible_count})", group.file_rel)),
                            )
                            .child(
                                div()
                                    .id(("ws-rep-file-apply", fi))
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(palette.accent_soft)
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.accent)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.accent).text_color(rgb(0xffffff)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.apply_file_workspace_replace(
                                            file_path_for_all.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child("Replace File"),
                            ),
                    )
                    .children(visible_matches.into_iter().enumerate().map(|(mi, m)| {
                        let jump_path = m.abs_path.clone();
                        let jump_line = m.line;
                        let apply_path = m.abs_path.clone();
                        let skip_path = m.abs_path.clone();
                        let b_start = m.byte_start;
                        let b_end = m.byte_end;
                        div()
                            .id(("ws-rep-match", fi * 1000 + mi))
                            .px(px(8.))
                            .py(px(5.))
                            .border_b_1()
                            .border_color(palette.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.hover_bg))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_file_path(jump_path.clone(), window, cx);
                                this.scroll_to_source_line(jump_line, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(palette.fg_muted)
                                            .child(format!("L{}", m.line)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .id(("ws-rep-one", fi * 1000 + mi))
                                                    .px(px(5.))
                                                    .py(px(1.))
                                                    .rounded(px(3.))
                                                    .bg(rgba(0x3fb95022))
                                                    .text_size(px(10.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.success)
                                                    .cursor_pointer()
                                                    .hover(|s| s.opacity(0.85))
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            cx.stop_propagation();
                                                            this.apply_single_workspace_replace(
                                                                apply_path.clone(),
                                                                b_start,
                                                                b_end,
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    ))
                                                    .child("Replace"),
                                            )
                                            .child(
                                                div()
                                                    .id(("ws-rep-skip", fi * 1000 + mi))
                                                    .px(px(4.))
                                                    .py(px(1.))
                                                    .rounded(px(3.))
                                                    .text_size(px(10.))
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Skip / exclude this occurrence"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.fg)
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.exclude_workspace_replace_match(
                                                            skip_path.clone(),
                                                            b_start,
                                                            cx,
                                                        );
                                                    }))
                                                    .child("×"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(palette.danger)
                                    .truncate()
                                    .child(format!("- {}", m.line_preview)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(palette.success)
                                    .truncate()
                                    .child(format!("+ {}", m.replaced_preview)),
                            )
                    }))
            }))
        })
        // Standard Workspace Search results (when Replace mode is collapsed)
        .when(!replace_open && total > 0, |el| {
            el.child(
                div()
                    .text_size(px(11.))
                    .text_color(palette.fg_muted)
                    .child(format!("{total} match(es) with section breadcrumbs")),
            )
        })
        .when(!replace_open && hits.is_empty(), |el| {
            el.child(
                div()
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .child("Type search terms to find across workspace Markdown files with enclosing H1 › H2 › H3 breadcrumbs."),
            )
        })
        .when(!replace_open, |el| {
            el.children(hits.into_iter().enumerate().map(|(i, hit)| {
                let target_path = hit.abs_path.clone();
                let target_line = hit.line;
                div()
                    .id(("ws-search-hit", i))
                    .w_full()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(palette.border_subtle)
                    .bg(palette.code_bg)
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.accent).bg(palette.hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file_path(target_path.clone(), window, cx);
                        this.scroll_to_source_line(target_line, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.link)
                                    .truncate()
                                    .child(hit.file),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(palette.fg_muted)
                                    .flex_shrink_0()
                                    .child(format!("L{}", hit.line)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(palette.accent)
                            .truncate()
                            .child(format!("§ {}", hit.breadcrumb)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.fg)
                            .truncate()
                            .child(hit.snippet),
                    )
            }))
        })
}

fn render_tasks_and_review_body(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let all_reviews = app.reviews.comments.clone();
    let open_reviews_count = all_reviews.iter().filter(|c| !c.resolved).count();
    let resolved_reviews_count = all_reviews.len().saturating_sub(open_reviews_count);

    let active_tasks = app
        .active_tab()
        .map(|t| extract_file_tasks(&t.title, &t.content, &t.parsed))
        .unwrap_or_default();
    let tasks_total = active_tasks.len();
    let tasks_done = active_tasks.iter().filter(|t| t.checked).count();

    div()
        .flex()
        .flex_col()
        .w_full()
        .pb(px(20.))
        // 1. Human -> Agent Review Queue
        .child(
            div()
                .px(px(12.))
                .py(px(10.))
                .border_b_1()
                .border_color(palette.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.review_accent)
                                .child(format!("AGENT REVIEW QUEUE ({open_reviews_count})")),
                        )
                        .when(resolved_reviews_count > 0, |el| {
                            el.child(
                                div()
                                    .id("sidebar-clear-resolved-reviews")
                                    .text_size(px(10.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_resolved_reviews(cx);
                                    }))
                                    .child(format!("Clear {resolved_reviews_count} resolved")),
                            )
                        }),
                )
                .when(open_reviews_count > 0, |el| {
                    el.child(
                        div()
                            .id("sidebar-copy-review-prompt")
                            .w_full()
                            .py(px(6.))
                            .px(px(10.))
                            .rounded(px(5.))
                            .bg(palette.review_accent)
                            .text_color(rgb(0xffffff))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .tooltip(tip_action(
                                "Copy all open review comments as a structured prompt for your AI agent",
                                CopyReviewPrompt,
                            ))
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_review_prompt_to_clipboard(false, cx);
                            }))
                            .child(Icon::new(IconName::Copy).size(px(12.)))
                            .child("Copy Review Prompt for Agent"),
                    )
                })
                .when(all_reviews.is_empty(), |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("Click '+ Review' on any heading, code block, or diagram in View mode to queue feedback for your AI agent (also exposed via `vmd review` & `vmd mcp`)."),
                    )
                })
                .children(all_reviews.into_iter().map(|rev| {
                    let id = rev.id;
                    let file_path = rev.file.clone();
                    let line = rev.start_line;
                    let file_short = file_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| file_path.to_string_lossy().to_string());

                    div()
                        .id(("sidebar-rev", id as usize))
                        .w_full()
                        .p(px(8.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(if rev.resolved {
                            palette.border_subtle
                        } else {
                            palette.review_accent
                        })
                        .bg(if rev.resolved {
                            palette.code_bg
                        } else {
                            palette.review_bg
                        })
                        .opacity(if rev.resolved { 0.65 } else { 1.0 })
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if file_path.is_file() {
                                this.open_file_path(file_path.clone(), window, cx);
                                this.scroll_to_source_line(line, cx);
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .text_size(px(10.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_heading)
                                        .truncate()
                                        .child(format!("#{id} · {file_short}:L{line}")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .id(("sidebar-rev-resolve", id as usize))
                                                .p(px(2.))
                                                .rounded(px(3.))
                                                .text_color(if rev.resolved {
                                                    palette.success
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .tooltip(tip(if rev.resolved {
                                                    "Reopen review comment"
                                                } else {
                                                    "Mark resolved"
                                                }))
                                                .hover(|s| s.text_color(palette.success))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.toggle_resolve_review(id, cx);
                                                }))
                                                .child(Icon::new(IconName::Check).size(px(11.))),
                                        )
                                        .child(
                                            div()
                                                .id(("sidebar-rev-del", id as usize))
                                                .p(px(2.))
                                                .rounded(px(3.))
                                                .text_color(palette.fg_muted)
                                                .tooltip(tip("Delete review comment"))
                                                .hover(|s| s.text_color(palette.danger))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.delete_review_comment(id, cx);
                                                }))
                                                .child(Icon::new(IconName::Close).size(px(11.))),
                                        ),
                                ),
                        )
                        .when_some(rev.heading, |el, h| {
                            el.child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(palette.review_accent)
                                    .truncate()
                                    .child(format!("§ {h}")),
                            )
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg)
                                .child(rev.comment),
                        )
                })),
        )
        // 2. Active Document GFM Tasks
        .child(
            div()
                .px(px(12.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_muted)
                        .child("DOCUMENT TASKS")
                        .child(format!("{tasks_done}/{tasks_total}")),
                )
                .when(tasks_total == 0, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("No `- [ ]` task items in the active document."),
                    )
                })
                .children(active_tasks.into_iter().enumerate().map(|(i, task)| {
                    let range = task.source_range.clone();
                    let line = task.line;
                    div()
                        .id(("sidebar-task", i))
                        .w_full()
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .flex()
                        .items_start()
                        .gap(px(7.))
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg))
                        .tooltip(tip(format!("L{line} — click to toggle task")))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.toggle_task_item(range.clone(), window, cx);
                        }))
                        .child(
                            div()
                                .mt(px(2.))
                                .size(px(14.))
                                .flex_shrink_0()
                                .rounded(px(3.))
                                .border_1()
                                .border_color(if task.checked {
                                    palette.accent
                                } else {
                                    palette.border
                                })
                                .bg(if task.checked {
                                    palette.accent
                                } else {
                                    transparent_black()
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(task.checked, |el| {
                                    el.child(
                                        Icon::new(IconName::Check)
                                            .size(px(10.))
                                            .text_color(rgb(0xffffff)),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(if task.checked {
                                    palette.fg_muted
                                } else {
                                    palette.fg
                                })
                                .child(task.text),
                        )
                })),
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
    let bookmarks = app.bookmarks.paths.clone();
    let current_root = app.explorer.root.clone();

    div()
        .flex()
        .flex_col()
        .w_full()
        .pb(px(16.))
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
            let prompt_card = render_explorer_prompt_card(app, palette, cx);
            let okf_banner = app.okf_bundle.clone().map(|bundle| {
                let index_path = bundle.index_path.clone();
                let log_path = bundle.log_path.clone();
                let new_concept_dir = if bundle.root.join("concepts").is_dir() {
                    bundle.root.join("concepts")
                } else {
                    bundle.root.clone()
                };
                div()
                    .mx(px(8.))
                    .my(px(4.))
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.code_bg)
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .px(px(5.))
                                            .py(px(1.))
                                            .rounded(px(3.))
                                            .bg(palette.accent_soft)
                                            .text_color(palette.accent)
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::BOLD)
                                            .child(format!("OKF {}", bundle.profile.as_str())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(palette.fg_muted)
                                            .child(format!("{} concepts", bundle.concept_count)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("explorer-okf-new-concept")
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .text_size(px(10.))
                                    .text_color(palette.accent)
                                    .cursor_pointer()
                                    .tooltip(tip("Create a new OKF concept note with frontmatter"))
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.start_explorer_prompt(
                                            ExplorerPromptKind::NewOkfConcept,
                                            new_concept_dir.clone(),
                                            None,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child("+ Concept"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div()
                                    .id("explorer-okf-open-index")
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(3.))
                                    .border_1()
                                    .border_color(palette.border)
                                    .text_size(px(10.))
                                    .text_color(palette.fg)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_file_path(index_path.clone(), window, cx);
                                    }))
                                    .child("index.md"),
                            )
                            .when_some(log_path, |row, lp| {
                                row.child(
                                    div()
                                        .id("explorer-okf-open-log")
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(palette.border)
                                        .text_size(px(10.))
                                        .text_color(palette.fg)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_file_path(lp.clone(), window, cx);
                                        }))
                                        .child("log.md"),
                                )
                            })
                            .child({
                                let issues = app
                                    .vault_query_index
                                    .as_ref()
                                    .map(|idx| idx.health.total_issues())
                                    .unwrap_or(0);
                                div()
                                    .id("explorer-okf-health-btn")
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(3.))
                                    .border_1()
                                    .border_color(if issues > 0 {
                                        palette.warning
                                    } else {
                                        palette.border
                                    })
                                    .text_size(px(10.))
                                    .text_color(if issues > 0 {
                                        palette.warning
                                    } else {
                                        palette.success
                                    })
                                    .cursor_pointer()
                                    .tooltip(tip(
                                        "Open Vault & OKF Health Dashboard (Ctrl+Alt+H)",
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_health_dashboard(cx);
                                    }))
                                    .child(if issues > 0 {
                                        format!("Health ({issues})")
                                    } else {
                                        "Health ✓".to_string()
                                    })
                            }),
                    )
            });
            let el = el
                .when_some(okf_banner, |el, banner| el.child(banner))
                .when_some(prompt_card, |el, card| el.child(card));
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
                            let row_path_ctx = row.path.clone();
                            let row_is_dir = row.is_dir;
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
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                                        cx.stop_propagation();
                                        this.open_explorer_context_menu(
                                            row_path_ctx.clone(),
                                            row_is_dir,
                                            ev.position,
                                            cx,
                                        );
                                    }),
                                )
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
                                .when(!row.is_dir, |el| {
                                    let badge = app
                                        .git_info
                                        .as_ref()
                                        .and_then(|g| g.status_for_path(&row.path));
                                    el.when_some(badge, |d, b| {
                                        let color = match b {
                                            crate::git::GitFileBadge::Modified => palette.warning,
                                            crate::git::GitFileBadge::Added => palette.success,
                                            crate::git::GitFileBadge::Untracked => palette.success,
                                            crate::git::GitFileBadge::Renamed => palette.accent,
                                            crate::git::GitFileBadge::Conflict => palette.danger,
                                        };
                                        d.child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "git-badge-{}",
                                                    row.path.display()
                                                )))
                                                .flex_shrink_0()
                                                .px(px(3.))
                                                .text_size(px(10.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(color)
                                                .tooltip(tip(format!("Git: {}", b.label())))
                                                .child(b.code()),
                                        )
                                    })
                                })
                                .when(row.is_dir, |el| {
                                    let dirty = app
                                        .git_info
                                        .as_ref()
                                        .is_some_and(|g| g.dir_has_changes(&row.path));
                                    el.when(dirty, |d| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .size(px(5.))
                                                .rounded_full()
                                                .bg(palette.warning),
                                        )
                                    })
                                })
                        })),
                )
            }
        })
        .child(section_header_with_clear(
            "explorer-sec-bookmarks",
            "explorer-clear-bookmarks",
            format!("BOOKMARKS ({})", bookmarks.len()),
            app.section_bookmarks_open,
            !bookmarks.is_empty(),
            "Clear all bookmarked notes",
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_bookmarks_open = !this.section_bookmarks_open;
                cx.notify();
            }),
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.clear_bookmarks(cx);
            }),
        ))
        .when(app.section_bookmarks_open, |el| {
            if bookmarks.is_empty() {
                el.child(
                    div()
                        .px(px(14.))
                        .py(px(6.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child("Star notes (Ctrl+D) to pin them here."),
                )
            } else {
                el.child(div().flex().flex_col().w_full().children(
                    bookmarks.into_iter().enumerate().map(|(i, bm_path)| {
                        let is_active = active_file_path
                            .as_ref()
                            .is_some_and(|p| paths_equal(p, &bm_path));
                        let name = bm_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| bm_path.to_string_lossy().to_string());
                        let subtitle = bm_path
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let open_path = bm_path.clone();
                        let remove_path = bm_path;

                        recent_item_row(
                            ("bookmark-row", i),
                            ("rm-bookmark", i),
                            IconName::Star,
                            palette.dirty_dot,
                            name,
                            subtitle,
                            is_active,
                            palette,
                            cx.listener(move |this, _, window, cx| {
                                this.open_file_path(open_path.clone(), window, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_bookmark(&remove_path, cx);
                            }),
                        )
                    }),
                ))
            }
        })
        .child(section_header_with_clear(
            "explorer-sec-recent-folders",
            "explorer-clear-recent-folders",
            format!("RECENT FOLDERS ({})", recent_folders.len()),
            app.section_recent_folders_open,
            !recent_folders.is_empty(),
            "Clear all cached recent folders",
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_recent_folders_open = !this.section_recent_folders_open;
                cx.notify();
            }),
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.clear_recent_folders(cx);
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
                        .child("Opened workspace folders appear here."),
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
        .child(section_header_with_clear(
            "explorer-sec-recent-files",
            "explorer-clear-recent-files",
            format!("RECENT FILES ({})", recent_files.len()),
            app.section_recent_files_open,
            !recent_files.is_empty(),
            "Clear all cached recent files",
            palette,
            cx.listener(|this, _, _, cx| {
                this.section_recent_files_open = !this.section_recent_files_open;
                cx.notify();
            }),
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.clear_recent_files(cx);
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
                        .child("Files opened directly appear here."),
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
                                this.open_standalone_file_path(open_path.clone(), window, cx);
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

#[allow(clippy::too_many_arguments)]
fn section_header_with_clear(
    id: &'static str,
    clear_id: &'static str,
    label: String,
    open: bool,
    show_clear: bool,
    clear_tooltip: &'static str,
    palette: &VmdPalette,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_clear: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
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
        .on_click(on_toggle)
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(12.)),
        )
        .child(div().flex_1().truncate().child(label))
        .when(show_clear, |el| {
            el.child(
                div()
                    .id(clear_id)
                    .px(px(5.))
                    .py(px(1.))
                    .rounded(px(3.))
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.fg_muted)
                    .cursor_pointer()
                    .tooltip(tip(clear_tooltip))
                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.danger))
                    .on_click(on_clear)
                    .child("Clear"),
            )
        })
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
    let backlinks = app.active_backlinks.clone();
    let backlinks_count = backlinks.len();
    let unlinked = app.active_unlinked_mentions.clone();
    let unlinked_count = unlinked.len();
    let vault_tags = app.vault_tags.clone();
    let vault_tags_count = vault_tags.len();
    let expanded_tags = app.expanded_tags.clone();

    div()
        .flex()
        .flex_col()
        .w_full()
        .pb(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .py(px(6.))
                .when(headings.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(14.))
                            .py(px(8.))
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("No headings in active document."),
                    )
                })
                .children(headings.into_iter().enumerate().map(|(i, h)| {
                    let indent = px(12. + ((h.level.saturating_sub(1)) as f32 * 12.));
                    let block_idx = h.block_index;
                    let level_badge = format!("H{}", h.level);
                    let h_for_copy = h.text.clone();

                    div()
                        .id(("outline-h", i))
                        .h(px(26.))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pl(indent)
                        .pr(px(8.))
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
                        .child(
                            div()
                                .id(("outline-copy-sec", i))
                                .px(px(4.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .tooltip(tip("Copy section as @file#L-L context for AI agent"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.copy_section_agent_ref(&h_for_copy, cx);
                                }))
                                .child("@"),
                        )
                })),
        )
        // Obsidian / Markdown Backlinks section
        .child(
            div()
                .w_full()
                .mt(px(6.))
                .pt(px(8.))
                .border_t_1()
                .border_color(palette.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .px(px(12.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_muted)
                        .child(format!("BACKLINKS ({backlinks_count})"))
                        .child(
                            div()
                                .id("backlinks-refresh-btn")
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_size(px(10.))
                                .font_weight(FontWeight::NORMAL)
                                .cursor_pointer()
                                .tooltip(tip("Rescan workspace for incoming [[wikilinks]] & Markdown links"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_vault_and_backlinks(cx);
                                }))
                                .child("Refresh"),
                        ),
                )
                .when(backlinks.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(14.))
                            .py(px(4.))
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("No incoming links in workspace."),
                    )
                })
                .children(backlinks.into_iter().enumerate().map(|(bi, entry)| {
                    let path = PathBuf::from(&entry.source_file);
                    let line = entry.line;
                    let badge = match entry.kind {
                        crate::dialects::obsidian::BacklinkKind::Wikilink => "[[ ]]",
                        crate::dialects::obsidian::BacklinkKind::Embed => "![[ ]]",
                        crate::dialects::obsidian::BacklinkKind::MarkdownLink => "[md]",
                    };
                    div()
                        .id(("backlink-row", bi))
                        .w_full()
                        .px(px(12.))
                        .py(px(5.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg))
                        .tooltip(tip(format!("Open {}:L{line}", entry.source_rel)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if path.is_file() {
                                this.open_file_path(path.clone(), window, cx);
                                this.scroll_to_source_line(line, cx);
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.link)
                                        .truncate()
                                        .child(format!("{}:L{line}", entry.source_rel)),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .flex_shrink_0()
                                        .child(badge),
                                ),
                        )
                        .when(!entry.snippet.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .truncate()
                                    .child(entry.snippet),
                            )
                        })
                })),
        )
        // Unlinked Mentions section with 1-click Link conversion
        .child(
            div()
                .w_full()
                .mt(px(8.))
                .pt(px(8.))
                .border_t_1()
                .border_color(palette.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .px(px(12.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_muted)
                        .child(format!("UNLINKED MENTIONS ({unlinked_count})")),
                )
                .when(unlinked.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(14.))
                            .py(px(4.))
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("No unlinked mentions in vault."),
                    )
                })
                .children(unlinked.into_iter().enumerate().map(|(ui, mention)| {
                    let open_path = PathBuf::from(&mention.source_file);
                    let line = mention.line;
                    let mention_for_link = mention.clone();

                    div()
                        .id(("unlinked-row", ui))
                        .mx(px(8.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(palette.border_subtle)
                        .bg(palette.code_bg)
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.accent))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_file_path(open_path.clone(), window, cx);
                            this.scroll_to_source_line(line, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.fg_heading)
                                        .truncate()
                                        .child(format!("{} :L{}", mention.source_rel, line)),
                                )
                                .child(
                                    div()
                                        .id(("unlinked-convert", ui))
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(px(3.))
                                        .bg(palette.accent_soft)
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent)
                                        .cursor_pointer()
                                        .tooltip(tip(format!(
                                            "Convert \"{}\" to [[{}]]",
                                            mention.matched_text, mention.target_stem
                                        )))
                                        .hover(|s| s.bg(palette.accent).text_color(rgb(0xffffff)))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.convert_unlinked_mention(
                                                mention_for_link.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child("Link"),
                                ),
                        )
                        .when(!mention.snippet.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .truncate()
                                    .child(mention.snippet),
                            )
                        })
                })),
        )
        // Hierarchical Vault Tag Explorer (`#project/vmd` nested tree)
        .child(
            div()
                .w_full()
                .mt(px(8.))
                .pt(px(8.))
                .border_t_1()
                .border_color(palette.border_subtle)
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(12.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_muted)
                        .child(format!("VAULT TAGS ({vault_tags_count})")),
                )
                .when(vault_tags.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(14.))
                            .py(px(4.))
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("No #tags or frontmatter tags found in vault."),
                    )
                })
                .children(vault_tags.into_iter().enumerate().map(|(ti, row)| {
                    let indent = px(10. + (row.depth as f32 * 12.));
                    let tag_key = row.full_tag.to_ascii_lowercase();
                    let is_expanded = expanded_tags.contains(&tag_key);
                    let tag_for_toggle = row.full_tag.clone();
                    let tag_for_search = row.full_tag.clone();
                    let files = row.files;

                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .child(
                            div()
                                .id(("vault-tag-row", ti))
                                .h(px(24.))
                                .w_full()
                                .pl(indent)
                                .pr(px(8.))
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_xs()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.hover_bg))
                                .tooltip(tip(format!(
                                    "#{} ({} note(s)) — click to expand notes",
                                    row.full_tag, row.file_count
                                )))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_tag_expanded(&tag_for_toggle, cx);
                                }))
                                .child(
                                    Icon::new(if is_expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(px(11.))
                                    .text_color(palette.fg_muted),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_color(palette.accent)
                                        .child(format!("#{}", row.segment)),
                                )
                                .child(
                                    div()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded(px(8.))
                                        .bg(palette.inline_code_bg)
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .child(format!("{}", row.file_count)),
                                )
                                .child(
                                    div()
                                        .id(("vault-tag-search", ti))
                                        .p(px(2.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .tooltip(tip("Search vault for this tag"))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.search_for_tag(&tag_for_search, window, cx);
                                        }))
                                        .child(Icon::new(IconName::Search).size(px(10.))),
                                ),
                        )
                        .when(is_expanded, |el| {
                            let file_indent = px(26. + (row.depth as f32 * 12.));
                            el.children(files.into_iter().enumerate().map(|(fi, (rel, abs))| {
                                div()
                                    .id(("vault-tag-file", ti * 1000 + fi))
                                    .h(px(22.))
                                    .w_full()
                                    .pl(file_indent)
                                    .pr(px(8.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .tooltip(tip(rel.clone()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_file_path(abs.clone(), window, cx);
                                    }))
                                    .child(Icon::new(IconName::FileText).size(px(11.)))
                                    .child(div().flex_1().truncate().child(rel))
                            }))
                        })
                })),
        )
        .into_any_element()
}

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

fn render_explorer_prompt_card(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> Option<AnyElement> {
    let prompt = app.explorer_prompt.as_ref()?;
    let input = app.explorer_prompt_input.as_ref()?;
    let dir_name = prompt
        .target_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| prompt.target_dir.to_string_lossy().to_string());
    let (heading, confirm_label) = match prompt.kind {
        ExplorerPromptKind::NewNote => (format!("New note in {dir_name}"), "Create"),
        ExplorerPromptKind::NewOkfConcept => (
            format!("New OKF concept in {dir_name} (Title | Type)"),
            "Create",
        ),
        ExplorerPromptKind::NewFolder => (format!("New folder in {dir_name}"), "Create"),
        ExplorerPromptKind::Rename => (
            "Rename (auto-updates vault links)".to_string(),
            "Rename",
        ),
    };

    Some(
        div()
            .mx(px(8.))
            .my(px(6.))
            .p(px(8.))
            .rounded(px(5.))
            .border_1()
            .border_color(palette.accent)
            .bg(palette.code_bg)
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_heading)
                    .truncate()
                    .child(heading),
            )
            .child(Input::new(input))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(palette.fg_muted)
                            .child("Enter · Esc"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div()
                                    .id("explorer-prompt-cancel")
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded(px(3.))
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_explorer_prompt(window, cx);
                                    }))
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("explorer-prompt-ok")
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded(px(3.))
                                    .bg(palette.accent)
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.9))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_explorer_prompt(window, cx);
                                    }))
                                    .child(confirm_label),
                            ),
                    ),
            )
            .into_any_element(),
    )
}

/// VS Code / Obsidian-style right-click context menu for Explorer tree files and folders.
pub fn render_explorer_context_menu(
    app: &VmdApp,
    palette: &VmdPalette,
    viewport: Size<Pixels>,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some(menu) = app.explorer_context_menu.as_ref() else {
        return div().into_any_element();
    };
    let path = menu.path.clone();
    let is_dir = menu.is_dir;
    let is_md = !is_dir && crate::state::explorer::is_markdown_path(&path);
    let target_dir_for_create = if is_dir {
        path.clone()
    } else {
        path.parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| path.clone())
    };
    let parent_dir_for_rename = path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| path.clone());

    let menu_width = 248.0_f32;
    let est_height = 330.0_f32;
    let max_x = (f32::from(viewport.width) - menu_width - 8.0).max(8.0);
    let max_y = (f32::from(viewport.height) - est_height - 8.0).max(8.0);
    let left = f32::from(menu.position.x).clamp(8.0, max_x);
    let top = f32::from(menu.position.y).clamp(8.0, max_y);

    let sep = |palette: &VmdPalette| {
        div()
            .my(px(4.))
            .mx(px(8.))
            .h(px(1.))
            .bg(palette.border_subtle)
    };

    let p_open = path.clone();
    let is_bookmarked = !is_dir && app.bookmarks.is_bookmarked(&path);
    let p_bookmark = path.clone();
    let is_okf_bundle = app.okf_bundle.is_some();
    let p_new_note_dir = target_dir_for_create.clone();
    let p_new_okf_dir = target_dir_for_create.clone();
    let p_new_folder_dir = target_dir_for_create;
    let p_dup = path.clone();
    let p_wiki = path.clone();
    let p_okf_link = path.clone();
    let p_rename = path.clone();
    let p_copy_abs = path.clone();
    let p_copy_rel = path.clone();
    let p_reveal = path.clone();
    let p_delete = path;

    div()
        .id("explorer-context-menu-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_explorer_context_menu(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                this.close_explorer_context_menu(cx);
            }),
        )
        .child(
            div()
                .id("explorer-context-menu-card")
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(menu_width))
                .py(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.sidebar_bg)
                .shadow_lg()
                .flex()
                .flex_col()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }),
                )
                .when(!is_dir, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-open",
                        IconName::FileText,
                        "Open",
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, window, cx| {
                            this.close_explorer_context_menu(cx);
                            this.open_file_path(p_open.clone(), window, cx);
                        }),
                    ))
                })
                .child(explorer_menu_item(
                    "exp-ctx-new-note",
                    IconName::Plus,
                    if is_dir { "New Note Here…" } else { "New Note…" },
                    Some("Ctrl+Shift+N"),
                    false,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.start_explorer_prompt(
                            ExplorerPromptKind::NewNote,
                            p_new_note_dir.clone(),
                            None,
                            window,
                            cx,
                        );
                    }),
                ))
                .when(is_okf_bundle, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-new-okf-concept",
                        IconName::Plus,
                        "New OKF Concept…",
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, window, cx| {
                            this.start_explorer_prompt(
                                ExplorerPromptKind::NewOkfConcept,
                                p_new_okf_dir.clone(),
                                None,
                                window,
                                cx,
                            );
                        }),
                    ))
                })
                .child(explorer_menu_item(
                    "exp-ctx-new-folder",
                    IconName::Folder,
                    if is_dir {
                        "New Folder Here…"
                    } else {
                        "New Folder…"
                    },
                    None,
                    false,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.start_explorer_prompt(
                            ExplorerPromptKind::NewFolder,
                            p_new_folder_dir.clone(),
                            None,
                            window,
                            cx,
                        );
                    }),
                ))
                .when(!is_dir, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-bookmark",
                        IconName::Star,
                        if is_bookmarked {
                            "Remove Bookmark"
                        } else {
                            "Bookmark Note"
                        },
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_bookmark_path(&p_bookmark, cx);
                        }),
                    ))
                })
                .when(!is_dir, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-duplicate",
                        IconName::Copy,
                        "Duplicate",
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, window, cx| {
                            this.duplicate_explorer_file(p_dup.clone(), window, cx);
                        }),
                    ))
                })
                .child(sep(palette))
                .child(explorer_menu_item(
                    "exp-ctx-rename",
                    IconName::FileText,
                    if is_md {
                        "Rename (updates links)…"
                    } else {
                        "Rename…"
                    },
                    Some("F2"),
                    false,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.start_explorer_prompt(
                            ExplorerPromptKind::Rename,
                            parent_dir_for_rename.clone(),
                            Some(p_rename.clone()),
                            window,
                            cx,
                        );
                    }),
                ))
                .when(is_md && is_okf_bundle, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-copy-okf-link",
                        IconName::Copy,
                        "Copy OKF Link (/dir/file.md)",
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.copy_explorer_okf_link(&p_okf_link, cx);
                        }),
                    ))
                })
                .when(is_md, |el| {
                    el.child(explorer_menu_item(
                        "exp-ctx-copy-wikilink",
                        IconName::Copy,
                        "Copy [[Wikilink]]",
                        None,
                        false,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.copy_explorer_wikilink(&p_wiki, cx);
                        }),
                    ))
                })
                .child(explorer_menu_item(
                    "exp-ctx-copy-path",
                    IconName::Copy,
                    "Copy Path",
                    None,
                    false,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_explorer_path(&p_copy_abs, false, cx);
                    }),
                ))
                .child(explorer_menu_item(
                    "exp-ctx-copy-rel",
                    IconName::Copy,
                    "Copy Relative Path",
                    None,
                    false,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_explorer_path(&p_copy_rel, true, cx);
                    }),
                ))
                .child(explorer_menu_item(
                    "exp-ctx-reveal",
                    IconName::ExternalLink,
                    "Reveal in File Explorer",
                    None,
                    false,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.reveal_path_in_file_explorer(&p_reveal, cx);
                    }),
                ))
                .child(sep(palette))
                .child(explorer_menu_item(
                    "exp-ctx-delete",
                    IconName::Close,
                    "Move to Recycle Bin",
                    None,
                    true,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.delete_explorer_path(p_delete.clone(), window, cx);
                    }),
                )),
        )
        .into_any_element()
}

fn explorer_menu_item(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    shortcut: Option<&'static str>,
    danger: bool,
    palette: &VmdPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .mx(px(4.))
        .px(px(8.))
        .h(px(26.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .text_xs()
        .text_color(if danger { palette.danger } else { palette.fg })
        .cursor_pointer()
        .hover(move |s| {
            if danger {
                s.bg(palette.danger).text_color(rgb(0xffffff))
            } else {
                s.bg(palette.accent).text_color(rgb(0xffffff))
            }
        })
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(Icon::new(icon).size(px(12.)))
                .child(div().truncate().child(label)),
        )
        .when_some(shortcut, |el, sc| {
            el.child(
                div()
                    .text_size(px(10.))
                    .opacity(0.75)
                    .flex_shrink_0()
                    .child(sc),
            )
        })
}
