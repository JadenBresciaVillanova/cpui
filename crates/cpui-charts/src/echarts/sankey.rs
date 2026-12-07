//! Sankey series, laid out as `ECharts`' `sankeyLayout` lays them out and drawn as `SankeyView`
//! draws them.
//!
//! Nodes are placed in columns by their depth along the links, then moved along the columns
//! by Gauss-Seidel relaxation towards the nodes they link to; links leave and enter each node in
//! the order of the nodes at their other ends.

use cpui_render::{Color, Path, Rect};

use super::draw::{Align, Ctx, LineStyle, VAlign, radii};
use super::interact::{Hit, Shape};
use super::layout;
use super::style::{Fill, TextStyle, color_of, label_color};
use super::visualmap::lerp_colors;
use super::{Series, palette};
use crate::json::{Map, Value, js_number};

/// A node: its option, its id, and its layout, in pixels from the corner of the series' box.
struct Node<'o> {
    item: &'o Value,
    id: String,
    /// The item's own depth, when it gives one.
    fixed: Option<f64>,
    value: f64,
    depth: f64,
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    /// Steps to the furthest node linking to it, for `nodeAlign: 'right'`.
    height: usize,
    ins: Vec<usize>,
    outs: Vec<usize>,
}

/// A link: its option, its ends, its value and its layout.
struct Edge<'o> {
    item: &'o Value,
    source: usize,
    target: usize,
    value: f64,
    /// Breadth, and offsets from the top (or left) of its source and target nodes.
    dy: f64,
    sy: f64,
    ty: f64,
}

/// The graph of `s`, as `createGraphFromNodeEdge` builds it: nodes keyed by id, then name, then
/// index, the first of each key kept; links naming a node by key or index, those to a missing
/// node dropped.
fn graph(s: &Value) -> (Vec<Node<'_>>, Vec<Edge<'_>>) {
    let items = if s.get("data").is_null() {
        s.get("nodes")
    } else {
        s.get("data")
    };
    let mut nodes: Vec<Node<'_>> = Vec::new();
    for (i, item) in items.items().iter().enumerate() {
        let id = (item.get("id").text())
            .or_else(|| item.get("name").text())
            .unwrap_or_else(|| i.to_string());
        if nodes.iter().any(|n| n.id == id) {
            continue;
        }
        let fixed = item.get("depth").num().filter(|&d| d >= 0.0);
        nodes.push(Node {
            item,
            id,
            fixed,
            value: 0.0,
            depth: 0.0,
            x: 0.0,
            y: 0.0,
            dx: 0.0,
            dy: 0.0,
            height: 0,
            ins: Vec::new(),
            outs: Vec::new(),
        });
    }
    let links = if s.get("edges").is_null() {
        s.get("links")
    } else {
        s.get("edges")
    };
    let find = |nodes: &[Node<'_>], v: &Value| match v {
        Value::Number(n) if *n >= 0.0 => Some(*n as usize).filter(|&i| i < nodes.len()),
        _ => v.text().and_then(|key| nodes.iter().position(|n| n.id == key)),
    };
    let mut edges = Vec::new();
    for item in links.items() {
        let (Some(source), Some(target)) = (
            find(&nodes, item.get("source")),
            find(&nodes, item.get("target")),
        ) else {
            continue;
        };
        let value = item.get("value").num().unwrap_or(f64::NAN);
        let e = edges.len();
        nodes[source].outs.push(e);
        nodes[target].ins.push(e);
        edges.push(Edge {
            item,
            source,
            target,
            value,
            dy: 0.0,
            sy: 0.0,
            ty: 0.0,
        });
    }
    (nodes, edges)
}

/// `sum` in `sankeyLayout`: values that are not numbers are left out.
fn sum(values: impl Iterator<Item = f64>) -> f64 {
    values.filter(|v| !v.is_nan()).sum()
}

/// The sankey layout, in a box of `width` × `height`.
struct Layout<'g, 'o> {
    nodes: &'g mut [Node<'o>],
    edges: &'g mut [Edge<'o>],
    vertical: bool,
}

impl Layout<'_, '_> {
    /// A node's place across the columns and its breadth there.
    fn along(&self, i: usize) -> (f64, f64) {
        let n = &self.nodes[i];
        if self.vertical {
            (n.x, n.dx)
        } else {
            (n.y, n.dy)
        }
    }

    fn set_along(&mut self, i: usize, at: f64) {
        let n = &mut self.nodes[i];
        if self.vertical {
            n.x = at;
        } else {
            n.y = at;
        }
    }

    fn center(&self, i: usize) -> f64 {
        let (at, size) = self.along(i);
        at + size / 2.0
    }

    /// `computeNodeBreadths`: columns by depth, found as Kahn's algorithm visits the nodes.
    /// `None` when the links form a cycle, which `ECharts` refuses.
    fn breadths(
        &mut self,
        node_width: f64,
        (width, height): (f64, f64),
        align: &str,
    ) -> Option<()> {
        let n = self.nodes.len();
        let mut remain = vec![true; self.edges.len()];
        let mut indegree: Vec<i64> = self.nodes.iter().map(|n| n.ins.len() as i64).collect();
        let mut zero: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
        let mut x = 0.0;
        let mut max_node_depth = -1.0;
        while !zero.is_empty() {
            let mut next = Vec::new();
            for &i in &zero {
                let node = &mut self.nodes[i];
                if let Some(d) = node.fixed
                    && d > max_node_depth
                {
                    max_node_depth = d;
                }
                node.depth = node.fixed.unwrap_or(x);
                if self.vertical {
                    node.dy = node_width;
                } else {
                    node.dx = node_width;
                }
                for &e in &node.outs {
                    remain[e] = false;
                    let t = self.edges[e].target;
                    indegree[t] -= 1;
                    if indegree[t] == 0 && !next.contains(&t) {
                        next.push(t);
                    }
                }
            }
            x += 1.0;
            zero = next;
        }
        if remain.iter().any(|&r| r) {
            return None;
        }
        let max_depth = if max_node_depth > x - 1.0 {
            max_node_depth
        } else {
            x - 1.0
        };
        match align {
            "right" => {
                let mut remaining: Vec<usize> = (0..n).collect();
                let mut steps = 0;
                while !remaining.is_empty() {
                    let mut sources = Vec::new();
                    for &i in &remaining {
                        self.nodes[i].height = steps;
                        for &e in &self.nodes[i].ins {
                            let s = self.edges[e].source;
                            if !sources.contains(&s) {
                                sources.push(s);
                            }
                        }
                    }
                    remaining = sources;
                    steps += 1;
                }
                for node in self.nodes.iter_mut().filter(|n| n.fixed.is_none()) {
                    node.depth = (max_depth - node.height as f64).max(0.0);
                }
            }
            "justify" => {
                let sinks = self.nodes.iter_mut().filter(|n| n.fixed.is_none());
                for node in sinks.filter(|n| n.outs.is_empty()) {
                    node.depth = max_depth;
                }
            }
            _ => {}
        }
        let kx = if self.vertical {
            (height - node_width) / max_depth
        } else {
            (width - node_width) / max_depth
        };
        for node in self.nodes.iter_mut() {
            if self.vertical {
                node.y = node.depth * kx;
            } else {
                node.x = node.depth * kx;
            }
        }
        Some(())
    }

    /// `computeNodeDepths`: breadths in proportion to the values, then places along the
    /// columns, relaxed `iterations` times.
    fn depths(&mut self, gap: f64, (width, height): (f64, f64), iterations: usize) {
        // `prepareNodesByBreadth`: columns in order, their nodes in the order of the data.
        let mut columns: Vec<(f64, Vec<usize>)> = Vec::new();
        for i in 0..self.nodes.len() {
            let key = if self.vertical {
                self.nodes[i].y
            } else {
                self.nodes[i].x
            };
            match columns.iter_mut().find(|(k, _)| *k == key) {
                Some((_, column)) => column.push(i),
                None => columns.push((key, vec![i])),
            }
        }
        columns.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut columns: Vec<Vec<usize>> = columns.into_iter().map(|(_, c)| c).collect();
        let room = if self.vertical { width } else { height };
        let mut ky = f64::INFINITY;
        for column in &columns {
            let total: f64 = column.iter().map(|&i| self.nodes[i].value).sum();
            ky = ky.min((room - (column.len() as f64 - 1.0) * gap) / total);
        }
        for column in &columns {
            for (k, &i) in column.iter().enumerate() {
                let node = &mut self.nodes[i];
                let breadth = node.value * ky;
                if self.vertical {
                    (node.x, node.dx) = (k as f64, breadth);
                } else {
                    (node.y, node.dy) = (k as f64, breadth);
                }
            }
        }
        for edge in self.edges.iter_mut() {
            edge.dy = edge.value * ky;
        }
        self.collisions(&mut columns, gap, room);
        let mut alpha = 1.0;
        for _ in 0..iterations {
            alpha *= 0.99;
            self.relax(&columns, alpha, true);
            self.collisions(&mut columns, gap, room);
            self.relax(&columns, alpha, false);
            self.collisions(&mut columns, gap, room);
        }
    }

    /// `resolveCollisions`: each column's nodes in order, pushed apart by `gap`, then back
    /// inside `room` from its far end.
    fn collisions(&mut self, columns: &mut [Vec<usize>], gap: f64, room: f64) {
        for column in columns.iter_mut() {
            column.sort_by(|&a, &b| self.along(a).0.total_cmp(&self.along(b).0));
            let mut y0 = 0.0;
            for &i in column.iter() {
                let (at, size) = self.along(i);
                let dy = y0 - at;
                if dy > 0.0 {
                    self.set_along(i, at + dy);
                }
                let (at, _) = self.along(i);
                y0 = at + size + gap;
            }
            let Some(&last) = column.last() else {
                continue;
            };
            let dy = y0 - gap - room;
            if dy > 0.0 {
                let at = self.along(last).0 - dy;
                self.set_along(last, at);
                let mut y0 = at;
                for &i in column.iter().rev().skip(1) {
                    let (at, size) = self.along(i);
                    let dy = at + size + gap - y0;
                    if dy > 0.0 {
                        self.set_along(i, at - dy);
                    }
                    y0 = self.along(i).0;
                }
            }
        }
    }

    /// `relaxRightToLeft` (`backward`) and `relaxLeftToRight`: each node moved towards the
    /// value-weighted center of the nodes it links to on that side, by `alpha` of the way.
    fn relax(&mut self, columns: &[Vec<usize>], alpha: f64, backward: bool) {
        let order: Vec<&Vec<usize>> = if backward {
            columns.iter().rev().collect()
        } else {
            columns.iter().collect()
        };
        for column in order {
            for &i in column {
                let links = if backward {
                    &self.nodes[i].outs
                } else {
                    &self.nodes[i].ins
                };
                if links.is_empty() {
                    continue;
                }
                let other = |e: usize| {
                    let edge = &self.edges[e];
                    if backward { edge.target } else { edge.source }
                };
                let weighted =
                    sum(links.iter().map(|&e| self.center(other(e)) * self.edges[e].value));
                let mut y = weighted / sum(links.iter().map(|&e| self.edges[e].value));
                if y.is_nan() {
                    y = sum(links.iter().map(|&e| self.center(other(e)))) / links.len() as f64;
                }
                let at = self.along(i).0 + (y - self.center(i)) * alpha;
                self.set_along(i, at);
            }
        }
    }

    /// `computeEdgeDepths`: each node's links leave and arrive in the order of the nodes at
    /// their other ends.
    fn edge_depths(&mut self) {
        let key = |n: &Node<'_>| if self.vertical { n.x } else { n.y };
        let mut orders = Vec::with_capacity(self.nodes.len());
        for node in self.nodes.iter() {
            let mut outs = node.outs.clone();
            outs.sort_by(|&a, &b| {
                let (a, b) = (
                    &self.nodes[self.edges[a].target],
                    &self.nodes[self.edges[b].target],
                );
                key(a).total_cmp(&key(b))
            });
            let mut ins = node.ins.clone();
            ins.sort_by(|&a, &b| {
                let (a, b) = (
                    &self.nodes[self.edges[a].source],
                    &self.nodes[self.edges[b].source],
                );
                key(a).total_cmp(&key(b))
            });
            orders.push((outs, ins));
        }
        for (i, (outs, ins)) in orders.into_iter().enumerate() {
            let mut sy = 0.0;
            for &e in &outs {
                self.edges[e].sy = sy;
                sy += self.edges[e].dy;
            }
            let mut ty = 0.0;
            for &e in &ins {
                self.edges[e].ty = ty;
                ty += self.edges[e].dy;
            }
            (self.nodes[i].outs, self.nodes[i].ins) = (outs, ins);
        }
    }
}

/// The series' level for `depth`: the last one given for it, as `ECharts` keeps.
fn level(s: &Value, depth: f64) -> Option<&Value> {
    let levels = s.get("levels").items();
    levels.iter().rev().find(|l| l.get("depth").num() == Some(depth))
}

/// An option of a node or link, looked up as its model is: in the item, then the series' level
/// for `depth`, then the series.
fn get<'o>(s: &'o Value, item: &'o Value, depth: f64, path: &[&str]) -> &'o Value {
    let own = item.path(path);
    if !own.is_null() {
        return own;
    }
    if let Some(level) = level(s, depth) {
        let v = level.path(path);
        if !v.is_null() {
            return v;
        }
    }
    s.path(path)
}

/// The graph of the series `opt` laid out in a box of `width` × `height`, as `sankeyLayout`
/// lays it out; `None` when its links form a cycle, which `ECharts` refuses.
fn lay_out(opt: &Value, width: f64, height: f64) -> Option<(Vec<Node<'_>>, Vec<Edge<'_>>)> {
    let (mut nodes, mut edges) = graph(opt);
    // `computeNodeValues`.
    for node in &mut nodes {
        let out = sum(node.outs.iter().map(|&e| edges[e].value));
        let into = sum(node.ins.iter().map(|&e| edges[e].value));
        let own = node.item.get("value").num().unwrap_or(0.0);
        node.value = out.max(into).max(own);
    }
    let iterations = if nodes.iter().any(|n| n.value == 0.0) {
        0
    } else {
        opt.get("layoutIterations").num().unwrap_or(32.0).max(0.0) as usize
    };
    let vertical = opt.get("orient").str() == Some("vertical");
    let node_width = opt.get("nodeWidth").num().unwrap_or(20.0);
    let gap = opt.get("nodeGap").num().unwrap_or(8.0);
    let align = opt.get("nodeAlign").str().unwrap_or("justify");
    let mut laid = Layout {
        nodes: &mut nodes,
        edges: &mut edges,
        vertical,
    };
    laid.breadths(node_width, (width, height), align)?;
    laid.depths(gap, (width, height), iterations);
    laid.edge_depths();
    Some((nodes, edges))
}

pub fn paint(ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
    let opt = s.opt;
    let view = layout::rect(opt, ctx.rect, [0.0; 4]);
    let Some((nodes, edges)) = lay_out(opt, f64::from(view.w), f64::from(view.h)) else {
        return;
    };
    let vertical = opt.get("orient").str() == Some("vertical");

    // `sankeyVisual`: node colors along the series' palette by value, unless given.
    let own: Vec<Color> = opt.get("color").items().iter().filter_map(color_of).collect();
    let colors = if own.is_empty() {
        palette(o).iter().map(Fill::color).collect()
    } else {
        own
    };
    let (min, max) = nodes.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), n| {
        (lo.min(n.value), hi.max(n.value))
    });
    let fills: Vec<Fill> = (nodes.iter())
        .map(|n| {
            let given = Fill::of(get(opt, n.item, n.depth, &["itemStyle", "color"]));
            given.unwrap_or_else(|| {
                let t = if max > min {
                    ((n.value - min) / (max - min)).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                Fill::Solid(lerp_colors(&colors, t as f32))
            })
        })
        .collect();

    let (ox, oy) = (f64::from(view.x), f64::from(view.y));
    let clip = ctx.rect;
    let px = |v: f64| v as f32;
    for edge in &edges {
        let (n1, n2) = (&nodes[edge.source], &nodes[edge.target]);
        let style = |key: &str| get(opt, edge.item, n1.depth, &["lineStyle", key]);
        let c = style("curveness").num().unwrap_or(0.5);
        let extent = edge.dy.max(1.0);
        let (x1, y1, x2, y2) = if vertical {
            (n1.x + edge.sy, n1.y + n1.dy, n2.x + edge.ty, n2.y)
        } else {
            (n1.x + n1.dx, n1.y + edge.sy, n2.x, n2.y + edge.ty)
        };
        let (x1, y1, x2, y2) = (x1 + ox, y1 + oy, x2 + ox, y2 + oy);
        if ![x1, y1, x2, y2, extent].iter().all(|v| v.is_finite()) {
            continue;
        }
        let mut path = Path::new();
        path.move_to(px(x1), px(y1));
        if vertical {
            let (cy1, cy2) = (y1 * (1.0 - c) + y2 * c, y1 * c + y2 * (1.0 - c));
            path.cubic_to(px(x1), px(cy1), px(x2), px(cy2), px(x2), px(y2));
            path.line_to(px(x2 + extent), px(y2));
            let (x1, x2) = (x1 + extent, x2 + extent);
            path.cubic_to(px(x2), px(cy2), px(x1), px(cy1), px(x1), px(y1));
        } else {
            let (cx1, cx2) = (x1 * (1.0 - c) + x2 * c, x1 * c + x2 * (1.0 - c));
            path.cubic_to(px(cx1), px(y1), px(cx2), px(y2), px(x2), px(y2));
            path.line_to(px(x2), px(y2 + extent));
            let (y1, y2) = (y1 + extent, y2 + extent);
            path.cubic_to(px(cx2), px(y2), px(cx1), px(y1), px(x1), px(y1));
        }
        path.close();
        // `applyCurveStyle`: the color of either end, or a gradient from one to the other.
        let (from, to) = (fills[edge.source].color(), fills[edge.target].color());
        let fill = match style("color") {
            Value::String(c) if c == "source" => Fill::Solid(from),
            Value::String(c) if c == "target" => Fill::Solid(to),
            Value::String(c) if c == "gradient" => Fill::Linear {
                line: if vertical {
                    [0.0, 0.0, 0.0, 1.0]
                } else {
                    [0.0, 0.0, 1.0, 0.0]
                },
                stops: vec![(0.0, from), (1.0, to)],
                global: false,
            },
            v => Fill::of(v).unwrap_or(Fill::Solid(Color::hex(0x86878c))),
        };
        let opacity = style("opacity").num().unwrap_or(0.2) as f32;
        ctx.fill_path(&path, &fill.faded(opacity), clip);
    }

    // Labels go over every node and link, as `ECharts` lifts a label 2 `z2` above its node.
    let mut labels = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let item_style = |key: &str| get(opt, node.item, node.depth, &["itemStyle", key]);
        let name = node.item.get("name").text();
        let rect = Rect::new(px(node.x + ox), px(node.y + oy), px(node.dx), px(node.dy));
        if ![rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite()) {
            continue;
        }
        let opacity = item_style("opacity").num().unwrap_or(1.0) as f32;
        let fill = fills[i].clone().faded(opacity);
        ctx.fill_round_rect(rect, radii(item_style("borderRadius")), &fill);
        // zrender strokes 1 px wide unless told otherwise.
        let border = item_style("borderWidth").num().unwrap_or(1.0) as f32;
        if border > 0.0
            && let Some(color) = color_of(item_style("borderColor"))
        {
            ctx.stroke_rect(rect, &LineStyle::solid(color, border));
        }
        ctx.out.hits.push(Hit {
            shape: Shape::Rect(rect),
            series: s.index,
            index: i,
            color: fill.color(),
            spot: None,
            text: Some((
                name.clone().unwrap_or_else(|| node.id.clone()),
                js_number(node.value),
            )),
        });
        let label = |key: &str| get(opt, node.item, node.depth, &["label", key]);
        if label("show").bool() == Some(false) {
            continue;
        }
        let text = match label("formatter").str() {
            Some(f) => f
                .replace("{b}", name.as_deref().unwrap_or_default())
                .replace("{c}", &js_number(node.value))
                .replace("{a}", &s.name),
            None => node.id.clone(),
        };
        let position = label("position").str().unwrap_or("right");
        let distance = label("distance").num().unwrap_or(5.0) as f32;
        let inside = position.starts_with("inside");
        let options = merged(opt, node.item, node.depth, "label");
        let st = TextStyle {
            color: label_color(&options, &fill, inside),
            ..ctx.base
        }
        .with(&options);
        labels.push((text, place(rect, position, distance), st));
    }
    for (text, (at, align, valign), st) in labels {
        ctx.text(&text, at, align, valign, &st);
    }
}

/// The options under `key` of a node or link, merged as its model is: the series', covered by
/// its level's, covered by its own.
fn merged(s: &Value, item: &Value, depth: f64, key: &str) -> Value {
    let level = level(s, depth).map_or(&Value::Null, |l| l.get(key));
    let mut map = Map::new();
    for v in [s.get(key), level, item.get(key)] {
        for (k, v) in v.members() {
            map.insert(k.to_string(), v.clone());
        }
    }
    Value::Object(map)
}

/// Where zrender's `calculateTextPosition` puts a label at `position` of `rect`, `distance`
/// away: the anchor and its alignment.
fn place(rect: Rect, position: &str, distance: f32) -> ((f32, f32), Align, VAlign) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match position {
        "left" => ((x - distance, cy), Align::Right, VAlign::Middle),
        "top" => ((cx, y - distance), Align::Center, VAlign::Bottom),
        "bottom" => ((cx, y + h + distance), Align::Center, VAlign::Top),
        "inside" => ((cx, cy), Align::Center, VAlign::Middle),
        "insideLeft" => ((x + distance, cy), Align::Left, VAlign::Middle),
        "insideRight" => ((x + w - distance, cy), Align::Right, VAlign::Middle),
        "insideTop" => ((cx, y + distance), Align::Center, VAlign::Top),
        "insideBottom" => ((cx, y + h - distance), Align::Center, VAlign::Bottom),
        "insideTopLeft" => ((x + distance, y + distance), Align::Left, VAlign::Top),
        "insideTopRight" => ((x + w - distance, y + distance), Align::Right, VAlign::Top),
        "insideBottomLeft" => (
            (x + distance, y + h - distance),
            Align::Left,
            VAlign::Bottom,
        ),
        "insideBottomRight" => (
            (x + w - distance, y + h - distance),
            Align::Right,
            VAlign::Bottom,
        ),
        _ => ((x + w + distance, cy), Align::Left, VAlign::Middle),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(json: &str) -> Value {
        Value::parse(json).unwrap()
    }

    /// The graph of `ECharts`' simple sankey example.
    const SIMPLE: &str = r#"{"data":[{"name":"a"},{"name":"b"},{"name":"a1"},{"name":"a2"},
        {"name":"b1"},{"name":"c"}],
        "links":[{"source":"a","target":"a1","value":5},{"source":"a","target":"a2","value":3},
        {"source":"b","target":"b1","value":8},{"source":"a","target":"b1","value":3},
        {"source":"b1","target":"a1","value":1},{"source":"b1","target":"c","value":2}]}"#;

    #[test]
    fn nodes_take_their_larger_flow_and_sinks_move_to_the_last_column() {
        let opt = option(SIMPLE);
        let (nodes, _) = lay_out(&opt, 100.0, 100.0).unwrap();
        let values: Vec<f64> = nodes.iter().map(|n| n.value).collect();
        assert_eq!(values, [11.0, 8.0, 6.0, 3.0, 11.0, 2.0]);
        // `justify`: a2 links nowhere, so it joins the last column, 80 px across.
        let xs: Vec<f64> = nodes.iter().map(|n| n.x).collect();
        assert_eq!(xs, [0.0, 0.0, 80.0, 80.0, 40.0, 80.0]);
    }

    #[test]
    fn columns_hold_their_nodes_apart_and_links_fill_their_ends() {
        let opt = option(SIMPLE);
        let (nodes, edges) = lay_out(&opt, 100.0, 100.0).unwrap();
        // The fullest column sets the scale: 11 + 8 over 100 px less one 8 px gap.
        let ky = 92.0 / 19.0;
        assert!((nodes[0].dy - 11.0 * ky).abs() < 1e-9);
        for x in [0.0, 40.0, 80.0] {
            let mut column: Vec<&Node<'_>> = nodes.iter().filter(|n| n.x == x).collect();
            column.sort_by(|a, b| a.y.total_cmp(&b.y));
            assert!(column[0].y >= -1e-9);
            for pair in column.windows(2) {
                assert!(pair[1].y >= pair[0].y + pair[0].dy + 8.0 - 1e-9);
            }
            let last = column[column.len() - 1];
            assert!(last.y + last.dy <= 100.0 + 1e-9);
        }
        // a's three links leave it one under the other, down its whole height.
        let mut outs: Vec<&Edge<'_>> = edges.iter().filter(|e| e.source == 0).collect();
        outs.sort_by(|a, b| a.sy.total_cmp(&b.sy));
        assert_eq!(outs[0].sy, 0.0);
        let last = outs[outs.len() - 1];
        assert!((last.sy + last.dy - nodes[0].dy).abs() < 1e-9);
    }

    #[test]
    fn right_alignment_puts_a_source_beside_the_node_it_feeds() {
        // p → q → r and s → r.
        let depths = |align: &str| {
            let opt = option(&format!(
                r#"{{"nodeAlign":"{align}","data":[{{"name":"p"}},{{"name":"q"}},{{"name":"r"}},
                {{"name":"s"}}],"links":[{{"source":"p","target":"q","value":1}},
                {{"source":"q","target":"r","value":1}},{{"source":"s","target":"r","value":1}}]}}"#
            ));
            let (nodes, _) = lay_out(&opt, 100.0, 100.0).unwrap();
            nodes.iter().map(|n| n.depth).collect::<Vec<f64>>()
        };
        assert_eq!(depths("left"), [0.0, 1.0, 2.0, 0.0]);
        assert_eq!(depths("right"), [0.0, 1.0, 2.0, 1.0]);
    }

    #[test]
    fn links_in_a_cycle_are_refused() {
        let opt = option(
            r#"{"data":[{"name":"a"},{"name":"b"}],"links":[{"source":"a","target":"b","value":1},
            {"source":1,"target":0,"value":1}]}"#,
        );
        assert!(lay_out(&opt, 100.0, 100.0).is_none());
    }

    #[test]
    fn options_come_from_the_item_then_the_last_level_for_its_depth_then_the_series() {
        let s = option(
            r##"{"itemStyle":{"color":"#000"},"label":{"fontSize":12,"color":"#000"},
            "levels":[{"depth":1,"itemStyle":{"color":"#111"}},
            {"depth":1,"itemStyle":{"color":"#222"},"label":{"fontSize":14}}]}"##,
        );
        let own = option(r##"{"itemStyle":{"color":"#333"},"label":{"color":"#444"}}"##);
        let plain = option("{}");
        let color = |item: &Value, depth: f64| {
            let v = get(&s, item, depth, &["itemStyle", "color"]);
            v.str().map(str::to_owned)
        };
        assert_eq!(color(&own, 1.0).as_deref(), Some("#333"));
        assert_eq!(color(&plain, 1.0).as_deref(), Some("#222"));
        assert_eq!(color(&plain, 0.0).as_deref(), Some("#000"));
        let label = merged(&s, &own, 1.0, "label");
        assert_eq!(label.get("fontSize").num(), Some(14.0));
        assert_eq!(label.get("color").str(), Some("#444"));
    }
}
