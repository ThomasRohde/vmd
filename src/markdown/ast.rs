use std::ops::Range;

/// Top-level parsed Markdown document ready for fast GPU rendering.
#[derive(Debug, Clone)]
pub struct MarkdownDocument {
    pub frontmatter: Option<Frontmatter>,
    pub blocks: Vec<Block>,
    pub footnotes: Vec<FootnoteDef>,
    pub headings: Vec<HeadingOutline>,
    pub stats: DocumentStats,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentStats {
    pub words: usize,
    pub lines: usize,
    #[allow(dead_code)]
    pub chars: usize,
    pub diagram_count: usize,
    pub math_count: usize,
    pub wikilink_count: usize,
    pub tag_count: usize,
    pub reading_time_mins: usize,
}

#[derive(Debug, Clone)]
pub struct Frontmatter {
    pub entries: Vec<(String, String)>,
    #[allow(dead_code)]
    pub raw: String,
}

#[derive(Debug, Clone)]
pub struct HeadingOutline {
    pub level: u8,
    pub text: String,
    pub block_index: usize,
    #[allow(dead_code)]
    pub source_range: Range<usize>,
}

#[derive(Debug, Clone)]
pub struct FootnoteDef {
    pub label: String,
    pub blocks: Vec<Block>,
}

/// Every top-level block preserves its source byte range for scroll synchronization
/// and interactive features (like task checkbox toggling and foldable callouts).
#[derive(Debug, Clone)]
pub struct Block {
    pub kind: BlockKind,
    pub source_range: Range<usize>,
}

#[derive(Debug, Clone)]
pub enum BlockKind {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    BlockQuote(Vec<Block>),
    Alert {
        kind: AlertKind,
        title: Option<String>,
        /// `None` = non-foldable; `Some(true)` = collapsed by default (`-`); `Some(false)` = expanded (`+`).
        foldable: Option<bool>,
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Diagram {
        dialect: DiagramDialect,
        source: String,
        content_hash: u64,
    },
    Table(Table),
    ThematicBreak,
    HtmlBlock(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertKind {
    // GitHub Alerts (also Obsidian callouts)
    Note,
    Tip,
    Important,
    Warning,
    Caution,
    // Extended Obsidian Callouts
    Abstract,
    Info,
    Todo,
    Success,
    Question,
    Failure,
    Danger,
    Bug,
    Example,
    Quote,
}

impl AlertKind {
    #[allow(dead_code)]
    pub fn from_marker(marker: &str) -> Option<Self> {
        let trimmed = marker.trim();
        let inner = trimmed.strip_prefix("[!")?.strip_suffix(']')?;
        Self::from_callout_type(inner, false)
    }

    pub fn from_callout_type(raw: &str, obsidian_callouts: bool) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "note" => Some(Self::Note),
            "tip" => Some(Self::Tip),
            "important" => Some(Self::Important),
            "warning" => Some(Self::Warning),
            "caution" => Some(Self::Caution),
            other if obsidian_callouts => match other {
                "abstract" | "summary" | "tldr" => Some(Self::Abstract),
                "info" => Some(Self::Info),
                "todo" => Some(Self::Todo),
                "hint" => Some(Self::Tip),
                "success" | "check" | "done" => Some(Self::Success),
                "question" | "help" | "faq" => Some(Self::Question),
                "attention" => Some(Self::Warning),
                "failure" | "fail" | "missing" => Some(Self::Failure),
                "danger" | "error" => Some(Self::Danger),
                "bug" => Some(Self::Bug),
                "example" => Some(Self::Example),
                "quote" | "cite" => Some(Self::Quote),
                _ => None,
            },
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
            Self::Abstract => "Abstract",
            Self::Info => "Info",
            Self::Todo => "Todo",
            Self::Success => "Success",
            Self::Question => "Question",
            Self::Failure => "Failure",
            Self::Danger => "Danger",
            Self::Bug => "Bug",
            Self::Example => "Example",
            Self::Quote => "Quote",
        }
    }
}

/// Extensible visual dialect identifier.
/// Ships with 100% pure-Rust Mermaid (`merman`), Graphviz DOT (`graphviz-pure`),
/// and LaTeX Math (`latex-rust`), plus opt-in declarative external CLI plugins.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DiagramDialect {
    Mermaid,
    GraphvizDot(String),
    LatexMath,
    Custom(String),
}

impl DiagramDialect {
    #[allow(dead_code)]
    pub fn from_fence_lang(lang: &str) -> Option<Self> {
        Self::from_fence_lang_with_options(lang, crate::dialects::DialectOptions::default())
    }

    pub fn from_fence_lang_with_options(
        lang: &str,
        opts: crate::dialects::DialectOptions,
    ) -> Option<Self> {
        let primary = lang.split_whitespace().next()?.to_ascii_lowercase();
        match primary.as_str() {
            "mermaid" | "mmd" => Some(Self::Mermaid),
            "math" | "latex" | "tex" if opts.latex_math => Some(Self::LatexMath),
            _ => {
                if opts.graphviz_dot
                    && let Some(engine) = crate::dialects::graphviz::resolve_engine(&primary)
                {
                    return Some(Self::GraphvizDot(engine.to_string()));
                }
                if opts.external_plugins
                    && let Some(plugin) =
                        crate::dialects::external::find_external_plugin(&primary, true)
                {
                    return Some(Self::Custom(plugin.name));
                }
                None
            }
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            Self::Mermaid => "mermaid".to_string(),
            Self::GraphvizDot(engine) if engine == "dot" => "graphviz dot".to_string(),
            Self::GraphvizDot(engine) => format!("graphviz ({engine})"),
            Self::LatexMath => "latex math".to_string(),
            Self::Custom(name) => name.clone(),
        }
    }

    pub fn cli_name(&self) -> &str {
        match self {
            Self::Mermaid => "mermaid",
            Self::GraphvizDot(engine) => engine.as_str(),
            Self::LatexMath => "latex",
            Self::Custom(name) => name.as_str(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ListItem {
    /// `Some(true)` for `[x]`, `Some(false)` for `[ ]`, `None` for normal bullet/number.
    pub checked: Option<bool>,
    /// Source byte range of the item (used to locate and toggle `[ ]`/`[x]` in the source).
    pub source_range: Range<usize>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    None,
    Left,
    Center,
    Right,
}

/// A rectangular merged cell region inside a table grid.
/// Unified coordinates: `row == 0` is the header row; `row >= 1` are body rows (`row - 1` into `Table::rows`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSpan {
    pub row: usize,
    pub col: usize,
    pub rowspan: usize,
    pub colspan: usize,
}

impl CellSpan {
    pub const fn end_row(self) -> usize {
        self.row + self.rowspan
    }

    pub const fn end_col(self) -> usize {
        self.col + self.colspan
    }

    pub const fn contains(self, r: usize, c: usize) -> bool {
        r >= self.row && r < self.end_row() && c >= self.col && c < self.end_col()
    }

    pub const fn is_merged(self) -> bool {
        self.rowspan > 1 || self.colspan > 1
    }
}

#[derive(Debug, Clone)]
pub struct Table {
    pub alignments: Vec<ColumnAlign>,
    pub headers: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
    /// Merged cell regions (`colspan > 1` or `rowspan > 1`). Empty for plain GFM pipe tables.
    pub spans: Vec<CellSpan>,
}

impl Table {
    pub fn has_merged_cells(&self) -> bool {
        self.spans.iter().any(|s| s.is_merged())
    }

    pub fn span_at(&self, row: usize, col: usize) -> Option<CellSpan> {
        self.spans
            .iter()
            .copied()
            .find(|s| s.is_merged() && s.row == row && s.col == col)
    }

    pub fn is_covered_non_anchor(&self, row: usize, col: usize) -> bool {
        self.spans
            .iter()
            .any(|s| s.is_merged() && s.contains(row, col) && !(s.row == row && s.col == col))
    }
}

#[derive(Debug, Clone)]
pub enum Inline {
    Text(String),
    Code(String),
    Math(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        #[allow(dead_code)]
        title: String,
        children: Vec<Inline>,
    },
    Wikilink {
        target: String,
        anchor: Option<String>,
        alias: Option<String>,
    },
    Embed {
        target: String,
        anchor: Option<String>,
        alias_or_width: Option<String>,
    },
    Tag(String),
    Image {
        url: String,
        alt: String,
    },
    FootnoteRef(String),
    SoftBreak,
    HardBreak,
}

impl Inline {
    /// Extracts plain unformatted text for outlines, search, and accessibility.
    pub fn plain_text(inlines: &[Inline]) -> String {
        let mut out = String::new();
        for inline in inlines {
            match inline {
                Inline::Text(t) | Inline::Code(t) => out.push_str(t),
                Inline::Math(tex) => {
                    out.push_str(&crate::dialects::latex::latex_to_unicode_text(tex));
                }
                Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strikethrough(c) => {
                    out.push_str(&Self::plain_text(c));
                }
                Inline::Link { children, .. } => out.push_str(&Self::plain_text(children)),
                Inline::Wikilink {
                    target,
                    anchor,
                    alias,
                } => {
                    if let Some(a) = alias {
                        out.push_str(a);
                    } else if let Some(h) = anchor {
                        if target.is_empty() {
                            out.push_str(h);
                        } else {
                            out.push_str(target);
                            out.push_str(" › ");
                            out.push_str(h);
                        }
                    } else {
                        out.push_str(target);
                    }
                }
                Inline::Embed { target, alias_or_width, .. } => {
                    out.push_str(alias_or_width.as_deref().unwrap_or(target));
                }
                Inline::Tag(tag) => {
                    out.push('#');
                    out.push_str(tag);
                }
                Inline::Image { alt, .. } => out.push_str(alt),
                Inline::FootnoteRef(label) => {
                    out.push('[');
                    out.push_str(label);
                    out.push(']');
                }
                Inline::SoftBreak => out.push(' '),
                Inline::HardBreak => out.push('\n'),
            }
        }
        out
    }
}
