use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

use super::ast::*;

/// Parses CommonMark + GFM + YAML Frontmatter + GitHub Alerts + Mermaid fences in a single fast pass.
pub fn parse_markdown(input: &str) -> MarkdownDocument {
    let (frontmatter, body_offset) = extract_yaml_frontmatter(input);
    let body = &input[body_offset..];

    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);

    let parser = Parser::new_ext(body, options).into_offset_iter();

    let mut builder = DocBuilder::new(body_offset);
    for (event, range) in parser {
        let abs_range = (range.start + body_offset)..(range.end + body_offset);
        builder.handle_event(event, abs_range);
    }

    let (blocks, footnotes) = builder.finish();
    let mut headings = Vec::new();
    let mut diagram_count = 0usize;

    for (idx, block) in blocks.iter().enumerate() {
        collect_metadata(block, idx, &mut headings, &mut diagram_count);
    }

    let words = count_words(body);
    let lines = input.lines().count().max(1);
    let chars = input.chars().count();
    let reading_time_mins = (words / 220).max(usize::from(words > 0));

    MarkdownDocument {
        frontmatter,
        blocks,
        footnotes,
        headings,
        stats: DocumentStats {
            words,
            lines,
            chars,
            diagram_count,
            reading_time_mins,
        },
    }
}

fn collect_metadata(
    block: &Block,
    top_idx: usize,
    headings: &mut Vec<HeadingOutline>,
    diagram_count: &mut usize,
) {
    match &block.kind {
        BlockKind::Heading { level, inlines } => {
            headings.push(HeadingOutline {
                level: *level,
                text: Inline::plain_text(inlines),
                block_index: top_idx,
                source_range: block.source_range.clone(),
            });
        }
        BlockKind::Diagram { .. } => {
            *diagram_count += 1;
        }
        BlockKind::BlockQuote(children) | BlockKind::Alert { blocks: children, .. } => {
            for child in children {
                collect_metadata(child, top_idx, headings, diagram_count);
            }
        }
        BlockKind::List { items, .. } => {
            for item in items {
                for child in &item.blocks {
                    collect_metadata(child, top_idx, headings, diagram_count);
                }
            }
        }
        _ => {}
    }
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

pub fn hash_diagram_source(dialect: &DiagramDialect, source: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    dialect.hash(&mut hasher);
    source.trim().hash(&mut hasher);
    hasher.finish()
}

/// Extracts leading YAML frontmatter (`---\n...\n---\n`) if present.
fn extract_yaml_frontmatter(input: &str) -> (Option<Frontmatter>, usize) {
    let trimmed = input.strip_prefix('\u{feff}').unwrap_or(input);
    let bom_len = input.len() - trimmed.len();

    let after_open = if let Some(rest) = trimmed.strip_prefix("---\r\n") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("---\n") {
        rest
    } else {
        return (None, 0);
    };

    let open_len = trimmed.len() - after_open.len();
    let mut offset = 0usize;
    let mut closing_end = None;

    for line in after_open.split_inclusive('\n') {
        let stripped = line.trim_end_matches(['\r', '\n']);
        if stripped == "---" || stripped == "..." {
            closing_end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }

    let Some((raw_end, total_end)) = closing_end else {
        return (None, 0);
    };

    let raw = after_open[..raw_end].trim().to_string();
    if raw.is_empty() {
        return (None, 0);
    }

    let mut entries = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            if !key.is_empty() {
                entries.push((key, val));
            }
        }
    }

    (
        Some(Frontmatter { entries, raw }),
        bom_len + open_len + total_end,
    )
}

enum Container {
    Root(Vec<Block>),
    Heading {
        level: u8,
        inlines: Vec<Inline>,
        range: Range<usize>,
    },
    Paragraph {
        inlines: Vec<Inline>,
        range: Range<usize>,
    },
    BlockQuote {
        kind: Option<AlertKind>,
        blocks: Vec<Block>,
        range: Range<usize>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
        range: Range<usize>,
    },
    ListItem {
        checked: Option<bool>,
        blocks: Vec<Block>,
        pending_inlines: Vec<Inline>,
        range: Range<usize>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
        range: Range<usize>,
    },
    HtmlBlock {
        html: String,
        range: Range<usize>,
    },
    Table {
        alignments: Vec<ColumnAlign>,
        headers: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        in_head: bool,
        current_row: Vec<Vec<Inline>>,
        range: Range<usize>,
    },
    TableCell {
        inlines: Vec<Inline>,
    },
    Footnote {
        label: String,
        blocks: Vec<Block>,
    },
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        title: String,
        children: Vec<Inline>,
    },
    Image {
        url: String,
        alt: String,
    },
}

struct DocBuilder {
    stack: Vec<Container>,
    footnotes: Vec<FootnoteDef>,
    _offset: usize,
}

impl DocBuilder {
    fn new(offset: usize) -> Self {
        Self {
            stack: vec![Container::Root(Vec::new())],
            footnotes: Vec::new(),
            _offset: offset,
        }
    }

    fn finish(mut self) -> (Vec<Block>, Vec<FootnoteDef>) {
        while self.stack.len() > 1 {
            self.pop_and_attach();
        }
        let blocks = match self.stack.pop() {
            Some(Container::Root(b)) => b,
            _ => Vec::new(),
        };
        (blocks, self.footnotes)
    }

    fn handle_event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start_tag(tag, range),
            Event::End(tag_end) => self.end_tag(tag_end),
            Event::Text(text) => self.push_text(&text),
            Event::Code(code) => self.push_inline(Inline::Code(code.into_string())),
            Event::SoftBreak => self.push_inline(Inline::SoftBreak),
            Event::HardBreak => self.push_inline(Inline::HardBreak),
            Event::Rule => {
                self.push_block(Block {
                    kind: BlockKind::ThematicBreak,
                    source_range: range,
                });
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(Container::HtmlBlock { html: buf, .. }) = self.stack.last_mut() {
                    buf.push_str(&html);
                } else {
                    // Inline HTML text fallback
                    let s = html.into_string();
                    if !s.trim().is_empty() {
                        self.push_inline(Inline::Text(s));
                    }
                }
            }
            Event::FootnoteReference(label) => {
                self.push_inline(Inline::FootnoteRef(label.into_string()));
            }
            Event::TaskListMarker(checked) => {
                for container in self.stack.iter_mut().rev() {
                    if let Container::ListItem {
                        checked: item_checked,
                        ..
                    } = container
                    {
                        *item_checked = Some(checked);
                        break;
                    }
                }
            }
            Event::InlineMath(m) => {
                self.push_inline(Inline::Code(format!("${}$", m)));
            }
            Event::DisplayMath(m) => {
                self.push_block(Block {
                    kind: BlockKind::CodeBlock {
                        language: Some("math".to_string()),
                        code: m.into_string(),
                    },
                    source_range: range,
                });
            }
        }
    }

    fn start_tag(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Heading { level, .. } => {
                self.stack.push(Container::Heading {
                    level: heading_level_u8(level),
                    inlines: Vec::new(),
                    range,
                });
            }
            Tag::Paragraph => {
                self.stack.push(Container::Paragraph {
                    inlines: Vec::new(),
                    range,
                });
            }
            Tag::BlockQuote(bq_kind) => {
                let kind = bq_kind.map(convert_bq_kind);
                self.stack.push(Container::BlockQuote {
                    kind,
                    blocks: Vec::new(),
                    range,
                });
            }
            Tag::List(start) => {
                self.flush_list_item_pending_inlines();
                self.stack.push(Container::List {
                    ordered: start.is_some(),
                    start: start.unwrap_or(1),
                    items: Vec::new(),
                    range,
                });
            }
            Tag::Item => {
                self.stack.push(Container::ListItem {
                    checked: None,
                    blocks: Vec::new(),
                    pending_inlines: Vec::new(),
                    range,
                });
            }
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(lang) => {
                        let trimmed = lang.trim();
                        if trimmed.is_empty() {
                            None
                        } else {
                            Some(trimmed.to_string())
                        }
                    }
                    CodeBlockKind::Indented => None,
                };
                self.stack.push(Container::CodeBlock {
                    language,
                    code: String::new(),
                    range,
                });
            }
            Tag::HtmlBlock => {
                self.stack.push(Container::HtmlBlock {
                    html: String::new(),
                    range,
                });
            }
            Tag::Table(aligns) => {
                let alignments = aligns
                    .into_iter()
                    .map(|a| match a {
                        Alignment::None => ColumnAlign::None,
                        Alignment::Left => ColumnAlign::Left,
                        Alignment::Center => ColumnAlign::Center,
                        Alignment::Right => ColumnAlign::Right,
                    })
                    .collect();
                self.stack.push(Container::Table {
                    alignments,
                    headers: Vec::new(),
                    rows: Vec::new(),
                    in_head: false,
                    current_row: Vec::new(),
                    range,
                });
            }
            Tag::TableHead => {
                if let Some(Container::Table {
                    in_head,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    *in_head = true;
                    current_row.clear();
                }
            }
            Tag::TableRow => {
                if let Some(Container::Table { current_row, .. }) = self.stack.last_mut() {
                    current_row.clear();
                }
            }
            Tag::TableCell => {
                self.stack.push(Container::TableCell {
                    inlines: Vec::new(),
                });
            }
            Tag::FootnoteDefinition(label) => {
                self.stack.push(Container::Footnote {
                    label: label.into_string(),
                    blocks: Vec::new(),
                });
            }
            Tag::Strong => self.stack.push(Container::Strong(Vec::new())),
            Tag::Emphasis => self.stack.push(Container::Emphasis(Vec::new())),
            Tag::Strikethrough => self.stack.push(Container::Strikethrough(Vec::new())),
            Tag::Link {
                dest_url, title, ..
            } => {
                self.stack.push(Container::Link {
                    url: dest_url.into_string(),
                    title: title.into_string(),
                    children: Vec::new(),
                });
            }
            Tag::Image { dest_url, .. } => {
                self.stack.push(Container::Image {
                    url: dest_url.into_string(),
                    alt: String::new(),
                });
            }
            Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
        }
    }

    fn end_tag(&mut self, tag_end: TagEnd) {
        match tag_end {
            TagEnd::TableHead => {
                if let Some(Container::Table {
                    in_head,
                    headers,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    *in_head = false;
                    if !current_row.is_empty() {
                        *headers = std::mem::take(current_row);
                    }
                }
                return;
            }
            TagEnd::TableRow => {
                if let Some(Container::Table {
                    in_head,
                    headers,
                    rows,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    let row = std::mem::take(current_row);
                    if *in_head {
                        *headers = row;
                    } else {
                        rows.push(row);
                    }
                }
                return;
            }
            TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => return,
            _ => {}
        }
        self.pop_and_attach();
    }

    fn pop_and_attach(&mut self) {
        let Some(top) = self.stack.pop() else {
            return;
        };
        match top {
            Container::Root(b) => {
                self.stack.push(Container::Root(b));
            }
            Container::Heading {
                level,
                inlines,
                range,
            } => {
                self.push_block(Block {
                    kind: BlockKind::Heading { level, inlines },
                    source_range: range,
                });
            }
            Container::Paragraph { inlines, range } => {
                self.push_block(Block {
                    kind: BlockKind::Paragraph(inlines),
                    source_range: range,
                });
            }
            Container::BlockQuote {
                kind,
                mut blocks,
                range,
            } => {
                // Support both pulldown-cmark's GFM BlockQuoteKind and manual `[!NOTE]` detection
                let detected = kind.or_else(|| detect_and_strip_alert_marker(&mut blocks));
                let block_kind = match detected {
                    Some(alert_kind) => BlockKind::Alert {
                        kind: alert_kind,
                        blocks,
                    },
                    None => BlockKind::BlockQuote(blocks),
                };
                self.push_block(Block {
                    kind: block_kind,
                    source_range: range,
                });
            }
            Container::List {
                ordered,
                start,
                items,
                range,
            } => {
                self.push_block(Block {
                    kind: BlockKind::List {
                        ordered,
                        start,
                        items,
                    },
                    source_range: range,
                });
            }
            Container::ListItem {
                checked,
                mut blocks,
                pending_inlines,
                range,
            } => {
                if !pending_inlines.is_empty() {
                    blocks.insert(
                        0,
                        Block {
                            kind: BlockKind::Paragraph(pending_inlines),
                            source_range: range.clone(),
                        },
                    );
                }
                if let Some(Container::List { items, .. }) = self.stack.last_mut() {
                    items.push(ListItem {
                        checked,
                        source_range: range,
                        blocks,
                    });
                }
            }
            Container::CodeBlock {
                language,
                code,
                range,
            } => {
                let trimmed_code = code.trim_end_matches('\n').to_string();
                let kind = if let Some(dialect) = language
                    .as_deref()
                    .and_then(DiagramDialect::from_fence_lang)
                {
                    let content_hash = hash_diagram_source(&dialect, &trimmed_code);
                    BlockKind::Diagram {
                        dialect,
                        source: trimmed_code,
                        content_hash,
                    }
                } else {
                    BlockKind::CodeBlock {
                        language,
                        code: trimmed_code,
                    }
                };
                self.push_block(Block {
                    kind,
                    source_range: range,
                });
            }
            Container::HtmlBlock { html, range } => {
                let trimmed = html.trim().to_string();
                if !trimmed.is_empty() {
                    self.push_block(Block {
                        kind: BlockKind::HtmlBlock(trimmed),
                        source_range: range,
                    });
                }
            }
            Container::Table {
                alignments,
                headers,
                rows,
                range,
                ..
            } => {
                self.push_block(Block {
                    kind: BlockKind::Table(Table {
                        alignments,
                        headers,
                        rows,
                    }),
                    source_range: range,
                });
            }
            Container::TableCell { inlines } => {
                if let Some(Container::Table { current_row, .. }) = self.stack.last_mut() {
                    current_row.push(inlines);
                }
            }
            Container::Footnote { label, blocks } => {
                self.footnotes.push(FootnoteDef { label, blocks });
            }
            Container::Strong(children) => self.push_inline(Inline::Strong(children)),
            Container::Emphasis(children) => self.push_inline(Inline::Emphasis(children)),
            Container::Strikethrough(children) => self.push_inline(Inline::Strikethrough(children)),
            Container::Link {
                url,
                title,
                children,
            } => self.push_inline(Inline::Link {
                url,
                title,
                children,
            }),
            Container::Image { url, alt } => self.push_inline(Inline::Image { url, alt }),
        }
    }

    fn flush_list_item_pending_inlines(&mut self) {
        if let Some(Container::ListItem {
            blocks,
            pending_inlines,
            range,
            ..
        }) = self.stack.last_mut()
            && !pending_inlines.is_empty()
        {
            let inlines = std::mem::take(pending_inlines);
            blocks.push(Block {
                kind: BlockKind::Paragraph(inlines),
                source_range: range.clone(),
            });
        }
    }

    fn push_block(&mut self, block: Block) {
        match self.stack.last_mut() {
            Some(Container::Root(blocks))
            | Some(Container::BlockQuote { blocks, .. })
            | Some(Container::Footnote { blocks, .. }) => blocks.push(block),
            Some(Container::ListItem {
                blocks,
                pending_inlines,
                range,
                ..
            }) => {
                if !pending_inlines.is_empty() {
                    let inlines = std::mem::take(pending_inlines);
                    blocks.push(Block {
                        kind: BlockKind::Paragraph(inlines),
                        source_range: range.clone(),
                    });
                }
                blocks.push(block);
            }
            _ => {}
        }
    }

    fn push_text(&mut self, text: &str) {
        match self.stack.last_mut() {
            Some(Container::CodeBlock { code, .. }) => code.push_str(text),
            Some(Container::HtmlBlock { html, .. }) => html.push_str(text),
            Some(Container::Image { alt, .. }) => alt.push_str(text),
            _ => self.push_inline(Inline::Text(text.to_string())),
        }
    }

    fn push_inline(&mut self, inline: Inline) {
        match self.stack.last_mut() {
            Some(Container::Heading { inlines, .. })
            | Some(Container::Paragraph { inlines, .. })
            | Some(Container::TableCell { inlines })
            | Some(Container::Strong(inlines))
            | Some(Container::Emphasis(inlines))
            | Some(Container::Strikethrough(inlines))
            | Some(Container::Link {
                children: inlines, ..
            })
            | Some(Container::ListItem {
                pending_inlines: inlines,
                ..
            }) => {
                if let (Some(Inline::Text(prev)), Inline::Text(next)) = (inlines.last_mut(), &inline)
                {
                    prev.push_str(next);
                } else {
                    inlines.push(inline);
                }
            }
            _ => {}
        }
    }
}

fn heading_level_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn convert_bq_kind(kind: BlockQuoteKind) -> AlertKind {
    match kind {
        BlockQuoteKind::Note => AlertKind::Note,
        BlockQuoteKind::Tip => AlertKind::Tip,
        BlockQuoteKind::Important => AlertKind::Important,
        BlockQuoteKind::Warning => AlertKind::Warning,
        BlockQuoteKind::Caution => AlertKind::Caution,
    }
}

fn detect_and_strip_alert_marker(blocks: &mut [Block]) -> Option<AlertKind> {
    let first = blocks.first_mut()?;
    let BlockKind::Paragraph(inlines) = &mut first.kind else {
        return None;
    };
    let Some(Inline::Text(first_text)) = inlines.first_mut() else {
        return None;
    };
    let trimmed = first_text.trim_start();
    let end_bracket = trimmed.find(']')?;
    let marker = &trimmed[..=end_bracket];
    let kind = AlertKind::from_marker(marker)?;

    let rest = trimmed[end_bracket + 1..].trim_start_matches([' ', '\t']);
    if rest.is_empty() {
        inlines.remove(0);
        if matches!(inlines.first(), Some(Inline::SoftBreak | Inline::HardBreak)) {
            inlines.remove(0);
        }
    } else {
        *first_text = rest.to_string();
    }
    Some(kind)
}

/// Toggles a GFM task list item checkbox (`- [ ]` <-> `- [x]`) in raw Markdown source
/// within `item_range` and returns the updated document string.
pub fn toggle_task_checkbox(source: &str, item_range: Range<usize>) -> Option<String> {
    if item_range.end > source.len() || item_range.start >= item_range.end {
        return None;
    }
    let slice = &source[item_range.clone()];
    // Look for `[ ]`, `[x]`, or `[X]` on the first line of the item
    let first_line_end = slice.find('\n').unwrap_or(slice.len());
    let first_line = &slice[..first_line_end];

    let (rel_pos, replacement) = if let Some(pos) = first_line.find("[ ]") {
        (pos, "[x]")
    } else if let Some(pos) = first_line.find("[x]") {
        (pos, "[ ]")
    } else if let Some(pos) = first_line.find("[X]") {
        (pos, "[ ]")
    } else {
        return None;
    };

    let abs_start = item_range.start + rel_pos;
    let abs_end = abs_start + 3;
    let mut updated = String::with_capacity(source.len());
    updated.push_str(&source[..abs_start]);
    updated.push_str(replacement);
    updated.push_str(&source[abs_end..]);
    Some(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_gfm_alerts_and_mermaid() {
        let md = r#"---
title: Hello VMD
tags: [rust, gpui]
---

# Heading 1

> [!NOTE]
> Fast cold open!

- [x] Done task
- [ ] Pending task

| A | B |
| :--- | ---: |
| 1 | 2 |

```mermaid
flowchart LR
    A --> B
```

Foot[^1].

[^1]: Footnote body.
"#;
        let doc = parse_markdown(md);
        assert!(doc.frontmatter.is_some());
        assert_eq!(doc.frontmatter.as_ref().unwrap().entries.len(), 2);
        assert_eq!(doc.headings.len(), 1);
        assert_eq!(doc.stats.diagram_count, 1);
        assert_eq!(doc.footnotes.len(), 1);
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b.kind, BlockKind::Alert { kind: AlertKind::Note, .. })));
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b.kind, BlockKind::Diagram { dialect: DiagramDialect::Mermaid, .. })));
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b.kind, BlockKind::Table(_))));
    }

    #[test]
    fn toggles_task_checkbox_in_source() {
        let src = "- [ ] First\n- [x] Second\n";
        let doc = parse_markdown(src);
        let BlockKind::List { items, .. } = &doc.blocks[0].kind else {
            panic!("expected list");
        };
        let toggled = toggle_task_checkbox(src, items[0].source_range.clone()).unwrap();
        assert_eq!(toggled, "- [x] First\n- [x] Second\n");
    }
}
