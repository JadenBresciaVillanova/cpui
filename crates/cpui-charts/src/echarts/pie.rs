//! Pie series (`pieLayout.js`, `labelLayout.js`).

use std::f32::consts::{PI, TAU};

use cpui_render::{Color, Path, Rect};

use super::draw::{Align, Ctx, LineStyle, Shapes, VAlign};
use super::layout;
use super::number::percent;
use super::style::{Fill, TextStyle, color_of, label_color};
use super::{Cell, Series, data_color};
use crate::json::Value;

/// The center and radii of a circular series in `ctx.rect`.
pub fn circle(ctx: &Ctx<'_, '_>, s: &Value, default_radius: [&str; 2]) -> ((f32, f32), [f32; 2]) {
    circle_in(ctx.rect, None, s, default_radius)
}

/// The center and radii of a circular series laid out in `container`, centered at `at` when
/// a coordinate system puts it there, as a matrix puts a pie in the cell its `center` names.
pub fn circle_in(
    container: Rect,
    at: Option<(f32, f32)>,
    s: &Value,
    default_radius: [&str; 2],
) -> ((f32, f32), [f32; 2]) {
    let view = layout::rect(s, container, [0.0; 4]);
    let view = if view.w > 0.0 && view.h > 0.0 {
        view
    } else {
        container
    };
    let c = s.get("center");
    let (cx, cy) = at.unwrap_or_else(|| {
        let (w, h) = (f64::from(view.w), f64::from(view.h));
        (
            percent(c.at(0), w).unwrap_or(w / 2.0) as f32 + view.x,
            percent(c.at(1), h).unwrap_or(h / 2.0) as f32 + view.y,
        )
    });
    let size = f64::from(view.w.min(view.h)) / 2.0;
    let r = s.get("radius");
    let (r0, r1) = match r {
        Value::Array(items) => (
            percent(items.first().unwrap_or(&Value::Null), size).unwrap_or(0.0),
            percent(items.get(1).unwrap_or(&Value::Null), size).unwrap_or(size * 0.5),
        ),
        Value::Null => (
            percent(&Value::String(default_radius[0].into()), size).unwrap_or(0.0),
            percent(&Value::String(default_radius[1].into()), size).unwrap_or(size * 0.75),
        ),
        other => (0.0, percent(other, size).unwrap_or(size * 0.5)),
    };
    ((cx, cy), [r0 as f32, r1 as f32])
}

/// Adds an annular sector to `path`.
pub fn sector(path: &mut Path, c: (f32, f32), r0: f32, r1: f32, a0: f32, a1: f32) {
    if (a1 - a0).abs() >= TAU - 1e-4 {
        path.circle(c.0, c.1, r1);
        if r0 > 0.0 {
            path.circle_reversed(c.0, c.1, r0);
        }
        return;
    }
    path.move_to(c.0 + r1 * a0.cos(), c.1 + r1 * a0.sin());
    path.arc(c, r1, a0, a1);
    if r0 > 0.0 {
        path.line_to(c.0 + r0 * a1.cos(), c.1 + r0 * a1.sin());
        path.arc(c, r0, a1, a0);
    } else {
        path.line_to(c.0, c.1);
    }
    path.close();
}

struct Slot {
    i: usize,
    a0: f32,
    a1: f32,
    r: f32,
    fill: Fill,
}

/// Draws a pie, in the box `place` gives when a coordinate system lays it out.
pub fn paint(
    ctx: &mut Ctx<'_, '_>,
    o: &Value,
    s: &Series<'_>,
    place: Option<(Rect, Option<(f32, f32)>)>,
) {
    let ((cx, cy), [r0, r1]) = match place {
        Some((container, at)) => circle_in(container, at, s.opt, ["0", "50%"]),
        None => circle(ctx, s.opt, ["0", "50%"]),
    };
    let values: Vec<f64> = s
        .data
        .iter()
        .map(|d| d.cells.first().and_then(Cell::num).unwrap_or(f64::NAN))
        .collect();
    let shown: Vec<bool> = s
        .data
        .iter()
        .map(|d| !d.name.as_deref().is_some_and(|n| ctx.view.hidden(o, n)))
        .collect();
    let sum: f64 = values
        .iter()
        .zip(&shown)
        .filter(|&(v, &on)| on && v.is_finite())
        .map(|(v, _)| v.abs())
        .sum();
    let start = -(s.opt.get("startAngle").num().unwrap_or(90.0) as f32).to_radians();
    let clockwise = s.opt.get("clockwise").bool() != Some(false);
    let dir = if clockwise { 1.0 } else { -1.0 };
    let min_angle = (s.opt.get("minAngle").num().unwrap_or(0.0) as f32).to_radians();
    let pad = (s.opt.get("padAngle").num().unwrap_or(0.0) as f32).to_radians();
    let rose = s.opt.get("roseType").str().filter(|r| !r.is_empty());
    let total = match s.opt.get("endAngle").num() {
        Some(end) => (start - (-(end as f32).to_radians())).abs().min(TAU),
        None => TAU,
    };
    let count = values.iter().zip(&shown).filter(|&(v, &on)| on && v.is_finite()).count();
    let max = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f64::NEG_INFINITY, f64::max);
    let min = values.iter().copied().filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min);
    let unit = if sum > 0.0 { total / sum as f32 } else { 0.0 };
    let mut angle = start;
    let mut slots = Vec::new();
    for (i, &v) in values.iter().enumerate() {
        if !v.is_finite() || !shown[i] {
            continue;
        }
        let mut a = if rose == Some("area") {
            total / count.max(1) as f32
        } else {
            v.abs() as f32 * unit
        };
        if a < min_angle {
            a = min_angle;
        }
        let r = match rose {
            Some(_) if max > min => r0 + (r1 - r0) * ((v - min) / (max - min)) as f32,
            _ => r1,
        };
        let (a0, a1) = (angle, angle + dir * a);
        let (p0, p1) = if a > pad {
            (a0 + dir * pad / 2.0, a1 - dir * pad / 2.0)
        } else {
            (a0, a1)
        };
        slots.push(Slot {
            i,
            a0: p0.min(p1),
            a1: p0.max(p1),
            r,
            fill: data_color(o, s, i),
        });
        angle = a1;
    }
    let item_style = s.opt.get("itemStyle");
    let bw = item_style.get("borderWidth").num().unwrap_or(0.0) as f32;
    // No border unless a color is set: ECharts strokes with `borderColor` only.
    let bc = color_of(item_style.get("borderColor"));
    let opacity = item_style.get("opacity").num().unwrap_or(1.0) as f32;
    let radius_opt = item_style.get("borderRadius");
    let clip = ctx.rect;
    if slots.is_empty() && s.opt.get("showEmptyCircle").bool() != Some(false) {
        let mut path = Path::new();
        sector(&mut path, (cx, cy), r0, r1, 0.0, TAU);
        let c =
            color_of(s.opt.path(&["emptyCircleStyle", "color"])).unwrap_or(Color::hex(0xd3d3d3));
        ctx.fill_path(&path, &Fill::Solid(c), clip);
    }
    for slot in &slots {
        let mut path = Path::new();
        let own = s.data[slot.i].item.map(|it| it.get("itemStyle")).unwrap_or(&Value::Null);
        let rad = own.get("borderRadius").num().or_else(|| radius_opt.num()).unwrap_or(0.0) as f32;
        if rad > 0.0 {
            rounded_sector(&mut path, (cx, cy), r0, slot.r, slot.a0, slot.a1, rad);
        } else {
            sector(&mut path, (cx, cy), r0, slot.r, slot.a0, slot.a1);
        }
        let fill = slot.fill.clone().faded(own.get("opacity").num().map_or(opacity, |o| o as f32));
        ctx.fill_path(&path, &fill, clip);
        ctx.out.hits.push(super::interact::Hit {
            shape: super::interact::Shape::Sector {
                c: (cx, cy),
                r0,
                r1: slot.r,
                a0: slot.a0,
                a1: slot.a1,
            },
            series: s.index,
            index: slot.i,
            color: fill.color(),
            spot: None,
            text: None,
        });
        let w = own.get("borderWidth").num().map_or(bw, |w| w as f32);
        if w > 0.0
            && let Some(c) = color_of(own.get("borderColor")).or(bc)
        {
            ctx.stroke_path(&path, &LineStyle::solid(c, w), clip);
        }
    }
    labels(ctx, s, &slots, (cx, cy), r0);
}

/// A sector with rounded corners.
pub(crate) fn rounded_sector(
    path: &mut Path,
    c: (f32, f32),
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
    rad: f32,
) {
    let span = a1 - a0;
    let rad = rad.min((r1 - r0) / 2.0).min(r1 * span / 2.0).max(0.0);
    if rad <= 0.5 {
        return sector(path, c, r0, r1, a0, a1);
    }
    let d1 = rad / r1;
    let at = |r: f32, a: f32| (c.0 + r * a.cos(), c.1 + r * a.sin());
    let p = at(r1 - rad, a0);
    path.move_to(p.0, p.1);
    let q = at(r1, a0 + d1);
    path.quad_to(at(r1, a0).0, at(r1, a0).1, q.0, q.1);
    path.arc(c, r1, a0 + d1, a1 - d1);
    let e = at(r1 - rad, a1);
    path.quad_to(at(r1, a1).0, at(r1, a1).1, e.0, e.1);
    if r0 > 0.0 {
        let d0 = rad / r0.max(1.0);
        let f = at(r0, a1 - d0);
        path.line_to(at(r0 + rad, a1).0, at(r0 + rad, a1).1);
        path.quad_to(at(r0, a1).0, at(r0, a1).1, f.0, f.1);
        path.arc(c, r0, a1 - d0, a0 + d0);
        let g = at(r0 + rad, a0);
        path.quad_to(at(r0, a0).0, at(r0, a0).1, g.0, g.1);
    } else {
        path.line_to(c.0, c.1);
    }
    path.close();
}

struct PieLabel {
    text: String,
    /// Line points: on the sector, at the bend, at the end.
    pts: [(f32, f32); 3],
    x: f32,
    y: f32,
    h: f32,
    left: bool,
    color: Color,
}

fn labels(ctx: &mut Ctx<'_, '_>, s: &Series<'_>, slots: &[Slot], (cx, cy): (f32, f32), r0: f32) {
    let label = s.opt.get("label");
    if !label.get("show").truthy() {
        return;
    }
    let position = label.get("position").str().unwrap_or("outside");
    let line = s.opt.get("labelLine");
    let len1 = line.get("length").num().unwrap_or(15.0) as f32;
    let len2 = line.get("length2").num().unwrap_or(15.0) as f32;
    let gap = label.get("distanceToLabelLine").num().unwrap_or(5.0) as f32;
    let st = TextStyle {
        color: Color::hex(0x3c3c41),
        ..ctx.base
    }
    .with(label);
    let total: f64 = slots
        .iter()
        .filter_map(|sl| s.data[sl.i].cells.first().and_then(Cell::num))
        .sum();
    let mut outs: Vec<PieLabel> = Vec::new();
    for slot in slots {
        let d = &s.data[slot.i];
        let own = d.item.map(|it| it.get("label")).unwrap_or(&Value::Null);
        if own.get("show").bool() == Some(false) {
            continue;
        }
        let v = d.cells.first().and_then(Cell::num).unwrap_or(0.0);
        let name = d.name.clone().unwrap_or_default();
        let text = match label.get("formatter").str() {
            Some(f) => {
                let pct = if total > 0.0 {
                    super::number::round(v / total * 100.0, 2)
                } else {
                    0.0
                };
                f.replace("{a}", &s.name)
                    .replace("{b}", &name)
                    .replace("{c}", &crate::json::js_number(v))
                    .replace("{d}", &crate::json::js_number(pct))
            }
            None => name,
        };
        let mid = (slot.a0 + slot.a1) / 2.0;
        let (dx, dy) = (mid.cos(), mid.sin());
        let st_own = st.with(own);
        match position {
            "inside" | "inner" => {
                let r = (slot.r + r0) / 2.0;
                ctx.text(
                    &text,
                    (cx + r * dx, cy + r * dy),
                    Align::Center,
                    VAlign::Middle,
                    &TextStyle {
                        color: label_color(label, &slot.fill, true),
                        ..st_own
                    }
                    .with(label)
                    .with(own),
                );
            }
            "center" => {
                ctx.text(&text, (cx, cy), Align::Center, VAlign::Middle, &st_own);
            }
            _ => {
                let r = slot.r;
                let p1 = (cx + r * dx, cy + r * dy);
                let p2 = (p1.0 + dx * len1, p1.1 + dy * len1);
                let left = dx < 0.0;
                let p3 = (p2.0 + if left { -len2 } else { len2 }, p2.1);
                let (_, h) = ctx.text_size(&text, &st_own);
                outs.push(PieLabel {
                    text,
                    pts: [p1, p2, p3],
                    x: p3.0 + if left { -gap } else { gap },
                    y: p3.1,
                    h,
                    left,
                    color: slot.fill.color(),
                });
            }
        }
    }
    if s.opt.get("avoidLabelOverlap").bool() != Some(false) {
        for side in [true, false] {
            let mut idx: Vec<usize> = (0..outs.len()).filter(|&i| outs[i].left == side).collect();
            idx.sort_by(|&a, &b| outs[a].y.total_cmp(&outs[b].y));
            // Push down to clear the label above, then back up from the bottom edge.
            for k in 1..idx.len() {
                let (prev, cur) = (idx[k - 1], idx[k]);
                let min_y = outs[prev].y + (outs[prev].h + outs[cur].h) / 2.0;
                if outs[cur].y < min_y {
                    outs[cur].y = min_y;
                }
            }
            let bottom = ctx.rect.bottom();
            for k in (0..idx.len()).rev() {
                let cur = idx[k];
                let max_y = if k + 1 < idx.len() {
                    outs[idx[k + 1]].y - (outs[idx[k + 1]].h + outs[cur].h) / 2.0
                } else {
                    bottom - outs[cur].h / 2.0
                };
                if outs[cur].y > max_y {
                    outs[cur].y = max_y;
                }
            }
        }
        for l in &mut outs {
            if (l.y - l.pts[2].1).abs() > 0.01 {
                l.pts[1].1 = l.y;
                l.pts[2].1 = l.y;
            }
        }
    }
    let show_line = line.get("show").bool() != Some(false);
    let ls_opt = line.get("lineStyle");
    let clip = ctx.rect;
    for l in &outs {
        if show_line {
            let ls = LineStyle::of(ls_opt, l.color, 1.0);
            ctx.polyline(&l.pts, &ls, clip);
        }
        ctx.text(
            &l.text,
            (l.x, l.y),
            if l.left { Align::Right } else { Align::Left },
            VAlign::Middle,
            &st,
        );
    }
    let _ = (PI, Rect::new(0.0, 0.0, 0.0, 0.0));
}
