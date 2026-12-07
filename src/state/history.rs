use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT_FILES: usize = 40;
const MAX_RECENT_FOLDERS: usize = 25;
const HISTORY_SCHEMA_VERSION: u32 = 2;

/// Persistent cache of explicitly opened top-level folders and standalone Markdown files.
/// Stored at `<config_dir>/vmd/history.json` with one-click removal from the Explorer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryCache {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub recent_files: Vec<PathBuf>,
    #[serde(default)]
    pub recent_folders: Vec<PathBuf>,
}

impl Default for HistoryCache {
    fn default() -> Self {
        Self {
            schema_version: HISTORY_SCHEMA_VERSION,
            recent_files: Vec::new(),
            recent_folders: Vec::new(),
        }
    }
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
        let mut cache: Self = serde_json::from_str(&raw).unwrap_or_default();
        if cache.schema_version < HISTORY_SCHEMA_VERSION {
            cache.migrate_to_current_schema();
            let _ = cache.save_to(path);
        }
        cache
    }

    /// One-time migration from v1 history caches that previously recorded subfolders
    /// and files navigated within opened folders.
    fn migrate_to_current_schema(&mut self) {
        let folders_snapshot = self.recent_folders.clone();
        self.recent_folders.retain(|candidate| {
            !folders_snapshot
                .iter()
                .any(|other| is_strict_descendant(candidate, other))
        });

        let kept_folders = self.recent_folders.clone();
        self.recent_files.retain(|file| {
            !kept_folders
                .iter()
                .any(|folder| is_strict_descendant(file, folder))
        });

        self.schema_version = HISTORY_SCHEMA_VERSION;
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

    /// Records a standalone opened file (does NOT add its parent folder to `recent_folders`).
    pub fn record_file(&mut self, file_path: &Path) {
        let normalized = normalize_path(file_path);
        promote_path(&mut self.recent_files, normalized, MAX_RECENT_FILES);
    }

    /// Records an explicitly opened top-level workspace folder.
    pub fn record_folder(&mut self, folder_path: &Path) {
        let normalized = normalize_path(folder_path);
        promote_path(&mut self.recent_folders, normalized, MAX_RECENT_FOLDERS);
    }

    pub fn contains_file(&self, file_path: &Path) -> bool {
        let normalized = normalize_path(file_path);
        self.recent_files
            .iter()
            .any(|p| paths_equal(p, &normalized))
    }

    /// Updates cached entries in-place after a rename without adding entries that were not cached.
    pub fn remap_path(&mut self, old_path: &Path, new_path: &Path, is_dir: bool) -> bool {
        let old_norm = normalize_path(old_path);
        let new_norm = normalize_path(new_path);
        let mut changed = false;

        if is_dir {
            for entry in &mut self.recent_folders {
                if paths_equal(entry, &old_norm) {
                    *entry = new_norm.clone();
                    changed = true;
                } else if let Some(remapped) = remap_descendant(entry, &old_norm, &new_norm) {
                    *entry = remapped;
                    changed = true;
                }
            }
            for entry in &mut self.recent_files {
                if let Some(remapped) = remap_descendant(entry, &old_norm, &new_norm) {
                    *entry = remapped;
                    changed = true;
                }
            }
        } else {
            for entry in &mut self.recent_files {
                if paths_equal(entry, &old_norm) {
                    *entry = new_norm.clone();
                    changed = true;
                }
            }
        }
        changed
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

/// Returns true when `candidate` is strictly inside `ancestor` on a path-component boundary.
pub fn is_strict_descendant(candidate: &Path, ancestor: &Path) -> bool {
    let cand_comps: Vec<_> = candidate.components().collect();
    let anc_comps: Vec<_> = ancestor.components().collect();
    if cand_comps.len() <= anc_comps.len() || anc_comps.is_empty() {
        return false;
    }
    anc_comps
        .iter()
        .zip(cand_comps.iter())
        .all(|(a, c)| component_eq(*a, *c))
}

fn remap_descendant(candidate: &Path, old_root: &Path, new_root: &Path) -> Option<PathBuf> {
    let cand_comps: Vec<_> = candidate.components().collect();
    let old_comps: Vec<_> = old_root.components().collect();
    if cand_comps.len() <= old_comps.len() || old_comps.is_empty() {
        return None;
    }
    if !old_comps
        .iter()
        .zip(cand_comps.iter())
        .all(|(a, c)| component_eq(*a, *c))
    {
        return None;
    }
    let mut out = new_root.to_path_buf();
    for comp in &cand_comps[old_comps.len()..] {
        out.push(comp.as_os_str());
    }
    Some(out)
}

fn component_eq(a: std::path::Component<'_>, b: std::path::Component<'_>) -> bool {
    #[cfg(windows)]
    {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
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
    fn standalone_files_do_not_add_parent_folders() {
        let mut cache = HistoryCache::default();
        let file = PathBuf::from(r"C:\Projects\docs\guide.md");
        cache.record_file(&file);

        assert_eq!(cache.recent_files.len(), 1);
        assert!(cache.recent_folders.is_empty());

        let folder = PathBuf::from(r"C:\Projects\vault");
        cache.record_folder(&folder);
        assert_eq!(cache.recent_folders, vec![folder.clone()]);

        assert!(cache.remove_file(&file));
        assert!(cache.recent_files.is_empty());
        assert_eq!(cache.recent_folders.len(), 1);

        assert!(cache.remove_folder(&folder));
        assert!(cache.recent_folders.is_empty());
    }

    #[test]
    fn clears_files_and_folders_independently() {
        let mut cache = HistoryCache::default();
        cache.record_file(Path::new(r"C:\Projects\a\one.md"));
        cache.record_file(Path::new(r"C:\Projects\b\two.md"));
        cache.record_folder(Path::new(r"C:\Projects\a"));
        cache.record_folder(Path::new(r"C:\Projects\b"));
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
    fn v1_migration_prunes_nested_subfolders_and_folder_files() {
        let dir = std::env::temp_dir().join("vmd_history_migration_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("history.json");

        // Legacy v1 payload (no schema_version) containing nested subfolders and navigated files
        let legacy_json = r#"{
            "recent_files": [
                "C:\\Projects\\personal-okf\\processes\\release.md",
                "C:\\Standalone\\notes.md",
                "C:\\Projects\\personal-okf-extra\\other.md"
            ],
            "recent_folders": [
                "C:\\Projects\\personal-okf\\processes",
                "C:\\Projects\\personal-okf",
                "C:\\Projects\\vmd\\docs\\okf\\data",
                "C:\\Projects\\vmd\\docs\\okf"
            ]
        }"#;
        std::fs::write(&file, legacy_json).unwrap();

        let loaded = HistoryCache::load_from(&file);
        assert_eq!(loaded.schema_version, HISTORY_SCHEMA_VERSION);
        assert_eq!(
            loaded.recent_folders,
            vec![
                PathBuf::from(r"C:\Projects\personal-okf"),
                PathBuf::from(r"C:\Projects\vmd\docs\okf"),
            ]
        );
        // Standalone file and sibling-prefix file stay; file inside personal-okf is pruned
        assert_eq!(
            loaded.recent_files,
            vec![
                PathBuf::from(r"C:\Standalone\notes.md"),
                PathBuf::from(r"C:\Projects\personal-okf-extra\other.md"),
            ]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remap_path_only_updates_existing_entries() {
        let mut cache = HistoryCache::default();
        cache.record_folder(Path::new(r"C:\Projects\vault"));
        cache.record_file(Path::new(r"C:\Standalone\old.md"));

        // Renaming an uncached file inside the vault must NOT insert it into recent_files
        assert!(!cache.remap_path(
            Path::new(r"C:\Projects\vault\sub\a.md"),
            Path::new(r"C:\Projects\vault\sub\b.md"),
            false,
        ));
        assert_eq!(cache.recent_files.len(), 1);

        // Renaming an uncached subfolder must NOT insert it into recent_folders
        assert!(!cache.remap_path(
            Path::new(r"C:\Projects\vault\sub"),
            Path::new(r"C:\Projects\vault\sub2"),
            true,
        ));
        assert_eq!(cache.recent_folders.len(), 1);

        // Renaming a cached standalone file updates it in place
        assert!(cache.remap_path(
            Path::new(r"C:\Standalone\old.md"),
            Path::new(r"C:\Standalone\new.md"),
            false,
        ));
        assert_eq!(
            cache.recent_files,
            vec![PathBuf::from(r"C:\Standalone\new.md")]
        );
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
