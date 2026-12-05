use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{CloseTabAction, ModeEdit, ModeSplit, ModeView, NewFileAction, SaveFileAction, VmdApp};
use crate::state::ViewMode;
use crate::ui::{VmdPalette, tip, tip_action};

pub fn render_tab_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_idx = app.active_tab_index;
    let active_mode = app.active_tab().map(|t| t.mode);
    let active_dirty = app.active_tab().is_some_and(|t| t.is_dirty());
    let active_has_path = app.active_tab().is_some_and(|t| t.path.is_some());

    let tabs_data: Vec<(usize, u64, String, String, bool)> = app
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let full_path = t
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("{} (unsaved)", t.title));
            (i, t.id, t.title.clone(), full_path, t.is_dirty())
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
            // Scrollable left tab strip
            div()
                .flex()
                .items_center()
                .flex_1()
                .h_full()
                .overflow_hidden()
                .children(tabs_data.into_iter().map(|(idx, tab_id, title, full_path, dirty)| {
                    let is_active = active_idx == Some(idx);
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
                        .tooltip(tip(full_path))
                        .hover(|s| {
                            if is_active {
                                s
                            } else {
                                s.bg(palette.hover_bg).text_color(palette.fg)
                            }
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_tab(idx, window, cx);
                        }))
                        .child(
                            Icon::new(IconName::FileText)
                                .size(px(13.))
                                .text_color(if is_active {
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
                }))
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
            // Right toolbar: View / Split / Edit switcher + Save + Reload
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .flex_shrink_0()
                .when_some(active_mode, |el, mode| {
                    el.child(render_mode_switcher(mode, palette, cx))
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
