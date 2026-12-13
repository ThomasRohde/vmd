use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    CloseSidePaneAction, CloseTabAction, CopyAgentContext, CopyReviewPrompt, GoToHeadingAction,
    ModeEdit, ModeSplit, ModeView, NavBackAction, NavForwardAction, NewFileAction,
    NextExternalChange, OpenTablePickerAction, OpenToSideAction, SaveFileAction, SidebarTab,
    ToggleBookmarkAction, VmdApp,
};
use crate::state::ViewMode;
use crate::ui::palette::PaletteMode;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::workspace::{approx_tokens, extract_file_tasks};

pub fn render_tab_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_idx = app.active_tab_index;
    let secondary_idx = app.secondary_tab_index;
    let active_mode = app.active_tab().map(|t| t.mode);
    let active_dirty = app.active_tab().is_some_and(|t| t.is_dirty());
    let active_has_path = app.active_tab().is_some_and(|t| t.path.is_some());
    let can_back = app.nav_history.can_go_back();
    let can_forward = app.nav_history.can_go_forward();

    let tabs_data: Vec<(usize, u64, String, String, bool, usize, bool)> = app
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let full_path = t
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("{} (unsaved)", t.title));
            (
                i,
                t.id,
                t.title.clone(),
                full_path,
                t.is_dirty(),
                t.changed_block_indices.len(),
                t.disk_conflict,
            )
        })
        .collect();

    div()
        .h(px(36.))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .bg(palette.tab_bar_bg)
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .h_full()
                .overflow_hidden()
                // Back / Forward document navigation controls (`Alt+Left` / `Alt+Right`)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(1.))
                        .px(px(6.))
                        .h_full()
                        .border_r_1()
                        .border_color(palette.border_subtle)
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("tabbar-nav-back")
                                .size(px(22.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .when(can_back, |el| {
                                    el.cursor_pointer()
                                        .tooltip(tip_action("Go Back", NavBackAction))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.navigate_back(window, cx);
                                        }))
                                })
                                .when(!can_back, |el| el.opacity(0.35).cursor_default())
                                .child(Icon::new(IconName::ChevronLeft).size(px(13.))),
                        )
                        .child(
                            div()
                                .id("tabbar-nav-forward")
                                .size(px(22.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .when(can_forward, |el| {
                                    el.cursor_pointer()
                                        .tooltip(tip_action("Go Forward", NavForwardAction))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.navigate_forward(window, cx);
                                        }))
                                })
                                .when(!can_forward, |el| el.opacity(0.35).cursor_default())
                                .child(Icon::new(IconName::ChevronRight).size(px(13.))),
                        ),
                )
                .children(tabs_data.into_iter().map(
                    |(idx, tab_id, title, full_path, dirty, ext_changes, conflict)| {
                        let is_active = active_idx == Some(idx);
                        let is_secondary = secondary_idx == Some(idx);
                        div()
                            .id(("tab", tab_id))
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(12.))
                            .border_r_1()
                            .border_color(palette.border_subtle)
                            .bg(if is_active {
                                palette.tab_active_bg
                            } else {
                                palette.tab_inactive_bg
                            })
                            .when(is_active, |el| {
                                el.border_t_2().border_color(palette.accent)
                            })
                            .text_color(if is_active {
                                palette.fg_heading
                            } else {
                                palette.fg_muted
                            })
                            .text_xs()
                            .cursor_pointer()
                            .tooltip(tip(format!("{full_path}  (Alt+Click to open to the side)")))
                            .hover(|s| {
                                if is_active {
                                    s
                                } else {
                                    s.bg(palette.hover_bg).text_color(palette.fg)
                                }
                            })
                            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                                if ev.modifiers().alt {
                                    this.open_tab_to_side(idx, window, cx);
                                } else {
                                    this.select_tab(idx, window, cx);
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                                    cx.stop_propagation();
                                    this.open_tab_context_menu(idx, ev.position, cx);
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(idx, window, cx);
                                }),
                            )
                            .child(
                                Icon::new(IconName::FileText)
                                    .size(px(13.))
                                    .text_color(if conflict {
                                        palette.warning
                                    } else if is_active {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    }),
                            )
                            .child(
                                div()
                                    .max_w(px(180.))
                                    .truncate()
                                    .font_weight(if is_active {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(title),
                            )
                            .when(is_secondary, |el| {
                                el.child(
                                    div()
                                        .px(px(4.))
                                        .rounded(px(3.))
                                        .bg(palette.accent_soft)
                                        .text_size(px(9.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent)
                                        .child("Side"),
                                )
                            })
                            .when(ext_changes > 0 && !dirty, |el| {
                                el.child(
                                    div()
                                        .px(px(4.))
                                        .rounded(px(3.))
                                        .bg(rgba(0x3fb95026))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.success)
                                        .child(format!("+{ext_changes}")),
                                )
                            })
                            .when(dirty, |el| {
                                el.child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .bg(palette.dirty_dot),
                                )
                            })
                            .child(
                                div()
                                    .id(("tab-close", tab_id))
                                    .ml(px(2.))
                                    .p(px(2.))
                                    .rounded(px(3.))
                                    .tooltip(tip_action("Close Tab", CloseTabAction))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_tab(idx, window, cx);
                                    }))
                                    .child(Icon::new(IconName::Close).size(px(11.))),
                            )
                    },
                ))
                .child(
                    div()
                        .id("new-tab-btn")
                        .ml(px(4.))
                        .size(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip_action("New Markdown Tab", NewFileAction))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.new_untitled_tab(window, cx);
                        }))
                        .child(Icon::new(IconName::Plus).size(px(14.))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .flex_shrink_0()
                .when_some(active_mode, |el, mode| {
                    let dual_open = secondary_idx.is_some();
                    el.child(render_mode_switcher(mode, palette, cx))
                        .child(
                            div()
                                .id("tabbar-dual-side-btn")
                                .h(px(24.))
                                .px(px(7.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .rounded(px(4.))
                                .text_xs()
                                .cursor_pointer()
                                .bg(if dual_open {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_color(if dual_open {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .when(dual_open, |el| {
                                    el.tooltip(tip_action(
                                        "Close Side-by-Side Comparison Pane",
                                        CloseSidePaneAction,
                                    ))
                                })
                                .when(!dual_open, |el| {
                                    el.tooltip(tip_action(
                                        "Compare Two Documents Side-by-Side (or Alt+Click any tab)",
                                        OpenToSideAction,
                                    ))
                                })
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if dual_open {
                                        this.close_side_pane(window, cx);
                                    } else {
                                        this.open_active_or_next_to_side(window, cx);
                                    }
                                }))
                                .child(Icon::new(IconName::LayoutDashboard).size(px(12.)))
                                .child(if dual_open { "Side ●" } else { "Side" }),
                        )
                        .child(
                            div()
                                .id("tabbar-insert-table-btn")
                                .h(px(24.))
                                .px(px(7.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .rounded(px(4.))
                                .text_xs()
                                .cursor_pointer()
                                .bg(if app.table_picker_open {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_color(if app.table_picker_open {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .tooltip(tip_action(
                                    "Insert Table (Interactive Hover Grid Picker)",
                                    OpenTablePickerAction,
                                ))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_table_picker(cx);
                                }))
                                .child(Icon::empty().path("icons/grid-2x2-plus.svg").size(px(13.)))
                                .child("Table"),
                        )
                        .when(active_has_path, |el| {
                            el.child(
                                div()
                                    .id("reload-file-btn")
                                    .h(px(24.))
                                    .px(px(6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .rounded(px(4.))
                                    .text_xs()
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip("Reload file from disk"))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reload_active_tab(window, cx);
                                    }))
                                    .child(Icon::new(IconName::RefreshCw).size(px(13.))),
                            )
                        })
                        .child(
                            div()
                                .id("save-file-btn")
                                .h(px(24.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .rounded(px(4.))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .cursor_pointer()
                                .tooltip(tip_action(
                                    if active_dirty {
                                        "Save changes"
                                    } else {
                                        "Save file"
                                    },
                                    SaveFileAction,
                                ))
                                .bg(if active_dirty {
                                    palette.accent
                                } else {
                                    palette.hover_bg
                                })
                                .text_color(if active_dirty {
                                    rgb(0xffffff).into()
                                } else {
                                    palette.fg_muted
                                })
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_active_tab(window, cx);
                                }))
                                .child("Save"),
                        )
                }),
        )
}

/// VS Code-style Document Breadcrumb & Agent Sidecar Bar below the tab strip.
pub fn render_breadcrumb_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some(tab) = app.active_tab() else {
        return div().into_any_element();
    };

    let folder_name = app.explorer.root_name();
    let title = tab.title.clone();
    let active_path_for_bm = tab.path.clone();
    let is_bookmarked = active_path_for_bm
        .as_deref()
        .is_some_and(|p| app.bookmarks.is_bookmarked(p));
    let current_heading = app.current_viewport_heading(tab);
    let tokens = approx_tokens(&tab.content);
    let changed_count = tab.changed_block_indices.len();

    let tasks = extract_file_tasks(&title, &tab.content, &tab.parsed);
    let tasks_total = tasks.len();
    let tasks_done = tasks.iter().filter(|t| t.checked).count();

    let open_reviews = if let Some(p) = &tab.path {
        app.reviews.open_comments(Some(p)).len()
    } else {
        0
    };
    let total_open_reviews = app.reviews.open_comments(None).len();

    div()
        .h(px(28.))
        .w_full()
        .px(px(14.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .bg(palette.editor_bg)
        .border_b_1()
        .border_color(palette.border_subtle)
        .text_xs()
        .child(
            // Left breadcrumb trail
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .overflow_hidden()
                .when_some(folder_name, |el, folder| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(palette.fg_muted)
                            .child(Icon::new(IconName::Folder).size(px(12.)))
                            .child(folder),
                    )
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(11.))
                            .text_color(palette.fg_muted),
                    )
                })
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg)
                        .truncate()
                        .child(title),
                )
                .when_some(active_path_for_bm, |el, bm_path| {
                    el.child(
                        div()
                            .id("breadcrumb-toggle-bookmark")
                            .p(px(2.))
                            .rounded(px(3.))
                            .cursor_pointer()
                            .text_color(if is_bookmarked {
                                palette.dirty_dot
                            } else {
                                palette.fg_muted
                            })
                            .tooltip(tip_action(
                                if is_bookmarked {
                                    "Bookmarked — click to remove"
                                } else {
                                    "Bookmark this note"
                                },
                                ToggleBookmarkAction,
                            ))
                            .hover(|s| s.bg(palette.hover_bg).text_color(palette.dirty_dot))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_bookmark_path(&bm_path, cx);
                            }))
                            .child(Icon::new(IconName::Star).size(px(12.))),
                    )
                })
                .when_some(current_heading, |el, heading| {
                    el.child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(11.))
                            .text_color(palette.fg_muted),
                    )
                    .child(
                        div()
                            .id("breadcrumb-heading-jump")
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(palette.fg_muted)
                            .cursor_pointer()
                            .tooltip(tip_action(
                                "Jump to any heading in this document (@)",
                                GoToHeadingAction,
                            ))
                            .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg_heading))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteMode::QuickOpen, "@", window, cx);
                            }))
                            .child(format!("§ {heading}")),
                    )
                }),
        )
        .child(
            // Right agent & live-diff pills
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_shrink_0()
                // Live external change badge + Next/Clear controls
                .when(changed_count > 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(7.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(rgba(0x3fb95022))
                            .text_size(px(11.))
                            .text_color(palette.success)
                            .child(
                                div()
                                    .id("breadcrumb-next-change")
                                    .cursor_pointer()
                                    .tooltip(tip_action(
                                        "Jump to next block updated externally on disk",
                                        NextExternalChange,
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.jump_external_change(true, cx);
                                    }))
                                    .child(format!("● {changed_count} live change(s) ▾")),
                            )
                            .child(
                                div()
                                    .id("breadcrumb-clear-diff")
                                    .ml(px(2.))
                                    .cursor_pointer()
                                    .tooltip(tip("Clear live diff gutter markers"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_active_diff_markers(cx);
                                    }))
                                    .child(Icon::new(IconName::Close).size(px(10.))),
                            ),
                    )
                })
                // Review comments pill -> Copy Agent Prompt
                .when(total_open_reviews > 0, |el| {
                    let label = if open_reviews > 0 {
                        format!("{open_reviews} review(s) · Copy Prompt")
                    } else {
                        format!("{total_open_reviews} review(s) · Copy Prompt")
                    };
                    el.child(
                        div()
                            .id("breadcrumb-copy-reviews")
                            .px(px(7.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(palette.review_bg)
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.review_accent)
                            .cursor_pointer()
                            .tooltip(tip_action(
                                "Copy anchored human review comments as a structured agent prompt",
                                CopyReviewPrompt,
                            ))
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_review_prompt_to_clipboard(false, cx);
                            }))
                            .child(label),
                    )
                })
                // Task progress pill
                .when(tasks_total > 0, |el| {
                    el.child(
                        div()
                            .id("breadcrumb-tasks-pill")
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(11.))
                            .text_color(if tasks_done == tasks_total {
                                palette.success
                            } else {
                                palette.fg_muted
                            })
                            .cursor_pointer()
                            .tooltip(tip("Open Tasks & Human Review sidebar"))
                            .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_sidebar_tab(SidebarTab::TasksAndReview, window, cx);
                            }))
                            .child(Icon::new(IconName::CircleCheck).size(px(11.)))
                            .child(format!("{tasks_done}/{tasks_total}")),
                    )
                })
                // Token count + Copy @Context pill
                .child(
                    div()
                        .id("breadcrumb-copy-agent-ctx")
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.))
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip_action(
                            "Copy @file context with token budget for AI coding agent",
                            CopyAgentContext,
                        ))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy_active_doc_agent_context(cx);
                        }))
                        .child(Icon::new(IconName::Copy).size(px(11.)))
                        .child(format!("~{tokens} tok · @Copy")),
                ),
        )
        .into_any_element()
}

/// Non-destructive external disk conflict banner shown when an agent modifies a dirty tab.
pub fn render_conflict_banner(
    _app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(14.))
        .py(px(7.))
        .bg(rgba(0xd2992222))
        .border_b_1()
        .border_color(palette.warning)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(palette.fg_heading)
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(14.))
                        .text_color(palette.warning),
                )
                .child("This file changed on disk externally while you have unsaved edits."),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .id("conflict-accept-disk")
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .bg(palette.accent)
                        .text_color(rgb(0xffffff))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.accept_disk_conflict(window, cx);
                        }))
                        .child("Load Disk Version"),
                )
                .child(
                    div()
                        .id("conflict-keep-mine")
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.code_header_bg)
                        .text_color(palette.fg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save_active_tab(window, cx);
                        }))
                        .child("Overwrite with Mine"),
                )
                .child(
                    div()
                        .id("conflict-dismiss")
                        .p(px(3.))
                        .rounded(px(3.))
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dismiss_disk_conflict(cx);
                        }))
                        .child(Icon::new(IconName::Close).size(px(12.))),
                ),
        )
}

fn render_mode_switcher(
    current: ViewMode,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let items = [
        (ViewMode::View, IconName::Eye, "View"),
        (ViewMode::Split, IconName::LayoutDashboard, "Split"),
        (ViewMode::Edit, IconName::SquareTerminal, "Edit"),
    ];

    div()
        .flex()
        .items_center()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(5.))
        .bg(if palette.dark {
            rgb(0x1b1b1c)
        } else {
            rgb(0xdfdfdf)
        })
        .border_1()
        .border_color(palette.border_subtle)
        .children(items.into_iter().map(|(mode, icon, label)| {
            let active = current == mode;
            let el = div()
                .id(("mode-btn", mode as usize))
                .h(px(22.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(px(4.))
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
                    this.set_view_mode(mode, window, cx);
                }))
                .child(Icon::new(icon).size(px(12.)))
                .child(label);

            match mode {
                ViewMode::View => el.tooltip(tip_action("Reading View Mode", ModeView)),
                ViewMode::Split => el.tooltip(tip_action("Split Editor & Live Preview", ModeSplit)),
                ViewMode::Edit => el.tooltip(tip_action("Raw Markdown Editor", ModeEdit)),
            }
        }))
}

/// VS Code-style right-click context menu for open document tabs.
pub fn render_tab_context_menu(
    app: &VmdApp,
    palette: &VmdPalette,
    viewport: Size<Pixels>,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some(menu) = app.tab_context_menu else {
        return div().into_any_element();
    };
    let idx = menu.tab_index;
    let Some(tab) = app.tabs.get(idx) else {
        return div().into_any_element();
    };

    let tab_count = app.tabs.len();
    let is_active = app.active_tab_index == Some(idx);
    let is_secondary = app.secondary_tab_index == Some(idx);
    let tab_path = tab.path.clone();
    let has_path = tab_path.is_some();
    let is_bookmarked = tab_path
        .as_deref()
        .is_some_and(|p| app.bookmarks.is_bookmarked(p));
    let has_others = tab_count > 1;
    let has_right = idx + 1 < tab_count;
    let has_saved_tabs = app.tabs.iter().any(|t| !t.is_dirty());

    let menu_width = 240.0_f32;
    let est_height = 365.0_f32;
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

    div()
        .id("tab-context-menu-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_tab_context_menu(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                this.close_tab_context_menu(cx);
            }),
        )
        .child(
            div()
                .id("tab-context-menu-card")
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
                // Group 0: Side-by-side comparison
                .child(tab_menu_item(
                    "tab-ctx-open-side",
                    IconName::LayoutDashboard,
                    if is_secondary {
                        "Close Side Pane"
                    } else {
                        "Open to the Side"
                    },
                    Some("Alt+Click"),
                    true,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        if is_secondary {
                            this.close_side_pane(window, cx);
                        } else {
                            this.open_tab_to_side(idx, window, cx);
                        }
                    }),
                ))
                .child(sep(palette))
                // Group 1: Tab close operations
                .child(tab_menu_item(
                    "tab-ctx-close",
                    IconName::Close,
                    "Close",
                    is_active.then_some("Ctrl+W"),
                    true,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.close_tab(idx, window, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-close-others",
                    IconName::Close,
                    "Close Others",
                    None,
                    has_others,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.close_other_tabs(idx, window, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-close-right",
                    IconName::ChevronRight,
                    "Close to the Right",
                    None,
                    has_right,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.close_tabs_to_right(idx, window, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-close-saved",
                    IconName::Check,
                    "Close Saved",
                    None,
                    has_saved_tabs,
                    palette,
                    cx.listener(|this, _, window, cx| {
                        this.close_saved_tabs(window, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-close-all",
                    IconName::Close,
                    "Close All",
                    None,
                    tab_count > 0,
                    palette,
                    cx.listener(|this, _, window, cx| {
                        this.close_all_tabs(window, cx);
                    }),
                ))
                .child(sep(palette))
                // Group 2: Path, Explorer & Agent actions
                .child(tab_menu_item(
                    "tab-ctx-copy-path",
                    IconName::Copy,
                    "Copy Path",
                    None,
                    has_path,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_tab_path(idx, false, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-copy-rel-path",
                    IconName::Copy,
                    "Copy Relative Path",
                    None,
                    has_path,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_tab_path(idx, true, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-copy-agent",
                    IconName::FileText,
                    "Copy @Context for Agent",
                    is_active.then_some("Ctrl+Shift+C"),
                    true,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_tab_agent_context(idx, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-reveal-explorer",
                    IconName::ExternalLink,
                    "Reveal in File Explorer",
                    None,
                    has_path,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.reveal_tab_in_file_explorer(idx, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-reveal-sidebar",
                    IconName::FolderOpen,
                    "Reveal in Sidebar Explorer",
                    None,
                    has_path,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.reveal_tab_in_sidebar(idx, window, cx);
                    }),
                ))
                .child(sep(palette))
                // Group 3: Document actions
                .child(tab_menu_item(
                    "tab-ctx-bookmark",
                    IconName::Star,
                    if is_bookmarked {
                        "Remove Bookmark"
                    } else {
                        "Bookmark Note"
                    },
                    is_active.then_some("Ctrl+D"),
                    has_path,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(p) = tab_path.clone() {
                            this.toggle_bookmark_path(&p, cx);
                        }
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-save",
                    IconName::Check,
                    "Save",
                    is_active.then_some("Ctrl+S"),
                    true,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.save_tab_at(idx, window, cx);
                    }),
                ))
                .child(tab_menu_item(
                    "tab-ctx-reload",
                    IconName::RefreshCw,
                    "Reload from Disk",
                    None,
                    has_path,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        this.reload_tab_at(idx, window, cx);
                    }),
                )),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn tab_menu_item(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    shortcut: Option<&'static str>,
    enabled: bool,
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
        .when(enabled, |el| {
            el.text_color(palette.fg)
                .cursor_pointer()
                .hover(|s| s.bg(palette.accent).text_color(rgb(0xffffff)))
                .on_click(on_click)
        })
        .when(!enabled, |el| {
            el.text_color(palette.fg_muted)
                .opacity(0.45)
                .cursor_default()
        })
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
