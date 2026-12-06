use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{normalize_path, paths_equal};

/// A human review annotation anchored to a section / line range of a Markdown document.
/// Stored out-of-band in `<config_dir>/vmd/reviews.json` so repository `.md` files stay clean,
/// while remaining live-queryable via `vmd review`, `vmd status`, and `vmd mcp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewComment {
    pub id: u64,
    pub file: PathBuf,
    pub heading: Option<String>,
    pub heading_slug: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
    pub excerpt: String,
    pub comment: String,
    pub resolved: bool,
    pub created_epoch_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReviewStore {
    pub next_id: u64,
    pub comments: Vec<ReviewComment>,
}

impl ReviewStore {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("reviews.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::storage_path() else {
            return Self::new_empty();
        };
        Self::load_from(&path)
    }

    pub fn new_empty() -> Self {
        Self {
            next_id: 1,
            comments: Vec::new(),
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::new_empty();
        };
        let mut store: Self = serde_json::from_str(&raw).unwrap_or_else(|_| Self::new_empty());
        let max_id = store.comments.iter().map(|c| c.id).max().unwrap_or(0);
        if store.next_id <= max_id {
            store.next_id = max_id + 1;
        }
        if store.next_id == 0 {
            store.next_id = 1;
        }
        store
    }

    pub fn save(&self) {
        let _ = self.try_save();
    }

    pub fn try_save(&self) -> std::io::Result<()> {
        let path = Self::storage_path().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "could not resolve VMD config directory for reviews.json",
            )
        })?;
        self.save_to(&path)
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

    #[allow(clippy::too_many_arguments)]
    pub fn add_comment(
        &mut self,
        file: &Path,
        heading: Option<String>,
        heading_slug: Option<String>,
        start_line: usize,
        end_line: usize,
        excerpt: &str,
        comment: &str,
    ) -> ReviewComment {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id += 1;

        let trimmed_excerpt = compact_excerpt(excerpt, 160);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let item = ReviewComment {
            id,
            file: normalize_path(file),
            heading,
            heading_slug,
            start_line: start_line.max(1),
            end_line: end_line.max(start_line.max(1)),
            excerpt: trimmed_excerpt,
            comment: comment.trim().to_string(),
            resolved: false,
            created_epoch_secs: now,
        };
        self.comments.push(item.clone());
        item
    }

    pub fn resolve_comment(&mut self, id: u64, resolved: bool) -> bool {
        if let Some(item) = self.comments.iter_mut().find(|c| c.id == id) {
            item.resolved = resolved;
            true
        } else {
            false
        }
    }

    pub fn resolve_all(&mut self, file_filter: Option<&Path>) -> usize {
        let mut count = 0usize;
        for c in &mut self.comments {
            if !c.resolved && file_filter.is_none_or(|f| paths_equal(&c.file, f)) {
                c.resolved = true;
                count += 1;
            }
        }
        count
    }

    pub fn delete_comment(&mut self, id: u64) -> bool {
        let before = self.comments.len();
        self.comments.retain(|c| c.id != id);
        self.comments.len() < before
    }

    pub fn clear_resolved(&mut self, file_filter: Option<&Path>) -> usize {
        let before = self.comments.len();
        self.comments.retain(|c| {
            if !c.resolved {
                return true;
            }
            if let Some(f) = file_filter {
                !paths_equal(&c.file, f)
            } else {
                false
            }
        });
        before - self.comments.len()
    }

    pub fn comments_for_file(&self, file: &Path, include_resolved: bool) -> Vec<ReviewComment> {
        self.comments
            .iter()
            .filter(|c| (include_resolved || !c.resolved) && paths_equal(&c.file, file))
            .cloned()
            .collect()
    }

    pub fn open_comments(&self, file_filter: Option<&Path>) -> Vec<ReviewComment> {
        self.comments
            .iter()
            .filter(|c| !c.resolved && file_filter.is_none_or(|f| paths_equal(&c.file, f)))
            .cloned()
            .collect()
    }

    /// Formats open review annotations into a crisp, copy-pasteable prompt for AI coding agents.
    pub fn format_agent_prompt(&self, file_filter: Option<&Path>) -> String {
        let items = self.open_comments(file_filter);
        if items.is_empty() {
            return String::new();
        }

        let mut out = String::from(
            "Please address the following Markdown review comments anchored from VMD:\n\n",
        );
        for (idx, item) in items.iter().enumerate() {
            let line_label = if item.start_line == item.end_line {
                format!("L{}", item.start_line)
            } else {
                format!("L{}–L{}", item.start_line, item.end_line)
            };
            let section_part = item
                .heading
                .as_deref()
                .map(|h| format!(" · § {h}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}. `{}` ({}{} · Review #{})\n",
                idx + 1,
                item.file.display(),
                line_label,
                section_part,
                item.id
            ));
            if !item.excerpt.is_empty() {
                out.push_str(&format!("   > Context: \"{}\"\n", item.excerpt));
            }
            out.push_str(&format!("   **Action:** {}\n\n", item.comment));
        }
        out.trim_end().to_string()
    }
}

pub fn compact_excerpt(raw: &str, max_chars: usize) -> String {
    let single_line: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() <= max_chars {
        single_line
    } else {
        let truncated: String = single_line.chars().take(max_chars).collect();
        format!("{truncated}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_store_roundtrip_and_prompt() {
        let dir = std::env::temp_dir().join("vmd_review_store_test");
        let _ = std::fs::create_dir_all(&dir);
        let store_file = dir.join("reviews.json");
        let doc_path = dir.join("PLAN.md");

        let mut store = ReviewStore::new_empty();
        let added = store.add_comment(
            &doc_path,
            Some("Auth Flow".to_string()),
            Some("auth-flow".to_string()),
            14,
            22,
            "Refresh tokens synchronously on 401 responses.",
            "Refresh proactively 60s before expiry so requests never stall.",
        );
        assert_eq!(added.id, 1);
        store.save_to(&store_file).unwrap();

        let mut loaded = ReviewStore::load_from(&store_file);
        assert_eq!(loaded.open_comments(Some(&doc_path)).len(), 1);
        let prompt = loaded.format_agent_prompt(Some(&doc_path));
        assert!(prompt.contains("Auth Flow"));
        assert!(prompt.contains("L14–L22"));
        assert!(prompt.contains("Refresh proactively 60s before expiry"));

        assert!(loaded.resolve_comment(1, true));
        assert!(loaded.open_comments(Some(&doc_path)).is_empty());
        assert_eq!(loaded.clear_resolved(None), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
