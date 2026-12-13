//! Pure-Rust live embedded OKF / Vault query engine (` ```vmd-query ` / ` ```okf-query `)
//! and Vault & OKF Health Dashboard analyzer with 1-click repair actions.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::dialects::okf::{
    OkfFileRole, OkfStatus, OkfTrustTier, classify_okf_file_role, concept_id_from_rel,
    detect_okf_bundle, parse_okf_frontmatter,
};
use crate::markdown::{Inline, parse_markdown};
use crate::state::normalize_path;
use crate::workspace::{
    build_markdown_graph, collect_workspace_markdown_files, mutate_frontmatter,
};

/// Indexed metadata record for one Markdown note in the workspace / OKF bundle.
#[derive(Debug, Clone)]
pub struct VaultNoteRecord {
    pub path: PathBuf,
    pub rel_path: String,
    pub title: String,
    pub concept_id: Option<String>,
    pub concept_type: Option<String>,
    pub status: String,
    pub trust: String,
    pub is_stale: bool,
    pub stale_after: Option<String>,
    pub updated: Option<String>,
    pub tags: Vec<String>,
    pub indexed: bool,
    pub inbound_links: usize,
    pub outbound_links: usize,
    pub role: OkfFileRole,
    pub fields: BTreeMap<String, String>,
}

impl VaultNoteRecord {
    /// Returns the display string for any built-in or arbitrary YAML frontmatter column.
    pub fn column_value(&self, col: &str) -> String {
        match col.to_ascii_lowercase().as_str() {
            "title" | "name" => self.title.clone(),
            "file" | "path" => self.rel_path.clone(),
            "id" | "concept_id" => self
                .concept_id
                .clone()
                .unwrap_or_else(|| format!("/{}", self.rel_path.trim_end_matches(".md"))),
            "type" | "concept_type" => self.concept_type.clone().unwrap_or_default(),
            "status" => self.status.clone(),
            "trust" | "trust_tier" | "verified" => self.trust.clone(),
            "stale" => {
                if self.is_stale {
                    "stale".to_string()
                } else {
                    "fresh".to_string()
                }
            }
            "stale_after" => self.stale_after.clone().unwrap_or_default(),
            "updated" | "timestamp" => self.updated.clone().unwrap_or_default(),
            "tags" => self
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" "),
            "indexed" => if self.indexed { "yes" } else { "no" }.to_string(),
            "inbound" | "backlinks" => self.inbound_links.to_string(),
            "outbound" | "links" => self.outbound_links.to_string(),
            other => self
                .fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(other))
                .map(|(_, v)| v.clone())
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StaleNoteIssue {
    pub path: PathBuf,
    pub rel_path: String,
    pub title: String,
    pub stale_after: String,
    #[allow(dead_code)]
    pub concept_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BrokenLinkIssue {
    pub source_path: PathBuf,
    pub source_rel: String,
    pub target_raw: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct OrphanNoteIssue {
    pub path: PathBuf,
    pub rel_path: String,
    pub title: String,
    #[allow(dead_code)]
    pub concept_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UnindexedConceptIssue {
    pub path: PathBuf,
    pub rel_path: String,
    pub title: String,
    pub concept_type: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VaultHealthReport {
    pub total_notes: usize,
    pub stale_notes: Vec<StaleNoteIssue>,
    pub broken_links: Vec<BrokenLinkIssue>,
    pub orphan_pages: Vec<OrphanNoteIssue>,
    pub unindexed_concepts: Vec<UnindexedConceptIssue>,
}

impl VaultHealthReport {
    pub fn total_issues(&self) -> usize {
        self.stale_notes.len()
            + self.broken_links.len()
            + self.orphan_pages.len()
            + self.unindexed_concepts.len()
    }

    /// Returns a 0–100 health score rewarding zero broken links, fresh notes, and full index coverage.
    pub fn health_score(&self) -> u32 {
        if self.total_notes == 0 {
            return 100;
        }
        let weighted_penalty = self.broken_links.len() * 6
            + self.stale_notes.len() * 4
            + self.unindexed_concepts.len() * 3
            + self.orphan_pages.len() * 2;
        let denom = (self.total_notes * 6).max(12);
        let pct = 100usize.saturating_sub((weighted_penalty * 100) / denom);
        pct.min(100) as u32
    }
}

/// Cached in-memory workspace query index + health report refreshed off-thread.
#[derive(Debug, Clone)]
pub struct VaultQueryIndex {
    pub root: PathBuf,
    pub is_okf_bundle: bool,
    pub records: Vec<VaultNoteRecord>,
    pub health: VaultHealthReport,
}

/// Parsed declarative query from a fenced ```` ```vmd-query ```` or ```` ```okf-query ```` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultQuerySpec {
    pub title: Option<String>,
    pub types: Vec<String>,
    pub statuses: Vec<String>,
    pub trusts: Vec<String>,
    pub tags: Vec<String>,
    pub stale: Option<bool>,
    pub unindexed: Option<bool>,
    pub folder: Option<String>,
    pub search: Option<String>,
    pub where_clauses: Vec<(String, String)>,
    pub columns: Vec<String>,
    pub sort_by: String,
    pub sort_asc: bool,
    pub limit: Option<usize>,
}

impl Default for VaultQuerySpec {
    fn default() -> Self {
        Self {
            title: None,
            types: Vec::new(),
            statuses: Vec::new(),
            trusts: Vec::new(),
            tags: Vec::new(),
            stale: None,
            unindexed: None,
            folder: None,
            search: None,
            where_clauses: Vec::new(),
            columns: vec![
                "title".to_string(),
                "type".to_string(),
                "status".to_string(),
                "trust".to_string(),
                "updated".to_string(),
            ],
            sort_by: "title".to_string(),
            sort_asc: true,
            limit: None,
        }
    }
}

impl VaultQuerySpec {
    /// Human-readable active filter badges for the live query table header.
    pub fn active_filter_badges(&self) -> Vec<String> {
        let mut badges = Vec::new();
        if !self.types.is_empty() {
            badges.push(format!("type: {}", self.types.join(", ")));
        }
        if !self.statuses.is_empty() {
            badges.push(format!("status: {}", self.statuses.join(", ")));
        }
        if !self.trusts.is_empty() {
            badges.push(format!("trust: {}", self.trusts.join(", ")));
        }
        if !self.tags.is_empty() {
            badges.push(format!(
                "tag: {}",
                self.tags
                    .iter()
                    .map(|t| format!("#{t}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(s) = self.stale {
            badges.push(format!("stale: {s}"));
        }
        if let Some(u) = self.unindexed {
            badges.push(format!("unindexed: {u}"));
        }
        if let Some(f) = &self.folder {
            badges.push(format!("folder: {f}"));
        }
        if let Some(q) = &self.search {
            badges.push(format!("search: {q}"));
        }
        for (k, v) in &self.where_clauses {
            badges.push(format!("{k}={v}"));
        }
        badges
    }
}

/// Evaluated live query table ready for GPU rendering or Markdown export.
#[derive(Debug, Clone)]
pub struct VaultQueryResult {
    pub spec: VaultQuerySpec,
    pub rows: Vec<VaultNoteRecord>,
    pub total_matched: usize,
    pub total_indexed: usize,
}

fn split_csv_values(raw: &str) -> Vec<String> {
    raw.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split([',', ';'])
        .map(|s| {
            s.trim()
                .trim_matches(['"', '\''])
                .trim_start_matches('#')
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_bool_opt(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" | "only" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

/// Parses a declarative `vmd-query` / `okf-query` fenced block into a `VaultQuerySpec`.
pub fn parse_vault_query(source: &str) -> VaultQuerySpec {
    let mut spec = VaultQuerySpec::default();
    let mut custom_columns = false;

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((key_raw, val_raw)) = line.split_once(':') else {
            continue;
        };
        let key = key_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim().trim_matches(['"', '\'']);
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "title" | "heading" => spec.title = Some(val.to_string()),
            "type" | "types" => spec.types.extend(split_csv_values(val)),
            "status" | "statuses" => spec.statuses.extend(split_csv_values(val)),
            "trust" | "trust_tier" | "verified" => spec.trusts.extend(split_csv_values(val)),
            "tag" | "tags" => spec.tags.extend(split_csv_values(val)),
            "stale" | "stale_only" => spec.stale = parse_bool_opt(val),
            "unindexed" | "unindexed_only" => spec.unindexed = parse_bool_opt(val),
            "folder" | "path" | "in" => {
                spec.folder = Some(
                    val.replace('\\', "/")
                        .trim_matches('/')
                        .to_ascii_lowercase(),
                );
            }
            "search" | "query" | "q" => spec.search = Some(val.to_string()),
            "where" | "filter" => {
                if let Some((fk, fv)) = val.split_once('=') {
                    let fk = fk.trim().to_string();
                    let fv = fv.trim().trim_matches(['"', '\'']).to_string();
                    if !fk.is_empty() && !fv.is_empty() {
                        spec.where_clauses.push((fk, fv));
                    }
                }
            }
            "columns" | "cols" | "select" => {
                let cols = split_csv_values(val);
                if !cols.is_empty() {
                    spec.columns = cols;
                    custom_columns = true;
                }
            }
            "sort" | "sort_by" | "order_by" => {
                let parts: Vec<&str> = val.split_whitespace().collect();
                if let Some(&first) = parts.first() {
                    if let Some(stripped) = first.strip_prefix('-') {
                        spec.sort_by = stripped.to_ascii_lowercase();
                        spec.sort_asc = false;
                    } else if let Some(stripped) = first.strip_prefix('+') {
                        spec.sort_by = stripped.to_ascii_lowercase();
                        spec.sort_asc = true;
                    } else {
                        spec.sort_by = first.to_ascii_lowercase();
                        if let Some(&dir) = parts.get(1) {
                            spec.sort_asc = !dir.eq_ignore_ascii_case("desc");
                        }
                    }
                }
            }
            "order" | "dir" | "direction" => {
                spec.sort_asc = !val.eq_ignore_ascii_case("desc");
            }
            "limit" | "top" => {
                if let Ok(n) = val.parse::<usize>()
                    && n > 0
                {
                    spec.limit = Some(n);
                }
            }
            _ => {}
        }
    }

    // If user filtered on stale=true without overriding columns, surface `stale_after` right away!
    if !custom_columns && spec.stale == Some(true) {
        spec.columns = vec![
            "title".to_string(),
            "type".to_string(),
            "stale_after".to_string(),
            "trust".to_string(),
            "status".to_string(),
        ];
    }

    spec
}

fn extract_inline_tags_from_markdown(raw: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut in_fence = false;
    let mut lines = raw.lines().enumerate().peekable();
    // Skip YAML frontmatter
    if let Some((_, first)) = lines.peek()
        && first.trim() == "---"
    {
        lines.next();
        for (_, l) in lines.by_ref() {
            if l.trim() == "---" || l.trim() == "..." {
                break;
            }
        }
    }
    for (_, line) in lines {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'#' {
                let prev_ok = i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'(';
                let start = i + 1;
                if prev_ok && start < bytes.len() && bytes[start].is_ascii_alphabetic() {
                    let mut end = start;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || matches!(bytes[end], b'_' | b'-' | b'/'))
                    {
                        end += 1;
                    }
                    let tag = line[start..end].trim_end_matches('/');
                    if !tag.is_empty() {
                        tags.push(tag.to_string());
                    }
                    i = end;
                    continue;
                }
            }
            i += 1;
        }
    }
    tags
}

/// Scans the workspace or OKF bundle once to build the in-memory `VaultQueryIndex` + `VaultHealthReport`.
pub fn build_vault_query_index(root: &Path, okf_enabled: bool) -> VaultQueryIndex {
    let norm_root = normalize_path(root);
    let okf_bundle = if okf_enabled {
        detect_okf_bundle(&norm_root)
    } else {
        None
    };
    let is_okf_bundle = okf_bundle.is_some();
    let files = collect_workspace_markdown_files(&norm_root);
    let graph = build_markdown_graph(&norm_root);

    let mut inbound_counts: HashMap<String, usize> = HashMap::new();
    let mut outbound_counts: HashMap<String, usize> = HashMap::new();
    let mut indexed_targets: HashSet<String> = HashSet::new();
    let mut broken_links: Vec<BrokenLinkIssue> = Vec::new();

    for edge in &graph.edges {
        *outbound_counts.entry(edge.from.clone()).or_insert(0) += 1;
        if edge.broken {
            let source_path = normalize_path(&norm_root.join(edge.from.replace('/', std::path::MAIN_SEPARATOR_STR)));
            broken_links.push(BrokenLinkIssue {
                source_path,
                source_rel: edge.from.clone(),
                target_raw: edge.to.clone(),
                line: edge.line,
            });
        } else {
            *inbound_counts.entry(edge.to.clone()).or_insert(0) += 1;
            let from_low = edge.from.to_ascii_lowercase();
            if from_low == "index.md" || from_low.ends_with("/index.md") || from_low == "readme.md" {
                indexed_targets.insert(edge.to.to_ascii_lowercase());
            }
        }
    }

    let orphan_set: HashSet<String> = graph
        .orphan_files
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();

    let mut records: Vec<VaultNoteRecord> = Vec::with_capacity(files.len());
    let mut stale_notes: Vec<StaleNoteIssue> = Vec::new();
    let mut orphan_pages: Vec<OrphanNoteIssue> = Vec::new();
    let mut unindexed_concepts: Vec<UnindexedConceptIssue> = Vec::new();

    for abs_path in files {
        let Ok(raw) = std::fs::read_to_string(&abs_path) else {
            continue;
        };
        let norm_abs = normalize_path(&abs_path);
        let rel_path = norm_abs
            .strip_prefix(&norm_root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| {
                norm_abs
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
        let rel_low = rel_path.to_ascii_lowercase();
        let parsed = parse_markdown(&raw);

        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        if let Some(fm) = &parsed.frontmatter {
            for (k, v) in &fm.entries {
                fields.insert(k.clone(), v.clone());
            }
        }

        let okf_meta = parsed
            .frontmatter
            .as_ref()
            .map(parse_okf_frontmatter)
            .unwrap_or_default();
        let role = classify_okf_file_role(&rel_path, Some(&okf_meta));

        let fallback_stem = norm_abs
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_path.clone());
        let first_heading = parsed.headings.first().map(|h| h.text.clone());
        let title = okf_meta
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or(first_heading)
            .unwrap_or(fallback_stem);

        let mut tags_set: HashSet<String> = HashSet::new();
        let mut tags: Vec<String> = Vec::new();
        for t in &okf_meta.tags {
            let clean = t.trim().trim_start_matches('#').to_string();
            if !clean.is_empty() && tags_set.insert(clean.to_ascii_lowercase()) {
                tags.push(clean);
            }
        }
        for t in extract_inline_tags_from_markdown(&raw) {
            let clean = t.trim().trim_start_matches('#').to_string();
            if !clean.is_empty() && tags_set.insert(clean.to_ascii_lowercase()) {
                tags.push(clean);
            }
        }

        let updated = okf_meta.timestamp.clone().or_else(|| {
            fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("updated") || k.eq_ignore_ascii_case("date"))
                .map(|(_, v)| v.clone())
        });

        let status = if okf_meta.status_explicit || okf_meta.is_okf_concept() {
            okf_meta.status.as_str().to_string()
        } else {
            fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("status"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };

        let trust = if okf_meta.trust_tier != OkfTrustTier::Unspecified {
            okf_meta.trust_tier.as_str().to_string()
        } else {
            fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("trust") || k.eq_ignore_ascii_case("verified"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };

        let indexed = indexed_targets.contains(&rel_low)
            || matches!(
                role,
                OkfFileRole::RootIndex | OkfFileRole::AreaIndex | OkfFileRole::Log | OkfFileRole::AgentDoc
            );

        let inbound_links = inbound_counts.get(&rel_path).copied().unwrap_or(0);
        let outbound_links = outbound_counts.get(&rel_path).copied().unwrap_or(0);
        let concept_id = if okf_meta.is_okf_concept() {
            Some(format!("/{}", concept_id_from_rel(&rel_path)))
        } else {
            None
        };

        if okf_meta.is_stale
            && let Some(sa) = okf_meta.stale_after.clone()
        {
            stale_notes.push(StaleNoteIssue {
                path: norm_abs.clone(),
                rel_path: rel_path.clone(),
                title: title.clone(),
                stale_after: sa,
                concept_type: okf_meta.concept_type.clone(),
            });
        }

        let is_root_meta_doc = matches!(
            rel_low.as_str(),
            "index.md" | "readme.md" | "agents.md" | "claude.md" | "log.md" | "changelog.md"
        );
        if orphan_set.contains(&rel_low) && !is_root_meta_doc {
            orphan_pages.push(OrphanNoteIssue {
                path: norm_abs.clone(),
                rel_path: rel_path.clone(),
                title: title.clone(),
                concept_type: okf_meta.concept_type.clone(),
            });
        }

        if is_okf_bundle && okf_meta.is_okf_concept() && !indexed {
            unindexed_concepts.push(UnindexedConceptIssue {
                path: norm_abs.clone(),
                rel_path: rel_path.clone(),
                title: title.clone(),
                concept_type: okf_meta.concept_type.clone(),
            });
        }

        records.push(VaultNoteRecord {
            path: norm_abs,
            rel_path,
            title,
            concept_id,
            concept_type: okf_meta.concept_type,
            status,
            trust,
            is_stale: okf_meta.is_stale,
            stale_after: okf_meta.stale_after,
            updated,
            tags,
            indexed,
            inbound_links,
            outbound_links,
            role,
            fields,
        });
    }

    stale_notes.sort_by(|a, b| a.stale_after.cmp(&b.stale_after));
    broken_links.sort_by(|a, b| a.source_rel.cmp(&b.source_rel).then(a.line.cmp(&b.line)));
    orphan_pages.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    unindexed_concepts.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let health = VaultHealthReport {
        total_notes: records.len(),
        stale_notes,
        broken_links,
        orphan_pages,
        unindexed_concepts,
    };

    VaultQueryIndex {
        root: norm_root,
        is_okf_bundle,
        records,
        health,
    }
}

fn parse_sort_number(s: &str) -> Option<f64> {
    let cleaned = s.trim().replace([',', '_'], "");
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

/// Evaluates `spec` against `index` and returns sorted, filtered rows ready for display.
pub fn execute_vault_query(spec: &VaultQuerySpec, index: &VaultQueryIndex) -> VaultQueryResult {
    let mut matched: Vec<VaultNoteRecord> = index
        .records
        .iter()
        .filter(|rec| {
            // Skip root/area catalog hubs when querying specifically by concept type or status/trust/stale
            let is_concept_filter = !spec.types.is_empty()
                || !spec.trusts.is_empty()
                || spec.stale.is_some()
                || spec.unindexed.is_some();
            if is_concept_filter
                && matches!(
                    rec.role,
                    OkfFileRole::RootIndex | OkfFileRole::AreaIndex | OkfFileRole::Log
                )
            {
                return false;
            }

            if !spec.types.is_empty() {
                let Some(ct) = rec.concept_type.as_deref() else {
                    return false;
                };
                if !spec.types.iter().any(|t| ct.eq_ignore_ascii_case(t)) {
                    return false;
                }
            }

            if !spec.statuses.is_empty()
                && !spec
                    .statuses
                    .iter()
                    .any(|s| rec.status.eq_ignore_ascii_case(s))
            {
                return false;
            }

            if !spec.trusts.is_empty() {
                let rec_low = rec.trust.to_ascii_lowercase();
                let ok = spec.trusts.iter().any(|wanted| {
                    let w = wanted.to_ascii_lowercase();
                    rec_low == w
                        || (w == "human" && rec_low == "human-reviewed")
                        || (w == "machine" && rec_low == "machine-confirmed")
                        || (w == "ai" && rec_low == "unverified")
                });
                if !ok {
                    return false;
                }
            }

            if !spec.tags.is_empty() {
                let ok = spec.tags.iter().any(|wanted| {
                    let w = wanted.to_ascii_lowercase();
                    rec.tags.iter().any(|t| {
                        let tl = t.to_ascii_lowercase();
                        tl == w || tl.starts_with(&format!("{w}/"))
                    })
                });
                if !ok {
                    return false;
                }
            }

            if let Some(want_stale) = spec.stale
                && rec.is_stale != want_stale
            {
                return false;
            }

            if let Some(want_unindexed) = spec.unindexed {
                let is_unindexed = !rec.indexed;
                if is_unindexed != want_unindexed {
                    return false;
                }
            }

            if let Some(folder) = &spec.folder {
                let rel_low = rec.rel_path.to_ascii_lowercase();
                if !rel_low.starts_with(&format!("{folder}/")) && rel_low != *folder {
                    return false;
                }
            }

            if let Some(q) = &spec.search {
                let ql = q.to_ascii_lowercase();
                let hit = rec.title.to_ascii_lowercase().contains(&ql)
                    || rec.rel_path.to_ascii_lowercase().contains(&ql)
                    || rec
                        .concept_type
                        .as_deref()
                        .is_some_and(|t| t.to_ascii_lowercase().contains(&ql))
                    || rec
                        .tags
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(&ql));
                if !hit {
                    return false;
                }
            }

            for (fk, fv) in &spec.where_clauses {
                let actual = rec.column_value(fk);
                if !actual.to_ascii_lowercase().contains(&fv.to_ascii_lowercase()) {
                    return false;
                }
            }

            true
        })
        .cloned()
        .collect();

    let sort_col = spec.sort_by.clone();
    let asc = spec.sort_asc;
    matched.sort_by(|a, b| {
        let va = a.column_value(&sort_col);
        let vb = b.column_value(&sort_col);
        let ord = match (parse_sort_number(&va), parse_sort_number(&vb)) {
            (Some(na), Some(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
            _ => va.to_ascii_lowercase().cmp(&vb.to_ascii_lowercase()),
        };
        let primary = if asc { ord } else { ord.reverse() };
        primary.then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
    });

    let total_matched = matched.len();
    if let Some(limit) = spec.limit {
        matched.truncate(limit);
    }

    VaultQueryResult {
        spec: spec.clone(),
        rows: matched,
        total_matched,
        total_indexed: index.records.len(),
    }
}

/// Converts an evaluated `VaultQueryResult` into a cleanly aligned static GFM Markdown table.
pub fn query_result_to_markdown(result: &VaultQueryResult, is_okf: bool) -> String {
    let cols = &result.spec.columns;
    if cols.is_empty() {
        return String::new();
    }
    let esc = |s: &str| s.replace('|', "\\|").replace(['\r', '\n'], " ");
    let mut raw = String::new();
    raw.push('|');
    for col in cols {
        raw.push_str(&format!(" {} |", column_display_header(col)));
    }
    raw.push('\n');
    raw.push('|');
    for _ in cols {
        raw.push_str(" --- |");
    }
    raw.push('\n');
    for rec in &result.rows {
        raw.push('|');
        for col in cols {
            let cell = if col.eq_ignore_ascii_case("title") || col.eq_ignore_ascii_case("name") {
                let link_target = if is_okf {
                    format!("/{}", rec.rel_path)
                } else {
                    rec.rel_path.clone()
                };
                format!("[{}]({})", esc(&rec.title), link_target)
            } else {
                esc(&rec.column_value(col))
            };
            raw.push_str(&format!(" {cell} |"));
        }
        raw.push('\n');
    }
    crate::editor_tools::format_gfm_table_at_cursor(&raw, 0)
        .map(|(f, _, _)| f)
        .unwrap_or(raw)
}

pub fn column_display_header(col: &str) -> String {
    match col.to_ascii_lowercase().as_str() {
        "title" => "Title".to_string(),
        "type" | "concept_type" => "Type".to_string(),
        "status" => "Status".to_string(),
        "trust" | "trust_tier" => "Trust".to_string(),
        "stale" => "Freshness".to_string(),
        "stale_after" => "Stale After".to_string(),
        "updated" | "timestamp" => "Updated".to_string(),
        "tags" => "Tags".to_string(),
        "path" | "file" => "Path".to_string(),
        "id" | "concept_id" => "ID".to_string(),
        "inbound" | "backlinks" => "Backlinks".to_string(),
        "outbound" | "links" => "Links".to_string(),
        "indexed" => "Indexed".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        }
    }
}

// ============================================================================
// 1-Click Vault & OKF Health Repair Actions
// ============================================================================

fn iso_date_offset_days(days_from_today: i64) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + days_from_today * 86_400;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

/// 1-click repair for stale notes: sets `stale_after` to `today + extra_days` and updates `timestamp`.
pub fn repair_touch_stale_note(path: &Path, extra_days: i64) -> Result<String, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Read failed: {e}"))?;
    let today = iso_date_offset_days(0);
    let next_stale = iso_date_offset_days(extra_days.max(1));
    let mut sets = vec![("stale_after".to_string(), next_stale.clone())];
    if raw.contains("\ntimestamp:") || raw.starts_with("---\ntimestamp:") || raw.contains("\r\ntimestamp:") {
        sets.push(("timestamp".to_string(), today));
    } else {
        sets.push(("updated".to_string(), today));
    }
    let (updated, _) = mutate_frontmatter(&raw, &sets, &[]);
    std::fs::write(path, updated).map_err(|e| format!("Write failed: {e}"))?;
    Ok(next_stale)
}

/// 1-click repair for broken links: creates the missing target Markdown note safely inside `root`.
pub fn repair_create_missing_note(
    root: &Path,
    is_okf: bool,
    source_path: &Path,
    target_raw: &str,
) -> Result<PathBuf, String> {
    let norm_root = normalize_path(root);
    let clean_target = target_raw
        .split('#')
        .next()
        .unwrap_or(target_raw)
        .trim();
    if clean_target.is_empty()
        || clean_target.starts_with("http://")
        || clean_target.starts_with("https://")
    {
        return Err("Cannot create external or anchor-only link target".to_string());
    }

    let mut candidate = if let Some(stripped) = clean_target.strip_prefix('/') {
        norm_root.join(stripped.replace('/', std::path::MAIN_SEPARATOR_STR))
    } else {
        let base_dir = source_path.parent().unwrap_or(norm_root.as_path());
        base_dir.join(clean_target.replace('/', std::path::MAIN_SEPARATOR_STR))
    };

    if candidate.extension().is_none() {
        candidate.set_extension("md");
    }

    let normalized = normalize_path(&candidate);
    if !normalized.starts_with(&norm_root) {
        return Err("Refusing to create file outside workspace root".to_string());
    }
    if normalized.exists() {
        return Ok(normalized);
    }

    if let Some(parent) = normalized.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
    }

    let stem = normalized
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "New Note".to_string());
    let title: String = stem
        .split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), ch.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let today = iso_date_offset_days(0);
    let content = if is_okf {
        format!(
            "---\ntype: concept\ntitle: {title}\nstatus: {}\ntimestamp: {today}\n---\n\n# {title}\n\n",
            OkfStatus::Draft.as_str()
        )
    } else {
        format!("# {title}\n\n")
    };

    std::fs::write(&normalized, content).map_err(|e| format!("Write failed: {e}"))?;
    Ok(normalized)
}

/// 1-click repair for unindexed OKF concepts or orphan pages: links the note cleanly in `index.md` (or `README.md`).
pub fn repair_add_to_index(
    root: &Path,
    is_okf: bool,
    note_path: &Path,
    title: &str,
) -> Result<PathBuf, String> {
    let norm_root = normalize_path(root);
    let norm_note = normalize_path(note_path);
    let rel = norm_note
        .strip_prefix(&norm_root)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .map_err(|_| "Note is outside workspace root".to_string())?;

    let index_path = if is_okf || norm_root.join("index.md").is_file() {
        norm_root.join("index.md")
    } else if norm_root.join("README.md").is_file() {
        norm_root.join("README.md")
    } else {
        norm_root.join("index.md")
    };

    let link_target = if is_okf {
        format!("/{rel}")
    } else {
        rel.clone()
    };
    let entry_line = format!("- [{title}]({link_target})");

    let mut existing = std::fs::read_to_string(&index_path).unwrap_or_else(|_| {
        if is_okf {
            "# Knowledge Index\n\n".to_string()
        } else {
            "# Workspace Index\n\n".to_string()
        }
    });
    if existing.contains(&format!("({link_target})")) || existing.contains(&format!("({rel})")) {
        return Ok(index_path);
    }

    let nl = if existing.contains("\r\n") { "\r\n" } else { "\n" };
    if !existing.is_empty() && !existing.ends_with('\n') {
        existing.push_str(nl);
    }
    existing.push_str(&entry_line);
    existing.push_str(nl);
    std::fs::write(&index_path, existing).map_err(|e| format!("Write index failed: {e}"))?;
    Ok(index_path)
}

/// Small helper so viewer badges reuse plain text formatting cleanly.
#[allow(dead_code)]
pub fn inline_plain(inlines: &[Inline]) -> String {
    Inline::plain_text(inlines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_declarative_vmd_query_dsl() {
        let q = "\
title: Active Architecture Docs
type: system, architecture
status: stable
trust: human-reviewed
tag: #rendering, gpu
stale: false
folder: systems/
where: owner=thomas
columns: title, type, owner, updated
sort: updated desc
limit: 10
";
        let spec = parse_vault_query(q);
        assert_eq!(spec.title.as_deref(), Some("Active Architecture Docs"));
        assert_eq!(spec.types, vec!["system", "architecture"]);
        assert_eq!(spec.statuses, vec!["stable"]);
        assert_eq!(spec.trusts, vec!["human-reviewed"]);
        assert_eq!(spec.tags, vec!["rendering", "gpu"]);
        assert_eq!(spec.stale, Some(false));
        assert_eq!(spec.folder.as_deref(), Some("systems"));
        assert_eq!(spec.where_clauses, vec![("owner".into(), "thomas".into())]);
        assert_eq!(spec.columns, vec!["title", "type", "owner", "updated"]);
        assert_eq!(spec.sort_by, "updated");
        assert!(!spec.sort_asc);
        assert_eq!(spec.limit, Some(10));
    }

    #[test]
    fn builds_index_executes_queries_and_runs_health_repairs() {
        let dir = std::env::temp_dir().join(format!(
            "vmd_query_health_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("systems")).unwrap();

        std::fs::write(
            dir.join("index.md"),
            "# Bundle Index\n\n- [Renderer](/systems/renderer.md)\n- [Missing](/systems/ghost.md)\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("systems/renderer.md"),
            "---\ntype: system\ntitle: GPU Renderer\nstatus: stable\nstale_after: 2020-01-01\ntimestamp: 2020-01-01\nverified:\n  - by: human:thomas\ntags: [gpu/metal, rendering]\n---\n\n# GPU Renderer\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("systems/orphan.md"),
            "---\ntype: architecture\ntitle: Orphan Design\nstatus: draft\ntags: [architecture]\n---\n\n# Orphan Design\n",
        )
        .unwrap();

        let idx = build_vault_query_index(&dir, true);
        assert!(idx.is_okf_bundle);
        assert_eq!(idx.health.stale_notes.len(), 1);
        assert_eq!(idx.health.broken_links.len(), 1);
        assert_eq!(idx.health.unindexed_concepts.len(), 1);
        assert_eq!(idx.health.orphan_pages.len(), 1);
        assert!(idx.health.health_score() < 100);

        // Execute query filtering by type + hierarchical tag prefix
        let spec = parse_vault_query("type: system\ntag: gpu\nstale: true\n");
        let res = execute_vault_query(&spec, &idx);
        assert_eq!(res.total_matched, 1);
        assert_eq!(res.rows[0].title, "GPU Renderer");
        let md_table = query_result_to_markdown(&res, idx.is_okf_bundle);
        assert!(md_table.contains("[GPU Renderer](/systems/renderer.md)"));

        // 1-click Repair 1: Touch stale note +90 days
        let next_stale = repair_touch_stale_note(&dir.join("systems/renderer.md"), 90).unwrap();
        assert!(next_stale.as_str() > "2026-01-01");

        // 1-click Repair 2: Create missing broken link note
        let created = repair_create_missing_note(
            &dir,
            true,
            &dir.join("index.md"),
            "/systems/ghost.md",
        )
        .unwrap();
        assert!(created.is_file());

        // 1-click Repair 3: Add unindexed/orphan concept to index.md
        repair_add_to_index(&dir, true, &dir.join("systems/orphan.md"), "Orphan Design").unwrap();

        // Re-index -> Health score should now be 100%!
        let after = build_vault_query_index(&dir, true);
        assert_eq!(after.health.stale_notes.len(), 0);
        assert_eq!(after.health.broken_links.len(), 0);
        assert_eq!(after.health.unindexed_concepts.len(), 0);
        assert_eq!(after.health.orphan_pages.len(), 0);
        assert_eq!(after.health.health_score(), 100);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
