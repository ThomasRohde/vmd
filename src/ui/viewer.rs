use std::ops::Range;

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{NewFileAction, OpenFileAction, OpenFolderAction, VmdApp};
use crate::diagrams::{DiagramCacheKey, DiagramEntry};
use crate::markdown::{
    AlertKind, Block, BlockKind, ColumnAlign, FootnoteDef, Frontmatter, Inline, ListItem, Table,
    build_code_runs, highlight_code_block, language_label,
};
use crate::state::DocumentTab;
use crate::ui::sidebar::short_path_label;
use crate::ui::{VmdPalette, tip, tip_action};

/// Renders the GPU-accelerated Markdown reading surface for the active tab.
pub fn render_markdown_viewer(
    app: &VmdApp,
    tab: &DocumentTab,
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

    let mut content_children: Vec<AnyElement> = Vec::with_capacity(tab.parsed.blocks.len() + 2);

    if let Some(fm) = &tab.parsed.frontmatter {
        content_children.push(
            render_frontmatter(fm, tab.frontmatter_expanded, palette, cx).into_any_element(),
        );
    }

    for (block_idx, block) in tab.parsed.blocks.iter().enumerate() {
        content_children.push(
            render_block(
                app,
                tab,
                block,
                block_idx,
                0,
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

    div()
        .relative()
        .size_full()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        .child(
            div()
                .id(("viewer-scroll", tab.id))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&tab.viewer_scroll)
                .px(px(36.))
                .py(px(28.))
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
        .child(Scrollbar::vertical(&tab.viewer_scroll))
}

fn render_frontmatter(
    fm: &Frontmatter,
    expanded: bool,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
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
                            Icon::new(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(13.)),
                        )
                        .child("Frontmatter"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child(format!("{} properties", fm.entries.len())),
                ),
        )
        .when(expanded, |el| {
            el.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(fm.entries.iter().map(|(k, v)| {
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .text_xs()
                            .child(
                                div()
                                    .w(px(120.))
                                    .flex_shrink_0()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.fg_muted)
                                    .child(k.clone()),
                            )
                            .child(div().flex_1().text_color(palette.fg).child(v.clone()))
                    })),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn render_block(
    app: &VmdApp,
    tab: &DocumentTab,
    block: &Block,
    block_idx: usize,
    depth: usize,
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

            let styled = build_inline_styled_text(
                inlines,
                &heading_font,
                code_font,
                if *level == 6 {
                    palette.fg_muted
                } else {
                    palette.fg_heading
                },
                palette,
            );

            div()
                .w_full()
                .pt(pt)
                .pb(pb)
                .text_size(size)
                .line_height(relative(1.3))
                .when(border, |el| {
                    el.border_b_1().border_color(palette.border_subtle)
                })
                .child(styled)
                .into_any_element()
        }

        BlockKind::Paragraph(inlines) => {
            let styled =
                build_inline_styled_text(inlines, base_font, code_font, palette.fg, palette);
            div()
                .w_full()
                .text_size(px(app.settings.viewer_font_size as f32))
                .line_height(relative(app.settings.line_height_ratio()))
                .child(styled)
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
                    block_idx * 100 + ci,
                    depth + 1,
                    palette,
                    base_font,
                    code_font,
                    highlight_theme,
                    window,
                    cx,
                )
            }))
            .into_any_element(),

        BlockKind::Alert { kind, blocks } => {
            let (accent, bg) = palette.alert_colors(*kind);
            let icon = alert_icon(*kind);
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
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
                        .child(Icon::new(icon).size(px(15.)).text_color(accent))
                        .child(kind.label()),
                )
                .children(blocks.iter().enumerate().map(|(ci, child)| {
                    render_block(
                        app,
                        tab,
                        child,
                        block_idx * 100 + ci,
                        depth + 1,
                        palette,
                        base_font,
                        code_font,
                        highlight_theme,
                        window,
                        cx,
                    )
                }))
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
            palette,
            base_font,
            code_font,
            highlight_theme,
            window,
            cx,
        )
        .into_any_element(),

        BlockKind::CodeBlock { language, code } => render_code_block(
            block_idx,
            language.as_deref(),
            code,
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
            dialect.display_name(),
            source,
            *content_hash,
            palette,
            code_font,
            cx,
        )
        .into_any_element(),

        BlockKind::Table(table) => {
            render_table(table, palette, base_font, code_font).into_any_element()
        }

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

#[allow(clippy::too_many_arguments)]
fn render_list(
    app: &VmdApp,
    tab: &DocumentTab,
    ordered: bool,
    start: u64,
    items: &[ListItem],
    block_idx: usize,
    depth: usize,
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
                                block_idx * 100 + item_idx * 10 + bi,
                                depth + 1,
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
                            cx.write_to_clipboard(ClipboardItem::new_string(code_to_copy.clone()));
                            this.set_status("Copied code block", cx);
                        }))
                        .child(Icon::new(IconName::Copy).size(px(12.)))
                        .child("Copy"),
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
    dialect_name: &str,
    source: &str,
    content_hash: u64,
    palette: &VmdPalette,
    code_font: &Font,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let key = DiagramCacheKey {
        content_hash,
        dark_mode: palette.dark,
        preset: app.settings.mermaid_preset,
        scale_tenths: app.settings.mermaid_scale_tenths,
    };
    let entry = app.diagram_cache.get(key).cloned();
    let show_source = tab.show_diagram_source.contains(&content_hash);
    let source_to_copy = source.to_string();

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
        .border_color(palette.border)
        .bg(palette.diagram_bg)
        .overflow_hidden()
        .child(
            // Diagram header bar
            div()
                .h(px(32.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .bg(palette.code_header_bg)
                .border_b_1()
                .border_color(palette.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Icon::new(IconName::Network)
                                .size(px(13.))
                                .text_color(palette.accent),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg)
                                .child(dialect_name.to_string()),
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
                        .gap(px(6.))
                        .child(
                            div()
                                .id(("diagram-src-toggle", block_idx))
                                .px(px(7.))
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
                                    "Switch back to rendered diagram"
                                } else {
                                    "Inspect raw Mermaid source"
                                }))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(tab) = this.active_tab_mut() {
                                        tab.toggle_diagram_source(content_hash);
                                        cx.notify();
                                    }
                                }))
                                .child(if show_source { "Diagram" } else { "Source" }),
                        )
                        .child(
                            div()
                                .id(("copy-diagram", block_idx))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Copy Mermaid diagram source"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        source_to_copy.clone(),
                                    ));
                                    this.set_status("Copied Mermaid source", cx);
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
                    // Scale down proportionally if diagram is wider than the reading column (~820px)
                    let max_w = (app.settings.reader_max_width as f32 - 60.0).max(320.0);
                    let (disp_w, disp_h) = if rendered.logical_width > max_w {
                        let ratio = max_w / rendered.logical_width;
                        (max_w, (rendered.logical_height * ratio).max(40.0))
                    } else {
                        (rendered.logical_width, rendered.logical_height)
                    };

                    div()
                        .w_full()
                        .p(px(16.))
                        .flex()
                        .justify_center()
                        .items_center()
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
                            .child(format!("Mermaid render error: {err}")),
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
                    .h(px(120.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_xs()
                    .text_color(palette.fg_muted)
                    .child(Icon::new(IconName::LoaderCircle).size(px(14.)))
                    .child("Rendering Mermaid diagram in pure Rust…")
                    .into_any_element(),
            }
        })
}

fn render_table(
    table: &Table,
    palette: &VmdPalette,
    base_font: &Font,
    code_font: &Font,
) -> impl IntoElement {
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

    div()
        .w_full()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .flex()
        .flex_col()
        // Header row
        .when(!table.headers.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .flex()
                    .bg(palette.table_header_bg)
                    .border_b_1()
                    .border_color(palette.border)
                    .children((0..col_count).map(|c| {
                        let cell = table.headers.get(c).map(Vec::as_slice).unwrap_or(&[]);
                        let styled = build_inline_styled_text(
                            cell,
                            &bold_font,
                            code_font,
                            palette.fg_heading,
                            palette,
                        );
                        table_cell_div(align_of(c), c + 1 < col_count, palette)
                            .text_size(px(13.))
                            .child(styled)
                    })),
            )
        })
        // Body rows
        .children(table.rows.iter().enumerate().map(|(r_idx, row)| {
            let striped = r_idx % 2 == 1;
            div()
                .w_full()
                .flex()
                .when(striped, |el| el.bg(palette.table_stripe_bg))
                .when(r_idx + 1 < table.rows.len(), |el| {
                    el.border_b_1().border_color(palette.border_subtle)
                })
                .children((0..col_count).map(|c| {
                    let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                    let styled = build_inline_styled_text(
                        cell,
                        base_font,
                        code_font,
                        palette.fg,
                        palette,
                    );
                    table_cell_div(align_of(c), c + 1 < col_count, palette)
                        .text_size(px(13.))
                        .child(styled)
                }))
        }))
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
        AlertKind::Note => IconName::Info,
        AlertKind::Tip => IconName::CircleCheck,
        AlertKind::Important => IconName::Bell,
        AlertKind::Warning => IconName::TriangleAlert,
        AlertKind::Caution => IconName::CircleAlert,
    }
}

/// Flattens nested Markdown inline AST into a single GPUI `StyledText` with rich `TextRun`s.
fn build_inline_styled_text(
    inlines: &[Inline],
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
) -> StyledText {
    let mut text = String::new();
    let mut runs = Vec::new();
    let state = InlineStyleState {
        bold: base_font.weight == FontWeight::BOLD || base_font.weight == FontWeight::SEMIBOLD,
        italic: false,
        strikethrough: false,
        link: false,
    };
    emit_inlines(
        inlines,
        state,
        base_font,
        code_font,
        base_color,
        palette,
        &mut text,
        &mut runs,
    );
    if text.is_empty() {
        return StyledText::new(" ");
    }
    StyledText::new(SharedString::from(text)).with_runs(runs)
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
    inlines: &[Inline],
    state: InlineStyleState,
    base_font: &Font,
    code_font: &Font,
    base_color: Hsla,
    palette: &VmdPalette,
    out_text: &mut String,
    out_runs: &mut Vec<TextRun>,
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
            Inline::Strong(children) => {
                let mut next = state;
                next.bold = true;
                emit_inlines(
                    children, next, base_font, code_font, base_color, palette, out_text, out_runs,
                );
            }
            Inline::Emphasis(children) => {
                let mut next = state;
                next.italic = true;
                emit_inlines(
                    children, next, base_font, code_font, base_color, palette, out_text, out_runs,
                );
            }
            Inline::Strikethrough(children) => {
                let mut next = state;
                next.strikethrough = true;
                emit_inlines(
                    children, next, base_font, code_font, base_color, palette, out_text, out_runs,
                );
            }
            Inline::Link { children, url, .. } => {
                let mut next = state;
                next.link = true;
                if children.is_empty() {
                    emit_inlines(
                        &[Inline::Text(url.clone())],
                        next,
                        base_font,
                        code_font,
                        base_color,
                        palette,
                        out_text,
                        out_runs,
                    );
                } else {
                    emit_inlines(
                        children, next, base_font, code_font, base_color, palette, out_text,
                        out_runs,
                    );
                }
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
                .max_w(px(720.))
                .flex()
                .flex_col()
                .gap(px(28.))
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
                                .child("Ultra-fast native Markdown viewer & editor powered by Rust, GPUI, GPUI Kit, and pure-Rust Mermaid."),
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
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_muted)
                                        .child("RECENT FILES"),
                                )
                                .when(recent_files.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.fg_muted)
                                            .child("No cached files yet."),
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
                                            this.open_file_path(open_p.clone(), window, cx);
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
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.fg_muted)
                                        .child("RECENT FOLDERS"),
                                )
                                .when(recent_folders.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.fg_muted)
                                            .child("No cached parent folders yet."),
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
                        .gap(px(18.))
                        .flex_wrap()
                        .text_xs()
                        .text_color(palette.fg_muted)
                        .child("Ctrl+E  View / Edit")
                        .child("Ctrl+\\  Split Mode")
                        .child("Ctrl+B  Explorer")
                        .child("Ctrl+O  Open File")
                        .child("Ctrl+S  Save")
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
