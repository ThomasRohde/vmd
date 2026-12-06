use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT_FILES: usize = 40;
const MAX_RECENT_FOLDERS: usize = 25;

/// Persistent cache of previously opened Markdown files and parent folders.
/// Stored at `<config_dir>/vmd/history.json` with one-click removal from the Explorer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryCache {
    pub recent_files: Vec<PathBuf>,
    pub recent_folders: Vec<PathBuf>,
}

impl HistoryCache {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("history.json"))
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
            // On Windows rename may fail if target exists across volumes/locks; fall back to direct write.
            std::fs::write(path, &json)?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }

    /// Records an opened file and automatically caches its parent folder as well.
    pub fn record_file(&mut self, file_path: &Path) {
        let normalized = normalize_path(file_path);
        promote_path(&mut self.recent_files, normalized.clone(), MAX_RECENT_FILES);
        if let Some(parent) = normalized.parent()
            && !parent.as_os_str().is_empty()
        {
            promote_path(
                &mut self.recent_folders,
                parent.to_path_buf(),
                MAX_RECENT_FOLDERS,
            );
        }
    }

    /// Records an opened workspace/parent folder.
    pub fn record_folder(&mut self, folder_path: &Path) {
        let normalized = normalize_path(folder_path);
        promote_path(&mut self.recent_folders, normalized, MAX_RECENT_FOLDERS);
    }

    pub fn remove_file(&mut self, file_path: &Path) -> bool {
        let before = self.recent_files.len();
        self.recent_files
            .retain(|p| !paths_equal(p, file_path));
        self.recent_files.len() != before
    }

    pub fn remove_folder(&mut self, folder_path: &Path) -> bool {
        let before = self.recent_folders.len();
        self.recent_folders
            .retain(|p| !paths_equal(p, folder_path));
        self.recent_folders.len() != before
    }

    pub fn clear_files(&mut self) -> usize {
        let count = self.recent_files.len();
        self.recent_files.clear();
        count
    }

    pub fn clear_folders(&mut self) -> usize {
        let count = self.recent_folders.len();
        self.recent_folders.clear();
        count
    }
}

fn promote_path(list: &mut Vec<PathBuf>, path: PathBuf, max_len: usize) {
    list.retain(|existing| !paths_equal(existing, &path));
    list.insert(0, path);
    if list.len() > max_len {
        list.truncate(max_len);
    }
}

pub fn normalize_path(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim_prefix(canonical)
}

#[cfg(windows)]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_and_removes_files_and_parent_folders() {
        let mut cache = HistoryCache::default();
        let file = PathBuf::from(r"C:\Projects\docs\guide.md");
        cache.record_file(&file);

        assert_eq!(cache.recent_files.len(), 1);
        assert_eq!(cache.recent_folders.len(), 1);
        assert_eq!(cache.recent_folders[0], PathBuf::from(r"C:\Projects\docs"));

        assert!(cache.remove_file(&file));
        assert!(cache.recent_files.is_empty());
        assert_eq!(cache.recent_folders.len(), 1);

        assert!(cache.remove_folder(Path::new(r"C:\Projects\docs")));
        assert!(cache.recent_folders.is_empty());
    }

    #[test]
    fn clears_files_and_folders_independently() {
        let mut cache = HistoryCache::default();
        cache.record_file(Path::new(r"C:\Projects\a\one.md"));
        cache.record_file(Path::new(r"C:\Projects\b\two.md"));
        assert_eq!(cache.recent_files.len(), 2);
        assert_eq!(cache.recent_folders.len(), 2);

        assert_eq!(cache.clear_files(), 2);
        assert!(cache.recent_files.is_empty());
        assert_eq!(cache.recent_folders.len(), 2);

        assert_eq!(cache.clear_folders(), 2);
        assert!(cache.recent_folders.is_empty());
        assert_eq!(cache.clear_folders(), 0);
    }

    #[test]
    fn persists_roundtrip_to_disk() {
        let dir = std::env::temp_dir().join("vmd_history_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("history.json");

        let mut cache = HistoryCache::default();
        cache.record_folder(Path::new(r"C:\Docs"));
        cache.save_to(&file).unwrap();

        let loaded = HistoryCache::load_from(&file);
        assert_eq!(loaded.recent_folders, cache.recent_folders);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
