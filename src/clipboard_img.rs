//! Zero-extra-crate Windows clipboard image reader & PNG saver for `Ctrl+V` / `Ctrl+Shift+V`.
//!
//! Reads either raw `"PNG"` clipboard data or `CF_DIB` bitmaps (Windows Snipping Tool / `Win+Shift+S`,
//! browser "Copy Image", etc.) and writes crisp `.png` files into `<target_dir>/assets/`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::ImageEncoder;
use image::codecs::png::PngEncoder;

/// Reads an image from the OS clipboard and encodes it as PNG bytes.
/// Returns `Ok(None)` when the clipboard has no image data.
pub fn read_clipboard_image_png() -> Result<Option<Vec<u8>>, String> {
    platform::read_png()
}

/// Reads rich HTML markup (`CF_HTML` / `"HTML Format"`) from the OS clipboard if present.
pub fn read_clipboard_html() -> Option<String> {
    platform::read_html()
}

/// Returns `true` when `path` has a supported raster/vector image extension for drag-and-drop.
pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp"
            )
        })
}

/// Saves PNG bytes into `<base_dir>/<assets_folder>/pasted-<timestamp>.png`.
pub fn save_pasted_png_in_dir(
    base_dir: &Path,
    assets_folder: &str,
    png_bytes: &[u8],
) -> Result<PathBuf, String> {
    let folder = assets_folder.trim().trim_matches(['/', '\\']);
    let assets_dir = if folder.is_empty() {
        base_dir.join("assets")
    } else {
        base_dir.join(folder)
    };
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed to create assets folder: {e}"))?;

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = format_utc_compact(secs);

    for attempt in 0..100usize {
        let name = if attempt == 0 {
            format!("pasted-{stamp}.png")
        } else {
            format!("pasted-{stamp}-{attempt}.png")
        };
        let target = assets_dir.join(name);
        if !target.exists() {
            std::fs::write(&target, png_bytes)
                .map_err(|e| format!("Failed to save pasted image: {e}"))?;
            return Ok(crate::state::normalize_path(&target));
        }
    }
    Err("Could not allocate unique filename for pasted image".to_string())
}

/// Saves PNG bytes into `<base_dir>/assets/pasted-<timestamp>.png` (creating `assets/` if needed).
#[allow(dead_code)]
pub fn save_pasted_png(base_dir: &Path, png_bytes: &[u8]) -> Result<PathBuf, String> {
    save_pasted_png_in_dir(base_dir, "assets", png_bytes)
}

/// Copies a dropped image file into `<base_dir>/<assets_folder>/` with safe deduplication.
pub fn save_dropped_image(
    base_dir: &Path,
    assets_folder: &str,
    src_image: &Path,
) -> Result<PathBuf, String> {
    let norm_src = crate::state::normalize_path(src_image);
    let folder = assets_folder.trim().trim_matches(['/', '\\']);
    let assets_dir = crate::state::normalize_path(&if folder.is_empty() {
        base_dir.join("assets")
    } else {
        base_dir.join(folder)
    });
    // If already located inside the target assets folder, reuse it without duplicating!
    if norm_src.starts_with(&assets_dir) && norm_src.is_file() {
        return Ok(norm_src);
    }

    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed to create assets folder: {e}"))?;

    let stem_raw = src_image
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string());
    let clean_stem: String = stem_raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean_stem = clean_stem.trim_matches('-');
    let clean_stem = if clean_stem.is_empty() {
        "image"
    } else {
        clean_stem
    };
    let ext = src_image
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();

    for attempt in 0..100usize {
        let fname = if attempt == 0 {
            format!("{clean_stem}.{ext}")
        } else {
            format!("{clean_stem}-{attempt}.{ext}")
        };
        let target = assets_dir.join(fname);
        if !target.exists() {
            std::fs::copy(src_image, &target)
                .map_err(|e| format!("Failed to copy dropped image: {e}"))?;
            return Ok(crate::state::normalize_path(&target));
        }
    }
    Err("Could not allocate unique filename for dropped image".to_string())
}

// ============================================================================
// Smart Clipboard Paste: Rich HTML (Tables, Links, Lists, Headings) -> GFM
// ============================================================================

/// Extracts the HTML fragment from a Windows `CF_HTML` envelope (or returns raw HTML as-is).
pub fn extract_cf_html_fragment(raw: &str) -> &str {
    let parse_hdr = |key: &str| -> Option<usize> {
        for line in raw.lines().take(12) {
            if let Some(rest) = line.strip_prefix(key)
                && let Ok(n) = rest.trim().parse::<usize>()
            {
                return Some(n);
            }
        }
        None
    };
    if let (Some(sf), Some(ef)) = (parse_hdr("StartFragment:"), parse_hdr("EndFragment:"))
        && sf < ef
        && ef <= raw.len()
        && raw.is_char_boundary(sf)
        && raw.is_char_boundary(ef)
    {
        return &raw[sf..ef];
    }
    if let Some(s) = raw.find("<!--StartFragment-->") {
        let start = s + "<!--StartFragment-->".len();
        if let Some(rel_e) = raw[start..].find("<!--EndFragment-->") {
            return &raw[start..start + rel_e];
        }
    }
    raw
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(rel_semi) = s[i..].find(';')
            && rel_semi <= 10
        {
            let entity = &s[i + 1..i + rel_semi];
            let decoded = match entity {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" | "#39" | "#x27" => Some("'".to_string()),
                "nbsp" | "#160" => Some(" ".to_string()),
                "mdash" => Some("—".to_string()),
                "ndash" => Some("–".to_string()),
                other => {
                    if let Some(hex) = other.strip_prefix("#x").or_else(|| other.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    } else if let Some(dec) = other.strip_prefix('#') {
                        dec.parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    } else {
                        None
                    }
                }
            };
            if let Some(rep) = decoded {
                out.push_str(&rep);
                i += rel_semi + 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn extract_html_attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower.find(&needle)?;
    let rest = attrs[pos + needle.len()..].trim_start();
    if let Some(after_q) = rest.strip_prefix('"') {
        let end = after_q.find('"')?;
        Some(decode_html_entities(&after_q[..end]))
    } else if let Some(after_q) = rest.strip_prefix('\'') {
        let end = after_q.find('\'')?;
        Some(decode_html_entities(&after_q[..end]))
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        Some(decode_html_entities(&rest[..end]))
    }
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let mut in_single = false;
    let mut in_double = false;
    for (rel, ch) in s[start..].char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '>' if !in_single && !in_double => return Some(start + rel),
            _ => {}
        }
    }
    None
}

fn find_closing_tag(s: &str, after_open: usize, tag_name: &str) -> Option<(usize, usize)> {
    let mut depth = 1usize;
    let mut i = after_open;
    while let Some(rel_lt) = s[i..].find('<') {
        let lt = i + rel_lt;
        let Some(gt) = find_tag_end(s, lt) else {
            break;
        };
        let inside = s[lt + 1..gt].trim();
        if let Some(rest) = inside.strip_prefix('/') {
            let name = rest
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            if name.eq_ignore_ascii_case(tag_name) {
                depth -= 1;
                if depth == 0 {
                    return Some((lt, gt + 1));
                }
            }
        } else if !inside.starts_with('!') && !inside.ends_with('/') {
            let name = inside
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            if name.eq_ignore_ascii_case(tag_name) {
                depth += 1;
            }
        }
        i = gt + 1;
    }
    None
}

fn render_inline_html(fragment: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < fragment.len() {
        let Some(rel_lt) = fragment[i..].find('<') else {
            out.push_str(&decode_html_entities(&fragment[i..]));
            break;
        };
        if rel_lt > 0 {
            out.push_str(&decode_html_entities(&fragment[i..i + rel_lt]));
        }
        let lt = i + rel_lt;
        let Some(gt) = find_tag_end(fragment, lt) else {
            out.push_str(&decode_html_entities(&fragment[lt..]));
            break;
        };
        let inside = fragment[lt + 1..gt].trim();
        let after_open = gt + 1;

        if inside.starts_with("!--") || inside.starts_with('!') {
            i = after_open;
            continue;
        }
        if inside.starts_with('/') {
            i = after_open;
            continue;
        }
        let mut split = inside.splitn(2, |c: char| c.is_whitespace() || c == '/');
        let tag = split.next().unwrap_or("").to_ascii_lowercase();
        let attrs = split.next().unwrap_or("");

        match tag.as_str() {
            "br" => {
                out.push(' ');
                i = after_open;
            }
            "a" => {
                if let Some((close_s, close_e)) = find_closing_tag(fragment, after_open, "a") {
                    let inner = render_inline_html(&fragment[after_open..close_s]);
                    let label = collapse_ws(&inner);
                    if let Some(href) = extract_html_attr(attrs, "href")
                        && !href.trim().is_empty()
                        && !href.trim().to_ascii_lowercase().starts_with("javascript:")
                    {
                        if label.is_empty() {
                            out.push_str(&href);
                        } else {
                            out.push_str(&format!("[{label}]({href})"));
                        }
                    } else {
                        out.push_str(&label);
                    }
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            "strong" | "b" => {
                if let Some((close_s, close_e)) = find_closing_tag(fragment, after_open, &tag) {
                    let inner = collapse_ws(&render_inline_html(&fragment[after_open..close_s]));
                    if !inner.is_empty() {
                        out.push_str(&format!("**{inner}**"));
                    }
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            "em" | "i" => {
                if let Some((close_s, close_e)) = find_closing_tag(fragment, after_open, &tag) {
                    let inner = collapse_ws(&render_inline_html(&fragment[after_open..close_s]));
                    if !inner.is_empty() {
                        out.push_str(&format!("*{inner}*"));
                    }
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            "code" => {
                if let Some((close_s, close_e)) = find_closing_tag(fragment, after_open, "code") {
                    let inner = collapse_ws(&render_inline_html(&fragment[after_open..close_s]));
                    if !inner.is_empty() {
                        out.push_str(&format!("`{inner}`"));
                    }
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            "del" | "s" | "strike" => {
                if let Some((close_s, close_e)) = find_closing_tag(fragment, after_open, &tag) {
                    let inner = collapse_ws(&render_inline_html(&fragment[after_open..close_s]));
                    if !inner.is_empty() {
                        out.push_str(&format!("~~{inner}~~"));
                    }
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            "script" | "style" => {
                if let Some((_, close_e)) = find_closing_tag(fragment, after_open, &tag) {
                    i = close_e;
                } else {
                    i = after_open;
                }
            }
            _ => {
                i = after_open;
            }
        }
    }
    out
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn convert_html_table(table_inner: &str) -> Option<String> {
    let mut rows: Vec<(bool, Vec<String>)> = Vec::new();
    let mut i = 0usize;
    while let Some(rel_lt) = table_inner[i..].find('<') {
        let lt = i + rel_lt;
        let Some(gt) = find_tag_end(table_inner, lt) else {
            break;
        };
        let inside = table_inner[lt + 1..gt].trim();
        let tag = inside
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if tag.eq_ignore_ascii_case("tr")
            && let Some((tr_close_s, tr_close_e)) = find_closing_tag(table_inner, gt + 1, "tr")
        {
            let tr_inner = &table_inner[gt + 1..tr_close_s];
            let mut cells = Vec::new();
            let mut is_header_row = false;
            let mut j = 0usize;
            while let Some(c_rel) = tr_inner[j..].find('<') {
                let c_lt = j + c_rel;
                let Some(c_gt) = find_tag_end(tr_inner, c_lt) else {
                    break;
                };
                let c_inside = tr_inner[c_lt + 1..c_gt].trim();
                let c_tag = c_inside
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if (c_tag == "th" || c_tag == "td")
                    && let Some((cs, ce)) = find_closing_tag(tr_inner, c_gt + 1, &c_tag)
                {
                    if c_tag == "th" {
                        is_header_row = true;
                    }
                    let txt = collapse_ws(&render_inline_html(&tr_inner[c_gt + 1..cs]))
                        .replace('|', "\\|");
                    cells.push(txt);
                    j = ce;
                    continue;
                }
                j = c_gt + 1;
            }
            if !cells.is_empty() {
                rows.push((is_header_row, cells));
            }
            i = tr_close_e;
            continue;
        }
        i = gt + 1;
    }

    if rows.is_empty() {
        return None;
    }
    let col_count = rows.iter().map(|(_, r)| r.len()).max().unwrap_or(1).max(1);
    let mut raw = String::new();
    let header_cells = &rows[0].1;
    raw.push('|');
    for c in 0..col_count {
        let cell = header_cells.get(c).map(String::as_str).unwrap_or("");
        raw.push_str(&format!(" {cell} |"));
    }
    raw.push('\n');
    raw.push('|');
    for _ in 0..col_count {
        raw.push_str(" --- |");
    }
    raw.push('\n');
    for (_, cells) in rows.iter().skip(1) {
        raw.push('|');
        for c in 0..col_count {
            let cell = cells.get(c).map(String::as_str).unwrap_or("");
            raw.push_str(&format!(" {cell} |"));
        }
        raw.push('\n');
    }
    Some(
        crate::editor_tools::format_gfm_table_at_cursor(&raw, 0)
            .map(|(f, _, _)| f)
            .unwrap_or(raw),
    )
}

/// Converts rich clipboard HTML containing tables (`<table>`) or hyperlinks (`<a href=...>`)
/// into clean GFM Markdown. Returns `None` for plain text / code snippets so normal paste
/// remains untouched.
pub fn html_to_smart_markdown(raw_html: &str) -> Option<String> {
    let frag = extract_cf_html_fragment(raw_html).trim();
    if frag.is_empty() {
        return None;
    }
    let lower = frag.to_ascii_lowercase();
    // Only engage Smart Paste when HTML contains genuine structured tables or hyperlinks!
    let has_table = lower.contains("<table");
    let has_link = lower.contains("<a ") && lower.contains("href=");
    if !has_table && !has_link {
        return None;
    }

    let mut blocks: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut inline_buf = String::new();

    let flush_inline = |buf: &mut String, blocks: &mut Vec<String>| {
        let cleaned = collapse_ws(&render_inline_html(buf));
        if !cleaned.is_empty() {
            blocks.push(cleaned);
        }
        buf.clear();
    };

    while i < frag.len() {
        let Some(rel_lt) = frag[i..].find('<') else {
            inline_buf.push_str(&frag[i..]);
            break;
        };
        if rel_lt > 0 {
            inline_buf.push_str(&frag[i..i + rel_lt]);
        }
        let lt = i + rel_lt;
        let Some(gt) = find_tag_end(frag, lt) else {
            inline_buf.push_str(&frag[lt..]);
            break;
        };
        let inside = frag[lt + 1..gt].trim();
        let after_open = gt + 1;
        let tag = inside
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        match tag.as_str() {
            "table" => {
                flush_inline(&mut inline_buf, &mut blocks);
                if let Some((cs, ce)) = find_closing_tag(frag, after_open, "table") {
                    if let Some(md_table) = convert_html_table(&frag[after_open..cs]) {
                        blocks.push(md_table.trim_end().to_string());
                    }
                    i = ce;
                } else {
                    i = after_open;
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                flush_inline(&mut inline_buf, &mut blocks);
                let level = tag[1..].parse::<usize>().unwrap_or(1);
                if let Some((cs, ce)) = find_closing_tag(frag, after_open, &tag) {
                    let text = collapse_ws(&render_inline_html(&frag[after_open..cs]));
                    if !text.is_empty() {
                        blocks.push(format!("{} {text}", "#".repeat(level)));
                    }
                    i = ce;
                } else {
                    i = after_open;
                }
            }
            "ul" | "ol" => {
                flush_inline(&mut inline_buf, &mut blocks);
                let ordered = tag == "ol";
                if let Some((cs, ce)) = find_closing_tag(frag, after_open, &tag) {
                    let list_inner = &frag[after_open..cs];
                    let mut list_lines = Vec::new();
                    let mut j = 0usize;
                    let mut idx = 1usize;
                    while let Some(li_rel) = list_inner[j..].find('<') {
                        let li_lt = j + li_rel;
                        let Some(li_gt) = find_tag_end(list_inner, li_lt) else {
                            break;
                        };
                        let li_tag = list_inner[li_lt + 1..li_gt]
                            .trim()
                            .split(|c: char| c.is_whitespace() || c == '/')
                            .next()
                            .unwrap_or("");
                        if li_tag.eq_ignore_ascii_case("li")
                            && let Some((ls, le)) = find_closing_tag(list_inner, li_gt + 1, "li")
                        {
                            let txt = collapse_ws(&render_inline_html(&list_inner[li_gt + 1..ls]));
                            if !txt.is_empty() {
                                if ordered {
                                    list_lines.push(format!("{idx}. {txt}"));
                                    idx += 1;
                                } else {
                                    list_lines.push(format!("- {txt}"));
                                }
                            }
                            j = le;
                            continue;
                        }
                        j = li_gt + 1;
                    }
                    if !list_lines.is_empty() {
                        blocks.push(list_lines.join("\n"));
                    }
                    i = ce;
                } else {
                    i = after_open;
                }
            }
            "p" | "div" => {
                if !inside.starts_with('/') {
                    flush_inline(&mut inline_buf, &mut blocks);
                }
                i = after_open;
            }
            "script" | "style" => {
                if let Some((_, ce)) = find_closing_tag(frag, after_open, &tag) {
                    i = ce;
                } else {
                    i = after_open;
                }
            }
            _ => {
                inline_buf.push_str(&frag[lt..after_open]);
                i = after_open;
            }
        }
    }
    flush_inline(&mut inline_buf, &mut blocks);

    let result = blocks.join("\n\n");
    if result.trim().is_empty() {
        None
    } else {
        Some(result)
    }
}

fn format_utc_compact(unix_secs: u64) -> String {
    // Civil date conversion (Howard Hinnant's algorithm) -> YYYYMMDD-HHMMSS
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

/// Decodes a Windows `CF_DIB` / `BITMAPINFOHEADER` memory block into PNG bytes.
pub fn dib_bytes_to_png(dib: &[u8]) -> Result<Vec<u8>, String> {
    if dib.len() < 40 {
        return Err("Clipboard DIB header too small".to_string());
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().unwrap()) as usize;
    let width_i32 = i32::from_le_bytes(dib[4..8].try_into().unwrap());
    let height_i32 = i32::from_le_bytes(dib[8..12].try_into().unwrap());
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().unwrap());
    let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());
    let clr_used = u32::from_le_bytes(dib[32..36].try_into().unwrap()) as usize;

    if width_i32 <= 0 || height_i32 == 0 {
        return Err("Invalid clipboard image dimensions".to_string());
    }
    let width = width_i32 as usize;
    let height = height_i32.unsigned_abs() as usize;
    let bottom_up = height_i32 > 0;
    if width > 16_384 || height > 16_384 {
        return Err("Clipboard image exceeds maximum supported dimensions".to_string());
    }

    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    if compression != BI_RGB && compression != BI_BITFIELDS {
        return Err(format!(
            "Unsupported clipboard DIB compression mode ({compression})"
        ));
    }

    let extra_masks = if compression == BI_BITFIELDS && header_size == 40 {
        12
    } else {
        0
    };
    let palette_bytes = if bit_count <= 8 {
        let entries = if clr_used == 0 {
            1usize << bit_count
        } else {
            clr_used
        };
        entries * 4
    } else {
        clr_used * 4
    };
    let pixels_offset = header_size + extra_masks + palette_bytes;
    if pixels_offset >= dib.len() {
        return Err("Clipboard DIB pixel offset out of range".to_string());
    }
    let pixels = &dib[pixels_offset..];

    let bytes_per_pixel = match bit_count {
        24 => 3usize,
        32 => 4usize,
        other => {
            return Err(format!(
                "Unsupported clipboard bitmap bit depth ({other}-bit)"
            ));
        }
    };
    let row_stride = (width * bytes_per_pixel).div_ceil(4) * 4;
    if pixels.len() < row_stride * height {
        return Err("Clipboard DIB pixel buffer truncated".to_string());
    }

    let mut rgba = vec![0u8; width * height * 4];
    let mut any_non_zero_alpha = false;
    for y in 0..height {
        let src_y = if bottom_up { height - 1 - y } else { y };
        let src_row = &pixels[src_y * row_stride..(src_y + 1) * row_stride];
        let dst_row = &mut rgba[y * width * 4..(y + 1) * width * 4];
        for x in 0..width {
            let s = x * bytes_per_pixel;
            let d = x * 4;
            dst_row[d] = src_row[s + 2]; // R
            dst_row[d + 1] = src_row[s + 1]; // G
            dst_row[d + 2] = src_row[s]; // B
            let a = if bytes_per_pixel == 4 {
                let alpha = src_row[s + 3];
                if alpha != 0 {
                    any_non_zero_alpha = true;
                }
                alpha
            } else {
                255
            };
            dst_row[d + 3] = a;
        }
    }

    // Many Windows apps (including GDI bitmaps) leave the 4th byte as 0 for opaque 32-bit RGBX.
    if bytes_per_pixel == 4 && !any_non_zero_alpha {
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }

    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&rgba, width as u32, height as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out)
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::dib_bytes_to_png;

    type Hwnd = *mut c_void;
    type Handle = *mut c_void;

    const CF_DIB: u32 = 8;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(h_wnd_new_owner: Hwnd) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
        fn GetClipboardData(u_format: u32) -> Handle;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(h_mem: Handle) -> *mut c_void;
        fn GlobalUnlock(h_mem: Handle) -> i32;
        fn GlobalSize(h_mem: Handle) -> usize;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    unsafe fn read_global_bytes(format: u32) -> Option<Vec<u8>> {
        let handle = unsafe { GetClipboardData(format) };
        if handle.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(handle) };
        if size == 0 {
            return None;
        }
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) }.to_vec();
        unsafe {
            GlobalUnlock(handle);
        }
        Some(bytes)
    }

    pub fn read_png() -> Result<Option<Vec<u8>>, String> {
        let png_name: Vec<u16> = "PNG\0".encode_utf16().collect();
        let cf_png = unsafe { RegisterClipboardFormatW(png_name.as_ptr()) };

        let has_png = cf_png != 0 && unsafe { IsClipboardFormatAvailable(cf_png) != 0 };
        let has_dib = unsafe { IsClipboardFormatAvailable(CF_DIB) != 0 };
        if !has_png && !has_dib {
            return Ok(None);
        }

        if unsafe { OpenClipboard(null_mut()) } == 0 {
            return Err("Could not open Windows clipboard".to_string());
        }
        let _guard = ClipboardGuard;

        if has_png
            && let Some(raw_png) = unsafe { read_global_bytes(cf_png) }
            && raw_png.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Ok(Some(raw_png));
        }

        if has_dib
            && let Some(dib) = unsafe { read_global_bytes(CF_DIB) }
        {
            return dib_bytes_to_png(&dib).map(Some);
        }

        Ok(None)
    }

    pub fn read_html() -> Option<String> {
        let html_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        let cf_html = unsafe { RegisterClipboardFormatW(html_name.as_ptr()) };
        if cf_html == 0 || unsafe { IsClipboardFormatAvailable(cf_html) == 0 } {
            return None;
        }
        if unsafe { OpenClipboard(null_mut()) } == 0 {
            return None;
        }
        let _guard = ClipboardGuard;
        let bytes = unsafe { read_global_bytes(cf_html) }?;
        let trimmed = match bytes.iter().position(|&b| b == 0) {
            Some(nul) => &bytes[..nul],
            None => &bytes[..],
        };
        String::from_utf8(trimmed.to_vec()).ok()
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn read_png() -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    pub fn read_html() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_24bit_bottom_up_dib_to_valid_png() {
        // 2x2 24-bit BGR DIB (row stride = 8 bytes with 2 bytes padding per row)
        let mut dib = vec![0u8; 40 + 16];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
        dib[4..8].copy_from_slice(&2i32.to_le_bytes()); // biWidth
        dib[8..12].copy_from_slice(&2i32.to_le_bytes()); // biHeight (bottom-up)
        dib[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib[14..16].copy_from_slice(&24u16.to_le_bytes()); // biBitCount
        // Bottom row: red (BGR = 0,0,255), green (0,255,0)
        dib[40..46].copy_from_slice(&[0, 0, 255, 0, 255, 0]);
        // Top row: blue (255,0,0), white (255,255,255)
        dib[48..54].copy_from_slice(&[255, 0, 0, 255, 255, 255]);

        let png = dib_bytes_to_png(&dib).expect("DIB should encode to PNG");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() > 40);
    }

    #[test]
    fn converts_rich_html_tables_and_links_to_clean_gfm_and_skips_plain_text() {
        let html_table = "\
Version:0.9\r\n\
StartHTML:00000000\r\n\
<!--StartFragment-->\
<table><thead><tr><th>Service</th><th>Docs</th></tr></thead>\
<tbody><tr><td><strong>VMD</strong></td><td><a href=\"https://thomasrohde.github.io/vmd/\">Manual</a></td></tr>\
<tr><td>OKF</td><td>Specs &amp; <code>v0.2</code></td></tr></tbody></table>\
<!--EndFragment-->";
        let md = html_to_smart_markdown(html_table).expect("should convert HTML table");
        assert!(md.contains("| Service | Docs"));
        assert!(md.contains("| **VMD** | [Manual](https://thomasrohde.github.io/vmd/) |"));
        assert!(md.contains("| OKF     | Specs & `v0.2`"));

        let html_links = "<p>Read <a href=\"https://example.com\">Example</a> &mdash; fast!</p>";
        let md_links = html_to_smart_markdown(html_links).expect("should convert HTML link");
        assert_eq!(md_links, "Read [Example](https://example.com) — fast!");

        // Plain code/prose without tables or links returns None so regular paste is untouched
        let plain = "<pre><code>fn main() {}</code></pre>";
        assert_eq!(html_to_smart_markdown(plain), None);
    }
}
