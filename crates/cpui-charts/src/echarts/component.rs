//! Components: title, legend, toolbox and visual map.

use cpui_render::{Color, Path, Rect};

use super::draw::{Align, Ctx, LineStyle, VAlign};
use super::layout::{padding, place};
use super::style::{Fill, TextStyle, color_of};
use super::symbol;
use super::{Cell, Series, data_color};
use crate::json::Value;

/// Whether legend `0` deselects `name`.
pub fn deselected(o: &Value, name: &str) -> bool {
    o.get("legend")
        .list()
        .iter()
        .any(|l| l.path(&["selected", name]).bool() == Some(false))
}

pub fn title(ctx: &mut Ctx<'_, '_>, o: &Value) {
    for t in o.get("title").list() {
        if t.get("show").bool() == Some(false) {
            continue;
        }
        let text = t.get("text").text().unwrap_or_default();
        let sub = t.get("subtext").text().unwrap_or_default();
        if text.is_empty() && sub.is_empty() {
            continue;
        }
        let main_st = TextStyle {
            size: 18.0,
            weight: 700,
            color: Color::hex(0x464646),
            ..ctx.base
        }
        .with(t.get("textStyle"));
        let sub_st = TextStyle {
            size: 12.0,
            color: Color::hex(0x6e7079),
            ..ctx.base
        }
        .with(t.get("subtextStyle"));
        let gap = t.get("itemGap").num().unwrap_or(10.0) as f32;
        let (tw, th) = if text.is_empty() {
            (0.0, 0.0)
        } else {
            ctx.text_size(&text, &main_st)
        };
        let (sw, sh) = if sub.is_empty() {
            (0.0, 0.0)
        } else {
            ctx.text_size(&sub, &sub_st)
        };
        let w = tw.max(sw);
        let h = th + if sub.is_empty() { 0.0 } else { gap + sh };
        let pad = padding(t.get("padding"));
        let size = (w + pad[1] + pad[3], h + pad[0] + pad[2]);
        let (x, y) = place(t, size, ctx.rect);
        if let Some(bg) = Fill::of(t.get("backgroundColor")) {
            ctx.fill_rect(Rect::new(x, y, size.0, size.1), &bg);
        }
        let align = Align::of(t.get("textAlign")).unwrap_or_else(|| {
            match t.get("left").str().or_else(|| t.get("right").str().map(|_| "right")) {
                Some("center") => Align::Center,
                Some("right") => Align::Right,
                _ => Align::Left,
            }
        });
        let ax = match align {
            Align::Left => x + pad[3],
            Align::Center => x + size.0 / 2.0,
            Align::Right => x + size.0 - pad[1],
        };
        let mut ty = y + pad[0];
        if !text.is_empty() {
            ctx.text(&text, (ax, ty), align, VAlign::Top, &main_st);
            ty += th + gap;
        }
        if !sub.is_empty() {
            ctx.text(&sub, (ax, ty), align, VAlign::Top, &sub_st);
        }
    }
}

/// A legend entry: name, icon and color.
struct Entry {
    name: String,
    icon: String,
    color: Fill,
    line: Option<LineStyle>,
    symbol: Option<String>,
    on: bool,
}

pub fn legend(ctx: &mut Ctx<'_, '_>, o: &Value, series: &[Series<'_>]) {
    for l in o.get("legend").list() {
        if l.get("show").bool() == Some(false) {
            continue;
        }
        let names: Vec<String> = if l.get("data").items().is_empty() {
            let mut names = Vec::new();
            for s in series {
                if matches!(
                    s.kind.as_str(),
                    "pie" | "funnel" | "radar" | "chord" | "graph" | "sankey"
                ) {
                    let from_data = s.kind != "radar";
                    if from_data {
                        names.extend(s.data.iter().filter_map(|d| d.name.clone()));
                        continue;
                    }
                }
                if !s.name.is_empty() {
                    names.push(s.name.clone());
                }
            }
            names.dedup();
            names
        } else {
            l.get("data")
                .items()
                .iter()
                .filter_map(|d| d.text().or_else(|| d.get("name").text()))
                .collect()
        };
        let mut entries = Vec::new();
        for name in names {
            let on = !ctx.view.hidden(o, &name);
            if let Some(s) = series
                .iter()
                .find(|s| s.name == name && !matches!(s.kind.as_str(), "pie" | "funnel"))
            {
                let (icon, line, symbol) = match s.kind.as_str() {
                    "line" => {
                        let sym = s.opt.get("symbol").str().unwrap_or("emptyCircle").to_string();
                        let ls = LineStyle::of(s.opt.get("lineStyle"), s.color.color(), 2.0);
                        (
                            "line".to_string(),
                            Some(LineStyle {
                                width: if ls.width > 0.0 { 2.0 } else { 0.0 },
                                dash: None,
                                ..ls
                            }),
                            Some(sym),
                        )
                    }
                    "scatter" | "effectScatter" => (
                        "symbol".to_string(),
                        None,
                        Some(s.opt.get("symbol").str().unwrap_or("circle").to_string()),
                    ),
                    _ => ("roundRect".to_string(), None, None),
                };
                entries.push(Entry {
                    name,
                    icon,
                    color: s.color.clone(),
                    line,
                    symbol,
                    on,
                });
                continue;
            }
            for s in series.iter().filter(|s| matches!(s.kind.as_str(), "pie" | "funnel")) {
                if let Some(i) = s.data.iter().position(|d| d.name.as_deref() == Some(&name)) {
                    entries.push(Entry {
                        name: name.clone(),
                        icon: "roundRect".into(),
                        color: data_color(o, s, i),
                        line: None,
                        symbol: None,
                        on,
                    });
                    break;
                }
            }
        }
        if entries.is_empty() {
            continue;
        }
        let item_w = l.get("itemWidth").num().unwrap_or(25.0) as f32;
        let item_h = l.get("itemHeight").num().unwrap_or(14.0) as f32;
        let gap = l.get("itemGap").num().unwrap_or(10.0) as f32;
        let pad = padding(l.get("padding"));
        let st = TextStyle {
            color: Color::hex(0x333333),
            ..ctx.base
        }
        .with(l.get("textStyle"));
        let inactive = color_of(l.get("inactiveColor")).unwrap_or(Color::hex(0xccc_ccc));
        let vertical = l.get("orient").str() == Some("vertical");
        let forced = l.get("icon").str();
        let align_right = l.get("align").str() == Some("right");
        // Item sizes, then lines wrapped to the available size.
        let sizes: Vec<(f32, f32)> = entries
            .iter()
            .map(|e| {
                let (tw, th) = ctx.text_size(&e.name, &st);
                (item_w + 5.0 + tw, item_h.max(th))
            })
            .collect();
        let max_w = ctx.rect.w - pad[1] - pad[3];
        let max_h = ctx.rect.h - pad[0] - pad[2];
        let mut pos = Vec::with_capacity(sizes.len());
        let (mut x, mut y, mut line_max) = (0.0f32, 0.0f32, 0.0f32);
        let (mut w_total, mut h_total) = (0.0f32, 0.0f32);
        for &(w, h) in &sizes {
            if vertical {
                if y + h > max_h && y > 0.0 {
                    x += line_max + gap;
                    y = 0.0;
                    line_max = 0.0;
                }
                pos.push((x, y));
                line_max = line_max.max(w);
                y += h + gap;
                w_total = w_total.max(x + w);
                h_total = h_total.max(y - gap);
            } else {
                if x + w > max_w && x > 0.0 && l.get("type").str() != Some("scroll") {
                    x = 0.0;
                    y += line_max + gap;
                    line_max = 0.0;
                }
                pos.push((x, y));
                line_max = line_max.max(h);
                x += w + gap;
                w_total = w_total.max(x - gap);
                h_total = h_total.max(y + h);
            }
        }
        let size = (w_total + pad[1] + pad[3], h_total + pad[0] + pad[2]);
        let (lx, ly) = place(l, size, ctx.rect);
        if let Some(bg) = Fill::of(l.get("backgroundColor")) {
            ctx.fill_rect(Rect::new(lx, ly, size.0, size.1), &bg);
        }
        let clip = ctx.rect;
        for ((e, &(px, py)), &(w, h)) in entries.iter().zip(&pos).zip(&sizes) {
            let (ox, oy) = (lx + pad[3] + px, ly + pad[0] + py);
            ctx.out.legend.push((Rect::new(ox, oy, w, h), e.name.clone()));
            let (icon_x, text_x, align) = if align_right {
                (ox + w - item_w, ox + w - item_w - 5.0, Align::Right)
            } else {
                (ox, ox + item_w + 5.0, Align::Left)
            };
            let cy = oy + item_h / 2.0;
            let color = if e.on {
                e.color.clone()
            } else {
                Fill::Solid(inactive)
            };
            let icon = forced.unwrap_or(&e.icon);
            match (icon, &e.line) {
                ("line", Some(ls)) if forced.is_none() => {
                    let ls = LineStyle {
                        color: if e.on { ls.color } else { inactive },
                        ..ls.clone()
                    };
                    ctx.line((icon_x, cy), (icon_x + item_w, cy), &ls, clip);
                    let size = item_h * 0.8;
                    let sym = e.symbol.as_deref().unwrap_or("circle");
                    let sym = if sym == "none" { "circle" } else { sym };
                    symbol::draw(
                        ctx,
                        sym,
                        (icon_x + item_w / 2.0, cy),
                        (size, size),
                        &color,
                        None,
                        0.0,
                    );
                }
                ("symbol", _) if forced.is_none() => {
                    let sym = e.symbol.as_deref().unwrap_or("circle");
                    let s = item_w.min(item_h);
                    symbol::draw(
                        ctx,
                        sym,
                        (icon_x + item_w / 2.0, cy),
                        (s, s),
                        &color,
                        None,
                        0.0,
                    );
                }
                _ => {
                    let keep = !matches!(icon, "roundRect" | "rect");
                    let (sw, sh) = if keep {
                        (item_w.min(item_h), item_w.min(item_h))
                    } else {
                        (item_w, item_h)
                    };
                    symbol::draw(
                        ctx,
                        icon,
                        (icon_x + item_w / 2.0, cy),
                        (sw, sh),
                        &color,
                        None,
                        0.0,
                    );
                }
            }
            let tst = TextStyle {
                color: if e.on { st.color } else { inactive },
                ..st
            };
            ctx.text(
                &e.name,
                (
                    text_x,
                    oy + h.max(item_h) / 2.0 - (h - item_h).max(0.0) / 2.0,
                ),
                align,
                VAlign::Middle,
                &tst,
            );
        }
    }
}

/// A visual map: data values to colors.
pub struct VisualMap {
    dim: Option<usize>,
    kind: Kind,
    colors: Vec<Color>,
    out_color: Option<Color>,
}

enum Kind {
    Continuous {
        min: f64,
        max: f64,
        range: Option<[f64; 2]>,
    },
    Pieces(Vec<Piece>),
}

struct Piece {
    lo: f64,
    hi: f64,
    lo_open: bool,
    hi_open: bool,
    value: Option<f64>,
    color: Option<Color>,
}

impl Piece {
    fn contains(&self, v: f64) -> bool {
        if let Some(x) = self.value {
            return v == x;
        }
        let above = if self.lo_open {
            v > self.lo
        } else {
            v >= self.lo
        };
        let below = if self.hi_open {
            v < self.hi
        } else {
            v <= self.hi
        };
        above && below
    }
}

impl VisualMap {
    /// The visual map that applies to series `index`.
    pub fn of(o: &Value, index: usize) -> Option<VisualMap> {
        let vm = o.get("visualMap").list().iter().find(|v| {
            let si = v.get("seriesIndex");
            si.is_null() || si.list().iter().any(|x| x.num() == Some(index as f64))
        })?;
        let colors: Vec<Color> =
            vm.path(&["inRange", "color"]).list().iter().filter_map(color_of).collect();
        let out_color = color_of(vm.path(&["outOfRange", "color"]).at(0))
            .or_else(|| color_of(vm.path(&["outOfRange", "color"])));
        let dim = vm.get("dimension").num().map(|d| d as usize);
        let min = vm.get("min").num().unwrap_or(0.0);
        let max = vm.get("max").num().unwrap_or(100.0);
        let pieces: Vec<Piece> = vm
            .get("pieces")
            .items()
            .iter()
            .map(|p| {
                let g = |k: &str| p.get(k).num();
                let (lo, lo_open) = match (g("gt"), g("gte"), g("min")) {
                    (Some(v), _, _) => (v, true),
                    (_, Some(v), _) => (v, false),
                    (_, _, Some(v)) => (v, false),
                    _ => (f64::NEG_INFINITY, false),
                };
                let (hi, hi_open) = match (g("lt"), g("lte"), g("max")) {
                    (Some(v), _, _) => (v, true),
                    (_, Some(v), _) => (v, false),
                    (_, _, Some(v)) => (v, false),
                    _ => (f64::INFINITY, false),
                };
                Piece {
                    lo,
                    hi,
                    lo_open,
                    hi_open,
                    value: g("value"),
                    color: color_of(p.get("color")),
                }
            })
            .collect();
        let is_piecewise = vm.get("type").str() == Some("piecewise");
        let kind = if is_piecewise {
            let pieces = if pieces.is_empty() {
                let n = vm.get("splitNumber").num().unwrap_or(5.0).max(1.0) as usize;
                let step = (max - min) / n as f64;
                (0..n)
                    .map(|i| Piece {
                        lo: min + step * i as f64,
                        hi: min + step * (i + 1) as f64,
                        lo_open: false,
                        hi_open: i + 1 < n,
                        value: None,
                        color: None,
                    })
                    .collect()
            } else {
                pieces
            };
            Kind::Pieces(pieces)
        } else {
            let range = vm.get("range").items();
            let range = (range.len() == 2)
                .then(|| [range[0].num().unwrap_or(min), range[1].num().unwrap_or(max)]);
            Kind::Continuous { min, max, range }
        };
        Some(VisualMap {
            dim,
            kind,
            colors,
            out_color,
        })
    }

    /// The color of an item with `cells`.
    pub fn color(&self, cells: &[Cell]) -> Option<Color> {
        let v = match self.dim {
            Some(d) => cells.get(d)?.num()?,
            None => cells.iter().rev().find_map(Cell::num)?,
        };
        match &self.kind {
            Kind::Continuous { min, max, range } => {
                if let Some([a, b]) = range
                    && (v < *a || v > *b)
                {
                    return self.out_color.or(Some(Color {
                        a: 0.0,
                        ..Color::hex(0)
                    }));
                }
                if self.colors.is_empty() {
                    return None;
                }
                let t = if max > min {
                    ((v - min) / (max - min)).clamp(0.0, 1.0)
                } else {
                    0.0
                } as f32;
                Some(lerp_colors(&self.colors, t))
            }
            Kind::Pieces(pieces) => {
                let n = pieces.len();
                let i = pieces.iter().position(|p| p.contains(v));
                match i {
                    Some(i) => pieces[i].color.or_else(|| {
                        if self.colors.is_empty() {
                            None
                        } else if n <= 1 {
                            Some(self.colors[0])
                        } else {
                            Some(lerp_colors(&self.colors, i as f32 / (n - 1) as f32))
                        }
                    }),
                    None => self.out_color.or(Some(Color {
                        a: 0.0,
                        ..Color::hex(0)
                    })),
                }
            }
        }
    }
}

/// Interpolates along `colors` at `t` (0–1), in sRGB as `ECharts` does.
pub fn lerp_colors(colors: &[Color], t: f32) -> Color {
    if colors.len() == 1 {
        return colors[0];
    }
    let f = t * (colors.len() - 1) as f32;
    let i = (f.floor() as usize).min(colors.len() - 2);
    let u = f - i as f32;
    let (a, b) = (colors[i], colors[i + 1]);
    Color {
        r: a.r + (b.r - a.r) * u,
        g: a.g + (b.g - a.g) * u,
        b: a.b + (b.b - a.b) * u,
        a: a.a + (b.a - a.a) * u,
    }
}

/// The toolbox: each feature's icons, stroked, in a row (or column) placed like a box whose
/// items are the icons' bounds widened by the stroke's hit width (zrender's 5 px).
pub fn toolbox(ctx: &mut Ctx<'_, '_>, o: &Value) {
    for t in o.get("toolbox").list() {
        if t.get("show").bool() == Some(false) {
            continue;
        }
        let size = t.get("itemSize").num().unwrap_or(15.0) as f32;
        let gap = t.get("itemGap").num().unwrap_or(10.0) as f32;
        let vertical = t.get("orient").str() == Some("vertical");
        let mut icons: Vec<(String, &str)> = Vec::new();
        for (key, f) in t.get("feature").members() {
            if f.get("show").bool() == Some(false) {
                continue;
            }
            let icon = f.get("icon");
            match key {
                "saveAsImage" | "restore" | "dataView" => {
                    icons.extend(icon.str().map(|d| (key.to_string(), d)))
                }
                "dataZoom" => icons.extend(
                    ["zoom", "back"]
                        .iter()
                        .filter_map(|k| icon.get(k).str().map(|d| (format!("dataZoom:{k}"), d))),
                ),
                "magicType" | "brush" => {
                    let types: Vec<&str> =
                        f.get("type").list().iter().filter_map(Value::str).collect();
                    icons.extend(
                        types
                            .iter()
                            .filter_map(|k| icon.get(k).str().map(|d| (format!("{key}:{k}"), d))),
                    );
                }
                _ => {}
            }
        }
        // Each icon fit to `size` keeping its aspect, then widened by the stroke.
        const HIT: f32 = 5.0;
        let boxes: Vec<(String, &str, f32, f32)> = icons
            .iter()
            .filter_map(|(key, d)| {
                let d = d.strip_prefix("path://").unwrap_or(d);
                let mut raw = Path::new();
                if !symbol::parse_svg(&mut raw, d) {
                    return None;
                }
                let b = raw.bounds()?;
                let s = (size / b.w.max(1e-6)).min(size / b.h.max(1e-6));
                Some((key.clone(), d, b.w * s + HIT, b.h * s + HIT))
            })
            .collect();
        if boxes.is_empty() {
            continue;
        }
        let along: f32 = boxes.iter().map(|b| if vertical { b.3 } else { b.2 }).sum::<f32>()
            + gap * (boxes.len() - 1) as f32;
        let across = boxes.iter().map(|b| if vertical { b.2 } else { b.3 }).fold(0.0, f32::max);
        let (w, h) = if vertical {
            (across, along)
        } else {
            (along, across)
        };
        let pad = padding(t.get("padding"));
        let pad = if t.get("padding").is_null() {
            [5.0; 4]
        } else {
            pad
        };
        let mut opt = crate::json::Map::new();
        for (k, default) in [("left", "right"), ("top", "top")] {
            let v = t.get(k);
            opt.insert(
                k.into(),
                if v.is_null() && t.get(if k == "left" { "right" } else { "bottom" }).is_null() {
                    Value::String(default.into())
                } else {
                    v.clone()
                },
            );
        }
        for k in ["right", "bottom"] {
            opt.insert(k.into(), t.get(k).clone());
        }
        let (x, y) = place(
            &Value::Object(opt),
            (w + pad[1] + pad[3], h + pad[0] + pad[2]),
            ctx.rect,
        );
        let (x, y) = (x + pad[3], y + pad[0]);
        let style = t.get("iconStyle");
        let line = LineStyle::solid(
            color_of(style.get("borderColor")).unwrap_or(Color::hex(0x6578ba)),
            style.get("borderWidth").num().unwrap_or(1.0) as f32,
        );
        let fill = Fill::of(style.get("color"));
        let mut at = if vertical { y } else { x };
        for (key, d, bw, bh) in boxes {
            let (cx, cy) = if vertical {
                (x + across / 2.0, at + bh / 2.0)
            } else {
                (at + bw / 2.0, y + across / 2.0)
            };
            let (iw, ih) = (bw - HIT, bh - HIT);
            ctx.out.toolbox.push((Rect::new(cx - bw / 2.0, cy - bh / 2.0, bw, bh), key));
            let mut path = Path::new();
            if symbol::svg(
                &mut path,
                d,
                Rect::new(cx - iw / 2.0, cy - ih / 2.0, iw, ih),
                true,
            ) {
                let clip = ctx.clip();
                if let Some(f) = &fill {
                    ctx.fill_path(&path, f, clip);
                }
                ctx.stroke_path(&path, &line, clip);
            }
            at += if vertical { bh } else { bw } + gap;
        }
    }
}
