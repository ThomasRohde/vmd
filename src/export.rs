//! Pure-Rust Standalone HTML, Rich-Copy (`CF_HTML`), and Print/PDF Exporter.
//!
//! Renders Markdown documents using VMD's own AST, Tree-sitter syntax highlighter,
//! pure-Rust Mermaid (`merman`), Graphviz DOT (`graphviz-pure`), LaTeX Math (`latex-rust`),
//! OKF Concept Cards, and active `VmdPalette` theme tokens.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::Hsla;
use gpui_kit::component::highlighter::HighlightTheme;

use crate::cli::heading_slug;
use crate::diagrams::render_diagram_svg_blocking;
use crate::dialects::DialectOptions;
use crate::dialects::latex::{is_complex_inline_math, latex_to_unicode_text, render_inline_svg};
use crate::dialects::okf::{OkfConceptMeta, OkfTrustTier, parse_okf_frontmatter};
use crate::markdown::{
    AlertKind, Block, BlockKind, ColumnAlign, FootnoteDef, Frontmatter, Inline, Table,
    highlight_code_block, language_label, parse_markdown_with_options,
};
use crate::state::{AppTheme, MermaidPreset, VmdSettings};
use crate::ui::VmdPalette;

/// Output target for headless or GUI document export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Pdf,
}

impl ExportFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "html" | "htm" => Some(Self::Html),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
        }
    }
}

/// Configuration controlling HTML/PDF/Rich-Clipboard export output.
#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub title: String,
    pub app_theme: AppTheme,
    pub mermaid_preset: MermaidPreset,
    pub reader_max_width: u16,
    pub viewer_font_size: u16,
    pub code_font_size: u16,
    pub dialect_options: DialectOptions,
    pub source_path: Option<PathBuf>,
    /// Emit a complete standalone `<!DOCTYPE html>` document (`true`) or an inline-styled
    /// HTML fragment suitable for `CF_HTML` clipboard pasting (`false`).
    pub standalone: bool,
    /// Render diagrams and page colors in light print mode (used for PDF export & Print).
    pub print_light: bool,
    /// Inline local relative images as `data:<mime>;base64,...` URIs for single-file portability.
    pub embed_local_images: bool,
}

impl ExportOptions {
    pub fn from_settings(
        settings: &VmdSettings,
        title: impl Into<String>,
        source_path: Option<PathBuf>,
    ) -> Self {
        Self {
            title: title.into(),
            app_theme: settings.app_theme,
            mermaid_preset: settings.mermaid_preset,
            reader_max_width: settings.reader_max_width,
            viewer_font_size: settings.viewer_font_size,
            code_font_size: settings.code_font_size,
            dialect_options: settings.dialect_options(),
            source_path,
            standalone: true,
            print_light: false,
            embed_local_images: true,
        }
    }

    pub fn for_rich_clipboard(
        settings: &VmdSettings,
        title: impl Into<String>,
        source_path: Option<PathBuf>,
    ) -> Self {
        let mut opts = Self::from_settings(settings, title, source_path);
        opts.standalone = false;
        opts.print_light = true;
        opts.app_theme = AppTheme::GitHubLight;
        opts.embed_local_images = false;
        opts
    }

    pub fn for_pdf(
        settings: &VmdSettings,
        title: impl Into<String>,
        source_path: Option<PathBuf>,
    ) -> Self {
        let mut opts = Self::from_settings(settings, title, source_path);
        opts.standalone = true;
        opts.print_light = true;
        opts.app_theme = AppTheme::GitHubLight;
        opts.embed_local_images = true;
        opts
    }
}

#[derive(Debug, Clone)]
pub struct ExportReport {
    pub html: String,
    pub diagrams_rendered: usize,
    pub diagrams_failed: usize,
    pub images_embedded: usize,
}

#[derive(Debug, Clone)]
pub struct PdfExportReport {
    pub output_path: PathBuf,
    pub bytes: usize,
    pub diagrams_rendered: usize,
    pub diagrams_failed: usize,
    pub images_embedded: usize,
    pub engine: String,
}

struct HtmlRenderState<'a> {
    opts: &'a ExportOptions,
    palette: VmdPalette,
    highlight_theme: Arc<HighlightTheme>,
    diagrams_rendered: usize,
    diagrams_failed: usize,
    images_embedded: usize,
    dark_mode: bool,
}

/// Renders Markdown into either a self-contained single-file HTML document (`opts.standalone`)
/// or a clean rich-text HTML fragment (`!opts.standalone`) with embedded SVG diagrams,
/// Tree-sitter syntax highlighting, callouts, OKF Concept Cards, and `@media print` CSS.
pub fn export_markdown_to_html(markdown: &str, opts: &ExportOptions) -> ExportReport {
    let effective_theme = if opts.print_light && opts.app_theme.is_dark() {
        AppTheme::GitHubLight
    } else {
        opts.app_theme
    };
    let palette = VmdPalette::for_theme(effective_theme);
    let dark_mode = palette.dark;
    let highlight_theme = if dark_mode {
        HighlightTheme::default_dark()
    } else {
        HighlightTheme::default_light()
    };

    let doc = parse_markdown_with_options(markdown, opts.dialect_options);
    let mut state = HtmlRenderState {
        opts,
        palette,
        highlight_theme,
        diagrams_rendered: 0,
        diagrams_failed: 0,
        images_embedded: 0,
        dark_mode,
    };

    let mut body = String::with_capacity(markdown.len().saturating_mul(2) + 1024);

    if let Some(fm) = &doc.frontmatter {
        let okf = if opts.dialect_options.okf {
            Some(parse_okf_frontmatter(fm))
        } else {
            None
        };
        if let Some(meta) = okf.filter(|m| m.is_okf_concept()) {
            render_okf_card_html(&meta, &state, &mut body);
        } else {
            render_frontmatter_html(fm, &state, &mut body);
        }
    }

    for block in &doc.blocks {
        render_block_html(block, &mut state, &mut body);
    }

    if !doc.footnotes.is_empty() {
        render_footnotes_html(&doc.footnotes, &mut state, &mut body);
    }

    let html = if opts.standalone {
        wrap_standalone_html(&body, &state)
    } else {
        body
    };

    ExportReport {
        html,
        diagrams_rendered: state.diagrams_rendered,
        diagrams_failed: state.diagrams_failed,
        images_embedded: state.images_embedded,
    }
}

/// Writes a self-contained HTML export to `out_path`, creating parent directories as needed.
pub fn export_markdown_to_html_file(
    markdown: &str,
    out_path: &Path,
    opts: &ExportOptions,
) -> Result<ExportReport, String> {
    let report = export_markdown_to_html(markdown, opts);
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create output directory {}: {e}", parent.display()))?;
    }
    std::fs::write(out_path, report.html.as_bytes())
        .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
    Ok(report)
}

/// Renders Markdown to print-ready standalone HTML and converts it to a vector PDF via
/// headless Microsoft Edge or Chrome (zero external runtime downloads on Windows 10/11).
pub fn export_markdown_to_pdf(
    markdown: &str,
    out_pdf: &Path,
    opts: &ExportOptions,
) -> Result<PdfExportReport, String> {
    let browser = find_headless_chromium().ok_or_else(|| {
        "No headless Chromium browser (Microsoft Edge or Google Chrome) found on this machine for PDF export. Export to HTML instead and print to PDF from your browser.".to_string()
    })?;

    let mut pdf_opts = opts.clone();
    pdf_opts.standalone = true;
    pdf_opts.print_light = true;
    pdf_opts.embed_local_images = true;
    if pdf_opts.app_theme.is_dark() {
        pdf_opts.app_theme = AppTheme::GitHubLight;
    }

    let report = export_markdown_to_html(markdown, &pdf_opts);
    if let Some(parent) = out_pdf.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create output directory {}: {e}", parent.display()))?;
    }

    let abs_out_pdf = absolutize_output_path(out_pdf);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_html = std::env::temp_dir().join(format!(
        "vmd-pdf-export-{}-{stamp}.html",
        std::process::id()
    ));
    let temp_profile = std::env::temp_dir().join(format!(
        "vmd-pdf-profile-{}-{stamp}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&temp_profile);
    std::fs::write(&temp_html, report.html.as_bytes())
        .map_err(|e| format!("Failed to write temporary HTML for PDF rendering: {e}"))?;

    struct TempCleanup(PathBuf, PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = TempCleanup(temp_html.clone(), temp_profile.clone());

    // Remove any previous PDF at the target path so we wait cleanly for the fresh render.
    let _ = std::fs::remove_file(&abs_out_pdf);

    let file_uri = path_to_file_uri(&temp_html);
    let out_arg = format!("--print-to-pdf={}", abs_out_pdf.display());
    let profile_arg = format!("--user-data-dir={}", temp_profile.display());

    let mut cmd = Command::new(&browser);
    cmd.stdin(std::process::Stdio::null())
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--no-pdf-header-footer",
        ])
        .arg(&profile_arg)
        .arg(&out_arg)
        .arg(&file_uri);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to launch {} for PDF export: {e}", browser.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "PDF renderer ({}) exited with status {}: {}",
            browser.display(),
            output.status,
            stderr.trim()
        ));
    }

    // On Windows, msedge.exe can act as a launcher process that exits 0 while its headless child
    // finishes flushing the PDF to disk. Keep temp_html alive and wait until the PDF completes.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut pdf_bytes: Option<Vec<u8>> = None;
    while std::time::Instant::now() < deadline {
        if let Ok(bytes) = std::fs::read(&abs_out_pdf)
            && bytes.starts_with(b"%PDF-")
            && bytes.windows(5).rev().take(64).any(|w| w == b"%%EOF")
        {
            pdf_bytes = Some(bytes);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    let Some(pdf_bytes) = pdf_bytes else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "PDF renderer ({}) did not produce a valid PDF within timeout{}",
            browser.display(),
            if stderr.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", stderr.trim())
            }
        ));
    };

    let engine = browser
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| browser.display().to_string());

    Ok(PdfExportReport {
        output_path: abs_out_pdf,
        bytes: pdf_bytes.len(),
        diagrams_rendered: report.diagrams_rendered,
        diagrams_failed: report.diagrams_failed,
        images_embedded: report.images_embedded,
        engine,
    })
}

/// Copies a rendered Markdown document to the OS clipboard as Windows `CF_HTML` ("HTML Format")
/// alongside `CF_UNICODETEXT` fallback so pasting into Word, Outlook, Confluence, Notion,
/// Teams, or Google Docs preserves rich headings, tables, callouts, and highlighted code.
pub fn copy_rich_html_to_clipboard(html_fragment: &str, plain_text: &str) -> Result<(), String> {
    let cf_html = format_cf_html_payload(html_fragment);
    clipboard_platform::write_cf_html_and_text(&cf_html, plain_text)
}

/// Builds the official Microsoft `CF_HTML` v0.9 byte-offset envelope for `fragment`.
pub fn format_cf_html_payload(fragment: &str) -> String {
    const PREFIX: &str = "<html>\r\n<body>\r\n<!--StartFragment-->";
    const SUFFIX: &str = "<!--EndFragment-->\r\n</body>\r\n</html>";
    // Fixed-width 10-digit header offsets:
    // Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n
    const HEADER_TEMPLATE_LEN: usize = 105;

    let start_html = HEADER_TEMPLATE_LEN;
    let start_fragment = start_html + PREFIX.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + SUFFIX.len();

    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    );
    debug_assert_eq!(header.len(), HEADER_TEMPLATE_LEN);

    let mut out = String::with_capacity(end_html);
    out.push_str(&header);
    out.push_str(PREFIX);
    out.push_str(fragment);
    out.push_str(SUFFIX);
    out
}

fn find_headless_chromium() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"),
        ];
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local_app);
            candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
            candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
        }
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
        for exe in ["msedge.exe", "chrome.exe", "chromium.exe"] {
            if let Some(found) = find_in_path(exe) {
                return Some(found);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        for exe in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
        ] {
            if let Some(found) = find_in_path(exe) {
                return Some(found);
            }
        }
        None
    }
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn absolutize_output_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

fn path_to_file_uri(path: &Path) -> String {
    let abs = absolutize_output_path(path);
    let raw = abs.to_string_lossy().replace('\\', "/");
    let stripped = raw.strip_prefix("//?/").unwrap_or(&raw);
    let encoded = percent_encode_uri_path(stripped);
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn percent_encode_uri_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    for b in path.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b':' => out.push(b as char),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

fn wrap_standalone_html(body: &str, state: &HtmlRenderState<'_>) -> String {
    let p = &state.palette;
    let max_w = state.opts.reader_max_width;
    let body_px = state.opts.viewer_font_size;
    let code_px = state.opts.code_font_size;

    let bg = hsla_to_css(p.editor_bg);
    let fg = hsla_to_css(p.fg);
    let fg_muted = hsla_to_css(p.fg_muted);
    let fg_heading = hsla_to_css(p.fg_heading);
    let accent = hsla_to_css(p.accent);
    let accent_soft = hsla_to_css(p.accent_soft);
    let link = hsla_to_css(p.link);
    let border = hsla_to_css(p.border);
    let border_subtle = hsla_to_css(p.border_subtle);
    let code_bg = hsla_to_css(p.code_bg);
    let code_header_bg = hsla_to_css(p.code_header_bg);
    let inline_code_bg = hsla_to_css(p.inline_code_bg);
    let inline_code_fg = hsla_to_css(p.inline_code_fg);
    let blockquote_bg = hsla_to_css(p.blockquote_bg);
    let table_header_bg = hsla_to_css(p.table_header_bg);
    let table_stripe_bg = hsla_to_css(p.table_stripe_bg);
    let diagram_bg = hsla_to_css(p.diagram_bg);
    let success = hsla_to_css(p.success);
    let warning = hsla_to_css(p.warning);
    let danger = hsla_to_css(p.danger);
    let review_accent = hsla_to_css(p.review_accent);

    let title_esc = escape_html(&state.opts.title);

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="VMD {vmd_ver}">
<title>{title_esc}</title>
<style>
:root {{
  --bg: {bg};
  --fg: {fg};
  --fg-muted: {fg_muted};
  --fg-heading: {fg_heading};
  --accent: {accent};
  --accent-soft: {accent_soft};
  --link: {link};
  --border: {border};
  --border-subtle: {border_subtle};
  --code-bg: {code_bg};
  --code-header-bg: {code_header_bg};
  --inline-code-bg: {inline_code_bg};
  --inline-code-fg: {inline_code_fg};
  --blockquote-bg: {blockquote_bg};
  --table-header-bg: {table_header_bg};
  --table-stripe-bg: {table_stripe_bg};
  --diagram-bg: {diagram_bg};
  --success: {success};
  --warning: {warning};
  --danger: {danger};
  --purple: {review_accent};
}}
* {{ box-sizing: border-box; }}
html, body {{
  margin: 0;
  padding: 0;
  background: var(--bg);
  color: var(--fg);
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Oxygen, Ubuntu, Cantarell, sans-serif;
  font-size: {body_px}px;
  line-height: 1.65;
  -webkit-font-smoothing: antialiased;
}}
main.vmd-doc {{
  max-width: {max_w}px;
  margin: 0 auto;
  padding: 36px 28px 72px;
}}
h1, h2, h3, h4, h5, h6 {{
  color: var(--fg-heading);
  line-height: 1.28;
  margin: 1.4em 0 0.55em;
  font-weight: 700;
  break-after: avoid;
}}
h1 {{ font-size: 2.0em; padding-bottom: 0.3em; border-bottom: 1px solid var(--border-subtle); margin-top: 0.2em; }}
h2 {{ font-size: 1.5em; padding-bottom: 0.22em; border-bottom: 1px solid var(--border-subtle); }}
h3 {{ font-size: 1.25em; }}
h4 {{ font-size: 1.08em; }}
p {{ margin: 0 0 0.9em; }}
a {{ color: var(--link); text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
hr {{ border: 0; border-top: 1px solid var(--border); margin: 1.6em 0; }}
code {{
  font-family: "Cascadia Code", "Fira Code", Consolas, "Courier New", monospace;
  font-size: 0.9em;
  background: var(--inline-code-bg);
  color: var(--inline-code-fg);
  padding: 0.14em 0.4em;
  border-radius: 4px;
}}
.vmd-code-block {{
  margin: 1em 0;
  border: 1px solid var(--border);
  border-radius: 8px;
  overflow: hidden;
  background: var(--code-bg);
  break-inside: avoid;
}}
.vmd-code-header {{
  padding: 5px 12px;
  background: var(--code-header-bg);
  border-bottom: 1px solid var(--border-subtle);
  color: var(--fg-muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.03em;
  text-transform: uppercase;
}}
.vmd-code-block pre {{
  margin: 0;
  padding: 12px 14px;
  overflow-x: auto;
  font-size: {code_px}px;
  line-height: 1.5;
}}
.vmd-code-block pre code {{
  background: transparent;
  color: inherit;
  padding: 0;
  font-size: inherit;
}}
blockquote {{
  margin: 1em 0;
  padding: 10px 16px;
  border-left: 4px solid var(--accent);
  background: var(--blockquote-bg);
  border-radius: 0 6px 6px 0;
}}
blockquote > :last-child {{ margin-bottom: 0; }}
.vmd-alert {{
  margin: 1em 0;
  padding: 10px 14px;
  border-left: 4px solid var(--alert-color, var(--accent));
  background: var(--blockquote-bg);
  border-radius: 0 6px 6px 0;
  break-inside: avoid;
}}
.vmd-alert-title {{
  font-weight: 700;
  color: var(--alert-color, var(--accent));
  margin-bottom: 4px;
  font-size: 0.92em;
}}
.vmd-alert > :last-child {{ margin-bottom: 0; }}
details.vmd-alert summary {{
  cursor: pointer;
  list-style: none;
  font-weight: 700;
  color: var(--alert-color, var(--accent));
}}
ul, ol {{ margin: 0.4em 0 0.9em; padding-left: 1.6em; }}
li {{ margin: 0.25em 0; }}
ul.vmd-task-list {{ list-style: none; padding-left: 0.4em; }}
li.vmd-task-item input[type="checkbox"] {{ margin-right: 0.5em; accent-color: var(--accent); }}
table {{
  width: 100%;
  border-collapse: collapse;
  margin: 1em 0;
  font-size: 0.94em;
}}
thead {{ background: var(--table-header-bg); }}
th, td {{
  border: 1px solid var(--border);
  padding: 7px 11px;
  text-align: left;
  vertical-align: top;
}}
tr {{ break-inside: avoid; }}
tbody tr:nth-child(even) {{ background: var(--table-stripe-bg); }}
figure.vmd-diagram {{
  margin: 1.1em 0;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--diagram-bg);
  text-align: center;
  break-inside: avoid;
}}
figure.vmd-diagram svg {{
  max-width: 100%;
  height: auto;
  display: inline-block;
}}
figure.vmd-diagram figcaption {{
  margin-top: 8px;
  font-size: 11px;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}}
.vmd-inline-math svg {{
  height: 1.2em;
  width: auto;
  vertical-align: -0.22em;
}}
.vmd-tag {{
  display: inline-block;
  padding: 1px 7px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 0.85em;
  font-weight: 500;
}}
.vmd-wikilink {{
  color: var(--link);
  border-bottom: 1px dashed var(--link);
}}
.vmd-okf-card, details.vmd-frontmatter {{
  margin: 0 0 1.4em;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--code-header-bg);
  break-inside: avoid;
}}
.vmd-okf-badges {{
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 8px;
}}
.vmd-badge {{
  display: inline-block;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  background: var(--accent-soft);
  color: var(--accent);
}}
.vmd-okf-title {{
  font-size: 1.25em;
  font-weight: 700;
  color: var(--fg-heading);
  margin: 0 0 4px;
}}
.vmd-okf-desc {{
  color: var(--fg-muted);
  margin: 0 0 8px;
  font-size: 0.94em;
}}
.vmd-okf-meta {{
  font-size: 0.85em;
  color: var(--fg-muted);
}}
img {{
  max-width: 100%;
  height: auto;
  border-radius: 6px;
}}
.vmd-footnotes {{
  margin-top: 2em;
  font-size: 0.9em;
  color: var(--fg-muted);
}}
@page {{
  margin: 16mm 14mm;
}}
@media print {{
  :root {{
    --bg: #ffffff;
    --fg: #1f2328;
    --fg-muted: #59636e;
    --fg-heading: #0d1117;
    --accent: #0969da;
    --accent-soft: #ddf4ff;
    --link: #0969da;
    --border: #d0d7de;
    --border-subtle: #e5e8ec;
    --code-bg: #f6f8fa;
    --code-header-bg: #eef2f6;
    --inline-code-bg: #eff1f3;
    --inline-code-fg: #a31515;
    --blockquote-bg: #f6f8fa;
    --table-header-bg: #f3f5f7;
    --table-stripe-bg: #fafbfc;
    --diagram-bg: #ffffff;
  }}
  html, body {{
    background: #ffffff !important;
    color: #1f2328 !important;
    font-size: 11pt;
  }}
  main.vmd-doc {{
    max-width: 100%;
    padding: 0;
  }}
  a {{
    color: #0969da;
  }}
  .vmd-code-block pre {{
    white-space: pre-wrap;
    word-break: break-word;
  }}
}}
</style>
</head>
<body>
<main class="vmd-doc">
{body}</main>
</body>
</html>
"#,
        vmd_ver = env!("CARGO_PKG_VERSION"),
    )
}

fn render_okf_card_html(meta: &OkfConceptMeta, state: &HtmlRenderState<'_>, out: &mut String) {
    if state.opts.standalone {
        out.push_str("<section class=\"vmd-okf-card\"><div class=\"vmd-okf-badges\">");
        if let Some(t) = &meta.concept_type {
            let _ = write!(
                out,
                "<span class=\"vmd-badge\">{}</span>",
                escape_html(&t.to_ascii_uppercase())
            );
        }
        if meta.status_explicit {
            let _ = write!(
                out,
                "<span class=\"vmd-badge\">status: {}</span>",
                escape_html(meta.status.as_str())
            );
        }
        if meta.trust_tier != OkfTrustTier::Unspecified {
            let _ = write!(
                out,
                "<span class=\"vmd-badge\">{}</span>",
                escape_html(meta.trust_tier.display_label())
            );
        }
        if meta.is_stale {
            out.push_str("<span class=\"vmd-badge\">STALE</span>");
        }
        out.push_str("</div>");
        if let Some(title) = &meta.title {
            let _ = write!(
                out,
                "<div class=\"vmd-okf-title\">{}</div>",
                escape_html(title)
            );
        }
        if let Some(desc) = &meta.description {
            let _ = write!(
                out,
                "<p class=\"vmd-okf-desc\">{}</p>",
                escape_html(desc)
            );
        }
        if !meta.tags.is_empty() {
            out.push_str("<div class=\"vmd-okf-badges\">");
            for tag in &meta.tags {
                let _ = write!(out, "<span class=\"vmd-tag\">#{}</span>", escape_html(tag));
            }
            out.push_str("</div>");
        }
        if !meta.sources.is_empty() {
            out.push_str("<div class=\"vmd-okf-meta\"><strong>Sources:</strong> ");
            for (idx, src) in meta.sources.iter().enumerate() {
                if idx > 0 {
                    out.push_str(" · ");
                }
                let label = src.title.as_deref().unwrap_or(src.id.as_str());
                if let Some(res) = &src.resource {
                    let _ = write!(
                        out,
                        "<a href=\"{}\">{}</a>",
                        escape_attr(res),
                        escape_html(label)
                    );
                } else {
                    out.push_str(&escape_html(label));
                }
            }
            out.push_str("</div>");
        }
        out.push_str("</section>\n");
    } else {
        // Inline-styled compact summary for rich clipboard paste
        out.push_str(
            "<div style=\"border:1px solid #d0d7de;border-radius:6px;padding:10px 14px;margin:0 0 14px;background:#f6f8fa;\">",
        );
        if let Some(title) = &meta.title {
            let _ = write!(
                out,
                "<div style=\"font-weight:700;font-size:1.1em;margin-bottom:4px;\">{}</div>",
                escape_html(title)
            );
        }
        if let Some(desc) = &meta.description {
            let _ = write!(
                out,
                "<div style=\"color:#59636e;font-size:0.92em;\">{}</div>",
                escape_html(desc)
            );
        }
        out.push_str("</div>\n");
    }
}

fn render_frontmatter_html(fm: &Frontmatter, state: &HtmlRenderState<'_>, out: &mut String) {
    if fm.entries.is_empty() {
        return;
    }
    if state.opts.standalone {
        out.push_str("<details class=\"vmd-frontmatter\"><summary><strong>Properties</strong></summary><table><tbody>");
        for (k, v) in &fm.entries {
            let _ = write!(
                out,
                "<tr><th>{}</th><td>{}</td></tr>",
                escape_html(k),
                escape_html(v)
            );
        }
        out.push_str("</tbody></table></details>\n");
    }
}

fn render_block_html(block: &Block, state: &mut HtmlRenderState<'_>, out: &mut String) {
    match &block.kind {
        BlockKind::Heading { level, inlines } => {
            let lvl = (*level).clamp(1, 6);
            let plain = Inline::plain_text(inlines);
            let slug = heading_slug(&plain);
            let _ = write!(out, "<h{lvl} id=\"{}\">", escape_attr(&slug));
            render_inlines_html(inlines, state, out);
            let _ = writeln!(out, "</h{lvl}>");
        }
        BlockKind::Paragraph(inlines) => {
            out.push_str("<p>");
            render_inlines_html(inlines, state, out);
            out.push_str("</p>\n");
        }
        BlockKind::BlockQuote(children) => {
            if state.opts.standalone {
                out.push_str("<blockquote>\n");
            } else {
                out.push_str(
                    "<blockquote style=\"border-left:4px solid #0969da;margin:10px 0;padding:6px 12px;background:#f6f8fa;\">\n",
                );
            }
            for child in children {
                render_block_html(child, state, out);
            }
            out.push_str("</blockquote>\n");
        }
        BlockKind::Alert {
            kind,
            title,
            foldable,
            blocks,
        } => {
            let color = alert_css_color(*kind, &state.palette);
            let heading = title
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| kind.label());
            if state.opts.standalone {
                if let Some(default_collapsed) = foldable {
                    let open_attr = if *default_collapsed { "" } else { " open" };
                    let _ = writeln!(
                        out,
                        "<details class=\"vmd-alert\" style=\"--alert-color:{color}\"{open_attr}><summary>{}</summary>",
                        escape_html(heading)
                    );
                    for child in blocks {
                        render_block_html(child, state, out);
                    }
                    out.push_str("</details>\n");
                } else {
                    let _ = writeln!(
                        out,
                        "<div class=\"vmd-alert\" style=\"--alert-color:{color}\"><div class=\"vmd-alert-title\">{}</div>",
                        escape_html(heading)
                    );
                    for child in blocks {
                        render_block_html(child, state, out);
                    }
                    out.push_str("</div>\n");
                }
            } else {
                let _ = writeln!(
                    out,
                    "<div style=\"border-left:4px solid {color};background:#f6f8fa;padding:8px 12px;margin:10px 0;\"><div style=\"font-weight:700;color:{color};margin-bottom:4px;\">{}</div>",
                    escape_html(heading)
                );
                for child in blocks {
                    render_block_html(child, state, out);
                }
                out.push_str("</div>\n");
            }
        }
        BlockKind::List {
            ordered,
            start,
            items,
        } => {
            let has_tasks = items.iter().any(|i| i.checked.is_some());
            if *ordered {
                if *start != 1 {
                    let _ = writeln!(out, "<ol start=\"{start}\">");
                } else {
                    out.push_str("<ol>\n");
                }
            } else if has_tasks && state.opts.standalone {
                out.push_str("<ul class=\"vmd-task-list\">\n");
            } else {
                out.push_str("<ul>\n");
            }
            for item in items {
                if let Some(checked) = item.checked {
                    if state.opts.standalone {
                        let checked_attr = if checked { " checked" } else { "" };
                        let _ = write!(
                            out,
                            "<li class=\"vmd-task-item\"><input type=\"checkbox\" disabled{checked_attr}>"
                        );
                    } else {
                        let glyph = if checked { "☑ " } else { "☐ " };
                        let _ = write!(out, "<li>{glyph}");
                    }
                } else {
                    out.push_str("<li>");
                }
                if item.blocks.len() == 1
                    && let BlockKind::Paragraph(inlines) = &item.blocks[0].kind
                {
                    render_inlines_html(inlines, state, out);
                } else {
                    for b in &item.blocks {
                        render_block_html(b, state, out);
                    }
                }
                out.push_str("</li>\n");
            }
            if *ordered {
                out.push_str("</ol>\n");
            } else {
                out.push_str("</ul>\n");
            }
        }
        BlockKind::CodeBlock { language, code } => {
            let highlighted = highlight_code_to_html(
                language.as_deref(),
                code,
                &state.highlight_theme,
            );
            let label = language_label(language.as_deref());
            if state.opts.standalone {
                out.push_str("<div class=\"vmd-code-block\">");
                if !label.is_empty() {
                    let _ = write!(
                        out,
                        "<div class=\"vmd-code-header\">{}</div>",
                        escape_html(&label)
                    );
                }
                let _ = writeln!(out, "<pre><code>{highlighted}</code></pre></div>");
            } else {
                let _ = writeln!(
                    out,
                    "<pre style=\"background:#f6f8fa;border:1px solid #d0d7de;border-radius:6px;padding:10px 12px;font-family:Consolas,monospace;font-size:13px;overflow-x:auto;\"><code>{highlighted}</code></pre>"
                );
            }
        }
        BlockKind::Diagram {
            dialect, source, ..
        } => {
            let diagram_dark = state.dark_mode && !state.opts.print_light;
            match render_diagram_svg_blocking(
                dialect,
                source,
                state.opts.mermaid_preset,
                diagram_dark,
                state.opts.dialect_options.external_plugins,
            ) {
                Ok(svg) => {
                    state.diagrams_rendered += 1;
                    let clean_svg = strip_xml_declaration(&svg);
                    if state.opts.standalone {
                        let _ = writeln!(
                            out,
                            "<figure class=\"vmd-diagram\">{clean_svg}<figcaption>{}</figcaption></figure>",
                            escape_html(&dialect.display_name())
                        );
                    } else {
                        let _ = writeln!(
                            out,
                            "<div style=\"margin:10px 0;text-align:center;\">{clean_svg}</div>"
                        );
                    }
                }
                Err(err) => {
                    state.diagrams_failed += 1;
                    let _ = writeln!(
                        out,
                        "<div class=\"vmd-code-block\"><div class=\"vmd-code-header\">{} (render error: {})</div><pre><code>{}</code></pre></div>",
                        escape_html(&dialect.display_name()),
                        escape_html(&err),
                        escape_html(source)
                    );
                }
            }
        }
        BlockKind::Table(table) => render_table_html(table, state, out),
        BlockKind::ThematicBreak => out.push_str("<hr>\n"),
        BlockKind::HtmlBlock(raw) => {
            // Preserve raw HTML safely as escaped code in rich clipboard; allow clean markup in standalone export
            if state.opts.standalone {
                out.push_str(raw);
                out.push('\n');
            } else {
                let _ = writeln!(out, "<pre>{}</pre>", escape_html(raw));
            }
        }
    }
}

fn render_table_html(table: &Table, state: &mut HtmlRenderState<'_>, out: &mut String) {
    let span_attrs = |r: usize, c: usize| -> String {
        let Some(sp) = table.span_at(r, c) else {
            return String::new();
        };
        let mut s = String::new();
        if sp.colspan > 1 {
            let _ = write!(s, " colspan=\"{}\"", sp.colspan);
        }
        if sp.rowspan > 1 {
            let _ = write!(s, " rowspan=\"{}\"", sp.rowspan);
        }
        s
    };
    if state.opts.standalone {
        out.push_str("<table>\n<thead><tr>");
    } else {
        out.push_str(
            "<table style=\"border-collapse:collapse;width:100%;margin:10px 0;\">\n<thead><tr style=\"background:#f3f5f7;\">",
        );
    }
    for (ci, cell) in table.headers.iter().enumerate() {
        if table.is_covered_non_anchor(0, ci) {
            continue;
        }
        let spans = span_attrs(0, ci);
        let align = align_style(table.alignments.get(ci).copied().unwrap_or(ColumnAlign::None));
        if state.opts.standalone {
            let _ = write!(out, "<th{spans}{align}>");
        } else {
            let _ = write!(
                out,
                "<th{spans} style=\"border:1px solid #d0d7de;padding:6px 10px;{}\">",
                align_css_prop(table.alignments.get(ci).copied().unwrap_or(ColumnAlign::None))
            );
        }
        render_inlines_html(cell, state, out);
        out.push_str("</th>");
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for (ri, row) in table.rows.iter().enumerate() {
        let grid_r = ri + 1;
        out.push_str("<tr>");
        for (ci, cell) in row.iter().enumerate() {
            if table.is_covered_non_anchor(grid_r, ci) {
                continue;
            }
            let spans = span_attrs(grid_r, ci);
            let col_align = table.alignments.get(ci).copied().unwrap_or(ColumnAlign::None);
            if state.opts.standalone {
                let _ = write!(out, "<td{spans}{}>", align_style(col_align));
            } else {
                let _ = write!(
                    out,
                    "<td{spans} style=\"border:1px solid #d0d7de;padding:6px 10px;{}\">",
                    align_css_prop(col_align)
                );
            }
            render_inlines_html(cell, state, out);
            out.push_str("</td>");
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n");
}

fn render_footnotes_html(
    footnotes: &[FootnoteDef],
    state: &mut HtmlRenderState<'_>,
    out: &mut String,
) {
    out.push_str("<section class=\"vmd-footnotes\"><hr><ol>\n");
    for f in footnotes {
        let _ = write!(out, "<li id=\"fn-{}\">", escape_attr(&f.label));
        for b in &f.blocks {
            render_block_html(b, state, out);
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ol></section>\n");
}

fn render_inlines_html(inlines: &[Inline], state: &mut HtmlRenderState<'_>, out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(t) => out.push_str(&escape_html(t)),
            Inline::Code(c) => {
                if state.opts.standalone {
                    let _ = write!(out, "<code>{}</code>", escape_html(c));
                } else {
                    let _ = write!(
                        out,
                        "<code style=\"background:#eff1f3;color:#a31515;padding:1px 4px;border-radius:3px;font-family:Consolas,monospace;\">{}</code>",
                        escape_html(c)
                    );
                }
            }
            Inline::Math(tex) => {
                if state.opts.standalone && is_complex_inline_math(tex) {
                    let dark = state.dark_mode && !state.opts.print_light;
                    if let Ok(svg) =
                        render_inline_svg(tex, dark, state.opts.viewer_font_size as i64)
                    {
                        let clean = strip_xml_declaration(&svg);
                        let _ = write!(out, "<span class=\"vmd-inline-math\">{clean}</span>");
                        continue;
                    }
                }
                let uni = latex_to_unicode_text(tex);
                let _ = write!(
                    out,
                    "<span class=\"vmd-math-unicode\">{}</span>",
                    escape_html(&uni)
                );
            }
            Inline::Strong(children) => {
                out.push_str("<strong>");
                render_inlines_html(children, state, out);
                out.push_str("</strong>");
            }
            Inline::Emphasis(children) => {
                out.push_str("<em>");
                render_inlines_html(children, state, out);
                out.push_str("</em>");
            }
            Inline::Strikethrough(children) => {
                out.push_str("<del>");
                render_inlines_html(children, state, out);
                out.push_str("</del>");
            }
            Inline::Link {
                url,
                title,
                children,
            } => {
                let title_attr = if title.is_empty() {
                    String::new()
                } else {
                    format!(" title=\"{}\"", escape_attr(title))
                };
                let _ = write!(out, "<a href=\"{}\"{title_attr}>", escape_attr(url));
                render_inlines_html(children, state, out);
                out.push_str("</a>");
            }
            Inline::Wikilink {
                target,
                anchor,
                alias,
            } => {
                let label = alias.clone().unwrap_or_else(|| {
                    if let Some(h) = anchor {
                        if target.is_empty() {
                            h.clone()
                        } else {
                            format!("{target} › {h}")
                        }
                    } else {
                        target.clone()
                    }
                });
                let _ = write!(
                    out,
                    "<span class=\"vmd-wikilink\">{}</span>",
                    escape_html(&label)
                );
            }
            Inline::Embed {
                target,
                alias_or_width,
                ..
            } => {
                if let Some(data_uri) = try_embed_local_image(target, state) {
                    let alt = alias_or_width.as_deref().unwrap_or(target);
                    let _ = write!(
                        out,
                        "<img src=\"{}\" alt=\"{}\">",
                        escape_attr(&data_uri),
                        escape_attr(alt)
                    );
                } else {
                    let label = alias_or_width.as_deref().unwrap_or(target);
                    let _ = write!(
                        out,
                        "<span class=\"vmd-wikilink\">{}</span>",
                        escape_html(label)
                    );
                }
            }
            Inline::Tag(tag) => {
                let _ = write!(out, "<span class=\"vmd-tag\">#{}</span>", escape_html(tag));
            }
            Inline::Image { url, alt } => {
                let src = try_embed_local_image(url, state).unwrap_or_else(|| url.clone());
                let _ = write!(
                    out,
                    "<img src=\"{}\" alt=\"{}\">",
                    escape_attr(&src),
                    escape_attr(alt)
                );
            }
            Inline::FootnoteRef(label) => {
                let _ = write!(
                    out,
                    "<sup><a href=\"#fn-{}\">[{}]</a></sup>",
                    escape_attr(label),
                    escape_html(label)
                );
            }
            Inline::SoftBreak => out.push(' '),
            Inline::HardBreak => out.push_str("<br>\n"),
        }
    }
}

fn try_embed_local_image(url: &str, state: &mut HtmlRenderState<'_>) -> Option<String> {
    if !state.opts.embed_local_images {
        return None;
    }
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let base_dir = state.opts.source_path.as_deref()?.parent()?;
    let rel = trimmed.strip_prefix("file:///").unwrap_or(trimmed);
    let candidate = if Path::new(rel).is_absolute() {
        PathBuf::from(rel)
    } else {
        base_dir.join(rel)
    };
    if !candidate.is_file() {
        return None;
    }
    let mime = match candidate
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => return None,
    };
    let bytes = std::fs::read(&candidate).ok()?;
    // Guard against accidentally embedding multi-hundred-MB files
    if bytes.len() > 25 * 1024 * 1024 {
        return None;
    }
    state.images_embedded += 1;
    let b64 = encode_base64(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

fn highlight_code_to_html(
    language: Option<&str>,
    code: &str,
    theme: &Arc<HighlightTheme>,
) -> String {
    let spans = highlight_code_block(language, code, theme);
    if spans.is_empty() {
        return escape_html(code);
    }
    let mut out = String::with_capacity(code.len().saturating_mul(2));
    let mut cursor = 0usize;
    for (range, style) in spans {
        let start = range.start.clamp(0, code.len());
        let end = range.end.clamp(start, code.len());
        if start >= end || end <= cursor {
            continue;
        }
        let eff_start = start.max(cursor);
        if !code.is_char_boundary(eff_start) || !code.is_char_boundary(end) {
            continue;
        }
        if eff_start > cursor {
            out.push_str(&escape_html(&code[cursor..eff_start]));
        }
        let mut css = String::new();
        if let Some(color) = style.color {
            let _ = write!(css, "color:{};", hsla_to_css(color));
        }
        if style.font_weight.is_some_and(|w| w.0 >= 600.0) {
            css.push_str("font-weight:600;");
        }
        if style.font_style == Some(gpui_kit::FontStyle::Italic) {
            css.push_str("font-style:italic;");
        }
        if css.is_empty() {
            out.push_str(&escape_html(&code[eff_start..end]));
        } else {
            let _ = write!(
                out,
                "<span style=\"{css}\">{}</span>",
                escape_html(&code[eff_start..end])
            );
        }
        cursor = end;
    }
    if cursor < code.len() {
        out.push_str(&escape_html(&code[cursor..]));
    }
    out
}

fn alert_css_color(kind: AlertKind, palette: &VmdPalette) -> String {
    match kind {
        AlertKind::Note | AlertKind::Info | AlertKind::Abstract | AlertKind::Todo => {
            hsla_to_css(palette.accent)
        }
        AlertKind::Tip | AlertKind::Success => hsla_to_css(palette.success),
        AlertKind::Important | AlertKind::Example | AlertKind::Question => {
            hsla_to_css(palette.review_accent)
        }
        AlertKind::Warning => hsla_to_css(palette.warning),
        AlertKind::Caution | AlertKind::Failure | AlertKind::Danger | AlertKind::Bug => {
            hsla_to_css(palette.danger)
        }
        AlertKind::Quote => hsla_to_css(palette.fg_muted),
    }
}

fn align_style(align: ColumnAlign) -> &'static str {
    match align {
        ColumnAlign::Center => " style=\"text-align:center\"",
        ColumnAlign::Right => " style=\"text-align:right\"",
        ColumnAlign::Left => " style=\"text-align:left\"",
        ColumnAlign::None => "",
    }
}

fn align_css_prop(align: ColumnAlign) -> &'static str {
    match align {
        ColumnAlign::Center => "text-align:center;",
        ColumnAlign::Right => "text-align:right;",
        ColumnAlign::Left | ColumnAlign::None => "text-align:left;",
    }
}

fn hsla_to_css(color: Hsla) -> String {
    let rgba = color.to_rgb();
    let r = (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    if rgba.a >= 0.995 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r},{g},{b},{:.3})", rgba.a.clamp(0.0, 1.0))
    }
}

fn strip_xml_declaration(svg: &str) -> &str {
    let trimmed = svg.trim_start();
    if let Some(rest) = trimmed.strip_prefix("<?xml")
        && let Some(end) = rest.find("?>")
    {
        return rest[end + 2..].trim_start();
    }
    trimmed
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

#[cfg(windows)]
mod clipboard_platform {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    type Hwnd = *mut c_void;
    type Handle = *mut c_void;

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(h_wnd_new_owner: Hwnd) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
        fn SetClipboardData(u_format: u32, h_mem: Handle) -> Handle;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> Handle;
        fn GlobalLock(h_mem: Handle) -> *mut c_void;
        fn GlobalUnlock(h_mem: Handle) -> i32;
        fn GlobalFree(h_mem: Handle) -> Handle;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    unsafe fn alloc_and_set(format: u32, bytes: &[u8]) -> Result<(), String> {
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if hmem.is_null() {
            return Err("GlobalAlloc failed while writing clipboard data".to_string());
        }
        let ptr = unsafe { GlobalLock(hmem) };
        if ptr.is_null() {
            unsafe {
                GlobalFree(hmem);
            }
            return Err("GlobalLock failed while writing clipboard data".to_string());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            GlobalUnlock(hmem);
            let res = SetClipboardData(format, hmem);
            if res.is_null() {
                GlobalFree(hmem);
                return Err(format!("SetClipboardData failed for format {format}"));
            }
        }
        Ok(())
    }

    pub fn write_cf_html_and_text(cf_html: &str, plain_text: &str) -> Result<(), String> {
        let fmt_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        let cf_html_fmt = unsafe { RegisterClipboardFormatW(fmt_name.as_ptr()) };
        if cf_html_fmt == 0 {
            return Err("RegisterClipboardFormatW(\"HTML Format\") failed".to_string());
        }

        if unsafe { OpenClipboard(null_mut()) } == 0 {
            return Err("Could not open Windows clipboard".to_string());
        }
        let _guard = ClipboardGuard;
        if unsafe { EmptyClipboard() } == 0 {
            return Err("EmptyClipboard failed".to_string());
        }

        let mut html_bytes = cf_html.as_bytes().to_vec();
        html_bytes.push(0);
        unsafe {
            alloc_and_set(cf_html_fmt, &html_bytes)?;
        }

        let wide: Vec<u16> = plain_text.encode_utf16().chain(std::iter::once(0)).collect();
        let wide_bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
        unsafe {
            alloc_and_set(CF_UNICODETEXT, &wide_bytes)?;
        }

        Ok(())
    }
}

#[cfg(not(windows))]
mod clipboard_platform {
    pub fn write_cf_html_and_text(_cf_html: &str, _plain_text: &str) -> Result<(), String> {
        Err("CF_HTML rich clipboard export is currently supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_html_bundles_theme_css_syntax_highlighting_okf_card_and_inline_svgs() {
        let md = r#"---
type: decision
title: Export Pipeline Architecture
description: Pure-Rust single-file HTML and vector PDF export.
status: stable
tags:
  - export
  - pure-rust
---

# Export Pipeline

> [!TIP]
> Works completely offline!

```rust
fn main() {
    println!("hello");
}
```

```mermaid
flowchart LR
    MD[Markdown] --> HTML[Standalone HTML]
```

$$E = mc^2$$

| Engine | Pure Rust |
| :--- | :---: |
| Mermaid | Yes |
"#;
        let opts = ExportOptions::from_settings(&VmdSettings::default(), "Export Pipeline", None);
        let report = export_markdown_to_html(md, &opts);

        assert!(report.html.starts_with("<!DOCTYPE html>"));
        assert!(report.html.contains("@media print"));
        assert!(report.html.contains("vmd-okf-card"));
        assert!(report.html.contains("Export Pipeline Architecture"));
        assert!(report.html.contains("vmd-alert"));
        assert!(report.html.contains("<svg"));
        assert!(report.html.contains("vmd-code-block"));
        assert!(report.html.contains("<span style=\"color:"));
        assert_eq!(report.diagrams_rendered, 2);
        assert_eq!(report.diagrams_failed, 0);
    }

    #[test]
    fn cf_html_envelope_has_exact_utf8_byte_offsets() {
        let frag = "<h1>Hello — VMD 🚀</h1><p>Rich paste</p>";
        let payload = format_cf_html_payload(frag);
        let start_html: usize = payload
            .lines()
            .find_map(|l| l.strip_prefix("StartHTML:"))
            .unwrap()
            .parse()
            .unwrap();
        let end_html: usize = payload
            .lines()
            .find_map(|l| l.strip_prefix("EndHTML:"))
            .unwrap()
            .parse()
            .unwrap();
        let start_frag: usize = payload
            .lines()
            .find_map(|l| l.strip_prefix("StartFragment:"))
            .unwrap()
            .parse()
            .unwrap();
        let end_frag: usize = payload
            .lines()
            .find_map(|l| l.strip_prefix("EndFragment:"))
            .unwrap()
            .parse()
            .unwrap();

        assert_eq!(end_html, payload.len());
        assert!(payload[start_html..end_html].starts_with("<html>"));
        assert!(payload[start_html..end_html].ends_with("</html>"));
        assert_eq!(&payload[start_frag..end_frag], frag);
    }

    #[test]
    fn base64_encoder_matches_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn standalone_html_embeds_local_png_as_data_uri() {
        let dir = std::env::temp_dir().join("vmd_export_img_test");
        let _ = std::fs::create_dir_all(&dir);
        let img_path = dir.join("tiny.png");
        let doc_path = dir.join("note.md");
        std::fs::write(&img_path, b"\x89PNG\r\n\x1a\ntest").unwrap();
        let md = "# Img\n\n![Tiny](tiny.png)\n";

        let opts = ExportOptions::from_settings(&VmdSettings::default(), "Img", Some(doc_path));
        let report = export_markdown_to_html(md, &opts);
        assert_eq!(report.images_embedded, 1);
        assert!(report.html.contains("data:image/png;base64,"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
