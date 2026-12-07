//! Funnel, gauge and radar series.

use std::f32::consts::{PI, TAU};

use cpui_render::{Color, Path, Rect};

use super::draw::{Align, Ctx, LineStyle, VAlign};
use super::layout;
use super::number::{percent, round};
use super::pie::{circle, sector};
use super::style::{Fill, TextStyle, color_of};
use super::symbol;
use super::{Cell, Series, data_color};
use crate::json::{Value, js_number};

pub fn funnel(ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
    let view = layout::rect(s.opt, ctx.rect, [0.0; 4]);
    let n = s.data.len();
    if n == 0 {
        return;
    }
    let gap = s.opt.get("gap").num().unwrap_or(0.0) as f32;
    let min = s.opt.get("min").num().unwrap_or(0.0);
    let max = s.opt.get("max").num().unwrap_or(100.0);
    let horizontal = s.opt.get("orient").str() == Some("horizontal");
    let along = if horizontal { view.h } else { view.w };
    let min_size = percent(s.opt.get("minSize"), f64::from(along)).unwrap_or(0.0) as f32;
    let max_size =
        percent(s.opt.get("maxSize"), f64::from(along)).unwrap_or(f64::from(along)) as f32;
    let values: Vec<f64> = s
        .data
        .iter()
        .map(|d| d.cells.first().and_then(Cell::num).unwrap_or(0.0))
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    match s.opt.get("sort").str() {
        Some("ascending") => order.sort_by(|&a, &b| values[a].total_cmp(&values[b])),
        Some("none") => {}
        _ => order.sort_by(|&a, &b| values[b].total_cmp(&values[a])),
    }
    let size = |v: f64| {
        let t = if max > min {
            ((v - min) / (max - min)).clamp(0.0, 1.0)
        } else {
            0.0
        } as f32;
        min_size + (max_size - min_size) * t
    };
    let length = if horizontal { view.w } else { view.h };
    let item = (length - gap * (n as f32 - 1.0)) / n as f32;
    let align = s.opt.get("funnelAlign").str().unwrap_or("center");
    let is = s.opt.get("itemStyle");
    let bw = is.get("borderWidth").num().unwrap_or(0.0) as f32;
    let bc = color_of(is.get("borderColor")).unwrap_or(Color::hex(0xffffff));
    let label = s.opt.get("label");
    let pos = label.get("position").str().unwrap_or("outside");
    let clip = ctx.rect;
    let mut at = if horizontal { view.x } else { view.y };
    for (k, &i) in order.iter().enumerate() {
        let w0 = size(values[i]);
        let w1 = order.get(k + 1).map_or(min_size, |&j| size(values[j]));
        let off = |w: f32| match align {
            "left" | "top" => 0.0,
            "right" | "bottom" => along - w,
            _ => (along - w) / 2.0,
        };
        let mut path = Path::new();
        let pts = if horizontal {
            let (x0, x1) = (at, at + item);
            [
                (x0, view.y + off(w0)),
                (x1, view.y + off(w1)),
                (x1, view.y + off(w1) + w1),
                (x0, view.y + off(w0) + w0),
            ]
        } else {
            let (y0, y1) = (at, at + item);
            [
                (view.x + off(w0), y0),
                (view.x + off(w0) + w0, y0),
                (view.x + off(w1) + w1, y1),
                (view.x + off(w1), y1),
            ]
        };
        path.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            path.line_to(p.0, p.1);
        }
        path.close();
        let fill = data_color(o, s, i);
        ctx.fill_path(&path, &fill, clip);
        if let Some(b) = path.bounds() {
            ctx.out.hits.push(super::interact::Hit { shape: super::interact::Shape::Rect(b), series: s.index, index: i, color: fill.color(), spot: None, text: None });
        }
        if bw > 0.0 {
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
        if label.get("show").bool() != Some(false) {
            let text = s.data[i].name.clone().unwrap_or_default();
            let text = match label.get("formatter").str() {
                Some(f) => f
                    .replace("{b}", &text)
                    .replace("{c}", &js_number(values[i]))
                    .replace("{a}", &s.name),
                None => text,
            };
            let cx = (pts[0].0 + pts[1].0 + pts[2].0 + pts[3].0) / 4.0;
            let cy = (pts[0].1 + pts[1].1 + pts[2].1 + pts[3].1) / 4.0;
            if pos.starts_with("inside") || pos == "inner" || pos == "center" {
                let st = TextStyle {
                    color: Color::hex(0xffffff),
                    ..ctx.base
                }
                .with(label);
                ctx.text(&text, (cx, cy), Align::Center, VAlign::Middle, &st);
            } else {
                let st = TextStyle {
                    color: fill.color(),
                    ..ctx.base
                }
                .with(label);
                let len = s.opt.path(&["labelLine", "length"]).num().unwrap_or(20.0) as f32;
                let left = pos == "left";
                let edge = if left {
                    (pts[0].0 + pts[3].0) / 2.0
                } else {
                    (pts[1].0 + pts[2].0) / 2.0
                };
                let end = if left { edge - len } else { edge + len };
                if s.opt.path(&["labelLine", "show"]).bool() != Some(false) {
                    let ls =
                        LineStyle::of(s.opt.path(&["labelLine", "lineStyle"]), fill.color(), 1.0);
                    ctx.line((edge, cy), (end, cy), &ls, clip);
                }
                let x = if left { end - 5.0 } else { end + 5.0 };
                ctx.text(
                    &text,
                    (x, cy),
                    if left { Align::Right } else { Align::Left },
                    VAlign::Middle,
                    &st,
                );
            }
        }
        at += item + gap;
    }
}

pub fn gauge(ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
    let g = s.opt;
    let ((cx, cy), [_, r]) = circle(ctx, g, ["0", "75%"]);
    let r = match g.get("radius") {
        Value::Null => r,
        v => percent(v, f64::from(ctx.rect.w.min(ctx.rect.h)) / 2.0).unwrap_or(f64::from(r)) as f32,
    };
    let start = -(g.get("startAngle").num().unwrap_or(225.0) as f32).to_radians();
    let end_raw = -(g.get("endAngle").num().unwrap_or(-45.0) as f32).to_radians();
    let clockwise = g.get("clockwise").bool() != Some(false);
    let mut sweep = end_raw - start;
    if clockwise {
        while sweep <= 0.0 {
            sweep += TAU;
        }
    } else {
        while sweep >= 0.0 {
            sweep -= TAU;
        }
    }
    let min = g.get("min").num().unwrap_or(0.0);
    let max = g.get("max").num().unwrap_or(100.0);
    let angle_of = |v: f64| {
        let t = if max > min {
            ((v - min) / (max - min)).clamp(0.0, 1.0)
        } else {
            0.0
        } as f32;
        start + sweep * t
    };
    let clip = ctx.rect;
    let axis_line = g.get("axisLine");
    let aw = axis_line.path(&["lineStyle", "width"]).num().unwrap_or(10.0) as f32;
    if axis_line.get("show").bool() != Some(false) {
        let mut from = 0.0f32;
        for band in axis_line.path(&["lineStyle", "color"]).items() {
            let to = band.at(0).num().unwrap_or(1.0) as f32;
            let color = color_of(band.at(1)).unwrap_or(Color::hex(0xe8ebf0));
            let (a0, a1) = (start + sweep * from, start + sweep * to);
            let mut path = Path::new();
            sector(&mut path, (cx, cy), r - aw, r, a0.min(a1), a0.max(a1));
            ctx.fill_path(&path, &Fill::Solid(color), clip);
            from = to;
        }
    }
    let values: Vec<f64> = s
        .data
        .iter()
        .map(|d| d.cells.first().and_then(Cell::num).unwrap_or(0.0))
        .collect();
    let progress = g.get("progress");
    if progress.get("show").truthy() {
        let pw = progress.get("width").num().unwrap_or(10.0) as f32;
        let overlap = progress.get("overlap").bool() != Some(false);
        for (i, &v) in values.iter().enumerate() {
            let (a0, a1) = (start, angle_of(v));
            let (r1, r0) = if overlap {
                (r, r - pw)
            } else {
                (r - i as f32 * pw, r - (i + 1) as f32 * pw)
            };
            let mut path = Path::new();
            sector(&mut path, (cx, cy), r0, r1, a0.min(a1), a0.max(a1));
            ctx.fill_path(&path, &data_color(o, s, i), clip);
        }
    }
    let split = g.get("splitNumber").num().unwrap_or(10.0).max(1.0) as usize;
    let sl = g.get("splitLine");
    let tick = g.get("axisTick");
    let al = g.get("axisLabel");
    let unit = |a: f32| (a.cos(), a.sin());
    if sl.get("show").bool() != Some(false) {
        let len = percent(sl.get("length"), f64::from(r)).unwrap_or(10.0) as f32;
        let dist = percent(sl.get("distance"), f64::from(r)).unwrap_or(10.0) as f32 + aw;
        let ls = LineStyle::of(sl.get("lineStyle"), Color::hex(0x54555a), 3.0);
        for i in 0..=split {
            let (ux, uy) = unit(start + sweep * i as f32 / split as f32);
            ctx.line(
                (cx + ux * (r - dist), cy + uy * (r - dist)),
                (cx + ux * (r - dist - len), cy + uy * (r - dist - len)),
                &ls,
                clip,
            );
        }
    }
    if tick.get("show").bool() != Some(false) {
        let sub = tick.get("splitNumber").num().unwrap_or(5.0).max(1.0) as usize;
        let len = percent(tick.get("length"), f64::from(r)).unwrap_or(6.0) as f32;
        let dist = percent(tick.get("distance"), f64::from(r)).unwrap_or(10.0) as f32 + aw;
        let ls = LineStyle::of(tick.get("lineStyle"), Color::hex(0x6d6e73), 1.0);
        for i in 0..split {
            for j in 1..sub {
                let t = (i as f32 + j as f32 / sub as f32) / split as f32;
                let (ux, uy) = unit(start + sweep * t);
                ctx.line(
                    (cx + ux * (r - dist), cy + uy * (r - dist)),
                    (cx + ux * (r - dist - len), cy + uy * (r - dist - len)),
                    &ls,
                    clip,
                );
            }
        }
    }
    if al.get("show").bool() != Some(false) {
        let dist = percent(al.get("distance"), f64::from(r)).unwrap_or(15.0) as f32 + aw;
        let st = TextStyle {
            color: Color::hex(0x54555a),
            ..ctx.base
        }
        .with(al);
        for i in 0..=split {
            let v = round(min + (max - min) * i as f64 / split as f64, 10);
            let text = match al.get("formatter").str() {
                Some(f) => f.replace("{value}", &js_number(v)),
                None => js_number(v),
            };
            let (ux, uy) = unit(start + sweep * i as f32 / split as f32);
            let align = if ux < -0.4 {
                Align::Left
            } else if ux > 0.4 {
                Align::Right
            } else {
                Align::Center
            };
            let valign = if uy < -0.4 {
                VAlign::Top
            } else if uy > 0.4 {
                VAlign::Bottom
            } else {
                VAlign::Middle
            };
            ctx.text(
                &text,
                (cx + ux * (r - dist), cy + uy * (r - dist)),
                align,
                valign,
                &st,
            );
        }
    }
    let pointer = g.get("pointer");
    let anchor = g.get("anchor");
    for (i, &v) in values.iter().enumerate() {
        let color = data_color(o, s, i);
        if pointer.get("show").bool() != Some(false) {
            let len =
                percent(pointer.get("length"), f64::from(r)).unwrap_or(f64::from(r) * 0.6) as f32;
            let w = pointer.get("width").num().unwrap_or(6.0) as f32;
            let a = angle_of(v);
            let pcolor =
                Fill::of(pointer.path(&["itemStyle", "color"])).unwrap_or_else(|| color.clone());
            let mut path = Path::new();
            match pointer.get("icon").str() {
                Some(icon) if !icon.is_empty() => {
                    let rect = Rect::new(cx - w / 2.0, cy - len, w, len);
                    let mut p = Path::new();
                    if symbol::shape(&mut p, icon, rect, pointer.get("keepAspect").truthy()) {
                        path = symbol::rotated(&p, (cx, cy), -(a + PI / 2.0));
                    }
                }
                _ => {
                    let k = if w >= len / 3.0 { 1.0 } else { 2.0 };
                    let (bx, by) = (cx - a.cos() * w * k, cy - a.sin() * w * k);
                    let b = a - PI / 2.0;
                    path.move_to(bx, by);
                    path.line_to(cx + b.cos() * w, cy + b.sin() * w);
                    path.line_to(cx + a.cos() * len, cy + a.sin() * len);
                    path.line_to(cx - b.cos() * w, cy - b.sin() * w);
                    path.close();
                }
            }
            ctx.fill_path(&path, &pcolor, clip);
        }
        if anchor.get("show").truthy() {
            let size = anchor.get("size").num().unwrap_or(6.0) as f32;
            let fill = Fill::of(anchor.path(&["itemStyle", "color"]))
                .unwrap_or(Fill::Solid(Color::hex(0xffffff)));
            let bw = anchor.path(&["itemStyle", "borderWidth"]).num().unwrap_or(0.0) as f32;
            let border = LineStyle {
                color: color_of(anchor.path(&["itemStyle", "borderColor"]))
                    .unwrap_or(color.color()),
                width: bw,
                dash: None,
                opacity: 1.0,
            };
            symbol::draw(
                ctx,
                anchor.get("icon").str().unwrap_or("circle"),
                (cx, cy),
                (size, size),
                &fill,
                Some(&border),
                0.0,
            );
        }
        let d = &s.data[i];
        let own_title = d.item.map(|it| it.get("title")).unwrap_or(&Value::Null);
        let title = g.get("title");
        if title.get("show").bool() != Some(false)
            && let Some(name) = d.name.as_deref()
        {
            let off = if own_title.get("offsetCenter").is_null() {
                title.get("offsetCenter")
            } else {
                own_title.get("offsetCenter")
            };
            let (ox, oy) = (
                percent(off.at(0), f64::from(r)).unwrap_or(0.0) as f32,
                percent(off.at(1), f64::from(r)).unwrap_or(f64::from(r) * 0.2) as f32,
            );
            let st = TextStyle {
                color: Color::hex(0x54555a),
                size: 16.0,
                ..ctx.base
            }
            .with(title)
            .with(own_title);
            ctx.text(name, (cx + ox, cy + oy), Align::Center, VAlign::Middle, &st);
        }
        let detail = g.get("detail");
        let own_detail = d.item.map(|it| it.get("detail")).unwrap_or(&Value::Null);
        if detail.get("show").bool() != Some(false) {
            let off = if own_detail.get("offsetCenter").is_null() {
                detail.get("offsetCenter")
            } else {
                own_detail.get("offsetCenter")
            };
            let (ox, oy) = (
                percent(off.at(0), f64::from(r)).unwrap_or(0.0) as f32,
                percent(off.at(1), f64::from(r)).unwrap_or(f64::from(r) * 0.4) as f32,
            );
            let text = match detail.get("formatter").str() {
                Some(f) => f.replace("{value}", &js_number(v)),
                None => js_number(v),
            };
            let mut st = TextStyle {
                color: Color::hex(0x3c3c41),
                size: 30.0,
                weight: 700,
                ..ctx.base
            }
            .with(detail)
            .with(own_detail);
            if detail.get("color").str() == Some("inherit") {
                st.color = color.color();
            }
            ctx.text(
                &text,
                (cx + ox, cy + oy),
                Align::Center,
                VAlign::Middle,
                &st,
            );
        }
    }
}

pub fn radar(ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
    let ri = s.opt.get("radarIndex").num().unwrap_or(0.0) as usize;
    let Some(radar) = o.get("radar").list().get(ri) else {
        return;
    };
    let indicators = radar.get("indicator").items();
    let n = indicators.len();
    if n == 0 {
        return;
    }
    let ((cx, cy), [_, r]) = circle(ctx, radar, ["0", "75%"]);
    let r = match radar.get("radius") {
        Value::Array(items) => percent(
            items.get(1).unwrap_or(&Value::Null),
            f64::from(ctx.rect.w.min(ctx.rect.h)) / 2.0,
        )
        .unwrap_or(f64::from(r)) as f32,
        Value::Null => r,
        v => percent(v, f64::from(ctx.rect.w.min(ctx.rect.h)) / 2.0).unwrap_or(f64::from(r)) as f32,
    };
    let start = (radar.get("startAngle").num().unwrap_or(90.0) as f32).to_radians();
    let clockwise = radar.get("clockwise").truthy();
    let angle = |i: usize| {
        let a = start + if clockwise { -1.0 } else { 1.0 } * TAU * i as f32 / n as f32;
        -a
    };
    // Each indicator's extent: its min and max, or the data's.
    let ranges: Vec<(f64, f64)> = indicators
        .iter()
        .enumerate()
        .map(|(k, ind)| {
            let min = ind.get("min").num().unwrap_or(0.0);
            let max = ind.get("max").num().unwrap_or_else(|| {
                let m = o
                    .get("series")
                    .list()
                    .iter()
                    .filter(|x| x.get("type").str() == Some("radar"))
                    .flat_map(|x| x.get("data").items().iter())
                    .filter_map(|d| d.get("value").at(k).num())
                    .fold(0.0, f64::max);
                super::number::nice(m.max(1e-9), false).max(m)
            });
            (min, max)
        })
        .collect();
    // The radar component draws with the first radar series.
    let first = o.get("series").list().iter().position(|x| {
        x.get("type").str() == Some("radar")
            && x.get("radarIndex").num().unwrap_or(0.0) as usize == ri
    });
    let clip = ctx.rect;
    if first == Some(s.index) {
        let split = radar.get("splitNumber").num().unwrap_or(5.0).max(1.0) as usize;
        let circle_shape = radar.get("shape").str() == Some("circle");
        let ring_dir = |path: &mut Path, rr: f32, reversed: bool| {
            if circle_shape {
                if reversed {
                    path.circle_reversed(cx, cy, rr);
                } else {
                    path.circle(cx, cy, rr);
                }
            } else {
                for k in 0..n {
                    let i = if reversed { n - 1 - k } else { k };
                    let a = angle(i);
                    let (x, y) = (cx + rr * a.cos(), cy + rr * a.sin());
                    if k == 0 {
                        path.move_to(x, y);
                    } else {
                        path.line_to(x, y);
                    }
                }
                path.close();
            }
        };
        let ring = |path: &mut Path, rr: f32| ring_dir(path, rr, false);
        let area = radar.get("splitArea");
        if area.get("show").truthy() {
            let colors: Vec<Fill> =
                area.path(&["areaStyle", "color"]).list().iter().filter_map(Fill::of).collect();
            if !colors.is_empty() {
                for k in 0..split {
                    // The band between rings k and k + 1; the inner ring, reversed, is its hole.
                    let mut path = Path::new();
                    ring(&mut path, r * (k + 1) as f32 / split as f32);
                    if k > 0 {
                        ring_dir(&mut path, r * k as f32 / split as f32, true);
                    }
                    ctx.fill_path(&path, &colors[k % colors.len()], clip);
                }
            }
        }
        let sl = radar.get("splitLine");
        if sl.get("show").bool() != Some(false) {
            let colors: Vec<Color> =
                sl.path(&["lineStyle", "color"]).list().iter().filter_map(color_of).collect();
            for k in 1..=split {
                let mut path = Path::new();
                ring(&mut path, r * k as f32 / split as f32);
                let c = colors
                    .get((k - 1) % colors.len().max(1))
                    .copied()
                    .unwrap_or(Color::hex(0xdbdee4));
                let ls = LineStyle::of(sl.get("lineStyle"), c, 1.0);
                ctx.stroke_path(&path, &LineStyle { color: c, ..ls }, clip);
            }
        }
        let al = radar.get("axisLine");
        if al.get("show").bool() != Some(false) {
            let ls = LineStyle::of(al.get("lineStyle"), Color::hex(0xcfd2d7), 1.0);
            for i in 0..n {
                let a = angle(i);
                ctx.line((cx, cy), (cx + r * a.cos(), cy + r * a.sin()), &ls, clip);
            }
        }
        let name = radar.get("axisName");
        if name.get("show").bool() != Some(false) {
            let gap = radar.get("axisNameGap").num().unwrap_or(15.0) as f32;
            let st = TextStyle {
                color: Color::hex(0x54555a),
                ..ctx.base
            }
            .with(name);
            for (i, ind) in indicators.iter().enumerate() {
                let a = angle(i);
                let (ux, uy) = (a.cos(), a.sin());
                let text = ind.get("name").text().unwrap_or_default();
                let text = match name.get("formatter").str() {
                    Some(f) => f.replace("{value}", &text),
                    None => text,
                };
                let align = if ux.abs() < 1e-3 {
                    Align::Center
                } else if ux > 0.0 {
                    Align::Left
                } else {
                    Align::Right
                };
                let valign = if uy.abs() < 1e-3 {
                    VAlign::Middle
                } else if uy > 0.0 {
                    VAlign::Top
                } else {
                    VAlign::Bottom
                };
                ctx.text(
                    &text,
                    (cx + (r + gap) * ux, cy + (r + gap) * uy),
                    align,
                    valign,
                    &st,
                );
            }
        }
    }
    let ls_opt = s.opt.get("lineStyle");
    let by_data = s.opt.get("colorBy").str() == Some("data");
    for (j, d) in s.data.iter().enumerate() {
        let color = if by_data {
            data_color(o, s, j)
        } else {
            d.item
                .and_then(|it| Fill::of(it.path(&["itemStyle", "color"])))
                .unwrap_or_else(|| s.color.clone())
        };
        let pts: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let v = d.cells.get(i).and_then(Cell::num).unwrap_or(0.0);
                let (lo, hi) = ranges[i];
                let t = if hi > lo {
                    ((v - lo) / (hi - lo)) as f32
                } else {
                    0.0
                };
                let a = angle(i);
                (cx + r * t * a.cos(), cy + r * t * a.sin())
            })
            .collect();
        let mut path = Path::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 {
                path.move_to(p.0, p.1);
            } else {
                path.line_to(p.0, p.1);
            }
        }
        path.close();
        let own_area = d.item.map(|it| it.get("areaStyle")).unwrap_or(&Value::Null);
        let area = if own_area.is_null() {
            s.opt.get("areaStyle")
        } else {
            own_area
        };
        if !area.is_null() {
            let fill = Fill::of(area.get("color"))
                .unwrap_or_else(|| color.clone())
                .faded(area.get("opacity").num().unwrap_or(0.7) as f32);
            ctx.fill_path(&path, &fill, clip);
        }
        let own_ls = d.item.map(|it| it.get("lineStyle")).unwrap_or(&Value::Null);
        let ls = LineStyle::of(
            if own_ls.is_null() { ls_opt } else { own_ls },
            color.color(),
            2.0,
        );
        ctx.stroke_path(&path, &ls, clip);
        let sym = d
            .item
            .and_then(|it| it.get("symbol").str())
            .or_else(|| s.opt.get("symbol").str())
            .unwrap_or("emptyCircle");
        let size = s.opt.get("symbolSize").num().unwrap_or(6.0) as f32;
        for &p in &pts {
            symbol::draw(ctx, sym, p, (size, size), &color, None, 0.0);
        }
    }
}
