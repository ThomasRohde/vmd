//! Rendered Markdown Rich Git Diff & Per-Block Accept/Revert Surface (`Ctrl+Alt+D`).
//!
//! Compares the active document against Git `HEAD`, recent Git commits, or the pre-agent
//! live edit baseline, rendering added, removed, and modified prose, tables, code blocks,
//! and before/after Mermaid/Graphviz/LaTeX diagrams with 1-click per-block Accept & Revert.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{ToggleDiffViewAction, VmdApp};
use crate::git::{DiffBaseline, DiffHunk, diff_markdown_blocks};
use crate::state::{DocumentTab, ViewMode};
use crate::ui::viewer::render_block;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::workspace::byte_offset_to_line;
use crate::writing::TabWritingShared;

pub fn render_diff_surface(
    app: &VmdApp,
    tab: &DocumentTab,
    palette: &VmdPalette,
    viewport: Size<Pixels>,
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

    let side_by_side = f32::from(viewport.width) >= 1040.0;
    let has_live_baseline = tab.last_accepted_content.is_some();
    let commits = app.diff_recent_commits.clone();
    let active_baseline = app.diff_baseline.clone();
    let changes_only = app.diff_changes_only;
    let diff_error = app.diff_error.clone();
    let diff_loading = app.diff_loading;

    let computed_diff = app.diff_base_content.as_deref().map(|base_md| {
        diff_markdown_blocks(
            base_md,
            &tab.content,
            &tab.parsed,
            app.settings.dialect_options(),
        )
    });

    let (added_count, modified_count, removed_count) = computed_diff
        .as_ref()
        .map(|d| (d.added_count, d.modified_count, d.removed_count))
        .unwrap_or((0, 0, 0));
    let total_changes = added_count + modified_count + removed_count;

    // Header bar
    let header = div()
        .w_full()
        .px(px(16.))
        .py(px(10.))
        .border_b_1()
        .border_color(palette.border)
        .bg(palette.sidebar_bg)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(
                            Icon::new(IconName::Network)
                                .size(px(14.))
                                .text_color(palette.accent),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.fg_heading)
                                .child(format!("Rich Diff — {}", tab.title)),
                        )
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(palette.accent_soft)
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent)
                                .child(format!("vs {}", active_baseline.label())),
                        )
                        .when(total_changes > 0, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(11.))
                                    .when(added_count > 0, |d| {
                                        d.child(
                                            div()
                                                .text_color(palette.success)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(format!("+{added_count}")),
                                        )
                                    })
                                    .when(modified_count > 0, |d| {
                                        d.child(
                                            div()
                                                .text_color(palette.warning)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(format!("~{modified_count}")),
                                        )
                                    })
                                    .when(removed_count > 0, |d| {
                                        d.child(
                                            div()
                                                .text_color(palette.danger)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(format!("-{removed_count}")),
                                        )
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("diff-toggle-changes-only")
                                .px(px(8.))
                                .py(px(3.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if changes_only {
                                    palette.accent
                                } else {
                                    palette.border
                                })
                                .bg(if changes_only {
                                    palette.accent_soft
                                } else {
                                    palette.code_bg
                                })
                                .text_size(px(11.))
                                .text_color(if changes_only {
                                    palette.accent
                                } else {
                                    palette.fg
                                })
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.diff_changes_only = !this.diff_changes_only;
                                    cx.notify();
                                }))
                                .child(if changes_only {
                                    "Changes Only"
                                } else {
                                    "Full Document"
                                }),
                        )
                        .when(total_changes > 0, |el| {
                            el.child(
                                div()
                                    .id("diff-accept-all")
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded(px(4.))
                                    .bg(rgba(0x3fb95026))
                                    .border_1()
                                    .border_color(palette.success)
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.success)
                                    .cursor_pointer()
                                    .tooltip(tip("Accept all current changes and clear pending diff markers"))
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.accept_all_diff_hunks(cx);
                                    }))
                                    .child("Accept All"),
                            )
                            .child(
                                div()
                                    .id("diff-revert-all")
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded(px(4.))
                                    .bg(rgba(0xf14c4c22))
                                    .border_1()
                                    .border_color(palette.danger)
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.danger)
                                    .cursor_pointer()
                                    .tooltip(tip("Revert entire document back to the selected baseline"))
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.revert_all_diff_hunks(window, cx);
                                    }))
                                    .child("Revert All"),
                            )
                        })
                        .child(
                            div()
                                .id("diff-close-btn")
                                .px(px(8.))
                                .py(px(3.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.code_bg)
                                .text_size(px(11.))
                                .text_color(palette.fg)
                                .cursor_pointer()
                                .tooltip(tip_action("Close Rich Diff (Esc)", ToggleDiffViewAction))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_diff_view(window, cx);
                                }))
                                .child("Close"),
                        ),
                ),
        )
        // Baseline selector strip (`HEAD`, `Live Agent`, recent commits)
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_muted)
                        .child("COMPARE:"),
                )
                .child(baseline_chip(
                    "diff-base-head",
                    "HEAD",
                    matches!(&active_baseline, DiffBaseline::GitRef { git_ref, .. } if git_ref == "HEAD"),
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.select_diff_baseline(DiffBaseline::head(), cx);
                    }),
                ))
                .when(has_live_baseline, |el| {
                    el.child(baseline_chip(
                        "diff-base-live",
                        "Live Agent Baseline",
                        matches!(&active_baseline, DiffBaseline::LiveAgent),
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.select_diff_baseline(DiffBaseline::LiveAgent, cx);
                        }),
                    ))
                })
                .children(commits.into_iter().take(5).enumerate().map(|(ci, commit)| {
                    let is_active = matches!(
                        &active_baseline,
                        DiffBaseline::GitRef { git_ref, .. } if git_ref == &commit.sha
                    );
                    let short_sub: String = commit.subject.chars().take(28).collect();
                    let label = if commit.subject.chars().count() > 28 {
                        format!("{} · {short_sub}…", commit.sha)
                    } else {
                        format!("{} · {short_sub}", commit.sha)
                    };
                    let sha = commit.sha.clone();
                    let chip_label = format!("{} ({})", commit.sha, commit.relative_date);
                    baseline_chip(
                        ("diff-commit", ci),
                        label,
                        is_active,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.select_diff_baseline(
                                DiffBaseline::GitRef {
                                    git_ref: sha.clone(),
                                    label: chip_label.clone(),
                                },
                                cx,
                            );
                        }),
                    )
                })),
        );

    let mut body_children: Vec<AnyElement> = Vec::new();

    if diff_loading {
        body_children.push(
            div()
                .py(px(40.))
                .text_center()
                .text_xs()
                .text_color(palette.fg_muted)
                .child("Loading Git baseline…")
                .into_any_element(),
        );
    } else if let Some(err) = diff_error {
        body_children.push(
            div()
                .p(px(16.))
                .rounded(px(8.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.code_bg)
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_heading)
                        .child("Unable to load comparison baseline"),
                )
                .child(div().text_xs().text_color(palette.fg_muted).child(err))
                .into_any_element(),
        );
    } else if let Some(diff) = computed_diff {
        if diff.total_changes() == 0 {
            body_children.push(
                div()
                    .p(px(20.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(palette.border_subtle)
                    .bg(palette.code_bg)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Icon::new(IconName::Check)
                            .size(px(15.))
                            .text_color(palette.success),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.fg)
                            .child(format!(
                                "No differences compared to {}.",
                                active_baseline.label()
                            )),
                    )
                    .into_any_element(),
            );
        }

        // Lightweight stub tab so `render_block` can render `base_parsed` blocks & diagrams natively
        let base_tab_stub = DocumentTab {
            id: tab.id.wrapping_add(10_000_000),
            path: tab.path.clone(),
            title: tab.title.clone(),
            content: diff.base_content.clone(),
            saved_hash: 0,
            disk_stamp: None,
            parsed: diff.base_parsed.clone(),
            mode: ViewMode::View,
            editor: None,
            editor_subscription: None,
            viewer_scroll: ScrollHandle::new(),
            show_diagram_source: HashSet::new(),
            folded_callouts: HashMap::new(),
            frontmatter_expanded: false,
            syncing_editor: false,
            block_changes: HashMap::new(),
            changed_block_indices: Vec::new(),
            change_cursor: 0,
            external_reload_count: 0,
            last_accepted_content: None,
            disk_conflict: false,
            writing_issues: Vec::new(),
            writing_shared: Arc::new(RwLock::new(TabWritingShared::default())),
            writing_error: None,
            writing_generation: 0,
        };

        for (hunk_idx, hunk) in diff.hunks.iter().enumerate() {
            match hunk {
                DiffHunk::Unchanged { new_block_idx, .. } => {
                    if changes_only {
                        continue;
                    }
                    let Some(block) = tab.parsed.blocks.get(*new_block_idx) else {
                        continue;
                    };
                    let start_line = byte_offset_to_line(&tab.content, block.source_range.start);
                    let end_line = byte_offset_to_line(
                        &tab.content,
                        block.source_range.end.min(tab.content.len()),
                    )
                    .max(start_line);
                    let core = render_block(
                        app,
                        tab,
                        block,
                        *new_block_idx,
                        0,
                        None,
                        start_line,
                        end_line,
                        palette,
                        &base_font,
                        &code_font,
                        &highlight_theme,
                        window,
                        cx,
                    );
                    body_children.push(div().w_full().opacity(0.65).child(core).into_any_element());
                }
                DiffHunk::Added {
                    new_block_idx,
                    new_range,
                } => {
                    let Some(block) = tab.parsed.blocks.get(*new_block_idx) else {
                        continue;
                    };
                    let start_line = byte_offset_to_line(&tab.content, new_range.start);
                    let end_line =
                        byte_offset_to_line(&tab.content, new_range.end.min(tab.content.len()))
                            .max(start_line);
                    let core = render_block(
                        app,
                        tab,
                        block,
                        *new_block_idx,
                        0,
                        None,
                        start_line,
                        end_line,
                        palette,
                        &base_font,
                        &code_font,
                        &highlight_theme,
                        window,
                        cx,
                    );
                    let hunk_clone = hunk.clone();
                    let hunk_accept = hunk.clone();
                    body_children.push(
                        div()
                            .w_full()
                            .rounded(px(7.))
                            .border_1()
                            .border_color(palette.success)
                            .border_l_4()
                            .bg(rgba(0x3fb95012))
                            .overflow_hidden()
                            .child(hunk_header_bar(
                                hunk_idx,
                                format!("+ Added · L{start_line}"),
                                palette.success,
                                "Accept",
                                "Revert",
                                palette,
                                cx.listener(move |this, _, _, cx| {
                                    this.accept_diff_hunk(&hunk_accept, cx);
                                }),
                                cx.listener(move |this, _, window, cx| {
                                    this.revert_single_diff_hunk(&hunk_clone, window, cx);
                                }),
                            ))
                            .child(div().p(px(12.)).child(core))
                            .into_any_element(),
                    );
                }
                DiffHunk::Removed {
                    old_block_idx,
                    old_range,
                    ..
                } => {
                    let Some(block) = base_tab_stub.parsed.blocks.get(*old_block_idx) else {
                        continue;
                    };
                    let old_line = byte_offset_to_line(&diff.base_content, old_range.start);
                    let old_end = byte_offset_to_line(
                        &diff.base_content,
                        old_range.end.min(diff.base_content.len()),
                    )
                    .max(old_line);
                    let core = render_block(
                        app,
                        &base_tab_stub,
                        block,
                        100_000 + *old_block_idx,
                        0,
                        None,
                        old_line,
                        old_end,
                        palette,
                        &base_font,
                        &code_font,
                        &highlight_theme,
                        window,
                        cx,
                    );
                    let hunk_restore = hunk.clone();
                    let hunk_accept = hunk.clone();
                    body_children.push(
                        div()
                            .w_full()
                            .rounded(px(7.))
                            .border_1()
                            .border_color(palette.danger)
                            .border_l_4()
                            .bg(rgba(0xf14c4c12))
                            .overflow_hidden()
                            .child(hunk_header_bar(
                                hunk_idx,
                                format!("- Removed (was L{old_line})"),
                                palette.danger,
                                "Accept Deletion",
                                "Restore",
                                palette,
                                cx.listener(move |this, _, _, cx| {
                                    this.accept_diff_hunk(&hunk_accept, cx);
                                }),
                                cx.listener(move |this, _, window, cx| {
                                    this.revert_single_diff_hunk(&hunk_restore, window, cx);
                                }),
                            ))
                            .child(div().p(px(12.)).opacity(0.82).child(core))
                            .into_any_element(),
                    );
                }
                DiffHunk::Modified {
                    old_block_idx,
                    old_range,
                    new_block_idx,
                    new_range,
                } => {
                    let (Some(old_block), Some(new_block)) = (
                        base_tab_stub.parsed.blocks.get(*old_block_idx),
                        tab.parsed.blocks.get(*new_block_idx),
                    ) else {
                        continue;
                    };
                    let old_line = byte_offset_to_line(&diff.base_content, old_range.start);
                    let old_end = byte_offset_to_line(
                        &diff.base_content,
                        old_range.end.min(diff.base_content.len()),
                    )
                    .max(old_line);
                    let new_line = byte_offset_to_line(&tab.content, new_range.start);
                    let new_end =
                        byte_offset_to_line(&tab.content, new_range.end.min(tab.content.len()))
                            .max(new_line);

                    let old_core = render_block(
                        app,
                        &base_tab_stub,
                        old_block,
                        200_000 + *old_block_idx,
                        0,
                        None,
                        old_line,
                        old_end,
                        palette,
                        &base_font,
                        &code_font,
                        &highlight_theme,
                        window,
                        cx,
                    );
                    let new_core = render_block(
                        app,
                        tab,
                        new_block,
                        *new_block_idx,
                        0,
                        None,
                        new_line,
                        new_end,
                        palette,
                        &base_font,
                        &code_font,
                        &highlight_theme,
                        window,
                        cx,
                    );

                    let hunk_revert = hunk.clone();
                    let hunk_accept = hunk.clone();

                    let before_pane = div()
                        .flex_1()
                        .min_w_0()
                        .p(px(12.))
                        .bg(rgba(0xf14c4c10))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.danger)
                                .child(format!("BEFORE ({})", active_baseline.label())),
                        )
                        .child(old_core);

                    let after_pane = div()
                        .flex_1()
                        .min_w_0()
                        .p(px(12.))
                        .bg(rgba(0x3fb95010))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.success)
                                .child("AFTER (Current)"),
                        )
                        .child(new_core);

                    let compare_body = if side_by_side {
                        div()
                            .w_full()
                            .flex()
                            .items_stretch()
                            .child(before_pane)
                            .child(div().w(px(1.)).bg(palette.border_subtle))
                            .child(after_pane)
                    } else {
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(before_pane)
                            .child(div().h(px(1.)).bg(palette.border_subtle))
                            .child(after_pane)
                    };

                    body_children.push(
                        div()
                            .w_full()
                            .rounded(px(7.))
                            .border_1()
                            .border_color(palette.warning)
                            .border_l_4()
                            .overflow_hidden()
                            .child(hunk_header_bar(
                                hunk_idx,
                                format!("~ Modified · L{new_line}"),
                                palette.warning,
                                "Accept",
                                "Revert",
                                palette,
                                cx.listener(move |this, _, _, cx| {
                                    this.accept_diff_hunk(&hunk_accept, cx);
                                }),
                                cx.listener(move |this, _, window, cx| {
                                    this.revert_single_diff_hunk(&hunk_revert, window, cx);
                                }),
                            ))
                            .child(compare_body)
                            .into_any_element(),
                    );
                }
            }
        }
    }

    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        .child(header)
        .child(
            div()
                .relative()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id(("diff-scroll", tab.id))
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.diff_scroll)
                        .px(px(28.))
                        .py(px(22.))
                        .child(
                            div()
                                .mx_auto()
                                .w_full()
                                .max_w(px(if side_by_side { 1280. } else { 900. }))
                                .pb(px(80.))
                                .flex()
                                .flex_col()
                                .gap(px(14.))
                                .children(body_children),
                        ),
                )
                .child(Scrollbar::vertical(&app.diff_scroll)),
        )
}

fn baseline_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    palette: &VmdPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(7.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(if active {
            palette.accent
        } else {
            palette.border_subtle
        })
        .bg(if active {
            palette.accent_soft
        } else {
            palette.code_bg
        })
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if active {
            palette.accent
        } else {
            palette.fg_muted
        })
        .cursor_pointer()
        .hover(|s| s.border_color(palette.accent).text_color(palette.fg))
        .on_click(on_click)
        .child(label.into())
}

#[allow(clippy::too_many_arguments)]
fn hunk_header_bar(
    hunk_idx: usize,
    title: String,
    accent: Hsla,
    accept_label: &'static str,
    revert_label: &'static str,
    palette: &VmdPalette,
    on_accept: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_revert: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(10.))
        .py(px(5.))
        .bg(palette.code_header_bg)
        .border_b_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(accent)
                .child(title),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .id(("diff-hunk-accept", hunk_idx))
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(rgba(0x3fb95022))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.success)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .on_click(on_accept)
                        .child(accept_label),
                )
                .child(
                    div()
                        .id(("diff-hunk-revert", hunk_idx))
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(rgba(0xf14c4c22))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.danger)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .on_click(on_revert)
                        .child(revert_label),
                ),
        )
}
