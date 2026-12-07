use gpui_kit::{Hsla, rgb, rgba};

use crate::markdown::AlertKind;
use crate::state::AppTheme;

/// Full application color tokens for VMD surfaces across all built-in themes.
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
    pub fn for_theme(theme: AppTheme) -> Self {
        match theme {
            AppTheme::DarkPlus => Self::dark(),
            AppTheme::TokyoNight => Self::tokyo_night(),
            AppTheme::CatppuccinMocha => Self::catppuccin_mocha(),
            AppTheme::Nord => Self::nord(),
            AppTheme::OneDark => Self::one_dark(),
            AppTheme::GruvboxDark => Self::gruvbox_dark(),
            AppTheme::Dracula => Self::dracula(),
            AppTheme::LightPlus => Self::light(),
            AppTheme::GitHubLight => Self::github_light(),
            AppTheme::CatppuccinLatte => Self::catppuccin_latte(),
            AppTheme::SolarizedLight => Self::solarized_light(),
        }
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

    /// Deep indigo Tokyo Night palette.
    pub fn tokyo_night() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x16161e).into(),
            editor_bg: rgb(0x1a1b26).into(),
            sidebar_bg: rgb(0x16161e).into(),
            activity_bar_bg: rgb(0x16161e).into(),
            activity_bar_fg: rgb(0x565f89).into(),
            activity_bar_active: rgb(0xc0caf5).into(),
            tab_bar_bg: rgb(0x16161e).into(),
            tab_inactive_bg: rgb(0x16161e).into(),
            tab_active_bg: rgb(0x1a1b26).into(),
            border: rgb(0x292e42).into(),
            border_subtle: rgb(0x222638).into(),
            fg: rgb(0xc0caf5).into(),
            fg_muted: rgb(0x787c99).into(),
            fg_heading: rgb(0xe0e8ff).into(),
            accent: rgb(0x7aa2f7).into(),
            accent_soft: rgba(0x7aa2f728).into(),
            hover_bg: rgba(0x7aa2f716).into(),
            selection_bg: rgb(0x283457).into(),
            code_bg: rgb(0x13141c).into(),
            code_header_bg: rgb(0x1f2335).into(),
            inline_code_bg: rgb(0x24283b).into(),
            inline_code_fg: rgb(0xff9e64).into(),
            blockquote_bg: rgba(0x7aa2f70e).into(),
            table_header_bg: rgb(0x1f2335).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x7dcfff).into(),
            status_bar_bg: rgb(0x292e42).into(),
            status_bar_fg: rgb(0xc0caf5).into(),
            dirty_dot: rgb(0xe0af68).into(),
            danger: rgb(0xf7768e).into(),
            success: rgb(0x9ece6a).into(),
            warning: rgb(0xe0af68).into(),
            review_accent: rgb(0xbb9af7).into(),
            review_bg: rgba(0xbb9af71c).into(),
            diagram_bg: rgb(0x16161e).into(),
        }
    }

    /// Catppuccin Mocha palette.
    pub fn catppuccin_mocha() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x181825).into(),
            editor_bg: rgb(0x1e1e2e).into(),
            sidebar_bg: rgb(0x181825).into(),
            activity_bar_bg: rgb(0x11111b).into(),
            activity_bar_fg: rgb(0x6c7086).into(),
            activity_bar_active: rgb(0xcdd6f4).into(),
            tab_bar_bg: rgb(0x181825).into(),
            tab_inactive_bg: rgb(0x181825).into(),
            tab_active_bg: rgb(0x1e1e2e).into(),
            border: rgb(0x313244).into(),
            border_subtle: rgb(0x262637).into(),
            fg: rgb(0xcdd6f4).into(),
            fg_muted: rgb(0x9399b2).into(),
            fg_heading: rgb(0xf5e0dc).into(),
            accent: rgb(0xcba6f7).into(),
            accent_soft: rgba(0xcba6f728).into(),
            hover_bg: rgba(0xcdd6f412).into(),
            selection_bg: rgb(0x45475a).into(),
            code_bg: rgb(0x181825).into(),
            code_header_bg: rgb(0x242436).into(),
            inline_code_bg: rgb(0x313244).into(),
            inline_code_fg: rgb(0xfab387).into(),
            blockquote_bg: rgba(0xcba6f70c).into(),
            table_header_bg: rgb(0x242436).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x89b4fa).into(),
            status_bar_bg: rgb(0x313244).into(),
            status_bar_fg: rgb(0xcdd6f4).into(),
            dirty_dot: rgb(0xf9e2af).into(),
            danger: rgb(0xf38ba8).into(),
            success: rgb(0xa6e3a1).into(),
            warning: rgb(0xf9e2af).into(),
            review_accent: rgb(0xf5c2e7).into(),
            review_bg: rgba(0xf5c2e71a).into(),
            diagram_bg: rgb(0x181825).into(),
        }
    }

    /// Arctic Nord palette.
    pub fn nord() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x272c36).into(),
            editor_bg: rgb(0x2e3440).into(),
            sidebar_bg: rgb(0x272c36).into(),
            activity_bar_bg: rgb(0x242933).into(),
            activity_bar_fg: rgb(0x7b88a1).into(),
            activity_bar_active: rgb(0xeceff4).into(),
            tab_bar_bg: rgb(0x272c36).into(),
            tab_inactive_bg: rgb(0x272c36).into(),
            tab_active_bg: rgb(0x2e3440).into(),
            border: rgb(0x434c5e).into(),
            border_subtle: rgb(0x3b4252).into(),
            fg: rgb(0xd8dee9).into(),
            fg_muted: rgb(0x8892a4).into(),
            fg_heading: rgb(0xeceff4).into(),
            accent: rgb(0x5e81ac).into(),
            accent_soft: rgba(0x88c0d028).into(),
            hover_bg: rgba(0x88c0d014).into(),
            selection_bg: rgb(0x434c5e).into(),
            code_bg: rgb(0x272c36).into(),
            code_header_bg: rgb(0x3b4252).into(),
            inline_code_bg: rgb(0x3b4252).into(),
            inline_code_fg: rgb(0xd08770).into(),
            blockquote_bg: rgba(0x88c0d00e).into(),
            table_header_bg: rgb(0x3b4252).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x88c0d0).into(),
            status_bar_bg: rgb(0x3b4252).into(),
            status_bar_fg: rgb(0xeceff4).into(),
            dirty_dot: rgb(0xebcb8b).into(),
            danger: rgb(0xbf616a).into(),
            success: rgb(0xa3be8c).into(),
            warning: rgb(0xebcb8b).into(),
            review_accent: rgb(0xb48ead).into(),
            review_bg: rgba(0xb48ead1c).into(),
            diagram_bg: rgb(0x272c36).into(),
        }
    }

    /// One Dark Pro palette.
    pub fn one_dark() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x21252b).into(),
            editor_bg: rgb(0x282c34).into(),
            sidebar_bg: rgb(0x21252b).into(),
            activity_bar_bg: rgb(0x21252b).into(),
            activity_bar_fg: rgb(0x6b717d).into(),
            activity_bar_active: rgb(0xabb2bf).into(),
            tab_bar_bg: rgb(0x21252b).into(),
            tab_inactive_bg: rgb(0x21252b).into(),
            tab_active_bg: rgb(0x282c34).into(),
            border: rgb(0x3e4451).into(),
            border_subtle: rgb(0x323844).into(),
            fg: rgb(0xabb2bf).into(),
            fg_muted: rgb(0x7f848e).into(),
            fg_heading: rgb(0xe6edf3).into(),
            accent: rgb(0x528bff).into(),
            accent_soft: rgba(0x61afef26).into(),
            hover_bg: rgba(0xffffff10).into(),
            selection_bg: rgb(0x3e4451).into(),
            code_bg: rgb(0x21252b).into(),
            code_header_bg: rgb(0x2c313c).into(),
            inline_code_bg: rgb(0x353b45).into(),
            inline_code_fg: rgb(0xd19a66).into(),
            blockquote_bg: rgba(0xffffff06).into(),
            table_header_bg: rgb(0x2c313c).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x61afef).into(),
            status_bar_bg: rgb(0x21252b).into(),
            status_bar_fg: rgb(0xabb2bf).into(),
            dirty_dot: rgb(0xe5c07b).into(),
            danger: rgb(0xe06c75).into(),
            success: rgb(0x98c379).into(),
            warning: rgb(0xe5c07b).into(),
            review_accent: rgb(0xc678dd).into(),
            review_bg: rgba(0xc678dd1a).into(),
            diagram_bg: rgb(0x21252b).into(),
        }
    }

    /// Warm Gruvbox Dark palette.
    pub fn gruvbox_dark() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x1d2021).into(),
            editor_bg: rgb(0x282828).into(),
            sidebar_bg: rgb(0x1d2021).into(),
            activity_bar_bg: rgb(0x1d2021).into(),
            activity_bar_fg: rgb(0x928374).into(),
            activity_bar_active: rgb(0xfbf1c7).into(),
            tab_bar_bg: rgb(0x1d2021).into(),
            tab_inactive_bg: rgb(0x242424).into(),
            tab_active_bg: rgb(0x282828).into(),
            border: rgb(0x504945).into(),
            border_subtle: rgb(0x3c3836).into(),
            fg: rgb(0xebdbb2).into(),
            fg_muted: rgb(0xa89984).into(),
            fg_heading: rgb(0xfbf1c7).into(),
            accent: rgb(0xd79921).into(),
            accent_soft: rgba(0xd799212a).into(),
            hover_bg: rgba(0xebdbb212).into(),
            selection_bg: rgb(0x504945).into(),
            code_bg: rgb(0x1d2021).into(),
            code_header_bg: rgb(0x32302f).into(),
            inline_code_bg: rgb(0x3c3836).into(),
            inline_code_fg: rgb(0xfe8019).into(),
            blockquote_bg: rgba(0xd7992110).into(),
            table_header_bg: rgb(0x32302f).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x83a598).into(),
            status_bar_bg: rgb(0x3c3836).into(),
            status_bar_fg: rgb(0xfbf1c7).into(),
            dirty_dot: rgb(0xfabd2f).into(),
            danger: rgb(0xfb4934).into(),
            success: rgb(0xb8bb26).into(),
            warning: rgb(0xfabd2f).into(),
            review_accent: rgb(0xd3869b).into(),
            review_bg: rgba(0xd3869b1c).into(),
            diagram_bg: rgb(0x1d2021).into(),
        }
    }

    /// Dracula twilight palette.
    pub fn dracula() -> Self {
        Self {
            dark: true,
            title_bar_bg: rgb(0x21222c).into(),
            editor_bg: rgb(0x282a36).into(),
            sidebar_bg: rgb(0x21222c).into(),
            activity_bar_bg: rgb(0x191a21).into(),
            activity_bar_fg: rgb(0x6272a4).into(),
            activity_bar_active: rgb(0xf8f8f2).into(),
            tab_bar_bg: rgb(0x21222c).into(),
            tab_inactive_bg: rgb(0x21222c).into(),
            tab_active_bg: rgb(0x282a36).into(),
            border: rgb(0x44475a).into(),
            border_subtle: rgb(0x343746).into(),
            fg: rgb(0xf8f8f2).into(),
            fg_muted: rgb(0x95a1c8).into(),
            fg_heading: rgb(0xffffff).into(),
            accent: rgb(0xbd93f9).into(),
            accent_soft: rgba(0xbd93f92a).into(),
            hover_bg: rgba(0xf8f8f212).into(),
            selection_bg: rgb(0x44475a).into(),
            code_bg: rgb(0x21222c).into(),
            code_header_bg: rgb(0x343746).into(),
            inline_code_bg: rgb(0x44475a).into(),
            inline_code_fg: rgb(0xffb86c).into(),
            blockquote_bg: rgba(0xbd93f910).into(),
            table_header_bg: rgb(0x343746).into(),
            table_stripe_bg: rgba(0xffffff05).into(),
            link: rgb(0x8be9fd).into(),
            status_bar_bg: rgb(0x44475a).into(),
            status_bar_fg: rgb(0xf8f8f2).into(),
            dirty_dot: rgb(0xf1fa8c).into(),
            danger: rgb(0xff5555).into(),
            success: rgb(0x50fa7b).into(),
            warning: rgb(0xf1fa8c).into(),
            review_accent: rgb(0xff79c6).into(),
            review_bg: rgba(0xff79c61c).into(),
            diagram_bg: rgb(0x21222c).into(),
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

    /// Crisp GitHub Light palette.
    pub fn github_light() -> Self {
        Self {
            dark: false,
            title_bar_bg: rgb(0xf6f8fa).into(),
            editor_bg: rgb(0xffffff).into(),
            sidebar_bg: rgb(0xf6f8fa).into(),
            activity_bar_bg: rgb(0xf0f2f5).into(),
            activity_bar_fg: rgb(0x656d76).into(),
            activity_bar_active: rgb(0x1f2328).into(),
            tab_bar_bg: rgb(0xf6f8fa).into(),
            tab_inactive_bg: rgb(0xf6f8fa).into(),
            tab_active_bg: rgb(0xffffff).into(),
            border: rgb(0xd0d7de).into(),
            border_subtle: rgb(0xe6ebf1).into(),
            fg: rgb(0x1f2328).into(),
            fg_muted: rgb(0x656d76).into(),
            fg_heading: rgb(0x1f2328).into(),
            accent: rgb(0x0969da).into(),
            accent_soft: rgba(0x0969da1c).into(),
            hover_bg: rgba(0x1f23280c).into(),
            selection_bg: rgb(0xddf4ff).into(),
            code_bg: rgb(0xf6f8fa).into(),
            code_header_bg: rgb(0xeff2f5).into(),
            inline_code_bg: rgb(0xeff1f3).into(),
            inline_code_fg: rgb(0x953800).into(),
            blockquote_bg: rgb(0xf6f8fa).into(),
            table_header_bg: rgb(0xf6f8fa).into(),
            table_stripe_bg: rgb(0xfafbfc).into(),
            link: rgb(0x0969da).into(),
            status_bar_bg: rgb(0x24292f).into(),
            status_bar_fg: rgb(0xffffff).into(),
            dirty_dot: rgb(0xbf8700).into(),
            danger: rgb(0xcf222e).into(),
            success: rgb(0x1a7f37).into(),
            warning: rgb(0x9a6700).into(),
            review_accent: rgb(0x8250df).into(),
            review_bg: rgba(0x8250df12).into(),
            diagram_bg: rgb(0xf6f8fa).into(),
        }
    }

    /// Catppuccin Latte soft daylight palette.
    pub fn catppuccin_latte() -> Self {
        Self {
            dark: false,
            title_bar_bg: rgb(0xe6e9ef).into(),
            editor_bg: rgb(0xeff1f5).into(),
            sidebar_bg: rgb(0xe6e9ef).into(),
            activity_bar_bg: rgb(0xdce0e8).into(),
            activity_bar_fg: rgb(0x6c6f85).into(),
            activity_bar_active: rgb(0x4c4f69).into(),
            tab_bar_bg: rgb(0xe6e9ef).into(),
            tab_inactive_bg: rgb(0xe6e9ef).into(),
            tab_active_bg: rgb(0xeff1f5).into(),
            border: rgb(0xccd0da).into(),
            border_subtle: rgb(0xdce0e8).into(),
            fg: rgb(0x4c4f69).into(),
            fg_muted: rgb(0x6c6f85).into(),
            fg_heading: rgb(0x303446).into(),
            accent: rgb(0x8839ef).into(),
            accent_soft: rgba(0x8839ef1e).into(),
            hover_bg: rgba(0x4c4f690f).into(),
            selection_bg: rgb(0xd9d2f2).into(),
            code_bg: rgb(0xe6e9ef).into(),
            code_header_bg: rgb(0xdce0e8).into(),
            inline_code_bg: rgb(0xdce0e8).into(),
            inline_code_fg: rgb(0xfe640b).into(),
            blockquote_bg: rgb(0xe6e9ef).into(),
            table_header_bg: rgb(0xdce0e8).into(),
            table_stripe_bg: rgb(0xeaecef).into(),
            link: rgb(0x1e66f5).into(),
            status_bar_bg: rgb(0x8839ef).into(),
            status_bar_fg: rgb(0xffffff).into(),
            dirty_dot: rgb(0xdf8e1d).into(),
            danger: rgb(0xd20f39).into(),
            success: rgb(0x40a02b).into(),
            warning: rgb(0xdf8e1d).into(),
            review_accent: rgb(0xea76cb).into(),
            review_bg: rgba(0x8839ef14).into(),
            diagram_bg: rgb(0xe6e9ef).into(),
        }
    }

    /// Warm parchment Solarized Light palette.
    pub fn solarized_light() -> Self {
        Self {
            dark: false,
            title_bar_bg: rgb(0xeee8d5).into(),
            editor_bg: rgb(0xfdf6e3).into(),
            sidebar_bg: rgb(0xeee8d5).into(),
            activity_bar_bg: rgb(0xe5dec9).into(),
            activity_bar_fg: rgb(0x657b83).into(),
            activity_bar_active: rgb(0x073642).into(),
            tab_bar_bg: rgb(0xeee8d5).into(),
            tab_inactive_bg: rgb(0xeee8d5).into(),
            tab_active_bg: rgb(0xfdf6e3).into(),
            border: rgb(0xd9d2be).into(),
            border_subtle: rgb(0xe6dfc9).into(),
            fg: rgb(0x586e75).into(),
            fg_muted: rgb(0x839496).into(),
            fg_heading: rgb(0x073642).into(),
            accent: rgb(0x268bd2).into(),
            accent_soft: rgba(0x268bd220).into(),
            hover_bg: rgba(0x0736420d).into(),
            selection_bg: rgb(0xd8e8f2).into(),
            code_bg: rgb(0xeee8d5).into(),
            code_header_bg: rgb(0xe5dec9).into(),
            inline_code_bg: rgb(0xeee8d5).into(),
            inline_code_fg: rgb(0xcb4b16).into(),
            blockquote_bg: rgb(0xf5eedb).into(),
            table_header_bg: rgb(0xeee8d5).into(),
            table_stripe_bg: rgb(0xf7f0dd).into(),
            link: rgb(0x268bd2).into(),
            status_bar_bg: rgb(0x268bd2).into(),
            status_bar_fg: rgb(0xfdf6e3).into(),
            dirty_dot: rgb(0xb58900).into(),
            danger: rgb(0xdc322f).into(),
            success: rgb(0x859900).into(),
            warning: rgb(0xb58900).into(),
            review_accent: rgb(0x6c71c4).into(),
            review_bg: rgba(0x6c71c416).into(),
            diagram_bg: rgb(0xf5eedb).into(),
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
