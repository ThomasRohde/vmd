//! Interactive Markdown table authoring UI:
//! 1. Floating 10×8 hover-grid Table Size Picker (`Alt+Shift+T`)
//! 2. Auto-appearing Contextual Table Toolbar in Edit / Split mode
//! 3. Visual Inline Spreadsheet-Style Table Editor in View mode

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{FormatTableAction, InlineTableEditorState, VmdApp};
use crate::editor_tools::{TableCursorContext, TableEditOp};
use crate::markdown::ColumnAlign;
use crate::ui::{VmdPalette, tip, tip_action};

pub const GRID_MAX_COLS: usize = 10;
pub const GRID_MAX_ROWS: usize = 8;

/// Centered floating 10×8 hover-grid picker allowing users to sweep and click custom table dimensions.
pub fn render_table_grid_picker_modal(
    app: &VmdApp,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let (sel_cols, sel_rows) = app.table_picker_hover;
    let body_rows = sel_rows.saturating_sub(1).max(1);
    let dim_detail = format!(
        "{sel_cols} col{} · 1 header + {body_rows} row{}",
        if sel_cols == 1 { "" } else { "s" },
        if body_rows == 1 { "" } else { "s" },
    );

    let mut grid_rows = Vec::with_capacity(GRID_MAX_ROWS);
    for r in 1..=GRID_MAX_ROWS {
        let mut cells = Vec::with_capacity(GRID_MAX_COLS);
        for c in 1..=GRID_MAX_COLS {
            let active = c <= sel_cols && r <= sel_rows;
            let is_header_row = r == 1;
            cells.push(
                div()
                    .id(("tbl-grid-cell", r * 16 + c))
                    .size(px(24.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if active {
                        palette.accent
                    } else {
                        palette.border_subtle
                    })
                    .bg(if active && is_header_row {
                        palette.accent
                    } else if active {
                        palette.accent_soft
                    } else {
                        palette.editor_bg
                    })
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.set_table_picker_hover(c, r, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let body_r = r.saturating_sub(1).max(1);
                        this.insert_sized_table_in_focused_editor(c, body_r, window, cx);
                    })),
            );
        }
        grid_rows.push(div().flex().items_center().gap(px(4.)).children(cells));
    }

    let mut preset_btns = Vec::new();
    for (pi, (c, r)) in [(2usize, 3usize), (3, 4), (4, 5), (6, 4)].into_iter().enumerate() {
        preset_btns.push(
            div()
                .id(("tbl-preset", pi))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.editor_bg)
                .text_size(px(10.))
                .text_color(palette.fg)
                .cursor_pointer()
                .hover(|s| {
                    s.border_color(palette.accent)
                        .bg(palette.accent_soft)
                        .text_color(palette.accent)
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.insert_sized_table_in_focused_editor(
                        c,
                        r.saturating_sub(1).max(1),
                        window,
                        cx,
                    );
                }))
                .child(format!("{c}×{r}")),
        );
    }

    div()
        .id("table-picker-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000066))
        .flex()
        .items_center()
        .justify_center()
        .p(px(20.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_table_picker(cx);
            }),
        )
        .child(
            div()
                .id("table-picker-card")
                .w(px(332.))
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.sidebar_bg)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                // Header
                .child(
                    div()
                        .px(px(14.))
                        .py(px(10.))
                        .bg(palette.editor_bg)
                        .border_b_1()
                        .border_color(palette.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(
                                    Icon::new(IconName::LayoutDashboard)
                                        .size(px(14.))
                                        .text_color(palette.accent),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(palette.fg_heading)
                                        .child("Insert Markdown Table"),
                                ),
                        )
                        .child(
                            div()
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(palette.accent_soft)
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(format!("{sel_cols} × {sel_rows}")),
                        ),
                )
                // Interactive 10×8 Hover Grid
                .child(
                    div()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .children(grid_rows),
                        )
                        // Dimension caption
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(palette.fg_muted)
                                .child(dim_detail),
                        )
                        // Quick preset buttons
                        .child(
                            div()
                                .w_full()
                                .pt(px(6.))
                                .border_t_1()
                                .border_color(palette.border_subtle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .children(preset_btns),
                                )
                                .child(
                                    div()
                                        .id("table-picker-cancel")
                                        .px(px(7.))
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.close_table_picker(cx);
                                        }))
                                        .child("Esc"),
                                ),
                        ),
                ),
        )
}

/// Auto-appearing contextual Table Controls Bar docked above the active editor pane
/// whenever the cursor sits inside any GFM Markdown table.
pub fn render_contextual_table_toolbar(
    ctx: &TableCursorContext,
    id_salt: usize,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let row_label = match ctx.row_idx {
        Some(0) => "Header".to_string(),
        Some(r) => format!("R{r}"),
        None => "Sep".to_string(),
    };
    let coord = format!(
        "Table · {} C{} ({}×{})",
        row_label,
        ctx.col_idx + 1,
        ctx.col_count,
        ctx.body_rows + 1
    );
    let align = ctx.active_align;

    let btn = |id: &'static str,
               label: &'static str,
               tooltip_txt: &'static str,
               op: TableEditOp,
               active: bool,
               danger: bool,
               cx: &mut Context<VmdApp>| {
        div()
            .id((id, id_salt))
            .px(px(5.))
            .py(px(2.))
            .rounded(px(3.))
            .text_size(px(10.))
            .font_weight(if active {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            })
            .bg(if active {
                palette.accent_soft
            } else {
                transparent_black()
            })
            .text_color(if active {
                palette.accent
            } else if danger {
                palette.danger
            } else {
                palette.fg_muted
            })
            .cursor_pointer()
            .tooltip(tip(tooltip_txt))
            .hover(|s| {
                s.bg(palette.hover_bg).text_color(if danger {
                    palette.danger
                } else {
                    palette.fg
                })
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.apply_table_edit_op_in_focused_editor(op, window, cx);
            }))
            .child(label)
    };

    let sep = || {
        div()
            .w(px(1.))
            .h(px(13.))
            .mx(px(2.))
            .bg(palette.border_subtle)
    };

    div()
        .w_full()
        .px(px(10.))
        .py(px(4.))
        .bg(palette.code_header_bg)
        .border_b_1()
        .border_color(palette.border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .bg(palette.accent_soft)
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(coord),
                )
                .child(sep())
                // Row controls
                .child(btn(
                    "tbl-tb-row-above",
                    "+Row↑",
                    "Insert Row Above",
                    TableEditOp::InsertRowAbove,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-row-below",
                    "+Row↓",
                    "Insert Row Below",
                    TableEditOp::InsertRowBelow,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-row-up",
                    "↑",
                    "Move Row Up",
                    TableEditOp::MoveRowUp,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-row-down",
                    "↓",
                    "Move Row Down",
                    TableEditOp::MoveRowDown,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-row-dup",
                    "Dup",
                    "Duplicate Row",
                    TableEditOp::DuplicateRow,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-row-del",
                    "×Row",
                    "Delete Row",
                    TableEditOp::DeleteRow,
                    false,
                    true,
                    cx,
                ))
                .child(sep())
                // Column controls
                .child(btn(
                    "tbl-tb-col-left",
                    "+Col←",
                    "Insert Column Left",
                    TableEditOp::InsertColLeft,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-col-right",
                    "+Col→",
                    "Insert Column Right",
                    TableEditOp::InsertColRight,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-col-mv-l",
                    "←",
                    "Move Column Left",
                    TableEditOp::MoveColLeft,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-col-mv-r",
                    "→",
                    "Move Column Right",
                    TableEditOp::MoveColRight,
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-col-del",
                    "×Col",
                    "Delete Column",
                    TableEditOp::DeleteCol,
                    false,
                    true,
                    cx,
                ))
                .child(sep())
                // Alignment controls
                .child(btn(
                    "tbl-tb-align-l",
                    "Left",
                    "Align Column Left (:---)",
                    TableEditOp::SetColAlign(ColumnAlign::Left),
                    matches!(align, ColumnAlign::Left | ColumnAlign::None),
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-align-c",
                    "Center",
                    "Align Column Center (:---:)",
                    TableEditOp::SetColAlign(ColumnAlign::Center),
                    align == ColumnAlign::Center,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-align-r",
                    "Right",
                    "Align Column Right (---:)",
                    TableEditOp::SetColAlign(ColumnAlign::Right),
                    align == ColumnAlign::Right,
                    false,
                    cx,
                ))
                .child(sep())
                // In-place Sort
                .child(btn(
                    "tbl-tb-sort-asc",
                    "Sort▲",
                    "Sort Table Rows Ascending by Current Column (in-place)",
                    TableEditOp::SortByCol { ascending: true },
                    false,
                    false,
                    cx,
                ))
                .child(btn(
                    "tbl-tb-sort-desc",
                    "Sort▼",
                    "Sort Table Rows Descending by Current Column (in-place)",
                    TableEditOp::SortByCol { ascending: false },
                    false,
                    false,
                    cx,
                )),
        )
        .child(
            div()
                .id(("tbl-tb-align-all", id_salt))
                .px(px(7.))
                .py(px(2.))
                .rounded(px(3.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.editor_bg)
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg)
                .cursor_pointer()
                .tooltip(tip_action("Auto-format & align table", FormatTableAction))
                .hover(|s| s.border_color(palette.accent).text_color(palette.accent))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.format_table_in_focused_editor(window, cx);
                }))
                .child("Align"),
        )
}

/// Visual inline spreadsheet-style Table Editor rendered in-place inside View mode!
pub fn render_inline_visual_table_editor(
    state: &InlineTableEditorState,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let col_count = state.headers.len().max(1);
    let (active_r, active_c) = state.active_cell;
    let active_align = state
        .alignments
        .get(active_c)
        .copied()
        .unwrap_or(ColumnAlign::None);
    let headers = state.headers.clone();
    let rows = state.rows.clone();
    let alignments = state.alignments.clone();
    let cell_input = state.cell_input.clone();

    let ctrl_btn = |id: &'static str,
                    label: &'static str,
                    tooltip_txt: &'static str,
                    op: TableEditOp,
                    active: bool,
                    danger: bool,
                    cx: &mut Context<VmdApp>| {
        div()
            .id(id)
            .px(px(5.))
            .py(px(2.))
            .rounded(px(3.))
            .text_size(px(10.))
            .font_weight(if active {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            })
            .bg(if active {
                palette.accent_soft
            } else {
                transparent_black()
            })
            .text_color(if active {
                palette.accent
            } else if danger {
                palette.danger
            } else {
                palette.fg_muted
            })
            .cursor_pointer()
            .tooltip(tip(tooltip_txt))
            .hover(|s| {
                s.bg(palette.hover_bg).text_color(if danger {
                    palette.danger
                } else {
                    palette.fg
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.inline_table_apply_op(op, window, cx);
            }))
            .child(label)
    };

    let mut header_cells = Vec::with_capacity(col_count);
    for (c, text) in headers.into_iter().enumerate() {
        let is_active = active_r == 0 && active_c == c;
        let align = alignments.get(c).copied().unwrap_or(ColumnAlign::None);
        let cell_div = div()
            .id(("vtbl-hdr", c))
            .flex_1()
            .min_w_0()
            .px(px(8.))
            .py(px(6.))
            .border_r_1()
            .border_color(palette.border_subtle)
            .flex()
            .items_center()
            .when(align == ColumnAlign::Center, |d| d.justify_center())
            .when(align == ColumnAlign::Right, |d| d.justify_end());
        let el = if is_active {
            cell_div
                .bg(palette.editor_bg)
                .border_2()
                .border_color(palette.accent)
                .child(Input::new(&cell_input).small().appearance(false).w_full())
        } else {
            cell_div
                .cursor_text()
                .hover(|s| s.bg(palette.hover_bg))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.inline_table_select_cell(0, c, window, cx);
                }))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if text.is_empty() {
                            palette.fg_muted
                        } else {
                            palette.fg_heading
                        })
                        .truncate()
                        .child(if text.is_empty() {
                            format!("Column {}", c + 1)
                        } else {
                            text
                        }),
                )
        };
        header_cells.push(el);
    }

    let total_rows = rows.len() + 1;
    let mut body_row_els = Vec::with_capacity(rows.len());
    for (ri, row) in rows.into_iter().enumerate() {
        let grid_r = ri + 1;
        let striped = ri % 2 == 1;
        let mut row_cells = Vec::with_capacity(col_count);
        for c in 0..col_count {
            let is_active = active_r == grid_r && active_c == c;
            let text = row.get(c).cloned().unwrap_or_default();
            let align = alignments.get(c).copied().unwrap_or(ColumnAlign::None);
            let cell_div = div()
                .id(("vtbl-cell", grid_r * 64 + c))
                .flex_1()
                .min_w_0()
                .px(px(8.))
                .py(px(6.))
                .border_r_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .when(align == ColumnAlign::Center, |d| d.justify_center())
                .when(align == ColumnAlign::Right, |d| d.justify_end());
            let el = if is_active {
                cell_div
                    .bg(palette.editor_bg)
                    .border_2()
                    .border_color(palette.accent)
                    .child(Input::new(&cell_input).small().appearance(false).w_full())
            } else {
                cell_div
                    .cursor_text()
                    .hover(|s| s.bg(palette.hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.inline_table_select_cell(grid_r, c, window, cx);
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if text.is_empty() {
                                palette.fg_muted
                            } else {
                                palette.fg
                            })
                            .truncate()
                            .child(if text.is_empty() {
                                " ".to_string()
                            } else {
                                text
                            }),
                    )
            };
            row_cells.push(el);
        }
        body_row_els.push(
            div()
                .w_full()
                .flex()
                .items_stretch()
                .when(striped, |d| d.bg(palette.table_stripe_bg))
                .border_b_1()
                .border_color(palette.border_subtle)
                .children(row_cells)
                .child(div().w(px(28.)).flex_shrink_0()),
        );
    }

    div()
        .id(("inline-visual-table-editor", state.block_idx))
        .w_full()
        .rounded(px(7.))
        .border_2()
        .border_color(palette.accent)
        .bg(palette.editor_bg)
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
            let key = ev.keystroke.key.as_str();
            let mods = ev.keystroke.modifiers;
            if key == "tab" && !mods.control && !mods.alt && !mods.platform {
                window.prevent_default();
                cx.stop_propagation();
                this.inline_table_step_cell(!mods.shift, false, window, cx);
            } else if key == "enter" && !mods.control && !mods.alt && !mods.platform {
                window.prevent_default();
                cx.stop_propagation();
                this.inline_table_step_cell(!mods.shift, true, window, cx);
            } else if key == "escape" {
                window.prevent_default();
                cx.stop_propagation();
                this.commit_inline_table_editor(window, cx);
            }
        }))
        // Top Visual Editor Toolbar
        .child(
            div()
                .w_full()
                .px(px(10.))
                .py(px(6.))
                .bg(palette.sidebar_bg)
                .border_b_1()
                .border_color(palette.border)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(3.))
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(palette.accent)
                                .text_color(rgb(0xffffff))
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .child(format!(
                                    "Editing {}×{}",
                                    col_count,
                                    total_rows
                                )),
                        )
                        .child(ctrl_btn(
                            "vtbl-row-above",
                            "+Row↑",
                            "Insert Row Above",
                            TableEditOp::InsertRowAbove,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-row-below",
                            "+Row↓",
                            "Insert Row Below",
                            TableEditOp::InsertRowBelow,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-row-up",
                            "↑",
                            "Move Row Up",
                            TableEditOp::MoveRowUp,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-row-dn",
                            "↓",
                            "Move Row Down",
                            TableEditOp::MoveRowDown,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-row-del",
                            "×Row",
                            "Delete Row",
                            TableEditOp::DeleteRow,
                            false,
                            true,
                            cx,
                        ))
                        .child(
                            div()
                                .w(px(1.))
                                .h(px(12.))
                                .mx(px(2.))
                                .bg(palette.border_subtle),
                        )
                        .child(ctrl_btn(
                            "vtbl-col-l",
                            "+Col←",
                            "Insert Column Left",
                            TableEditOp::InsertColLeft,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-col-r",
                            "+Col→",
                            "Insert Column Right",
                            TableEditOp::InsertColRight,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-col-mv-l",
                            "←",
                            "Move Column Left",
                            TableEditOp::MoveColLeft,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-col-mv-r",
                            "→",
                            "Move Column Right",
                            TableEditOp::MoveColRight,
                            false,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-col-del",
                            "×Col",
                            "Delete Column",
                            TableEditOp::DeleteCol,
                            false,
                            true,
                            cx,
                        ))
                        .child(
                            div()
                                .w(px(1.))
                                .h(px(12.))
                                .mx(px(2.))
                                .bg(palette.border_subtle),
                        )
                        .child(ctrl_btn(
                            "vtbl-align-l",
                            "Left",
                            "Align Column Left",
                            TableEditOp::SetColAlign(ColumnAlign::Left),
                            matches!(active_align, ColumnAlign::Left | ColumnAlign::None),
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-align-c",
                            "Center",
                            "Align Column Center",
                            TableEditOp::SetColAlign(ColumnAlign::Center),
                            active_align == ColumnAlign::Center,
                            false,
                            cx,
                        ))
                        .child(ctrl_btn(
                            "vtbl-align-r",
                            "Right",
                            "Align Column Right",
                            TableEditOp::SetColAlign(ColumnAlign::Right),
                            active_align == ColumnAlign::Right,
                            false,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .id("vtbl-cancel")
                                .px(px(8.))
                                .py(px(3.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(palette.border)
                                .text_size(px(11.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_inline_table_editor(cx);
                                }))
                                .child("Cancel"),
                        )
                        .child(
                            div()
                                .id("vtbl-done")
                                .px(px(10.))
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(palette.accent)
                                .text_color(rgb(0xffffff))
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .tooltip(tip("Save cleanly aligned GFM Markdown back to document (Esc)"))
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.commit_inline_table_editor(window, cx);
                                }))
                                .child("Done"),
                        ),
                ),
        )
        // Header row + right-edge `+ Col` handle
        .child(
            div()
                .w_full()
                .flex()
                .items_stretch()
                .bg(palette.table_header_bg)
                .border_b_1()
                .border_color(palette.border)
                .children(header_cells)
                // Subtle `+` column edge handle
                .child(
                    div()
                        .id("vtbl-edge-add-col")
                        .w(px(28.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip("Append new column to the right"))
                        .hover(|s| s.bg(palette.accent_soft).text_color(palette.accent))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inline_table_append_col(window, cx);
                        }))
                        .child("+"),
                ),
        )
        // Body rows
        .children(body_row_els)
        // Subtle `+ Add Row` bottom edge handle + keyboard hint
        .child(
            div()
                .w_full()
                .px(px(10.))
                .py(px(5.))
                .bg(palette.code_header_bg)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("vtbl-edge-add-row")
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.accent)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.accent_soft))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inline_table_append_row(window, cx);
                        }))
                        .child("+ Add Row"),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child("Tab next cell · Shift+Tab prev · Enter next row · Esc save & close"),
                ),
        )
}
