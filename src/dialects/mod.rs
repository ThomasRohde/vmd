pub mod external;
pub mod graphviz;
pub mod latex;
pub mod obsidian;
pub mod okf;

use std::sync::{Arc, OnceLock};

use merman::svg::export::bundled_font_data;

use crate::diagrams::DiagramRenderResult;
use crate::diagrams::mermaid::MermaidBackend;
use crate::markdown::DiagramDialect;
use crate::state::{MermaidPreset, VmdSettings};

/// Per-parse dialect toggles controlled from Settings (`dialects.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DialectOptions {
    pub latex_math: bool,
    pub graphviz_dot: bool,
    pub obsidian_wikilinks: bool,
    pub obsidian_callouts: bool,
    pub okf: bool,
    pub external_plugins: bool,
}

impl Default for DialectOptions {
    fn default() -> Self {
        Self {
            latex_math: true,
            graphviz_dot: true,
            obsidian_wikilinks: true,
            obsidian_callouts: true,
            okf: true,
            external_plugins: false,
        }
    }
}

impl From<&VmdSettings> for DialectOptions {
    fn from(s: &VmdSettings) -> Self {
        Self {
            latex_math: s.dialect_latex_math,
            graphviz_dot: s.dialect_graphviz_dot,
            obsidian_wikilinks: s.dialect_obsidian_wikilinks,
            obsidian_callouts: s.dialect_obsidian_callouts,
            okf: s.dialect_okf,
            external_plugins: s.dialect_external_plugins,
        }
    }
}

/// Shared rendering context passed to visual dialect backends.
#[derive(Debug, Clone, Copy)]
pub struct RenderContext {
    pub dark_mode: bool,
    pub mermaid_preset: MermaidPreset,
    pub scale: f32,
    pub external_plugins: bool,
}

impl RenderContext {
    pub fn new(dark_mode: bool, mermaid_preset: MermaidPreset, scale: f32) -> Self {
        Self {
            dark_mode,
            mermaid_preset,
            scale,
            external_plugins: false,
        }
    }
}

/// Lazily initialized shared font database for SVG text rasterization (`usvg` / `resvg`).
/// Includes Merman's bundled sans/mono fonts plus OS system fonts so Graphviz & plugin SVGs
/// always render sharp text without requiring external tools.
pub fn shared_svg_fontdb() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        for bytes in bundled_font_data() {
            db.load_font_data(bytes.to_vec());
        }
        db.load_system_fonts();
        db.set_sans_serif_family("Segoe UI");
        db.set_monospace_family("Cascadia Code");
        Arc::new(db)
    })
    .clone()
}

/// Shared pure-Rust SVG -> HiDPI PNG rasterizer used by LaTeX Math, Graphviz DOT, and
/// external SVG dialect plugins. Returns PNG bytes plus CSS logical dimensions.
pub fn rasterize_svg_to_png(
    svg: &str,
    scale: f32,
    pad_px: f32,
) -> Result<DiagramRenderResult, String> {
    let clamped_scale = scale.clamp(0.5, 4.0);
    let mut opt = usvg::Options::default();
    opt.font_family = "Segoe UI".to_string();
    opt.fontdb = shared_svg_fontdb();

    let tree =
        usvg::Tree::from_str(svg, &opt).map_err(|e| format!("SVG parse failed: {e}"))?;
    let size = tree.size();
    let logical_w = (size.width() + pad_px * 2.0).max(16.0);
    let logical_h = (size.height() + pad_px * 2.0).max(16.0);

    // Cap maximum raster size to prevent OOM on extreme graphs while keeping crisp HiDPI output.
    const MAX_DIM: f32 = 4096.0;
    let max_scale_w = MAX_DIM / logical_w;
    let max_scale_h = MAX_DIM / logical_h;
    let eff_scale = clamped_scale.min(max_scale_w).min(max_scale_h).max(0.25);

    let px_w = (logical_w * eff_scale).ceil().max(1.0) as u32;
    let px_h = (logical_h * eff_scale).ceil().max(1.0) as u32;

    let mut pixmap = tiny_skia::Pixmap::new(px_w, px_h)
        .ok_or_else(|| format!("Failed to allocate {px_w}x{px_h} raster surface"))?;

    let transform = tiny_skia::Transform::from_scale(eff_scale, eff_scale)
        .pre_translate(pad_px, pad_px);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let png_bytes = pixmap
        .encode_png()
        .map_err(|e| format!("PNG encode failed: {e}"))?;

    Ok(DiagramRenderResult {
        png_bytes,
        logical_width: logical_w,
        logical_height: logical_h,
    })
}

/// Dispatches synchronous PNG rendering for any visual dialect (`Mermaid`, `GraphvizDot`,
/// `LatexMath`, or opt-in `External`). Always invoke on a background worker thread in GUI mode.
pub fn render_visual_dialect_png(
    dialect: &DiagramDialect,
    source: &str,
    ctx: &RenderContext,
) -> Result<DiagramRenderResult, String> {
    match dialect {
        DiagramDialect::Mermaid => {
            let backend = MermaidBackend;
            backend.render_png_configured(source, ctx.mermaid_preset, ctx.dark_mode, ctx.scale)
        }
        DiagramDialect::GraphvizDot(engine) => {
            graphviz::render_graphviz_png(source, engine, ctx.dark_mode, ctx.scale)
        }
        DiagramDialect::LatexMath => latex::render_display_png(source, ctx.dark_mode, ctx.scale),
        DiagramDialect::Custom(name) => {
            if let Some(plugin) = external::find_external_plugin(name, ctx.external_plugins) {
                external::render_external_plugin_png(&plugin, source, ctx.dark_mode, ctx.scale)
            } else {
                Err(format!(
                    "External dialect `{name}` is not configured or external plugins are disabled in Settings."
                ))
            }
        }
    }
}

/// Dispatches synchronous SVG export for any visual dialect.
pub fn render_visual_dialect_svg(
    dialect: &DiagramDialect,
    source: &str,
    ctx: &RenderContext,
) -> Result<String, String> {
    match dialect {
        DiagramDialect::Mermaid => {
            let backend = MermaidBackend;
            backend.render_svg(source, ctx.dark_mode)
        }
        DiagramDialect::GraphvizDot(engine) => {
            graphviz::render_graphviz_svg(source, engine, ctx.dark_mode)
        }
        DiagramDialect::LatexMath => latex::render_display_svg(source, ctx.dark_mode),
        DiagramDialect::Custom(name) => {
            if let Some(plugin) = external::find_external_plugin(name, ctx.external_plugins) {
                external::render_external_plugin_svg(&plugin, source, ctx.dark_mode)
            } else {
                Err(format!(
                    "External dialect `{name}` is not configured or external plugins are disabled."
                ))
            }
        }
    }
}

/// Fast headless validation for `vmd validate` and MCP `vmd_validate`.
pub fn validate_visual_dialect(dialect: &DiagramDialect, source: &str) -> Result<(), String> {
    match dialect {
        DiagramDialect::Mermaid => {
            let backend = MermaidBackend;
            backend.render_svg(source, true).map(|_| ())
        }
        DiagramDialect::GraphvizDot(_) => graphviz::validate_graphviz(source),
        DiagramDialect::LatexMath => latex::validate_latex(source),
        DiagramDialect::Custom(_) => Ok(()),
    }
}
