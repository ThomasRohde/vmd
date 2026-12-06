//! Interactive GPU-rendered Vault Graph View with pure-Rust Fruchterman-Reingold layout.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VmdApp;
use crate::state::paths_equal;
use crate::ui::{VmdPalette, tip};
use crate::workspace::{WorkspaceGraphReport, build_markdown_graph};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphScope {
    Global,
    LocalOneHop,
    LocalTwoHop,
}

#[derive(Debug, Clone)]
pub struct GraphLayoutNode {
    pub index: usize,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub title: String,
    pub concept_type: Option<String>,
    pub description: Option<String>,
    pub okf_role: Option<String>,
    pub status: Option<String>,
    pub is_stale: bool,
    pub words: usize,
    pub inbound: usize,
    pub outbound: usize,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl GraphLayoutNode {
    pub fn degree(&self) -> usize {
        self.inbound + self.outbound
    }

    pub fn is_catalog_hub(&self) -> bool {
        matches!(
            self.okf_role.as_deref(),
            Some("root-index" | "area-index" | "log")
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GraphLayoutEdge {
    pub from: usize,
    pub to: usize,
    pub broken: bool,
}

#[derive(Debug, Clone, Default)]
pub struct VaultGraphLayout {
    pub nodes: Vec<GraphLayoutNode>,
    pub edges: Vec<GraphLayoutEdge>,
    pub orphan_count: usize,
    pub is_okf_bundle: bool,
    pub type_counts: Vec<(String, usize)>,
}

/// Builds the vault graph and computes a deterministic Fruchterman-Reingold force-directed layout.
pub fn build_vault_graph_layout(root: &Path) -> VaultGraphLayout {
    let report = build_markdown_graph(root);
    layout_from_report(root, &report)
}

pub fn layout_from_report(root: &Path, report: &WorkspaceGraphReport) -> VaultGraphLayout {
    let n = report.nodes.len();
    if n == 0 {
        return VaultGraphLayout::default();
    }

    let mut id_to_idx: HashMap<&str, usize> = HashMap::with_capacity(n * 2);
    let mut nodes: Vec<GraphLayoutNode> = Vec::with_capacity(n);
    let mut type_map: HashMap<String, usize> = HashMap::new();
    let mut okf_concept_nodes = 0usize;

    // Deterministic golden-angle phyllotaxis initial placement so clusters converge smoothly.
    let golden_angle = 2.399_963_2_f32;
    let init_scale = (n as f32).sqrt().max(1.0) * 58.0;

    for (idx, node) in report.nodes.iter().enumerate() {
        // Index by both `node.file` (canonical edge endpoint from `build_markdown_graph`)
        // and `node.id` (slugified fallback for synthetic reports).
        id_to_idx.insert(node.file.as_str(), idx);
        id_to_idx.entry(node.id.as_str()).or_insert(idx);

        if let Some(t) = &node.concept_type {
            okf_concept_nodes += 1;
            *type_map.entry(t.clone()).or_insert(0) += 1;
        }

        let r = if n == 1 {
            0.0
        } else {
            ((idx as f32 + 0.5) / n as f32).sqrt() * init_scale
        };
        let theta = idx as f32 * golden_angle;
        let deg = node.inbound_links + node.outbound_links;
        let radius = (6.5 + (deg as f32).sqrt() * 2.6).clamp(6.5, 16.0);
        let abs_path = root.join(node.file.replace('/', std::path::MAIN_SEPARATOR_STR));

        nodes.push(GraphLayoutNode {
            index: idx,
            rel_path: node.file.clone(),
            abs_path,
            title: if node.title.is_empty() {
                node.file.clone()
            } else {
                node.title.clone()
            },
            concept_type: node.concept_type.clone(),
            description: node.description.clone(),
            okf_role: node.okf_role.clone(),
            status: node.status.clone(),
            is_stale: node.is_stale,
            words: node.words,
            inbound: node.inbound_links,
            outbound: node.outbound_links,
            x: r * theta.cos(),
            y: r * theta.sin(),
            radius,
        });
    }

    let mut edges: Vec<GraphLayoutEdge> = Vec::new();
    let mut seen_pairs: HashSet<(usize, usize)> = HashSet::new();
    for edge in &report.edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) && u != v
        {
            let key = if u < v { (u, v) } else { (v, u) };
            if seen_pairs.insert(key) {
                edges.push(GraphLayoutEdge {
                    from: u,
                    to: v,
                    broken: edge.broken,
                });
            }
        }
    }

    // Fruchterman-Reingold relaxation (capped iterations for snappy O(N^2) performance)
    if n > 1 {
        let area_span = (n as f32).sqrt().max(2.0) * 112.0;
        let k = (area_span / (n as f32).sqrt()).max(54.0);
        let k_sq = k * k;
        let iterations = if n > 250 { 70 } else { 130 };
        let mut disp = vec![(0.0_f32, 0.0_f32); n];

        for iter in 0..iterations {
            for d in &mut disp {
                *d = (0.0, 0.0);
            }

            // Pairwise repulsion
            for i in 0..n {
                let (xi, yi) = (nodes[i].x, nodes[i].y);
                for j in (i + 1)..n {
                    let dx = xi - nodes[j].x;
                    let dy = yi - nodes[j].y;
                    let dist_sq = (dx * dx + dy * dy).max(1.0);
                    let dist = dist_sq.sqrt();
                    let force = k_sq / dist;
                    let fx = (dx / dist) * force;
                    let fy = (dy / dist) * force;
                    disp[i].0 += fx;
                    disp[i].1 += fy;
                    disp[j].0 -= fx;
                    disp[j].1 -= fy;
                }
            }

            // Spring attraction along edges
            for e in &edges {
                let dx = nodes[e.from].x - nodes[e.to].x;
                let dy = nodes[e.from].y - nodes[e.to].y;
                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                let force = (dist * dist) / k;
                let fx = (dx / dist) * force * 0.85;
                let fy = (dy / dist) * force * 0.85;
                disp[e.from].0 -= fx;
                disp[e.from].1 -= fy;
                disp[e.to].0 += fx;
                disp[e.to].1 += fy;
            }

            // Gentle central gravity so disconnected components & orphans remain framed cleanly
            for i in 0..n {
                let gravity = if nodes[i].degree() == 0 { 0.14 } else { 0.08 };
                disp[i].0 -= nodes[i].x * gravity;
                disp[i].1 -= nodes[i].y * gravity;
            }

            // Cool temperature linearly
            let temp = (area_span * 0.22) * (1.0 - (iter as f32 / iterations as f32));
            for i in 0..n {
                let (dx, dy) = disp[i];
                let d_len = (dx * dx + dy * dy).sqrt().max(0.001);
                let step = d_len.min(temp);
                nodes[i].x += (dx / d_len) * step;
                nodes[i].y += (dy / d_len) * step;
            }
        }

        // Center around centroid
        let cx = nodes.iter().map(|p| p.x).sum::<f32>() / n as f32;
        let cy = nodes.iter().map(|p| p.y).sum::<f32>() / n as f32;
        for node in &mut nodes {
            node.x -= cx;
            node.y -= cy;
        }
    }

    let mut type_counts: Vec<(String, usize)> = type_map.into_iter().collect();
    type_counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    VaultGraphLayout {
        nodes,
        edges,
        orphan_count: report.orphan_files.len(),
        is_okf_bundle: okf_concept_nodes > 0 && crate::dialects::okf::is_okf_bundle_dir(root),
        type_counts,
    }
}

/// Computes the set of visible node indices under scope, orphan/index/type filters, and search query.
pub fn compute_visible_nodes(
    layout: &VaultGraphLayout,
    scope: GraphScope,
    active_file: Option<&Path>,
    hide_orphans: bool,
    hide_indexes: bool,
    type_filter: Option<&str>,
    query: &str,
) -> HashSet<usize> {
    let mut visible: HashSet<usize> = match scope {
        GraphScope::Global => (0..layout.nodes.len()).collect(),
        GraphScope::LocalOneHop | GraphScope::LocalTwoHop => {
            let max_hops = if scope == GraphScope::LocalOneHop { 1 } else { 2 };
            let start = active_file.and_then(|ap| {
                layout
                    .nodes
                    .iter()
                    .find(|n| paths_equal(&n.abs_path, ap))
                    .map(|n| n.index)
            });
            if let Some(seed) = start {
                bfs_neighborhood(layout, seed, max_hops)
            } else {
                (0..layout.nodes.len()).collect()
            }
        }
    };

    if hide_indexes {
        visible.retain(|&idx| !layout.nodes[idx].is_catalog_hub());
    }

    if let Some(tf) = type_filter {
        visible.retain(|&idx| {
            layout.nodes[idx]
                .concept_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(tf))
        });
    }

    if hide_orphans {
        visible.retain(|&idx| layout.nodes[idx].degree() > 0);
    }

    let q = query.trim().to_ascii_lowercase();
    if !q.is_empty() {
        visible.retain(|&idx| {
            let n = &layout.nodes[idx];
            n.title.to_ascii_lowercase().contains(&q)
                || n.rel_path.to_ascii_lowercase().contains(&q)
                || n.concept_type
                    .as_deref()
                    .is_some_and(|t| t.to_ascii_lowercase().contains(&q))
                || n.description
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains(&q))
        });
    }

    visible
}

fn bfs_neighborhood(layout: &VaultGraphLayout, seed: usize, max_hops: usize) -> HashSet<usize> {
    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in &layout.edges {
        adj.entry(e.from).or_default().push(e.to);
        adj.entry(e.to).or_default().push(e.from);
    }
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(seed);
    queue.push_back((seed, 0usize));

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_hops {
            continue;
        }
        if let Some(neighbors) = adj.get(&cur) {
            for &next in neighbors {
                if visited.insert(next) {
                    queue.push_back((next, depth + 1));
                }
            }
        }
    }
    visited
}

/// Renders the full interactive GPU Vault Graph View surface inside the main workspace area.
pub fn render_graph_surface(
    app: &VmdApp,
    palette: &VmdPalette,
    viewport: Size<Pixels>,
    cx: &mut Context<VmdApp>,
) -> impl IntoElement {
    let query = app
        .graph_filter_input
        .as_ref()
        .map(|i| i.read(cx).value().to_string())
        .unwrap_or_default();
    let active_path = app.active_tab().and_then(|t| t.path.clone());
    let scope = app.graph_scope;
    let hide_orphans = app.graph_hide_orphans;
    let hide_indexes = app.graph_hide_indexes;
    let type_filter = app.graph_type_filter.clone();
    let zoom = app.graph_zoom;
    let (pan_x, pan_y) = app.graph_pan;
    let hovered = app.graph_hovered_node;

    let layout = app.vault_graph.clone();
    let is_okf_graph = layout.as_ref().is_some_and(|l| l.is_okf_bundle);
    let type_counts: Vec<(String, usize)> = layout
        .as_ref()
        .map(|l| l.type_counts.clone())
        .unwrap_or_default();
    let visible_set = layout
        .as_ref()
        .map(|l| {
            compute_visible_nodes(
                l,
                scope,
                active_path.as_deref(),
                hide_orphans,
                hide_indexes,
                type_filter.as_deref(),
                &query,
            )
        })
        .unwrap_or_default();

    let total_nodes = layout.as_ref().map_or(0, |l| l.nodes.len());
    let shown_nodes = visible_set.len();
    let shown_edges = layout.as_ref().map_or(0, |l| {
        l.edges
            .iter()
            .filter(|e| visible_set.contains(&e.from) && visible_set.contains(&e.to))
            .count()
    });
    let orphan_count = layout.as_ref().map_or(0, |l| l.orphan_count);

    // Compute 1-hop neighbors of the hovered node for focus highlighting
    let mut hovered_neighbors: HashSet<usize> = HashSet::new();
    if let (Some(h), Some(l)) = (hovered, &layout) {
        hovered_neighbors.insert(h);
        for e in &l.edges {
            if e.from == h {
                hovered_neighbors.insert(e.to);
            } else if e.to == h {
                hovered_neighbors.insert(e.from);
            }
        }
    }

    // Approximate canvas center accounting for Activity Bar + optional Sidebar + Title/Tab/Toolbar
    let sidebar_w = if app.sidebar_open { 268.0 } else { 0.0 };
    let canvas_w = (f32::from(viewport.width) - 48.0 - sidebar_w).max(320.0);
    let canvas_h = (f32::from(viewport.height) - 140.0).max(240.0);
    let center_x = canvas_w * 0.5 + pan_x;
    let center_y = canvas_h * 0.5 + pan_y;

    // Precompute screen-space edges for the GPU canvas pass
    let mut edge_segments: Vec<(Point<Pixels>, Point<Pixels>, Hsla, f32)> = Vec::new();
    if let Some(l) = &layout {
        for e in &l.edges {
            if !visible_set.contains(&e.from) || !visible_set.contains(&e.to) {
                continue;
            }
            let a = &l.nodes[e.from];
            let b = &l.nodes[e.to];
            let p1 = point(px(center_x + a.x * zoom), px(center_y + a.y * zoom));
            let p2 = point(px(center_x + b.x * zoom), px(center_y + b.y * zoom));

            let is_focus = hovered.is_some_and(|h| e.from == h || e.to == h);
            let (color, stroke_w): (Hsla, f32) = if e.broken {
                (palette.danger, 1.4)
            } else if is_focus {
                (palette.accent, 2.0)
            } else if hovered.is_some() {
                (
                    if palette.dark {
                        rgba(0x8b949e26).into()
                    } else {
                        rgba(0x636c7626).into()
                    },
                    1.0,
                )
            } else {
                (
                    if palette.dark {
                        rgba(0x8b949e66).into()
                    } else {
                        rgba(0x636c7666).into()
                    },
                    1.2,
                )
            };
            edge_segments.push((p1, p2, color, stroke_w));
        }
    }

    let edge_canvas = canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let origin = bounds.origin;
            for (p1, p2, color, stroke_w) in &edge_segments {
                let mut builder = PathBuilder::stroke(px(*stroke_w));
                builder.move_to(point(origin.x + p1.x, origin.y + p1.y));
                builder.line_to(point(origin.x + p2.x, origin.y + p2.y));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, *color);
                }
            }
        },
    )
    .absolute()
    .inset_0();

    // Node dots & labels layered cleanly over the GPU edge canvas
    let mut node_elements: Vec<AnyElement> = Vec::new();
    if let Some(l) = &layout {
        for node in &l.nodes {
            if !visible_set.contains(&node.index) {
                continue;
            }
            let sx = center_x + node.x * zoom;
            let sy = center_y + node.y * zoom;
            // Cull off-viewport nodes for smooth pan/zoom
            if sx < -140.0 || sx > canvas_w + 140.0 || sy < -80.0 || sy > canvas_h + 80.0 {
                continue;
            }

            let is_active = active_path
                .as_deref()
                .is_some_and(|p| paths_equal(p, &node.abs_path));
            let is_hovered = hovered == Some(node.index);
            let is_neighbor = hovered_neighbors.contains(&node.index);
            let dimmed = hovered.is_some() && !is_neighbor;

            let r = (node.radius * zoom.clamp(0.7, 1.45)).clamp(5.5, 20.0);
            let box_w = 136.0_f32;
            let node_idx = node.index;
            let open_path = node.abs_path.clone();
            let mut tooltip_lines = vec![match &node.concept_type {
                Some(ct) => format!("{} [{}]", node.title, ct),
                None => node.title.clone(),
            }];
            if let Some(desc) = &node.description {
                let short: String = desc.chars().take(120).collect();
                tooltip_lines.push(short);
            }
            let mut flags = Vec::new();
            if node.is_stale {
                flags.push("STALE");
            }
            if node.status.as_deref() == Some("deprecated") {
                flags.push("DEPRECATED");
            }
            let flag_suffix = if flags.is_empty() {
                String::new()
            } else {
                format!(" · {}", flags.join(" · "))
            };
            tooltip_lines.push(format!(
                "{} · {} words · {} in / {} out{flag_suffix}",
                node.rel_path, node.words, node.inbound, node.outbound
            ));
            let tooltip_text = tooltip_lines.join("\n");

            let dot_bg: Hsla = if is_active || is_hovered {
                palette.accent
            } else if is_neighbor {
                palette.success
            } else if let Some(ct) = &node.concept_type {
                rgb(crate::dialects::okf::okf_type_color_hex(ct)).into()
            } else if node.is_catalog_hub() {
                if palette.dark {
                    rgb(0x94A3B8).into()
                } else {
                    rgb(0x64748B).into()
                }
            } else if node.degree() == 0 {
                palette.fg_muted
            } else {
                palette.link
            };

            let node_border_color: Hsla = if is_active || is_hovered {
                rgb(0xffffff).into()
            } else if node.status.as_deref() == Some("deprecated") {
                palette.danger
            } else if node.is_stale {
                rgb(0xF59E0B).into()
            } else {
                palette.editor_bg
            };

            let label_color = if is_active || is_hovered {
                palette.fg_heading
            } else {
                palette.fg_muted
            };

            let show_label = zoom >= 0.65 || is_active || is_hovered || is_neighbor || node.degree() >= 3;

            node_elements.push(
                div()
                    .id(("graph-node", node_idx))
                    .absolute()
                    .left(px(sx - box_w * 0.5))
                    .top(px(sy - r))
                    .w(px(box_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .cursor_pointer()
                    .when(dimmed, |el| el.opacity(0.28))
                    .tooltip(tip(tooltip_text))
                    .on_hover(cx.listener(move |this, is_over: &bool, _window, cx| {
                        if *is_over {
                            this.graph_hovered_node = Some(node_idx);
                        } else if this.graph_hovered_node == Some(node_idx) {
                            this.graph_hovered_node = None;
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.graph_open = false;
                        this.open_file_path(open_path.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .size(px(r * 2.0))
                            .rounded_full()
                            .bg(dot_bg)
                            .border_2()
                            .border_color(node_border_color)
                            .when(is_active || is_hovered, |el| el.shadow_md()),
                    )
                    .when(show_label, |el| {
                        el.child(
                            div()
                                .max_w(px(box_w))
                                .px(px(4.))
                                .rounded(px(3.))
                                .bg(if is_hovered || is_active {
                                    palette.sidebar_bg
                                } else {
                                    transparent_black()
                                })
                                .text_size(px(10.))
                                .font_weight(if is_active || is_hovered {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(label_color)
                                .truncate()
                                .child(node.title.clone()),
                        )
                    })
                    .into_any_element(),
            );
        }
    }

    let scope_pill = |id: &'static str,
                      label: &'static str,
                      target_scope: GraphScope,
                      current: GraphScope,
                      palette: &VmdPalette,
                      cx: &mut Context<VmdApp>| {
        let active = current == target_scope;
        div()
            .id(id)
            .h(px(24.))
            .px(px(8.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .text_xs()
            .cursor_pointer()
            .bg(if active {
                palette.accent
            } else {
                transparent_black()
            })
            .text_color(if active {
                rgb(0xffffff).into()
            } else {
                palette.fg_muted
            })
            .hover(|s| if active { s } else { s.bg(palette.hover_bg).text_color(palette.fg) })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.graph_scope = target_scope;
                cx.notify();
            }))
            .child(label)
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(palette.editor_bg)
        .overflow_hidden()
        // Top Graph Controls Toolbar
        .child(
            div()
                .h(px(42.))
                .px(px(14.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .bg(palette.sidebar_bg)
                .border_b_1()
                .border_color(palette.border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Icon::new(IconName::Network)
                                .size(px(15.))
                                .text_color(palette.accent),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_heading)
                                .child("Vault Graph"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .p(px(2.))
                                .rounded(px(5.))
                                .bg(palette.code_bg)
                                .border_1()
                                .border_color(palette.border_subtle)
                                .child(scope_pill("graph-scope-global", "Global", GraphScope::Global, scope, palette, cx))
                                .child(scope_pill("graph-scope-1hop", "Local 1-Hop", GraphScope::LocalOneHop, scope, palette, cx))
                                .child(scope_pill("graph-scope-2hop", "Local 2-Hop", GraphScope::LocalTwoHop, scope, palette, cx)),
                        )
                        .child(
                            div()
                                .id("graph-hide-orphans")
                                .h(px(24.))
                                .px(px(8.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if hide_orphans {
                                    palette.accent
                                } else {
                                    palette.border
                                })
                                .bg(if hide_orphans {
                                    palette.accent_soft
                                } else {
                                    transparent_black()
                                })
                                .flex()
                                .items_center()
                                .text_xs()
                                .text_color(if hide_orphans {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .cursor_pointer()
                                .tooltip(tip(format!(
                                    "Toggle visibility of {orphan_count} unlinked orphan note(s)"
                                )))
                                .hover(|s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.graph_hide_orphans = !this.graph_hide_orphans;
                                    cx.notify();
                                }))
                                .child(if hide_orphans {
                                    "Orphans Hidden"
                                } else {
                                    "Hide Orphans"
                                }),
                        )
                        .when(is_okf_graph, |el| {
                            el.child(
                                div()
                                    .id("graph-hide-indexes")
                                    .h(px(24.))
                                    .px(px(8.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(if hide_indexes {
                                        palette.accent
                                    } else {
                                        palette.border
                                    })
                                    .bg(if hide_indexes {
                                        palette.accent_soft
                                    } else {
                                        transparent_black()
                                    })
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(if hide_indexes {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                    .cursor_pointer()
                                    .tooltip(tip(
                                        "Hide OKF index.md / log.md hub nodes to focus on concept-to-concept edges",
                                    ))
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.graph_hide_indexes = !this.graph_hide_indexes;
                                        cx.notify();
                                    }))
                                    .child(if hide_indexes {
                                        "Indexes Hidden"
                                    } else {
                                        "Hide Indexes"
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when_some(app.graph_filter_input.as_ref(), |el, inp| {
                            el.child(
                                div().w(px(136.)).child(
                                    Input::new(inp)
                                        .prefix(Icon::new(IconName::Search).size(px(12.)))
                                        .cleanable(true),
                                ),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(palette.fg_muted)
                                .child(format!("{shown_nodes}/{total_nodes} · {shown_edges} links")),
                        )
                        .child(
                            div()
                                .id("graph-zoom-out")
                                .size(px(24.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Zoom out"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.graph_zoom = (this.graph_zoom * 0.85).clamp(0.25, 3.0);
                                    cx.notify();
                                }))
                                .child(Icon::new(IconName::Minus).size(px(12.))),
                        )
                        .child(
                            div()
                                .id("graph-zoom-reset")
                                .h(px(24.))
                                .px(px(6.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .text_size(px(11.))
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Reset pan & zoom"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.graph_zoom = 1.0;
                                    this.graph_pan = (0.0, 0.0);
                                    cx.notify();
                                }))
                                .child(format!("{}%", (zoom * 100.0).round() as i32)),
                        )
                        .child(
                            div()
                                .id("graph-zoom-in")
                                .size(px(24.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Zoom in"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.graph_zoom = (this.graph_zoom * 1.18).clamp(0.25, 3.0);
                                    cx.notify();
                                }))
                                .child(Icon::new(IconName::Plus).size(px(12.))),
                        )
                        .child(
                            div()
                                .id("graph-refresh")
                                .size(px(24.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.fg_muted)
                                .cursor_pointer()
                                .tooltip(tip("Re-scan vault & recompute graph layout"))
                                .hover(|s| s.bg(palette.hover_bg).text_color(palette.fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_vault_graph(cx);
                                }))
                                .child(Icon::new(IconName::RefreshCw).size(px(12.))),
                        )
                        .child(
                            div()
                                .id("graph-close")
                                .h(px(24.))
                                .px(px(8.))
                                .rounded(px(4.))
                                .bg(palette.hover_bg)
                                .flex()
                                .items_center()
                                .text_xs()
                                .text_color(palette.fg)
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.85))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.graph_open = false;
                                    cx.notify();
                                }))
                                .child("Done"),
                        ),
                ),
        )
        // Interactive Pan/Zoom GPU Canvas + Node Layer
        .child(
            div()
                .id("graph-viewport")
                .relative()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .cursor_grab()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _window, _cx| {
                        this.graph_drag_start = Some((ev.position, this.graph_pan));
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                    if let Some((start_pos, start_pan)) = this.graph_drag_start {
                        let dx = f32::from(ev.position.x - start_pos.x);
                        let dy = f32::from(ev.position.y - start_pos.y);
                        this.graph_pan = (start_pan.0 + dx, start_pan.1 + dy);
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _window, _cx| {
                        this.graph_drag_start = None;
                    }),
                )
                .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                    let dy = match ev.delta {
                        ScrollDelta::Lines(pt) => pt.y,
                        ScrollDelta::Pixels(pt) => f32::from(pt.y) / 40.0,
                    };
                    if dy.abs() > 0.001 {
                        let factor = if dy > 0.0 { 1.1 } else { 0.91 };
                        this.graph_zoom = (this.graph_zoom * factor).clamp(0.25, 3.0);
                        cx.notify();
                    }
                }))
                .when(layout.is_none() || total_nodes == 0, |el| {
                    el.child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(palette.fg_muted)
                            .child(if layout.is_none() {
                                "Computing vault graph layout…"
                            } else {
                                "No Markdown notes found in workspace folder."
                            }),
                    )
                })
                .child(edge_canvas)
                .children(node_elements)
                .when(!type_counts.is_empty(), |el| {
                    let active_tf = type_filter.clone();
                    el.child(
                        div()
                            .absolute()
                            .left(px(12.))
                            .top(px(10.))
                            .px(px(8.))
                            .py(px(5.))
                            .rounded(px(6.))
                            .bg(palette.sidebar_bg)
                            .border_1()
                            .border_color(palette.border_subtle)
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap(px(5.))
                            .child(
                                div()
                                    .id("graph-type-all")
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(4.))
                                    .text_size(px(10.))
                                    .cursor_pointer()
                                    .bg(if active_tf.is_none() {
                                        palette.accent_soft
                                    } else {
                                        transparent_black()
                                    })
                                    .text_color(if active_tf.is_none() {
                                        palette.accent
                                    } else {
                                        palette.fg_muted
                                    })
                                    .hover(|s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.graph_type_filter = None;
                                        cx.notify();
                                    }))
                                    .child("All Types"),
                            )
                            .children(type_counts.iter().take(8).enumerate().map(
                                |(ti, (ct, count))| {
                                    let is_selected = active_tf
                                        .as_deref()
                                        .is_some_and(|f| f.eq_ignore_ascii_case(ct));
                                    let color = rgb(crate::dialects::okf::okf_type_color_hex(ct));
                                    let ct_click = ct.clone();
                                    div()
                                        .id(("graph-type-chip", ti))
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_size(px(10.))
                                        .cursor_pointer()
                                        .bg(if is_selected {
                                            palette.accent_soft
                                        } else {
                                            transparent_black()
                                        })
                                        .text_color(if is_selected {
                                            palette.accent
                                        } else {
                                            palette.fg_muted
                                        })
                                        .hover(|s| s.bg(palette.hover_bg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this
                                                .graph_type_filter
                                                .as_deref()
                                                .is_some_and(|f| f.eq_ignore_ascii_case(&ct_click))
                                            {
                                                this.graph_type_filter = None;
                                            } else {
                                                this.graph_type_filter = Some(ct_click.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div().size(px(7.)).rounded_full().bg(color),
                                        )
                                        .child(format!("{ct} ({count})"))
                                },
                            )),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .bottom(px(10.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .bg(palette.sidebar_bg)
                        .border_1()
                        .border_color(palette.border_subtle)
                        .text_size(px(10.))
                        .text_color(palette.fg_muted)
                        .child("Drag to pan · Scroll to zoom · Hover to highlight links · Click node to open"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{GraphEdge, GraphNode};

    #[::core::prelude::v1::test]
    fn computes_deterministic_force_layout_and_local_hop_filtering() {
        let report = WorkspaceGraphReport {
            root: r"C:\Vault".into(),
            nodes: vec![
                GraphNode {
                    id: "a".into(),
                    file: "A.md".into(),
                    title: "Alpha".into(),
                    concept_type: None,
                    description: None,
                    okf_role: None,
                    status: None,
                    is_stale: false,
                    words: 100,
                    approx_tokens: 130,
                    headings: 2,
                    diagrams: 0,
                    tasks_todo: 0,
                    tasks_done: 0,
                    inbound_links: 0,
                    outbound_links: 1,
                },
                GraphNode {
                    id: "b".into(),
                    file: "B.md".into(),
                    title: "Beta".into(),
                    concept_type: None,
                    description: None,
                    okf_role: None,
                    status: None,
                    is_stale: false,
                    words: 80,
                    approx_tokens: 100,
                    headings: 1,
                    diagrams: 0,
                    tasks_todo: 0,
                    tasks_done: 0,
                    inbound_links: 1,
                    outbound_links: 1,
                },
                GraphNode {
                    id: "c".into(),
                    file: "C.md".into(),
                    title: "Gamma".into(),
                    concept_type: None,
                    description: None,
                    okf_role: None,
                    status: None,
                    is_stale: false,
                    words: 50,
                    approx_tokens: 70,
                    headings: 1,
                    diagrams: 0,
                    tasks_todo: 0,
                    tasks_done: 0,
                    inbound_links: 1,
                    outbound_links: 0,
                },
                GraphNode {
                    id: "d".into(),
                    file: "Orphan.md".into(),
                    title: "Orphan".into(),
                    concept_type: None,
                    description: None,
                    okf_role: None,
                    status: None,
                    is_stale: false,
                    words: 20,
                    approx_tokens: 30,
                    headings: 1,
                    diagrams: 0,
                    tasks_todo: 0,
                    tasks_done: 0,
                    inbound_links: 0,
                    outbound_links: 0,
                },
            ],
            edges: vec![
                GraphEdge {
                    from: "A.md".into(),
                    to: "B.md".into(),
                    anchor: None,
                    broken: false,
                    line: 3,
                },
                GraphEdge {
                    from: "B.md".into(),
                    to: "C.md".into(),
                    anchor: None,
                    broken: false,
                    line: 5,
                },
            ],
            orphan_files: vec!["Orphan.md".into()],
            broken_edges: 0,
        };

        let layout = layout_from_report(Path::new(r"C:\Vault"), &report);
        assert_eq!(layout.nodes.len(), 4);
        assert_eq!(layout.edges.len(), 2);
        assert!(layout.nodes.iter().all(|n| n.x.is_finite() && n.y.is_finite()));

        // Local 1-hop from A.md -> {A, B}
        let one_hop = compute_visible_nodes(
            &layout,
            GraphScope::LocalOneHop,
            Some(Path::new(r"C:\Vault\A.md")),
            false,
            false,
            None,
            "",
        );
        assert_eq!(one_hop.len(), 2);
        assert!(one_hop.contains(&0) && one_hop.contains(&1));

        // Local 2-hop from A.md -> {A, B, C}
        let two_hop = compute_visible_nodes(
            &layout,
            GraphScope::LocalTwoHop,
            Some(Path::new(r"C:\Vault\A.md")),
            false,
            false,
            None,
            "",
        );
        assert_eq!(two_hop.len(), 3);

        // Global with Hide Orphans -> {A, B, C}
        let no_orphans = compute_visible_nodes(
            &layout,
            GraphScope::Global,
            None,
            true,
            false,
            None,
            "",
        );
        assert_eq!(no_orphans.len(), 3);
        assert!(!no_orphans.contains(&3));
    }
}
