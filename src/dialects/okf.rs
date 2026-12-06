//! Native Open Knowledge Format (OKF — https://okf.md/) support for VMD.
//!
//! Supports both OKF v0.1 (flat `type`, `title`, `description`, `resource`, `tags`, `timestamp`
//! frontmatter + `index.md`/`log.md` bundle layout + leading-`/` root-relative links) and OKF v0.2
//! (provenance `sources`, `generated`/`verified` trust tiers, `status` lifecycle, `stale_after`
//! freshness, and `[^source-id]` citation checks).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::cli::heading_slug;
use crate::markdown::{Block, BlockKind, Frontmatter, Inline, MarkdownDocument, parse_markdown};
use crate::state::normalize_path;
use crate::workspace::{
    WorkspaceGraphReport, build_markdown_graph, collect_workspace_markdown_files,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OkfSpecProfile {
    V01,
    V02,
}

impl OkfSpecProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::V01 => "v0.1",
            Self::V02 => "v0.2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OkfFileRole {
    RootIndex,
    AreaIndex,
    Log,
    Concept,
    AgentDoc,
    Other,
}

impl OkfFileRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RootIndex => "root-index",
            Self::AreaIndex => "area-index",
            Self::Log => "log",
            Self::Concept => "concept",
            Self::AgentDoc => "agent-doc",
            Self::Other => "other",
        }
    }

    #[allow(dead_code)]
    pub fn is_catalog_hub(&self) -> bool {
        matches!(self, Self::RootIndex | Self::AreaIndex | Self::Log)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OkfStatus {
    Draft,
    #[default]
    Stable,
    Deprecated,
}

impl OkfStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Stable => "stable",
            Self::Deprecated => "deprecated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OkfTrustTier {
    HumanReviewed,
    MachineConfirmed,
    Unverified,
    #[default]
    Unspecified,
}

impl OkfTrustTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HumanReviewed => "human-reviewed",
            Self::MachineConfirmed => "machine-confirmed",
            Self::Unverified => "unverified",
            Self::Unspecified => "unspecified",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::HumanReviewed => "Human-reviewed",
            Self::MachineConfirmed => "Machine-confirmed",
            Self::Unverified => "AI-generated · Unverified",
            Self::Unspecified => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OkfProvenanceEntry {
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OkfSourceEntry {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct OkfConceptMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concept_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    pub status: OkfStatus,
    #[serde(skip)]
    pub status_explicit: bool,
    #[serde(skip)]
    pub invalid_status_raw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    pub is_stale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<OkfProvenanceEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verified: Vec<OkfProvenanceEntry>,
    pub trust_tier: OkfTrustTier,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<OkfSourceEntry>,
    #[serde(skip)]
    pub has_v02_fields: bool,
}

impl OkfConceptMeta {
    pub fn is_okf_concept(&self) -> bool {
        self.concept_type
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct OkfBundleInfo {
    pub root: PathBuf,
    pub index_path: PathBuf,
    pub log_path: Option<PathBuf>,
    #[allow(dead_code)]
    pub has_agents_md: bool,
    pub profile: OkfSpecProfile,
    pub concept_count: usize,
    #[allow(dead_code)]
    pub area_dirs: Vec<String>,
    #[allow(dead_code)]
    pub type_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMarkdownLink {
    pub path: PathBuf,
    pub anchor: Option<String>,
    pub is_root_relative: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OkfConceptSummary {
    pub id: String,
    pub file: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concept_type: Option<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    pub is_stale: bool,
    pub trust_tier: String,
    pub sources_count: usize,
    pub indexed: bool,
    pub inbound_links: usize,
    pub outbound_links: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OkfValidationIssue {
    pub file: String,
    pub line: usize,
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OkfStatusReport {
    pub root: String,
    pub profile: String,
    pub has_index: bool,
    pub has_log: bool,
    pub has_agents_md: bool,
    pub total_files: usize,
    pub concept_count: usize,
    pub indexed_concepts: usize,
    pub unindexed_concepts: usize,
    pub stale_concepts: usize,
    pub deprecated_concepts: usize,
    pub broken_links: usize,
    pub last_log_date: Option<String>,
    pub area_dirs: Vec<String>,
    pub type_counts: BTreeMap<String, usize>,
    pub trust_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OkfValidationReport {
    pub ok: bool,
    pub root: String,
    pub profile: String,
    pub files_checked: usize,
    pub concept_count: usize,
    pub errors: usize,
    pub warnings: usize,
    pub issues: Vec<OkfValidationIssue>,
}

#[derive(Debug, Clone)]
pub struct OkfBundleAnalysis {
    pub status: OkfStatusReport,
    pub concepts: Vec<OkfConceptSummary>,
    pub validation: OkfValidationReport,
    #[allow(dead_code)]
    pub graph: WorkspaceGraphReport,
}

// ============================================================================
// UTC Date Utilities (zero-dependency civil date from Unix epoch)
// ============================================================================

/// Returns today's UTC `(year, month, day)`.
pub fn current_utc_ymd() -> (i32, u32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    civil_from_days(days)
}

pub fn current_utc_iso_date() -> String {
    let (y, m, d) = current_utc_ymd();
    format!("{y:04}-{m:02}-{d:02}")
}

/// Howard Hinnant's algorithm: days since 1970-01-01 -> proleptic Gregorian `(year, month, day)`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    (y as i32, m as u32, d as u32)
}

/// Parses the leading `YYYY-MM-DD` portion of an ISO-8601 date or RFC 3339 timestamp.
pub fn parse_iso_date_prefix(raw: &str) -> Option<(i32, u32, u32)> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.len() < 10 {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = trimmed[0..4].parse().ok()?;
    let month: u32 = trimmed[5..7].parse().ok()?;
    let day: u32 = trimmed[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

/// Returns true if an ISO/RFC 3339 timestamp is strictly before `today_ymd`.
pub fn is_date_past(raw: &str, today_ymd: (i32, u32, u32)) -> bool {
    let Some(target) = parse_iso_date_prefix(raw) else {
        return false;
    };
    target < today_ymd
}

// ============================================================================
// Frontmatter Parsing (OKF v0.1 + v0.2)
// ============================================================================

/// Extracts a clean YAML scalar string (stripping outer quotes).
fn unquote_yaml(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].trim().to_string()
    } else {
        s.to_string()
    }
}

/// Extracts `title` directly from a `Frontmatter` block if present and non-empty.
pub fn frontmatter_title(fm: &Frontmatter) -> Option<String> {
    fm.entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("title"))
        .map(|(_, v)| unquote_yaml(v))
        .filter(|v| !v.is_empty())
}

/// Extracts `type` directly from a `Frontmatter` block if present and non-empty.
#[allow(dead_code)]
pub fn frontmatter_type(fm: &Frontmatter) -> Option<String> {
    fm.entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("type"))
        .map(|(_, v)| unquote_yaml(v))
        .filter(|v| !v.is_empty())
}

/// Parses OKF v0.1 + v0.2 metadata from a parsed document's raw YAML frontmatter.
pub fn parse_okf_frontmatter(fm: &Frontmatter) -> OkfConceptMeta {
    parse_okf_frontmatter_at(&fm.raw, current_utc_ymd())
}

pub fn parse_okf_frontmatter_at(raw_yaml: &str, today_ymd: (i32, u32, u32)) -> OkfConceptMeta {
    let mut meta = OkfConceptMeta::default();
    let lines: Vec<&str> = raw_yaml.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        // Only handle top-level keys (indent == 0) in outer loop
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if indent > 0 {
            i += 1;
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            i += 1;
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = raw_val.trim();

        match key.as_str() {
            "type" => {
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.concept_type = Some(s);
                }
            }
            "title" => {
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.title = Some(s);
                }
            }
            "description" => {
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.description = Some(s);
                }
            }
            "resource" => {
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.resource = Some(s);
                }
            }
            "timestamp" => {
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.timestamp = Some(s);
                }
            }
            "tags" => {
                if !val.is_empty() {
                    parse_inline_list_into(val, &mut meta.tags);
                    i += 1;
                } else {
                    i += 1;
                    while i < lines.len() {
                        let sub = lines[i];
                        let sub_trimmed = sub.trim();
                        if sub_trimmed.is_empty() || sub_trimmed.starts_with('#') {
                            i += 1;
                            continue;
                        }
                        let sub_indent = sub.len() - sub.trim_start_matches([' ', '\t']).len();
                        if sub_indent == 0 {
                            break;
                        }
                        if let Some(item) = sub_trimmed.strip_prefix('-') {
                            let tag = unquote_yaml(item);
                            if !tag.is_empty() {
                                meta.tags.push(tag);
                            }
                        }
                        i += 1;
                    }
                }
            }
            "status" => {
                meta.has_v02_fields = true;
                meta.status_explicit = true;
                let s = read_scalar_or_block(&lines, &mut i, val);
                match s.to_ascii_lowercase().as_str() {
                    "draft" => meta.status = OkfStatus::Draft,
                    "stable" | "" => meta.status = OkfStatus::Stable,
                    "deprecated" => meta.status = OkfStatus::Deprecated,
                    other => {
                        meta.invalid_status_raw = Some(other.to_string());
                    }
                }
            }
            "stale_after" => {
                meta.has_v02_fields = true;
                let s = read_scalar_or_block(&lines, &mut i, val);
                if !s.is_empty() {
                    meta.is_stale = is_date_past(&s, today_ymd);
                    meta.stale_after = Some(s);
                }
            }
            "generated" => {
                meta.has_v02_fields = true;
                if !val.is_empty() {
                    let mut map = parse_inline_map(val);
                    if let Some(by) = map.remove("by") {
                        meta.generated = Some(OkfProvenanceEntry {
                            by,
                            at: map.remove("at"),
                        });
                    } else {
                        let by = unquote_yaml(val);
                        if !by.is_empty() {
                            meta.generated = Some(OkfProvenanceEntry { by, at: None });
                        }
                    }
                    i += 1;
                } else {
                    let mut by = None;
                    let mut at = None;
                    i += 1;
                    while i < lines.len() {
                        let sub = lines[i];
                        let sub_trimmed = sub.trim();
                        if sub_trimmed.is_empty() || sub_trimmed.starts_with('#') {
                            i += 1;
                            continue;
                        }
                        let sub_indent = sub.len() - sub.trim_start_matches([' ', '\t']).len();
                        if sub_indent == 0 {
                            break;
                        }
                        if let Some((sk, sv)) = sub_trimmed.split_once(':') {
                            match sk.trim().to_ascii_lowercase().as_str() {
                                "by" => by = Some(unquote_yaml(sv)),
                                "at" => at = Some(unquote_yaml(sv)),
                                _ => {}
                            }
                        }
                        i += 1;
                    }
                    if let Some(by_val) = by.filter(|s| !s.is_empty()) {
                        meta.generated = Some(OkfProvenanceEntry {
                            by: by_val,
                            at: at.filter(|s| !s.is_empty()),
                        });
                    }
                }
            }
            "verified" => {
                meta.has_v02_fields = true;
                if !val.is_empty() {
                    // Support single inline object or inline list of scalars
                    if val.starts_with('{') {
                        let mut map = parse_inline_map(val);
                        if let Some(by) = map.remove("by") {
                            meta.verified.push(OkfProvenanceEntry {
                                by,
                                at: map.remove("at"),
                            });
                        }
                    } else {
                        let mut items = Vec::new();
                        parse_inline_list_into(val, &mut items);
                        for by in items {
                            meta.verified.push(OkfProvenanceEntry { by, at: None });
                        }
                    }
                    i += 1;
                } else {
                    let entries = parse_block_map_list(&lines, &mut i);
                    for mut map in entries {
                        if let Some(by) = map.remove("by").filter(|s| !s.is_empty()) {
                            meta.verified.push(OkfProvenanceEntry {
                                by,
                                at: map.remove("at").filter(|s| !s.is_empty()),
                            });
                        }
                    }
                }
            }
            "sources" => {
                meta.has_v02_fields = true;
                if !val.is_empty() {
                    i += 1;
                } else {
                    let entries = parse_block_map_list(&lines, &mut i);
                    for mut map in entries {
                        let id = map.remove("id").unwrap_or_default();
                        let resource = map.remove("resource").filter(|s| !s.is_empty());
                        let title = map.remove("title").filter(|s| !s.is_empty());
                        let last_modified = map.remove("last_modified").filter(|s| !s.is_empty());
                        if !id.is_empty() || resource.is_some() || title.is_some() {
                            meta.sources.push(OkfSourceEntry {
                                id,
                                resource,
                                title,
                                last_modified,
                            });
                        }
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    // Compute advisory v0.2 trust tier
    meta.trust_tier = compute_trust_tier(meta.generated.as_ref(), &meta.verified);
    meta
}

fn compute_trust_tier(
    generated: Option<&OkfProvenanceEntry>,
    verified: &[OkfProvenanceEntry],
) -> OkfTrustTier {
    if verified
        .iter()
        .any(|v| v.by.to_ascii_lowercase().starts_with("human:"))
    {
        return OkfTrustTier::HumanReviewed;
    }
    if !verified.is_empty() {
        return OkfTrustTier::MachineConfirmed;
    }
    if generated.is_some() {
        return OkfTrustTier::Unverified;
    }
    OkfTrustTier::Unspecified
}

fn read_scalar_or_block(lines: &[&str], idx: &mut usize, val: &str) -> String {
    if matches!(val, ">" | "|-" | ">-" | "|") {
        let folded = val.starts_with('>');
        *idx += 1;
        let mut parts = Vec::new();
        while *idx < lines.len() {
            let sub = lines[*idx];
            if sub.trim().is_empty() {
                parts.push(String::new());
                *idx += 1;
                continue;
            }
            let sub_indent = sub.len() - sub.trim_start_matches([' ', '\t']).len();
            if sub_indent == 0 {
                break;
            }
            parts.push(sub.trim().to_string());
            *idx += 1;
        }
        let joined = if folded {
            parts
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            parts.join("\n")
        };
        joined.trim().to_string()
    } else {
        *idx += 1;
        unquote_yaml(val)
    }
}

fn parse_inline_list_into(val: &str, out: &mut Vec<String>) {
    let inner = val
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(val);
    for item in inner.split(',') {
        let cleaned = unquote_yaml(item);
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
    }
}

fn parse_inline_map(val: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let inner = val
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(val);
    for pair in inner.split(',') {
        if let Some((k, v)) = pair.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let value = unquote_yaml(v);
            if !key.is_empty() && !value.is_empty() {
                map.insert(key, value);
            }
        }
    }
    map
}

/// Parses a YAML block list of objects (e.g. `sources:` or `verified:`).
fn parse_block_map_list(lines: &[&str], idx: &mut usize) -> Vec<HashMap<String, String>> {
    let mut result: Vec<HashMap<String, String>> = Vec::new();
    let mut current: Option<HashMap<String, String>> = None;
    *idx += 1;

    while *idx < lines.len() {
        let sub = lines[*idx];
        let sub_trimmed = sub.trim();
        if sub_trimmed.is_empty() || sub_trimmed.starts_with('#') {
            *idx += 1;
            continue;
        }
        let sub_indent = sub.len() - sub.trim_start_matches([' ', '\t']).len();
        if sub_indent == 0 {
            break;
        }
        if let Some(after_dash) = sub_trimmed.strip_prefix('-') {
            if let Some(prev) = current.take() {
                result.push(prev);
            }
            let mut item = HashMap::new();
            let rest = after_dash.trim();
            if rest.starts_with('{') {
                item.extend(parse_inline_map(rest));
            } else if let Some((k, v)) = rest.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                let value = unquote_yaml(v);
                if !key.is_empty() && !value.is_empty() {
                    item.insert(key, value);
                }
            } else if !rest.is_empty() {
                // Scalar list item like `- human:thomas`
                item.insert("by".to_string(), unquote_yaml(rest));
            }
            current = Some(item);
        } else if let Some((k, v)) = sub_trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let value = unquote_yaml(v);
            if !key.is_empty() && !value.is_empty() {
                current
                    .get_or_insert_with(HashMap::new)
                    .insert(key, value);
            }
        }
        *idx += 1;
    }

    if let Some(prev) = current.take() {
        result.push(prev);
    }
    result
}

// ============================================================================
// Unified Link Resolution (OKF leading-`/` + relative + concept ID fallback)
// ============================================================================

/// Returns true if `path_str` is a bundle/workspace root-relative Markdown link like
/// `/concepts/source-boundary.md` (leading `/`, not UNC `//`, not a Windows drive path).
pub fn is_root_relative_md_link(path_str: &str) -> bool {
    path_str.starts_with('/') && !path_str.starts_with("//")
}

/// Lexically collapses `.` and `..` components without requiring the path to exist on disk.
pub fn lexical_normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Converts relative or unnormalized paths into a clean absolute path (using `canonicalize`
/// when the path exists on disk, or joining onto `current_dir()` lexically otherwise).
fn absolutize_path(path: &Path) -> PathBuf {
    if path.as_os_str().is_empty() {
        return std::env::current_dir()
            .map(|cwd| normalize_path(&cwd))
            .unwrap_or_else(|_| PathBuf::from("."));
    }
    if path.exists() {
        return normalize_path(path);
    }
    if path.is_absolute() {
        lexical_normalize_path(path)
    } else if let Ok(cwd) = std::env::current_dir() {
        lexical_normalize_path(&cwd.join(path))
    } else {
        lexical_normalize_path(path)
    }
}

/// Walks upward from `start` to locate an enclosing Git repository root (`.git`),
/// used as a fallback root for leading-`/` links outside OKF bundles.
fn find_git_repo_root(start: &Path) -> Option<PathBuf> {
    let abs = absolutize_path(start);
    let mut current = if abs.is_dir() {
        abs
    } else {
        abs.parent()?.to_path_buf()
    };
    for _ in 0..12 {
        if current.join(".git").exists() {
            return Some(normalize_path(&current));
        }
        if !current.pop() {
            break;
        }
    }
    None
}

/// Unified Markdown link resolver shared across click navigation, knowledge graph,
/// backlinks, validation, and link-safe rename.
///
/// Handles:
/// - OKF bundle-root-relative links (`/concepts/source-boundary.md`, `/systems/index.md`)
/// - Optional `.md` extension fallback for bare OKF concept IDs (`/systems/denon-desktop`)
/// - Standard relative Markdown links (`denon-desktop.md`, `../concepts/source-boundary.md`)
/// - `file://` URLs, `#heading` / `#L123` anchors, `?query` params, and `%20` URL encoding.
pub fn resolve_markdown_link_path(
    raw_url: &str,
    referring_file: Option<&Path>,
    workspace_or_bundle_root: Option<&Path>,
) -> Option<ResolvedMarkdownLink> {
    let url = raw_url.trim();
    if url.is_empty()
        || url.starts_with('#')
        || url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("mailto:")
        || url.starts_with("data:")
        || url.starts_with("javascript:")
    {
        return None;
    }

    let cleaned_file_url = url
        .strip_prefix("file:///")
        .or_else(|| url.strip_prefix("file://"))
        .unwrap_or(url);
    let (path_part, anchor_part) = match cleaned_file_url.split_once('#') {
        Some((p, a)) => (p, Some(a.to_string())),
        None => (cleaned_file_url, None),
    };
    let path_part = path_part.split('?').next().unwrap_or(path_part).trim();
    if path_part.is_empty() {
        return None;
    }

    let decoded = path_part.replace("%20", " ");
    let abs_referrer = referring_file.map(absolutize_path);
    let abs_workspace = workspace_or_bundle_root.map(absolutize_path);

    // Handle leading-`/` bundle/workspace-root-relative links BEFORE `Path::join` / `is_absolute`
    // because on Windows `base.join("/concepts/foo.md")` discards `base` and resolves to `C:\concepts\foo.md`!
    if is_root_relative_md_link(&decoded) {
        let stripped = decoded.trim_start_matches('/');
        let effective_root = abs_referrer
            .as_deref()
            .and_then(find_okf_bundle_root)
            .or_else(|| abs_workspace.clone())
            .or_else(|| abs_referrer.as_deref().and_then(find_git_repo_root))
            .or_else(|| {
                abs_referrer
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            });

        if let Some(root) = effective_root {
            let candidate = lexical_normalize_path(&root.join(stripped));
            let resolved = maybe_append_md_extension(candidate);
            return Some(ResolvedMarkdownLink {
                path: resolved,
                anchor: anchor_part,
                is_root_relative: true,
            });
        }
    }

    // Absolute filesystem path (e.g. `C:\...` or `file:///...`)
    if Path::new(&decoded).is_absolute() {
        let candidate = lexical_normalize_path(Path::new(&decoded));
        return Some(ResolvedMarkdownLink {
            path: maybe_append_md_extension(candidate),
            anchor: anchor_part,
            is_root_relative: false,
        });
    }

    // Standard relative path against referring file's parent directory (fallback: workspace root)
    let base_dir = abs_referrer
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| abs_workspace.clone());

    let candidate = if let Some(base) = base_dir {
        lexical_normalize_path(&base.join(&decoded))
    } else {
        lexical_normalize_path(Path::new(&decoded))
    };

    // Fallback: if relative link did not exist and we have a bundle root, check bundle-root concept ID
    // (e.g. `systems/denon-desktop` or `systems/denon-desktop.md` written without leading `/`).
    let mut resolved = maybe_append_md_extension(candidate);
    if !resolved.exists()
        && let Some(root) = abs_referrer
            .as_deref()
            .and_then(find_okf_bundle_root)
            .or(abs_workspace)
    {
        let root_cand = maybe_append_md_extension(lexical_normalize_path(&root.join(&decoded)));
        if root_cand.exists() {
            resolved = root_cand;
        }
    }

    Some(ResolvedMarkdownLink {
        path: resolved,
        anchor: anchor_part,
        is_root_relative: false,
    })
}

fn maybe_append_md_extension(candidate: PathBuf) -> PathBuf {
    if candidate.exists() {
        return candidate;
    }
    if candidate.extension().is_none() {
        let with_md = candidate.with_extension("md");
        if with_md.exists() {
            return with_md;
        }
    }
    candidate
}

// ============================================================================
// OKF Bundle Detection & Role Classification
// ============================================================================

/// Fast heuristic check for whether `dir` is the root of an OKF bundle.
///
/// Requires root `index.md` plus at least one OKF marker:
/// - `log.md` at root, OR
/// - any concept `.md` file in a direct subdirectory containing YAML `type:` frontmatter.
pub fn is_okf_bundle_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let root_index = dir.join("index.md");
    if !root_index.is_file() {
        return false;
    }
    if dir.join("log.md").is_file() {
        return true;
    }
    // Check immediate subdirectories for at least one `.md` with YAML `type:` frontmatter
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut checked_files = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || matches!(name, "node_modules" | "target" | "dist" | "build") {
            continue;
        }
        let Ok(sub_entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for sub in sub_entries.flatten() {
            let sp = sub.path();
            if sp.is_file()
                && sp
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("md"))
                && !sp
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("index.md"))
            {
                if file_has_okf_type_frontmatter(&sp) {
                    return true;
                }
                checked_files += 1;
                if checked_files >= 12 {
                    return false;
                }
            }
        }
    }
    false
}

fn file_has_okf_type_frontmatter(path: &Path) -> bool {
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    let trimmed = content.trim_start_matches('\u{feff}');
    if !trimmed.starts_with("---") {
        return false;
    }
    for line in trimmed.lines().skip(1).take(30) {
        let t = line.trim();
        if t == "---" || t == "..." {
            break;
        }
        if let Some((k, v)) = t.split_once(':')
            && k.trim().eq_ignore_ascii_case("type")
            && !v.trim().is_empty()
        {
            return true;
        }
    }
    false
}

/// Walks upward from a file or directory to locate the enclosing OKF bundle root.
///
/// Normalizes relative inputs (such as `index.md` or `systems/denon-desktop.md`) against
/// the current working directory first so parent traversal never terminates early on an
/// empty `Path::new("")`.
pub fn find_okf_bundle_root(start: &Path) -> Option<PathBuf> {
    let abs = absolutize_path(start);
    let mut current = if abs.is_dir() {
        abs
    } else {
        abs.parent()?.to_path_buf()
    };

    for _ in 0..8 {
        if is_okf_bundle_dir(&current) {
            return Some(normalize_path(&current));
        }
        // Stop walking past a `.git` repository root (unless `.git` itself IS the bundle, checked above)
        if current.join(".git").exists() {
            break;
        }
        if !current.pop() {
            break;
        }
    }
    None
}

/// Detects an OKF bundle at `root` (or enclosing `root`) and gathers summary metadata.
pub fn detect_okf_bundle(path: &Path) -> Option<OkfBundleInfo> {
    let root = if is_okf_bundle_dir(path) {
        normalize_path(path)
    } else {
        find_okf_bundle_root(path)?
    };

    let index_path = root.join("index.md");
    let log_candidate = root.join("log.md");
    let log_path = log_candidate.is_file().then_some(log_candidate);
    let has_agents_md = root.join("AGENTS.md").is_file();

    let files = collect_workspace_markdown_files(&root);
    let mut concept_count = 0usize;
    let mut has_v02 = false;
    let mut type_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut area_set: HashSet<String> = HashSet::new();

    for file in &files {
        let Ok(rel_path) = file.strip_prefix(&root) else {
            continue;
        };
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        if let Some((first_dir, _)) = rel.split_once('/') {
            area_set.insert(first_dir.to_string());
        }
        let Ok(content) = std::fs::read_to_string(file) else {
            continue;
        };
        let doc = parse_markdown(&content);
        if let Some(fm) = &doc.frontmatter {
            let meta = parse_okf_frontmatter(fm);
            if meta.has_v02_fields {
                has_v02 = true;
            }
            if let Some(t) = &meta.concept_type {
                concept_count += 1;
                *type_counts.entry(t.clone()).or_insert(0) += 1;
            }
        }
    }

    let mut area_dirs: Vec<String> = area_set.into_iter().collect();
    area_dirs.sort();

    Some(OkfBundleInfo {
        root,
        index_path,
        log_path,
        has_agents_md,
        profile: if has_v02 {
            OkfSpecProfile::V02
        } else {
            OkfSpecProfile::V01
        },
        concept_count,
        area_dirs,
        type_counts,
    })
}

/// Classifies a Markdown file inside an OKF bundle by its spec role.
pub fn classify_okf_file_role(
    rel_slash: &str,
    meta: Option<&OkfConceptMeta>,
) -> OkfFileRole {
    let lower = rel_slash.to_ascii_lowercase();
    if lower == "index.md" {
        return OkfFileRole::RootIndex;
    }
    if lower == "log.md" {
        return OkfFileRole::Log;
    }
    if lower.ends_with("/index.md") {
        return OkfFileRole::AreaIndex;
    }
    if matches!(
        lower.as_str(),
        "agents.md" | "claude.md" | "chatgpt.md" | "readme.md"
    ) {
        return OkfFileRole::AgentDoc;
    }
    if meta.is_some_and(OkfConceptMeta::is_okf_concept) {
        return OkfFileRole::Concept;
    }
    OkfFileRole::Other
}

/// Converts a bundle-relative file path (`systems/denon-desktop.md`) into an OKF concept ID (`systems/denon-desktop`).
pub fn concept_id_from_rel(rel_slash: &str) -> String {
    let trimmed = rel_slash.trim_start_matches('/');
    for ext in [".md", ".markdown", ".mdx", ".mdown", ".mkd"] {
        if let Some(stem) = trimmed.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    trimmed.to_string()
}

/// Formats a canonical OKF leading-`/` Markdown link (`[Title](/systems/denon-desktop.md)`).
pub fn format_okf_markdown_link(bundle_root: &Path, file: &Path, title: Option<&str>) -> Option<String> {
    let rel = file.strip_prefix(bundle_root).ok()?;
    let rel_slash = rel.to_string_lossy().replace('\\', "/");
    let label = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            file.file_stem()
                .map(|s| s.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| rel_slash.clone());
    Some(format!("[{label}](/{rel_slash})"))
}

/// Deterministic high-contrast color palette (0xRRGGBB) for OKF concept types in UI badges & Graph View.
pub fn okf_type_color_hex(concept_type: &str) -> u32 {
    let lower = concept_type.trim().to_ascii_lowercase();
    if lower.contains("system") || lower.contains("service") || lower.contains("repo") {
        return 0x3B82F6; // Blue
    }
    if lower.contains("process") || lower.contains("workflow") || lower.contains("runbook") {
        return 0x10B981; // Emerald
    }
    if lower.contains("preference") || lower.contains("principle") || lower.contains("policy") || lower.contains("standard") {
        return 0xA855F7; // Purple
    }
    if lower.contains("data") || lower.contains("table") || lower.contains("schema") || lower.contains("dataset") {
        return 0xF59E0B; // Amber
    }
    if lower.contains("metric") || lower.contains("kpi") || lower.contains("signal") {
        return 0x06B6D4; // Cyan
    }
    if lower.contains("concept") || lower.contains("model") || lower.contains("architecture") {
        return 0xEC4899; // Pink
    }
    if lower.contains("person") || lower.contains("team") || lower.contains("org") {
        return 0xF97316; // Orange
    }

    // Stable hash into curated palette for custom free-text OKF types
    const PALETTE: &[u32] = &[
        0x3B82F6, 0x10B981, 0xA855F7, 0xF59E0B, 0x06B6D4, 0xEC4899, 0xF97316, 0x14B8A6, 0x6366F1,
        0x84CC16,
    ];
    let mut hash: u32 = 2_166_136_261;
    for b in lower.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16_777_619);
    }
    PALETTE[(hash as usize) % PALETTE.len()]
}

// ============================================================================
// Bundle-Wide OKF Analysis, Validation & Scaffolding
// ============================================================================

/// Scans and validates an entire OKF bundle (v0.1 + v0.2), returning status,
/// progressive-disclosure concept summaries, spec lint issues, and the knowledge graph.
pub fn analyze_okf_bundle(bundle_root: &Path) -> Result<OkfBundleAnalysis, String> {
    let root = normalize_path(bundle_root);
    if !root.is_dir() {
        return Err(format!("OKF bundle path is not a directory: {}", root.display()));
    }

    let today = current_utc_ymd();
    let files = collect_workspace_markdown_files(&root);
    let graph = build_markdown_graph(&root);

    let mut inbound_by_file: HashMap<String, usize> = HashMap::new();
    let mut outbound_by_file: HashMap<String, usize> = HashMap::new();
    for node in &graph.nodes {
        inbound_by_file.insert(node.file.clone(), node.inbound_links);
        outbound_by_file.insert(node.file.clone(), node.outbound_links);
    }

    // Track which concept files are linked from ANY index.md (root or area)
    let mut indexed_targets: HashSet<String> = HashSet::new();
    for edge in &graph.edges {
        let from_lower = edge.from.to_ascii_lowercase();
        if !edge.broken && (from_lower == "index.md" || from_lower.ends_with("/index.md")) {
            indexed_targets.insert(edge.to.clone());
        }
    }

    let mut issues: Vec<OkfValidationIssue> = Vec::new();
    let mut concepts: Vec<OkfConceptSummary> = Vec::new();
    let mut type_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut trust_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut area_set: HashSet<String> = HashSet::new();
    let mut area_has_index: HashSet<String> = HashSet::new();
    let mut area_has_concepts: HashSet<String> = HashSet::new();
    let mut has_v02 = false;
    let mut stale_concepts = 0usize;
    let mut deprecated_concepts = 0usize;
    let mut last_log_date: Option<String> = None;

    let has_index = root.join("index.md").is_file();
    let has_log = root.join("log.md").is_file();
    let has_agents_md = root.join("AGENTS.md").is_file();

    if !has_index {
        issues.push(OkfValidationIssue {
            file: "index.md".to_string(),
            line: 1,
            severity: "error",
            code: "okf-missing-root-index",
            message: "OKF bundle is missing a root `index.md` catalog file".to_string(),
        });
    }

    // Check broken edges from the workspace graph
    let mut broken_links = 0usize;
    for edge in &graph.edges {
        if edge.broken {
            broken_links += 1;
            issues.push(OkfValidationIssue {
                file: edge.from.clone(),
                line: edge.line,
                severity: "error",
                code: "okf-broken-link",
                message: match &edge.anchor {
                    Some(a) => format!("broken link target `{}` (anchor `#{a}`)", edge.to),
                    None => format!("broken link target `{}`", edge.to),
                },
            });
        }
    }

    for file in &files {
        let norm = normalize_path(file);
        let rel = norm
            .strip_prefix(&root)
            .unwrap_or(&norm)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some((first_dir, rest)) = rel.split_once('/') {
            area_set.insert(first_dir.to_string());
            if rest.eq_ignore_ascii_case("index.md") {
                area_has_index.insert(first_dir.to_string());
            }
        }

        let Ok(content) = std::fs::read_to_string(&norm) else {
            continue;
        };
        let doc = parse_markdown(&content);
        let meta = doc
            .frontmatter
            .as_ref()
            .map(|fm| parse_okf_frontmatter_at(&fm.raw, today));

        if let Some(m) = &meta
            && m.has_v02_fields
        {
            has_v02 = true;
        }

        let role = classify_okf_file_role(&rel, meta.as_ref());

        // Inspect log.md for newest ISO date heading
        if role == OkfFileRole::Log {
            last_log_date = extract_latest_log_date(&doc);
        }

        // Validate non-reserved files in subdirectories
        if let Some((first_dir, _)) = rel.split_once('/')
            && !matches!(role, OkfFileRole::AreaIndex | OkfFileRole::AgentDoc)
        {
            area_has_concepts.insert(first_dir.to_string());
            if meta.as_ref().is_none_or(|m| !m.is_okf_concept()) {
                issues.push(OkfValidationIssue {
                    file: rel.clone(),
                    line: 1,
                    severity: "warning",
                    code: "okf-missing-type",
                    message: "concept file is missing required YAML frontmatter `type:` field"
                        .to_string(),
                });
            }
        }

        if let Some(m) = &meta {
            if let Some(bad_status) = &m.invalid_status_raw {
                issues.push(OkfValidationIssue {
                    file: rel.clone(),
                    line: 1,
                    severity: "error",
                    code: "okf-invalid-status",
                    message: format!(
                        "invalid OKF `status: {bad_status}` (expected `draft`, `stable`, or `deprecated`)"
                    ),
                });
            }
            if let Some(ts) = &m.timestamp
                && parse_iso_date_prefix(ts).is_none()
            {
                issues.push(OkfValidationIssue {
                    file: rel.clone(),
                    line: 1,
                    severity: "warning",
                    code: "okf-invalid-timestamp",
                    message: format!("`timestamp: {ts}` does not start with an ISO-8601 date (YYYY-MM-DD)"),
                });
            }
            if let Some(sa) = &m.stale_after {
                if parse_iso_date_prefix(sa).is_none() {
                    issues.push(OkfValidationIssue {
                        file: rel.clone(),
                        line: 1,
                        severity: "error",
                        code: "okf-invalid-stale-after",
                        message: format!(
                            "`stale_after: {sa}` must be an ISO-8601 / RFC 3339 timestamp"
                        ),
                    });
                } else if m.is_stale {
                    stale_concepts += 1;
                    issues.push(OkfValidationIssue {
                        file: rel.clone(),
                        line: 1,
                        severity: "warning",
                        code: "okf-stale-concept",
                        message: format!("concept is past its `stale_after` threshold ({sa})"),
                    });
                }
            }
            if m.status == OkfStatus::Deprecated {
                deprecated_concepts += 1;
            }

            // v0.2 source citation validation (`[^source-id]` <-> `sources:`)
            if !m.sources.is_empty() {
                let declared_ids: HashSet<&str> = m
                    .sources
                    .iter()
                    .map(|s| s.id.as_str())
                    .filter(|s| !s.is_empty())
                    .collect();
                let mut cited_refs = Vec::new();
                collect_footnote_refs(&doc.blocks, &mut cited_refs);
                let defined_footnotes: HashSet<&str> =
                    doc.footnotes.iter().map(|f| f.label.as_str()).collect();
                let cited_set: HashSet<&str> = cited_refs.iter().map(String::as_str).collect();

                for cited in &cited_set {
                    if !declared_ids.contains(cited) && !defined_footnotes.contains(cited) {
                        issues.push(OkfValidationIssue {
                            file: rel.clone(),
                            line: 1,
                            severity: "warning",
                            code: "okf-undeclared-source-ref",
                            message: format!(
                                "citation `[^{cited}]` does not match any `sources:` id or footnote definition"
                            ),
                        });
                    }
                }
                for declared in &declared_ids {
                    if !cited_set.contains(declared) {
                        issues.push(OkfValidationIssue {
                            file: rel.clone(),
                            line: 1,
                            severity: "warning",
                            code: "okf-uncited-source",
                            message: format!(
                                "declared source `{declared}` is not cited via `[^{declared}]` in the body"
                            ),
                        });
                    }
                }
            }
        }

        if role == OkfFileRole::Concept
            && let Some(m) = &meta
        {
            if let Some(t) = &m.concept_type {
                *type_counts.entry(t.clone()).or_insert(0) += 1;
            }
            *trust_counts
                .entry(m.trust_tier.as_str().to_string())
                .or_insert(0) += 1;

            let indexed = indexed_targets.contains(&rel);
            if !indexed {
                issues.push(OkfValidationIssue {
                    file: rel.clone(),
                    line: 1,
                    severity: "warning",
                    code: "okf-unindexed-concept",
                    message: "concept is not linked from root `index.md` or its area `index.md`"
                        .to_string(),
                });
            }

            let title = m
                .title
                .clone()
                .or_else(|| doc.headings.first().map(|h| h.text.clone()))
                .unwrap_or_else(|| concept_id_from_rel(&rel));

            concepts.push(OkfConceptSummary {
                id: concept_id_from_rel(&rel),
                file: rel.clone(),
                role: role.as_str().to_string(),
                concept_type: m.concept_type.clone(),
                title,
                description: m.description.clone(),
                resource: m.resource.clone(),
                tags: m.tags.clone(),
                timestamp: m.timestamp.clone(),
                status: m.status.as_str().to_string(),
                stale_after: m.stale_after.clone(),
                is_stale: m.is_stale,
                trust_tier: m.trust_tier.as_str().to_string(),
                sources_count: m.sources.len(),
                indexed,
                inbound_links: *inbound_by_file.get(&rel).unwrap_or(&0),
                outbound_links: *outbound_by_file.get(&rel).unwrap_or(&0),
            });
        }
    }

    // Warn if an area directory with concepts lacks an area `index.md`
    let mut missing_area_indexes: Vec<&String> = area_has_concepts
        .iter()
        .filter(|dir| !area_has_index.contains(*dir))
        .collect();
    missing_area_indexes.sort();
    for area in missing_area_indexes {
        issues.push(OkfValidationIssue {
            file: format!("{area}/index.md"),
            line: 1,
            severity: "warning",
            code: "okf-missing-area-index",
            message: format!("concept area `{area}/` has no `index.md` catalog"),
        });
    }

    concepts.sort_by(|a, b| a.id.cmp(&b.id));
    let mut area_dirs: Vec<String> = area_set.into_iter().collect();
    area_dirs.sort();

    let indexed_concepts = concepts.iter().filter(|c| c.indexed).count();
    let unindexed_concepts = concepts.len().saturating_sub(indexed_concepts);
    let profile = if has_v02 {
        OkfSpecProfile::V02
    } else {
        OkfSpecProfile::V01
    };

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();

    let status = OkfStatusReport {
        root: root.to_string_lossy().to_string(),
        profile: profile.as_str().to_string(),
        has_index,
        has_log,
        has_agents_md,
        total_files: files.len(),
        concept_count: concepts.len(),
        indexed_concepts,
        unindexed_concepts,
        stale_concepts,
        deprecated_concepts,
        broken_links,
        last_log_date,
        area_dirs,
        type_counts,
        trust_counts,
    };

    let validation = OkfValidationReport {
        ok: errors == 0,
        root: root.to_string_lossy().to_string(),
        profile: profile.as_str().to_string(),
        files_checked: files.len(),
        concept_count: concepts.len(),
        errors,
        warnings,
        issues,
    };

    Ok(OkfBundleAnalysis {
        status,
        concepts,
        validation,
        graph,
    })
}

fn extract_latest_log_date(doc: &MarkdownDocument) -> Option<String> {
    let mut best: Option<((i32, u32, u32), String)> = None;
    for h in &doc.headings {
        // Look for YYYY-MM-DD anywhere in heading text
        for token in h.text.split_whitespace() {
            let clean = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
            if let Some(ymd) = parse_iso_date_prefix(clean) {
                let date_str = format!("{:04}-{:02}-{:02}", ymd.0, ymd.1, ymd.2);
                if best.as_ref().is_none_or(|(b, _)| ymd > *b) {
                    best = Some((ymd, date_str));
                }
            }
        }
    }
    best.map(|(_, s)| s)
}

fn collect_footnote_refs(blocks: &[Block], out: &mut Vec<String>) {
    for block in blocks {
        match &block.kind {
            BlockKind::Heading { inlines, .. } | BlockKind::Paragraph(inlines) => {
                collect_footnote_refs_inlines(inlines, out);
            }
            BlockKind::BlockQuote(children)
            | BlockKind::Alert {
                blocks: children, ..
            } => collect_footnote_refs(children, out),
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_footnote_refs(&item.blocks, out);
                }
            }
            BlockKind::Table(table) => {
                for cell in &table.headers {
                    collect_footnote_refs_inlines(cell, out);
                }
                for row in &table.rows {
                    for cell in row {
                        collect_footnote_refs_inlines(cell, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_footnote_refs_inlines(inlines: &[Inline], out: &mut Vec<String>) {
    for inline in inlines {
        match inline {
            Inline::FootnoteRef(id) => out.push(id.clone()),
            Inline::Text(text) => {
                // OKF v0.2 defines `sources:` in YAML frontmatter (without bottom `[^id]:` defs),
                // so pulldown-cmark leaves `[^source-id]` as plain text; scan those too.
                let mut rest = text.as_str();
                while let Some(pos) = rest.find("[^") {
                    let after = &rest[pos + 2..];
                    if let Some(close) = after.find(']') {
                        let id = &after[..close];
                        if !id.is_empty()
                            && id
                                .chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
                        {
                            out.push(id.to_string());
                        }
                        rest = &after[close + 1..];
                    } else {
                        break;
                    }
                }
            }
            Inline::Emphasis(ch)
            | Inline::Strong(ch)
            | Inline::Strikethrough(ch)
            | Inline::Link { children: ch, .. } => collect_footnote_refs_inlines(ch, out),
            _ => {}
        }
    }
}

/// Validates a single Markdown file for OKF frontmatter rules (used by `vmd validate`).
pub fn validate_single_okf_document(
    file_label: &str,
    file_path: Option<&Path>,
    bundle_root: &Path,
    doc: &MarkdownDocument,
) -> Vec<OkfValidationIssue> {
    let mut issues = Vec::new();
    let rel = file_path
        .and_then(|p| normalize_path(p).strip_prefix(bundle_root).ok().map(Path::to_path_buf))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| file_label.replace('\\', "/"));

    let today = current_utc_ymd();
    let meta = doc
        .frontmatter
        .as_ref()
        .map(|fm| parse_okf_frontmatter_at(&fm.raw, today));
    let role = classify_okf_file_role(&rel, meta.as_ref());

    if rel.contains('/')
        && !matches!(role, OkfFileRole::AreaIndex | OkfFileRole::AgentDoc)
        && meta.as_ref().is_none_or(|m| !m.is_okf_concept())
    {
        issues.push(OkfValidationIssue {
            file: file_label.to_string(),
            line: 1,
            severity: "warning",
            code: "okf-missing-type",
            message: "OKF concept file is missing required YAML frontmatter `type:` field"
                .to_string(),
        });
    }

    if let Some(m) = meta {
        if let Some(bad_status) = m.invalid_status_raw {
            issues.push(OkfValidationIssue {
                file: file_label.to_string(),
                line: 1,
                severity: "error",
                code: "okf-invalid-status",
                message: format!(
                    "invalid OKF `status: {bad_status}` (expected `draft`, `stable`, or `deprecated`)"
                ),
            });
        }
        if let Some(sa) = m.stale_after
            && m.is_stale
        {
            issues.push(OkfValidationIssue {
                file: file_label.to_string(),
                line: 1,
                severity: "warning",
                code: "okf-stale-concept",
                message: format!("OKF concept is past `stale_after` ({sa})"),
            });
        }
    }

    issues
}

/// Scaffolds a new OKF concept note with valid YAML frontmatter and optionally adds it
/// to the target folder's `index.md`.
pub fn create_okf_concept_file(
    bundle_root: &Path,
    folder_rel: &str,
    title: &str,
    concept_type: &str,
    description: &str,
    append_to_index: bool,
) -> Result<PathBuf, String> {
    let title_clean = title.trim();
    if title_clean.is_empty() {
        return Err("Concept title cannot be empty".to_string());
    }
    let type_clean = if concept_type.trim().is_empty() {
        "Concept"
    } else {
        concept_type.trim()
    };
    let slug = heading_slug(title_clean);
    if slug.is_empty() {
        return Err("Concept title must contain at least one letter or digit".to_string());
    }

    let folder_clean = folder_rel.trim().trim_matches('/').trim_matches('\\');
    let target_dir = if folder_clean.is_empty() {
        bundle_root.to_path_buf()
    } else {
        bundle_root.join(folder_clean)
    };
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create folder {}: {e}", target_dir.display()))?;

    let target_file = target_dir.join(format!("{slug}.md"));
    if target_file.exists() {
        return Err(format!("Concept already exists: {}", target_file.display()));
    }

    let today = current_utc_iso_date();
    let desc_line = if description.trim().is_empty() {
        format!("Durable knowledge note for {title_clean}.")
    } else {
        description.trim().to_string()
    };
    let content = format!(
        "---\ntype: {type_clean}\ntitle: {title_clean}\ndescription: {desc_line}\ntags:\n  - {}\ntimestamp: {today}\nstatus: draft\n---\n\n# Summary\n\n{desc_line}\n\n## Details\n\n\n## Related\n\n",
        heading_slug(type_clean)
    );

    std::fs::write(&target_file, content)
        .map_err(|e| format!("Failed to write {}: {e}", target_file.display()))?;

    if append_to_index {
        let index_path = target_dir.join("index.md");
        let bullet = format!("* [{title_clean}]({slug}.md) - {desc_line}\n");
        if index_path.is_file() {
            if let Ok(mut existing) = std::fs::read_to_string(&index_path) {
                if !existing.contains(&format!("({slug}.md)")) {
                    if !existing.ends_with('\n') {
                        existing.push('\n');
                    }
                    existing.push_str(&bullet);
                    let _ = std::fs::write(&index_path, existing);
                }
            }
        } else if !folder_clean.is_empty() {
            let area_heading = capitalize_area(folder_clean);
            let new_index = format!("# {area_heading}\n\n## Concepts\n\n{bullet}");
            let _ = std::fs::write(&index_path, new_index);
        }
    }

    Ok(normalize_path(&target_file))
}

fn capitalize_area(folder: &str) -> String {
    let base = folder.rsplit('/').next().unwrap_or(folder);
    let mut chars = base.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Concepts".to_string(),
    }
}

/// Lists all OKF concept completion candidates in a bundle for editor LSP autocomplete (`](/...`).
#[derive(Debug, Clone)]
pub struct OkfCompletionEntry {
    pub root_rel_path: String, // e.g. `/systems/denon-desktop.md`
    pub title: String,
    pub concept_type: Option<String>,
    pub description: Option<String>,
}

pub fn list_okf_completion_entries(bundle_root: &Path) -> Vec<OkfCompletionEntry> {
    let root = normalize_path(bundle_root);
    let files = collect_workspace_markdown_files(&root);
    let mut entries = Vec::with_capacity(files.len());
    for file in files {
        let norm = normalize_path(&file);
        let Ok(rel) = norm.strip_prefix(&root) else {
            continue;
        };
        let rel_slash = rel.to_string_lossy().replace('\\', "/");
        let root_rel_path = format!("/{rel_slash}");
        let Ok(content) = std::fs::read_to_string(&norm) else {
            continue;
        };
        let doc = parse_markdown(&content);
        let meta = doc.frontmatter.as_ref().map(parse_okf_frontmatter);
        let title = meta
            .as_ref()
            .and_then(|m| m.title.clone())
            .or_else(|| doc.headings.first().map(|h| h.text.clone()))
            .unwrap_or_else(|| concept_id_from_rel(&rel_slash));
        entries.push(OkfCompletionEntry {
            root_rel_path,
            title,
            concept_type: meta.as_ref().and_then(|m| m.concept_type.clone()),
            description: meta.and_then(|m| m.description),
        });
    }
    entries.sort_by(|a, b| a.root_rel_path.cmp(&b.root_rel_path));
    entries
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_okf_v01_frontmatter() {
        let raw = r#"type: System
title: DENON Desktop
description: Windows home-theater system with local MCP behavior.
tags:
  - home-theater
  - mcp
timestamp: 2026-11-30
"#;
        let meta = parse_okf_frontmatter_at(raw, (2026, 12, 6));
        assert_eq!(meta.concept_type.as_deref(), Some("System"));
        assert_eq!(meta.title.as_deref(), Some("DENON Desktop"));
        assert_eq!(
            meta.description.as_deref(),
            Some("Windows home-theater system with local MCP behavior.")
        );
        assert_eq!(meta.tags, vec!["home-theater", "mcp"]);
        assert_eq!(meta.timestamp.as_deref(), Some("2026-11-30"));
        assert_eq!(meta.status, OkfStatus::Stable);
        assert_eq!(meta.trust_tier, OkfTrustTier::Unspecified);
        assert!(!meta.has_v02_fields);
        assert!(!meta.is_stale);
    }

    #[test]
    fn parses_okf_v02_provenance_trust_and_staleness() {
        let raw = r#"type: Service
title: Payment Router
description: Routes checkout authorizations.
resource: https://github.com/acme/payment-router
status: deprecated
stale_after: 2026-01-15T00:00:00Z
generated:
  by: machine:codex-v1
  at: 2025-11-01T10:00:00Z
verified:
  - by: human:thomas
    at: 2025-11-02T12:00:00Z
sources:
  - id: router-src
    resource: https://github.com/acme/payment-router/blob/main/src/lib.rs
    title: Router implementation
    last_modified: 2025-10-30
"#;
        let meta = parse_okf_frontmatter_at(raw, (2026, 12, 6));
        assert!(meta.has_v02_fields);
        assert_eq!(meta.status, OkfStatus::Deprecated);
        assert!(meta.is_stale);
        assert_eq!(meta.trust_tier, OkfTrustTier::HumanReviewed);
        assert_eq!(
            meta.generated.as_ref().map(|g| g.by.as_str()),
            Some("machine:codex-v1")
        );
        assert_eq!(meta.verified.len(), 1);
        assert_eq!(meta.sources.len(), 1);
        assert_eq!(meta.sources[0].id, "router-src");
        assert_eq!(
            meta.sources[0].title.as_deref(),
            Some("Router implementation")
        );
    }

    #[test]
    fn resolves_leading_slash_links_against_okf_bundle_root() {
        let tmp = std::env::temp_dir().join(format!(
            "vmd_okf_link_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("concepts")).unwrap();
        std::fs::create_dir_all(tmp.join("systems")).unwrap();
        std::fs::write(tmp.join("index.md"), "# Bundle\n").unwrap();
        std::fs::write(tmp.join("log.md"), "# Log\n").unwrap();
        let target = tmp.join("concepts").join("source-boundary.md");
        std::fs::write(&target, "---\ntype: Policy\ntitle: Source Boundary\n---\n# Summary\n")
            .unwrap();
        let referrer = tmp.join("systems").join("denon.md");
        std::fs::write(&referrer, "---\ntype: System\ntitle: DENON\n---\n").unwrap();

        // Even when workspace_root is None (e.g. single file opened directly from Explorer),
        // find_okf_bundle_root discovers `tmp` and resolves `/concepts/source-boundary.md`!
        let resolved = resolve_markdown_link_path(
            "/concepts/source-boundary.md#summary",
            Some(&referrer),
            None,
        )
        .expect("should resolve root-relative link");
        assert!(resolved.is_root_relative);
        assert_eq!(resolved.anchor.as_deref(), Some("summary"));
        assert!(resolved.path.exists());
        assert_eq!(normalize_path(&resolved.path), normalize_path(&target));

        // Bare concept ID without `.md` also resolves
        let bare = resolve_markdown_link_path("/concepts/source-boundary", Some(&referrer), None)
            .expect("should resolve bare concept id");
        assert_eq!(normalize_path(&bare.path), normalize_path(&target));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn detects_okf_bundle_and_validates_unindexed_and_stale() {
        let tmp = std::env::temp_dir().join(format!(
            "vmd_okf_validate_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("concepts")).unwrap();
        std::fs::write(
            tmp.join("index.md"),
            "# Test Bundle\n\n- [Alpha](/concepts/alpha.md)\n",
        )
        .unwrap();
        std::fs::write(tmp.join("log.md"), "# Log\n\n## 2026-11-30\n\nInitial.\n").unwrap();
        std::fs::write(
            tmp.join("concepts").join("alpha.md"),
            "---\ntype: Principle\ntitle: Alpha\nstale_after: 2020-01-01\n---\n# Summary\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("concepts").join("orphan.md"),
            "---\ntype: Principle\ntitle: Orphan\n---\n# Summary\n",
        )
        .unwrap();

        let info = detect_okf_bundle(&tmp).expect("bundle detected");
        assert_eq!(info.concept_count, 2);
        assert_eq!(info.profile, OkfSpecProfile::V02);

        let analysis = analyze_okf_bundle(&tmp).expect("analysis ok");
        assert_eq!(analysis.status.concept_count, 2);
        assert_eq!(analysis.status.indexed_concepts, 1);
        assert_eq!(analysis.status.unindexed_concepts, 1);
        assert_eq!(analysis.status.stale_concepts, 1);
        assert_eq!(analysis.status.last_log_date.as_deref(), Some("2026-11-30"));
        assert!(
            analysis
                .validation
                .issues
                .iter()
                .any(|i| i.code == "okf-stale-concept")
        );
        assert!(
            analysis
                .validation
                .issues
                .iter()
                .any(|i| i.code == "okf-unindexed-concept")
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
