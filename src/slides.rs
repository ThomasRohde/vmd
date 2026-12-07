//! Pure-Rust Markdown Slide Deck parser for VMD Presentation Mode (`Shift+F5`).
//!
//! Splits any Markdown document into presentation slides on `---` thematic breaks
//! (with automatic `H1`/`H2` section-split fallback when no `---` breaks exist),
//! supports optional `<!-- layout: center|title -->` comment directives, and computes
//! responsive typography scaling for full-screen GPU slide rendering.

use crate::markdown::{Block, BlockKind, Inline, MarkdownDocument};

/// Visual layout mode for an individual slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlideLayout {
    /// Standard top-aligned content slide (headings, bullets, code, tables, diagrams).
    #[default]
    Default,
    /// Vertically and horizontally centered slide (quotes, big statements, single diagrams).
    Center,
    /// Dramatic cover / section-divider slide (large centered title + optional subtitle).
    Title,
}

impl SlideLayout {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Standard",
            Self::Center => "Centered",
            Self::Title => "Title",
        }
    }
}

/// One parsed slide referencing top-level block indices in [`MarkdownDocument::blocks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slide {
    pub index: usize,
    pub title: String,
    pub layout: SlideLayout,
    pub block_indices: Vec<usize>,
}

/// Complete presentation deck derived from a parsed [`MarkdownDocument`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideDeck {
    pub slides: Vec<Slide>,
    /// `true` when split explicitly on `---` thematic breaks; `false` when auto-split on headings.
    pub explicit_breaks: bool,
}

impl SlideDeck {
    pub fn len(&self) -> usize {
        self.slides.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.slides.is_empty()
    }
}

/// Parses a `<!-- layout: center -->` / `<!-- layout: title -->` / `<!-- vmd: center -->` hint
/// from an HTML comment block. Returns `Some(layout)` when the block is a pure slide directive
/// (and should therefore be omitted from rendered slide content).
pub fn parse_slide_layout_directive(raw_html: &str) -> Option<SlideLayout> {
    let trimmed = raw_html.trim();
    let inner = trimmed
        .strip_prefix("<!--")?
        .strip_suffix("-->")?
        .trim()
        .to_ascii_lowercase();

    for token in inner.split([',', ';', '\n']) {
        let part = token.trim();
        let val = part
            .strip_prefix("layout:")
            .or_else(|| part.strip_prefix("slide:"))
            .or_else(|| part.strip_prefix("vmd:"))
            .or_else(|| part.strip_prefix("class:"))
            .map(str::trim);
        if let Some(v) = val {
            match v {
                "center" | "centered" => return Some(SlideLayout::Center),
                "title" | "cover" | "hero" | "section" => return Some(SlideLayout::Title),
                "default" | "standard" | "normal" => return Some(SlideLayout::Default),
                _ => {}
            }
        }
    }
    None
}

/// Splits a parsed [`MarkdownDocument`] into presentation slides.
///
/// - If the document contains one or more `---` (`BlockKind::ThematicBreak`) separators,
///   each `---` starts a new slide.
/// - Otherwise, falls back to splitting on top-level `H1` / `H2` headings so any regular
///   Markdown document (e.g. `README.md`, `SPEC.md`, `PLAN.md`) presents cleanly out of the box.
pub fn build_slide_deck(doc: &MarkdownDocument, fallback_title: &str) -> SlideDeck {
    let has_thematic_breaks = doc
        .blocks
        .iter()
        .any(|b| matches!(b.kind, BlockKind::ThematicBreak));

    let mut raw_groups: Vec<(Option<SlideLayout>, Vec<usize>)> = Vec::new();
    let mut cur_layout: Option<SlideLayout> = None;
    let mut cur_blocks: Vec<usize> = Vec::new();

    if has_thematic_breaks {
        for (idx, block) in doc.blocks.iter().enumerate() {
            match &block.kind {
                BlockKind::ThematicBreak => {
                    if !cur_blocks.is_empty() {
                        raw_groups.push((cur_layout.take(), std::mem::take(&mut cur_blocks)));
                    } else {
                        cur_layout = None;
                    }
                }
                BlockKind::HtmlBlock(raw) => {
                    if let Some(dir_layout) = parse_slide_layout_directive(raw) {
                        cur_layout = Some(dir_layout);
                    } else {
                        cur_blocks.push(idx);
                    }
                }
                _ => cur_blocks.push(idx),
            }
        }
        if !cur_blocks.is_empty() {
            raw_groups.push((cur_layout.take(), cur_blocks));
        }
    } else {
        for (idx, block) in doc.blocks.iter().enumerate() {
            match &block.kind {
                BlockKind::Heading { level, .. } if *level <= 2 && !cur_blocks.is_empty() => {
                    raw_groups.push((cur_layout.take(), std::mem::take(&mut cur_blocks)));
                    cur_blocks.push(idx);
                }
                BlockKind::HtmlBlock(raw) => {
                    if let Some(dir_layout) = parse_slide_layout_directive(raw) {
                        cur_layout = Some(dir_layout);
                    } else {
                        cur_blocks.push(idx);
                    }
                }
                _ => cur_blocks.push(idx),
            }
        }
        if !cur_blocks.is_empty() {
            raw_groups.push((cur_layout.take(), cur_blocks));
        }
    }

    // Empty document -> single placeholder title slide
    if raw_groups.is_empty() {
        return SlideDeck {
            slides: vec![Slide {
                index: 0,
                title: fallback_title.to_string(),
                layout: SlideLayout::Title,
                block_indices: Vec::new(),
            }],
            explicit_breaks: has_thematic_breaks,
        };
    }

    let slides = raw_groups
        .into_iter()
        .enumerate()
        .map(|(slide_idx, (explicit_layout, block_indices))| {
            let layout = explicit_layout
                .unwrap_or_else(|| infer_slide_layout(&doc.blocks, &block_indices, slide_idx));
            let title = extract_slide_title(&doc.blocks, &block_indices, slide_idx, fallback_title);
            Slide {
                index: slide_idx,
                title,
                layout,
                block_indices,
            }
        })
        .collect();

    SlideDeck {
        slides,
        explicit_breaks: has_thematic_breaks,
    }
}

fn infer_slide_layout(blocks: &[Block], indices: &[usize], slide_idx: usize) -> SlideLayout {
    if indices.is_empty() {
        return SlideLayout::Title;
    }
    let first = &blocks[indices[0]];
    // A slide containing only 1–2 simple blocks led by an H1 (or H2 on a divider slide)
    // with no lists, code blocks, tables, or diagrams makes a crisp centered Title slide.
    let all_title_friendly = indices.iter().all(|&i| {
        matches!(
            blocks[i].kind,
            BlockKind::Heading { .. } | BlockKind::Paragraph(_) | BlockKind::BlockQuote(_)
        )
    });
    if all_title_friendly && indices.len() <= 2 {
        if matches!(first.kind, BlockKind::Heading { level: 1, .. }) {
            return SlideLayout::Title;
        }
        if slide_idx == 0 && matches!(first.kind, BlockKind::Heading { level: 2, .. }) {
            return SlideLayout::Title;
        }
        if indices.len() == 1 && matches!(first.kind, BlockKind::Heading { level: 2, .. }) {
            return SlideLayout::Title;
        }
    }
    // Single diagram or blockquote slides look great centered!
    if indices.len() == 1
        && matches!(
            first.kind,
            BlockKind::Diagram { .. } | BlockKind::BlockQuote(_)
        )
    {
        return SlideLayout::Center;
    }
    SlideLayout::Default
}

fn extract_slide_title(
    blocks: &[Block],
    indices: &[usize],
    slide_idx: usize,
    fallback_title: &str,
) -> String {
    for &i in indices {
        if let BlockKind::Heading { inlines, .. } = &blocks[i].kind {
            let text = Inline::plain_text(inlines).trim().to_string();
            if !text.is_empty() {
                return text;
            }
        }
    }
    for &i in indices {
        if let BlockKind::Paragraph(inlines) = &blocks[i].kind {
            let text = Inline::plain_text(inlines).trim().to_string();
            if !text.is_empty() {
                let snippet: String = text.chars().take(54).collect();
                return if text.chars().count() > 54 {
                    format!("{snippet}…")
                } else {
                    snippet
                };
            }
        }
    }
    if slide_idx == 0 && !fallback_title.trim().is_empty() {
        fallback_title.to_string()
    } else {
        format!("Slide {}", slide_idx + 1)
    }
}

/// Computes a responsive typography multiplier (`1.0..=1.5`) from the presentation viewport size.
pub fn compute_slide_scale(viewport_w: f32, viewport_h: f32) -> f32 {
    let w_factor = viewport_w / 1280.0;
    let h_factor = viewport_h / 760.0;
    w_factor.min(h_factor).clamp(1.0, 1.48)
}

/// Returns `[0.0, 1.0]` progress across the slide deck for the bottom progress bar.
pub fn slide_deck_progress(current_slide: usize, total_slides: usize) -> f32 {
    if total_slides <= 1 {
        return 1.0;
    }
    ((current_slide + 1) as f32 / total_slides as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;

    #[test]
    fn splits_explicit_thematic_breaks_and_respects_layout_directives() {
        let md = "\
# VMD Architecture

Fast native Markdown sidecar.

---

<!-- layout: center -->

> Built in pure Rust with GPUI.

---

## Pure-Rust Pipeline

- Mermaid (`merman`)
- Graphviz DOT (`graphviz-pure`)
- LaTeX Math (`latex-rust`)

---

```mermaid
flowchart LR
    A --> B
```
";
        let doc = parse_markdown(md);
        let deck = build_slide_deck(&doc, "Deck");

        assert!(deck.explicit_breaks);
        assert_eq!(deck.len(), 4);

        assert_eq!(deck.slides[0].title, "VMD Architecture");
        assert_eq!(deck.slides[0].layout, SlideLayout::Title);
        assert_eq!(deck.slides[0].block_indices.len(), 2);

        assert_eq!(deck.slides[1].layout, SlideLayout::Center);
        // HTML comment directive is stripped from slide blocks
        assert_eq!(deck.slides[1].block_indices.len(), 1);

        assert_eq!(deck.slides[2].title, "Pure-Rust Pipeline");
        assert_eq!(deck.slides[2].layout, SlideLayout::Default);

        // Single diagram slide auto-centers
        assert_eq!(deck.slides[3].layout, SlideLayout::Center);
    }

    #[test]
    fn falls_back_to_h1_h2_splits_when_no_thematic_breaks_exist() {
        let md = "\
# Overview

Intro text.

## Problem

Details about the problem.

### Sub-point

Stays on the Problem slide.

## Solution

- Item 1
- Item 2
";
        let doc = parse_markdown(md);
        let deck = build_slide_deck(&doc, "Fallback");

        assert!(!deck.explicit_breaks);
        assert_eq!(deck.len(), 3);
        assert_eq!(deck.slides[0].title, "Overview");
        assert_eq!(deck.slides[0].layout, SlideLayout::Title);
        assert_eq!(deck.slides[1].title, "Problem");
        assert_eq!(deck.slides[1].block_indices.len(), 4);
        assert_eq!(deck.slides[2].title, "Solution");
    }

    #[test]
    fn slide_scale_and_progress_are_clamped_cleanly() {
        assert!((compute_slide_scale(1280.0, 760.0) - 1.0).abs() < 0.01);
        assert!((compute_slide_scale(800.0, 600.0) - 1.0).abs() < 0.01);
        assert!(compute_slide_scale(2560.0, 1440.0) >= 1.45);

        assert_eq!(slide_deck_progress(0, 1), 1.0);
        assert!((slide_deck_progress(0, 4) - 0.25).abs() < 0.001);
        assert!((slide_deck_progress(3, 4) - 1.0).abs() < 0.001);
    }
}
