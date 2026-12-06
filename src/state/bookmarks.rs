//! Persistent Bookmarks (starred notes) stored at `<config_dir>/vmd/bookmarks.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::state::{normalize_path, paths_equal};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookmarkStore {
    pub paths: Vec<PathBuf>,
}

impl BookmarkStore {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("bookmarks.json"))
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

    pub fn is_bookmarked(&self, path: &Path) -> bool {
        self.paths.iter().any(|p| paths_equal(p, path))
    }

    /// Toggles bookmark state for `path`. Returns `true` if now bookmarked, `false` if removed.
    pub fn toggle(&mut self, path: &Path) -> bool {
        let norm = normalize_path(path);
        if self.remove(&norm) {
            false
        } else {
            self.paths.insert(0, norm);
            true
        }
    }

    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.paths.len();
        self.paths.retain(|p| !paths_equal(p, path));
        self.paths.len() != before
    }

    pub fn clear(&mut self) -> usize {
        let count = self.paths.len();
        self.paths.clear();
        count
    }

    pub fn remap_path(&mut self, old_path: &Path, new_path: &Path, is_dir: bool) {
        for p in &mut self.paths {
            if paths_equal(p, old_path) {
                *p = normalize_path(new_path);
            } else if is_dir
                && let Ok(rel) = p.strip_prefix(old_path)
            {
                *p = normalize_path(&new_path.join(rel));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_clear_and_roundtrip_bookmarks() {
        let mut store = BookmarkStore::default();
        let p = PathBuf::from(r"C:\Vault\Index.md");
        assert!(!store.is_bookmarked(&p));
        assert!(store.toggle(&p));
        assert!(store.is_bookmarked(&p));
        assert!(!store.toggle(&p));
        assert!(!store.is_bookmarked(&p));

        store.toggle(&p);
        assert_eq!(store.clear(), 1);
        assert!(store.paths.is_empty());
    }
}
