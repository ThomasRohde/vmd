use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use merman::svg::export::{NativeFontContext, NativeFontLimits, bundled_font_data};
use merman::theme::{Appearance, BuiltinPreset};
use merman::{OperationControl, PngRequest, Renderer};

use crate::state::MermaidPreset;

use super::{DiagramBackend, DiagramRenderResult};

/// Pure-Rust native Mermaid diagram backend powered by `merman`.
/// Zero external runtimes (no Node.js, no Chromium, no CLI tools).
/// Renderers and bundled fonts are lazily initialized on background worker threads
/// so cold open pays 0 ms.
pub struct MermaidBackend;

fn shared_font_context() -> Option<NativeFontContext> {
    static CTX: OnceLock<Option<NativeFontContext>> = OnceLock::new();
    CTX.get_or_init(|| {
        NativeFontContext::from_font_bytes(
            bundled_font_data(),
            NativeFontLimits::default(),
            &OperationControl::new(),
        )
        .ok()
    })
    .clone()
}

fn build_renderer(preset: BuiltinPreset, appearance: Appearance) -> Renderer {
    let mut builder = Renderer::builder().with_theme_preset(preset, Some(appearance));
    if let Some(fonts) = shared_font_context()
        && let Ok(with_fonts) = builder.with_native_font_context(fonts)
    {
        builder = with_fonts;
    } else {
        builder = Renderer::builder().with_theme_preset(preset, Some(appearance));
    }
    builder.build().unwrap_or_else(|_| Renderer::new())
}

fn with_cached_renderer<R>(
    preset: MermaidPreset,
    dark_mode: bool,
    f: impl FnOnce(&Renderer) -> R,
) -> R {
    static POOL: OnceLock<Mutex<HashMap<(MermaidPreset, bool), &'static Renderer>>> =
        OnceLock::new();
    let pool = POOL.get_or_init(|| Mutex::new(HashMap::new()));
    let renderer: &'static Renderer = {
        let mut guard = pool.lock().unwrap_or_else(|e| e.into_inner());
        *guard.entry((preset, dark_mode)).or_insert_with(|| {
            let appearance = if dark_mode {
                Appearance::Dark
            } else {
                Appearance::Light
            };
            Box::leak(Box::new(build_renderer(
                preset.to_merman_preset(),
                appearance,
            )))
        })
    };
    f(renderer)
}

impl MermaidBackend {
    pub fn render_png_configured(
        &self,
        source: &str,
        preset: MermaidPreset,
        dark_mode: bool,
        scale: f32,
    ) -> Result<DiagramRenderResult, String> {
        let clamped_scale = scale.clamp(0.5, 4.0);
        let output = with_cached_renderer(preset, dark_mode, |renderer| {
            let mut request = PngRequest::default().with_svg(renderer.default_svg_request());
            request.options.scale = clamped_scale;
            renderer.render_png_with(source, request, OperationControl::new())
        })
        .map_err(|err| err.to_string())?;

        let png_bytes = output.into_bytes();
        let (pixel_w, pixel_h) = read_png_dimensions(&png_bytes).unwrap_or((800, 400));

        let logical_w = (pixel_w as f32 / clamped_scale).max(60.0);
        let logical_h = (pixel_h as f32 / clamped_scale).max(40.0);

        Ok(DiagramRenderResult {
            png_bytes,
            logical_width: logical_w,
            logical_height: logical_h,
        })
    }

    pub fn render_png_with_scale(
        &self,
        source: &str,
        dark_mode: bool,
        scale: f32,
    ) -> Result<DiagramRenderResult, String> {
        self.render_png_configured(source, MermaidPreset::Studio, dark_mode, scale)
    }

    pub fn render_svg(&self, source: &str, dark_mode: bool) -> Result<String, String> {
        with_cached_renderer(MermaidPreset::Studio, dark_mode, |renderer| {
            renderer
                .render_svg(source)
                .map(|out| out.svg().to_string())
                .map_err(|err| err.to_string())
        })
    }
}

impl DiagramBackend for MermaidBackend {
    fn render_png(&self, source: &str, dark_mode: bool) -> Result<DiagramRenderResult, String> {
        self.render_png_with_scale(source, dark_mode, 2.0)
    }
}

/// Reads PNG width and height directly from the 24-byte PNG IHDR header in O(1) time.
fn read_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != PNG_SIG {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_mermaid_flowchart_pure_rust() {
        let backend = MermaidBackend;
        let res = backend
            .render_png("flowchart LR\n    A[Start] --> B[Fast VMD]", true)
            .expect("mermaid flowchart should render to PNG");
        assert!(res.png_bytes.len() > 100);
        assert!(res.logical_width > 40.0);
        assert!(res.logical_height > 20.0);
    }

    #[test]
    fn renders_mermaid_sequence_diagram_pure_rust() {
        let backend = MermaidBackend;
        let res = backend
            .render_png(
                "sequenceDiagram\n    Alice->>Bob: Hello\n    Bob-->>Alice: Hi!",
                false,
            )
            .expect("mermaid sequence diagram should render to PNG");
        assert!(res.png_bytes.len() > 100);
    }

    #[test]
    fn renders_all_diagrams_in_showcase_document() {
        let showcase = include_str!("../../examples/showcase.md");
        let doc = crate::markdown::parse_markdown(showcase);
        assert_eq!(doc.stats.diagram_count, 4); // 3 Mermaid + 1 Graphviz DOT
        assert!(doc.stats.math_count >= 2); // Display + inline LaTeX math
        assert!(doc.stats.wikilink_count >= 2);
        let mut rendered = 0;
        for block in &doc.blocks {
            if let crate::markdown::BlockKind::Diagram {
                dialect, source, ..
            } = &block.kind
            {
                let res = crate::diagrams::render_diagram_blocking(
                    dialect,
                    source,
                    MermaidPreset::Studio,
                    true,
                    2.0,
                    false,
                )
                .expect("showcase visual dialect block should render");
                assert!(res.png_bytes.len() > 100);
                rendered += 1;
            }
        }
        assert_eq!(rendered, 6); // 3 Mermaid + 1 Graphviz DOT + 2 Display LaTeX blocks
    }
}
