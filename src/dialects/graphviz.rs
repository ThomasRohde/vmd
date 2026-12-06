use graphviz_pure::GlobalAttrs;

use crate::diagrams::DiagramRenderResult;

use super::rasterize_svg_to_png;

/// Supported pure-Rust Graphviz layout engines (from `graphviz-pure`).
pub const ENGINES: &[&str] = &[
    "dot",
    "neato",
    "fdp",
    "sfdp",
    "twopi",
    "circo",
    "osage",
    "patchwork",
];

/// Resolves a Markdown code fence language to a pure-Rust Graphviz engine name.
pub fn resolve_engine(fence_lang: &str) -> Option<&'static str> {
    let primary = fence_lang.split_whitespace().next()?.to_ascii_lowercase();
    match primary.as_str() {
        "dot" | "graphviz" | "gv" => Some("dot"),
        "neato" => Some("neato"),
        "fdp" => Some("fdp"),
        "sfdp" => Some("sfdp"),
        "twopi" => Some("twopi"),
        "circo" => Some("circo"),
        "osage" => Some("osage"),
        "patchwork" => Some("patchwork"),
        _ => None,
    }
}

/// Validates Graphviz DOT syntax in pure Rust without invoking external binaries.
pub fn validate_graphviz(source: &str) -> Result<(), String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("Empty Graphviz DOT diagram".to_string());
    }
    graphviz_pure::parse_dot(trimmed)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Builds VS Code Dark+ / Light+ default `-G`/`-N`/`-E` attributes applied before the user's
/// graph body. Any attribute explicitly set inside the DOT source overrides these defaults.
fn theme_global_attrs(dark_mode: bool) -> GlobalAttrs {
    let mut globals = GlobalAttrs::default();
    if dark_mode {
        globals.graph.set("bgcolor", "transparent".to_string(), false);
        globals.graph.set("fontcolor", "#d4d4d8".to_string(), false);
        globals.graph.set("color", "#3f3f46".to_string(), false);
        globals.graph.set("fontname", "Segoe UI".to_string(), false);
        globals.graph.set("pad", "0.25".to_string(), false);

        globals.node.set("style", "filled,rounded".to_string(), false);
        globals.node.set("shape", "box".to_string(), false);
        globals.node.set("fillcolor", "#27272a".to_string(), false);
        globals.node.set("color", "#60a5fa".to_string(), false);
        globals.node.set("fontcolor", "#f4f4f5".to_string(), false);
        globals.node.set("fontname", "Segoe UI".to_string(), false);
        globals.node.set("fontsize", "11".to_string(), false);
        globals.node.set("penwidth", "1.3".to_string(), false);

        globals.edge.set("color", "#94a3b8".to_string(), false);
        globals.edge.set("fontcolor", "#cbd5e1".to_string(), false);
        globals.edge.set("fontname", "Segoe UI".to_string(), false);
        globals.edge.set("fontsize", "10".to_string(), false);
        globals.edge.set("penwidth", "1.2".to_string(), false);
    } else {
        globals.graph.set("bgcolor", "transparent".to_string(), false);
        globals.graph.set("fontcolor", "#18181b".to_string(), false);
        globals.graph.set("color", "#cbd5e1".to_string(), false);
        globals.graph.set("fontname", "Segoe UI".to_string(), false);
        globals.graph.set("pad", "0.25".to_string(), false);

        globals.node.set("style", "filled,rounded".to_string(), false);
        globals.node.set("shape", "box".to_string(), false);
        globals.node.set("fillcolor", "#f8fafc".to_string(), false);
        globals.node.set("color", "#2563eb".to_string(), false);
        globals.node.set("fontcolor", "#0f172a".to_string(), false);
        globals.node.set("fontname", "Segoe UI".to_string(), false);
        globals.node.set("fontsize", "11".to_string(), false);
        globals.node.set("penwidth", "1.3".to_string(), false);

        globals.edge.set("color", "#475569".to_string(), false);
        globals.edge.set("fontcolor", "#334155".to_string(), false);
        globals.edge.set("fontname", "Segoe UI".to_string(), false);
        globals.edge.set("fontsize", "10".to_string(), false);
        globals.edge.set("penwidth", "1.2".to_string(), false);
    }
    globals
}

/// Renders a Graphviz DOT graph to a themed SVG string using `graphviz-pure`.
pub fn render_graphviz_svg(
    source: &str,
    engine: &str,
    dark_mode: bool,
) -> Result<String, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("Empty Graphviz DOT diagram".to_string());
    }
    let effective_engine = if ENGINES.contains(&engine) {
        engine
    } else {
        "dot"
    };
    let globals = theme_global_attrs(dark_mode);
    let rendered = graphviz_pure::render_dot_all(trimmed, effective_engine, "svg", &globals)
        .map_err(|e| e.to_string())?;
    let mut outputs = rendered.into_output();
    if outputs.is_empty() {
        return Err("Graphviz produced no SVG output".to_string());
    }
    Ok(outputs.remove(0))
}

/// Renders a Graphviz DOT graph to a HiDPI PNG via `graphviz-pure` + `resvg`.
pub fn render_graphviz_png(
    source: &str,
    engine: &str,
    dark_mode: bool,
    scale: f32,
) -> Result<DiagramRenderResult, String> {
    let svg = render_graphviz_svg(source, engine, dark_mode)?;
    rasterize_svg_to_png(&svg, scale, 8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_dot_and_neato_pure_rust() {
        let dot = r#"
            digraph G {
                rankdir=LR;
                Parser -> AST -> Renderer;
                AST -> MCP;
            }
        "#;
        let svg = render_graphviz_svg(dot, "dot", true).expect("dot svg should render");
        assert!(svg.contains("<svg"));

        let png = render_graphviz_png(dot, "dot", true, 2.0).expect("dot png should render");
        assert!(png.png_bytes.len() > 200);
        assert!(png.logical_width > 50.0);

        let neato = render_graphviz_svg("graph G { a -- b -- c -- a; }", "neato", false)
            .expect("neato svg should render");
        assert!(neato.contains("<svg"));
    }

    #[test]
    fn validates_invalid_dot_gracefully() {
        assert!(validate_graphviz("digraph { a -> b }").is_ok());
        assert!(validate_graphviz("digraph { a -> ").is_err());
    }
}
