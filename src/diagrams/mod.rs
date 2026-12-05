pub mod mermaid;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};

use crate::markdown::DiagramDialect;
use crate::state::MermaidPreset;

/// Output of a pure-Rust diagram backend.
#[derive(Debug, Clone)]
pub struct DiagramRenderResult {
    pub png_bytes: Vec<u8>,
    pub logical_width: f32,
    pub logical_height: f32,
}

/// Extensible backend trait for pure-Rust diagram dialects.
/// New dialects (Graphviz DOT, D2, PlantUML, Svgbob, LaTeX math) can be registered
/// by implementing this trait without changing the UI or caching pipeline.
pub trait DiagramBackend: Send + Sync {
    #[allow(dead_code)]
    fn render_png(&self, source: &str, dark_mode: bool) -> Result<DiagramRenderResult, String>;
}

/// Cache key combining diagram content hash, theme appearance, Mermaid preset, and scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiagramCacheKey {
    pub content_hash: u64,
    pub dark_mode: bool,
    pub preset: MermaidPreset,
    pub scale_tenths: u16,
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

/// Manages cached rendered diagrams and tracks in-flight background renders
/// so each unique `(content_hash, dark_mode)` is rendered at most once.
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

/// Dispatches synchronous diagram rendering to the appropriate pure-Rust backend.
/// Always invoke this on a background thread pool (`cx.background_executor().spawn(...)`).
pub fn render_diagram_blocking(
    dialect: &DiagramDialect,
    source: &str,
    preset: MermaidPreset,
    dark_mode: bool,
    scale: f32,
) -> Result<DiagramRenderResult, String> {
    match dialect {
        DiagramDialect::Mermaid => {
            let backend = mermaid::MermaidBackend;
            backend.render_png_configured(source, preset, dark_mode, scale)
        }
        DiagramDialect::Custom(name) => Err(format!(
            "Diagram dialect `{name}` is not enabled in this build yet."
        )),
    }
}
