pub mod mermaid;

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};

use crate::dialects::RenderContext;
use crate::markdown::DiagramDialect;
use crate::state::MermaidPreset;

/// Output of a pure-Rust diagram / math visual dialect backend.
#[derive(Debug, Clone)]
pub struct DiagramRenderResult {
    pub png_bytes: Vec<u8>,
    pub logical_width: f32,
    pub logical_height: f32,
}

/// Extensible backend trait for pure-Rust diagram dialects.
pub trait DiagramBackend: Send + Sync {
    #[allow(dead_code)]
    fn render_png(&self, source: &str, dark_mode: bool) -> Result<DiagramRenderResult, String>;
}

/// Cache key combining diagram content hash, dialect hash, theme appearance, Mermaid preset, and scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiagramCacheKey {
    pub content_hash: u64,
    pub dialect_hash: u64,
    pub dark_mode: bool,
    pub preset: MermaidPreset,
    pub scale_tenths: u16,
}

impl DiagramCacheKey {
    pub fn new(
        dialect: &DiagramDialect,
        content_hash: u64,
        dark_mode: bool,
        preset: MermaidPreset,
        scale_tenths: u16,
    ) -> Self {
        let mut h = DefaultHasher::new();
        dialect.hash(&mut h);
        Self {
            content_hash,
            dialect_hash: h.finish(),
            dark_mode,
            preset: if matches!(dialect, DiagramDialect::Mermaid) {
                preset
            } else {
                MermaidPreset::Studio
            },
            scale_tenths,
        }
    }

    pub fn for_inline_math(tex: &str, dark_mode: bool, font_size: u16, scale_tenths: u16) -> Self {
        let mut h = DefaultHasher::new();
        "inline_math".hash(&mut h);
        tex.trim().hash(&mut h);
        font_size.hash(&mut h);
        Self {
            content_hash: h.finish(),
            dialect_hash: 0x1A7E_C0DE,
            dark_mode,
            preset: MermaidPreset::Studio,
            scale_tenths,
        }
    }
}

#[derive(Clone)]
pub struct RenderedDiagram {
    pub image: Arc<Image>,
    pub logical_width: f32,
    pub logical_height: f32,
}

#[derive(Clone)]
pub enum DiagramEntry {
    Loading,
    Ready(RenderedDiagram),
    Error(String),
}

/// Manages cached rendered diagrams & math blocks and tracks in-flight background renders
/// so each unique `(dialect, content_hash, theme)` is rendered at most once.
#[derive(Default)]
pub struct DiagramCache {
    entries: HashMap<DiagramCacheKey, DiagramEntry>,
    in_flight: HashSet<DiagramCacheKey>,
}

impl DiagramCache {
    pub fn get(&self, key: DiagramCacheKey) -> Option<&DiagramEntry> {
        self.entries.get(&key)
    }

    /// Marks a diagram as queued for background rendering. Returns `true` if the caller
    /// should spawn a background task, or `false` if it is already cached or in flight.
    pub fn begin_render(&mut self, key: DiagramCacheKey) -> bool {
        if matches!(
            self.entries.get(&key),
            Some(DiagramEntry::Ready(_) | DiagramEntry::Error(_))
        ) {
            return false;
        }
        if !self.in_flight.insert(key) {
            return false;
        }
        self.entries.insert(key, DiagramEntry::Loading);
        true
    }

    pub fn finish_render(
        &mut self,
        key: DiagramCacheKey,
        result: Result<DiagramRenderResult, String>,
    ) {
        self.in_flight.remove(&key);
        match result {
            Ok(rendered) => {
                let image = Arc::new(Image::from_bytes(ImageFormat::Png, rendered.png_bytes));
                self.entries.insert(
                    key,
                    DiagramEntry::Ready(RenderedDiagram {
                        image,
                        logical_width: rendered.logical_width,
                        logical_height: rendered.logical_height,
                    }),
                );
            }
            Err(err) => {
                self.entries.insert(key, DiagramEntry::Error(err));
            }
        }
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.entries.clear();
        self.in_flight.clear();
    }
}

/// Dispatches synchronous visual dialect rendering (Mermaid, Graphviz DOT, LaTeX Math, or opt-in
/// external CLI plugins). Always invoke on a background worker thread in GUI mode.
pub fn render_diagram_blocking(
    dialect: &DiagramDialect,
    source: &str,
    preset: MermaidPreset,
    dark_mode: bool,
    scale: f32,
    external_plugins: bool,
) -> Result<DiagramRenderResult, String> {
    let mut ctx = RenderContext::new(dark_mode, preset, scale);
    ctx.external_plugins = external_plugins;
    crate::dialects::render_visual_dialect_png(dialect, source, &ctx)
}

/// Dispatches synchronous SVG export for any visual dialect.
pub fn render_diagram_svg_blocking(
    dialect: &DiagramDialect,
    source: &str,
    preset: MermaidPreset,
    dark_mode: bool,
    external_plugins: bool,
) -> Result<String, String> {
    let mut ctx = RenderContext::new(dark_mode, preset, 2.0);
    ctx.external_plugins = external_plugins;
    crate::dialects::render_visual_dialect_svg(dialect, source, &ctx)
}
