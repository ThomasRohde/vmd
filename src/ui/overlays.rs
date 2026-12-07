use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VmdApp;
use crate::state::AppTheme;
use crate::ui::VmdPalette;

/// Floating bottom-right Theme Picker popover anchored above the bottom status bar.
pub fn render_theme_picker_popover(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_theme = app.settings.app_theme;

    div()
        .id("theme-picker-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
            this.close_theme_picker(window, cx);
        }))
        .child(
            div()
                .id("theme-picker-popover")
                .absolute()
                .right(px(10.))
                .bottom(px(30.))
                .w(px(300.))
                .max_h(px(410.))
                .rounded(px(8.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.sidebar_bg)
                .shadow_lg()
                .flex()
                .flex_col()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .px(px(12.))
                        .py(px(9.))
                        .border_b_1()
                        .border_color(palette.border_subtle)
                        .bg(palette.code_header_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    Icon::new(IconName::Palette)
                                        .size(px(13.))
                                        .text_color(palette.accent),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_heading)
                                        .child("App Theme & Colors"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded(px(3.))
                                        .bg(palette.inline_code_bg)
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .child("Ctrl+Alt+T"),
                                )
                                .child(
                                    div()
                                        .id("theme-picker-close")
                                        .p(px(2.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_theme_picker(window, cx);
                                        }))
                                        .child(Icon::new(IconName::Close).size(px(11.))),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("theme-picker-list")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(render_theme_group(
                            "DARK THEMES",
                            AppTheme::DARK,
                            active_theme,
                            palette,
                            cx,
                        ))
                        .child(render_theme_group(
                            "LIGHT THEMES",
                            AppTheme::LIGHT,
                            active_theme,
                            palette,
                            cx,
                        )),
                ),
        )
}

fn render_theme_group(
    heading: &'static str,
    themes: &'static [AppTheme],
    active: AppTheme,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .px(px(6.))
                .py(px(2.))
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.fg_muted)
                .child(heading),
        )
        .children(themes.iter().enumerate().map(|(i, &theme)| {
            let is_active = theme == active;
            let [bg_hex, accent_hex, sec_hex] = theme.swatches();
            div()
                .id((heading, i))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .cursor_pointer()
                .bg(if is_active {
                    palette.accent_soft
                } else {
                    transparent_black()
                })
                .border_1()
                .border_color(if is_active {
                    palette.accent
                } else {
                    transparent_black()
                })
                .hover(|s| {
                    if is_active {
                        s
                    } else {
                        s.bg(palette.hover_bg)
                    }
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_app_theme(theme, window, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .p(px(2.))
                                .rounded(px(4.))
                                .bg(rgb(bg_hex))
                                .border_1()
                                .border_color(palette.border)
                                .child(
                                    div()
                                        .w(px(8.))
                                        .h(px(8.))
                                        .rounded(px(2.))
                                        .bg(rgb(bg_hex)),
                                )
                                .child(
                                    div()
                                        .w(px(8.))
                                        .h(px(8.))
                                        .rounded(px(2.))
                                        .bg(rgb(accent_hex)),
                                )
                                .child(
                                    div()
                                        .w(px(8.))
                                        .h(px(8.))
                                        .rounded(px(2.))
                                        .bg(rgb(sec_hex)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_active {
                                    palette.fg_heading
                                } else {
                                    palette.fg
                                })
                                .child(theme.label()),
                        ),
                )
                .when(is_active, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(px(12.))
                            .text_color(palette.accent),
                    )
                })
        }))
}

struct ShortcutRow {
    keys: &'static str,
    label: &'static str,
}

struct ShortcutSection {
    title: &'static str,
    rows: &'static [ShortcutRow],
}

const SHORTCUT_SECTIONS: &[ShortcutSection] = &[
    ShortcutSection {
        title: "Navigation & History",
        rows: &[
            ShortcutRow {
                keys: "Alt+← / ←",
                label: "Navigate Back (← works in View mode)",
            },
            ShortcutRow {
                keys: "Alt+→ / →",
                label: "Navigate Forward (→ works in View mode)",
            },
            ShortcutRow {
                keys: "Alt+[ / Alt+]",
                label: "History Back / Forward aliases",
            },
            ShortcutRow {
                keys: "Ctrl+P",
                label: "Quick Open file (type @ for headings)",
            },
            ShortcutRow {
                keys: "Ctrl+G",
                label: "Go to Heading in active document",
            },
            ShortcutRow {
                keys: "Ctrl+Tab / Ctrl+PgDn",
                label: "Next open tab",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+Tab / Ctrl+PgUp",
                label: "Previous open tab",
            },
            ShortcutRow {
                keys: "Ctrl+W",
                label: "Close active tab",
            },
            ShortcutRow {
                keys: "Ctrl+D",
                label: "Toggle bookmark on active file",
            },
        ],
    },
    ShortcutSection {
        title: "View Modes & Reading",
        rows: &[
            ShortcutRow {
                keys: "Ctrl+1 / 2 / 3",
                label: "Switch to View / Split / Edit mode",
            },
            ShortcutRow {
                keys: "Ctrl+E",
                label: "Toggle View / Edit mode",
            },
            ShortcutRow {
                keys: "Ctrl+\\",
                label: "Toggle Split mode",
            },
            ShortcutRow {
                keys: "Alt+P",
                label: "Expand / Collapse Properties card",
            },
            ShortcutRow {
                keys: "Ctrl+= / Ctrl+- / Ctrl+0",
                label: "Zoom In / Zoom Out / Reset reader font",
            },
            ShortcutRow {
                keys: "Ctrl+B",
                label: "Toggle Explorer sidebar",
            },
            ShortcutRow {
                keys: "Ctrl+F / F3 / Shift+F3",
                label: "Find in document / Next / Previous match",
            },
        ],
    },
    ShortcutSection {
        title: "Knowledge, OKF & Vault",
        rows: &[
            ShortcutRow {
                keys: "Ctrl+Shift+G",
                label: "Open Interactive GPU Vault Graph",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+F",
                label: "Search across workspace / vault",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+N",
                label: "Create new note in vault",
            },
            ShortcutRow {
                keys: "F2",
                label: "Link-safe rename active note",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+D",
                label: "Open or create today's Daily Note",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+I",
                label: "Insert template",
            },
        ],
    },
    ShortcutSection {
        title: "Editing & Formatting (Editor Focus)",
        rows: &[
            ShortcutRow {
                keys: "Ctrl+S",
                label: "Save active file immediately",
            },
            ShortcutRow {
                keys: "Ctrl+B / Ctrl+I",
                label: "Bold / Italic selection",
            },
            ShortcutRow {
                keys: "Ctrl+K / Ctrl+Shift+K",
                label: "Insert link / Inline code",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+X",
                label: "Toggle task checkbox on current line",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+V",
                label: "Paste clipboard image as PNG",
            },
        ],
    },
    ShortcutSection {
        title: "Sidecar, Reviews & Themes",
        rows: &[
            ShortcutRow {
                keys: "Ctrl+Shift+L",
                label: "Toggle Follow Agent live auto-scroll",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+A",
                label: "Pin window Always-on-Top",
            },
            ShortcutRow {
                keys: "Alt+↓ / Alt+↑",
                label: "Jump to Next / Previous external change",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+C",
                label: "Copy @Section reference for AI agent",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+R",
                label: "Copy structured Review Prompt",
            },
            ShortcutRow {
                keys: "Ctrl+Alt+T",
                label: "Open App Theme & Color Picker",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+T",
                label: "Quick toggle Dark / Light theme",
            },
        ],
    },
    ShortcutSection {
        title: "Commands, Help & System",
        rows: &[
            ShortcutRow {
                keys: "Ctrl+Shift+P / F1",
                label: "Open Command Palette",
            },
            ShortcutRow {
                keys: "Ctrl+/ or ?",
                label: "Toggle this Keyboard Shortcuts Help (? in View)",
            },
            ShortcutRow {
                keys: "Ctrl+,",
                label: "Open Settings",
            },
            ShortcutRow {
                keys: "Ctrl+O / Ctrl+Shift+O",
                label: "Open File / Open Folder",
            },
            ShortcutRow {
                keys: "Esc",
                label: "Dismiss pop-up, or Minimize to System Tray",
            },
            ShortcutRow {
                keys: "Ctrl+Q",
                label: "Quit VMD",
            },
        ],
    },
];

/// Centered pop-up Keyboard Shortcuts Help modal (`Ctrl+/` or `?` in View mode).
pub fn render_shortcuts_help_modal(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let global_hotkey = app.settings.global_shortcut.trim().to_string();

    div()
        .id("shortcuts-help-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000078))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
            this.close_shortcuts_help(window, cx);
        }))
        .child(
            div()
                .id("shortcuts-help-card")
                .w(px(780.))
                .max_w_full()
                .max_h_full()
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.editor_bg)
                .shadow_lg()
                .flex()
                .flex_col()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .px(px(18.))
                        .py(px(12.))
                        .border_b_1()
                        .border_color(palette.border)
                        .bg(palette.sidebar_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Icon::new(IconName::SquareTerminal)
                                        .size(px(16.))
                                        .text_color(palette.accent),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_heading)
                                        .child("Keyboard Shortcuts"),
                                )
                                .when(!global_hotkey.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .px(px(7.))
                                            .py(px(2.))
                                            .rounded(px(4.))
                                            .bg(palette.accent_soft)
                                            .text_size(px(11.))
                                            .text_color(palette.accent)
                                            .child(format!("Global Open: {global_hotkey}")),
                                    )
                                }),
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
                                        .child("Press Esc or Ctrl+/ to close"),
                                )
                                .child(
                                    div()
                                        .id("shortcuts-help-close")
                                        .p(px(4.))
                                        .rounded(px(4.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_shortcuts_help(window, cx);
                                        }))
                                        .child(Icon::new(IconName::Close).size(px(13.))),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("shortcuts-help-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(16.))
                        .flex()
                        .flex_wrap()
                        .gap(px(14.))
                        .children(SHORTCUT_SECTIONS.iter().map(|sec| {
                            div()
                                .w(px(360.))
                                .flex_grow(1.)
                                .rounded(px(7.))
                                .border_1()
                                .border_color(palette.border_subtle)
                                .bg(palette.code_bg)
                                .p(px(12.))
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .pb(px(4.))
                                        .border_b_1()
                                        .border_color(palette.border_subtle)
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent)
                                        .child(sec.title),
                                )
                                .children(sec.rows.iter().map(|row| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.))
                                        .text_xs()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_color(palette.fg)
                                                .child(row.label),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(6.))
                                                .py(px(2.))
                                                .rounded(px(4.))
                                                .border_1()
                                                .border_color(palette.border)
                                                .bg(palette.sidebar_bg)
                                                .text_size(px(11.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.fg_heading)
                                                .child(row.keys),
                                        )
                                }))
                        })),
                ),
        )
}
