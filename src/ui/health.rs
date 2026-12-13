//! Dedicated Vault & OKF Health Dashboard showing stale notes, broken links,
//! orphan pages, and unindexed OKF concepts with 1-click repair actions.

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{HealthFilterTab, VmdApp};
use crate::ui::{VmdPalette, tip};

pub fn render_health_dashboard_surface(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let Some(index) = app.vault_query_index.as_ref() else {
        return div()
            .size_full()
            .bg(palette.editor_bg)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .text_color(palette.fg_muted)
            .child(Icon::new(IconName::CircleCheck).size(px(28.)))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_heading)
                    .child("Open a Workspace Folder or OKF Bundle"),
            )
            .child(
                div()
                    .text_xs()
                    .child("The Vault & OKF Health Dashboard analyzes all Markdown files inside your active workspace."),
            )
            .child(
                div()
                    .id("health-close-empty")
                    .px(px(12.))
                    .py(px(5.))
                    .rounded(px(5.))
                    .bg(palette.accent)
                    .text_color(rgb(0xffffff))
                    .text_xs()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_health_dashboard(cx);
                    }))
                    .child("Back to Document"),
            )
            .into_any_element();
    };

    let health = &index.health;
    let score = health.health_score();
    let score_color = if score >= 90 {
        palette.success
    } else if score >= 65 {
        palette.warning
    } else {
        palette.danger
    };
    let workspace_label = index
        .root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| index.root.display().to_string());
    let is_okf = index.is_okf_bundle;
    let active_tab = app.health_filter_tab;

    let stale_items = health.stale_notes.clone();
    let broken_items = health.broken_links.clone();
    let orphan_items = health.orphan_pages.clone();
    let unindexed_items = health.unindexed_concepts.clone();

    let stale_count = stale_items.len();
    let broken_count = broken_items.len();
    let orphan_count = orphan_items.len();
    let unindexed_count = unindexed_items.len();
    let total_issues = health.total_issues();
    let total_notes = health.total_notes;

    let show_stale = matches!(active_tab, HealthFilterTab::All | HealthFilterTab::Stale);
    let show_broken = matches!(active_tab, HealthFilterTab::All | HealthFilterTab::Broken);
    let show_orphans = matches!(active_tab, HealthFilterTab::All | HealthFilterTab::Orphans);
    let show_unindexed = matches!(active_tab, HealthFilterTab::All | HealthFilterTab::Unindexed);

    let kpi_card = |id: &'static str,
                    label: &'static str,
                    count: usize,
                    color: Hsla,
                    tab_kind: HealthFilterTab,
                    cx: &mut Context<VmdApp>| {
        let selected = active_tab == tab_kind;
        div()
            .id(id)
            .flex_1()
            .min_w(px(140.))
            .p(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(if selected {
                palette.accent
            } else {
                palette.border_subtle
            })
            .bg(if selected {
                palette.accent_soft
            } else {
                palette.sidebar_bg
            })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.health_filter_tab = if this.health_filter_tab == tab_kind {
                    HealthFilterTab::All
                } else {
                    tab_kind
                };
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if count > 0 { color } else { palette.success })
                    .child(count.to_string()),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.fg_muted)
                    .child(label),
            )
    };

    div()
        .size_full()
        .bg(palette.editor_bg)
        .flex()
        .flex_col()
        .overflow_hidden()
        // Header bar
        .child(
            div()
                .w_full()
                .px(px(20.))
                .py(px(12.))
                .bg(palette.sidebar_bg)
                .border_b_1()
                .border_color(palette.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .min_w_0()
                        .child(
                            Icon::new(IconName::CircleCheck)
                                .size(px(16.))
                                .text_color(score_color),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.fg_heading)
                                .child(if is_okf {
                                    format!("OKF & Vault Health — {workspace_label}")
                                } else {
                                    format!("Vault Health — {workspace_label}")
                                }),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded(px(10.))
                                .bg(palette.code_bg)
                                .border_1()
                                .border_color(score_color)
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(score_color)
                                .child(format!("Health {score}%")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .child(format!("{total_notes} notes · {total_issues} issue(s)")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .id("health-refresh-btn")
                                .px(px(9.))
                                .py(px(4.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.editor_bg)
                                .text_xs()
                                .text_color(palette.fg)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_vault_and_backlinks(cx);
                                    this.set_status("Refreshing Vault & OKF health…", cx);
                                }))
                                .child(Icon::new(IconName::RefreshCw).size(px(12.)))
                                .child("Refresh"),
                        )
                        .child(
                            div()
                                .id("health-close-btn")
                                .px(px(9.))
                                .py(px(4.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.editor_bg)
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Close Health Dashboard (Esc)"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_health_dashboard(cx);
                                }))
                                .child("Close"),
                        ),
                ),
        )
        // Scrollable dashboard body
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("health-dashboard-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.health_scroll)
                        .px(px(24.))
                        .py(px(20.))
                        .child(
                            div()
                                .mx_auto()
                                .w_full()
                                .max_w(px(960.))
                                .flex()
                                .flex_col()
                                .gap(px(18.))
                                .pb(px(64.))
                                // KPI Summary Cards
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(10.))
                                        .child(kpi_card(
                                            "health-kpi-stale",
                                            "Stale Notes",
                                            stale_count,
                                            palette.warning,
                                            HealthFilterTab::Stale,
                                            cx,
                                        ))
                                        .child(kpi_card(
                                            "health-kpi-broken",
                                            "Broken Links",
                                            broken_count,
                                            palette.danger,
                                            HealthFilterTab::Broken,
                                            cx,
                                        ))
                                        .child(kpi_card(
                                            "health-kpi-orphans",
                                            "Orphan Pages",
                                            orphan_count,
                                            palette.accent,
                                            HealthFilterTab::Orphans,
                                            cx,
                                        ))
                                        .child(kpi_card(
                                            "health-kpi-unindexed",
                                            "Unindexed OKF Concepts",
                                            unindexed_count,
                                            palette.warning,
                                            HealthFilterTab::Unindexed,
                                            cx,
                                        )),
                                )
                                // All-clear celebratory state
                                .when(total_issues == 0, |el| {
                                    el.child(
                                        div()
                                            .w_full()
                                            .p(px(28.))
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(palette.success)
                                            .bg(rgba(0x3fb95012))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                Icon::new(IconName::CircleCheck)
                                                    .size(px(28.))
                                                    .text_color(palette.success),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(palette.fg_heading)
                                                    .child("Workspace is 100% healthy!"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(palette.fg_muted)
                                                    .child("Zero stale notes, zero broken links, zero orphan pages, and full OKF index coverage."),
                                            ),
                                    )
                                })
                                // Section 1: Stale Notes
                                .when(show_stale && !stale_items.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(palette.warning)
                                                    .child(format!("STALE NOTES ({stale_count})")),
                                            )
                                            .children(stale_items.into_iter().enumerate().map(|(i, item)| {
                                                let open_path = item.path.clone();
                                                let touch_path = item.path.clone();
                                                div()
                                                    .id(("health-stale-row", i))
                                                    .px(px(12.))
                                                    .py(px(8.))
                                                    .rounded(px(6.))
                                                    .border_1()
                                                    .border_color(palette.border_subtle)
                                                    .bg(palette.sidebar_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(palette.fg_heading)
                                                                    .truncate()
                                                                    .child(item.title),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg_muted)
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "{} · stale since {}",
                                                                        item.rel_path, item.stale_after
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
                                                                    .id(("health-touch", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .bg(palette.accent)
                                                                    .text_color(rgb(0xffffff))
                                                                    .text_size(px(11.))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .cursor_pointer()
                                                                    .tooltip(tip("Extend stale_after by +90 days and refresh updated date"))
                                                                    .hover(|s| s.opacity(0.9))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.health_repair_touch_stale(touch_path.clone(), window, cx);
                                                                    }))
                                                                    .child("Touch +90d"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id(("health-stale-open", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .border_1()
                                                                    .border_color(palette.border)
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(palette.hover_bg))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.close_health_dashboard(cx);
                                                                        this.open_file_path(open_path.clone(), window, cx);
                                                                    }))
                                                                    .child("Open"),
                                                            ),
                                                    )
                                            })),
                                    )
                                })
                                // Section 2: Broken Links
                                .when(show_broken && !broken_items.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(palette.danger)
                                                    .child(format!("BROKEN LINKS ({broken_count})")),
                                            )
                                            .children(broken_items.into_iter().enumerate().map(|(i, item)| {
                                                let open_src = item.source_path.clone();
                                                let create_src = item.source_path.clone();
                                                let target_for_create = item.target_raw.clone();
                                                div()
                                                    .id(("health-broken-row", i))
                                                    .px(px(12.))
                                                    .py(px(8.))
                                                    .rounded(px(6.))
                                                    .border_1()
                                                    .border_color(palette.border_subtle)
                                                    .bg(palette.sidebar_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(palette.danger)
                                                                    .truncate()
                                                                    .child(format!("→ {}", item.target_raw)),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg_muted)
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "Referenced in {}:{}",
                                                                        item.source_rel, item.line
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
                                                                    .id(("health-create-missing", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .bg(palette.accent)
                                                                    .text_color(rgb(0xffffff))
                                                                    .text_size(px(11.))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .cursor_pointer()
                                                                    .tooltip(tip("Create missing target Markdown file and open it"))
                                                                    .hover(|s| s.opacity(0.9))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.health_repair_create_note(
                                                                            create_src.clone(),
                                                                            target_for_create.clone(),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    }))
                                                                    .child("Create Note"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id(("health-broken-open", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .border_1()
                                                                    .border_color(palette.border)
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(palette.hover_bg))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.close_health_dashboard(cx);
                                                                        this.open_file_path(open_src.clone(), window, cx);
                                                                    }))
                                                                    .child("Open Source"),
                                                            ),
                                                    )
                                            })),
                                    )
                                })
                                // Section 3: Unindexed OKF Concepts
                                .when(show_unindexed && !unindexed_items.is_empty(), |el| {
                                    el.child(
                                        div()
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
                                                            .text_xs()
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(palette.warning)
                                                            .child(format!(
                                                                "UNINDEXED OKF CONCEPTS ({unindexed_count})"
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("health-index-all-btn")
                                                            .px(px(8.))
                                                            .py(px(3.))
                                                            .rounded(px(4.))
                                                            .bg(palette.accent)
                                                            .text_color(rgb(0xffffff))
                                                            .text_size(px(11.))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .cursor_pointer()
                                                            .hover(|s| s.opacity(0.9))
                                                            .on_click(cx.listener(|this, _, window, cx| {
                                                                this.health_repair_index_all_unindexed(window, cx);
                                                            }))
                                                            .child("Add All to index.md"),
                                                    ),
                                            )
                                            .children(unindexed_items.into_iter().enumerate().map(|(i, item)| {
                                                let open_path = item.path.clone();
                                                let idx_path = item.path.clone();
                                                let idx_title = item.title.clone();
                                                div()
                                                    .id(("health-unindexed-row", i))
                                                    .px(px(12.))
                                                    .py(px(8.))
                                                    .rounded(px(6.))
                                                    .border_1()
                                                    .border_color(palette.border_subtle)
                                                    .bg(palette.sidebar_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(palette.fg_heading)
                                                                    .truncate()
                                                                    .child(item.title),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg_muted)
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "/{}{}",
                                                                        item.rel_path,
                                                                        item.concept_type
                                                                            .as_deref()
                                                                            .map(|t| format!(" · {t}"))
                                                                            .unwrap_or_default()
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
                                                                    .id(("health-add-index", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .bg(palette.accent)
                                                                    .text_color(rgb(0xffffff))
                                                                    .text_size(px(11.))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.opacity(0.9))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.health_repair_add_to_index(
                                                                            idx_path.clone(),
                                                                            idx_title.clone(),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    }))
                                                                    .child("Add to index.md"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id(("health-unindexed-open", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .border_1()
                                                                    .border_color(palette.border)
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(palette.hover_bg))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.close_health_dashboard(cx);
                                                                        this.open_file_path(open_path.clone(), window, cx);
                                                                    }))
                                                                    .child("Open"),
                                                            ),
                                                    )
                                            })),
                                    )
                                })
                                // Section 4: Orphan Pages
                                .when(show_orphans && !orphan_items.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(palette.accent)
                                                    .child(format!("ORPHAN PAGES ({orphan_count})")),
                                            )
                                            .children(orphan_items.into_iter().enumerate().map(|(i, item)| {
                                                let open_path = item.path.clone();
                                                let idx_path = item.path.clone();
                                                let idx_title = item.title.clone();
                                                div()
                                                    .id(("health-orphan-row", i))
                                                    .px(px(12.))
                                                    .py(px(8.))
                                                    .rounded(px(6.))
                                                    .border_1()
                                                    .border_color(palette.border_subtle)
                                                    .bg(palette.sidebar_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(palette.fg_heading)
                                                                    .truncate()
                                                                    .child(item.title),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg_muted)
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "{} · 0 inbound links",
                                                                        item.rel_path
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
                                                                    .id(("health-orphan-link", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .bg(palette.accent)
                                                                    .text_color(rgb(0xffffff))
                                                                    .text_size(px(11.))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.opacity(0.9))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.health_repair_add_to_index(
                                                                            idx_path.clone(),
                                                                            idx_title.clone(),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    }))
                                                                    .child("Link in index"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id(("health-orphan-open", i))
                                                                    .px(px(8.))
                                                                    .py(px(3.))
                                                                    .rounded(px(4.))
                                                                    .border_1()
                                                                    .border_color(palette.border)
                                                                    .text_size(px(11.))
                                                                    .text_color(palette.fg)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(palette.hover_bg))
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.close_health_dashboard(cx);
                                                                        this.open_file_path(open_path.clone(), window, cx);
                                                                    }))
                                                                    .child("Open"),
                                                            ),
                                                    )
                                            })),
                                    )
                                }),
                        ),
                )
                .child(Scrollbar::vertical(&app.health_scroll)),
        )
        .into_any_element()
}
