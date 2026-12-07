//! Treemaps: `ECharts`' squarified layout (`treemapLayout`), its visual mapping
//! (`treemapVisual`) and the breadcrumb.

use cpui_render::{Color, Path, Rect};

use super::Series;
use super::draw::{Align, Ctx, Shapes, VAlign};
use super::layout;
use super::style::{Fill, TextStyle, color_of};
use crate::json::Value;

/// A tree node with its layout, relative to the chart.
struct Node<'o> {
    item: Option<&'o Value>,
    name: String,
    value: f64,
    /// The item's value dimensions, for visual mapping.
    dims: Vec<f64>,
    depth: usize,
    children: Vec<Node<'o>>,
    rect: Rect,
    /// The share of the parent's area, while laying out.
    area: f64,
    border_width: f32,
    upper_height: f32,
    upper_label_height: f32,
    color: Option<Color>,
    border_color: Color,
}

/// Reads a node and its children, completing values as sums of children (`completeTreeValue`).
fn read<'o>(item: Option<&'o Value>, children: &'o [Value], depth: usize) -> Node<'o> {
    let kids: Vec<Node<'o>> = children
        .iter()
        .map(|c| read(Some(c), c.get("children").items(), depth + 1))
        .collect();
    let sum: f64 = kids.iter().map(|k| k.value).sum();
    let own = item.and_then(|it| {
        let v = it.get("value");
        v.num().or_else(|| v.at(0).num())
    });
    Node {
        item,
        name: item.and_then(|it| it.get("name").text()).unwrap_or_default(),
        value: own.unwrap_or(sum).max(0.0),
        dims: item
            .map(|it| match it.get("value") {
                Value::Array(v) => v.iter().map(|x| x.num().unwrap_or(f64::NAN)).collect(),
                v => vec![v.num().unwrap_or(f64::NAN)],
            })
            .unwrap_or_default(),
        depth,
        children: kids,
        rect: Rect::new(0.0, 0.0, 0.0, 0.0),
        area: 0.0,
        border_width: 0.0,
        upper_height: 0.0,
        upper_label_height: 0.0,
        color: None,
        border_color: Color::hex(0xffffff),
    }
}

/// An option of a node: its item's, its level's, then the series'.
fn get<'o>(s: &'o Value, node: &Node<'o>, path: &[&str]) -> &'o Value {
    if let Some(v) = node.item.map(|it| it.path(path)).filter(|v| !v.is_null()) {
        return v;
    }
    let level = s
        .get("levels")
        .items()
        .get(node.depth)
        .map(|l| l.path(path))
        .filter(|v| !v.is_null());
    level.unwrap_or_else(|| s.path(path))
}

pub fn paint(ctx: &mut Ctx<'_, '_>, s: &Series<'_>) {
    let opt = s.opt;
    const KEYS: [&str; 6] = ["left", "right", "top", "bottom", "width", "height"];
    let mut map: crate::json::Map =
        KEYS.iter().map(|k| (k.to_string(), opt.get(k).clone())).collect();
    if KEYS.iter().all(|k| opt.get(k).is_null()) {
        // Centered at 80% of the chart.
        for (k, v) in [
            ("left", "center"),
            ("top", "middle"),
            ("width", "80%"),
            ("height", "80%"),
        ] {
            map.insert(k.into(), Value::String(v.into()));
        }
    }
    let area = layout::rect(&Value::Object(map), ctx.rect, [0.0; 4]);
    let mut root = read(None, opt.get("data").items(), 0);
    root.name = opt.get("name").text().unwrap_or_default();
    root.rect = area;
    let ratio = opt.get("squareRatio").num().unwrap_or(0.5 * (1.0 + 5f64.sqrt()));
    let asc = opt.get("sort").str() == Some("asc");
    let leaf_depth = opt.get("leafDepth").num().map(|d| d as usize);
    squarify(opt, &mut root, ratio, asc, leaf_depth);
    visual(opt, &mut root, None, None);
    let mut labels = Vec::new();
    let first = ctx.out.hits.len();
    draw(ctx, opt, &root, &mut labels);
    for h in &mut ctx.out.hits[first..] {
        h.series = s.index;
    }
    for (text, at, align, st) in labels {
        ctx.text(&text, at, align, VAlign::Middle, &st);
    }
    breadcrumb(ctx, opt, &root);
}

fn squarify<'o>(
    s: &'o Value,
    node: &mut Node<'o>,
    ratio: f64,
    asc: bool,
    leaf_depth: Option<usize>,
) {
    let border_width = get(s, node, &["itemStyle", "borderWidth"]).num().unwrap_or(0.0) as f32;
    let half_gap = get(s, node, &["itemStyle", "gapWidth"]).num().unwrap_or(0.0) as f32 / 2.0;
    let upper = get(s, node, &["upperLabel"]);
    let upper_label_height = if upper.get("show").truthy() {
        upper.get("height").num().unwrap_or(20.0) as f32
    } else {
        0.0
    };
    let upper_height = border_width.max(upper_label_height);
    node.border_width = border_width;
    node.upper_height = upper_height;
    node.upper_label_height = upper_label_height;
    let offset = border_width - half_gap;
    let offset_upper = upper_height - half_gap;
    let width = (node.rect.w - 2.0 * offset).max(0.0);
    let height = (node.rect.h - offset - offset_upper).max(0.0);
    let total = f64::from(width) * f64::from(height);
    if leaf_depth.is_some_and(|d| d <= node.depth) {
        node.children.clear();
        return;
    }
    // Largest first (or smallest), ties by data order; then drop those under `visibleMin`.
    let mut order: Vec<usize> = (0..node.children.len()).collect();
    order.sort_by(|&a, &b| {
        let (va, vb) = (node.children[a].value, node.children[b].value);
        let d = if asc {
            va.total_cmp(&vb)
        } else {
            vb.total_cmp(&va)
        };
        d.then(if asc { a.cmp(&b) } else { b.cmp(&a) })
    });
    let mut kids: Vec<Node<'o>> = {
        let mut slots: Vec<Option<Node<'o>>> =
            std::mem::take(&mut node.children).into_iter().map(Some).collect();
        order.iter().filter_map(|&i| slots[i].take()).collect()
    };
    let mut sum: f64 = kids.iter().map(|k| k.value).sum();
    if sum <= 0.0 {
        return;
    }
    let visible_min = s.get("visibleMin").num().unwrap_or(10.0);
    let mut keep = kids.len();
    for i in (0..kids.len()).rev() {
        let v = kids[if asc { kids.len() - 1 - i } else { i }].value;
        if v / sum * total < visible_min {
            keep = i;
            sum -= v;
        }
    }
    if asc {
        kids.drain(0..kids.len() - keep);
    } else {
        kids.truncate(keep);
    }
    if sum <= 0.0 {
        return;
    }
    for k in &mut kids {
        k.area = k.value / sum * total;
    }
    // Rows along the shorter side while their worst aspect improves.
    let mut rect = [
        f64::from(offset),
        f64::from(offset_upper),
        f64::from(width),
        f64::from(height),
    ];
    let mut fixed = rect[2].min(rect[3]);
    let mut best = f64::INFINITY;
    let (mut start, mut row_area) = (0usize, 0.0);
    let mut i = 0;
    while i < kids.len() {
        row_area += kids[i].area;
        let score = worst(&kids[start..=i], row_area, fixed, ratio);
        if score <= best {
            best = score;
            i += 1;
        } else {
            row_area -= kids[i].area;
            position(
                &mut kids[start..i],
                row_area,
                fixed,
                &mut rect,
                f64::from(half_gap),
                false,
            );
            fixed = rect[2].min(rect[3]);
            start = i;
            row_area = 0.0;
            best = f64::INFINITY;
        }
    }
    if start < kids.len() {
        position(
            &mut kids[start..],
            row_area,
            fixed,
            &mut rect,
            f64::from(half_gap),
            true,
        );
    }
    for k in &mut kids {
        k.rect.x += node.rect.x;
        k.rect.y += node.rect.y;
        squarify(s, k, ratio, asc, leaf_depth);
    }
    node.children = kids;
}

fn worst(row: &[Node<'_>], row_area: f64, fixed: f64, ratio: f64) -> f64 {
    let (mut max, mut min) = (0.0f64, f64::INFINITY);
    for n in row.iter().filter(|n| n.area > 0.0) {
        max = max.max(n.area);
        min = min.min(n.area);
    }
    let sq = row_area * row_area;
    let f = fixed * fixed * ratio;
    if sq > 0.0 {
        (f * max / sq).max(sq / (f * min))
    } else {
        f64::INFINITY
    }
}

fn position(
    row: &mut [Node<'_>],
    row_area: f64,
    fixed: f64,
    rect: &mut [f64; 4],
    half_gap: f64,
    flush: bool,
) {
    // Along index i0 (x when the row spans the width), across i1.
    let i0 = if fixed == rect[2] { 0 } else { 1 };
    let i1 = 1 - i0;
    let mut last = rect[i0];
    let mut other = if fixed > 0.0 { row_area / fixed } else { 0.0 };
    if flush || other > rect[2 + i1] {
        other = rect[2 + i1];
    }
    let n = row.len();
    for (i, node) in row.iter_mut().enumerate() {
        let step = if other > 0.0 { node.area / other } else { 0.0 };
        let wh1 = (other - 2.0 * half_gap).max(0.0);
        let remain = rect[i0] + rect[2 + i0] - last;
        let m = if i == n - 1 || remain < step {
            remain
        } else {
            step
        };
        let wh0 = (m - 2.0 * half_gap).max(0.0);
        let mut xywh = [0.0; 4];
        xywh[i1] = rect[i1] + half_gap.min(wh1 / 2.0);
        xywh[i0] = last + half_gap.min(wh0 / 2.0);
        xywh[2 + i0] = wh0;
        xywh[2 + i1] = wh1;
        last += m;
        node.rect = Rect::new(
            xywh[0] as f32,
            xywh[1] as f32,
            xywh[2] as f32,
            xywh[3] as f32,
        );
    }
    rect[i1] += other;
    rect[2 + i1] -= other;
}

/// Lightness of `c` set to `l` (`ECharts`' `colorSaturation` changes lightness).
fn with_lightness(c: Color, l: f32) -> Color {
    let (r, g, b) = (c.r, c.g, c.b);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let l0 = (max + min) / 2.0;
    let s = if d == 0.0 {
        0.0
    } else {
        d / (1.0 - (2.0 * l0 - 1.0).abs())
    };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let l = l.clamp(0.0, 1.0);
    let c2 = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c2 * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c2 / 2.0;
    let (r1, g1, b1) = match (h / 60.0) as u32 {
        0 => (c2, x, 0.0),
        1 => (x, c2, 0.0),
        2 => (0.0, c2, x),
        3 => (0.0, x, c2),
        4 => (x, 0.0, c2),
        _ => (c2, 0.0, x),
    };
    Color {
        r: r1 + m,
        g: g1 + m,
        b: b1 + m,
        a: c.a,
    }
}

/// Assigns colors down the tree: a node's color list maps its children by index, its
/// `colorSaturation` range by value; own colors and inherited ones otherwise.
fn visual<'o>(s: &'o Value, node: &mut Node<'o>, inherited: Option<Color>, lightness: Option<f32>) {
    let own = color_of(get(s, node, &["itemStyle", "color"]));
    let base = own.or(inherited);
    let own_l = get(s, node, &["colorSaturation"]).num().map(|v| v as f32).or(lightness);
    node.color = base.map(|c| own_l.map_or(c, |l| with_lightness(c, l)));
    let border =
        color_of(get(s, node, &["itemStyle", "borderColor"])).unwrap_or(Color::hex(0xffffff));
    node.border_color = match (
        get(s, node, &["itemStyle", "borderColorSaturation"]).num(),
        base,
    ) {
        (Some(l), Some(c)) => with_lightness(c, l as f32),
        _ => border,
    };
    // `getOption` has put the palette on the first level unless a level colors.
    let level_colors: Vec<Color> = match get(s, node, &["color"]) {
        Value::Array(items) => items.iter().filter_map(color_of).collect(),
        _ => Vec::new(),
    };
    let range = match get(s, node, &["colorSaturation"]) {
        Value::Array(r) if r.len() >= 2 && base.is_some() => {
            Some((r[0].num().unwrap_or(0.0), r[1].num().unwrap_or(1.0)))
        }
        _ => None,
    };
    let (lo, hi) = node.children.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), k| {
        (lo.min(k.value), hi.max(k.value))
    });
    // Colors by value: the visual dimension across `visualMin`–`visualMax` (or the data's).
    let by_value = get(s, node, &["colorMappingBy"]).str() == Some("value");
    let dim = get(s, node, &["visualDimension"]).num().unwrap_or(0.0) as usize;
    let vis = |k: &Node<'_>| k.dims.get(dim).copied().unwrap_or(f64::NAN);
    let (vlo, vhi) = node
        .children
        .iter()
        .map(vis)
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let vmin = get(s, node, &["visualMin"]).num().unwrap_or(vlo);
    let vmax = get(s, node, &["visualMax"]).num().unwrap_or(vhi);
    for (i, k) in node.children.iter_mut().enumerate() {
        let color = if level_colors.is_empty() {
            base
        } else if by_value {
            let v = vis(k);
            let t = if vmax > vmin {
                ((v - vmin) / (vmax - vmin)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            if v.is_finite() {
                Some(super::visualmap::lerp_colors(&level_colors, t as f32))
            } else {
                base
            }
        } else {
            Some(level_colors[i % level_colors.len()])
        };
        let l = range.map(|(a, b)| {
            let t = if hi > lo {
                (k.value - lo) / (hi - lo)
            } else {
                0.5
            };
            (a + (b - a) * t) as f32
        });
        visual(s, k, color, l);
    }
}

type Label = (String, (f32, f32), Align, TextStyle);

fn draw(ctx: &mut Ctx<'_, '_>, s: &Value, node: &Node<'_>, labels: &mut Vec<Label>) {
    let r = node.rect;
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let parent = !node.children.is_empty();
    // The background in the border color shows through borders and gaps.
    if node.depth > 0 || parent {
        ctx.fill_rect(r, &Fill::Solid(node.border_color));
    }
    if parent {
        if node.upper_label_height > 0.0 && node.depth > 0 {
            let st = label_style(ctx, s, node, true);
            let h = node.upper_height;
            let text = fit(ctx, &node.name, r.w - 10.0, &st);
            labels.push((text, (r.x + 5.0, r.y + h / 2.0), Align::Left, st));
        }
        for k in &node.children {
            draw(ctx, s, k, labels);
        }
        return;
    }
    let bw = node.border_width;
    let inner = Rect::new(
        r.x + bw,
        r.y + bw,
        (r.w - 2.0 * bw).max(0.0),
        (r.h - 2.0 * bw).max(0.0),
    );
    if let Some(c) = node.color {
        ctx.fill_rect(inner, &Fill::Solid(c));
        if node.depth > 0 {
            ctx.out.hits.push(super::interact::Hit {
                shape: super::interact::Shape::Rect(inner),
                series: usize::MAX,
                index: 0,
                color: c,
                spot: None,
                text: Some((
                    node.name.clone(),
                    super::number::add_commas(&crate::json::js_number(node.value)),
                )),
            });
        }
    }
    let label = get(s, node, &["label"]);
    if label.get("show").bool() != Some(false) && node.depth > 0 {
        let st = label_style(ctx, s, node, false);
        let text = match label.get("formatter").str() {
            Some(f) => f
                .replace("{b}", &node.name)
                .replace("{c}", &super::number::add_commas(&node.value.to_string())),
            None => node.name.clone(),
        };
        if inner.h >= st.size {
            let text = fit(ctx, &text, inner.w - 10.0, &st);
            labels.push((
                text,
                (inner.x + inner.w / 2.0, inner.y + inner.h / 2.0),
                Align::Center,
                st,
            ));
        }
    }
}

fn label_style(ctx: &Ctx<'_, '_>, s: &Value, node: &Node<'_>, upper: bool) -> TextStyle {
    let key = if upper { "upperLabel" } else { "label" };
    TextStyle {
        color: Color::hex(0xffffff),
        ..ctx.base
    }
    .with(get(s, node, &[key]))
}

/// `text` cut to `width` with an ellipsis; the ellipsis goes when it does not fit either.
fn fit(ctx: &mut Ctx<'_, '_>, text: &str, width: f32, st: &TextStyle) -> String {
    if width <= 0.0 {
        return String::new();
    }
    if ctx.measure(text, st) <= width {
        return text.to_string();
    }
    let ellipsis = if ctx.measure("…", st) < width {
        "…"
    } else {
        ""
    };
    let room = width - ctx.measure(ellipsis, st);
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if ctx.measure(&out, st) > room {
            out.pop();
            break;
        }
    }
    out + ellipsis
}

/// The breadcrumb: the root's name in a box at the bottom center.
fn breadcrumb(ctx: &mut Ctx<'_, '_>, s: &Value, root: &Node<'_>) {
    let bc = s.get("breadcrumb");
    if bc.get("show").bool() == Some(false) {
        return;
    }
    let height = bc.get("height").num().unwrap_or(22.0) as f32;
    let st = TextStyle {
        color: Color::hex(0x54555a),
        ..ctx.base
    }
    .with(bc.path(&["itemStyle", "textStyle"]));
    let text_w = ctx.measure(&root.name, &st);
    let empty_w = bc.get("emptyItemWidth").num().unwrap_or(25.0) as f32;
    let width = if root.name.is_empty() {
        empty_w
    } else {
        (text_w + 16.0).max(empty_w)
    };
    let mut opt = bc.clone();
    if let Value::Object(map) = &mut opt {
        map.or_insert("left", Value::String("center".into()));
        map.or_insert("bottom", Value::Number(15.0));
    }
    let (x, y) = layout::place(&opt, (width, height), ctx.rect);
    let fill =
        Fill::of(bc.path(&["itemStyle", "color"])).unwrap_or(Fill::Solid(Color::hex(0xe8ebf0)));
    let mut path = Path::new();
    path.rect(Rect::new(x, y, width, height));
    let clip = ctx.clip();
    ctx.fill_path(&path, &fill, clip);
    if !root.name.is_empty() {
        ctx.text(
            &root.name,
            (x + width / 2.0, y + height / 2.0),
            Align::Center,
            VAlign::Middle,
            &st,
        );
    }
}
