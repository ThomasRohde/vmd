use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Flat visible row in the Explorer tree for fast virtual/direct rendering.
#[derive(Debug, Clone)]
pub struct ExplorerRow {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_markdown: bool,
    pub depth: usize,
    pub expanded: bool,
}

/// Lazy file-system explorer rooted at a single active folder.
/// Directories are scanned on demand (only when the Explorer is opened and a folder is expanded),
/// guaranteeing 0 ms file-system traversal overhead on single-file cold open.
#[derive(Debug, Default)]
pub struct ExplorerTree {
    pub root: Option<PathBuf>,
    pub markdown_only: bool,
    expanded: HashSet<PathBuf>,
    children_cache: HashMap<PathBuf, Vec<DirEntryInfo>>,
    loaded: bool,
}

#[derive(Debug, Clone)]
struct DirEntryInfo {
    path: PathBuf,
    name: String,
    is_dir: bool,
    is_markdown: bool,
}

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "target",
    "node_modules",
    ".next",
    ".nuxt",
    "dist",
    "build",
    ".venv",
    "__pycache__",
    ".idea",
    ".vs",
];

impl ExplorerTree {
    pub fn new_lazy(root: Option<PathBuf>) -> Self {
        Self {
            root,
            markdown_only: true,
            expanded: HashSet::new(),
            children_cache: HashMap::new(),
            loaded: false,
        }
    }

    pub fn set_root(&mut self, root: PathBuf, load_now: bool) {
        self.root = Some(root);
        self.expanded.clear();
        self.children_cache.clear();
        self.loaded = false;
        if load_now {
            self.ensure_loaded();
        }
    }

    pub fn root_name(&self) -> Option<String> {
        self.root.as_ref().map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string())
        })
    }

    /// Ensures the root folder's immediate children are scanned (idempotent).
    pub fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        if let Some(root) = self.root.clone() {
            let entries = scan_directory(&root);
            self.children_cache.insert(root.clone(), entries);
            self.expanded.insert(root);
            self.loaded = true;
        }
    }

    pub fn refresh(&mut self) {
        self.children_cache.clear();
        self.loaded = false;
        if let Some(root) = self.root.clone() {
            let entries = scan_directory(&root);
            self.children_cache.insert(root.clone(), entries);
            self.expanded.insert(root);
            let expanded_dirs: Vec<PathBuf> = self.expanded.iter().cloned().collect();
            for dir in expanded_dirs {
                if !self.children_cache.contains_key(&dir) {
                    self.children_cache.insert(dir.clone(), scan_directory(&dir));
                }
            }
            self.loaded = true;
        }
    }

    pub fn toggle_dir(&mut self, dir: &Path) {
        if self.expanded.contains(dir) {
            self.expanded.remove(dir);
        } else {
            if !self.children_cache.contains_key(dir) {
                self.children_cache
                    .insert(dir.to_path_buf(), scan_directory(dir));
            }
            self.expanded.insert(dir.to_path_buf());
        }
    }

    /// Expands all ancestor folders from `root` down to `file_path` so the active file is visible.
    pub fn reveal_path(&mut self, file_path: &Path) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.ensure_loaded();
        if let Ok(rel) = file_path.strip_prefix(&root) {
            let mut cursor = root;
            for component in rel.components() {
                cursor = cursor.join(component);
                if cursor.is_dir() {
                    if !self.children_cache.contains_key(&cursor) {
                        self.children_cache
                            .insert(cursor.clone(), scan_directory(&cursor));
                    }
                    self.expanded.insert(cursor.clone());
                }
            }
        }
    }

    pub fn visible_rows(&self) -> Vec<ExplorerRow> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        if !self.loaded {
            return Vec::new();
        }
        let mut rows = Vec::new();
        self.collect_rows(root, 0, &mut rows);
        rows
    }

    fn collect_rows(&self, dir: &Path, depth: usize, rows: &mut Vec<ExplorerRow>) {
        let Some(entries) = self.children_cache.get(dir) else {
            return;
        };
        for entry in entries {
            if self.markdown_only && !entry.is_dir && !entry.is_markdown {
                continue;
            }
            let expanded = entry.is_dir && self.expanded.contains(&entry.path);
            rows.push(ExplorerRow {
                path: entry.path.clone(),
                name: entry.name.clone(),
                is_dir: entry.is_dir,
                is_markdown: entry.is_markdown,
                depth,
                expanded,
            });
            if expanded {
                self.collect_rows(&entry.path, depth + 1, rows);
            }
        }
    }
}

pub fn is_markdown_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd"
    )
}

fn scan_directory(dir: &Path) -> Vec<DirEntryInfo> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let is_dir = file_type.is_dir();
        if is_dir && IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let is_markdown = !is_dir && is_markdown_path(&path);
        entries.push(DirEntryInfo {
            path,
            name,
            is_dir,
            is_markdown,
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    entries
}
