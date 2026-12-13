use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    ModeEdit, ModeSplit, ModeView, SaveFileAction, ToggleSlideModeAction,
    ToggleWritingSquiggliesAction, ToggleZenModeAction, VmdApp,
};
use crate::state::{AppTheme, ViewMode};
use crate::ui::{VmdPalette, tip, tip_action};
use crate::writing::{WritingEngine, WritingIssueKind};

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
                keys: "F11 / Ctrl+Alt+Z",
                label: "Toggle Distraction-Free Full Screen (View & Edit)",
            },
            ShortcutRow {
                keys: "Shift+F5",
                label: "Present as Slide Deck (←/→/Space, G to jump, Esc to exit)",
            },
            ShortcutRow {
                keys: "Ctrl+Alt+O",
                label: "Toggle Floating Table of Contents rail",
            },
            ShortcutRow {
                keys: "Double-Click Block",
                label: "Edit at source line (View) / Jump editor (Split)",
            },
            ShortcutRow {
                keys: "↑ / ↓ / PgUp / PgDn",
                label: "Smooth scroll document (View & Full Screen)",
            },
            ShortcutRow {
                keys: "Home / End / Space",
                label: "Smooth scroll to top, bottom, or next page",
            },
            ShortcutRow {
                keys: "Alt+Click Tab / Ctrl+\\",
                label: "Open tab to the side (Dual-Pane Comparison)",
            },
            ShortcutRow {
                keys: "Ctrl+K ←/→ (Ctrl+Alt+←/→)",
                label: "Switch focus between Primary and Secondary panes",
            },
            ShortcutRow {
                keys: "Ctrl+Alt+Y / Ctrl+Alt+\\",
                label: "Toggle dual-pane sync scroll / Close side pane",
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
                keys: "Ctrl+Alt+H",
                label: "Open Vault & OKF Health Dashboard (1-click repairs)",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+F",
                label: "Search across workspace / vault",
            },
            ShortcutRow {
                keys: "Ctrl+Shift+H",
                label: "Workspace Find & Replace (multi-file preview & selective apply)",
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
            ShortcutRow {
                keys: "Ctrl+Shift+Alt+V",
                label: "Smart paste rich HTML tables & links as GFM Markdown",
            },
            ShortcutRow {
                keys: "Drag & Drop",
                label: "Drop .md/folders to open or images to auto-save & embed",
            },
            ShortcutRow {
                keys: "/ (Editor)",
                label: "Open Slash Commands (/mermaid, /graphviz, /math, /callout, /table, /toc, /okf-frontmatter)",
            },
            ShortcutRow {
                keys: "Alt+Shift+T",
                label: "Insert Markdown table (10×8 hover grid picker)",
            },
            ShortcutRow {
                keys: "Alt+Shift+F",
                label: "Auto-format & align GFM Markdown table(s)",
            },
            ShortcutRow {
                keys: "Tab / Shift+Tab (Table)",
                label: "Jump next / previous table cell (Tab at end appends row)",
            },
            ShortcutRow {
                keys: "Ctrl+.",
                label: "Quick-fix spelling & grammar suggestions",
            },
            ShortcutRow {
                keys: "Ctrl+Alt+S / Ctrl+Alt+G",
                label: "Toggle squiggly underlines / Suggestions list",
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
                keys: "Ctrl+Alt+D",
                label: "Toggle Rich Git Diff & per-block Accept / Revert",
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
                keys: "Ctrl+Shift+E / Ctrl+Alt+P",
                label: "Export Standalone HTML / Export Print-Ready PDF",
            },
            ShortcutRow {
                keys: "Ctrl+Alt+C",
                label: "Copy document as Rich HTML (Word / Confluence / Outlook)",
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
                label: "Dismiss pop-up, exit Full Screen, or Minimize to Tray",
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

/// Whisper-quiet floating HUD in the top-right corner of Distraction-Free Full-Screen (Zen) Mode.
/// Rests at low opacity so prose/editor stay uninterrupted and brightens on hover for 1-click
/// View/Split/Edit switching, Save, and Exit Full Screen (`F11` / `Esc`).
pub fn render_zen_hud(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_tab = app.active_tab();
    let title = active_tab
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "VMD".to_string());
    let active_mode = active_tab.map(|t| t.mode);
    let dirty = active_tab.is_some_and(|t| t.is_dirty());
    let words = active_tab.map(|t| t.parsed.stats.words).unwrap_or(0);

    div()
        .id("zen-floating-hud")
        .absolute()
        .top(px(12.))
        .right(px(16.))
        .px(px(10.))
        .py(px(5.))
        .rounded(px(999.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.sidebar_bg)
        .shadow_md()
        .opacity(if dirty { 0.36 } else { 0.22 })
        .hover(|s| s.opacity(0.96))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_xs()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .max_w(px(210.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_heading)
                        .truncate()
                        .child(title),
                )
                .when(dirty, |el| {
                    el.child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(palette.dirty_dot),
                    )
                })
                .when(words > 0, |el| {
                    el.child(
                        div()
                            .text_size(px(10.))
                            .text_color(palette.fg_muted)
                            .flex_shrink_0()
                            .child(format!("{words}w")),
                    )
                }),
        )
        .when_some(active_mode, |el, mode| {
            el.child(div().w(px(1.)).h(px(12.)).bg(palette.border_subtle))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(5.))
                        .bg(palette.editor_bg)
                        .child(zen_mode_btn(
                            "zen-mode-view",
                            "View",
                            mode == ViewMode::View,
                            ModeView,
                            palette,
                            cx.listener(|this, _, window, cx| {
                                this.set_view_mode(ViewMode::View, window, cx);
                            }),
                        ))
                        .child(zen_mode_btn(
                            "zen-mode-split",
                            "Split",
                            mode == ViewMode::Split,
                            ModeSplit,
                            palette,
                            cx.listener(|this, _, window, cx| {
                                this.set_view_mode(ViewMode::Split, window, cx);
                            }),
                        ))
                        .child(zen_mode_btn(
                            "zen-mode-edit",
                            "Edit",
                            mode == ViewMode::Edit,
                            ModeEdit,
                            palette,
                            cx.listener(|this, _, window, cx| {
                                this.set_view_mode(ViewMode::Edit, window, cx);
                            }),
                        )),
                )
        })
        .when(dirty, |el| {
            el.child(
                div()
                    .id("zen-save-btn")
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .bg(palette.accent)
                    .text_color(rgb(0xffffff))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .tooltip(tip_action("Save file", SaveFileAction))
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_active_tab(window, cx);
                    }))
                    .child("Save"),
            )
        })
        .child(div().w(px(1.)).h(px(12.)).bg(palette.border_subtle))
        .child(
            div()
                .id("zen-slides-btn")
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(11.))
                .text_color(palette.fg_muted)
                .cursor_pointer()
                .tooltip(tip_action(
                    "Present as Slide Deck (Shift+F5)",
                    ToggleSlideModeAction,
                ))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg_heading))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.enter_slide_mode(window, cx);
                }))
                .child(Icon::new(IconName::LayoutDashboard).size(px(12.)))
                .child("Slides"),
        )
        .child(
            div()
                .id("zen-exit-btn")
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(11.))
                .text_color(palette.fg_muted)
                .cursor_pointer()
                .tooltip(tip_action(
                    "Exit Distraction-Free Full Screen (Esc or F11)",
                    ToggleZenModeAction,
                ))
                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg_heading))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.exit_zen_mode(window, cx);
                }))
                .child(Icon::new(IconName::Minimize).size(px(12.)))
                .child("Exit"),
        )
}

fn zen_mode_btn<A: Action + Clone>(
    id: &'static str,
    label: &'static str,
    active: bool,
    action: A,
    palette: &VmdPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(6.))
        .py(px(2.))
        .rounded(px(3.))
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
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
        .cursor_pointer()
        .tooltip(tip_action(format!("Switch to {label} mode"), action))
        .hover(move |s| {
            if active {
                s
            } else {
                s.bg(palette.hover_bg).text_color(palette.fg)
            }
        })
        .on_click(on_click)
        .child(label)
}

/// Floating bottom-right Spell & Grammar Suggestions popover anchored above the status bar.
/// Lets users inspect every spelling/grammar/style issue, toggle squiggly underlines on/off,
/// apply 1-click fixes in View, Split, or Edit mode, add words to their personal dictionary,
/// or jump directly to any issue.
pub fn render_writing_popover(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let active_tab = app.active_tab();
    let issues = active_tab
        .map(|t| t.writing_issues.clone())
        .unwrap_or_default();
    let writing_err = active_tab.and_then(|t| t.writing_error.clone());
    let show_squigglies = app.settings.writing_show_squigglies;
    let engine_label = match app.settings.writing_engine {
        WritingEngine::Harper => format!("Harper · {}", app.settings.writing_dialect.label()),
        WritingEngine::LanguageTool => format!(
            "LanguageTool · {}",
            app.settings.writing_languagetool_language
        ),
    };
    let spell_count = issues
        .iter()
        .filter(|i| i.kind == WritingIssueKind::Spelling)
        .count();
    let grammar_count = issues
        .iter()
        .filter(|i| i.kind == WritingIssueKind::Grammar)
        .count();
    let style_count = issues
        .iter()
        .filter(|i| i.kind == WritingIssueKind::Style)
        .count();

    div()
        .id("writing-popover-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
            this.close_writing_popover(window, cx);
        }))
        .child(
            div()
                .id("writing-popover")
                .absolute()
                .right(px(14.))
                .bottom(px(30.))
                .w(px(430.))
                .max_h(px(470.))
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
                // Header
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
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            Icon::new(IconName::Check)
                                                .size(px(13.))
                                                .text_color(palette.accent),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.fg_heading)
                                                .child("Spelling & Grammar"),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .truncate()
                                        .child(engine_label),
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
                                        .id("writing-toggle-squigglies-pill")
                                        .px(px(7.))
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(if show_squigglies {
                                            palette.accent
                                        } else {
                                            palette.border
                                        })
                                        .bg(if show_squigglies {
                                            palette.accent_soft
                                        } else {
                                            palette.editor_bg
                                        })
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if show_squigglies {
                                            palette.accent
                                        } else {
                                            palette.fg_muted
                                        })
                                        .cursor_pointer()
                                        .tooltip(tip_action(
                                            "Toggle squiggly underlines in Editor & View",
                                            ToggleWritingSquiggliesAction,
                                        ))
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_writing_squigglies(window, cx);
                                        }))
                                        .child(if show_squigglies {
                                            "Squiggles ON"
                                        } else {
                                            "Squiggles OFF"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("writing-popover-close")
                                        .p(px(2.))
                                        .rounded(px(3.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_writing_popover(window, cx);
                                        }))
                                        .child(Icon::new(IconName::Close).size(px(11.))),
                                ),
                        ),
                )
                // Summary bar
                .child(
                    div()
                        .px(px(12.))
                        .py(px(6.))
                        .border_b_1()
                        .border_color(palette.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.))
                        .text_color(palette.fg_muted)
                        .child(format!(
                            "{spell_count} spelling · {grammar_count} grammar · {style_count} style"
                        ))
                        .child(
                            div()
                                .id("writing-open-settings-link")
                                .text_color(palette.accent)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.writing_popover_open = false;
                                    if !this.settings_open {
                                        this.toggle_settings(window, cx);
                                    }
                                    cx.notify();
                                }))
                                .child("Settings…"),
                        ),
                )
                // Optional LanguageTool error banner
                .when_some(writing_err, |el, err| {
                    el.child(
                        div()
                            .mx(px(10.))
                            .mt(px(8.))
                            .p(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(palette.danger)
                            .bg(palette.code_bg)
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.danger)
                                    .child(err),
                            )
                            .child(
                                div()
                                    .id("writing-fallback-harper")
                                    .self_start()
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded(px(4.))
                                    .bg(palette.accent)
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(11.))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.update_settings(window, cx, |s| {
                                            s.writing_engine = WritingEngine::Harper;
                                        });
                                    }))
                                    .child("Switch to Offline Harper"),
                            ),
                    )
                })
                // Issue list
                .child(
                    div()
                        .id("writing-issues-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .when(issues.is_empty(), |el| {
                            el.child(
                                div()
                                    .py(px(28.))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_color(palette.fg_muted)
                                    .child(
                                        Icon::new(IconName::Check)
                                            .size(px(20.))
                                            .text_color(palette.success),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.fg_heading)
                                            .child("No spelling or grammar issues found"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .child("Right-click squiggles or press Ctrl+. in Edit mode for quick fixes."),
                                    ),
                            )
                        })
                        .children(issues.into_iter().take(60).enumerate().map(|(idx, issue)| {
                            let badge_color = match issue.kind {
                                WritingIssueKind::Spelling => palette.danger,
                                WritingIssueKind::Grammar => palette.warning,
                                WritingIssueKind::Style => palette.accent,
                            };
                            let jump_byte = issue.byte_range.start;
                            let jump_line = issue.line;
                            let orig_for_learn = issue.original.clone();
                            let orig_for_ignore = issue.original.clone();
                            let range_for_fixes = issue.byte_range.clone();
                            let is_spelling = issue.kind == WritingIssueKind::Spelling;

                            div()
                                .id(("writing-issue-card", idx))
                                .p(px(9.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(palette.border_subtle)
                                .bg(palette.editor_bg)
                                .flex()
                                .flex_col()
                                .gap(px(6.))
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
                                                .gap(px(6.))
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .px(px(5.))
                                                        .py(px(1.))
                                                        .rounded(px(3.))
                                                        .bg(badge_color)
                                                        .text_color(rgb(0xffffff))
                                                        .text_size(px(10.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .flex_shrink_0()
                                                        .child(issue.kind.label()),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.fg_heading)
                                                        .truncate()
                                                        .child(format!("“{}”", issue.original)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id(("writing-jump", idx))
                                                .px(px(5.))
                                                .py(px(1.))
                                                .rounded(px(3.))
                                                .bg(palette.code_bg)
                                                .text_size(px(10.))
                                                .text_color(palette.fg_muted)
                                                .cursor_pointer()
                                                .tooltip(tip("Jump to this line"))
                                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.jump_to_writing_issue(
                                                        jump_byte,
                                                        jump_line,
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(format!("L{}", issue.line)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.fg_muted)
                                        .child(issue.message),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(5.))
                                        .children(issue.suggestions.into_iter().take(4).enumerate().map(
                                            |(s_idx, sug)| {
                                                let range = range_for_fixes.clone();
                                                let repl = sug.replacement.clone();
                                                div()
                                                    .id(("writing-sug", idx * 16 + s_idx))
                                                    .px(px(7.))
                                                    .py(px(2.))
                                                    .rounded(px(4.))
                                                    .border_1()
                                                    .border_color(palette.accent)
                                                    .bg(palette.accent_soft)
                                                    .text_size(px(11.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(palette.accent)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Apply this suggestion"))
                                                    .hover(|s| {
                                                        s.bg(palette.accent).text_color(rgb(0xffffff))
                                                    })
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.apply_writing_fix(
                                                                range.clone(),
                                                                &repl,
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    ))
                                                    .child(sug.label)
                                            },
                                        ))
                                        .when(is_spelling, |el| {
                                            el.child(
                                                div()
                                                    .id(("writing-dict", idx))
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(4.))
                                                    .border_1()
                                                    .border_color(palette.border)
                                                    .bg(palette.sidebar_bg)
                                                    .text_size(px(10.))
                                                    .text_color(palette.fg_muted)
                                                    .cursor_pointer()
                                                    .tooltip(tip("Add word to personal dictionary"))
                                                    .hover(|s| {
                                                        s.bg(palette.hover_bg).text_color(palette.fg)
                                                    })
                                                    .on_click(cx.listener(
                                                        move |this, _, _window, cx| {
                                                            this.learn_writing_word(
                                                                &orig_for_learn,
                                                                cx,
                                                            );
                                                        },
                                                    ))
                                                    .child("+ Dict"),
                                            )
                                        })
                                        .child(
                                            div()
                                                .id(("writing-ignore", idx))
                                                .px(px(6.))
                                                .py(px(2.))
                                                .rounded(px(4.))
                                                .text_size(px(10.))
                                                .text_color(palette.fg_muted)
                                                .cursor_pointer()
                                                .tooltip(tip("Ignore for this session"))
                                                .hover(|s| {
                                                    s.bg(palette.hover_bg).text_color(palette.fg)
                                                })
                                                .on_click(cx.listener(
                                                    move |this, _, _window, cx| {
                                                        this.ignore_writing_word(
                                                            &orig_for_ignore,
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .child("Ignore"),
                                        ),
                                )
                        })),
                ),
        )
}
