use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{ToggleThemeAction, VmdApp};
use crate::ui::{VmdPalette, tip, tip_action};

pub fn render_status_bar(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_tab = app.active_tab();
    let mode_label = active_tab
        .map(|t| t.mode.label().to_ascii_uppercase())
        .unwrap_or_else(|| "READY".to_string());
    let file_info = active_tab
        .map(|t| {
            let mut label = t
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| t.title.clone());
            if t.is_dirty() {
                label.push_str(" • modified");
            }
            label
        })
        .unwrap_or_else(|| "No file open".to_string());

    let stats_text = active_tab.map(|t| {
        let s = &t.parsed.stats;
        format!(
            "{} lines  ·  {} words  ·  ~{} min read",
            s.lines, s.words, s.reading_time_mins
        )
    });

    let diagram_count = active_tab.map(|t| t.parsed.stats.diagram_count).unwrap_or(0);
    let cold_open_label = app
        .settings
        .show_cold_open_metric
        .then_some(app.cold_open_ms)
        .flatten()
        .map(|ms| format!("Cold open: {:.1}ms", ms));
    let status_notice = app.status_message.clone();

    div()
        .h(px(24.))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .px(px(10.))
        .bg(palette.status_bar_bg)
        .text_color(palette.status_bar_fg)
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .overflow_hidden()
                .child(
                    div()
                        .id("status-mode-pill")
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .bg(rgba(0xffffff22))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .tooltip(tip("Click to cycle View / Split / Edit (Ctrl+E / Ctrl+\\)"))
                        .hover(|s| s.bg(rgba(0xffffff35)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cycle_view_mode(window, cx);
                        }))
                        .child(mode_label),
                )
                .child(
                    div()
                        .id("status-file-path")
                        .max_w(px(420.))
                        .truncate()
                        .opacity(0.95)
                        .tooltip(tip(file_info.clone()))
                        .child(file_info),
                )
                .when_some(status_notice, |el, msg| {
                    el.child(
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(rgba(0x00000028))
                            .child(msg),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .flex_shrink_0()
                .when_some(cold_open_label, |el, label| {
                    el.child(
                        div()
                            .id("status-cold-open")
                            .opacity(0.85)
                            .tooltip(tip("Time from process launch to first rendered document frame"))
                            .child(label),
                    )
                })
                .when(diagram_count > 0, |el| {
                    el.child(
                        div()
                            .id("status-diagrams")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .tooltip(tip("Mermaid diagrams rendered natively in pure Rust"))
                            .child(Icon::new(IconName::Network).size(px(12.)))
                            .child(format!("{diagram_count} Mermaid")),
                    )
                })
                .when_some(stats_text, |el, text| {
                    el.child(div().opacity(0.9).child(text))
                })
                .child(
                    div()
                        .id("status-autosave-toggle")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .bg(if app.auto_save {
                            Hsla::from(rgba(0xffffff1a))
                        } else {
                            transparent_black()
                        })
                        .opacity(if app.auto_save { 1.0 } else { 0.7 })
                        .tooltip(tip(if app.auto_save {
                            format!(
                                "Auto-Save is ON (saves {}ms after edits & on close/tray) — click to disable",
                                app.settings.auto_save_delay_ms
                            )
                        } else {
                            "Auto-Save is OFF — click to enable automatic saving".to_string()
                        }))
                        .hover(|s| s.bg(rgba(0xffffff28)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_auto_save(window, cx);
                        }))
                        .child(
                            Icon::new(if app.auto_save {
                                IconName::Check
                            } else {
                                IconName::Close
                            })
                            .size(px(11.)),
                        )
                        .child(if app.auto_save {
                            "Auto-Save"
                        } else {
                            "Manual Save"
                        }),
                )
                .child(
                    div()
                        .id("status-dialect")
                        .opacity(0.9)
                        .tooltip(tip("Active Markdown dialect: CommonMark + GitHub Flavored Markdown + Mermaid (Esc minimizes to tray)"))
                        .child("GFM + Mermaid"),
                )
                .child(
                    div()
                        .id("status-theme-toggle")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .tooltip(tip_action(
                            if palette.dark {
                                "Switch to Light+ theme"
                            } else {
                                "Switch to Dark+ theme"
                            },
                            ToggleThemeAction,
                        ))
                        .hover(|s| s.bg(rgba(0xffffff22)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_theme(window, cx);
                        }))
                        .child(
                            Icon::new(if palette.dark {
                                IconName::Moon
                            } else {
                                IconName::Sun
                            })
                            .size(px(12.)),
                        )
                        .child(if palette.dark { "Dark+" } else { "Light+" }),
                ),
        )
}
