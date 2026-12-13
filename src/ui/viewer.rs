use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    ActivePane, LightboxContent, NewFileAction, OpenCommandPalette, OpenFileAction,
    OpenFolderAction, ReviewDraftTarget, ToggleFloatingTocAction, VmdApp,
    compute_active_heading_index,
};
use crate::cli::heading_slug;
use crate::diagrams::{DiagramCacheKey, DiagramEntry};
use crate::markdown::{
    AlertKind, Block, BlockKind, ColumnAlign, DiagramDialect, FootnoteDef, Frontmatter, Inline,
    ListItem, Table, build_code_runs, highlight_code_block, language_label,
};
use crate::state::{BlockChangeKind, DocumentTab, ReviewComment, ViewMode};
use crate::ui::palette::PaletteMode;
use crate::ui::sidebar::short_path_label;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::workspace::byte_offset_to_line;

/// Renders the GPU-accelerated Markdown reading surface for the primary active tab.
pub fn render_markdown_viewer(
    app: &VmdApp,
    tab: &DocumentTab,
    palette: &VmdPalette,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    render_markdown_viewer_for_pane(app, tab, &tab.viewer_scroll, false, palette, window, cx)
}

/// Renders the GPU-accelerated Markdown reading surface for either the primary or
/// secondary side-by-side comparison pane with an independent scroll handle and salted IDs.
pub fn render_markdown_viewer_for_pane(
    app: &VmdApp,
    tab: &DocumentTab,
    scroll_handle: &ScrollHandle,
    is_secondary: bool,
    palette: &VmdPalette,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let highlight_theme = cx.theme().highlight_theme.clone();
    let mono_font = cx.theme().mono_font_family.clone();
    let ui_font = cx.theme().font_family.clone();
    let base_font = Font {
        family: ui_font,
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };
    let code_font = Font {
        family: mono_font,
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };

    let file_reviews: Vec<ReviewComment> = tab
        .path
        .as_deref()
        .map(|p| app.reviews.comments_for_file(p, true))
        .unwrap_or_default();

    let active_find_block = if !is_secondary && app.find_open && !app.find_matches.is_empty() {
        app.find_matches.get(app.find_cursor).copied()
    } else {
        None
    };

    let mut content_children: Vec<AnyElement> = Vec::with_capacity(tab.parsed.blocks.len() + 2);

    if tab.parsed.frontmatter.is_some() || (!is_secondary && app.frontmatter_add_open) {
        if app.settings.dialect_okf
            && let Some(fm) = tab.parsed.frontmatter.as_ref()
        {
            let okf_meta = crate::dialects::okf::parse_okf_frontmatter(fm);
            if okf_meta.is_okf_concept() {
                let concept_id = tab.path.as_deref().and_then(|p| {
                    let root = app
                        .okf_bundle
                        .as_ref()
                        .map(|b| b.root.as_path())
                        .or(app.explorer.root.as_deref())?;
                    let rel = p.strip_prefix(root).ok()?;
                    let slash = rel.to_string_lossy().replace('\\', "/");
                    Some(format!("/{}", crate::dialects::okf::concept_id_from_rel(&slash)))
                });
                content_children.push(
                    render_okf_concept_card(&okf_meta, concept_id, palette, cx).into_any_element(),
                );
            }
        }
        if !is_secondary {
            content_children.push(
                render_frontmatter(
                    app,
                    tab.parsed.frontmatter.as_ref(),
                    &tab.content,
                    tab.frontmatter_expanded,
                    palette,
                    cx,
                )
                .into_any_element(),
            );
        }
    }

    let mut current_heading: Option<String> = None;

    for (block_idx, block) in tab.parsed.blocks.iter().enumerate() {
        if let BlockKind::Heading { inlines, .. } = &block.kind {
            current_heading = Some(Inline::plain_text(inlines));
        }

        let start_line = byte_offset_to_line(&tab.content, block.source_range.start);
        let next_start_line = tab
            .parsed
            .blocks
            .get(block_idx + 1)
            .map(|nb| byte_offset_to_line(&tab.content, nb.source_range.start))
            .unwrap_or(usize::MAX);
        let end_line = byte_offset_to_line(
            &tab.content,
            block.source_range.end.min(tab.content.len()),
        )
        .max(start_line);

        let id_salt: usize = if is_secondary { 400_000 } else { 0 };
        let rendered_core = render_block(
            app,
            tab,
            block,
            block_idx + id_salt,
            0,
            current_heading.as_deref(),
            start_line,
            end_line,
            palette,
            &base_font,
            &code_font,
            &highlight_theme,
            window,
            cx,
        );

        let diff_kind = if !is_secondary && app.settings.show_diff_gutter {
            tab.block_changes.get(&block_idx).copied()
        } else {
            None
        };
        let is_find_match = !is_secondary && app.find_open && app.find_matches.contains(&block_idx);
        let is_active_find = active_find_block == Some(block_idx);

        // Attach any human review annotations anchored to lines within this block's span
        let block_reviews: Vec<ReviewComment> = if is_secondary {
            Vec::new()
        } else {
            file_reviews
                .iter()
                .filter(|r| r.start_line >= start_line && r.start_line < next_start_line)
                .cloned()
                .collect()
        };
        let has_draft = !is_secondary
            && app
                .review_draft
                .as_ref()
                .is_some_and(|d| d.block_idx == block_idx);

        let review_cards: Vec<AnyElement> = block_reviews
            .into_iter()
            .map(|rev| render_inline_review_card(rev, palette, cx).into_any_element())
            .collect();
        let draft_el: Option<AnyElement> =
            has_draft.then(|| render_review_composer(app, palette, cx).into_any_element());

        let wrapped = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.set_active_pane(
                        if is_secondary {
                            ActivePane::Secondary
                        } else {
                            ActivePane::Primary
                        },
                        cx,
                    );
                    if ev.click_count == 2 {
                        cx.stop_propagation();
                        if is_secondary {
                            this.handle_secondary_block_double_click(start_line, window, cx);
                        } else {
                            this.handle_viewer_block_double_click(start_line, window, cx);
                        }
                    }
                }),
            )
            .when_some(diff_kind, |el, kind| {
                let (bar_color, label) = match kind {
                    BlockChangeKind::Added => (palette.success, "+ Agent Added"),
                    BlockChangeKind::Modified => (palette.warning, "~ Agent Modified"),
                };
                let can_revert = tab.last_accepted_content.is_some();
                el.pl(px(10.)).border_l_3().border_color(bar_color).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .pb(px(2.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(bar_color)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .child(
                                    div()
                                        .id(("inline-accept-block", block_idx))
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(px(3.))
                                        .bg(rgba(0x3fb95022))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.success)
                                        .cursor_pointer()
                                        .tooltip(tip("Accept this live edit and clear its diff marker"))
                                        .hover(|s| s.opacity(0.85))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.accept_live_block_change(block_idx, cx);
                                        }))
                                        .child("Accept"),
                                )
                                .when(can_revert, |row| {
                                    row.child(
                                        div()
                                            .id(("inline-revert-block", block_idx))
                                            .px(px(6.))
                                            .py(px(1.))
                                            .rounded(px(3.))
                                            .bg(rgba(0xf14c4c22))
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.danger)
                                            .cursor_pointer()
                                            .tooltip(tip("Revert only this block back to pre-agent content"))
                                            .hover(|s| s.opacity(0.85))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.revert_live_block_change(block_idx, window, cx);
                                            }))
                                            .child("Revert"),
                                    )
                                })
                                .child(
                                    div()
                                        .id(("inline-open-diff", block_idx))
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(px(3.))
                                        .bg(palette.code_bg)
                                        .border_1()
                                        .border_color(palette.border_subtle)
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip("Open full Rich Diff view (Ctrl+Alt+D)"))
                                        .hover(|s| s.border_color(palette.accent).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_diff_view(
                                                Some(crate::git::DiffBaseline::LiveAgent),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child("Diff"),
                                ),
                        ),
                )
            })
            .when(is_find_match, |el| {
                el.px(px(8.))
                    .py(px(4.))
                    .rounded(px(5.))
                    .bg(if is_active_find {
                        palette.accent_soft
                    } else {
                        rgba(0xd2992218).into()
                    })
                    .border_1()
                    .border_color(if is_active_find {
                        palette.accent
                    } else {
                        palette.warning
                    })
            })
            .child(rendered_core)
            .children(review_cards)
            .children(draft_el);

        content_children.push(wrapped.into_any_element());
    }

    if !tab.parsed.footnotes.is_empty() {
        content_children.push(
            render_footnotes(
                app,
                tab,
                &tab.parsed.footnotes,
                palette,
                &base_font,
                &code_font,
                &highlight_theme,
                window,
                cx,
            )
            .into_any_element(),
        );
    }

    let cur_scroll_y = f32::from(scroll_handle.offset().y).abs();
    let max_scroll_y = f32::from(scroll_handle.max_offset().y).abs();
    let scroll_ratio = if max_scroll_y > 1.0 {
        (cur_scroll_y / max_scroll_y).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let progress_pct = (scroll_ratio * 100.0).round() as u32;

    let viewport = window.viewport_size();
    let viewer_w = {
        let bounds_w = f32::from(scroll_handle.bounds().size.width);
        if bounds_w > 120.0 {
            bounds_w
        } else {
            let win_w = f32::from(viewport.width);
            let side_chrome = if app.zen_mode {
                0.0
            } else {
                42.0 + if app.sidebar_open { 260.0 } else { 0.0 }
            };
            (win_w - side_chrome).max(320.0)
        }
    };
    let right_margin = (viewer_w - app.settings.reader_max_width as f32) * 0.5;
    let show_floating_toc = !is_secondary
        && app.secondary_tab_index.is_none()
        && app.settings.viewer_floating_toc
        && tab.mode == ViewMode::View
        && tab.parsed.headings.len() >= 2
        && right_margin >= 195.0;
    let toc_rail_w = (right_margin - 28.0).clamp(168.0, 224.0);
    let toc_max_h = (f32::from(viewport.height) * 0.62).clamp(200.0, 560.0);
    let active_heading_idx =
        compute_active_heading_index(&tab.parsed.headings, tab.parsed.blocks.len(), scroll_ratio);
    let floating_toc = show_floating_toc.then(|| {
        render_floating_toc_rail(
            app,
            tab,
            active_heading_idx,
            scroll_ratio,
            progress_pct,
            toc_rail_w,
            toc_max_h,
            palette,
            cx,
        )
        .into_any_element()
    });

    div()
        .relative()
        .size_full()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        .child(
            div()
                .id((
                    if is_secondary {
                        "viewer-scroll-secondary"
                    } else {
                        "viewer-scroll"
                    },
                    tab.id,
                ))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll_handle)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.set_active_pane(
                            if is_secondary {
                                ActivePane::Secondary
                            } else {
                                ActivePane::Primary
                            },
                            cx,
                        );
                        this.focus_viewer_surface(window, cx);
                    }),
                )
                .px(px(if app.secondary_tab_index.is_some() { 24. } else { 36. }))
                .pt(px(if app.zen_mode { 48. } else { 24. }))
                .pb(px(if app.zen_mode { 44. } else { 28. }))
                .child(
                    div()
                        .mx_auto()
                        .w_full()
                        .max_w(px(app.settings.reader_max_width as f32))
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .pb(px(96.))
                        .children(content_children),
                ),
        )
        .when(app.zen_mode && !is_secondary && max_scroll_y > 1.0, |el| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .bg(palette.border_subtle)
                    .child(
                        div()
                            .h_full()
                            .w(relative(scroll_ratio))
                            .bg(palette.accent),
                    ),
            )
        })
        .when_some(floating_toc, |el, rail| el.child(rail))
        .child(Scrollbar::vertical(scroll_handle))
}

#[allow(clippy::too_many_arguments)]
fn render_floating_toc_rail(
    app: &VmdApp,
    tab: &DocumentTab,
    active_heading_idx: Option<usize>,
    scroll_ratio: f32,
    progress_pct: u32,
    rail_w: f32,
    max_h: f32,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let min_level = tab
        .parsed
        .headings
        .iter()
        .map(|h| h.level)
        .min()
        .unwrap_or(1);
    let top_offset = if app.find_open {
        66.0
    } else if app.zen_mode {
        64.0
    } else {
        28.0
    };
    let headings: Vec<(usize, u8, String, usize)> = tab
        .parsed
        .headings
        .iter()
        .enumerate()
        .map(|(i, h)| (i, h.level, h.text.clone(), h.block_index))
        .collect();

    div()
        .id(("viewer-floating-toc", tab.id))
        .absolute()
        .top(px(top_offset))
        .right(px(18.))
        .w(px(rail_w))
        .max_h(px(max_h))
        .rounded(px(8.))
        .border_1()
        .border_color(palette.border_subtle)
        .bg(palette.sidebar_bg)
        .opacity(0.62)
        .hover(|s| s.opacity(1.0).border_color(palette.border).shadow_md())
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .px(px(10.))
                .pt(px(8.))
                .pb(px(6.))
                .border_b_1()
                .border_color(palette.border_subtle)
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
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.fg_muted)
                                .child("ON THIS PAGE"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .child(format!("{progress_pct}%")),
                                )
                                .child(
                                    div()
                                        .id("floating-toc-hide")
                                        .p(px(2.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip_action(
                                            "Hide Floating Table of Contents",
                                            ToggleFloatingTocAction,
                                        ))
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_floating_toc(window, cx);
                                        }))
                                        .child(Icon::new(IconName::Close).size(px(10.))),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(2.))
                        .rounded_full()
                        .bg(palette.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(scroll_ratio))
                                .bg(palette.accent),
                        ),
                ),
        )
        .child(
            div()
                .id(("viewer-floating-toc-list", tab.id))
                .flex_1()
                .overflow_y_scroll()
                .py(px(6.))
                .px(px(6.))
                .flex()
                .flex_col()
                .gap(px(1.))
                .children(headings.into_iter().map(|(idx, level, text, block_idx)| {
                    let is_active = active_heading_idx == Some(idx);
                    let depth = level.saturating_sub(min_level).min(4) as f32;
                    let pad_left = 8.0 + depth * 10.0;
                    div()
                        .id(("ftoc-item", idx))
                        .w_full()
                        .pl(px(pad_left))
                        .pr(px(6.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .border_l_2()
                        .border_color(if is_active {
                            palette.accent
                        } else {
                            transparent_black()
                        })
                        .bg(if is_active {
                            palette.accent_soft
                        } else {
                            transparent_black()
                        })
                        .text_size(px(11.))
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            palette.accent
                        } else {
                            palette.fg_muted
                        })
                        .truncate()
                        .cursor_pointer()
                        .tooltip(tip(text.clone()))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.smooth_scroll_viewer_to_block(block_idx, cx);
                        }))
                        .child(text)
                })),
        )
}

/// Floating VS Code-style Find-in-View bar (`Ctrl+F`).
pub fn render_find_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let total = app.find_matches.len();
    let cur = if total == 0 { 0 } else { app.find_cursor + 1 };

    div()
        .id("viewer-find-bar")
        .absolute()
        .top(px(10.))
        .right(px(22.))
        .w(px(360.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.sidebar_bg)
        .shadow_md()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(if let Some(inp) = &app.find_input {
                    Input::new(inp)
                        .prefix(Icon::new(IconName::Search).size(px(13.)))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(if total == 0 {
                    palette.fg_muted
                } else {
                    palette.fg
                })
                .flex_shrink_0()
                .child(format!("{cur}/{total}")),
        )
        .child(
            div()
                .id("find-prev-btn")
                .p(px(4.))
                .rounded(px(4.))
                .text_color(palette.fg_muted)
                .cursor_pointer()
                .tooltip(tip("Previous Match (Shift+Enter / Shift+F3)"))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.jump_find_match(false, cx);
                }))
                .child(Icon::new(IconName::ChevronUp).size(px(13.))),
        )
        .child(
            div()
                .id("find-next-btn")
                .p(px(4.))
                .rounded(px(4.))
                .text_color(palette.fg_muted)
                .cursor_pointer()
                .tooltip(tip("Next Match (Enter / F3)"))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.jump_find_match(true, cx);
                }))
                .child(Icon::new(IconName::ChevronDown).size(px(13.))),
        )
        .child(
            div()
                .id("find-close-btn")
                .p(px(4.))
                .rounded(px(4.))
                .text_color(palette.fg_muted)
                .cursor_pointer()
                .tooltip(tip("Close Find Bar (Esc)"))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_find_bar(window, cx);
                }))
                .child(Icon::new(IconName::Close).size(px(13.))),
        )
}

/// Non-intrusive confirmation banner shown when the user clicks an unresolved Obsidian `[[New Note]]`.
pub fn render_create_note_banner(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some((target, path)) = &app.pending_create_note else {
        return div().into_any_element();
    };
    let display_path = path.to_string_lossy().to_string();

    div()
        .id("create-note-banner")
        .w_full()
        .px(px(14.))
        .py(px(7.))
        .bg(palette.accent_soft)
        .border_b_1()
        .border_color(palette.accent)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .flex_1()
                .child(
                    Icon::new(IconName::FileText)
                        .size(px(14.))
                        .text_color(palette.accent),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.fg)
                        .truncate()
                        .child(format!(
                            "Note `[[{target}]]` doesn't exist yet ({display_path})"
                        )),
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
                        .id("create-note-confirm-btn")
                        .px(px(9.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .bg(palette.accent)
                        .text_color(rgb(0xffffff))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.confirm_create_pending_note(window, cx);
                        }))
                        .child("Create & Open"),
                )
                .child(
                    div()
                        .id("create-note-dismiss-btn")
                        .px(px(7.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dismiss_pending_note(cx);
                        }))
                        .child("Dismiss"),
                ),
        )
        .into_any_element()
}

/// Full-window Zoom Lightbox for inspecting complex Mermaid/Graphviz/LaTeX visuals or embedded images.
pub fn render_lightbox_modal(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some(content) = app.lightbox.clone() else {
        return div().into_any_element();
    };

    let (title, body): (String, AnyElement) = match content {
        LightboxContent::Diagram {
            dialect,
            source,
            content_hash,
        } => {
            let key = DiagramCacheKey::new(
                &dialect,
                content_hash,
                palette.dark,
                app.settings.mermaid_preset,
                app.settings.mermaid_scale_tenths,
            );
            let entry = app.diagram_cache.get(key).cloned();
            let el = match entry {
                Some(DiagramEntry::Ready(rendered)) => img(ImageSource::Image(rendered.image))
                    .max_w_full()
                    .max_h_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                _ => div()
                    .text_sm()
                    .text_color(palette.fg_muted)
                    .child(source)
                    .into_any_element(),
            };
            (
                format!(
                    "{} · Full-Window Inspection (Esc to close)",
                    dialect.display_name()
                ),
                el,
            )
        }
        LightboxContent::Image { alt, path } => {
            let label = if alt.is_empty() {
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Image".to_string())
            } else {
                alt
            };
            let el = img(path)
                .max_w_full()
                .max_h_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element();
            (format!("{label} (Esc to close)"), el)
        }
    };

    div()
        .id("lightbox-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x000000cc))
        .p(px(28.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .on_click(cx.listener(|this, _, _, cx| {
            this.close_lightbox(cx);
        }))
        .child(
            div()
                .id("lightbox-header-bar")
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(6.))
                .bg(palette.sidebar_bg)
                .border_1()
                .border_color(palette.border)
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_heading)
                        .child(title),
                )
                .child(
                    div()
                        .id("lightbox-close-btn")
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .bg(palette.code_header_bg)
                        .text_xs()
                        .text_color(palette.fg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_lightbox(cx);
                        }))
                        .child("Close (Esc)"),
                ),
        )
        .child(
            div()
                .flex_1()
                .w_full()
                .rounded(px(8.))
                .bg(palette.diagram_bg)
                .border_1()
                .border_color(palette.border)
                .p(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(body),
        )
        .into_any_element()
}

fn render_inline_review_card(
    rev: ReviewComment,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let id = rev.id;
    div()
        .w_full()
        .px(px(12.))
        .py(px(9.))
        .rounded(px(6.))
        .border_l_4()
        .border_color(if rev.resolved {
            palette.border
        } else {
            palette.review_accent
        })
        .bg(if rev.resolved {
            palette.code_bg
        } else {
            palette.review_bg
        })
        .opacity(if rev.resolved { 0.7 } else { 1.0 })
        .flex()
        .items_start()
        .justify_between()
        .gap(px(12.))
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
                        .gap(px(6.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.review_accent)
                        .child(format!(
                            "Agent Review #{id} · L{}{}",
                            rev.start_line,
                            if rev.resolved { " (Resolved)" } else { "" }
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.fg)
                        .child(rev.comment),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .flex_shrink_0()
                .child(
                    div()
                        .id(("inline-rev-resolve", id as usize))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(3.))
                        .text_size(px(11.))
                        .text_color(if rev.resolved {
                            palette.fg_muted
                        } else {
                            palette.success
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_resolve_review(id, cx);
                        }))
                        .child(if rev.resolved { "Reopen" } else { "Resolve" }),
                )
                .child(
                    div()
                        .id(("inline-rev-del", id as usize))
                        .p(px(3.))
                        .rounded(px(3.))
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip("Delete review comment"))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.danger))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.delete_review_comment(id, cx);
                        }))
                        .child(Icon::new(IconName::Close).size(px(11.))),
                ),
        )
}

fn render_review_composer(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let target_label = app
        .review_draft
        .as_ref()
        .map(|d| match &d.heading {
            Some(h) => format!("Review note on § {h} (L{})", d.start_line),
            None => format!("Review note at L{}", d.start_line),
        })
        .unwrap_or_else(|| "Add review note for AI agent".to_string());

    div()
        .w_full()
        .p(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(palette.review_accent)
        .bg(palette.code_bg)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.review_accent)
                .child(target_label)
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child("Available live via Copy Prompt, `vmd review`, and `vmd mcp`"),
                ),
        )
        .child(if let Some(inp) = &app.review_input {
            Input::new(inp).into_any_element()
        } else {
            div().into_any_element()
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(6.))
                .child(
                    div()
                        .id("review-cancel-btn")
                        .px(px(9.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_review_comment(window, cx);
                        }))
                        .child("Cancel (Esc)"),
                )
                .child(
                    div()
                        .id("review-save-btn")
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .bg(palette.review_accent)
                        .text_color(rgb(0xffffff))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_review_comment(window, cx);
                        }))
                        .child("Add Review Note (Enter)"),
                ),
        )
}

fn render_okf_concept_card(
    meta: &crate::dialects::okf::OkfConceptMeta,
    concept_id: Option<String>,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    use crate::dialects::okf::{OkfStatus, OkfTrustTier, okf_type_color_hex};

    let concept_type = meta.concept_type.clone().unwrap_or_else(|| "Concept".to_string());
    let type_hex = okf_type_color_hex(&concept_type);
    let type_color: Hsla = rgb(type_hex).into();
    let type_bg: Hsla = rgba((type_hex << 8) | 0x24).into();

    let (status_label, status_color, status_bg): (Option<&'static str>, Hsla, Hsla) =
        match meta.status {
            OkfStatus::Draft => (
                Some("Draft"),
                palette.accent,
                palette.accent_soft,
            ),
            OkfStatus::Deprecated => (
                Some("Deprecated"),
                palette.danger,
                rgba(0xef444424).into(),
            ),
            OkfStatus::Stable => (None, palette.success, rgba(0x10b98122).into()),
        };

    let trust_pill: Option<(&'static str, Hsla, Hsla)> = match meta.trust_tier {
        OkfTrustTier::HumanReviewed => Some((
            meta.trust_tier.display_label(),
            rgb(0x10B981).into(),
            rgba(0x10B98122).into(),
        )),
        OkfTrustTier::MachineConfirmed => Some((
            meta.trust_tier.display_label(),
            rgb(0x3B82F6).into(),
            rgba(0x3B82F622).into(),
        )),
        OkfTrustTier::Unverified => Some((
            meta.trust_tier.display_label(),
            rgb(0xF59E0B).into(),
            rgba(0xF59E0B22).into(),
        )),
        OkfTrustTier::Unspecified => None,
    };

    let resource_url = meta.resource.clone();
    let stale_after = meta.stale_after.clone();
    let timestamp = meta.timestamp.clone();
    let tags = meta.tags.clone();
    let sources = meta.sources.clone();

    div()
        .w_full()
        .mb(px(8.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_color(if meta.status == OkfStatus::Deprecated {
            palette.danger
        } else if meta.is_stale {
            rgb(0xF59E0B).into()
        } else {
            palette.border
        })
        .bg(palette.sidebar_bg)
        .flex()
        .flex_col()
        .gap(px(8.))
        // Top pill row: type + concept id + status + stale + trust + timestamp
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(6.))
                .child(
                    div()
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(type_bg)
                        .text_color(type_color)
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(concept_type),
                )
                .when_some(concept_id, |el, cid| {
                    el.child(
                        div()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(palette.code_bg)
                            .font_family("Cascadia Code")
                            .text_size(px(10.))
                            .text_color(palette.fg_muted)
                            .child(cid),
                    )
                })
                .when_some(status_label, |el, label| {
                    el.child(
                        div()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(status_bg)
                            .text_color(status_color)
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                })
                .when(meta.is_stale, |el| {
                    let msg = stale_after
                        .as_deref()
                        .map(|s| format!("Stale since {s}"))
                        .unwrap_or_else(|| "Stale".to_string());
                    el.child(
                        div()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(rgba(0xF59E0B26))
                            .text_color(rgb(0xF59E0B))
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(msg),
                    )
                })
                .when_some(trust_pill, |el, (label, color, bg)| {
                    el.child(
                        div()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(bg)
                            .text_color(color)
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                })
                .when_some(timestamp, |el, ts| {
                    el.child(
                        div()
                            .ml_auto()
                            .text_size(px(10.))
                            .text_color(palette.fg_muted)
                            .child(format!("Updated {ts}")),
                    )
                }),
        )
        // Concept Title
        .when_some(meta.title.clone(), |el, title| {
            el.child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.fg_heading)
                    .child(title),
            )
        })
        // Concept Description
        .when_some(meta.description.clone(), |el, desc| {
            el.child(
                div()
                    .text_sm()
                    .text_color(palette.fg_muted)
                    .child(desc),
            )
        })
        // Resource URI + Tags row
        .when(resource_url.is_some() || !tags.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.))
                    .when_some(resource_url, |row, res| {
                        let res_click = res.clone();
                        row.child(
                            div()
                                .id("okf-concept-resource")
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.code_bg)
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(11.))
                                .text_color(palette.link)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.activate_markdown_link(&res_click, window, cx);
                                }))
                                .child(Icon::new(IconName::ExternalLink).size(px(11.)))
                                .child(res),
                        )
                    })
                    .children(tags.into_iter().map(|tag| {
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(palette.accent_soft)
                            .text_size(px(10.))
                            .text_color(palette.accent)
                            .child(format!("#{tag}"))
                    })),
            )
        })
        // v0.2 Provenance Sources strip
        .when(!sources.is_empty(), |el| {
            el.child(
                div()
                    .mt(px(2.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(palette.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.fg_muted)
                            .child(format!("SOURCES ({})", sources.len())),
                    )
                    .children(sources.into_iter().enumerate().map(|(si, src)| {
                        let label = src
                            .title
                            .clone()
                            .or_else(|| src.resource.clone())
                            .unwrap_or_else(|| src.id.clone());
                        let res_opt = src.resource.clone();
                        div()
                            .id(("okf-src", si))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_xs()
                            .child(
                                div()
                                    .px(px(4.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(palette.code_bg)
                                    .font_family("Cascadia Code")
                                    .text_size(px(10.))
                                    .text_color(palette.accent)
                                    .child(format!("[^{}]", src.id)),
                            )
                            .child(
                                div()
                                    .id(("okf-src-link", si))
                                    .flex_1()
                                    .truncate()
                                    .text_color(if res_opt.is_some() {
                                        palette.link
                                    } else {
                                        palette.fg
                                    })
                                    .when_some(res_opt, |el, url| {
                                        el.cursor_pointer().on_click(cx.listener(
                                            move |this, _, window, cx| {
                                                this.activate_markdown_link(&url, window, cx);
                                            },
                                        ))
                                    })
                                    .child(label),
                            )
                            .when_some(src.last_modified, |row, lm| {
                                row.child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .child(lm),
                                )
                            })
                    })),
            )
        })
}

fn render_frontmatter(
    app: &VmdApp,
    fm: Option<&Frontmatter>,
    raw_content: &str,
    expanded: bool,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let entries: Vec<(String, String)> = fm.map(|f| f.entries.clone()).unwrap_or_default();
    let count = entries.len();
    let show_body = expanded || app.frontmatter_add_open || app.frontmatter_edit_key.is_some();

    div()
        .w_full()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.code_bg)
        .overflow_hidden()
        .child(
            div()
                .id("frontmatter-toggle")
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .bg(palette.code_header_bg)
                .cursor_pointer()
                .tooltip(tip(if expanded {
                    "Collapse YAML frontmatter"
                } else {
                    "Expand YAML frontmatter"
                }))
                .hover(|s| s.bg(palette.hover_bg))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(tab) = this.active_tab_mut() {
                        tab.frontmatter_expanded = !tab.frontmatter_expanded;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_muted)
                        .child(
                            Icon::new(if show_body {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(13.)),
                        )
                        .child("Properties"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .child(format!("{count} properties")),
                        )
                        .child(
                            div()
                                .id("frontmatter-add-btn")
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_size(px(11.))
                                .text_color(palette.accent)
                                .cursor_pointer()
                                .tooltip(tip("Add or update a YAML frontmatter property"))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.start_add_frontmatter_property(window, cx);
                                }))
                                .child("+ Property"),
                        ),
                ),
        )
        .when(show_body, |el| {
            el.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .children(entries.into_iter().enumerate().map(|(pi, (k, v))| {
                        let key_for_rm = k.clone();
                        let key_for_edit = k.clone();
                        let is_editing = app
                            .frontmatter_edit_key
                            .as_deref()
                            .is_some_and(|ek| ek.eq_ignore_ascii_case(&k));
                        let is_structured = matches!(
                            crate::workspace::inspect_frontmatter_property_edit_mode(
                                raw_content,
                                &k
                            ),
                            crate::workspace::FrontmatterPropertyEditMode::StructuredYaml { .. }
                        );

                        if is_editing {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .py(px(2.))
                                .text_xs()
                                .child(
                                    div()
                                        .w(px(120.))
                                        .flex_shrink_0()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent)
                                        .truncate()
                                        .child(k),
                                )
                                .when_some(app.frontmatter_edit_input.as_ref(), |el, inp| {
                                    el.child(div().flex_1().min_w_0().child(Input::new(inp)))
                                })
                                .child(
                                    div()
                                        .id(("fm-edit-save", pi))
                                        .px(px(8.))
                                        .py(px(4.))
                                        .rounded(px(4.))
                                        .bg(palette.accent)
                                        .text_color(rgb(0xffffff))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_edit_frontmatter_property(window, cx);
                                        }))
                                        .child("Save"),
                                )
                                .child(
                                    div()
                                        .id(("fm-edit-cancel", pi))
                                        .px(px(6.))
                                        .py(px(4.))
                                        .rounded(px(4.))
                                        .text_xs()
                                        .text_color(palette.fg_muted)
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_edit_frontmatter_property(window, cx);
                                        }))
                                        .child("Cancel"),
                                )
                        } else {
                            let tooltip_text = if is_structured {
                                format!(
                                    "Structured YAML — click to edit `{k}` in the editor pane"
                                )
                            } else {
                                format!("Click to edit `{k}`")
                            };
                            div()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap(px(8.))
                                .text_xs()
                                .child(
                                    div()
                                        .id(("fm-edit-row", pi))
                                        .flex()
                                        .items_start()
                                        .gap(px(10.))
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(4.))
                                        .py(px(2.))
                                        .mx(px(-4.))
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .tooltip(tip(tooltip_text))
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_edit_frontmatter_property(
                                                &key_for_edit,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .w(px(120.))
                                                .flex_shrink_0()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.fg_muted)
                                                .truncate()
                                                .child(k),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .text_color(palette.fg)
                                                .child(v),
                                        )
                                        .when(is_structured, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(5.))
                                                    .py(px(1.))
                                                    .rounded(px(3.))
                                                    .border_1()
                                                    .border_color(palette.border_subtle)
                                                    .text_size(px(10.))
                                                    .text_color(palette.fg_muted)
                                                    .child("YAML"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id(("fm-del-prop", pi))
                                        .mt(px(1.))
                                        .p(px(2.))
                                        .rounded(px(3.))
                                        .flex_shrink_0()
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .tooltip(tip("Remove property"))
                                        .hover(|s| {
                                            s.bg(palette.hover_bg).text_color(palette.danger)
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.delete_frontmatter_property(
                                                &key_for_rm,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(Icon::new(IconName::Close).size(px(10.))),
                                )
                        }
                    }))
                    .when(app.frontmatter_add_open, |el| {
                        el.child(
                            div()
                                .mt(px(4.))
                                .pt(px(6.))
                                .border_t_1()
                                .border_color(palette.border_subtle)
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .when_some(app.frontmatter_add_input.as_ref(), |el, inp| {
                                    el.child(div().flex_1().child(Input::new(inp)))
                                })
                                .child(
                                    div()
                                        .id("fm-add-save")
                                        .px(px(8.))
                                        .py(px(4.))
                                        .rounded(px(4.))
                                        .bg(palette.accent)
                                        .text_color(rgb(0xffffff))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_frontmatter_property(window, cx);
                                        }))
                                        .child("Set"),
                                )
                                .child(
                                    div()
                                        .id("fm-add-cancel")
                                        .px(px(6.))
                                        .py(px(4.))
                                        .rounded(px(4.))
                                        .text_xs()
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_frontmatter_property(window, cx);
                                        }))
                                        .child("Cancel"),
                                ),
                        )
                    }),
            )
        })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_block(
    app: &VmdApp,
    tab: &DocumentTab,
    block: &Block,
    block_idx: usize,
    depth: usize,
    enclosing_heading: Option<&str>,
    start_line: usize,
    end_line: usize,
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
    highlight_theme: &std::sync::Arc<gpui_kit::component::highlighter::HighlightTheme>,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> AnyElement {
    match &block.kind {
        BlockKind::Heading { level, inlines } => {
            let (size, weight, pt, pb, border) = match level {
                1 => (px(30.), FontWeight::BOLD, px(8.), px(8.), true),
                2 => (px(23.), FontWeight::BOLD, px(12.), px(6.), true),
                3 => (px(19.), FontWeight::SEMIBOLD, px(8.), px(2.), false),
                4 => (px(16.), FontWeight::SEMIBOLD, px(6.), px(0.), false),
                5 => (px(14.), FontWeight::SEMIBOLD, px(4.), px(0.), false),
                _ => (px(13.), FontWeight::MEDIUM, px(4.), px(0.), false),
            };
            let mut heading_font = base_font.clone();
            heading_font.weight = weight;

            let heading_plain = Inline::plain_text(inlines);
            let text_el = render_interactive_inlines(
                app,
                ("h-text", block_idx),
                inlines,
                &heading_font,
                code_font,
                if *level == 6 {
                    palette.fg_muted
                } else {
                    palette.fg_heading
                },
                palette,
                cx,
            );

            let copy_h = heading_plain.clone();
            let rev_h = heading_plain.clone();

            div()
                .w_full()
                .pt(pt)
                .pb(pb)
                .when(border, |el| {
                    el.border_b_1().border_color(palette.border_subtle)
                })
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(size)
                        .line_height(relative(1.3))
                        .child(text_el),
                )
                .when(depth == 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id(("h-copy-ref", block_idx))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(4.))
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip(
                                        "Copy this section with @file#L-L context for AI agent",
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg).text_color(palette.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_section_agent_ref(&copy_h, cx);
                                    }))
                                    .child("@Section"),
                            )
                            .child(
                                div()
                                    .id(("h-add-review", block_idx))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(4.))
                                    .text_size(px(11.))
                                    .text_color(palette.fg_muted)
                                    .cursor_pointer()
                                    .tooltip(tip(
                                        "Anchor a human review instruction to this section for your AI agent",
                                    ))
                                    .hover(|s| {
                                        s.bg(palette.review_bg).text_color(palette.review_accent)
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.start_review_comment(
                                            ReviewDraftTarget {
                                                block_idx,
                                                heading: Some(rev_h.clone()),
                                                heading_slug: Some(heading_slug(&rev_h)),
                                                start_line,
                                                end_line,
                                                excerpt: rev_h.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child("+ Review"),
                            ),
                    )
                })
                .into_any_element()
        }

        BlockKind::Paragraph(inlines) => {
            // 1. Standalone Obsidian embed `![[image.png|480]]` or `![[Note#Heading]]`
            if let Some((target, anchor, alias_or_width)) = extract_standalone_embed(inlines) {
                return render_obsidian_embed_card(
                    app,
                    block_idx,
                    depth,
                    &target,
                    anchor.as_deref(),
                    alias_or_width.as_deref(),
                    palette,
                    base_font,
                    code_font,
                    cx,
                )
                .into_any_element();
            }

            // 2. Standalone local Markdown image `![alt](./img.png)`
            if let Some((alt, img_path)) = extract_standalone_local_image(app, tab, inlines) {
                return render_local_image_card(block_idx, &alt, img_path, None, palette, cx)
                    .into_any_element();
            }

            // 3. Hybrid rich paragraph (with crisp STIX Two Math chips for complex inline `$...$`)
            let text_el = render_paragraph_inlines(
                app,
                ("p-text", block_idx),
                inlines,
                base_font,
                code_font,
                palette.fg,
                palette,
                cx,
            );
            div()
                .w_full()
                .text_size(px(app.settings.viewer_font_size as f32))
                .line_height(relative(app.settings.line_height_ratio()))
                .child(text_el)
                .into_any_element()
        }

        BlockKind::BlockQuote(children) => div()
            .w_full()
            .pl(px(16.))
            .pr(px(14.))
            .py(px(10.))
            .border_l_4()
            .border_color(palette.border)
            .rounded_r(px(5.))
            .bg(palette.blockquote_bg)
            .text_color(palette.fg_muted)
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(children.iter().enumerate().map(|(ci, child)| {
                render_block(
                    app,
                    tab,
                    child,
                    block_idx * 100 + ci + 10_000,
                    depth + 1,
                    enclosing_heading,
                    start_line,
                    end_line,
                    palette,
                    base_font,
                    code_font,
                    highlight_theme,
                    window,
                    cx,
                )
            }))
            .into_any_element(),

        BlockKind::Alert {
            kind,
            title,
            foldable,
            blocks,
        } => {
            let (accent, bg) = palette.alert_colors(*kind);
            let icon = alert_icon(*kind);
            let fold_key = block.source_range.start;
            let is_collapsed = foldable.is_some_and(|default_collapsed| {
                tab.folded_callouts
                    .get(&fold_key)
                    .copied()
                    .unwrap_or(default_collapsed)
            });
            let header_label = title
                .clone()
                .unwrap_or_else(|| kind.label().to_string());

            let header = if let Some(default_collapsed) = *foldable {
                div()
                    .id(("callout-fold", block_idx))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .cursor_pointer()
                    .tooltip(tip(if is_collapsed {
                        "Expand callout"
                    } else {
                        "Collapse callout"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_callout_fold(fold_key, default_collapsed, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(accent)
                            .child(Icon::new(icon).size(px(15.)).text_color(accent))
                            .child(header_label),
                    )
                    .child(
                        Icon::new(if is_collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .size(px(14.))
                        .text_color(accent),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(accent)
                    .child(Icon::new(icon).size(px(15.)).text_color(accent))
                    .child(header_label)
                    .into_any_element()
            };

            let body_els: Vec<AnyElement> = if is_collapsed {
                Vec::new()
            } else {
                blocks
                    .iter()
                    .enumerate()
                    .map(|(ci, child)| {
                        render_block(
                            app,
                            tab,
                            child,
                            block_idx * 100 + ci + 30_000,
                            depth + 1,
                            enclosing_heading,
                            start_line,
                            end_line,
                            palette,
                            base_font,
                            code_font,
                            highlight_theme,
                            window,
                            cx,
                        )
                    })
                    .collect()
            };

            div()
                .w_full()
                .pl(px(14.))
                .pr(px(14.))
                .py(px(11.))
                .border_l_4()
                .border_color(accent)
                .rounded_r(px(6.))
                .bg(bg)
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(header)
                .children(body_els)
                .into_any_element()
        }

        BlockKind::List {
            ordered,
            start,
            items,
        } => render_list(
            app,
            tab,
            *ordered,
            *start,
            items,
            block_idx,
            depth,
            enclosing_heading,
            start_line,
            end_line,
            palette,
            base_font,
            code_font,
            highlight_theme,
            window,
            cx,
        )
        .into_any_element(),

        BlockKind::CodeBlock { language, code }
            if language
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case("vmd-query") || l.eq_ignore_ascii_case("okf-query")) =>
        {
            render_live_query_block(app, block_idx, language.as_deref(), code, palette, cx)
                .into_any_element()
        }

        BlockKind::CodeBlock { language, code } => render_code_block(
            block_idx,
            language.as_deref(),
            code,
            enclosing_heading,
            start_line,
            end_line,
            app.settings.code_font_size as f32,
            palette,
            code_font,
            highlight_theme,
            cx,
        )
        .into_any_element(),

        BlockKind::Diagram {
            dialect,
            source,
            content_hash,
        } => render_diagram_block(
            app,
            tab,
            block_idx,
            dialect,
            source,
            *content_hash,
            enclosing_heading,
            start_line,
            end_line,
            palette,
            code_font,
            cx,
        )
        .into_any_element(),

        BlockKind::Table(table) => render_table(
            app,
            tab.id,
            block_idx,
            block.source_range.clone(),
            table,
            palette,
            base_font,
            code_font,
            cx,
        )
        .into_any_element(),

        BlockKind::ThematicBreak => div()
            .w_full()
            .my(px(8.))
            .h(px(1.))
            .bg(palette.border)
            .into_any_element(),

        BlockKind::HtmlBlock(html) => div()
            .w_full()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(5.))
            .bg(palette.code_bg)
            .border_1()
            .border_color(palette.border_subtle)
            .font_family(code_font.family.clone())
            .text_xs()
            .text_color(palette.fg_muted)
            .child(html.clone())
            .into_any_element(),
    }
}

fn extract_standalone_local_image(
    app: &VmdApp,
    tab: &DocumentTab,
    inlines: &[Inline],
) -> Option<(String, PathBuf)> {
    let mut found_img: Option<(String, String)> = None;
    for inline in inlines {
        match inline {
            Inline::Image { url, alt } => {
                if found_img.is_some() {
                    return None; // multiple images -> keep inline
                }
                found_img = Some((alt.clone(), url.clone()));
            }
            Inline::Link { children, .. } if children.len() == 1 => {
                if let Inline::Image { url, alt } = &children[0] {
                    if found_img.is_some() {
                        return None;
                    }
                    found_img = Some((alt.clone(), url.clone()));
                } else {
                    return None;
                }
            }
            Inline::Text(s) if s.trim().is_empty() => {}
            Inline::SoftBreak | Inline::HardBreak => {}
            _ => return None,
        }
    }

    let (alt, raw_url) = found_img?;
    let trimmed = raw_url.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let clean = trimmed
        .strip_prefix("file:///")
        .or_else(|| trimmed.strip_prefix("file://"))
        .unwrap_or(trimmed)
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed);

    let base_dir = tab
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .or_else(|| app.explorer.root.clone());

    let candidate = if Path::new(clean).is_absolute() {
        PathBuf::from(clean)
    } else if let Some(base) = base_dir {
        base.join(clean)
    } else {
        PathBuf::from(clean)
    };

    candidate.is_file().then_some((alt, candidate))
}

fn extract_standalone_embed(
    inlines: &[Inline],
) -> Option<(String, Option<String>, Option<String>)> {
    let mut found = None;
    for inline in inlines {
        match inline {
            Inline::Embed {
                target,
                anchor,
                alias_or_width,
            } => {
                if found.is_some() {
                    return None;
                }
                found = Some((target.clone(), anchor.clone(), alias_or_width.clone()));
            }
            Inline::Text(s) if s.trim().is_empty() => {}
            Inline::SoftBreak | Inline::HardBreak => {}
            _ => return None,
        }
    }
    found
}

#[allow(clippy::too_many_arguments)]
fn render_obsidian_embed_card(
    app: &VmdApp,
    block_idx: usize,
    depth: usize,
    target: &str,
    anchor: Option<&str>,
    alias_or_width: Option<&str>,
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let resolved = app.resolve_wikilink_in_vault(target);

    // 1. Embedded local image `![[diagram.png|480]]`
    if let Some(path) = &resolved {
        let is_img = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
                )
            });
        if is_img {
            let max_w = alias_or_width
                .and_then(|w| w.trim().trim_end_matches("px").parse::<f32>().ok())
                .map(|w| w.clamp(80.0, 1200.0));
            return render_local_image_card(
                block_idx,
                target,
                path.clone(),
                max_w,
                palette,
                cx,
            )
            .into_any_element();
        }
    }

    // 2. Transcluded Markdown note `![[Note]]` or `![[Note#Section]]` (cycle-safe depth <= 1)
    let open_target = target.to_string();
    let open_anchor = anchor.map(ToString::to_string);
    let title_label = match (anchor, alias_or_width) {
        (_, Some(alias)) => alias.to_string(),
        (Some(h), None) => format!("{target} › {h}"),
        (None, None) => target.to_string(),
    };

    let preview_text: Option<String> = if depth == 0
        && let Some(path) = &resolved
        && crate::state::explorer::is_markdown_path(path)
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        let excerpt_src = if let Some(h) = anchor {
            crate::cli::extract_section(&raw, h)
                .map(|s| s.markdown)
                .unwrap_or(raw)
        } else {
            raw
        };
        let snippet: String = excerpt_src
            .lines()
            .take(12)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();
        if snippet.is_empty() {
            None
        } else {
            Some(snippet)
        }
    } else {
        None
    };

    let is_resolved = resolved.is_some();
    let preview_doc = preview_text.as_deref().map(|txt| {
        crate::markdown::parse_markdown_with_options(txt, app.settings.dialect_options())
    });

    div()
        .w_full()
        .rounded(px(6.))
        .border_1()
        .border_color(if is_resolved {
            palette.border
        } else {
            palette.warning
        })
        .border_l_4()
        .border_color(if is_resolved {
            palette.accent
        } else {
            palette.warning
        })
        .bg(palette.blockquote_bg)
        .overflow_hidden()
        .child(
            div()
                .id(("embed-header", block_idx))
                .h(px(30.))
                .px(px(12.))
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(palette.hover_bg))
                .tooltip(tip(if is_resolved {
                    format!("Open transcluded note: {target}")
                } else {
                    format!("Create missing note: {target}")
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_wikilink(&open_target, open_anchor.as_deref(), window, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_resolved {
                            palette.link
                        } else {
                            palette.warning
                        })
                        .child(Icon::new(IconName::FileText).size(px(12.)))
                        .child(title_label),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child(if is_resolved { "Embedded Note" } else { "Unresolved Embed" }),
                ),
        )
        .child(if let Some(doc) = preview_doc {
            div()
                .px(px(14.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .text_size(px((app.settings.viewer_font_size.saturating_sub(1)) as f32))
                .children(doc.blocks.iter().take(4).enumerate().map(|(pi, b)| {
                    let preview_line = match &b.kind {
                        BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                            render_interactive_inlines(
                                app,
                                ("embed-p", block_idx * 10 + pi),
                                inlines,
                                base_font,
                                code_font,
                                palette.fg,
                                palette,
                                cx,
                            )
                        }
                        _ => div()
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child("…")
                            .into_any_element(),
                    };
                    div().w_full().child(preview_line)
                }))
                .into_any_element()
        } else {
            div()
                .px(px(14.))
                .py(px(8.))
                .text_xs()
                .text_color(palette.fg_muted)
                .child(if is_resolved {
                    "Click header to open embedded file."
                } else {
                    "Target note not found in workspace — click header to create it."
                })
                .into_any_element()
        })
        .into_any_element()
}

fn render_local_image_card(
    block_idx: usize,
    alt: &str,
    path: PathBuf,
    max_width: Option<f32>,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let alt_owned = alt.to_string();
    let zoom_alt = alt_owned.clone();
    let zoom_path = path.clone();

    div()
        .id(("local-img-card", block_idx))
        .w_full()
        .rounded(px(8.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.diagram_bg)
        .overflow_hidden()
        .cursor_pointer()
        .tooltip(tip("Click to inspect image in full-window Lightbox"))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_image_lightbox(zoom_alt.clone(), zoom_path.clone(), cx);
        }))
        .child(
            div()
                .w_full()
                .p(px(12.))
                .flex()
                .justify_center()
                .items_center()
                .child(
                    img(path)
                        .when_some(max_width, |el, w| el.w(px(w)))
                        .max_w_full()
                        .max_h(px(480.))
                        .rounded(px(4.))
                        .object_fit(ObjectFit::Contain),
                ),
        )
        .when(!alt_owned.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .px(px(12.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(palette.border_subtle)
                    .bg(palette.code_header_bg)
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .text_center()
                    .child(alt_owned),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn render_list(
    app: &VmdApp,
    tab: &DocumentTab,
    ordered: bool,
    start: u64,
    items: &[ListItem],
    block_idx: usize,
    depth: usize,
    enclosing_heading: Option<&str>,
    start_line: usize,
    end_line: usize,
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
    highlight_theme: &std::sync::Arc<gpui_kit::component::highlighter::HighlightTheme>,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    div()
        .w_full()
        .pl(px(if depth == 0 { 6. } else { 14. }))
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(items.iter().enumerate().map(|(item_idx, item)| {
            let marker: AnyElement = if let Some(checked) = item.checked {
                let range: Range<usize> = item.source_range.clone();
                div()
                    .id(("task-cb", block_idx * 1000 + item_idx))
                    .mt(px(4.))
                    .size(px(16.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if checked {
                        palette.accent
                    } else {
                        palette.border
                    })
                    .bg(if checked {
                        palette.accent
                    } else {
                        transparent_black()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .tooltip(tip(if checked {
                        "Mark task incomplete"
                    } else {
                        "Mark task complete"
                    }))
                    .hover(|s| s.border_color(palette.accent))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_task_item(range.clone(), window, cx);
                    }))
                    .when(checked, |el| {
                        el.child(
                            Icon::new(IconName::Check)
                                .size(px(11.))
                                .text_color(rgb(0xffffff)),
                        )
                    })
                    .into_any_element()
            } else if ordered {
                div()
                    .mt(px(1.))
                    .min_w(px(20.))
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(palette.fg_muted)
                    .child(format!("{}.", start + item_idx as u64))
                    .into_any_element()
            } else {
                div()
                    .mt(px(9.))
                    .size(px(5.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(palette.fg_muted)
                    .into_any_element()
            };

            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(10.))
                .child(marker)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(item.blocks.iter().enumerate().map(|(bi, child)| {
                            render_block(
                                app,
                                tab,
                                child,
                                50_000 + block_idx * 200 + item_idx * 10 + bi,
                                depth + 1,
                                enclosing_heading,
                                start_line,
                                end_line,
                                palette,
                                base_font,
                                code_font,
                                highlight_theme,
                                window,
                                cx,
                            )
                        })),
                )
        }))
}

#[allow(clippy::too_many_arguments)]
fn render_code_block(
    block_idx: usize,
    language: Option<&str>,
    code: &str,
    enclosing_heading: Option<&str>,
    start_line: usize,
    end_line: usize,
    code_font_size: f32,
    palette: &VmdPalette,
    code_font: &Font,
    highlight_theme: &std::sync::Arc<gpui_kit::component::highlighter::HighlightTheme>,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let lang_label = language_label(language);
    let highlights = highlight_code_block(language, code, highlight_theme);
    let runs = build_code_runs(code, &highlights, palette.fg, code_font);
    let code_to_copy = code.to_string();
    let rev_heading = enclosing_heading.map(ToString::to_string);
    let rev_excerpt = crate::state::review::compact_excerpt(code, 120);

    div()
        .w_full()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.code_bg)
        .overflow_hidden()
        .child(
            div()
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border_subtle)
                .child(
                    div()
                        .text_xs()
                        .font_family(code_font.family.clone())
                        .text_color(palette.fg_muted)
                        .child(lang_label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id(("review-code", block_idx))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Add review instruction on this code block for AI agent"))
                                .hover(|s| {
                                    s.bg(palette.review_bg).text_color(palette.review_accent)
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_review_comment(
                                        ReviewDraftTarget {
                                            block_idx,
                                            heading: rev_heading.clone(),
                                            heading_slug: rev_heading.as_deref().map(heading_slug),
                                            start_line,
                                            end_line,
                                            excerpt: rev_excerpt.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }))
                                .child("+ Review"),
                        )
                        .child(
                            div()
                                .id(("copy-code", block_idx))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy code block to clipboard"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        code_to_copy.clone(),
                                    ));
                                    this.set_status("Copied code block", cx);
                                }))
                                .child(Icon::new(IconName::Copy).size(px(12.)))
                                .child("Copy"),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .px(px(14.))
                .py(px(12.))
                .font_family(code_font.family.clone())
                .text_size(px(code_font_size))
                .line_height(relative(1.55))
                .child(StyledText::new(SharedString::from(code.to_string())).with_runs(runs)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_diagram_block(
    app: &VmdApp,
    tab: &DocumentTab,
    block_idx: usize,
    dialect: &DiagramDialect,
    source: &str,
    content_hash: u64,
    enclosing_heading: Option<&str>,
    start_line: usize,
    end_line: usize,
    palette: &VmdPalette,
    code_font: &Font,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let key = DiagramCacheKey::new(
        dialect,
        content_hash,
        palette.dark,
        app.settings.mermaid_preset,
        app.settings.mermaid_scale_tenths,
    );
    let entry = app.diagram_cache.get(key).cloned();
    let show_source = tab.show_diagram_source.contains(&content_hash);
    let is_math = matches!(dialect, DiagramDialect::LatexMath);
    let dialect_label = dialect.display_name();
    let source_to_copy = source.to_string();
    let source_for_svg = source.to_string();
    let source_for_png = source.to_string();
    let source_for_zoom = source.to_string();
    let dialect_for_svg = dialect.clone();
    let dialect_for_png = dialect.clone();
    let dialect_for_zoom = dialect.clone();
    let dialect_for_copy_msg = dialect_label.clone();
    let rev_heading = enclosing_heading.map(ToString::to_string);
    let rev_excerpt = crate::state::review::compact_excerpt(source, 120);

    let status_badge = match &entry {
        Some(DiagramEntry::Ready(d)) => format!(
            "{}×{}",
            d.logical_width.round() as u32,
            d.logical_height.round() as u32
        ),
        Some(DiagramEntry::Error(_)) => "Error".to_string(),
        Some(DiagramEntry::Loading) | None => "Rendering…".to_string(),
    };

    div()
        .w_full()
        .rounded(px(8.))
        .border_1()
        .border_color(if is_math {
            palette.border_subtle
        } else {
            palette.border
        })
        .bg(if is_math {
            palette.blockquote_bg
        } else {
            palette.diagram_bg
        })
        .overflow_hidden()
        .child(
            div()
                .h(px(if is_math { 26. } else { 32. }))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Icon::new(if is_math {
                                IconName::BookOpen
                            } else {
                                IconName::Network
                            })
                            .size(px(13.))
                            .text_color(palette.accent),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg)
                                .child(dialect_label.clone()),
                        )
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.accent_soft)
                                .text_size(px(10.))
                                .text_color(palette.accent)
                                .child(status_badge),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id(("diagram-review", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Add review note on this visual block for AI agent"))
                                .hover(|s| {
                                    s.bg(palette.review_bg).text_color(palette.review_accent)
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_review_comment(
                                        ReviewDraftTarget {
                                            block_idx,
                                            heading: rev_heading.clone(),
                                            heading_slug: rev_heading.as_deref().map(heading_slug),
                                            start_line,
                                            end_line,
                                            excerpt: rev_excerpt.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }))
                                .child("+ Review"),
                        )
                        .child(
                            div()
                                .id(("diagram-zoom", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Inspect in full-window Lightbox"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_diagram_lightbox(
                                        dialect_for_zoom.clone(),
                                        source_for_zoom.clone(),
                                        content_hash,
                                        cx,
                                    );
                                }))
                                .child("Zoom"),
                        )
                        .child(
                            div()
                                .id(("diagram-copy-svg", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy rendered vector SVG to clipboard"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_diagram_svg(&dialect_for_svg, &source_for_svg, cx);
                                }))
                                .child("SVG"),
                        )
                        .child(
                            div()
                                .id(("diagram-export-png", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Export to crisp PNG or SVG file"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.save_diagram_as_png(
                                        block_idx,
                                        dialect_for_png.clone(),
                                        source_for_png.clone(),
                                        window,
                                        cx,
                                    );
                                }))
                                .child("Export"),
                        )
                        .child(
                            div()
                                .id(("diagram-src-toggle", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .text_xs()
                                .cursor_pointer()
                                .bg(if show_source {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .text_color(if show_source {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .tooltip(tip(if show_source {
                                    "Switch back to rendered output"
                                } else {
                                    "Inspect raw source"
                                }))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(tab) = this.active_tab_mut() {
                                        tab.toggle_diagram_source(content_hash);
                                        cx.notify();
                                    }
                                }))
                                .child(if show_source {
                                    if is_math { "Equation" } else { "Diagram" }
                                } else {
                                    "Source"
                                }),
                        )
                        .child(
                            div()
                                .id(("copy-diagram", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy raw source"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        source_to_copy.clone(),
                                    ));
                                    this.set_status(
                                        format!("Copied {dialect_for_copy_msg} source"),
                                        cx,
                                    );
                                }))
                                .child(Icon::new(IconName::Copy).size(px(12.)))
                                .child("Copy"),
                        ),
                ),
        )
        .child(if show_source {
            div()
                .w_full()
                .px(px(14.))
                .py(px(12.))
                .bg(palette.code_bg)
                .font_family(code_font.family.clone())
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(palette.fg)
                .child(source.to_string())
                .into_any_element()
        } else {
            match entry {
                Some(DiagramEntry::Ready(rendered)) => {
                    let max_w = (app.settings.reader_max_width as f32 - 60.0).max(320.0);
                    let (disp_w, disp_h) = if rendered.logical_width > max_w {
                        let ratio = max_w / rendered.logical_width;
                        (max_w, (rendered.logical_height * ratio).max(24.0))
                    } else {
                        (rendered.logical_width, rendered.logical_height)
                    };
                    let click_src = source.to_string();
                    let click_dialect = dialect.clone();

                    div()
                        .id(("diagram-canvas", block_idx))
                        .w_full()
                        .p(px(if is_math { 14. } else { 16. }))
                        .flex()
                        .justify_center()
                        .items_center()
                        .cursor_pointer()
                        .tooltip(tip("Click to inspect in full-window Lightbox"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_diagram_lightbox(
                                click_dialect.clone(),
                                click_src.clone(),
                                content_hash,
                                cx,
                            );
                        }))
                        .child(
                            img(ImageSource::Image(rendered.image))
                                .w(px(disp_w))
                                .h(px(disp_h))
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element()
                }
                Some(DiagramEntry::Error(err)) => div()
                    .w_full()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.danger)
                            .child(Icon::new(IconName::CircleAlert).size(px(14.)))
                            .child(format!("{dialect_label} render error: {err}")),
                    )
                    .child(
                        div()
                            .p(px(10.))
                            .rounded(px(4.))
                            .bg(palette.code_bg)
                            .font_family(code_font.family.clone())
                            .text_xs()
                            .text_color(palette.fg_muted)
                            .child(source.to_string()),
                    )
                    .into_any_element(),
                Some(DiagramEntry::Loading) | None => div()
                    .w_full()
                    .h(px(if is_math { 72. } else { 120. }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .child(Icon::new(IconName::LoaderCircle).size(px(14.)))
                    .child(format!("Rendering {dialect_label} in pure Rust…"))
                    .into_any_element(),
            }
        })
}

#[allow(clippy::too_many_arguments)]
fn render_table(
    app: &VmdApp,
    tab_id: u64,
    block_idx: usize,
    source_range: Range<usize>,
    table: &Table,
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    if let Some(editor_state) = app.inline_table_editor.as_ref()
        && editor_state.tab_id == tab_id
        && editor_state.block_idx == block_idx
    {
        return crate::ui::table_editor::render_inline_visual_table_editor(
            editor_state,
            palette,
            cx,
        )
        .into_any_element();
    }

    let mut bold_font = base_font.clone();
    bold_font.weight = FontWeight::SEMIBOLD;

    let col_count = table
        .headers
        .len()
        .max(table.alignments.len())
        .max(table.rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);

    let align_of = |col: usize| -> ColumnAlign {
        table
            .alignments
            .get(col)
            .copied()
            .unwrap_or(ColumnAlign::None)
    };

    let has_merged = table.has_merged_cells();
    let active_sort = if has_merged {
        None
    } else {
        app.table_sorts.get(&(tab_id, block_idx)).copied()
    };
    let row_order: Vec<usize> = match active_sort {
        Some((sort_col, asc)) => {
            crate::editor_tools::sort_table_row_indices(table, sort_col, asc)
        }
        None => (0..table.rows.len()).collect(),
    };

    // Pre-build CSS Grid cells when merged spans are present (`colspan` / `rowspan`)
    let mut merged_grid_cells: Vec<AnyElement> = Vec::new();
    if has_merged {
        let total_body_rows = table.rows.len();
        if !table.headers.is_empty() {
            for c in 0..col_count {
                if table.is_covered_non_anchor(0, c) {
                    continue;
                }
                let cs = table.span_at(0, c).map_or(1, |s| s.colspan).min(col_count - c);
                let cell = table.headers.get(c).map(Vec::as_slice).unwrap_or(&[]);
                let align = align_of(c);
                let text_el = render_interactive_inlines(
                    app,
                    ("th-m", block_idx * 64 + c),
                    cell,
                    &bold_font,
                    code_font,
                    palette.fg_heading,
                    palette,
                    cx,
                );
                merged_grid_cells.push(
                    div()
                        .col_start((c + 1) as i16)
                        .col_end((c + 1 + cs) as i16)
                        .row_start(1)
                        .row_end(2)
                        .min_w_0()
                        .px(px(10.))
                        .py(px(7.))
                        .bg(palette.table_header_bg)
                        .border_b_1()
                        .border_color(palette.border)
                        .when(c + cs < col_count, |d| {
                            d.border_r_1().border_color(palette.border_subtle)
                        })
                        .flex()
                        .items_center()
                        .when(align == ColumnAlign::Center, |d| d.justify_center())
                        .when(align == ColumnAlign::Right, |d| d.justify_end())
                        .text_size(px(13.))
                        .child(text_el)
                        .into_any_element(),
                );
            }
        }
        for (ri, row) in table.rows.iter().enumerate() {
            let grid_r = ri + 1;
            for c in 0..col_count {
                if table.is_covered_non_anchor(grid_r, c) {
                    continue;
                }
                let (rs, cs) = table
                    .span_at(grid_r, c)
                    .map_or((1, 1), |s| (s.rowspan.min(total_body_rows - ri), s.colspan.min(col_count - c)));
                let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                let align = align_of(c);
                let text_el = render_interactive_inlines(
                    app,
                    ("td-m", block_idx * 1000 + ri * 32 + c),
                    cell,
                    base_font,
                    code_font,
                    palette.fg,
                    palette,
                    cx,
                );
                let striped = rs == 1 && ri % 2 == 1;
                merged_grid_cells.push(
                    div()
                        .col_start((c + 1) as i16)
                        .col_end((c + 1 + cs) as i16)
                        .row_start((grid_r + 1) as i16)
                        .row_end((grid_r + 1 + rs) as i16)
                        .min_w_0()
                        .px(px(10.))
                        .py(px(7.))
                        .when(striped, |d| d.bg(palette.table_stripe_bg))
                        .when(c + cs < col_count, |d| {
                            d.border_r_1().border_color(palette.border_subtle)
                        })
                        .when(ri + rs < total_body_rows, |d| {
                            d.border_b_1().border_color(palette.border_subtle)
                        })
                        .flex()
                        .items_center()
                        .when(align == ColumnAlign::Center, |d| d.justify_center())
                        .when(align == ColumnAlign::Right, |d| d.justify_end())
                        .text_size(px(13.))
                        .child(text_el)
                        .into_any_element(),
                );
            }
        }
    }

    let table_for_csv = table.clone();
    let table_for_tsv = table.clone();
    let table_for_md = table.clone();
    let order_csv = row_order.clone();
    let order_tsv = row_order.clone();
    let order_md = row_order.clone();

    div()
        .w_full()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .flex()
        .flex_col()
        // Compact table utility bar (row count, active sort reset, Copy CSV / TSV / Markdown)
        .child(
            div()
                .w_full()
                .px(px(10.))
                .py(px(4.))
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child(crate::ui::table_editor::icon_table().size(px(11.)))
                        .child(format!(
                            "{} row{} · {} col{}",
                            table.rows.len(),
                            if table.rows.len() == 1 { "" } else { "s" },
                            col_count,
                            if col_count == 1 { "" } else { "s" }
                        ))
                        .when(has_merged, |el| {
                            el.child(
                                div()
                                    .id(("tbl-merged-badge", block_idx))
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(palette.accent_soft)
                                    .text_color(palette.accent)
                                    .font_weight(FontWeight::MEDIUM)
                                    .tooltip(tip(
                                        "Contains merged cells (saved as portable HTML <table>)",
                                    ))
                                    .child("Merged"),
                            )
                        })
                        .when_some(active_sort, |el, (col, asc)| {
                            let col_name = table
                                .headers
                                .get(col)
                                .map(|c| Inline::plain_text(c))
                                .unwrap_or_else(|| format!("Col {}", col + 1));
                            el.child(
                                div()
                                    .id(("tbl-clear-sort", block_idx))
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(palette.accent_soft)
                                    .text_color(palette.accent)
                                    .cursor_pointer()
                                    .tooltip(tip("Click to reset original row order"))
                                    .hover(|s| s.opacity(0.85))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.clear_table_sort(tab_id, block_idx, cx);
                                    }))
                                    .child(format!(
                                        "Sorted by {} {} ×",
                                        col_name,
                                        if asc { "▲" } else { "▼" }
                                    )),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(10.))
                        .child(
                            div()
                                .id(("tbl-edit-visual", block_idx))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(palette.accent_soft)
                                .text_color(palette.accent)
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .tooltip(tip("Edit this table visually in place (spreadsheet grid)"))
                                .hover(|s| s.bg(palette.accent).text_color(rgb(0xffffff)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_inline_table_editor(
                                        tab_id,
                                        block_idx,
                                        source_range.clone(),
                                        window,
                                        cx,
                                    );
                                }))
                                .child(crate::ui::table_editor::icon_pencil().size(px(10.)))
                                .child("Edit"),
                        )
                        .child(
                            div()
                                .id(("tbl-copy-csv", block_idx))
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy table as CSV (preserving current sort)"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_table_export(
                                        &table_for_csv,
                                        &order_csv,
                                        crate::editor_tools::TableExportFormat::Csv,
                                        cx,
                                    );
                                }))
                                .child("CSV"),
                        )
                        .child(
                            div()
                                .id(("tbl-copy-tsv", block_idx))
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy table as TSV (Excel / Sheets ready)"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_table_export(
                                        &table_for_tsv,
                                        &order_tsv,
                                        crate::editor_tools::TableExportFormat::Tsv,
                                        cx,
                                    );
                                }))
                                .child("TSV"),
                        )
                        .child(
                            div()
                                .id(("tbl-copy-md", block_idx))
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy table as aligned GFM Markdown"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_table_export(
                                        &table_for_md,
                                        &order_md,
                                        crate::editor_tools::TableExportFormat::Markdown,
                                        cx,
                                    );
                                }))
                                .child("Markdown"),
                        ),
                ),
        )
        .when(has_merged, |el| {
            el.child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(col_count as u16)
                    .children(merged_grid_cells),
            )
        })
        .when(!has_merged && !table.headers.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .flex()
                    .bg(palette.table_header_bg)
                    .border_b_1()
                    .border_color(palette.border)
                    .children((0..col_count).map(|c| {
                        let cell = table.headers.get(c).map(Vec::as_slice).unwrap_or(&[]);
                        let is_sorted_col = active_sort.is_some_and(|(sc, _)| sc == c);
                        let sort_indicator = match active_sort {
                            Some((sc, true)) if sc == c => Some("▲"),
                            Some((sc, false)) if sc == c => Some("▼"),
                            _ => None,
                        };
                        let text_el = render_interactive_inlines(
                            app,
                            ("th", block_idx * 50 + c),
                            cell,
                            &bold_font,
                            code_font,
                            if is_sorted_col {
                                palette.accent
                            } else {
                                palette.fg_heading
                            },
                            palette,
                            cx,
                        );
                        table_cell_div(align_of(c), c + 1 < col_count, palette)
                            .id(("th-sort", block_idx * 64 + c))
                            .text_size(px(13.))
                            .gap(px(5.))
                            .cursor_pointer()
                            .tooltip(tip("Click to sort by this column (Asc / Desc / Original)"))
                            .hover(|s| s.bg(palette.hover_bg))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_table_sort(tab_id, block_idx, c, cx);
                            }))
                            .child(text_el)
                            .when_some(sort_indicator, |cell_div, ind| {
                                cell_div.child(
                                    div()
                                        .text_size(px(9.))
                                        .text_color(palette.accent)
                                        .flex_shrink_0()
                                        .child(ind),
                                )
                            })
                    })),
            )
        })
        .when(!has_merged, |el| {
            el.children(row_order.into_iter().enumerate().map(|(vis_idx, r_idx)| {
                let striped = vis_idx % 2 == 1;
                let row = table.rows.get(r_idx).map(Vec::as_slice).unwrap_or(&[]);
                div()
                    .w_full()
                    .flex()
                    .when(striped, |el| el.bg(palette.table_stripe_bg))
                    .when(vis_idx + 1 < table.rows.len(), |el| {
                        el.border_b_1().border_color(palette.border_subtle)
                    })
                    .children((0..col_count).map(|c| {
                        let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                        let text_el = render_interactive_inlines(
                            app,
                            ("td", block_idx * 1000 + r_idx * 30 + c),
                            cell,
                            base_font,
                            code_font,
                            palette.fg,
                            palette,
                            cx,
                        );
                        table_cell_div(align_of(c), c + 1 < col_count, palette)
                            .text_size(px(13.))
                            .child(text_el)
                    }))
            }))
        })
        .into_any_element()
}

fn render_live_query_block(
    app: &VmdApp,
    block_idx: usize,
    language: Option<&str>,
    source: &str,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let spec = crate::query::parse_vault_query(source);
    let is_okf_lang = language.is_some_and(|l| l.eq_ignore_ascii_case("okf-query"));
    let heading = spec.title.clone().unwrap_or_else(|| {
        if is_okf_lang {
            "Live OKF Query".to_string()
        } else {
            "Live Vault Query".to_string()
        }
    });
    let filter_badges = spec.active_filter_badges();

    let Some(index) = app.vault_query_index.as_ref() else {
        return div()
            .w_full()
            .p(px(14.))
            .rounded(px(7.))
            .border_1()
            .border_color(palette.border)
            .bg(palette.sidebar_bg)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .child(format!("{heading} — indexing workspace…")),
            )
            .child(
                div()
                    .id(("query-refresh-empty", block_idx))
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(palette.border)
                    .text_size(px(10.))
                    .text_color(palette.fg)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_vault_and_backlinks(cx);
                    }))
                    .child("Refresh"),
            )
            .into_any_element();
    };

    let result = crate::query::execute_vault_query(&spec, index);
    let cols = result.spec.columns.clone();
    let total_matched = result.total_matched;
    let total_indexed = result.total_indexed;
    let md_export = crate::query::query_result_to_markdown(&result, index.is_okf_bundle);

    div()
        .w_full()
        .rounded(px(7.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.editor_bg)
        .overflow_hidden()
        .flex()
        .flex_col()
        // Query Card Header
        .child(
            div()
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            Icon::new(IconName::Search)
                                .size(px(12.))
                                .text_color(palette.accent),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.fg_heading)
                                .child(heading),
                        )
                        .child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.accent_soft)
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent)
                                .child(format!("{total_matched} / {total_indexed}")),
                        )
                        .children(filter_badges.into_iter().take(4).map(|b| {
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.editor_bg)
                                .border_1()
                                .border_color(palette.border_subtle)
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .child(b)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .flex_shrink_0()
                        .child(
                            div()
                                .id(("query-copy-md", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy evaluated live table as static GFM Markdown"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_live_query_markdown(md_export.clone(), cx);
                                }))
                                .child("Copy MD"),
                        )
                        .child(
                            div()
                                .id(("query-refresh", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .text_size(px(10.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Re-scan workspace notes for live query"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_vault_and_backlinks(cx);
                                }))
                                .child("Refresh"),
                        )
                        .child(
                            div()
                                .id(("query-open-health", block_idx))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .text_size(px(10.))
                                .text_color(palette.accent)
                                .cursor_pointer()
                                .tooltip(tip("Open Vault & OKF Health Dashboard (Ctrl+Alt+H)"))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_health_dashboard(cx);
                                }))
                                .child("Health"),
                        ),
                ),
        )
        // Column Headers
        .child(
            div()
                .w_full()
                .flex()
                .bg(palette.table_header_bg)
                .border_b_1()
                .border_color(palette.border)
                .children(cols.iter().enumerate().map(|(c_idx, col)| {
                    let is_title =
                        col.eq_ignore_ascii_case("title") || col.eq_ignore_ascii_case("name");
                    div()
                        .when(is_title, |d| d.flex_grow(2.0).flex_basis(px(180.)))
                        .when(!is_title, |d| d.flex_1())
                        .min_w_0()
                        .px(px(10.))
                        .py(px(6.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_heading)
                        .when(c_idx + 1 < cols.len(), |d| {
                            d.border_r_1().border_color(palette.border_subtle)
                        })
                        .child(crate::query::column_display_header(col))
                })),
        )
        // Empty state
        .when(result.rows.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .px(px(12.))
                    .py(px(14.))
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .child("No notes match the current query filters."),
            )
        })
        // Clickable Live Result Rows
        .children(result.rows.into_iter().enumerate().map(|(r_idx, rec)| {
            let striped = r_idx % 2 == 1;
            let open_path = rec.path.clone();
            let cols_ref = &cols;
            div()
                .id(("query-row", block_idx * 500 + r_idx))
                .w_full()
                .flex()
                .items_center()
                .when(striped, |d| d.bg(palette.table_stripe_bg))
                .border_b_1()
                .border_color(palette.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(palette.hover_bg))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_path(open_path.clone(), window, cx);
                }))
                .children(cols_ref.iter().enumerate().map(|(c_idx, col)| {
                    let col_low = col.to_ascii_lowercase();
                    let is_title = col_low == "title" || col_low == "name";
                    let val = rec.column_value(col);
                    let cell_color = match col_low.as_str() {
                        "title" | "name" => palette.link,
                        "status" if val.eq_ignore_ascii_case("draft") => palette.warning,
                        "status" if val.eq_ignore_ascii_case("deprecated") => palette.danger,
                        "status" if val.eq_ignore_ascii_case("stable") => palette.success,
                        "trust" | "trust_tier" if val.contains("human") => palette.success,
                        "trust" | "trust_tier" if val.contains("unverified") => palette.warning,
                        "stale" | "stale_after" if rec.is_stale => palette.warning,
                        _ => palette.fg,
                    };
                    div()
                        .when(is_title, |d| d.flex_grow(2.0).flex_basis(px(180.)))
                        .when(!is_title, |d| d.flex_1())
                        .min_w_0()
                        .px(px(10.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .text_color(cell_color)
                        .when(is_title, |d| d.font_weight(FontWeight::MEDIUM))
                        .when(c_idx + 1 < cols_ref.len(), |d| {
                            d.border_r_1().border_color(palette.border_subtle)
                        })
                        .truncate()
                        .child(if val.is_empty() { "—".to_string() } else { val })
                }))
        }))
        .into_any_element()
}

fn table_cell_div(align: ColumnAlign, right_border: bool, palette: &VmdPalette) -> Div {
    let d = div()
        .flex_1()
        .min_w_0()
        .px(px(12.))
        .py(px(8.))
        .flex()
        .items_center()
        .when(right_border, |el| {
            el.border_r_1().border_color(palette.border_subtle)
        });
    match align {
        ColumnAlign::Center => d.justify_center(),
        ColumnAlign::Right => d.justify_end(),
        ColumnAlign::Left | ColumnAlign::None => d.justify_start(),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_footnotes(
    app: &VmdApp,
    tab: &DocumentTab,
    footnotes: &[FootnoteDef],
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
    highlight_theme: &std::sync::Arc<gpui_kit::component::highlighter::HighlightTheme>,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    div()
        .w_full()
        .mt(px(18.))
        .pt(px(14.))
        .border_t_1()
        .border_color(palette.border)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.fg_muted)
                .child("FOOTNOTES"),
        )
        .children(footnotes.iter().enumerate().map(|(fi, f)| {
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_sm()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(format!("[{}]", f.label)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .children(f.blocks.iter().enumerate().map(|(bi, child)| {
                            render_block(
                                app,
                                tab,
                                child,
                                900_000 + fi * 100 + bi,
                                1,
                                None,
                                1,
                                1,
                                palette,
                                base_font,
                                code_font,
                                highlight_theme,
                                window,
                                cx,
                            )
                        })),
                )
        }))
}

fn alert_icon(kind: AlertKind) -> IconName {
    match kind {
        AlertKind::Note | AlertKind::Info | AlertKind::Abstract => IconName::Info,
        AlertKind::Tip | AlertKind::Success | AlertKind::Todo => IconName::CircleCheck,
        AlertKind::Important | AlertKind::Question => IconName::Bell,
        AlertKind::Warning => IconName::TriangleAlert,
        AlertKind::Caution | AlertKind::Failure | AlertKind::Danger | AlertKind::Bug => {
            IconName::CircleAlert
        }
        AlertKind::Example => IconName::BookOpen,
        AlertKind::Quote => IconName::FileText,
    }
}

#[derive(Debug, Clone)]
enum InlineLinkTarget {
    MarkdownUrl(String),
    Wikilink {
        target: String,
        anchor: Option<String>,
        resolved: bool,
    },
    Tag(String),
    WritingIssue {
        tooltip: String,
    },
}

/// Renders a paragraph with hybrid inline LaTeX math support:
/// - Simple `$...$` (`$E=mc^2$`, `$\alpha+\beta$`) stays inline in crisp Unicode typography.
/// - Complex `$...$` (`$\frac{a}{b}$`, `$\sum_{i=1}^n$`, `$\sqrt{x}$`) renders as crisp
///   inline STIX Two Math PNG chips when cached, wrapped naturally with surrounding text!
#[allow(clippy::too_many_arguments)]
fn render_paragraph_inlines(
    app: &VmdApp,
    id: (&'static str, usize),
    inlines: &[Inline],
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> AnyElement {
    let has_ready_complex_math = inlines.iter().any(|inl| {
        if let Inline::Math(tex) = inl
            && crate::dialects::latex::is_complex_inline_math(tex)
        {
            let key = DiagramCacheKey::for_inline_math(
                tex,
                palette.dark,
                app.settings.viewer_font_size,
                app.settings.mermaid_scale_tenths,
            );
            matches!(app.diagram_cache.get(key), Some(DiagramEntry::Ready(_)))
        } else {
            false
        }
    });

    if !has_ready_complex_math {
        return render_interactive_inlines(app, id, inlines, base_font, code_font, base_color, palette, cx);
    }

    // Split top-level paragraph inlines around complex inline math expressions so each complex
    // equation renders as a crisp STIX Two Math GPU texture seamlessly inline with text runs.
    let mut parts: Vec<AnyElement> = Vec::new();
    let mut chunk_start = 0usize;
    let mut part_idx = 0usize;

    for (i, inl) in inlines.iter().enumerate() {
        if let Inline::Math(tex) = inl
            && crate::dialects::latex::is_complex_inline_math(tex)
        {
            let key = DiagramCacheKey::for_inline_math(
                tex,
                palette.dark,
                app.settings.viewer_font_size,
                app.settings.mermaid_scale_tenths,
            );
            if let Some(DiagramEntry::Ready(rendered)) = app.diagram_cache.get(key).cloned() {
                if i > chunk_start {
                    let el = render_interactive_inlines(
                        app,
                        (id.0, id.1 * 100 + part_idx),
                        &inlines[chunk_start..i],
                        base_font,
                        code_font,
                        base_color,
                        palette,
                        cx,
                    );
                    parts.push(el);
                    part_idx += 1;
                }
                parts.push(
                    div()
                        .flex()
                        .items_center()
                        .px(px(3.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .bg(palette.blockquote_bg)
                        .child(
                            img(ImageSource::Image(rendered.image))
                                .w(px(rendered.logical_width))
                                .h(px(rendered.logical_height))
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element(),
                );
                part_idx += 1;
                chunk_start = i + 1;
            }
        }
    }

    if chunk_start < inlines.len() {
        let el = render_interactive_inlines(
            app,
            (id.0, id.1 * 100 + part_idx),
            &inlines[chunk_start..],
            base_font,
            code_font,
            base_color,
            palette,
            cx,
        );
        parts.push(el);
    }

    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(4.))
        .gap_y(px(2.))
        .children(parts)
        .into_any_element()
}

/// Renders rich inline Markdown (`StyledText`), automatically upgrading to `InteractiveText`
/// with clickable Markdown links, Obsidian `[[wikilinks]]`, and `#tag` pills.
#[allow(clippy::too_many_arguments)]
fn render_interactive_inlines(
    app: &VmdApp,
    id: impl Into<ElementId>,
    inlines: &[Inline],
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> AnyElement {
    let (styled, links) =
        build_inline_styled_text(app, inlines, base_font, code_font, base_color, palette);
    if links.is_empty() {
        return styled.into_any_element();
    }

    let ranges: Vec<Range<usize>> = links.iter().map(|(r, _)| r.clone()).collect();
    let targets_for_click: Vec<InlineLinkTarget> = links.iter().map(|(_, t)| t.clone()).collect();
    let links_for_tip = links;
    let entity = cx.entity().downgrade();

    InteractiveText::new(id, styled)
        .on_click(ranges, move |range_ix, window, app_cx| {
            if let Some(target) = targets_for_click.get(range_ix).cloned()
                && let Some(ent) = entity.upgrade()
            {
                ent.update(app_cx, |this, cx| match target {
                    InlineLinkTarget::MarkdownUrl(url) => {
                        this.activate_markdown_link(&url, window, cx);
                    }
                    InlineLinkTarget::Wikilink { target, anchor, .. } => {
                        this.activate_wikilink(&target, anchor.as_deref(), window, cx);
                    }
                    InlineLinkTarget::Tag(tag) => {
                        this.search_for_tag(&tag, window, cx);
                    }
                    InlineLinkTarget::WritingIssue { .. } => {
                        if !this.writing_popover_open {
                            this.toggle_writing_popover(window, cx);
                        }
                    }
                });
            }
        })
        .tooltip(move |char_ix, window, app_cx| {
            for (range, target) in &links_for_tip {
                if range.contains(&char_ix) {
                    let msg = match target {
                        InlineLinkTarget::MarkdownUrl(url) => format!("Open link: {url}"),
                        InlineLinkTarget::Wikilink {
                            target,
                            anchor,
                            resolved,
                        } => {
                            let display = match anchor {
                                Some(h) if !target.is_empty() => format!("{target}#{h}"),
                                Some(h) => format!("#{h}"),
                                None => target.clone(),
                            };
                            if *resolved {
                                format!("Open note: [[{display}]]")
                            } else {
                                format!("Create note: [[{display}]]")
                            }
                        }
                        InlineLinkTarget::Tag(tag) => format!("Search workspace for #{tag}"),
                        InlineLinkTarget::WritingIssue { tooltip } => tooltip.clone(),
                    };
                    return Some(tip(msg)(window, app_cx));
                }
            }
            None
        })
        .into_any_element()
}

fn build_inline_styled_text(
    app: &VmdApp,
    inlines: &[Inline],
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
) -> (StyledText, Vec<(Range<usize>, InlineLinkTarget)>) {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut links = Vec::new();
    let state = InlineStyleState {
        bold: base_font.weight == FontWeight::BOLD || base_font.weight == FontWeight::SEMIBOLD,
        italic: false,
        strikethrough: false,
        link: false,
    };
    emit_inlines(
        app,
        inlines,
        state,
        base_font,
        code_font,
        base_color,
        palette,
        &mut text,
        &mut runs,
        &mut links,
    );
    if text.is_empty() {
        return (StyledText::new(" "), Vec::new());
    }
    if app.settings.writing_show_squigglies
        && let Some(tab) = app.active_tab()
        && !tab.writing_issues.is_empty()
    {
        overlay_writing_squigglies_on_runs(
            &text,
            &mut runs,
            &mut links,
            &tab.writing_issues,
            &code_font.family,
            palette,
        );
    }
    (
        StyledText::new(SharedString::from(text)).with_runs(runs),
        links,
    )
}

fn overlay_writing_squigglies_on_runs(
    text: &str,
    runs: &mut Vec<TextRun>,
    links: &mut Vec<(Range<usize>, InlineLinkTarget)>,
    issues: &[crate::writing::WritingIssue],
    code_font_family: &SharedString,
    palette: &VmdPalette,
) {
    // Collect non-overlapping matches of detected writing issues inside plain prose runs.
    let mut matches: Vec<(Range<usize>, crate::writing::WritingIssueKind, String)> = Vec::new();
    for issue in issues {
        let needle = issue.original.as_str();
        if needle.is_empty() || needle.len() > text.len() {
            continue;
        }
        let mut search_start = 0usize;
        while let Some(rel) = text[search_start..].find(needle) {
            let start = search_start + rel;
            let end = start + needle.len();
            search_start = end;

            let left_ok = start == 0
                || !text[..start]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric);
            let right_ok = end == text.len()
                || !text[end..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric);
            if !left_ok || !right_ok {
                continue;
            }
            // Skip spans overlapping existing clickable links or already-matched issues
            if links.iter().any(|(r, _)| r.start < end && start < r.end)
                || matches.iter().any(|(r, _, _)| r.start < end && start < r.end)
            {
                continue;
            }
            let preview = if issue.suggestions.is_empty() {
                String::new()
            } else {
                let s: Vec<&str> = issue
                    .suggestions
                    .iter()
                    .take(3)
                    .map(|x| x.label.as_str())
                    .collect();
                format!(" → {}", s.join(", "))
            };
            let tip_text = format!(
                "{}: {}{} (Click for suggestions)",
                issue.kind.label(),
                issue.message,
                preview
            );
            matches.push((start..end, issue.kind, tip_text));
        }
    }
    if matches.is_empty() {
        return;
    }
    matches.sort_by_key(|(r, _, _)| r.start);

    // Split `runs` cleanly to apply wavy underlines without touching inline-code runs.
    let mut new_runs: Vec<TextRun> = Vec::with_capacity(runs.len() + matches.len() * 2);
    let mut cursor = 0usize;
    let mut accepted_links: Vec<(Range<usize>, InlineLinkTarget)> = Vec::new();

    for run in runs.drain(..) {
        let run_start = cursor;
        let run_end = cursor + run.len;
        cursor = run_end;

        let is_code_run = run.font.family == *code_font_family;
        if is_code_run {
            new_runs.push(run);
            continue;
        }

        let mut pos = run_start;
        for (m_range, kind, tip_text) in &matches {
            if m_range.end <= pos || m_range.start >= run_end {
                continue;
            }
            let seg_start = m_range.start.max(pos);
            let seg_end = m_range.end.min(run_end);
            if seg_start > pos {
                let mut before = run.clone();
                before.len = seg_start - pos;
                new_runs.push(before);
            }
            let color: Hsla = match kind {
                crate::writing::WritingIssueKind::Spelling => palette.danger,
                crate::writing::WritingIssueKind::Grammar => palette.warning,
                crate::writing::WritingIssueKind::Style => palette.accent,
            };
            let mut underlined = run.clone();
            underlined.len = seg_end - seg_start;
            underlined.underline = Some(UnderlineStyle {
                thickness: px(1.5),
                color: Some(color),
                wavy: true,
            });
            new_runs.push(underlined);
            if seg_start == m_range.start && seg_end == m_range.end {
                accepted_links.push((
                    m_range.clone(),
                    InlineLinkTarget::WritingIssue {
                        tooltip: tip_text.clone(),
                    },
                ));
            }
            pos = seg_end;
        }
        if pos < run_end {
            let mut after = run;
            after.len = run_end - pos;
            new_runs.push(after);
        }
    }

    *runs = new_runs;
    links.extend(accepted_links);
    links.sort_by_key(|(r, _)| r.start);
}

#[derive(Clone, Copy)]
struct InlineStyleState {
    bold: bool,
    italic: bool,
    strikethrough: bool,
    link: bool,
}

#[allow(clippy::too_many_arguments)]
fn emit_inlines(
    app: &VmdApp,
    inlines: &[Inline],
    state: InlineStyleState,
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
    out_text: &mut String,
    out_runs: &mut Vec<TextRun>,
    out_links: &mut Vec<(Range<usize>, InlineLinkTarget)>,
) {
    for inline in inlines {
        match inline {
            Inline::Text(s) => {
                if s.is_empty() {
                    continue;
                }
                let mut font = base_font.clone();
                if state.bold {
                    font.weight = FontWeight::BOLD;
                }
                if state.italic {
                    font.style = FontStyle::Italic;
                }
                let color = if state.link { palette.link } else { base_color };
                out_text.push_str(s);
                out_runs.push(TextRun {
                    len: s.len(),
                    font,
                    color,
                    background_color: None,
                    underline: state.link.then_some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(palette.link),
                        wavy: false,
                    }),
                    strikethrough: state.strikethrough.then_some(StrikethroughStyle {
                        thickness: px(1.),
                        color: Some(color),
                    }),
                });
            }
            Inline::Code(code) => {
                let padded = format!(" {code} ");
                out_text.push_str(&padded);
                out_runs.push(TextRun {
                    len: padded.len(),
                    font: code_font.clone(),
                    color: palette.inline_code_fg,
                    background_color: Some(palette.inline_code_bg),
                    underline: None,
                    strikethrough: state.strikethrough.then_some(StrikethroughStyle {
                        thickness: px(1.),
                        color: Some(palette.inline_code_fg),
                    }),
                });
            }
            Inline::Math(tex) => {
                let pretty = crate::dialects::latex::latex_to_unicode_text(tex);
                let padded = format!(" {pretty} ");
                let mut math_font = base_font.clone();
                math_font.style = FontStyle::Italic;
                out_text.push_str(&padded);
                out_runs.push(TextRun {
                    len: padded.len(),
                    font: math_font,
                    color: palette.fg_heading,
                    background_color: Some(palette.blockquote_bg),
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::Strong(children) => {
                let mut next = state;
                next.bold = true;
                emit_inlines(
                    app, children, next, base_font, code_font, base_color, palette, out_text,
                    out_runs, out_links,
                );
            }
            Inline::Emphasis(children) => {
                let mut next = state;
                next.italic = true;
                emit_inlines(
                    app, children, next, base_font, code_font, base_color, palette, out_text,
                    out_runs, out_links,
                );
            }
            Inline::Strikethrough(children) => {
                let mut next = state;
                next.strikethrough = true;
                emit_inlines(
                    app, children, next, base_font, code_font, base_color, palette, out_text,
                    out_runs, out_links,
                );
            }
            Inline::Link { children, url, .. } => {
                let mut next = state;
                next.link = true;
                let start_byte = out_text.len();
                if children.is_empty() {
                    emit_inlines(
                        app,
                        &[Inline::Text(url.clone())],
                        next,
                        base_font,
                        code_font,
                        base_color,
                        palette,
                        out_text,
                        out_runs,
                        out_links,
                    );
                } else {
                    emit_inlines(
                        app, children, next, base_font, code_font, base_color, palette, out_text,
                        out_runs, out_links,
                    );
                }
                let end_byte = out_text.len();
                if end_byte > start_byte && !url.is_empty() {
                    out_links.push((start_byte..end_byte, InlineLinkTarget::MarkdownUrl(url.clone())));
                }
            }
            Inline::Wikilink {
                target,
                anchor,
                alias,
            } => {
                let label = if let Some(a) = alias {
                    a.clone()
                } else if let Some(h) = anchor {
                    if target.is_empty() {
                        format!("#{h}")
                    } else {
                        format!("{target} › {h}")
                    }
                } else {
                    target.clone()
                };
                let resolved = target.is_empty() || app.resolve_wikilink_in_vault(target).is_some();
                let color = if resolved {
                    palette.review_accent
                } else {
                    palette.fg_muted
                };
                let start_byte = out_text.len();
                let mut font = base_font.clone();
                if state.bold {
                    font.weight = FontWeight::BOLD;
                }
                if !resolved {
                    font.style = FontStyle::Italic;
                }
                out_text.push_str(&label);
                out_runs.push(TextRun {
                    len: label.len(),
                    font,
                    color,
                    background_color: Some(if resolved {
                        palette.review_bg
                    } else {
                        palette.blockquote_bg
                    }),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(color),
                        wavy: !resolved,
                    }),
                    strikethrough: None,
                });
                let end_byte = out_text.len();
                if end_byte > start_byte {
                    out_links.push((
                        start_byte..end_byte,
                        InlineLinkTarget::Wikilink {
                            target: target.clone(),
                            anchor: anchor.clone(),
                            resolved,
                        },
                    ));
                }
            }
            Inline::Embed {
                target,
                anchor,
                alias_or_width,
            } => {
                let label = format!(" ↗ {} ", alias_or_width.as_deref().unwrap_or(target));
                let resolved = target.is_empty() || app.resolve_wikilink_in_vault(target).is_some();
                let start_byte = out_text.len();
                out_text.push_str(&label);
                out_runs.push(TextRun {
                    len: label.len(),
                    font: base_font.clone(),
                    color: if resolved { palette.accent } else { palette.warning },
                    background_color: Some(palette.accent_soft),
                    underline: None,
                    strikethrough: None,
                });
                let end_byte = out_text.len();
                out_links.push((
                    start_byte..end_byte,
                    InlineLinkTarget::Wikilink {
                        target: target.clone(),
                        anchor: anchor.clone(),
                        resolved,
                    },
                ));
            }
            Inline::Tag(tag) => {
                let pill = format!(" #{tag} ");
                let start_byte = out_text.len();
                let mut font = base_font.clone();
                font.weight = FontWeight::MEDIUM;
                out_text.push_str(&pill);
                out_runs.push(TextRun {
                    len: pill.len(),
                    font,
                    color: palette.accent,
                    background_color: Some(palette.accent_soft),
                    underline: None,
                    strikethrough: None,
                });
                let end_byte = out_text.len();
                out_links.push((start_byte..end_byte, InlineLinkTarget::Tag(tag.clone())));
            }
            Inline::Image { alt, url } => {
                let label = if alt.is_empty() {
                    format!("[image: {url}]")
                } else {
                    format!("[image: {alt}]")
                };
                out_text.push_str(&label);
                out_runs.push(TextRun {
                    len: label.len(),
                    font: base_font.clone(),
                    color: palette.fg_muted,
                    background_color: Some(palette.inline_code_bg),
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::FootnoteRef(label) => {
                let text = format!("[{label}]");
                let mut font = base_font.clone();
                font.weight = FontWeight::SEMIBOLD;
                out_text.push_str(&text);
                out_runs.push(TextRun {
                    len: text.len(),
                    font,
                    color: palette.accent,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::SoftBreak => {
                out_text.push(' ');
                out_runs.push(TextRun {
                    len: 1,
                    font: base_font.clone(),
                    color: base_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::HardBreak => {
                out_text.push('\n');
                out_runs.push(TextRun {
                    len: 1,
                    font: base_font.clone(),
                    color: base_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
        }
    }
}

/// VS Code-inspired Welcome page shown when VMD opens with no file argument.
pub fn render_welcome_surface(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let recent_files: Vec<_> = app.history.recent_files.iter().take(8).cloned().collect();
    let recent_folders: Vec<_> = app.history.recent_folders.iter().take(6).cloned().collect();

    div()
        .size_full()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        .flex()
        .items_center()
        .justify_center()
        .p(px(32.))
        .child(
            div()
                .w_full()
                .max_w(px(740.))
                .flex()
                .flex_col()
                .gap(px(26.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(32.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.fg_heading)
                                .child("VMD"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.fg_muted)
                                .child("Native Markdown & pure-Rust Mermaid sidecar for human and agentic software engineering — with live Follow Agent hot-reload, embedded MCP server, and SHA-256 auto-updates."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .flex_wrap()
                        .child(welcome_action_btn(
                            "welcome-open-file",
                            IconName::FileText,
                            "Open Markdown File…",
                            true,
                            palette,
                            tip_action("Open a Markdown file in View mode", OpenFileAction),
                            cx.listener(|this, _, window, cx| {
                                this.prompt_open_file(window, cx);
                            }),
                        ))
                        .child(welcome_action_btn(
                            "welcome-open-folder",
                            IconName::FolderOpen,
                            "Open Folder…",
                            false,
                            palette,
                            tip_action("Browse a folder in Explorer", OpenFolderAction),
                            cx.listener(|this, _, window, cx| {
                                this.prompt_open_folder(window, cx);
                            }),
                        ))
                        .child(welcome_action_btn(
                            "welcome-new-file",
                            IconName::Plus,
                            "New Markdown",
                            false,
                            palette,
                            tip_action("Create a new untitled Markdown document", NewFileAction),
                            cx.listener(|this, _, window, cx| {
                                this.new_untitled_tab(window, cx);
                            }),
                        ))
                        .child(welcome_action_btn(
                            "welcome-command-palette",
                            IconName::SquareTerminal,
                            "Command Palette",
                            false,
                            palette,
                            tip_action("Run any VMD or Agent command", OpenCommandPalette),
                            cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteMode::Commands, "", window, cx);
                            }),
                        ))
                        .child(welcome_action_btn(
                            "welcome-copy-mcp",
                            IconName::Network,
                            "Copy MCP Config",
                            false,
                            palette,
                            tip("Copy stdio MCP Server config (`vmd mcp`) to clipboard"),
                            cx.listener(|this, _, _, cx| {
                                this.copy_mcp_config(cx);
                            }),
                        ))
                        .child(welcome_action_btn(
                            "welcome-showcase",
                            IconName::BookOpen,
                            "Open Showcase",
                            false,
                            palette,
                            tip("Preview built-in GFM + Mermaid showcase document"),
                            cx.listener(|this, _, window, cx| {
                                this.open_builtin_showcase(window, cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(28.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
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
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.fg_muted)
                                                .child("RECENT FILES"),
                                        )
                                        .when(!recent_files.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .id("welcome-rf-clear-all")
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(3.))
                                                    .text_size(px(11.))
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Clear all cached recent files"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.danger)
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.clear_recent_files(cx);
                                                    }))
                                                    .child("Clear all"),
                                            )
                                        }),
                                )
                                .when(recent_files.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.fg_muted)
                                            .child("No standalone recent files yet."),
                                    )
                                })
                                .children(recent_files.into_iter().enumerate().map(|(i, path)| {
                                    let (name, parent) = short_path_label(&path);
                                    let open_p = path.clone();
                                    let rm_p = path;
                                    div()
                                        .id(("welcome-rf", i))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.))
                                        .px(px(8.))
                                        .py(px(5.))
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .tooltip(tip(open_p.to_string_lossy().to_string()))
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_standalone_file_path(
                                                open_p.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(palette.link)
                                                        .truncate()
                                                        .child(name),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.))
                                                        .text_color(palette.fg_muted)
                                                        .truncate()
                                                        .child(parent),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id(("welcome-rf-rm", i))
                                                .p(px(3.))
                                                .rounded(px(3.))
                                                .text_color(palette.fg_muted)
                                                .tooltip(tip("Remove from cached history"))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg)
                                                        .text_color(palette.danger)
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.remove_recent_file(&rm_p, cx);
                                                }))
                                                .child(Icon::new(IconName::Close).size(px(11.))),
                                        )
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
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
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.fg_muted)
                                                .child("RECENT FOLDERS"),
                                        )
                                        .when(!recent_folders.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .id("welcome-rd-clear-all")
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(3.))
                                                    .text_size(px(11.))
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Clear all cached recent folders"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg)
                                                            .text_color(palette.danger)
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.clear_recent_folders(cx);
                                                    }))
                                                    .child("Clear all"),
                                            )
                                        }),
                                )
                                .when(recent_folders.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.fg_muted)
                                            .child("No opened folders yet."),
                                    )
                                })
                                .children(recent_folders.into_iter().enumerate().map(|(i, path)| {
                                    let (name, parent) = short_path_label(&path);
                                    let open_p = path.clone();
                                    let rm_p = path;
                                    div()
                                        .id(("welcome-rd", i))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.))
                                        .px(px(8.))
                                        .py(px(5.))
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .tooltip(tip(open_p.to_string_lossy().to_string()))
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_folder_path(open_p.clone(), cx);
                                        }))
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
                                                        .child(name),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.))
                                                        .text_color(palette.fg_muted)
                                                        .truncate()
                                                        .child(parent),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id(("welcome-rd-rm", i))
                                                .p(px(3.))
                                                .rounded(px(3.))
                                                .text_color(palette.fg_muted)
                                                .tooltip(tip("Remove from cached history"))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg)
                                                        .text_color(palette.danger)
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.remove_recent_folder(&rm_p, cx);
                                                }))
                                                .child(Icon::new(IconName::Close).size(px(11.))),
                                        )
                                })),
                        ),
                )
                .child(
                    div()
                        .pt(px(12.))
                        .border_t_1()
                        .border_color(palette.border_subtle)
                        .flex()
                        .gap(px(16.))
                        .flex_wrap()
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child("Ctrl+P  Quick Open / @Heading")
                        .child("Ctrl+Shift+P  Commands")
                        .child("Ctrl+F  Find")
                        .child("Ctrl+Shift+L  Follow Agent")
                        .child("Ctrl+Shift+A  Pin Sidecar")
                        .child("Esc  Minimize to Tray"),
                ),
        )
}

fn welcome_action_btn(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    primary: bool,
    palette: &VmdPalette,
    tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(34.))
        .px(px(14.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .gap(px(7.))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .tooltip(tooltip)
        .bg(if primary {
            palette.accent
        } else {
            palette.code_header_bg
        })
        .border_1()
        .border_color(if primary {
            palette.accent
        } else {
            palette.border
        })
        .text_color(if primary {
            rgb(0xffffff).into()
        } else {
            palette.fg
        })
        .hover(|s| s.opacity(0.9))
        .on_click(on_click)
        .child(Icon::new(icon).size(px(14.)))
        .child(label)
}
