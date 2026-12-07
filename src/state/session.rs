use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ViewMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SavedSidebarTab {
    #[default]
    Explorer,
    Outline,
    Search,
    TasksAndReview,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionTab {
    pub path: PathBuf,
    pub mode: ViewMode,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SavedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

/// Persistent application session stored at `<config_dir>/vmd/session.json`
/// so VMD resumes right where the user left off (open tabs, modes, active tab,
/// Explorer folder/state, theme, and window geometry).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub open_tabs: Vec<SessionTab>,
    pub active_tab_index: Option<usize>,
    pub secondary_tab_index: Option<usize>,
    pub secondary_mode: ViewMode,
    pub dual_sync_scroll: bool,
    pub workspace_root: Option<PathBuf>,
    pub sidebar_open: bool,
    pub sidebar_tab: SavedSidebarTab,
    pub markdown_only: bool,
    pub dark_mode: bool,
    pub auto_save: bool,
    pub window_bounds: Option<SavedWindowBounds>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            open_tabs: Vec::new(),
            active_tab_index: None,
            secondary_tab_index: None,
            secondary_mode: ViewMode::View,
            dual_sync_scroll: false,
            workspace_root: None,
            sidebar_open: true,
            sidebar_tab: SavedSidebarTab::Explorer,
            markdown_only: true,
            dark_mode: true,
            auto_save: true,
            window_bounds: None,
        }
    }
}

impl SessionState {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("session.json"))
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
        serde_json::from_str(&raw).unwrap_or_default()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_persists_roundtrip_to_disk() {
        let dir = std::env::temp_dir().join("vmd_session_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("session.json");

        let session = SessionState {
            open_tabs: vec![
                SessionTab {
                    path: PathBuf::from(r"C:\Docs\README.md"),
                    mode: ViewMode::View,
                },
                SessionTab {
                    path: PathBuf::from(r"C:\Docs\notes.md"),
                    mode: ViewMode::Split,
                },
            ],
            active_tab_index: Some(1),
            secondary_tab_index: Some(0),
            secondary_mode: ViewMode::Edit,
            dual_sync_scroll: true,
            workspace_root: Some(PathBuf::from(r"C:\Docs")),
            sidebar_open: false,
            sidebar_tab: SavedSidebarTab::Outline,
            markdown_only: false,
            dark_mode: false,
            auto_save: false,
            window_bounds: Some(SavedWindowBounds {
                x: 100.0,
                y: 80.0,
                width: 1400.0,
                height: 900.0,
                maximized: false,
            }),
        };

        session.save_to(&file).unwrap();
        let loaded = SessionState::load_from(&file);
        assert_eq!(loaded.open_tabs, session.open_tabs);
        assert_eq!(loaded.active_tab_index, Some(1));
        assert_eq!(loaded.secondary_tab_index, Some(0));
        assert_eq!(loaded.secondary_mode, ViewMode::Edit);
        assert!(loaded.dual_sync_scroll);
        assert_eq!(loaded.workspace_root, session.workspace_root);
        assert!(!loaded.sidebar_open);
        assert_eq!(loaded.sidebar_tab, SavedSidebarTab::Outline);
        assert!(!loaded.dark_mode);
        assert_eq!(loaded.window_bounds, session.window_bounds);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
