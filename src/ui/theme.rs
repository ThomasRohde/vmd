use gpui_kit::{Hsla, rgb, rgba};

use crate::markdown::AlertKind;

/// VS Code Dark+ / Light+ inspired color tokens for VMD surfaces.
#[derive(Debug, Clone, Copy)]
pub struct VmdPalette {
    pub dark: bool,
    pub title_bar_bg: Hsla,
    pub editor_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub activity_bar_bg: Hsla,
    pub activity_bar_fg: Hsla,
    pub activity_bar_active: Hsla,
    pub tab_bar_bg: Hsla,
    pub tab_inactive_bg: Hsla,
    pub tab_active_bg: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub fg: Hsla,
    pub fg_muted: Hsla,
    pub fg_heading: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub hover_bg: Hsla,
    pub selection_bg: Hsla,
    pub code_bg: Hsla,
    pub code_header_bg: Hsla,
    pub inline_code_bg: Hsla,
    pub inline_code_fg: Hsla,
    pub blockquote_bg: Hsla,
    pub table_header_bg: Hsla,
    pub table_stripe_bg: Hsla,
    pub link: Hsla,
    pub status_bar_bg: Hsla,
    pub status_bar_fg: Hsla,
    pub dirty_dot: Hsla,
    pub danger: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub review_accent: Hsla,
    pub review_bg: Hsla,
    pub diagram_bg: Hsla,
}

impl VmdPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    /// Authentic VS Code Dark+ inspired palette.
    pub fn dark() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x323233).into(),
            editor_bg: rgb(0x1e1e1e).into(),
            sidebar_bg: rgb(0x252526).into(),
            activity_bar_bg: rgb(0x333333).into(),
            activity_bar_fg: rgb(0x858585).into(),
            activity_bar_active: rgb(0xffffff).into(),
            tab_bar_bg: rgb(0x252526).into(),
            tab_inactive_bg: rgb(0x2d2d2d).into(),
            tab_active_bg: rgb(0x1e1e1e).into(),
            border: rgb(0x3c3c3c).into(),
            border_subtle: rgb(0x2e2e30).into(),
            fg: rgb(0xd4d4d4).into(),
            fg_muted: rgb(0x8c8c8c).into(),
            fg_heading: rgb(0xf3f3f3).into(),
            accent: rgb(0x007acc).into(),
            accent_soft: rgba(0x007acc33).into(),
            hover_bg: rgba(0xffffff10).into(),
            selection_bg: rgb(0x094771).into(),
            code_bg: rgb(0x181818).into(),
            code_header_bg: rgb(0x252526).into(),
            inline_code_bg: rgb(0x2d2d30).into(),
            inline_code_fg: rgb(0xce9178).into(),
            blockquote_bg: rgba(0xffffff06).into(),
            table_header_bg: rgb(0x252526).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x4ea1f3).into(),
            status_bar_bg: rgb(0x007acc).into(),
            status_bar_fg: rgb(0xffffff).into(),
            dirty_dot: rgb(0xe2c08d).into(),
            danger: rgb(0xf14c4c).into(),
            success: rgb(0x3fb950).into(),
            warning: rgb(0xd29922).into(),
            review_accent: rgb(0xa371f7).into(),
            review_bg: rgba(0xa371f718).into(),
            diagram_bg: rgb(0x1b1d22).into(),
        }
    }

    /// Authentic VS Code Light+ inspired palette.
    pub fn light() -> Self {
        Self {
            dark: false,
            title_bar_bg: rgb(0xdddddd).into(),
            editor_bg: rgb(0xffffff).into(),
            sidebar_bg: rgb(0xf3f3f3).into(),
            activity_bar_bg: rgb(0xececec).into(),
            activity_bar_fg: rgb(0x636c76).into(),
            activity_bar_active: rgb(0x0d1117).into(),
            tab_bar_bg: rgb(0xededed).into(),
            tab_inactive_bg: rgb(0xececec).into(),
            tab_active_bg: rgb(0xffffff).into(),
            border: rgb(0xdadada).into(),
            border_subtle: rgb(0xe8e8e8).into(),
            fg: rgb(0x1f2328).into(),
            fg_muted: rgb(0x636c76).into(),
            fg_heading: rgb(0x0d1117).into(),
            accent: rgb(0x007acc).into(),
            accent_soft: rgba(0x007acc1e).into(),
            hover_bg: rgba(0x0000000c).into(),
            selection_bg: rgb(0xd6ebff).into(),
            code_bg: rgb(0xf6f8fa).into(),
            code_header_bg: rgb(0xedf0f3).into(),
            inline_code_bg: rgb(0xeff1f3).into(),
            inline_code_fg: rgb(0x953800).into(),
            blockquote_bg: rgb(0xf6f8fa).into(),
            table_header_bg: rgb(0xf3f4f6).into(),
            table_stripe_bg: rgb(0xf9fafb).into(),
            link: rgb(0x0969da).into(),
            status_bar_bg: rgb(0x007acc).into(),
            status_bar_fg: rgb(0xffffff).into(),
            dirty_dot: rgb(0xb07219).into(),
            danger: rgb(0xcf222e).into(),
            success: rgb(0x1a7f37).into(),
            warning: rgb(0x9a6700).into(),
            review_accent: rgb(0x8250df).into(),
            review_bg: rgba(0x8250df12).into(),
            diagram_bg: rgb(0xfafbfc).into(),
        }
    }

    /// Returns `(accent_color, soft_background)` for GitHub Alerts & Obsidian Callouts.
    pub fn alert_colors(&self, kind: AlertKind) -> (Hsla, Hsla) {
        if self.dark {
            match kind {
                AlertKind::Note | AlertKind::Info | AlertKind::Todo => {
                    (rgb(0x4493f8).into(), rgba(0x4493f818).into())
                }
                AlertKind::Abstract => (rgb(0x38bdf8).into(), rgba(0x38bdf818).into()),
                AlertKind::Tip | AlertKind::Success => {
                    (rgb(0x3fb950).into(), rgba(0x3fb95018).into())
                }
                AlertKind::Important | AlertKind::Example => {
                    (rgb(0xab7df8).into(), rgba(0xab7df818).into())
                }
                AlertKind::Warning | AlertKind::Question => {
                    (rgb(0xd29922).into(), rgba(0xd299221a).into())
                }
                AlertKind::Caution | AlertKind::Failure | AlertKind::Danger | AlertKind::Bug => {
                    (rgb(0xf85149).into(), rgba(0xf851491a).into())
                }
                AlertKind::Quote => (rgb(0x9ca3af).into(), rgba(0x9ca3af16).into()),
            }
        } else {
            match kind {
                AlertKind::Note | AlertKind::Info | AlertKind::Todo => {
                    (rgb(0x0969da).into(), rgba(0x0969da12).into())
                }
                AlertKind::Abstract => (rgb(0x0284c7).into(), rgba(0x0284c712).into()),
                AlertKind::Tip | AlertKind::Success => {
                    (rgb(0x1a7f37).into(), rgba(0x1a7f3712).into())
                }
                AlertKind::Important | AlertKind::Example => {
                    (rgb(0x8250df).into(), rgba(0x8250df12).into())
                }
                AlertKind::Warning | AlertKind::Question => {
                    (rgb(0x9a6700).into(), rgba(0x9a670014).into())
                }
                AlertKind::Caution | AlertKind::Failure | AlertKind::Danger | AlertKind::Bug => {
                    (rgb(0xcf222e).into(), rgba(0xcf222e12).into())
                }
                AlertKind::Quote => (rgb(0x6b7280).into(), rgba(0x6b728012).into()),
            }
        }
    }
}
