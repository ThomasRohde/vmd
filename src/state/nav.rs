//! Back/Forward document navigation stack (`Alt+Left` / `Alt+Right`).

use std::path::{Path, PathBuf};

use crate::state::{normalize_path, paths_equal};

const MAX_NAV_HISTORY: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavEntry {
    pub path: PathBuf,
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct NavigationHistory {
    entries: Vec<NavEntry>,
    cursor: Option<usize>,
}

impl NavigationHistory {
    pub fn push(&mut self, path: PathBuf, heading: Option<String>) {
        let norm = normalize_path(&path);
        let entry = NavEntry {
            path: norm,
            heading,
        };

        if let Some(cur) = self.cursor {
            if let Some(existing) = self.entries.get(cur)
                && paths_equal(&existing.path, &entry.path)
                && existing.heading == entry.heading
            {
                return;
            }
            // Navigating to a new destination drops forward entries (browser/Obsidian semantics).
            self.entries.truncate(cur + 1);
        }

        self.entries.push(entry);
        if self.entries.len() > MAX_NAV_HISTORY {
            let excess = self.entries.len() - MAX_NAV_HISTORY;
            self.entries.drain(0..excess);
        }
        self.cursor = Some(self.entries.len() - 1);
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor.is_some_and(|c| c > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor
            .is_some_and(|c| c + 1 < self.entries.len())
    }

    pub fn go_back(&mut self) -> Option<NavEntry> {
        let cur = self.cursor?;
        if cur == 0 {
            return None;
        }
        let next = cur - 1;
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }

    pub fn go_forward(&mut self) -> Option<NavEntry> {
        let cur = self.cursor?;
        if cur + 1 >= self.entries.len() {
            return None;
        }
        let next = cur + 1;
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }

    pub fn remap_path(&mut self, old_path: &Path, new_path: &Path, is_dir: bool) {
        for entry in &mut self.entries {
            if paths_equal(&entry.path, old_path) {
                entry.path = normalize_path(new_path);
            } else if is_dir
                && let Ok(rel) = entry.path.strip_prefix(old_path)
            {
                entry.path = normalize_path(&new_path.join(rel));
            }
        }
    }

    pub fn remove_path(&mut self, deleted_path: &Path, is_dir: bool) {
        let mut new_entries = Vec::with_capacity(self.entries.len());
        let mut new_cursor = None;
        for (idx, entry) in self.entries.drain(..).enumerate() {
            let affected = paths_equal(&entry.path, deleted_path)
                || (is_dir && entry.path.starts_with(deleted_path));
            if !affected {
                if self.cursor == Some(idx) {
                    new_cursor = Some(new_entries.len());
                }
                new_entries.push(entry);
            }
        }
        self.entries = new_entries;
        self.cursor = if self.entries.is_empty() {
            None
        } else {
            new_cursor.or_else(|| {
                self.cursor
                    .map(|c| c.min(self.entries.len().saturating_sub(1)))
            })
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigates_back_forward_and_truncates_on_branch() {
        let mut nav = NavigationHistory::default();
        assert!(!nav.can_go_back());
        assert!(!nav.can_go_forward());

        nav.push(PathBuf::from("a.md"), None);
        nav.push(PathBuf::from("b.md"), Some("Intro".into()));
        nav.push(PathBuf::from("c.md"), None);

        assert!(nav.can_go_back());
        assert!(!nav.can_go_forward());

        let back1 = nav.go_back().unwrap();
        assert_eq!(back1.path, PathBuf::from("b.md"));
        assert_eq!(back1.heading.as_deref(), Some("Intro"));
        assert!(nav.can_go_forward());

        let back2 = nav.go_back().unwrap();
        assert_eq!(back2.path, PathBuf::from("a.md"));
        assert!(!nav.can_go_back());

        let fwd = nav.go_forward().unwrap();
        assert_eq!(fwd.path, PathBuf::from("b.md"));

        // Branching to d.md drops c.md from forward stack
        nav.push(PathBuf::from("d.md"), None);
        assert!(!nav.can_go_forward());
        assert_eq!(nav.go_back().unwrap().path, PathBuf::from("b.md"));
    }

    #[test]
    fn deduplicates_consecutive_identical_pushes() {
        let mut nav = NavigationHistory::default();
        nav.push(PathBuf::from("a.md"), None);
        nav.push(PathBuf::from("a.md"), None);
        assert!(!nav.can_go_back());
    }
}
