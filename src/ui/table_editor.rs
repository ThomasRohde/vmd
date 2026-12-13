//! Interactive Markdown table authoring UI:
//! 1. Floating 10×8 hover-grid Table Size Picker (`Alt+Shift+T`)
//! 2. Auto-appearing Contextual Table Toolbar in Edit / Split mode (compact icon-first segmented groups)
//! 3. Visual Inline Spreadsheet-Style Table Editor in View mode

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{FormatTableAction, InlineTableEditorState, VmdApp};
use crate::editor_tools::{TableCursorContext, TableEditOp};
use crate::markdown::ColumnAlign;
use crate::ui::{VmdPalette, tip, tip_action};

pub const GRID_MAX_COLS: usize = 10;
pub const GRID_MAX_ROWS: usize = 8;

// ---------------------------------------------------------------------------
// Lucide-matched 24×24 SVG icon set for crisp, unmistakable table controls
// ---------------------------------------------------------------------------

/// Row bar at bottom with `+` centered above (Insert Row Above).
const SVG_ROW_INSERT_ABOVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v6"/><path d="M9 6h6"/><rect x="3" y="13" width="18" height="7" rx="1.5"/></svg>"#;

/// Row bar at top with `+` centered below (Insert Row Below).
const SVG_ROW_INSERT_BELOW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="7" rx="1.5"/><path d="M12 15v6"/><path d="M9 18h6"/></svg>"#;

/// Horizontal row bar with upward arrow (Move Row Up).
const SVG_ROW_MOVE_UP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 19h16"/><path d="M12 15V5"/><path d="m8 9 4-4 4 4"/></svg>"#;

/// Horizontal row bar with downward arrow (Move Row Down).
const SVG_ROW_MOVE_DOWN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5h16"/><path d="M12 9v10"/><path d="m8 15 4 4 4-4"/></svg>"#;

/// Row bar on left with `×` on right (Delete Row).
const SVG_ROW_DELETE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="8" width="10" height="8" rx="1.5"/><path d="m16 9 5 6"/><path d="m21 9-5 6"/></svg>"#;

/// Column bar on right with `+` on left (Insert Column Left).
const SVG_COL_INSERT_LEFT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12h6"/><path d="M6 9v6"/><rect x="13" y="3" width="7" height="18" rx="1.5"/></svg>"#;

/// Column bar on left with `+` on right (Insert Column Right).
const SVG_COL_INSERT_RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="7" height="18" rx="1.5"/><path d="M15 12h6"/><path d="M18 9v6"/></svg>"#;

/// Vertical column bar on right with leftward arrow (Move Column Left).
const SVG_COL_MOVE_LEFT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 4v16"/><path d="M15 12H5"/><path d="m9 8-4 4 4 4"/></svg>"#;

/// Vertical column bar on left with rightward arrow (Move Column Right).
const SVG_COL_MOVE_RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4v16"/><path d="M9 12h10"/><path d="m15 8 4 4-4 4"/></svg>"#;

/// Column bar on top with `×` below (Delete Column).
const SVG_COL_DELETE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="3" width="8" height="10" rx="1.5"/><path d="m9 16 6 5"/><path d="m15 16-6 5"/></svg>"#;

#[derive(Clone, Copy)]
enum TableIcon {
    RowInsertAbove,
    RowInsertBelow,
    RowMoveUp,
    RowMoveDown,
    RowDuplicate,
    RowDelete,
    ColInsertLeft,
    ColInsertRight,
    ColMoveLeft,
    ColMoveRight,
    ColDelete,
    AlignLeft,
    AlignCenter,
    AlignRight,
    SortAsc,
    SortDesc,
    FormatTable,
}

impl TableIcon {
    fn into_icon(self) -> Icon {
        match self {
            Self::RowInsertAbove => Icon::default().data(SVG_ROW_INSERT_ABOVE),
            Self::RowInsertBelow => Icon::default().data(SVG_ROW_INSERT_BELOW),
            Self::RowMoveUp => Icon::default().data(SVG_ROW_MOVE_UP),
            Self::RowMoveDown => Icon::default().data(SVG_ROW_MOVE_DOWN),
            Self::RowDuplicate => Icon::empty().path("icons/copy-plus.svg"),
            Self::RowDelete => Icon::default().data(SVG_ROW_DELETE),
            Self::ColInsertLeft => Icon::default().data(SVG_COL_INSERT_LEFT),
            Self::ColInsertRight => Icon::default().data(SVG_COL_INSERT_RIGHT),
            Self::ColMoveLeft => Icon::default().data(SVG_COL_MOVE_LEFT),
            Self::ColMoveRight => Icon::default().data(SVG_COL_MOVE_RIGHT),
            Self::ColDelete => Icon::default().data(SVG_COL_DELETE),
            Self::AlignLeft => Icon::empty().path("icons/text-align-start.svg"),
            Self::AlignCenter => Icon::empty().path("icons/text-align-center.svg"),
            Self::AlignRight => Icon::empty().path("icons/text-align-end.svg"),
            Self::SortAsc => Icon::empty().path("icons/arrow-up-narrow-wide.svg"),
            Self::SortDesc => Icon::empty().path("icons/arrow-down-wide-narrow.svg"),
            Self::FormatTable => Icon::empty().path("icons/wand-sparkles.svg"),
        }
    }
}

/// Subtle segmented pill container grouping related icon controls cleanly.
fn icon_group(palette: &VmdPalette) -> Div {
    div()
        .flex()
        .items_center()
        .p(px(1.))
        .gap(px(1.))
        .rounded(px(5.))
        .border_1()
        .border_color(palette.border_subtle)
        .bg(palette.editor_bg)
}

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
    for (pi, (c, r)) in [(2usize, 3usize), (3, 4), (4, 5), (6, 4)]
        .into_iter()
        .enumerate()
    {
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
                                    Icon::empty()
                                        .path("icons/table-2.svg")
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
/// Compact, icon-first segmented pills fit comfortably on a single row even in Split mode.
pub fn render_contextual_table_toolbar(
    ctx: &TableCursorContext,
    id_salt: usize,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let row_short = match ctx.row_idx {
        Some(0) => "H".to_string(),
        Some(r) => format!("R{r}"),
        None => "—".to_string(),
    };
    let coord_short = format!("{}·C{}", row_short, ctx.col_idx + 1);
    let coord_tip = format!(
        "Table ({} cols × {} rows) · {}, Column {}",
        ctx.col_count,
        ctx.body_rows + 1,
        match ctx.row_idx {
            Some(0) => "Header Row".to_string(),
            Some(r) => format!("Body Row {r}"),
            None => "Alignment Separator".to_string(),
        },
        ctx.col_idx + 1,
    );
    let align = ctx.active_align;

    let icon_btn = |id: &'static str,
                    icon: TableIcon,
                    tooltip_txt: &'static str,
                    op: TableEditOp,
                    active: bool,
                    danger: bool,
                    cx: &mut Context<VmdApp>| {
        div()
            .id((id, id_salt))
            .size(px(22.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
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
                } else if active {
                    palette.accent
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
            .child(icon.into_icon().size(px(13.)))
    };

    div()
        .w_full()
        .px(px(8.))
        .py(px(4.))
        .bg(palette.code_header_bg)
        .border_b_1()
        .border_color(palette.border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(5.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(5.))
                // Compact table coordinate badge
                .child(
                    div()
                        .id(("tbl-tb-coord", id_salt))
                        .h(px(24.))
                        .px(px(7.))
                        .rounded(px(5.))
                        .bg(palette.accent_soft)
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .tooltip(tip(coord_tip))
                        .child(Icon::empty().path("icons/table-2.svg").size(px(12.)))
                        .child(coord_short),
                )
                // Rows pill group
                .child(
                    icon_group(palette)
                        .child(icon_btn(
                            "tbl-tb-row-above",
                            TableIcon::RowInsertAbove,
                            "Insert Row Above",
                            TableEditOp::InsertRowAbove,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-row-below",
                            TableIcon::RowInsertBelow,
                            "Insert Row Below",
                            TableEditOp::InsertRowBelow,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-row-up",
                            TableIcon::RowMoveUp,
                            "Move Row Up",
                            TableEditOp::MoveRowUp,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-row-down",
                            TableIcon::RowMoveDown,
                            "Move Row Down",
                            TableEditOp::MoveRowDown,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-row-dup",
                            TableIcon::RowDuplicate,
                            "Duplicate Row",
                            TableEditOp::DuplicateRow,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-row-del",
                            TableIcon::RowDelete,
                            "Delete Row",
                            TableEditOp::DeleteRow,
                            false,
                            true,
                            cx,
                        )),
                )
                // Columns pill group
                .child(
                    icon_group(palette)
                        .child(icon_btn(
                            "tbl-tb-col-left",
                            TableIcon::ColInsertLeft,
                            "Insert Column Left",
                            TableEditOp::InsertColLeft,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-col-right",
                            TableIcon::ColInsertRight,
                            "Insert Column Right",
                            TableEditOp::InsertColRight,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-col-mv-l",
                            TableIcon::ColMoveLeft,
                            "Move Column Left",
                            TableEditOp::MoveColLeft,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-col-mv-r",
                            TableIcon::ColMoveRight,
                            "Move Column Right",
                            TableEditOp::MoveColRight,
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-col-del",
                            TableIcon::ColDelete,
                            "Delete Column",
                            TableEditOp::DeleteCol,
                            false,
                            true,
                            cx,
                        )),
                )
                // Column alignment pill group
                .child(
                    icon_group(palette)
                        .child(icon_btn(
                            "tbl-tb-align-l",
                            TableIcon::AlignLeft,
                            "Align Column Left (:---)",
                            TableEditOp::SetColAlign(ColumnAlign::Left),
                            align == ColumnAlign::Left,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-align-c",
                            TableIcon::AlignCenter,
                            "Align Column Center (:---:)",
                            TableEditOp::SetColAlign(ColumnAlign::Center),
                            align == ColumnAlign::Center,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-align-r",
                            TableIcon::AlignRight,
                            "Align Column Right (---:)",
                            TableEditOp::SetColAlign(ColumnAlign::Right),
                            align == ColumnAlign::Right,
                            false,
                            cx,
                        )),
                )
                // In-place sort + auto-format pill group
                .child(
                    icon_group(palette)
                        .child(icon_btn(
                            "tbl-tb-sort-asc",
                            TableIcon::SortAsc,
                            "Sort Rows Ascending by Current Column",
                            TableEditOp::SortByCol { ascending: true },
                            false,
                            false,
                            cx,
                        ))
                        .child(icon_btn(
                            "tbl-tb-sort-desc",
                            TableIcon::SortDesc,
                            "Sort Rows Descending by Current Column",
                            TableEditOp::SortByCol { ascending: false },
                            false,
                            false,
                            cx,
                        ))
                        .child(
                            div()
                                .id(("tbl-tb-align-all", id_salt))
                                .size(px(22.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.accent)
                                .cursor_pointer()
                                .tooltip(tip_action(
                                    "Auto-format & align Markdown table",
                                    FormatTableAction,
                                ))
                                .hover(|s| s.bg(palette.accent_soft).text_color(palette.accent))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.format_table_in_focused_editor(window, cx);
                                }))
                                .child(TableIcon::FormatTable.into_icon().size(px(13.))),
                        ),
                ),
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
                    icon: TableIcon,
                    tooltip_txt: &'static str,
                    op: TableEditOp,
                    active: bool,
                    danger: bool,
                    cx: &mut Context<VmdApp>| {
        div()
            .id(id)
            .size(px(22.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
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
                } else if active {
                    palette.accent
                } else {
                    palette.fg
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.inline_table_apply_op(op, window, cx);
            }))
            .child(icon.into_icon().size(px(13.)))
    };

    let mut header_cells = Vec::with_capacity(col_count);
    for (c, text) in headers.into_iter().enumerate() {
        let is_active = active_r == 0 && active_c == c;
        let align = alignments.get(c).copied().unwrap_or(ColumnAlign::None);
        let cell_div = div()
            .id(("vtbl-hdr", c))
            .flex_1()
            .min_w_0()
            .min_h(px(32.))
            .px(px(8.))
            .py(px(4.))
            .border_r_1()
            .border_color(palette.border_subtle)
            .flex()
            .items_center()
            .when(align == ColumnAlign::Center, |d| d.justify_center())
            .when(align == ColumnAlign::Right, |d| d.justify_end());
        let el = if is_active {
            cell_div
                .px(px(6.))
                .bg(palette.editor_bg)
                .border_2()
                .border_color(palette.accent)
                .child(Input::new(&cell_input).xsmall().appearance(false).w_full())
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
                .min_h(px(30.))
                .px(px(8.))
                .py(px(4.))
                .border_r_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .when(align == ColumnAlign::Center, |d| d.justify_center())
                .when(align == ColumnAlign::Right, |d| d.justify_end());
            let el = if is_active {
                cell_div
                    .px(px(6.))
                    .bg(palette.editor_bg)
                    .border_2()
                    .border_color(palette.accent)
                    .child(Input::new(&cell_input).xsmall().appearance(false).w_full())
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
        .rounded(px(8.))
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
        // Top Visual Editor Toolbar — compact single-row icon groups + right-aligned Cancel/Done
        .child(
            div()
                .w_full()
                .px(px(8.))
                .py(px(5.))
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
                        .gap(px(4.))
                        // Compact dimension badge
                        .child(
                            div()
                                .h(px(24.))
                                .px(px(7.))
                                .rounded(px(5.))
                                .bg(palette.accent_soft)
                                .text_color(palette.accent)
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .child(Icon::empty().path("icons/table-2.svg").size(px(12.)))
                                .child(format!("{col_count}×{total_rows}")),
                        )
                        // Rows icon group
                        .child(
                            icon_group(palette)
                                .child(ctrl_btn(
                                    "vtbl-row-above",
                                    TableIcon::RowInsertAbove,
                                    "Insert Row Above",
                                    TableEditOp::InsertRowAbove,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-row-below",
                                    TableIcon::RowInsertBelow,
                                    "Insert Row Below",
                                    TableEditOp::InsertRowBelow,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-row-up",
                                    TableIcon::RowMoveUp,
                                    "Move Row Up",
                                    TableEditOp::MoveRowUp,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-row-down",
                                    TableIcon::RowMoveDown,
                                    "Move Row Down",
                                    TableEditOp::MoveRowDown,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-row-dup",
                                    TableIcon::RowDuplicate,
                                    "Duplicate Row",
                                    TableEditOp::DuplicateRow,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-row-del",
                                    TableIcon::RowDelete,
                                    "Delete Row",
                                    TableEditOp::DeleteRow,
                                    false,
                                    true,
                                    cx,
                                )),
                        )
                        // Columns icon group
                        .child(
                            icon_group(palette)
                                .child(ctrl_btn(
                                    "vtbl-col-left",
                                    TableIcon::ColInsertLeft,
                                    "Insert Column Left",
                                    TableEditOp::InsertColLeft,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-col-right",
                                    TableIcon::ColInsertRight,
                                    "Insert Column Right",
                                    TableEditOp::InsertColRight,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-col-mv-l",
                                    TableIcon::ColMoveLeft,
                                    "Move Column Left",
                                    TableEditOp::MoveColLeft,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-col-mv-r",
                                    TableIcon::ColMoveRight,
                                    "Move Column Right",
                                    TableEditOp::MoveColRight,
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-col-del",
                                    TableIcon::ColDelete,
                                    "Delete Column",
                                    TableEditOp::DeleteCol,
                                    false,
                                    true,
                                    cx,
                                )),
                        )
                        // Alignment icon group
                        .child(
                            icon_group(palette)
                                .child(ctrl_btn(
                                    "vtbl-align-l",
                                    TableIcon::AlignLeft,
                                    "Align Column Left (:---)",
                                    TableEditOp::SetColAlign(ColumnAlign::Left),
                                    active_align == ColumnAlign::Left,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-align-c",
                                    TableIcon::AlignCenter,
                                    "Align Column Center (:---:)",
                                    TableEditOp::SetColAlign(ColumnAlign::Center),
                                    active_align == ColumnAlign::Center,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-align-r",
                                    TableIcon::AlignRight,
                                    "Align Column Right (---:)",
                                    TableEditOp::SetColAlign(ColumnAlign::Right),
                                    active_align == ColumnAlign::Right,
                                    false,
                                    cx,
                                )),
                        )
                        // Sort icon group
                        .child(
                            icon_group(palette)
                                .child(ctrl_btn(
                                    "vtbl-sort-asc",
                                    TableIcon::SortAsc,
                                    "Sort Rows Ascending by Active Column",
                                    TableEditOp::SortByCol { ascending: true },
                                    false,
                                    false,
                                    cx,
                                ))
                                .child(ctrl_btn(
                                    "vtbl-sort-desc",
                                    TableIcon::SortDesc,
                                    "Sort Rows Descending by Active Column",
                                    TableEditOp::SortByCol { ascending: false },
                                    false,
                                    false,
                                    cx,
                                )),
                        ),
                )
                // Right-aligned Discard (`×`) + Commit (`✓ Done`)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id("vtbl-cancel")
                                .size(px(24.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.editor_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Discard table edits"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.danger))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_inline_table_editor(cx);
                                }))
                                .child(Icon::empty().path("icons/x.svg").size(px(13.))),
                        )
                        .child(
                            div()
                                .id("vtbl-done")
                                .h(px(24.))
                                .px(px(9.))
                                .rounded(px(5.))
                                .bg(palette.accent)
                                .text_color(rgb(0xffffff))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .tooltip(tip("Save cleanly aligned GFM Markdown back to document (Esc)"))
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.commit_inline_table_editor(window, cx);
                                }))
                                .child(Icon::empty().path("icons/check.svg").size(px(13.)))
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
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip("Append new column to the right"))
                        .hover(|s| s.bg(palette.accent_soft).text_color(palette.accent))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inline_table_append_col(window, cx);
                        }))
                        .child(Icon::empty().path("icons/plus.svg").size(px(13.))),
                ),
        )
        // Body rows
        .children(body_row_els)
        // Subtle `+ Add row` bottom edge handle + keyboard hint
        .child(
            div()
                .w_full()
                .px(px(8.))
                .py(px(4.))
                .bg(palette.code_header_bg)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("vtbl-edge-add-row")
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.accent)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.accent_soft))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inline_table_append_row(window, cx);
                        }))
                        .child(Icon::empty().path("icons/plus.svg").size(px(12.)))
                        .child("Add row"),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child("Tab next · Shift+Tab prev · Enter next row · Esc save"),
                ),
        )
}
