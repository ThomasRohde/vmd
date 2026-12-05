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
/// and interactive features (like task checkbox toggling).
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
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl AlertKind {
    pub fn from_marker(marker: &str) -> Option<Self> {
        match marker.trim().to_ascii_uppercase().as_str() {
            "[!NOTE]" => Some(Self::Note),
            "[!TIP]" => Some(Self::Tip),
            "[!IMPORTANT]" => Some(Self::Important),
            "[!WARNING]" => Some(Self::Warning),
            "[!CAUTION]" => Some(Self::Caution),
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
        }
    }
}

/// Extensible diagram dialect identifier.
/// Phase 1 ships with pure-Rust Mermaid (`merman`), while keeping the AST and
/// renderer registry open for future dialects (Graphviz DOT, D2, PlantUML, Svgbob, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DiagramDialect {
    Mermaid,
    // Extensible hook for future dialects without breaking AST shape:
    #[allow(dead_code)]
    Custom(String),
}

impl DiagramDialect {
    pub fn from_fence_lang(lang: &str) -> Option<Self> {
        let primary = lang.split_whitespace().next()?.to_ascii_lowercase();
        match primary.as_str() {
            "mermaid" | "mmd" => Some(Self::Mermaid),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            Self::Mermaid => "mermaid",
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

#[derive(Debug, Clone)]
pub struct Table {
    pub alignments: Vec<ColumnAlign>,
    pub headers: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

#[derive(Debug, Clone)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        #[allow(dead_code)]
        title: String,
        children: Vec<Inline>,
    },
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
                Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strikethrough(c) => {
                    out.push_str(&Self::plain_text(c));
                }
                Inline::Link { children, .. } => out.push_str(&Self::plain_text(children)),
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
