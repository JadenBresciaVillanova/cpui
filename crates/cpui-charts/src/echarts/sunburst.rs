//! Sunbursts: ECharts' `sunburstLayout` and `sunburstVisual`. Labels, which turn with their
//! sectors, are not drawn.

use std::f32::consts::TAU;

use cpui_render::{Color, Path};

use super::draw::{Ctx, LineStyle, radii};
use super::number::percent;
use super::style::{Fill, color_of};
use super::{Series, pie};
use crate::json::Value;

struct Node<'o> {
    item: Option<&'o Value>,
    name: String,
    value: f64,
    depth: usize,
    children: Vec<Node<'o>>,
}

fn read<'o>(item: Option<&'o Value>, children: &'o [Value], depth: usize) -> Node<'o> {
    let kids: Vec<Node<'o>> = children
        .iter()
        .map(|c| read(Some(c), c.get("children").items(), depth + 1))
        .collect();
    let sum: f64 = kids.iter().map(|k| k.value).sum();
    let own = item.and_then(|it| it.get("value").num().or_else(|| it.get("value").at(0).num()));
    Node {
        item,
        name: item.and_then(|it| it.get("name").text()).unwrap_or_default(),
        value: own.unwrap_or(sum).max(0.0),
        depth,
        children: kids,
    }
}

fn height(n: &Node<'_>) -> usize {
    n.children.iter().map(|c| 1 + height(c)).max().unwrap_or(0)
}

fn sort(n: &mut Node<'_>, order: Option<&str>) {
    match order {
        Some("desc") => n.children.sort_by(|a, b| b.value.total_cmp(&a.value)),
        Some("asc") => n.children.sort_by(|a, b| a.value.total_cmp(&b.value)),
        _ => {}
    }
    for c in &mut n.children {
        sort(c, order);
    }
}

struct Ring {
    center: (f32, f32),
    r0: f32,
    per_level: f32,
    size: f32,
    unit: f32,
    dir: f32,
    tree_height: usize,
    visual: Option<super::component::VisualMap>,
}

pub fn paint(ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
    let opt = s.opt;
    let mut root = read(None, opt.get("data").items(), 0);
    sort(&mut root, opt.get("sort").str());
    let ((cx, cy), [r0, r1]) = pie::circle(ctx, opt, ["0", "75%"]);
    let view = super::layout::rect(opt, ctx.rect, [0.0; 4]);
    let view = if view.w > 0.0 && view.h > 0.0 {
        view
    } else {
        ctx.rect
    };
    let tree_height = height(&root);
    let sum = root.value as f32;
    let count = root.children.len().max(1) as f32;
    let palette = super::palette(o);
    let ring = Ring {
        center: (cx, cy),
        r0,
        per_level: (r1 - r0) / tree_height.max(1) as f32,
        size: view.w.min(view.h),
        unit: TAU / if sum > 0.0 { sum } else { count },
        dir: if opt.get("clockwise").bool() == Some(false) {
            -1.0
        } else {
            1.0
        },
        tree_height,
        visual: super::component::VisualMap::of(o, s.index),
    };
    let start = -(opt.get("startAngle").num().unwrap_or(90.0) as f32).to_radians();
    let mut names: Vec<String> = Vec::new();
    let mut at = start;
    for (i, top) in root.children.iter().enumerate() {
        // Each top node's palette color, by name, lighter on deeper levels.
        let key = if top.name.is_empty() {
            format!("\0{i}")
        } else {
            top.name.clone()
        };
        let slot = names.iter().position(|n| *n == key).unwrap_or_else(|| {
            names.push(key);
            names.len() - 1
        });
        let base = palette[slot % palette.len()].color();
        at = node(ctx, opt, &ring, top, at, base);
    }
}

/// Draws `n` from angle `start` and its children; returns its end angle.
fn node(
    ctx: &mut Ctx<'_, '_>,
    s: &Value,
    ring: &Ring,
    n: &Node<'_>,
    start: f32,
    base: Color,
) -> f32 {
    let min_angle = (s.get("minAngle").num().unwrap_or(0.0) as f32).to_radians();
    let angle = (n.value as f32 * ring.unit).max(min_angle);
    let end = start + ring.dir * angle;
    let level = s.get("levels").items().get(n.depth).unwrap_or(&Value::Null);
    let pick = |path: &[&str]| -> &Value {
        let own = n.item.map(|it| it.path(path)).filter(|v| !v.is_null());
        own.or_else(|| Some(level.path(path)).filter(|v| !v.is_null()))
            .unwrap_or_else(|| s.path(path))
    };
    let depth = n.depth - 1;
    let mut a = ring.r0 + ring.per_level * depth as f32;
    let mut b = a + ring.per_level;
    let half = f64::from(ring.size) / 2.0;
    let (lr0, lr) = match level.get("radius") {
        Value::Array(r) => (
            r.first().unwrap_or(&Value::Null),
            r.get(1).unwrap_or(&Value::Null),
        ),
        _ => (level.get("r0"), level.get("r")),
    };
    if let Some(v) = percent(lr0, half) {
        a = v as f32;
    }
    if let Some(v) = percent(lr, half) {
        b = v as f32;
    }
    let mapped = ring
        .visual
        .as_ref()
        .and_then(|v| v.color(&[super::Cell::Num(n.value)]))
        .map(Fill::Solid);
    let fill = Fill::of(pick(&["itemStyle", "color"])).or(mapped).unwrap_or_else(|| {
        let lift = if n.depth > 1 && ring.tree_height > 1 {
            (n.depth - 1) as f32 / (ring.tree_height - 1) as f32 * 0.5
        } else {
            0.0
        };
        let l = |c: f32| c * (1.0 - lift) + lift;
        Fill::Solid(Color {
            r: l(base.r),
            g: l(base.g),
            b: l(base.b),
            a: base.a,
        })
    });
    let opacity = pick(&["itemStyle", "opacity"]).num().unwrap_or(1.0) as f32;
    let (a0, a1) = if ring.dir > 0.0 {
        (start, end)
    } else {
        (end, start)
    };
    if (a1 - a0).abs() > 0.0 && b > a {
        let mut path = Path::new();
        let rad = radii(pick(&["itemStyle", "borderRadius"]))[0];
        if rad > 0.0 && (a1 - a0) < TAU - 1e-4 {
            pie::rounded_sector(&mut path, ring.center, a, b, a0, a1, rad);
        } else {
            pie::sector(&mut path, ring.center, a, b, a0, a1);
        }
        let clip = ctx.clip();
        ctx.fill_path(&path, &fill.clone().faded(opacity), clip);
        let bw = pick(&["itemStyle", "borderWidth"]).num().unwrap_or(1.0) as f32;
        if bw > 0.0 {
            let bc = color_of(pick(&["itemStyle", "borderColor"])).unwrap_or(Color::hex(0xffffff));
            ctx.stroke_path(
                &path,
                &LineStyle {
                    color: bc,
                    width: bw,
                    dash: None,
                    opacity: 1.0,
                },
                clip,
            );
        }
    }
    let mut at = start;
    for c in &n.children {
        at = node(ctx, s, ring, c, at, base);
    }
    end
}
