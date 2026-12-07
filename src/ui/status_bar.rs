use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    OpenThemePickerAction, ToggleDiffViewAction, ToggleFollowAgent, ToggleShortcutsHelpAction,
    ToggleSyncSplitScrollAction, ToggleWritingPopoverAction, VmdApp,
};
use crate::state::ViewMode;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::updater::UpdateState;
use crate::workspace::approx_tokens;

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
        let tok = approx_tokens(&t.content);
        format!("{} lines · {} words · ~{} tok", s.lines, s.words, tok)
    });

    let diagram_count = active_tab.map(|t| t.parsed.stats.diagram_count).unwrap_or(0);
    let math_count = active_tab.map(|t| t.parsed.stats.math_count).unwrap_or(0);
    let is_split_mode = active_tab.is_some_and(|t| t.mode == ViewMode::Split);
    let sync_scroll_on = app.settings.sync_split_scroll;
    let git_pill = app
        .git_info
        .as_ref()
        .map(|g| (g.branch.clone(), g.dirty_count()));
    let status_notice = app.status_message.clone();

    // VS Code-style status bar update action pill
    let update_pill: Option<(String, String, bool)> = match &app.update_state {
        UpdateState::Checking { manual: true } => Some((
            "Checking updates…".to_string(),
            "Querying GitHub Releases for VMD updates".to_string(),
            false,
        )),
        UpdateState::Downloading { info } => Some((
            format!("Downloading v{}…", info.version),
            format!("Downloading & SHA-256 verifying {}", info.installer_name),
            false,
        )),
        UpdateState::Available { info } => Some((
            format!("↓ Update v{}", info.version),
            format!("VMD v{} is available — click to download", info.version),
            true,
        )),
        UpdateState::ReadyToInstall { info, .. } => Some((
            format!("↻ Restart to Update (v{})", info.version),
            format!(
                "VMD v{} downloaded & SHA-256 verified — click to save session, install silently, and relaunch",
                info.version
            ),
            true,
        )),
        _ => None,
    };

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
                .when_some(git_pill, |el, (branch, dirty_count)| {
                    el.child(
                        div()
                            .id("status-git-branch")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(if app.diff_view_open {
                                Hsla::from(rgba(0xffffff30))
                            } else {
                                transparent_black()
                            })
                            .cursor_pointer()
                            .tooltip(tip_action(
                                if dirty_count > 0 {
                                    format!(
                                        "Git branch `{branch}` ({dirty_count} changed file(s)) — click to open Rich Git Diff"
                                    )
                                } else {
                                    format!(
                                        "Git branch `{branch}` (clean) — click to compare file with HEAD"
                                    )
                                },
                                ToggleDiffViewAction,
                            ))
                            .hover(|s| s.bg(rgba(0xffffff28)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_diff_view(window, cx);
                            }))
                            .child(div().text_size(px(11.)).child("⎇"))
                            .child(branch)
                            .when(dirty_count > 0, |d| {
                                d.child(
                                    div()
                                        .text_size(px(10.))
                                        .opacity(0.85)
                                        .child(format!("· {dirty_count}")),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .id("status-file-path")
                        .max_w(px(360.))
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
                            .truncate()
                            .child(msg),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .flex_shrink_0()
                .when_some(update_pill, |el, (label, tip_text, actionable)| {
                    el.child(
                        div()
                            .id("status-update-pill")
                            .px(px(7.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(if actionable {
                                rgb(0x1f883d)
                            } else {
                                rgb(0x094771)
                            })
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .tooltip(tip(tip_text))
                            .hover(|s| s.opacity(0.92))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle_update_action(window, cx);
                            }))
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
                            .tooltip(tip("Mermaid & Graphviz DOT diagrams rendered natively in pure Rust"))
                            .child(Icon::new(IconName::Network).size(px(12.)))
                            .child(format!(
                                "{diagram_count} {}",
                                if diagram_count == 1 { "Diagram" } else { "Diagrams" }
                            )),
                    )
                })
                .when(math_count > 0, |el| {
                    el.child(
                        div()
                            .id("status-math")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .tooltip(tip("LaTeX math expressions rendered natively in pure Rust (STIX Two Math)"))
                            .child(format!("{math_count} Math")),
                    )
                })
                .when_some(stats_text, |el, text| {
                    el.child(div().opacity(0.9).child(text))
                })
                .when(is_split_mode, |el| {
                    el.child(
                        div()
                            .id("status-sync-scroll-toggle")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .cursor_pointer()
                            .bg(if sync_scroll_on {
                                Hsla::from(rgba(0xffffff24))
                            } else {
                                transparent_black()
                            })
                            .opacity(if sync_scroll_on { 1.0 } else { 0.65 })
                            .tooltip(tip_action(
                                if sync_scroll_on {
                                    "Bidirectional Split Sync Scroll is ON — click to pause"
                                } else {
                                    "Split Sync Scroll is paused — click to enable"
                                },
                                ToggleSyncSplitScrollAction,
                            ))
                            .hover(|s| s.bg(rgba(0xffffff28)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_sync_split_scroll(window, cx);
                            }))
                            .child(if sync_scroll_on {
                                "⇅ Sync"
                            } else {
                                "Sync Off"
                            }),
                    )
                })
                .child(
                    div()
                        .id("status-follow-toggle")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .bg(if app.follow_agent {
                            Hsla::from(rgba(0xffffff28))
                        } else {
                            transparent_black()
                        })
                        .opacity(if app.follow_agent { 1.0 } else { 0.8 })
                        .tooltip(tip_action(
                            if app.follow_agent {
                                "Follow Agent is ON (live disk watch + auto-scroll)"
                            } else {
                                "Live Watch is ON — click to enable Follow Agent auto-scroll"
                            },
                            ToggleFollowAgent,
                        ))
                        .hover(|s| s.bg(rgba(0xffffff28)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_follow_agent(window, cx);
                        }))
                        .child(if app.follow_agent {
                            "● Follow"
                        } else {
                            "Live Watch"
                        }),
                )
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
                            "Manual"
                        }),
                )
                .when(active_tab.is_some(), |el| {
                    let issues = active_tab
                        .map(|t| t.writing_issues.as_slice())
                        .unwrap_or(&[]);
                    let count = issues.len();
                    let has_err = active_tab.is_some_and(|t| t.writing_error.is_some());
                    let enabled =
                        app.settings.writing_spell_check || app.settings.writing_grammar_check;
                    let squigglies = app.settings.writing_show_squigglies;
                    let pill_label = if !enabled {
                        "Proof Off".to_string()
                    } else if has_err {
                        "! Proof Error".to_string()
                    } else if count == 0 {
                        if squigglies {
                            "✓ Proof".to_string()
                        } else {
                            "✓ Proof (no lines)".to_string()
                        }
                    } else if count == 1 {
                        "1 Issue".to_string()
                    } else {
                        format!("{count} Issues")
                    };
                    el.child(
                        div()
                            .id("status-writing-pill")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .cursor_pointer()
                            .bg(if app.writing_popover_open {
                                Hsla::from(rgba(0xffffff2e))
                            } else if count > 0 && enabled {
                                Hsla::from(rgba(0xd2992244))
                            } else {
                                transparent_black()
                            })
                            .opacity(if enabled { 0.96 } else { 0.72 })
                            .tooltip(tip_action(
                                "Spelling & Grammar Suggestions — click to inspect/fix or toggle squiggly underlines (Ctrl+Alt+G)",
                                ToggleWritingPopoverAction,
                            ))
                            .hover(|s| s.bg(rgba(0xffffff28)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_writing_popover(window, cx);
                            }))
                            .child(pill_label),
                    )
                })
                .child(
                    div()
                        .id("status-mcp-pill")
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .opacity(0.92)
                        .cursor_pointer()
                        .tooltip(tip(
                            "Embedded MCP Server (`vmd mcp`) — click to copy MCP config JSON",
                        ))
                        .hover(|s| s.bg(rgba(0xffffff24)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy_mcp_config(cx);
                        }))
                        .child("MCP"),
                )
                .child(
                    div()
                        .id("status-shortcuts-help")
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .bg(if app.shortcuts_help_open {
                            Hsla::from(rgba(0xffffff28))
                        } else {
                            transparent_black()
                        })
                        .opacity(0.92)
                        .tooltip(tip_action(
                            "Keyboard Shortcuts Help (Ctrl+/ or ? in View mode)",
                            ToggleShortcutsHelpAction,
                        ))
                        .hover(|s| s.bg(rgba(0xffffff24)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_shortcuts_help(window, cx);
                        }))
                        .child("? Keys"),
                )
                .child({
                    let active_theme = app.settings.app_theme;
                    let [swatch_bg, swatch_accent, _] = active_theme.swatches();
                    div()
                        .id("status-theme-picker")
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .bg(if app.theme_picker_open {
                            Hsla::from(rgba(0xffffff2e))
                        } else {
                            transparent_black()
                        })
                        .tooltip(tip_action(
                            "Choose App Theme & Colors (Ctrl+Alt+T)",
                            OpenThemePickerAction,
                        ))
                        .hover(|s| s.bg(rgba(0xffffff24)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_theme_picker(window, cx);
                        }))
                        .child(
                            div()
                                .w(px(10.))
                                .h(px(10.))
                                .rounded(px(5.))
                                .bg(rgb(swatch_accent))
                                .border_1()
                                .border_color(rgb(swatch_bg)),
                        )
                        .child(
                            Icon::new(if active_theme.is_dark() {
                                IconName::Moon
                            } else {
                                IconName::Sun
                            })
                            .size(px(11.)),
                        )
                        .child(active_theme.label())
                        .child(Icon::new(IconName::ChevronUp).size(px(10.)))
                }),
        )
}
