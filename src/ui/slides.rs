//! Full-screen GPU Slide Deck Presentation Surface (`Shift+F5`).
//!
//! Renders slides parsed by [`crate::slides::build_slide_deck`] with responsive auto-scaled
//! typography, pure-Rust Mermaid/Graphviz/LaTeX diagrams, Tree-sitter highlighted code,
//! a bottom progress bar, whisper-quiet presentation HUD, and Quick Slide Jumper (`G`).

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{SlideJumperToggleAction, ToggleSlideModeAction, VmdApp};
use crate::markdown::{BlockKind, Inline};
use crate::slides::{SlideLayout, build_slide_deck, compute_slide_scale, slide_deck_progress};
use crate::state::DocumentTab;
use crate::ui::viewer::render_block;
use crate::ui::{VmdPalette, tip, tip_action};
use crate::workspace::byte_offset_to_line;

/// Renders the active tab as a full-screen GPU slide deck presentation.
pub fn render_slide_deck_surface(
    app: &VmdApp,
    tab: &DocumentTab,
    palette: &VmdPalette,
    viewport: Size<Pixels>,
    window: &mut Window,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let fallback_title = tab.title.trim_end_matches(".md");
    let deck = build_slide_deck(&tab.parsed, fallback_title);
    let total = deck.len().max(1);
    let current_idx = app.slide_index.min(total - 1);
    let slide = &deck.slides[current_idx];

    let vp_w = f32::from(viewport.width).max(640.0);
    let vp_h = f32::from(viewport.height).max(400.0);
    let scale = compute_slide_scale(vp_w, vp_h);
    let progress = slide_deck_progress(current_idx, total);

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

    let centered_slide = matches!(slide.layout, SlideLayout::Title | SlideLayout::Center);
    let slide_max_w = (vp_w * 0.80).clamp(760.0, 1180.0);
    let pad_x = (vp_w * 0.07).clamp(36.0, 110.0);
    let pad_y = (vp_h * 0.08).clamp(36.0, 88.0);
    let body_size = (app.settings.viewer_font_size as f32 * (scale * 1.18)).clamp(17.0, 28.0);

    let mut slide_blocks: Vec<AnyElement> = Vec::with_capacity(slide.block_indices.len());
    let mut current_heading: Option<String> = None;

    for &block_idx in &slide.block_indices {
        let Some(block) = tab.parsed.blocks.get(block_idx) else {
            continue;
        };
        let start_line = byte_offset_to_line(&tab.content, block.source_range.start);
        let end_line = byte_offset_to_line(
            &tab.content,
            block.source_range.end.min(tab.content.len()),
        )
        .max(start_line);

        match &block.kind {
            BlockKind::Heading { level, inlines } => {
                let plain = Inline::plain_text(inlines);
                current_heading = Some(plain.clone());

                let (h_px, weight, underline) = match (slide.layout, *level) {
                    (SlideLayout::Title, 1) => ((48.0 * scale).clamp(40.0, 72.0), FontWeight::BOLD, false),
                    (SlideLayout::Title, 2) => ((38.0 * scale).clamp(32.0, 56.0), FontWeight::BOLD, false),
                    (_, 1) => ((38.0 * scale).clamp(32.0, 56.0), FontWeight::BOLD, true),
                    (_, 2) => ((31.0 * scale).clamp(26.0, 46.0), FontWeight::BOLD, true),
                    (_, 3) => ((25.0 * scale).clamp(21.0, 36.0), FontWeight::SEMIBOLD, false),
                    _ => ((21.0 * scale).clamp(18.0, 30.0), FontWeight::SEMIBOLD, false),
                };

                let el = div()
                    .w_full()
                    .pb(px(if underline { 10. } else { 4. }))
                    .when(underline, |d| {
                        d.border_b_1().border_color(palette.border_subtle)
                    })
                    .when(centered_slide, |d| d.text_center())
                    .text_size(px(h_px))
                    .font_weight(weight)
                    .line_height(relative(1.22))
                    .text_color(palette.fg_heading)
                    .child(plain);
                slide_blocks.push(el.into_any_element());
            }
            BlockKind::Paragraph(inlines) if slide.layout == SlideLayout::Title => {
                let plain = Inline::plain_text(inlines);
                let el = div()
                    .w_full()
                    .text_center()
                    .text_size(px((22.0 * scale).clamp(19.0, 32.0)))
                    .line_height(relative(1.5))
                    .text_color(palette.fg_muted)
                    .child(plain);
                slide_blocks.push(el.into_any_element());
            }
            _ => {
                let core = render_block(
                    app,
                    tab,
                    block,
                    block_idx,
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
                slide_blocks.push(
                    div()
                        .w_full()
                        .text_size(px(body_size))
                        .when(centered_slide, |d| d.flex().flex_col().items_center())
                        .child(core)
                        .into_any_element(),
                );
            }
        }
    }

    if slide_blocks.is_empty() {
        slide_blocks.push(
            div()
                .w_full()
                .text_center()
                .text_size(px((44.0 * scale).clamp(36.0, 64.0)))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.fg_heading)
                .child(slide.title.clone())
                .into_any_element(),
        );
    }

    let can_prev = current_idx > 0;
    let can_next = current_idx + 1 < total;
    let split_hint = if deck.explicit_breaks {
        "--- slides"
    } else {
        "auto-split by headings"
    };
    let slide_entries: Vec<(usize, String, SlideLayout)> = deck
        .slides
        .iter()
        .map(|s| (s.index, s.title.clone(), s.layout))
        .collect();

    div()
        .id(("slide-deck-root", tab.id))
        .relative()
        .size_full()
        .bg(palette.editor_bg)
        .text_color(palette.fg)
        // Main scrollable slide stage
        .child(
            div()
                .id(("slide-stage-scroll", current_idx))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&app.slide_scroll)
                .px(px(pad_x))
                .py(px(pad_y))
                .flex()
                .flex_col()
                .when(centered_slide, |d| d.justify_center())
                .child(
                    div()
                        .mx_auto()
                        .w_full()
                        .max_w(px(slide_max_w))
                        .pb(px(56.))
                        .flex()
                        .flex_col()
                        .gap(px((18.0 * scale).clamp(16.0, 28.0)))
                        .when(centered_slide, |d| d.items_center())
                        .children(slide_blocks),
                ),
        )
        .child(Scrollbar::vertical(&app.slide_scroll))
        // Subtle top-left deck title pill (whisper-quiet)
        .child(
            div()
                .absolute()
                .top(px(14.))
                .left(px(18.))
                .px(px(9.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(palette.sidebar_bg)
                .border_1()
                .border_color(palette.border_subtle)
                .opacity(0.42)
                .hover(|s| s.opacity(0.95))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(11.))
                .text_color(palette.fg_muted)
                .child(Icon::new(IconName::BookOpen).size(px(12.)).text_color(palette.accent))
                .child(tab.title.clone())
                .child(
                    div()
                        .text_size(px(10.))
                        .opacity(0.75)
                        .child(format!("· {split_hint}")),
                ),
        )
        // Bottom-right whisper-quiet presentation HUD (`<  4 / 18  >  G  Exit`)
        .child(
            div()
                .id("slide-deck-hud")
                .absolute()
                .right(px(18.))
                .bottom(px(16.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(8.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.sidebar_bg)
                .shadow_md()
                .opacity(0.45)
                .hover(|s| s.opacity(1.0))
                .flex()
                .items_center()
                .gap(px(4.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .id("slide-hud-prev")
                        .p(px(4.))
                        .rounded(px(4.))
                        .text_color(if can_prev { palette.fg } else { palette.fg_muted })
                        .opacity(if can_prev { 1.0 } else { 0.35 })
                        .when(can_prev, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step_slide(-1, cx);
                                }))
                        })
                        .tooltip(tip("Previous slide (← / PgUp / Shift+Space)"))
                        .child(Icon::new(IconName::ChevronLeft).size(px(14.))),
                )
                .child(
                    div()
                        .id("slide-hud-counter")
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(5.))
                        .bg(palette.code_bg)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_heading)
                        .cursor_pointer()
                        .tooltip(tip_action(
                            "Open Quick Slide Jumper (G)",
                            SlideJumperToggleAction,
                        ))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.accent))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_slide_jumper(cx);
                        }))
                        .child(format!("{} / {}", current_idx + 1, total)),
                )
                .child(
                    div()
                        .id("slide-hud-next")
                        .p(px(4.))
                        .rounded(px(4.))
                        .text_color(if can_next { palette.fg } else { palette.fg_muted })
                        .opacity(if can_next { 1.0 } else { 0.35 })
                        .when(can_next, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step_slide(1, cx);
                                }))
                        })
                        .tooltip(tip("Next slide (→ / Space / PgDn)"))
                        .child(Icon::new(IconName::ChevronRight).size(px(14.))),
                )
                .child(div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(palette.border))
                .child(
                    div()
                        .id("slide-hud-exit")
                        .px(px(7.))
                        .py(px(3.))
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.))
                        .text_color(palette.fg_muted)
                        .cursor_pointer()
                        .tooltip(tip_action(
                            "Exit Slide Deck Presentation (Esc / Shift+F5)",
                            ToggleSlideModeAction,
                        ))
                        .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.exit_slide_mode(window, cx);
                        }))
                        .child(Icon::new(IconName::Minimize).size(px(12.)))
                        .child("Exit"),
                ),
        )
        // Bottom full-width 3px progress bar
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(3.))
                .bg(palette.border_subtle)
                .child(
                    div()
                        .h_full()
                        .w(relative(progress))
                        .bg(palette.accent),
                ),
        )
        // Quick Slide Jumper modal (`G`)
        .when(app.slide_jumper_open, |el| {
            el.child(render_slide_jumper_modal(
                slide_entries,
                current_idx,
                palette,
                cx,
            ))
        })
}

fn render_slide_jumper_modal(
    slides: Vec<(usize, String, SlideLayout)>,
    current_idx: usize,
    palette: &VmdPalette,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let total = slides.len();
    div()
        .id("slide-jumper-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000078))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.slide_jumper_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("slide-jumper-card")
                .w(px(540.))
                .max_w_full()
                .max_h(px(520.))
                .rounded(px(10.))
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
                        .px(px(16.))
                        .py(px(11.))
                        .border_b_1()
                        .border_color(palette.border)
                        .bg(palette.code_header_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_heading)
                                .child(format!("Jump to Slide ({total} slides)")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.fg_muted)
                                .child("Click a slide or press G / Esc"),
                        ),
                )
                .child(
                    div()
                        .id("slide-jumper-list")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .children(slides.into_iter().map(|(idx, title, layout)| {
                            let is_current = idx == current_idx;
                            div()
                                .id(("slide-jump-row", idx))
                                .w_full()
                                .px(px(10.))
                                .py(px(8.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(if is_current {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                })
                                .bg(if is_current {
                                    palette.accent_soft
                                } else {
                                    palette.code_bg
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.accent).bg(palette.hover_bg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.jump_to_slide(idx, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .px(px(6.))
                                                .py(px(2.))
                                                .rounded(px(4.))
                                                .bg(if is_current {
                                                    palette.accent
                                                } else {
                                                    palette.sidebar_bg
                                                })
                                                .text_size(px(11.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(if is_current {
                                                    rgb(0xffffff).into()
                                                } else {
                                                    palette.fg_muted
                                                })
                                                .child(format!("{}", idx + 1)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(if is_current {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(palette.fg_heading)
                                                .truncate()
                                                .child(title),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(palette.fg_muted)
                                        .flex_shrink_0()
                                        .child(layout.label()),
                                )
                        })),
                ),
        )
}
