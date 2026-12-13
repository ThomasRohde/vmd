use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ViewMode;
use crate::writing::{
    DEFAULT_LANGUAGETOOL_URL, WritingCheckConfig, WritingDialect, WritingEngine,
};

/// VS Code-style Update Mode (`update.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    /// Checks automatically in the background, downloads & verifies SHA-256 silently,
    /// and prompts "Restart to Update" on the gear badge & status bar (VS Code default).
    #[default]
    Default,
    /// Checks automatically and notifies when a release is available, waiting for click to download.
    Manual,
    /// Disables automatic background checks (manual "Check for Updates" still works).
    None,
}

impl UpdateMode {
    pub const ALL: &'static [Self] = &[Self::Default, Self::Manual, Self::None];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Auto Download",
            Self::Manual => "Notify Only",
            Self::None => "Disabled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MermaidPreset {
    #[default]
    Studio,
    Tokyo,
    Prism,
    Gruvbox,
    Paper,
    HighContrast,
}

impl MermaidPreset {
    pub const ALL: &'static [Self] = &[
        Self::Studio,
        Self::Tokyo,
        Self::Prism,
        Self::Gruvbox,
        Self::Paper,
        Self::HighContrast,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Studio => "Studio",
            Self::Tokyo => "Tokyo",
            Self::Prism => "Prism",
            Self::Gruvbox => "Gruvbox",
            Self::Paper => "Paper",
            Self::HighContrast => "High Contrast",
        }
    }

    pub fn to_merman_preset(self) -> merman::theme::BuiltinPreset {
        match self {
            Self::Studio => merman::theme::BuiltinPreset::Studio,
            Self::Tokyo => merman::theme::BuiltinPreset::Tokyo,
            Self::Prism => merman::theme::BuiltinPreset::Prism,
            Self::Gruvbox => merman::theme::BuiltinPreset::Gruvbox,
            Self::Paper => merman::theme::BuiltinPreset::Paper,
            Self::HighContrast => merman::theme::BuiltinPreset::HighContrast,
        }
    }
}

/// Built-in VMD application color themes (selectable from the Status Bar Theme Picker or Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AppTheme {
    #[default]
    DarkPlus,
    TokyoNight,
    CatppuccinMocha,
    Nord,
    OneDark,
    GruvboxDark,
    Dracula,
    LightPlus,
    GitHubLight,
    CatppuccinLatte,
    SolarizedLight,
}

impl AppTheme {
    pub const DARK: &'static [Self] = &[
        Self::DarkPlus,
        Self::TokyoNight,
        Self::CatppuccinMocha,
        Self::Nord,
        Self::OneDark,
        Self::GruvboxDark,
        Self::Dracula,
    ];

    pub const LIGHT: &'static [Self] = &[
        Self::LightPlus,
        Self::GitHubLight,
        Self::CatppuccinLatte,
        Self::SolarizedLight,
    ];

    pub const ALL: &'static [Self] = &[
        Self::DarkPlus,
        Self::TokyoNight,
        Self::CatppuccinMocha,
        Self::Nord,
        Self::OneDark,
        Self::GruvboxDark,
        Self::Dracula,
        Self::LightPlus,
        Self::GitHubLight,
        Self::CatppuccinLatte,
        Self::SolarizedLight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::DarkPlus => "Dark+",
            Self::TokyoNight => "Tokyo Night",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::Nord => "Nord",
            Self::OneDark => "One Dark Pro",
            Self::GruvboxDark => "Gruvbox Dark",
            Self::Dracula => "Dracula",
            Self::LightPlus => "Light+",
            Self::GitHubLight => "GitHub Light",
            Self::CatppuccinLatte => "Catppuccin Latte",
            Self::SolarizedLight => "Solarized Light",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(
            self,
            Self::DarkPlus
                | Self::TokyoNight
                | Self::CatppuccinMocha
                | Self::Nord
                | Self::OneDark
                | Self::GruvboxDark
                | Self::Dracula
        )
    }

    /// Returns `[editor_bg, accent, secondary_accent]` RGB hex triples for live swatch previews.
    pub const fn swatches(self) -> [u32; 3] {
        match self {
            Self::DarkPlus => [0x1e1e1e, 0x007acc, 0x4ea1f3],
            Self::TokyoNight => [0x1a1b26, 0x7aa2f7, 0xbb9af7],
            Self::CatppuccinMocha => [0x1e1e2e, 0xcba6f7, 0x89b4fa],
            Self::Nord => [0x2e3440, 0x88c0d0, 0x81a1c1],
            Self::OneDark => [0x282c34, 0x61afef, 0xc678dd],
            Self::GruvboxDark => [0x282828, 0xd79921, 0x83a598],
            Self::Dracula => [0x282a36, 0xbd93f9, 0xff79c6],
            Self::LightPlus => [0xffffff, 0x007acc, 0x0969da],
            Self::GitHubLight => [0xffffff, 0x0969da, 0x24292f],
            Self::CatppuccinLatte => [0xeff1f5, 0x8839ef, 0x1e66f5],
            Self::SolarizedLight => [0xfdf6e3, 0x268bd2, 0x2aa198],
        }
    }

    pub const fn toggle_polarity(self) -> Self {
        if self.is_dark() {
            Self::LightPlus
        } else {
            Self::DarkPlus
        }
    }
}

/// Comprehensive VS Code-style user settings persisted at `<config_dir>/vmd/settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VmdSettings {
    // Appearance
    pub dark_mode: bool,
    pub app_theme: AppTheme,
    pub viewer_font_size: u16,
    pub code_font_size: u16,
    pub reader_max_width: u16,
    pub line_height_pct: u16,
    pub show_status_bar: bool,
    pub show_breadcrumbs: bool,
    pub viewer_floating_toc: bool,
    pub zen_center_editor: bool,

    // Files & Auto-Save
    pub auto_save: bool,
    pub auto_save_delay_ms: u32,
    pub restore_session: bool,
    pub default_open_mode: ViewMode,

    // Live Sidecar & Agent Companion
    pub live_watch: bool,
    pub follow_agent: bool,
    pub show_diff_gutter: bool,
    pub single_instance: bool,
    pub always_on_top: bool,

    // Editor
    pub editor_word_wrap: bool,
    pub editor_line_numbers: bool,
    pub editor_show_whitespaces: bool,
    pub sync_split_scroll: bool,
    pub double_click_to_edit: bool,
    pub editor_paste_obsidian_embed: bool,
    pub editor_assets_folder: String,
    pub smart_paste_html: bool,

    // Spell & Grammar Checking
    pub writing_engine: WritingEngine,
    pub writing_spell_check: bool,
    pub writing_grammar_check: bool,
    pub writing_show_squigglies: bool,
    pub writing_dialect: WritingDialect,
    pub writing_languagetool_url: String,
    pub writing_languagetool_language: String,

    // Markdown & Diagrams
    pub mermaid_preset: MermaidPreset,
    pub mermaid_scale_tenths: u16,
    pub frontmatter_expanded: bool,
    pub clickable_task_lists: bool,

    // Dialects & Plugins (v0.3.0)
    pub dialect_latex_math: bool,
    pub dialect_graphviz_dot: bool,
    pub dialect_obsidian_wikilinks: bool,
    pub dialect_obsidian_callouts: bool,
    pub dialect_okf: bool,
    pub dialect_external_plugins: bool,
    pub daily_notes_folder: String,
    pub templates_folder: String,

    // Window & System
    pub esc_minimizes_to_tray: bool,
    pub global_shortcut: String,
    pub explorer_markdown_only: bool,
    pub update_mode: UpdateMode,
    pub update_include_prereleases: bool,
}

impl Default for VmdSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            app_theme: AppTheme::DarkPlus,
            viewer_font_size: 15,
            code_font_size: 13,
            reader_max_width: 880,
            line_height_pct: 165,
            show_status_bar: true,
            show_breadcrumbs: true,
            viewer_floating_toc: true,
            zen_center_editor: true,

            auto_save: true,
            auto_save_delay_ms: 800,
            restore_session: true,
            default_open_mode: ViewMode::View,

            live_watch: true,
            follow_agent: false,
            show_diff_gutter: true,
            single_instance: true,
            always_on_top: false,

            editor_word_wrap: true,
            editor_line_numbers: true,
            editor_show_whitespaces: false,
            sync_split_scroll: true,
            double_click_to_edit: true,
            editor_paste_obsidian_embed: false,
            editor_assets_folder: "assets".to_string(),
            smart_paste_html: true,
            writing_engine: WritingEngine::Harper,
            writing_spell_check: true,
            writing_grammar_check: true,
            writing_show_squigglies: true,
            writing_dialect: WritingDialect::American,
            writing_languagetool_url: DEFAULT_LANGUAGETOOL_URL.to_string(),
            writing_languagetool_language: "auto".to_string(),

            mermaid_preset: MermaidPreset::Studio,
            mermaid_scale_tenths: 20, // 2.0x HiDPI
            frontmatter_expanded: true,
            clickable_task_lists: true,

            dialect_latex_math: true,
            dialect_graphviz_dot: true,
            dialect_obsidian_wikilinks: true,
            dialect_obsidian_callouts: true,
            dialect_okf: true,
            dialect_external_plugins: false,
            daily_notes_folder: "Daily".to_string(),
            templates_folder: "Templates".to_string(),

            esc_minimizes_to_tray: true,
            global_shortcut: String::new(),
            explorer_markdown_only: true,
            update_mode: UpdateMode::Default,
            update_include_prereleases: false,
        }
    }
}

impl VmdSettings {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("settings.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::storage_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let has_explicit_theme = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("app_theme").cloned())
            .is_some();
        let mut settings: Self = serde_json::from_str(&raw).unwrap_or_default();
        if !has_explicit_theme && !settings.dark_mode {
            settings.app_theme = AppTheme::LightPlus;
        }
        settings.clamp();
        settings
    }

    pub fn save(&self) {
        if let Some(path) = Self::storage_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &json)?;
        if std::fs::rename(&tmp, path).is_err() {
            std::fs::write(path, &json)?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }

    pub fn clamp(&mut self) {
        self.dark_mode = self.app_theme.is_dark();
        self.viewer_font_size = self.viewer_font_size.clamp(12, 26);
        self.code_font_size = self.code_font_size.clamp(10, 22);
        self.reader_max_width = self.reader_max_width.clamp(600, 1600);
        self.line_height_pct = self.line_height_pct.clamp(125, 220);
        self.auto_save_delay_ms = self.auto_save_delay_ms.clamp(200, 10_000);
        self.mermaid_scale_tenths = self.mermaid_scale_tenths.clamp(10, 30);
    }

    pub fn line_height_ratio(&self) -> f32 {
        self.line_height_pct as f32 / 100.0
    }

    pub fn mermaid_scale(&self) -> f32 {
        self.mermaid_scale_tenths as f32 / 10.0
    }

    pub fn dialect_options(&self) -> crate::dialects::DialectOptions {
        crate::dialects::DialectOptions::from(self)
    }

    pub fn writing_check_config(&self) -> WritingCheckConfig {
        WritingCheckConfig {
            engine: self.writing_engine,
            spell_check: self.writing_spell_check,
            grammar_check: self.writing_grammar_check,
            dialect: self.writing_dialect,
            languagetool_url: self.writing_languagetool_url.clone(),
            languagetool_language: self.writing_languagetool_language.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_persist_roundtrip_and_clamp() {
        let dir = std::env::temp_dir().join("vmd_settings_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("settings.json");

        let mut s = VmdSettings::default();
        s.app_theme = AppTheme::TokyoNight;
        s.dark_mode = true;
        s.viewer_font_size = 18;
        s.mermaid_preset = MermaidPreset::Tokyo;
        s.auto_save_delay_ms = 1200;
        s.esc_minimizes_to_tray = false;
        s.global_shortcut = "Ctrl+Alt+V".to_string();
        s.follow_agent = true;
        s.always_on_top = true;
        s.zen_center_editor = false;
        s.save_to(&file).unwrap();

        let loaded = VmdSettings::load_from(&file);
        assert_eq!(loaded, s);

        // Legacy settings file with only `dark_mode: false` migrates cleanly to LightPlus
        // and defaults `zen_center_editor` to true.
        let legacy_file = dir.join("legacy_settings.json");
        std::fs::write(&legacy_file, r#"{"dark_mode": false}"#).unwrap();
        let migrated = VmdSettings::load_from(&legacy_file);
        assert_eq!(migrated.app_theme, AppTheme::LightPlus);
        assert!(!migrated.dark_mode);
        assert!(migrated.zen_center_editor);

        // Every built-in theme produces a valid palette matching its dark/light polarity
        for &theme in AppTheme::ALL {
            let pal = crate::ui::VmdPalette::for_theme(theme);
            assert_eq!(pal.dark, theme.is_dark());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
